use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX_DBD_BYTES: usize = 8 * 1024 * 1024;
const DBD_URL: &str = "https://raw.githubusercontent.com/wowdev/WoWDBDefs/master/definitions";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ValueKind {
    String,
    Float,
    Integer { signed: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SchemaField {
    pub name: String,
    pub kind: ValueKind,
    pub width_hint: Option<u8>,
    pub count: usize,
    pub noninline: bool,
    pub id: bool,
    pub relation: bool,
}

#[derive(Clone, Debug)]
struct Layout {
    hashes: Vec<u32>,
    builds: Vec<(u32, u32)>,
    fields: Vec<SchemaField>,
    valid: bool,
}

#[derive(Clone, Debug)]
pub(super) struct SelectedSchema {
    pub fields: Vec<SchemaField>,
}

pub(super) fn load_schema(
    table_name: &str,
    build: Option<u32>,
    layout_hash: u32,
    cache_override: Option<&Path>,
    offline: bool,
) -> Option<SelectedSchema> {
    let table_name = validated_table_name(table_name)?;

    let cache_dir = cache_override
        .map(Path::to_path_buf)
        .or_else(default_cache_dir)?;
    let cache_file = cache_dir.join(format!("{table_name}.dbd"));
    if let Some(selected) =
        read_cache(&cache_file).and_then(|source| select_schema(&source, build, layout_hash))
    {
        return Some(selected);
    }
    if offline {
        return None;
    }
    let downloaded = download_dbd(table_name)?;
    let selected = select_schema(&downloaded, build, layout_hash)?;
    let _ = store_cache_atomically(&cache_file, downloaded.as_bytes());
    Some(selected)
}

pub(super) fn validated_table_name(table_name: &str) -> Option<&str> {
    let table_name = table_name.trim().trim_end_matches(".db2");
    if table_name.is_empty()
        || table_name.len() > 128
        || !table_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return None;
    }

    Some(table_name)
}

fn default_cache_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LOCALAPPDATA") {
        return Some(PathBuf::from(path).join("wow-casc").join("dbd"));
    }
    if let Some(path) = std::env::var_os("XDG_CACHE_HOME") {
        return Some(PathBuf::from(path).join("wow-casc").join("dbd"));
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".cache").join("wow-casc").join("dbd"))
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|home| {
                PathBuf::from(home)
                    .join(".cache")
                    .join("wow-casc")
                    .join("dbd")
            })
        })
}

fn read_cache(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_DBD_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_DBD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.is_empty() || bytes.len() > MAX_DBD_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn download_dbd(table_name: &str) -> Option<String> {
    let url = format!("{DBD_URL}/{table_name}.dbd");
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .max_response_header_size(8 * 1024)
        .build()
        .new_agent();
    let mut response = agent.get(url).call().ok()?;
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_DBD_BYTES as u64)
        .read_to_string()
        .ok()?;
    (!body.is_empty() && body.len() <= MAX_DBD_BYTES).then_some(body)
}

fn store_cache_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "cache path has no parent")
    })?;
    fs::create_dir_all(parent)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = path.with_extension(format!("dbd.{}.{nonce}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    drop(file);
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(_error) if path.exists() => {
            let _ = fs::remove_file(temp);
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(temp);
            Err(error)
        }
    }
}

pub(super) fn select_schema(
    source: &str,
    build: Option<u32>,
    layout_hash: u32,
) -> Option<SelectedSchema> {
    let (column_kinds, layouts) = parse_dbd(source);
    let exact = layouts
        .iter()
        .find(|layout| layout.hashes.contains(&layout_hash));
    let by_build = build.and_then(|wanted| {
        layouts.iter().find(|layout| {
            layout
                .builds
                .iter()
                .any(|&(first, last)| first <= wanted && wanted <= last)
        })
    });
    let chosen = exact.or(by_build)?;
    if !chosen.valid
        || chosen.fields.is_empty()
        || chosen.fields.len() > 4096
        || chosen.fields.iter().any(|f| f.name.len() > 128)
    {
        return None;
    }
    let fields = chosen
        .fields
        .iter()
        .map(|field| {
            if field.kind == (ValueKind::Integer { signed: true })
                && field.width_hint.is_none()
                && let Some(kind) = column_kinds.get(&field.name)
            {
                let mut field = field.clone();
                field.kind = kind.clone();
                field
            } else {
                field.clone()
            }
        })
        .collect();
    Some(SelectedSchema { fields })
}

