use base64::{Engine as _, engine::general_purpose::STANDARD};
use clap::{Args, Parser, Subcommand};
use rayon::prelude::*;
use regex::RegexBuilder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use wow_casc::{Storage, data_root, default_listfile, normalize_branch, search_listfile};
use wow_casc_ipc::{DaemonClient, DaemonConfig};

type AnyResult<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Parser)]
#[command(
    name = "wow-casc",
    version,
    about = "World of Warcraft CASC CLI and MCP server"
)]
struct Cli {
    #[arg(long, env = "WOW_CASC_STORAGE", global = true)]
    storage: Option<PathBuf>,
    #[arg(long, global = true)]
    product: Option<String>,
    #[arg(long, global = true)]
    branch: Option<String>,
    #[arg(long, global = true)]
    locale: Option<String>,
    #[arg(long, global = true)]
    no_daemon: bool,
    #[arg(long, global = true)]
    offline: bool,
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Products,
    Info,
    Find(FindArgs),
    Read(ReadArgs),
    Verify(VerifyArgs),
    Blp(ReadArgs),
    Extract(ExtractArgs),
    Grep(GrepArgs),
    Db2(Db2Args),
    Mcp,
    Daemon {
        #[command(subcommand)]
        command: DaemonCommand,
    },
    #[command(hide = true)]
    DaemonServe,
}
#[derive(Subcommand)]
enum DaemonCommand {
    Status,
    Stop,
}
#[derive(Args)]
struct FindArgs {
    #[arg(long)]
    mask: String,
    #[arg(long)]
    listfile: Option<PathBuf>,
    #[arg(long, default_value_t=200, value_parser=clap::value_parser!(u16).range(1..=1000))]
    max_results: u16,
    #[arg(long)]
    verify: bool,
    #[arg(long)]
    only_available: bool,
}
#[derive(Args)]
struct ReadArgs {
    #[arg(long, conflicts_with = "fdid", required_unless_present = "fdid")]
    path: Option<String>,
    #[arg(long, conflicts_with = "path")]
    fdid: Option<u32>,
    #[arg(long)]
    listfile: Option<PathBuf>,
    #[arg(long)]
    output: Option<PathBuf>,
    #[arg(long)]
    force: bool,
    #[arg(long, value_parser=["png"])]
    convert: Option<String>,
    #[arg(long)]
    start_line: Option<usize>,
    #[arg(long)]
    end_line: Option<usize>,
}
#[derive(Args)]
struct VerifyArgs {
    #[arg(long, conflicts_with = "fdid", required_unless_present = "fdid")]
    path: Option<String>,
    #[arg(long, conflicts_with = "path")]
    fdid: Option<u32>,
}
#[derive(Args)]
struct ExtractArgs {
    #[arg(long)]
    path: Vec<String>,
    #[arg(long)]
    fdid: Vec<u32>,
    #[arg(long)]
    manifest: Option<PathBuf>,
    #[arg(long)]
    listfile: Option<PathBuf>,
    #[arg(long)]
    output_dir: PathBuf,
    #[arg(long)]
    force: bool,
}
#[derive(Args)]
struct GrepArgs {
    #[arg(long)]
    pattern: String,
    #[arg(long, default_value = "*")]
    mask: String,
    #[arg(long)]
    listfile: Option<PathBuf>,
    #[arg(long, default_value_t = 0)]
    context: usize,
    #[arg(long, alias = "max-results", default_value_t = 200)]
    max_matches: usize,
    #[arg(long)]
    case_sensitive: bool,
    #[arg(long)]
    literal: bool,
}
#[derive(Args)]
struct Db2Args {
    #[arg(long, conflicts_with = "fdid", required_unless_present = "fdid")]
    path: Option<String>,
    #[arg(long, conflicts_with = "path")]
    fdid: Option<u32>,
    #[arg(long)]
    limit: Option<usize>,
    #[arg(long)]
    filter: Vec<String>,
    #[arg(long)]
    dbd_cache_dir: Option<PathBuf>,
    #[arg(long)]
    listfile: Option<PathBuf>,
    #[arg(long)]
    table: Option<String>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
fn run() -> AnyResult<()> {
    let cli = Cli::parse();
    let config = DaemonConfig::for_current_user("wow-casc-v2")?;
    let client = DaemonClient::new(config.clone());
    match &cli.command {
        Command::Daemon {
            command: DaemonCommand::Status,
        } => {
            let status = client.status()?;
            println!(
                "{}",
                json!({"running":status.running,"uptimeSeconds":status.uptime.map(|v|v.as_secs())})
            );
            return Ok(());
        }
        Command::Daemon {
            command: DaemonCommand::Stop,
        } => {
            println!("{}", json!({"stopped":client.stop()?}));
            return Ok(());
        }
        Command::DaemonServe => {
            let mut engine = Engine::default();
            wow_casc_ipc::serve(
                config.with_request_timeout(Duration::from_secs(60)),
                move |request| engine.handle(request).map_err(|e| e.to_string()),
            )?;
            return Ok(());
        }
        Command::Mcp => return mcp_loop(),
        _ => {}
    }
    let request = cli_request(&cli)?;
    let response = if cli.no_daemon || matches!(cli.command, Command::Products) {
        Engine::default().handle(request)?
    } else {
        DaemonClient::new(
            config
                .with_request_timeout(Duration::from_secs(60))
                .with_startup_timeout(Duration::from_secs(15)),
        )
        .request_or_start(std::env::current_exe()?, ["daemon-serve"], request)?
    };
    if response.get("error").is_some() {
        return Err(response["error"]
            .as_str()
            .unwrap_or("operation failed")
            .to_owned()
            .into());
    }
    if matches!(cli.command, Command::Read(_)) && !cli.json && response.get("text").is_some() {
        print!("{}", response["text"].as_str().unwrap_or_default());
    } else {
        println!("{}", serde_json::to_string(&response)?);
    }
    if response.get("failed").and_then(Value::as_u64).unwrap_or(0) > 0 {
        std::process::exit(1);
    }
    Ok(())
}
fn cli_request(cli: &Cli) -> AnyResult<Value> {
    let storage = cli
        .storage
        .as_ref()
        .ok_or("--storage or WOW_CASC_STORAGE is required")?;
    let branch = cli.branch.as_deref().map(normalize_branch).transpose()?;
    let inferred = match branch.as_deref() {
        Some("forever") => "wowf",
        Some("ptr") => "wowt",
        Some("vanilla") => "wow_classic_era",
        Some("classic" | "tbc" | "wrath" | "cata" | "mists") => "wow_classic",
        _ => "wow",
    };
    let product = cli.product.as_deref().unwrap_or(inferred);
    let payload = match &cli.command {
        Command::Products => json!({"op":"products"}),
        Command::Info => json!({"op":"info"}),
        Command::Find(x) => {
            json!({"op":"find","mask":x.mask,"listfile":x.listfile,"max":x.max_results,"verify":x.verify,"onlyAvailable":x.only_available})
        }
        Command::Read(x) | Command::Blp(x) => {
            if matches!(cli.command, Command::Blp(_)) && x.output.is_none() {
                return Err("blp requires --output".into());
            }
            json!({"op":"read","path":x.path,"fdid":x.fdid,"listfile":x.listfile,"output":x.output,"force":x.force,"convert":if matches!(cli.command, Command::Blp(_)) { Some("png") } else { x.convert.as_deref() },"startLine":x.start_line,"endLine":x.end_line})
        }
        Command::Verify(x) => json!({"op":"verify","path":x.path,"fdid":x.fdid}),
        Command::Extract(x) => {
            json!({"op":"extract","paths":x.path,"fdids":x.fdid,"manifest":x.manifest,"listfile":x.listfile,"outputDir":x.output_dir,"force":x.force})
        }
        Command::Grep(x) => {
            json!({"op":"grep","pattern":x.pattern,"mask":x.mask,"listfile":x.listfile,"context":x.context,"maxMatches":x.max_matches,"caseSensitive":x.case_sensitive,"literal":x.literal})
        }
        Command::Db2(x) => {
            json!({"op":"db2","path":x.path,"fdid":x.fdid,"limit":x.limit,"filter":x.filter,"dbdCacheDir":x.dbd_cache_dir,"listfile":x.listfile,"table":x.table})
        }
        _ => return Err("unexpected command".into()),
    };
    let mut payload = payload.as_object().unwrap().clone();
    let cwd = std::env::current_dir()?;
    for field in ["listfile", "output", "manifest", "outputDir", "dbdCacheDir"] {
        if let Some(value) = payload.get(field).and_then(Value::as_str) {
            let path = Path::new(value);
            if path.is_relative() {
                payload.insert(field.into(), json!(cwd.join(path)));
            }
        }
    }
    let storage = if storage.is_relative() {
        cwd.join(storage)
    } else {
        storage.clone()
    };
    let storage = fs::canonicalize(&storage).unwrap_or(storage);
    payload.insert("storage".into(), json!(storage));
    payload.insert("product".into(), json!(product));
    payload.insert("branch".into(), json!(branch));
    payload.insert("offline".into(), json!(cli.offline));
    payload.insert(
        "locale".into(),
        json!(cli.locale.as_deref().unwrap_or("enUS")),
    );
    Ok(Value::Object(payload))
}
#[derive(Default)]
struct Engine {
    storages: HashMap<String, Storage>,
    finds: HashMap<String, Value>,
}
impl Engine {
    fn storage(&mut self, request: &Value) -> AnyResult<Storage> {
        let root = required(request, "storage")?;
        let product = required(request, "product")?;
        let locale = request["locale"].as_str().unwrap_or("enUS");
        let canonical = data_root(Path::new(root))?;
        let build_stamp = canonical
            .parent()
            .and_then(|p| fs::metadata(p.join(".build.info")).ok())
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let key = format!(
            "{}\0{product}\0{locale}\0{build_stamp}",
            canonical.display()
        );
        if let Some(storage) = self.storages.get(&key) {
            return Ok(storage.clone());
        }
        let storage = Storage::open(Path::new(root), product, Some(locale))?;
        self.storages.insert(key, storage.clone());
        Ok(storage)
    }
    fn handle(&mut self, request: Value) -> AnyResult<Value> {
        let op = required(&request, "op")?;
        if op == "products" {
            return products(Path::new(required(&request, "storage")?));
        }
        let cache_key = if op == "find" {
            let path = listfile(&request)?;
            let meta = fs::metadata(path)?;
            let modified = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let build_modified = data_root(Path::new(required(&request, "storage")?))
                .ok()
                .and_then(|root| root.parent().map(|p| p.join(".build.info")))
                .and_then(|path| fs::metadata(path).ok())
                .and_then(|metadata| metadata.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            Some(format!(
                "{}:{}:{}:{}",
                request,
                meta.len(),
                modified,
                build_modified
            ))
        } else {
            None
        };
        if let Some(value) = cache_key.as_ref().and_then(|key| self.finds.get(key)) {
            return Ok(value.clone());
        }
        if op == "find" && !flag(&request, "verify") && !flag(&request, "onlyAvailable") {
            let value = find(&request, None)?;
            if let Some(key) = cache_key {
                if self.finds.len() >= 64 {
                    self.finds.clear();
                }
                self.finds.insert(key, value.clone());
            }
            return Ok(value);
        }
        let storage = self.storage(&request)?;
        match op {
            "info" => Ok(info(&storage)),
            "find" => {
                let value = find(&request, Some(&storage))?;
                if let Some(key) = cache_key {
                    if self.finds.len() >= 64 {
                        self.finds.clear();
                    }
                    self.finds.insert(key, value.clone());
                }
                Ok(value)
            }
            "read" => read(&request, &storage),
            "verify" => {
                let bytes = read_bytes(&request, &storage)?;
                Ok(
                    json!({"buildNumber":storage.info().build_number,"path":request["path"],"fileDataId":request["fdid"],"available":true,"verification":"readable","size":bytes.len()}),
                )
            }
            "extract" => extract(&request, &storage),
            "grep" => grep(&request, &storage),
            "db2" => db2(&request, &storage),
            _ => Err(format!("unknown operation {op}").into()),
        }
    }
}
fn required<'a>(v: &'a Value, key: &str) -> AnyResult<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{key} is required").into())
}
fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}
fn info(s: &Storage) -> Value {
    let i = s.info();
    json!({"codeName":i.code_name,"buildNumber":i.build_number,"localFileCount":i.local_file_count,"storagePath":i.root,"product":i.product,"locale":i.locale})
}
fn products(root: &Path) -> AnyResult<Value> {
    let data = data_root(root)?;
    let build = data
        .parent()
        .ok_or("storage has no installation parent")?
        .join(".build.info");
    let text = fs::read_to_string(build)?;
    let mut lines = text.lines();
    let header = lines.next().ok_or("empty .build.info")?;
    let columns: Vec<&str> = header
        .split('|')
        .map(|s| s.split('!').next().unwrap_or(s))
        .collect();
    let index = |name: &str| columns.iter().position(|c| c.eq_ignore_ascii_case(name));
    let (product, version, tags) = (
        index("Product").ok_or("missing Product")?,
        index("Version").ok_or("missing Version")?,
        index("Tags"),
    );
    let mut result = Vec::new();
    for row in lines {
        let fields: Vec<&str> = row.split('|').collect();
        let Some(code) = fields.get(product) else {
            continue;
        };
        if code.is_empty() {
            continue;
        }
        let ver = fields.get(version).copied().unwrap_or("");
        let build = ver.rsplit('.').next().and_then(|s| s.parse::<u32>().ok());
        let tag = tags.and_then(|i| fields.get(i)).copied().unwrap_or("");
        let locales = [
            "enUS", "zhCN", "zhTW", "koKR", "frFR", "deDE", "esES", "esMX", "ruRU", "ptBR", "itIT",
            "enGB", "enCN", "enTW", "ptPT",
        ]
        .into_iter()
        .filter(|l| tag.contains(l))
        .collect::<Vec<_>>();
        result.push(json!({"product":code,"version":ver,"buildNumber":build,"locales":locales}));
    }
    Ok(json!({"storagePath":data,"products":result}))
}
fn listfile(v: &Value) -> AnyResult<PathBuf> {
    if let Some(path) = v["listfile"].as_str() {
        return Ok(PathBuf::from(path));
    }
    let root = Path::new(required(v, "storage")?);
    default_listfile(root).ok_or_else(|| "no listfile found; provide --listfile".into())
}
fn find(v: &Value, storage: Option<&Storage>) -> AnyResult<Value> {
    let path = listfile(v)?;
    let mask = required(v, "mask")?;
    let max = v["max"].as_u64().unwrap_or(200).clamp(1, 1000) as usize;
    let branch = v["branch"].as_str();
    let verify = flag(v, "verify") || flag(v, "onlyAvailable");
    let only = flag(v, "onlyAvailable");
    let (mut entries, total) =
        search_listfile(&path, mask, branch, if only { usize::MAX } else { max })?;
    let mut checked = 0;
    let mut readable = 0;
    if verify {
        let storage = storage.ok_or("verification requires storage")?;
        let mut out = Vec::new();
        for mut entry in entries {
            checked += 1;
            let content_check = flag(v, "verifyContent");
            let result = if content_check {
                entry
                    .file_data_id
                    .map_or_else(
                        || storage.read_path(&entry.path),
                        |id| storage.read_fdid(id),
                    )
                    .map(|bytes| bytes.len() as u64)
            } else {
                entry.file_data_id.map_or_else(
                    || storage.verify_path(&entry.path),
                    |id| storage.verify_fdid(id),
                )
            };
            match result {
                Ok(size) => {
                    readable += 1;
                    entry.size = Some(size);
                    entry.available = Some(true);
                    entry.verification = Some(
                        if content_check {
                            "readable"
                        } else {
                            "metadata"
                        }
                        .into(),
                    );
                }
                Err(_) => {
                    entry.available = Some(false);
                    entry.verification = Some(
                        if content_check {
                            "unreadable"
                        } else {
                            "unavailable"
                        }
                        .into(),
                    );
                }
            }
            if !only || entry.available == Some(true) {
                out.push(entry);
            }
            if out.len() >= max {
                break;
            }
        }
        entries = out;
    }
    let returned = entries.len();
    let more = if only {
        checked < total
    } else {
        total > returned
    };
    let files:Vec<Value>=entries.into_iter().map(|e|json!({"name":e.path,"path":e.path,"fileDataId":e.file_data_id,"size":e.size,"available":e.available,"_source":e.source,"verification":e.verification})).collect();
    let build = if let Some(storage) = storage {
        Some(storage.info().build_number)
    } else {
        products(Path::new(required(v, "storage")?))
            .ok()
            .and_then(|p| {
                p["products"]
                    .as_array()
                    .and_then(|rows| {
                        rows.iter()
                            .find(|row| row["product"].as_str() == v["product"].as_str())
                            .and_then(|row| row["buildNumber"].as_u64())
                    })
                    .map(|n| n as u32)
            })
    };
    Ok(
        json!({"buildNumber":build,"count":returned,"returned":returned,"total_count":total,"has_more":more,"pagination":{"offset":0,"limit":max,"returned":returned,"totalCount":total,"hasMore":more},"listfile":{"source":"user-provided","path":path},"method":"mmap-memchr-rayon","listfile_matches":total,"verification":{"requested":verify,"onlyAvailable":only,"checked":checked,"method":if flag(v,"verifyContent") {"content"} else {"metadata"},"metadataAvailable":if flag(v,"verifyContent") {None} else {Some(readable)},"readable":if flag(v,"verifyContent") {Some(readable)} else {None},"unreadable":if flag(v,"verifyContent") {Some(checked-readable)} else {None}},"files":files}),
    )
}
fn read_bytes(v: &Value, s: &Storage) -> AnyResult<Vec<u8>> {
    if let Some(id) = v["fdid"].as_u64() {
        return Ok(s.read_fdid(u32::try_from(id)?)?);
    }
    let path = required(v, "path")?;
    match s.read_path(path) {
        Ok(bytes) => Ok(bytes),
        Err(error) => {
            if let Ok(list) = listfile(v) {
                let (found, _) = search_listfile(&list, path, None, 1)?;
                if let Some(id) = found.first().and_then(|e| e.file_data_id) {
                    return Ok(s.read_fdid(id)?);
                }
            }
            Err(error.into())
        }
    }
}
fn read(v: &Value, s: &Storage) -> AnyResult<Value> {
    let mut bytes = read_bytes(v, s)?;
    if v["convert"].is_string() {
        bytes = wow_casc_codecs::blp::encode_blp_png(&bytes)?;
    }
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let size = bytes.len();
    let path = v["path"].clone();
    let fdid = v["fdid"].clone();
    if let Some(output) = v["output"].as_str() {
        let output_path = Path::new(output);
        let parent = output_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let leaf = output_path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("invalid output filename")?;
        wow_casc::write_extracted(parent, leaf, &bytes, flag(v, "force"))?;
        return Ok(
            json!({"buildNumber":s.info().build_number,"path":path,"fileDataId":fdid,"size":size,"sha256":hash,"outputPath":output}),
        );
    }
    if bytes.iter().take(512).any(|b| *b == 0) {
        return Err("binary content requires --output".into());
    }
    let text = String::from_utf8_lossy(&bytes).to_string();
    let start = v["startLine"].as_u64().unwrap_or(1).max(1) as usize;
    let end = v["endLine"].as_u64().unwrap_or(u64::MAX) as usize;
    let text = if start > 1 || end < usize::MAX {
        text.lines()
            .enumerate()
            .filter(|(i, _)| i + 1 >= start && *i < end)
            .map(|(_, line)| line)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text
    };
    Ok(
        json!({"buildNumber":s.info().build_number,"path":path,"fileDataId":fdid,"size":size,"encoding":"utf8","sha256":hash,"text":text}),
    )
}
fn db2(v: &Value, s: &Storage) -> AnyResult<Value> {
    let id = v["fdid"].as_u64().map(u32::try_from).transpose()?;
    let path = v["path"].as_str();
    let table = v["table"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| {
            path.and_then(|p| Path::new(p).file_stem())
                .and_then(|p| p.to_str())
                .map(str::to_owned)
        })
        .or_else(|| match id {
            Some(1349477) => Some("Map".into()),
            Some(1367868) => Some("MapDifficulty".into()),
            _ => None,
        })
        .ok_or("--table is required for this FileDataID")?;
    let (bytes, complete) = if let Some(id) = id {
        s.read_fdid_partial(id)?
    } else {
        let path = path.ok_or("--path or --fdid required")?;
        match s.read_path_partial(path) {
            Ok(result) => result,
            Err(error) => {
                let list = listfile(v)?;
                let (matches, _) = search_listfile(&list, path, None, 1)?;
                let id = matches.first().and_then(|e| e.file_data_id).ok_or(error)?;
                s.read_fdid_partial(id)?
            }
        }
    };
    let options = wow_casc_codecs::db2::Db2DecodeOptions {
        table_name: table,
        build: Some(s.info().build_number),
        locale: Some(s.info().locale.clone()),
        limit: v["limit"].as_u64().map(|n| n as usize),
        filter: v["filter"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        dbd_cache_dir: v["dbdCacheDir"].as_str().map(PathBuf::from),
        offline: flag(v, "offline"),
    };
    let decoded = wow_casc_codecs::db2::decode_db2(&bytes, &options)?;
    Ok(
        json!({"buildNumber":s.info().build_number,"product":s.info().product,"locale":s.info().locale,"complete":complete,"warning":if complete {None}else{Some("Local file is incomplete. Only accessible records are included.")},"data":decoded}),
    )
}
fn extract(v: &Value, s: &Storage) -> AnyResult<Value> {
    let root = Path::new(required(v, "outputDir")?);
    let mut paths: Vec<String> = v["paths"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if let Some(ids) = v["fdids"].as_array() {
        paths.extend(
            ids.iter()
                .filter_map(Value::as_u64)
                .map(|id| format!("fdid:{id}")),
        );
    }
    if let Some(manifest) = v["manifest"].as_str() {
        paths.extend(
            fs::read_to_string(manifest)?
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with('#'))
                .map(str::to_owned),
        );
    }
    if paths.is_empty() {
        return Err("extract requires --path, --fdid, or --manifest".into());
    }
    let mut files = Vec::new();
    let mut failed = 0;
    for path in paths {
        let result = (|| -> AnyResult<Value> {
            if !path.starts_with("fdid:") {
                wow_casc::validate_output_relative(&path)?;
            }
            let (bytes, relative) = if let Some(id) = path.strip_prefix("fdid:") {
                let id = id.parse::<u32>()?;
                (s.read_fdid(id)?, format!("fdid/{id}"))
            } else {
                let request = json!({"path":path,"storage":v["storage"],"listfile":v["listfile"]});
                (read_bytes(&request, s)?, path.clone())
            };
            let output = wow_casc::write_extracted(root, &relative, &bytes, flag(v, "force"))?;
            Ok(
                json!({"path":path,"success":true,"outputPath":output,"size":bytes.len(),"sha256":format!("{:x}",Sha256::digest(&bytes))}),
            )
        })();
        match result {
            Ok(value) => files.push(value),
            Err(error) => {
                failed += 1;
                files.push(json!({"path":path,"success":false,"size":null,"sha256":null,"error":error.to_string()}));
            }
        }
    }
    Ok(
        json!({"buildNumber":s.info().build_number,"outputDirectory":root,"requested":files.len(),"succeeded":files.len()-failed,"failed":failed,"files":files}),
    )
}
fn grep(v: &Value, s: &Storage) -> AnyResult<Value> {
    let path = listfile(v)?;
    let mask = required(v, "mask")?;
    let (entries, _) = search_listfile(&path, mask, v["branch"].as_str(), usize::MAX)?;
    let pat = required(v, "pattern")?;
    let pattern = if flag(v, "literal") {
        regex::escape(pat)
    } else {
        pat.to_owned()
    };
    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(!flag(v, "caseSensitive"))
        .build()?;
    let limit = v["maxMatches"].as_u64().unwrap_or(200) as usize;
    let context = v["context"].as_u64().unwrap_or(0) as usize;
    let mut hits = Vec::new();
    // Limit in-flight file buffers while preserving listfile order in the result.
    for batch in entries.chunks(8) {
        let matched: Vec<Vec<Value>> = batch.par_iter().map(|entry| {
            let bytes = match s.read_path(&entry.path).or_else(|error| {
                entry.file_data_id.map_or(Err(error), |id| s.read_fdid(id))
            }) {
                Ok(bytes) => bytes,
                Err(_) => return Vec::new(),
            };
            if bytes.iter().take(512).any(|x| *x == 0) {
                return Vec::new();
            }
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            lines.iter().enumerate().filter(|(_, line)| regex.is_match(line)).map(|(idx, line)| {
                json!({"path":entry.path,"line":idx+1,"text":line,"context":lines[idx.saturating_sub(context)..idx.saturating_add(context).saturating_add(1).min(lines.len())],"buildNumber":s.info().build_number})
            }).take(limit).collect()
        }).collect();
        hits.extend(
            matched
                .into_iter()
                .flatten()
                .take(limit.saturating_sub(hits.len())),
        );
        if hits.len() >= limit {
            break;
        }
    }
    Ok(json!({"buildNumber":s.info().build_number,"count":hits.len(),"matches":hits}))
}
struct McpHandle {
    storage: Storage,
    touched: Instant,
}
fn mcp_loop() -> AnyResult<()> {
    let mut stdout = io::stdout();
    let mut handles: HashMap<String, McpHandle> = HashMap::new();
    let mut serial = 0u64;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        handles.retain(|_, h| h.touched.elapsed() < Duration::from_secs(600));
        let line = match receiver.recv_timeout(Duration::from_secs(1)) {
            Ok(line) => line?,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let request: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                writeln!(
                    stdout,
                    "{}",
                    json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}})
                )?;
                stdout.flush()?;
                continue;
            }
        };
        handles.retain(|_, h| h.touched.elapsed() < Duration::from_secs(600));
        if !request.is_object()
            || request.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || request.get("method").and_then(Value::as_str).is_none()
        {
            writeln!(
                stdout,
                "{}",
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid Request"}})
            )?;
            stdout.flush()?;
            continue;
        }
        let id = request.get("id").cloned();
        let Some(id) = id else { continue };
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        let response = match method {
            "initialize" => {
                json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"wow-casc","version":"2.0.0"}}})
            }
            "ping" => json!({"jsonrpc":"2.0","id":id,"result":{}}),
            "tools/list" => json!({"jsonrpc":"2.0","id":id,"result":{"tools":mcp_tools()}}),
            "tools/call" => {
                let args = request
                    .pointer("/params/arguments")
                    .cloned()
                    .unwrap_or(json!({}));
                let name = request
                    .pointer("/params/name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let result = mcp_call(name, &args, &mut handles, &mut serial);
                let content = match result {
                    Ok(value) => {
                        json!({"content":[{"type":"text","text":serde_json::to_string(&value)?}]})
                    }
                    Err(error) => {
                        json!({"isError":true,"content":[{"type":"text","text":format!("Error: {error}")} ]})
                    }
                };
                json!({"jsonrpc":"2.0","id":id,"result":content})
            }
            _ => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}})
            }
        };
        writeln!(stdout, "{}", response)?;
        stdout.flush()?;
    }
    Ok(())
}
fn mcp_tools() -> Vec<Value> {
    vec![
        json!({"name":"casc_open","description":"Open a storage handle","inputSchema":{"type":"object","properties":{"storagePath":{"type":"string"},"product":{"type":"string"},"locale":{"type":"string"}},"required":["storagePath"]}}),
        json!({"name":"casc_find","description":"Find listfile candidates","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"},"mask":{"type":"string"},"listfilePath":{"type":"string"},"maxResults":{"type":"number"},"branch":{"type":"string"},"environment":{"type":"string"},"flavor":{"type":"string"},"productFlavor":{"type":"string"},"clientFlavor":{"type":"string"},"verify":{"type":"boolean"}},"required":["handleId","mask"]}}),
        json!({"name":"casc_read","description":"Read a file","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"},"filePath":{"type":"string"}},"required":["handleId","filePath"]}}),
        json!({"name":"casc_close","description":"Close a handle","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"}},"required":["handleId"]}}),
        json!({"name":"casc_info","description":"Inspect a handle","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"}},"required":["handleId"]}}),
        json!({"name":"casc_grep","description":"Search text in files","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"},"pattern":{"type":"string"},"mask":{"type":"string"},"listfilePath":{"type":"string"},"context":{"type":"integer"},"maxMatches":{"type":"integer"},"caseSensitive":{"type":"boolean"},"literal":{"type":"boolean"}},"required":["handleId","pattern"]}}),
        json!({"name":"casc_db2","description":"Decode a DB2 table","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"},"path":{"type":"string"},"fdid":{"type":"integer"},"table":{"type":"string"},"listfilePath":{"type":"string"},"dbdCacheDir":{"type":"string"},"limit":{"type":"integer"},"filter":{"type":"array","items":{"type":"string"}},"offline":{"type":"boolean"}},"required":["handleId"]}}),
        json!({"name":"casc_extract","description":"Extract paths or FileDataIDs to a directory","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"},"paths":{"type":"array","items":{"type":"string"}},"fdids":{"type":"array","items":{"type":"integer"}},"outputDir":{"type":"string"},"listfilePath":{"type":"string"},"force":{"type":"boolean"}},"required":["handleId","outputDir"]}}),
    ]
}
fn mcp_call(
    name: &str,
    args: &Value,
    handles: &mut HashMap<String, McpHandle>,
    serial: &mut u64,
) -> AnyResult<Value> {
    if !matches!(
        name,
        "casc_open"
            | "casc_close"
            | "casc_info"
            | "casc_read"
            | "casc_find"
            | "casc_grep"
            | "casc_db2"
            | "casc_extract"
    ) {
        return Err(format!("Unknown tool: {name}").into());
    }
    if name == "casc_open" {
        let root = required(args, "storagePath")?;
        let product = args["product"].as_str().unwrap_or("wow");
        let locale = args["locale"].as_str().unwrap_or("enUS");
        let storage = Storage::open(Path::new(root), product, Some(locale))?;
        *serial += 1;
        let id = format!("h{}-{}", std::process::id(), serial);
        let metadata = info(&storage);
        handles.insert(
            id.clone(),
            McpHandle {
                storage,
                touched: Instant::now(),
            },
        );
        return Ok(
            json!({"handleId":id,"localFileCount":metadata["localFileCount"],"codeName":metadata["codeName"],"buildNumber":metadata["buildNumber"],"ttlMinutes":10,"listfile":"local listfile","hint":"Use this handleId with casc_find and casc_read. Call casc_close when done, or handle auto-expires."}),
        );
    }
    let id = required(args, "handleId")?;
    if name == "casc_close" {
        return Ok(if handles.remove(id).is_some() {
            json!({"closed":true,"handleId":id})
        } else {
            json!({"closed":false,"note":format!("Handle {id} not found. It may have already expired or been closed.")})
        });
    }
    let handle=handles.get_mut(id).ok_or_else(||format!("Unknown handleId: {id}. The handle may have expired (TTL: 10 min). Call casc_open first to create a new handle."))?;
    handle.touched = Instant::now();
    match name {
        "casc_info" => Ok(info(&handle.storage)),
        "casc_grep" => {
            let req = json!({"storage":handle.storage.info().root,"pattern":required(args,"pattern")?,"mask":args["mask"].as_str().unwrap_or("*"),"listfile":args["listfilePath"],"context":args["context"],"maxMatches":args["maxMatches"],"caseSensitive":args["caseSensitive"],"literal":args["literal"]});
            grep(&req, &handle.storage)
        }
        "casc_db2" => {
            let req = json!({"storage":handle.storage.info().root,"path":args["path"],"fdid":args["fdid"],"table":args["table"],"listfile":args["listfilePath"],"dbdCacheDir":args["dbdCacheDir"],"limit":args["limit"],"filter":args["filter"],"offline":args["offline"]});
            db2(&req, &handle.storage)
        }
        "casc_extract" => {
            let req = json!({"storage":handle.storage.info().root,"paths":args["paths"],"fdids":args["fdids"],"outputDir":required(args,"outputDir")?,"listfile":args["listfilePath"],"force":args["force"]});
            extract(&req, &handle.storage)
        }
        "casc_read" => {
            let path = required(args, "filePath")?;
            let bytes = handle.storage.read_path(path)?;
            let size = bytes.len();
            if !bytes.iter().take(512).any(|x| *x == 0) {
                let text = String::from_utf8_lossy(&bytes);
                let truncated = size > 100 * 1024;
                let text = if truncated {
                    String::from_utf16_lossy(
                        &text.encode_utf16().take(100 * 1024).collect::<Vec<_>>(),
                    )
                } else {
                    text.into_owned()
                };
                let mut result = json!({"path":path,"size":size,"encoding":"utf8","text":text});
                if truncated {
                    result["truncated"] = json!(true);
                    result["fullSize"] = json!(size);
                    result["hint"] = json!(format!(
                        "File truncated ({size} bytes total, showing first {} bytes). This is a text file. Use Grep on cached data instead of re-reading, or request specific sections.",
                        100 * 1024
                    ));
                }
                Ok(result)
            } else {
                let encoded = STANDARD.encode(&bytes);
                let truncated = size > 500 * 1024;
                let mut result = json!({"path":path,"size":size,"encoding":"base64","data":if truncated{&encoded[..(500*1024*4/3).min(encoded.len())]}else{&encoded}});
                if truncated {
                    result["truncated"] = json!(true);
                    result["fullSize"] = json!(size);
                    result["hint"] = json!(format!(
                        "Binary file truncated ({size} bytes total). For large binary files, consider if you really need the full content."
                    ));
                }
                Ok(result)
            }
        }
        "casc_find" => {
            let mut branch = None;
            for key in [
                "branch",
                "environment",
                "flavor",
                "productFlavor",
                "clientFlavor",
            ] {
                if let Some(value) = args[key].as_str() {
                    let normalized = normalize_branch(value)?;
                    if branch
                        .as_ref()
                        .is_some_and(|previous| previous != &normalized)
                    {
                        return Err("Conflicting branch filters".into());
                    }
                    branch = Some(normalized);
                }
            }
            let req = json!({"storage":handle.storage.info().root,"mask":required(args,"mask")?,"listfile":args["listfilePath"],"max":args["maxResults"],"branch":branch,"verify":args["verify"],"verifyContent":true});
            find(&req, Some(&handle.storage))
        }
        _ => Err(format!("Unknown tool: {name}").into()),
    }
}
