use base64::{Engine as _, engine::general_purpose::STANDARD};
use clap::{Args, Parser, Subcommand};
use rayon::prelude::*;
use regex::RegexBuilder;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use wow_casc::{Listfile, Storage, data_root, normalize_branch, search_listfile};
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
    #[arg(long, value_parser=["png"])]
    convert: Option<String>,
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
#[derive(Default)]
struct ResponseStatus {
    error: Option<Value>,
    failed: Option<Value>,
}
impl<'de> serde::Deserialize<'de> for ResponseStatus {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StatusVisitor;
        impl<'de> serde::de::Visitor<'de> for StatusVisitor {
            type Value = ResponseStatus;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a response object")
            }
            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                mut map: M,
            ) -> Result<Self::Value, M::Error> {
                let mut status = ResponseStatus::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "error" => status.error = Some(map.next_value()?),
                        "failed" => status.failed = Some(map.next_value()?),
                        _ => {
                            map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(status)
            }
        }
        deserializer.deserialize_map(StatusVisitor)
    }
}
fn raw_response_status(raw: &str) -> AnyResult<ResponseStatus> {
    if raw.trim_start().starts_with('{') {
        Ok(serde_json::from_str(raw)?)
    } else {
        let value: Value = serde_json::from_str(raw)?;
        Ok(ResponseStatus {
            error: value.get("error").cloned(),
            failed: value.get("failed").cloned(),
        })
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
        Command::Mcp => return mcp_loop(cli.offline),
        _ => {}
    }
    let mut request = cli_request(&cli)?;
    if matches!(cli.command, Command::Find(_) | Command::Grep(_)) {
        let supplied = request["listfile"].is_string();
        let resolved = listfile(&request)?;
        let source = if supplied {
            "user-provided"
        } else if listfile_cache_path().as_deref() == Some(resolved.as_path()) {
            "auto-downloaded"
        } else {
            "local"
        };
        request["listfile"] = json!(resolved);
        request["listfileSource"] = json!(source);
    }
    if cli.json && !cli.no_daemon && !matches!(cli.command, Command::Products) {
        let response = DaemonClient::new(
            config
                .with_request_timeout(Duration::from_secs(60))
                .with_startup_timeout(Duration::from_secs(15)),
        )
        .request_or_start_raw(std::env::current_exe()?, ["daemon-serve"], request)?;
        let status = raw_response_status(response.get())?;
        if let Some(error) = status.error {
            return Err(error
                .as_str()
                .unwrap_or("operation failed")
                .to_owned()
                .into());
        }
        println!("{}", response.get());
        if status.failed.as_ref().and_then(Value::as_u64).unwrap_or(0) > 0 {
            std::process::exit(1);
        }
        return Ok(());
    }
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
    if cli.product.is_some()
        && branch.is_some()
        && matches!(
            product,
            "wow" | "wowf" | "wowt" | "wow_classic" | "wow_classic_era"
        )
        && product != inferred
    {
        return Err(format!("product {product} conflicts with selected branch").into());
    }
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
            json!({"op":"extract","paths":x.path,"fdids":x.fdid,"manifest":x.manifest,"listfile":x.listfile,"outputDir":x.output_dir,"force":x.force,"convert":x.convert})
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
    payload.insert("cwd".into(), json!(cwd));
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
    listfile: Option<std::sync::Arc<Listfile>>,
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
            .map(|d| d.as_nanos());
        let Some(build_stamp) = build_stamp else {
            return Ok(Storage::open(Path::new(root), product, Some(locale))?);
        };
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
    fn listfile(&mut self, path: &Path) -> AnyResult<std::sync::Arc<Listfile>> {
        if let Some(list) = &self.listfile
            && list.is_current(path)
        {
            return Ok(list.clone());
        }
        let list = std::sync::Arc::new(Listfile::open(path)?);
        self.finds.clear();
        self.listfile = Some(list.clone());
        Ok(list)
    }
    fn handle(&mut self, request: Value) -> AnyResult<Value> {
        let op = required(&request, "op")?;
        if op == "products" {
            return products(Path::new(required(&request, "storage")?));
        }
        let mapped = if op == "find" || op == "grep" {
            Some(self.listfile(&listfile(&request)?)?)
        } else {
            None
        };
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
            let value = find(&request, None, mapped.as_deref())?;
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
                let value = find(&request, Some(&storage), mapped.as_deref())?;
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
            "grep" => grep(&request, &storage, mapped.as_deref()),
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
        let path = PathBuf::from(path);
        if !path.is_file() {
            return Err(format!("listfile not found: {}", path.display()).into());
        }
        return Ok(path);
    }
    let root = Path::new(required(v, "storage")?);
    let local = root.join("community-listfile.csv");
    if local.is_file() {
        return Ok(local);
    }
    let caller = v["cwd"]
        .as_str()
        .map(PathBuf::from)
        .unwrap_or(std::env::current_dir()?);
    let local = caller.join("community-listfile.csv");
    if local.is_file() {
        return Ok(local);
    }
    let cache =
        listfile_cache_path().ok_or("no user cache directory available; provide --listfile")?;
    if let Some(parent) = cache.parent().filter(|p| p.exists()) {
        validate_cache_directory(parent)?;
    }
    if cached_listfile_valid(&cache) {
        return Ok(cache);
    }
    if flag(v, "offline") {
        return Err("offline and no cached listfile; provide --listfile".into());
    }
    download_listfile(&cache)?;
    Ok(cache)
}