fn parse_dbd(source: &str) -> (HashMap<String, ValueKind>, Vec<Layout>) {
    let mut column_kinds = HashMap::new();
    let mut layouts = Vec::new();
    let mut current_layout: Option<Layout> = None;
    let mut in_columns = false;

    for raw_line in source.lines() {
        let line = raw_line.split("//").next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("COMMENT ") {
            continue;
        }
        if line.eq_ignore_ascii_case("COLUMNS") {
            in_columns = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("LAYOUT ") {
            if let Some(layout) = current_layout.take() {
                layouts.push(layout);
            }
            in_columns = false;
            let hashes = rest
                .split(',')
                .filter_map(|part| u32::from_str_radix(part.trim(), 16).ok())
                .collect();
            current_layout = Some(Layout {
                hashes,
                builds: Vec::new(),
                fields: Vec::new(),
                valid: true,
            });
            continue;
        }
        if in_columns {
            if let Some((kind, name)) = parse_column_line(line) {
                column_kinds.insert(name, kind);
            }
            continue;
        }
        if let Some(build_line) = line.strip_prefix("BUILD ") {
            if let Some(layout) = current_layout.as_mut() {
                layout.builds.extend(parse_builds(build_line));
            }
            continue;
        }
        if let Some(layout) = current_layout.as_mut() {
            if let Some(field) = parse_layout_field(line, &column_kinds) {
                layout.fields.push(field);
            } else {
                layout.valid = false;
            }
        }
    }
    if let Some(layout) = current_layout {
        layouts.push(layout);
    }
    (column_kinds, layouts)
}

fn parse_column_line(line: &str) -> Option<(ValueKind, String)> {
    let mut parts = line.split_whitespace();
    let raw_kind = parts.next()?;
    let raw_name = parts.next()?;
    let (kind, _) = parse_kind_and_width(raw_kind);
    let name = normalize_name(raw_name).0;
    Some((kind, name))
}

fn parse_layout_field(
    line: &str,
    column_kinds: &HashMap<String, ValueKind>,
) -> Option<SchemaField> {
    let raw_name = line.split_whitespace().next()?;
    if let Some((_, array)) = raw_name.rsplit_once('[') {
        let count = array.strip_suffix(']')?.parse::<usize>().ok()?;
        if count == 0 || count > 4096 {
            return None;
        }
    }
    if raw_name.starts_with('$')
        && raw_name
            .split('$')
            .nth(1)?
            .split(',')
            .any(|tag| !matches!(tag, "noninline" | "id" | "relation"))
    {
        return None;
    }
    let (name, count) = normalize_name(raw_name);
    if name.is_empty() {
        return None;
    }
    let column_kind = column_kinds.get(&name)?.clone();
    let (kind, width_hint) = if let Some((_, annotation)) = raw_name.split_once('<') {
        let annotation = annotation.split('>').next().unwrap_or_default();
        if let Some((kind, width)) = parse_numeric_annotation(annotation) {
            (kind, Some(width))
        } else {
            return None;
        }
    } else {
        (column_kind, None)
    };
    Some(SchemaField {
        name,
        kind,
        width_hint,
        count,
        noninline: raw_name.starts_with('$')
            && raw_name
                .split('$')
                .nth(1)
                .is_some_and(|tags| tags.split(',').any(|tag| tag == "noninline")),
        id: raw_name.starts_with('$')
            && raw_name
                .split('$')
                .nth(1)
                .is_some_and(|tags| tags.split(',').any(|tag| tag == "id")),
        relation: raw_name.starts_with('$')
            && raw_name
                .split('$')
                .nth(1)
                .is_some_and(|tags| tags.split(',').any(|tag| tag == "relation")),
    })
}

fn normalize_name(raw: &str) -> (String, usize) {
    let without_tags = if raw.starts_with('$') {
        raw.rsplit_once('$').map(|(_, name)| name).unwrap_or(raw)
    } else {
        raw
    };
    let without_optional = without_tags.trim_end_matches('?');
    let (name_with_type, count) = if let Some((name, array)) = without_optional.rsplit_once('[') {
        let count = array
            .strip_suffix(']')
            .and_then(|count| count.parse().ok())
            .filter(|count| *count > 0 && *count <= 4096)
            .unwrap_or(1);
        (name, count)
    } else {
        (without_optional, 1)
    };
    let name = name_with_type
        .split('<')
        .next()
        .unwrap_or_default()
        .trim_end_matches('?');
    (name.to_owned(), count)
}

fn parse_kind_and_width(raw: &str) -> (ValueKind, Option<u8>) {
    if let Some((kind, width)) = parse_numeric_annotation(raw) {
        return (kind, Some(width));
    }
    let base = raw.split('<').next().unwrap_or(raw).to_ascii_lowercase();
    let kind = match base.as_str() {
        "string" | "locstring" => ValueKind::String,
        "float" | "float32" => ValueKind::Float,
        "uint" | "uint32" | "unsigned" => ValueKind::Integer { signed: false },
        "u8" | "uint8" | "byte" => ValueKind::Integer { signed: false },
        "u16" | "uint16" => ValueKind::Integer { signed: false },
        "u64" | "uint64" => ValueKind::Integer { signed: false },
        _ => ValueKind::Integer { signed: true },
    };
    (kind, None)
}

fn parse_numeric_annotation(raw: &str) -> Option<(ValueKind, u8)> {
    let raw = raw.trim().to_ascii_lowercase();
    if raw == "float" || raw == "f32" || raw == "f64" {
        return Some((ValueKind::Float, if raw == "f64" { 64 } else { 32 }));
    }
    let (signed, width) = if let Some(width) = raw.strip_prefix('u') {
        (false, width)
    } else if let Some(width) = raw.strip_prefix('i') {
        (true, width)
    } else {
        (true, raw.as_str())
    };
    let width = width.parse::<u8>().ok()?;
    if !matches!(width, 1..=64) {
        return None;
    }
    Some((ValueKind::Integer { signed }, width))
}

fn parse_builds(line: &str) -> Vec<(u32, u32)> {
    line.split(',')
        .filter_map(|build| {
            let build = build.trim();
            let (first, last) = build.split_once('-').unwrap_or((build, build));
            let first = first.trim().split('.').next_back()?.parse().ok()?;
            let last = last.trim().split('.').next_back()?.parse().ok()?;
            (first <= last).then_some((first, last))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DBD: &str = r#"COLUMNS
int ID
string Directory
locstring MapName_lang
float MinimapIconScale

LAYOUT 1234ABCD
BUILD 10.2.5.52432, 10.2.5.53584
$noninline,id$ID<32>
Directory
MapName_lang
MinimapIconScale

LAYOUT 9876ABCD
BUILD 11.0.0.54464
$noninline,id$ID<u16>
Directory
"#;

    #[test]
    fn schema_selection_prefers_layout_hash_and_keeps_real_types() {
        let selected = select_schema(DBD, Some(54464), 0x1234_abcd).unwrap();
        assert_eq!(selected.fields.len(), 4);
        assert_eq!(selected.fields[0].name, "ID");
        assert_eq!(selected.fields[1].kind, ValueKind::String);
        assert_eq!(selected.fields[2].kind, ValueKind::String);
        assert_eq!(selected.fields[3].kind, ValueKind::Float);
    }

    #[test]
    fn schema_selection_uses_build_when_layout_is_unknown() {
        let selected = select_schema(DBD, Some(54464), 0xfeed_beef).unwrap();
        assert_eq!(selected.fields.len(), 2);
        assert_eq!(selected.fields[0].width_hint, Some(16));
    }

    #[test]
    fn array_and_optional_names_are_normalized() {
        assert_eq!(normalize_name("Flags<32>[3]"), ("Flags".to_owned(), 3));
        assert_eq!(normalize_name("Name_lang?"), ("Name_lang".to_owned(), 1));
    }

    #[test]
    fn unsafe_table_names_are_rejected_before_lookup() {
        assert!(load_schema("../Map", None, 0, None, true).is_none());
    }

    #[test]
    fn build_ranges_match_middle_without_expansion() {
        let source = "COLUMNS\nint ID\n\nLAYOUT 12345678\nBUILD 1.2.3.100-1.2.3.200\n$id$ID<32>\n";
        for build in [100, 150, 200] {
            assert!(select_schema(source, Some(build), 0).is_some());
        }
        for build in [99, 201] {
            assert!(select_schema(source, Some(build), 0).is_none());
        }
        assert_eq!(
            parse_builds("1.2.3.0-1.2.3.4294967295"),
            vec![(0, u32::MAX)]
        );
    }

    #[test]
    fn invalid_arrays_annotations_and_unknown_columns_reject_schema() {
        for field in [
            "ID<32>[0]",
            "ID<32>[4097]",
            "ID<bogus>",
            "$mystery$ID<32>",
            "Unknown<32>",
        ] {
            let source = format!("COLUMNS\nint ID\n\nLAYOUT 12345678\n{field}\n");
            assert!(
                select_schema(&source, None, 0x12345678).is_none(),
                "{field}"
            );
        }
    }

    #[test]
    fn offline_cache_hit_and_miss_and_oversize_are_bounded() {
        let base = std::env::var_os("WOW_CASC_TEST_SCRATCH")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = base.join(format!("dbd-test-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("Synthetic.dbd");
        store_cache_atomically(&path, DBD.as_bytes()).unwrap();
        assert!(load_schema("Synthetic", None, 0x1234_abcd, Some(&root), true).is_some());
        // Valid missing names must return directly in offline mode.
        assert!(load_schema("Missing", None, 0x1234_abcd, Some(&root), true).is_none());
        assert!(load_schema("Synthetic", None, 0xfeed_beef, Some(&root), true).is_none());
        let oversized = root.join("Oversized.dbd");
        fs::File::create(&oversized)
            .unwrap()
            .set_len(MAX_DBD_BYTES as u64 + 1)
            .unwrap();
        assert!(read_cache(&oversized).is_none());
    }
}