fn listfile_cache_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".cache")))
    };
    base.map(|p| p.join("wow-casc").join("community-listfile.csv"))
}

fn cached_listfile_valid(path: &Path) -> bool {
    fs::symlink_metadata(path).ok().is_some_and(|m| {
        let valid = m.is_file()
            && !m.file_type().is_symlink()
            && m.len() >= 1024
            && m.len() <= 1024 * 1024 * 1024;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            valid && m.file_attributes() & 0x400 == 0
        }
        #[cfg(not(windows))]
        {
            valid
        }
    })
}

fn validate_cache_directory(path: &Path) -> AnyResult<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("unsafe listfile cache directory".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("unsafe listfile cache directory".into());
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o022 != 0 {
            return Err(
                "listfile cache directory must be user-owned and not writable by others".into(),
            );
        }
    }
    Ok(())
}

fn download_listfile(cache: &Path) -> AnyResult<()> {
    const URL: &str =
        "https://github.com/wowdev/wow-listfile/releases/latest/download/community-listfile.csv";
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .max_response_header_size(16 * 1024)
        .build()
        .new_agent();
    let mut response = agent.get(URL).header("User-Agent", "wow-casc/2.0").call()?;
    let expected = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    store_listfile(cache, response.body_mut().as_reader(), expected)
}

fn store_listfile(cache: &Path, reader: impl Read, expected: Option<u64>) -> AnyResult<()> {
    const MAX: u64 = 1024 * 1024 * 1024;
    let parent = cache.parent().ok_or("invalid listfile cache path")?;
    fs::create_dir_all(parent)?;
    validate_cache_directory(parent)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let temp = parent.join(format!(".listfile-{}-{nonce}.tmp", std::process::id()));
    let result = (|| -> AnyResult<()> {
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        if expected.is_some_and(|n| !(1024..=MAX).contains(&n)) {
            return Err("invalid listfile download size".into());
        }
        let count = io::copy(&mut reader.take(MAX + 1), &mut output)?;
        if !(1024..=MAX).contains(&count) || expected.is_some_and(|n| n != count) {
            return Err("invalid or incomplete listfile download".into());
        }
        output.sync_all()?;
        drop(output);
        let mut sample = Vec::new();
        fs::File::open(&temp)?.take(4096).read_to_end(&mut sample)?;
        if !String::from_utf8_lossy(&sample).lines().any(|line| {
            line.split_once(';').is_some_and(|(id, path)| {
                id.trim().parse::<u32>().is_ok() && !path.trim().is_empty()
            })
        }) {
            return Err("download is not a valid community listfile".into());
        }
        match fs::hard_link(&temp, cache) {
            Ok(()) => Ok(()),
            Err(_) if cached_listfile_valid(cache) => Ok(()),
            Err(error) => Err(error.into()),
        }
    })();
    if temp.exists() {
        let _ = fs::remove_file(&temp);
    }
    result
}
fn find(v: &Value, storage: Option<&Storage>, cached: Option<&Listfile>) -> AnyResult<Value> {
    let path = listfile(v)?;
    let mask = required(v, "mask")?;
    let max = v["max"].as_u64().unwrap_or(200).clamp(1, 1000) as usize;
    let branch = v["branch"].as_str();
    let verify = flag(v, "verify") || flag(v, "onlyAvailable");
    let only = flag(v, "onlyAvailable");
    let mut entries = Vec::new();
    let mut checked = 0;
    let mut readable = 0;
    let storage = if verify {
        Some(storage.ok_or("verification requires storage")?)
    } else {
        storage
    };
    let owned;
    let list = if let Some(cached) = cached {
        cached
    } else {
        owned = Listfile::open(&path)?;
        &owned
    };
    let total = list.visit_batches(mask, branch, |batch| {
        if !verify {
            entries.extend(batch.into_iter().take(max.saturating_sub(entries.len())));
            return entries.len() < max;
        }
        let storage = storage.expect("validated storage");
        let out = &mut entries;
        for mut entry in batch {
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
                return false;
            }
        }
        true
    })?;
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
        json!({"buildNumber":build,"count":returned,"returned":returned,"total_count":total,"has_more":more,"pagination":{"offset":0,"limit":max,"returned":returned,"totalCount":total,"hasMore":more},"listfile":{"source":v["listfileSource"].as_str().unwrap_or(if v["listfile"].is_string() {"user-provided"} else if listfile_cache_path().as_deref() == Some(path.as_path()) {"auto-downloaded"} else {"local"}),"path":path},"method":"mmap-memchr-rayon","listfile_matches":total,"verification":{"requested":verify,"onlyAvailable":only,"checked":checked,"method":if flag(v,"verifyContent") {"content"} else {"metadata"},"metadataAvailable":if flag(v,"verifyContent") {None} else {Some(readable)},"readable":if flag(v,"verifyContent") {Some(readable)} else {None},"unreadable":if flag(v,"verifyContent") {Some(checked-readable)} else {None}},"files":files}),
    )
}
fn read_bytes(v: &Value, s: &Storage) -> AnyResult<Vec<u8>> {
    if let Some(id) = v["fdid"].as_u64() {
        return Ok(s.read_fdid(u32::try_from(id)?)?);
    }
    let path = exact_path(required(v, "path")?)?;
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
fn exact_path(path: &str) -> AnyResult<&str> {
    if path.contains(['*', '?']) {
        return Err("wildcards are not permitted in an exact path".into());
    }
    Ok(path)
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
fn db2_table_name(explicit: Option<&str>, path: Option<&str>, id: Option<u32>) -> Option<String> {
    explicit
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
}
fn db2(v: &Value, s: &Storage) -> AnyResult<Value> {
    let id = v["fdid"].as_u64().map(u32::try_from).transpose()?;
    let path = v["path"].as_str();
    let table = db2_table_name(v["table"].as_str(), path, id).unwrap_or_default();
    let (bytes, complete) = if let Some(id) = id {
        s.read_fdid_cached(id, 256 * 1024 * 1024, true)?
    } else {
        let path = exact_path(path.ok_or("--path or --fdid required")?)?;
        match s.read_path_cached(path, 256 * 1024 * 1024, true) {
            Ok(result) => result,
            Err(error) => {
                let list = listfile(v)?;
                let (matches, _) = search_listfile(&list, path, None, 1)?;
                let id = matches.first().and_then(|e| e.file_data_id).ok_or(error)?;
                s.read_fdid_cached(id, 256 * 1024 * 1024, true)?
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
    let mut decoded = wow_casc_codecs::db2::decode_db2(&bytes, &options)?;
    if options.table_name.is_empty()
        && let (Some(id), Some(object)) = (id, decoded.as_object_mut())
    {
        object.insert("table".into(), json!(format!("FDID_{id}")));
    }
    let mut response = json!({"buildNumber":s.info().build_number,"product":s.info().product,"locale":s.info().locale,"complete":complete,"warning":if complete {None}else{Some("Local file is incomplete. Only accessible records are included.")}});
    response["data"] = decoded;
    Ok(response)
}
fn extract_output_name(relative: &str, convert: bool) -> AnyResult<String> {
    wow_casc::validate_output_relative(relative)?;
    if !convert {
        return Ok(relative.to_owned());
    }
    Ok(Path::new(relative)
        .with_extension("png")
        .to_str()
        .ok_or("invalid output filename")?
        .to_owned())
}
fn extract(v: &Value, s: &Storage) -> AnyResult<Value> {
    let convert = match v.get("convert") {
        None | Some(Value::Null) => false,
        Some(Value::String(value)) if value == "png" => true,
        _ => return Err("convert must be png".into()),
    };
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
                let request = json!({"path":path,"storage":v["storage"],"listfile":v["listfile"],"offline":v["offline"],"cwd":v["cwd"]});
                (read_bytes(&request, s)?, path.clone())
            };
            let relative = extract_output_name(&relative, convert)?;
            let bytes = if convert {
                wow_casc_codecs::blp::encode_blp_png(&bytes)?
            } else {
                bytes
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
fn grep(v: &Value, s: &Storage, cached: Option<&Listfile>) -> AnyResult<Value> {
    let path = listfile(v)?;
    let mask = required(v, "mask")?;
    let pat = required(v, "pattern")?;
    let pattern = if flag(v, "literal") {
        regex::escape(pat)
    } else {
        pat.to_owned()
    };
    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(!flag(v, "caseSensitive"))
        .build()?;
    let limit = v["maxMatches"].as_u64().unwrap_or(200);
    let context = v["context"].as_u64().unwrap_or(0);
    if limit > 10_000 || context > 50 {
        return Err("grep supports at most 10000 matches and 50 context lines".into());
    }
    let limit = limit as usize;
    let context = context as usize;
    let mut hits = Vec::new();
    let mut used = 0usize;
    let mut truncated = false;
    let mut skipped = 0usize;
    const RESULT_BUDGET: usize = 4 * 1024 * 1024;
    // Limit in-flight file buffers while preserving listfile order in the result.
    let owned;
    let list = if let Some(cached) = cached {
        cached
    } else {
        owned = Listfile::open(&path)?;
        &owned
    };
    list.visit_batches(mask, v["branch"].as_str(), |batch| {
        if hits.len() >= limit || used >= RESULT_BUDGET {
            truncated = true;
            return false;
        }
        let budget = ((RESULT_BUDGET - used) / batch.len()).min(512 * 1024);
        let matched: Vec<(Vec<Value>, usize, bool, bool)> = batch
            .par_iter()
            .map(|entry| {
                let bytes = match entry.file_data_id.map_or_else(
                    || s.read_path_cached(&entry.path, 16 * 1024 * 1024, false),
                    |id| s.read_fdid_cached(id, 16 * 1024 * 1024, false),
                ) {
                    Ok((bytes, _)) => bytes,
                    Err(_) => return (Vec::new(), 0, false, true),
                };
                if bytes.iter().take(512).any(|x| *x == 0) {
                    return (Vec::new(), 0, false, true);
                }
                let text = String::from_utf8_lossy(&bytes);
                let (values, consumed, cut) = grep_text(
                    &text,
                    &entry.path,
                    s.info().build_number,
                    &regex,
                    context,
                    limit,
                    budget,
                );
                (values, consumed, cut, false)
            })
            .collect();
        for (values, consumed, cut, was_skipped) in matched {
            used = used.saturating_add(consumed);
            truncated |= cut;
            skipped += usize::from(was_skipped);
            hits.extend(values.into_iter().take(limit.saturating_sub(hits.len())));
        }
        let keep_going = hits.len() < limit && used < RESULT_BUDGET;
        if !keep_going {
            truncated = true;
        }
        keep_going
    })?;
    Ok(
        json!({"buildNumber":s.info().build_number,"count":hits.len(),"matches":hits,"truncated":truncated,"skippedFiles":skipped}),
    )
}

fn grep_text(
    text: &str,
    path: &str,
    build: u32,
    regex: &regex::Regex,
    context: usize,
    limit: usize,
    budget: usize,
) -> (Vec<Value>, usize, bool) {
    let lines: Vec<&str> = text.lines().take(100_001).collect();
    if lines.len() > 100_000 {
        return (Vec::new(), 0, true);
    }
    let mut hits = Vec::new();
    let mut used = 0usize;
    for (idx, line) in lines
        .iter()
        .enumerate()
        .filter(|(_, line)| regex.is_match(line))
    {
        if hits.len() >= limit {
            return (hits, used, true);
        }
        let context_lines = &lines[idx.saturating_sub(context)
            ..idx
                .saturating_add(context)
                .saturating_add(1)
                .min(lines.len())];
        let cost = context_lines
            .iter()
            .fold(path.len().saturating_add(line.len()), |sum, value| {
                sum.saturating_add(value.len())
            })
            .saturating_mul(6)
            .saturating_add(1024);
        if line.len() > 64 * 1024
            || context_lines.iter().any(|line| line.len() > 64 * 1024)
            || cost > budget.saturating_sub(used)
        {
            return (hits, used, true);
        }
        hits.push(json!({"path":path,"line":idx+1,"text":line,"context":context_lines,"buildNumber":build}));
        used += cost;
    }
    (hits, used, false)
}
struct McpHandle {
    storage: Storage,
    touched: Instant,
}
const MCP_MAX_FRAME: usize = 1024 * 1024;
fn read_mcp_frame(input: &mut impl BufRead) -> io::Result<Option<Option<Vec<u8>>>> {
    let mut bytes = Vec::new();
    let count = (&mut *input)
        .take((MCP_MAX_FRAME + 1) as u64)
        .read_until(b'\n', &mut bytes)?;
    if count == 0 {
        return Ok(None);
    }
    if bytes.len() > MCP_MAX_FRAME {
        if bytes.last() != Some(&b'\n') {
            loop {
                let buf = input.fill_buf()?;
                if buf.is_empty() {
                    break;
                }
                let end = memchr::memchr(b'\n', buf).map(|i| i + 1);
                let consumed = end.unwrap_or(buf.len());
                input.consume(consumed);
                if end.is_some() {
                    break;
                }
            }
        }
        return Ok(Some(None));
    }
    Ok(Some(Some(bytes)))
}

fn valid_tool_arguments(name: &str, args: &Value) -> bool {
    let Some(object) = args.as_object() else {
        return false;
    };
    let Some(tool) = mcp_tools().into_iter().find(|tool| tool["name"] == name) else {
        return false;
    };
    if tool["inputSchema"]["required"]
        .as_array()
        .is_some_and(|required| {
            required
                .iter()
                .any(|key| key.as_str().is_none_or(|key| !object.contains_key(key)))
        })
    {
        return false;
    }
    let properties = &tool["inputSchema"]["properties"];
    let valid = object
        .iter()
        .all(|(key, value)| match properties[key]["type"].as_str() {
            Some("string") => value.is_string(),
            Some("boolean") => value.is_boolean(),
            Some("integer") => value.as_u64().is_some(),
            Some("number") => value.is_number(),
            Some("array") => value.as_array().is_some_and(|values| {
                values
                    .iter()
                    .all(|item| match properties[key]["items"]["type"].as_str() {
                        Some("string") => item.is_string(),
                        Some("integer") => item.as_u64().is_some(),
                        _ => true,
                    })
            }),
            _ => true,
        });
    valid
        && (name != "casc_db2" || (object.contains_key("path") ^ object.contains_key("fdid")))
        && (name != "casc_extract"
            || object
                .get("convert")
                .is_none_or(|value| value.as_str() == Some("png")))
}

fn mcp_loop(offline: bool) -> AnyResult<()> {
    let mut stdout = io::stdout();
    let mut handles: HashMap<String, McpHandle> = HashMap::new();
    let mut serial = 0u64;
    let (sender, receiver) = std::sync::mpsc::sync_channel(4);
    std::thread::spawn(move || {
        let stdin = io::stdin();
        let mut input = stdin.lock();
        loop {
            match read_mcp_frame(&mut input) {
                Ok(Some(frame)) => {
                    if sender.send(Ok(frame)).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    let _ = sender.send(Err(error));
                    break;
                }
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
        let Some(line) = line else {
            writeln!(
                stdout,
                "{}",
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Request exceeds size limit"}})
            )?;
            stdout.flush()?;
            continue;
        };
        let request: Value = match serde_json::from_slice(&line) {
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
            || request
                .get("id")
                .is_some_and(|id| !(id.is_null() || id.is_string() || id.is_number()))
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
        if request
            .get("params")
            .is_some_and(|params| !params.is_object() && !params.is_array())
        {
            writeln!(
                stdout,
                "{}",
                json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"Invalid params"}})
            )?;
            stdout.flush()?;
            continue;
        }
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
                if !request["params"].is_object() || !valid_tool_arguments(name, &args) {
                    writeln!(
                        stdout,
                        "{}",
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"Invalid tool or arguments"}})
                    )?;
                    stdout.flush()?;
                    continue;
                }
                let result = mcp_call(name, &args, &mut handles, &mut serial, offline);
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
        json!({"name":"casc_extract","description":"Extract paths or FileDataIDs to a directory","inputSchema":{"type":"object","properties":{"handleId":{"type":"string"},"paths":{"type":"array","items":{"type":"string"}},"fdids":{"type":"array","items":{"type":"integer"}},"outputDir":{"type":"string"},"listfilePath":{"type":"string"},"force":{"type":"boolean"},"convert":{"type":"string","enum":["png"]}},"required":["handleId","outputDir"]}}),
    ]
}
fn mcp_call(
    name: &str,
    args: &Value,
    handles: &mut HashMap<String, McpHandle>,
    serial: &mut u64,
    offline: bool,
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
            let req = json!({"storage":handle.storage.info().root,"pattern":required(args,"pattern")?,"mask":args["mask"].as_str().unwrap_or("*"),"listfile":args["listfilePath"],"context":args["context"],"maxMatches":args["maxMatches"],"caseSensitive":args["caseSensitive"],"literal":args["literal"],"offline":offline});
            grep(&req, &handle.storage, None)
        }
        "casc_db2" => {
            let req = json!({"storage":handle.storage.info().root,"path":args["path"],"fdid":args["fdid"],"table":args["table"],"listfile":args["listfilePath"],"dbdCacheDir":args["dbdCacheDir"],"limit":args["limit"],"filter":args["filter"],"offline":offline || flag(args,"offline")});
            db2(&req, &handle.storage)
        }
        "casc_extract" => {
            let req = json!({"storage":handle.storage.info().root,"paths":args["paths"],"fdids":args["fdids"],"outputDir":required(args,"outputDir")?,"listfile":args["listfilePath"],"force":args["force"],"convert":args["convert"],"offline":offline});
            extract(&req, &handle.storage)
        }
        "casc_read" => {
            let path = exact_path(required(args, "filePath")?)?;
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
            let req = json!({"storage":handle.storage.info().root,"mask":required(args,"mask")?,"listfile":args["listfilePath"],"max":args["maxResults"],"branch":branch,"verify":args["verify"],"verifyContent":true,"offline":offline});
            find(&req, Some(&handle.storage), None)
        }
        _ => Err(format!("Unknown tool: {name}").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloaded_listfile_is_bounded_validated_and_no_clobber() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache/listfile.csv");
        let valid = "1;interface/test.lua\n".repeat(60).into_bytes();
        assert!(store_listfile(&cache, &b"too short"[..], None).is_err());
        assert!(store_listfile(&cache, &vec![b'x'; 2048][..], None).is_err());
        assert!(store_listfile(&cache, &valid[..], Some((valid.len() + 1) as u64)).is_err());
        assert!(!cache.exists());
        store_listfile(&cache, &valid[..], Some(valid.len() as u64)).unwrap();
        let other = "2;interface/other.lua\n".repeat(60).into_bytes();
        store_listfile(&cache, &other[..], Some(other.len() as u64)).unwrap();
        assert_eq!(fs::read(&cache).unwrap(), valid);
        assert_eq!(fs::read_dir(cache.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn oversized_mcp_frame_is_drained_and_next_frame_survives() {
        let mut input = vec![b'x'; MCP_MAX_FRAME + 100];
        input.extend_from_slice(b"\n{}\n");
        let mut reader = io::BufReader::new(io::Cursor::new(input));
        assert!(read_mcp_frame(&mut reader).unwrap().unwrap().is_none());
        assert_eq!(
            read_mcp_frame(&mut reader).unwrap().unwrap().unwrap(),
            b"{}\n"
        );
        assert!(read_mcp_frame(&mut reader).unwrap().is_none());
        assert!(!valid_tool_arguments("unknown", &json!({})));
        assert!(!valid_tool_arguments("casc_read", &json!({"handleId":"h"})));
        assert!(valid_tool_arguments(
            "casc_read",
            &json!({"handleId":"h","filePath":"x"})
        ));
        assert!(!valid_tool_arguments(
            "casc_db2",
            &json!({"handleId":"h","fdid":-1})
        ));
    }

    #[test]
    fn engine_reuses_and_invalidates_mapped_listfile() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("list.csv");
        fs::write(&path, "1;a.lua\n2;b.lua\n").unwrap();
        let mut engine = Engine::default();
        let first = engine.listfile(&path).unwrap();
        let second = engine.listfile(&path).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &second));
        let mut results = Vec::new();
        first
            .visit_batches("a.*", None, |batch| {
                results.extend(batch);
                true
            })
            .unwrap();
        assert_eq!(results.len(), 1);
        let mut other = Vec::new();
        second
            .visit_batches("b.*", None, |batch| {
                other.extend(batch);
                true
            })
            .unwrap();
        assert_eq!(other.len(), 1);
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .write_all(b"1;c.lua\n2;d.lua\n")
            .unwrap();
        let mut original = Vec::new();
        first
            .visit_batches("a.*", None, |batch| {
                original.extend(batch);
                true
            })
            .unwrap();
        assert_eq!(
            original.len(),
            1,
            "snapshot must remain immutable after source changes"
        );
        let refreshed = engine.listfile(&path).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&first, &refreshed));
        let mut results = Vec::new();
        refreshed
            .visit_batches("c.*", None, |batch| {
                results.extend(batch);
                true
            })
            .unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn extract_png_names_preserve_directories_and_reject_escape() {
        assert_eq!(
            extract_output_name("interface/example.blp", true).unwrap(),
            "interface/example.png"
        );
        assert_eq!(
            extract_output_name("fdid/3891059", true).unwrap(),
            "fdid/3891059.png"
        );
        assert_eq!(
            extract_output_name("interface/example.blp", false).unwrap(),
            "interface/example.blp"
        );
        assert!(extract_output_name("../escape.blp", true).is_err());
        assert!(valid_tool_arguments(
            "casc_extract",
            &json!({"handleId":"h","outputDir":"out","convert":"png"})
        ));
        assert!(!valid_tool_arguments(
            "casc_extract",
            &json!({"handleId":"h","outputDir":"out","convert":"jpeg"})
        ));
    }

    #[test]
    fn db2_table_selection_allows_unknown_fdid_without_schema() {
        assert_eq!(db2_table_name(None, None, Some(777)), None);
        assert_eq!(
            db2_table_name(None, None, Some(1349477)).as_deref(),
            Some("Map")
        );
        assert_eq!(
            db2_table_name(None, Some("DBFilesClient/Test.db2"), None).as_deref(),
            Some("Test")
        );
        assert_eq!(
            db2_table_name(Some("Explicit"), None, Some(777)).as_deref(),
            Some("Explicit")
        );
    }

    #[test]
    fn grep_budget_bounds_repeated_context_before_cloning() {
        let text = "matching line with some text\n".repeat(1000);
        let regex = regex::Regex::new("matching").unwrap();
        let (matches, used, truncated) = grep_text(&text, "file", 1, &regex, 50, 10000, 8192);
        assert!(truncated);
        assert!(used <= 8192);
        assert!(matches.len() < 1000);
        let (one, _, truncated) = grep_text(
            "match\nmatch\n",
            "file",
            1,
            &regex::Regex::new("match").unwrap(),
            0,
            1,
            8192,
        );
        assert_eq!(one.len(), 1);
        assert!(truncated);
        assert!(exact_path("interface/*.lua").is_err());
        assert!(exact_path("interface/test.lua").is_ok());
    }

    #[test]
    fn raw_status_preserves_error_presence_and_failure_numbers() {
        for raw in [
            r#"{}"#,
            r#"null"#,
            r#"[1,2]"#,
            r#"true"#,
            r#"{"rows":[{"text":"中文"}]}"#,
        ] {
            let status = raw_response_status(raw).unwrap();
            assert!(status.error.is_none());
            assert!(status.failed.is_none());
        }
        for raw in [r#"{"error":null}"#, r#"{"error":7}"#, r#"{"error":"oops"}"#] {
            assert!(raw_response_status(raw).unwrap().error.is_some());
        }
        assert_eq!(
            raw_response_status(r#"{"failed":1}"#)
                .unwrap()
                .failed
                .unwrap()
                .as_u64(),
            Some(1)
        );
        assert_eq!(
            raw_response_status(r#"{"failed":-1}"#)
                .unwrap()
                .failed
                .unwrap()
                .as_u64(),
            None
        );
        assert_eq!(
            raw_response_status(r#"{"failed":1,"failed":0}"#)
                .unwrap()
                .failed
                .unwrap()
                .as_u64(),
            Some(0)
        );
    }

    #[test]
    fn listfile_uses_requesting_clients_working_directory() {
        let temp = tempfile::tempdir().unwrap();
        let caller = temp.path().join("caller");
        let storage = temp.path().join("storage");
        fs::create_dir(&caller).unwrap();
        fs::create_dir(&storage).unwrap();
        let expected = caller.join("community-listfile.csv");
        fs::write(&expected, b"1;test.lua\n").unwrap();
        let request = json!({"storage":storage,"cwd":caller,"offline":true});
        assert_eq!(listfile(&request).unwrap(), expected);
    }
}
