use memchr::memchr_iter;
use memmap2::Mmap;
use rayon::prelude::*;
use serde::Serialize;
use std::{
    ffi::{CString, c_char, c_void},
    fs::{self, File},
    path::{Component, Path, PathBuf},
    ptr, slice,
    sync::{Arc, Mutex},
};
use thiserror::Error;

type Handle = *mut c_void;
const OPEN_BY_FILEID: u32 = 3;
const STORAGE_LOCAL_COUNT: u32 = 0;
const STORAGE_PRODUCT: u32 = 4;
const INVALID_ID: u32 = u32::MAX;
#[cfg(windows)]
const FIND_NAME_LEN: usize = 260;
#[cfg(not(windows))]
const FIND_NAME_LEN: usize = 1024;

#[repr(C)]
#[derive(Clone, Copy)]
struct FindData {
    name: [c_char; FIND_NAME_LEN],
    ckey: [u8; 16],
    ekey: [u8; 16],
    tag: u64,
    size: u64,
    plain: *mut c_char,
    fdid: u32,
    locale: u32,
    flags: u32,
    spans: u32,
    available: u32,
    name_type: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct NativeProduct {
    code: [c_char; 28],
    build: u32,
}
#[repr(C)]
struct OpenArgs {
    size: usize,
    local: *const c_char,
    code: *const c_char,
    region: *const c_char,
    progress: *mut c_void,
    progress_param: *mut c_void,
    product_cb: *mut c_void,
    product_param: *mut c_void,
    locale: u32,
    flags: u32,
    build_key: *const c_char,
    cdn: *const c_char,
}

unsafe extern "C" {
    fn CascOpenStorageEx(
        path: *const c_char,
        args: *mut OpenArgs,
        online: bool,
        out: *mut Handle,
    ) -> bool;
    fn CascCloseStorage(handle: Handle) -> bool;
    fn CascGetStorageInfo(
        handle: Handle,
        class: u32,
        out: *mut c_void,
        size: usize,
        need: *mut usize,
    ) -> bool;
    fn CascOpenFile(
        storage: Handle,
        name: *const c_void,
        locale: u32,
        flags: u32,
        out: *mut Handle,
    ) -> bool;
    fn CascGetFileSize64(file: Handle, out: *mut u64) -> bool;
    fn CascReadFile(file: Handle, buf: *mut c_void, len: u32, got: *mut u32) -> bool;
    fn CascCloseFile(file: Handle) -> bool;
    fn CascFindFirstFile(
        storage: Handle,
        mask: *const c_char,
        data: *mut FindData,
        listfile: *const c_char,
    ) -> Handle;
    fn CascFindNextFile(find: Handle, data: *mut FindData) -> bool;
    fn CascFindClose(find: Handle) -> bool;
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid storage path: {0}")]
    InvalidPath(String),
    #[error("CascLib failed to open storage: {0}")]
    Open(String),
    #[error("CascLib operation failed: {0}")]
    Native(String),
    #[error("invalid UTF-8 in CASC filename")]
    Filename,
    #[error("path escapes extraction root")]
    UnsafePath,
    #[error("output path contains a stream or drive qualifier")]
    UnsafeOutput,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Serialize)]
pub struct StorageInfo {
    pub product: String,
    pub code_name: String,
    pub build_number: u32,
    pub local_file_count: u64,
    pub root: PathBuf,
    pub locale: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub path: String,
    pub file_data_id: Option<u32>,
    pub size: Option<u64>,
    pub available: Option<bool>,
    pub locale_flags: Option<u32>,
    #[serde(rename = "_source")]
    pub source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct FindResult {
    #[serde(rename = "buildNumber")]
    pub build_number: Option<u32>,
    pub count: usize,
    pub returned: usize,
    pub total_count: usize,
    pub has_more: bool,
    pub pagination: Pagination,
    pub listfile: ListfileInfo,
    pub method: &'static str,
    pub listfile_matches: usize,
    pub verification: VerificationInfo,
    pub files: Vec<Entry>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Pagination {
    pub offset: usize,
    pub limit: usize,
    pub returned: usize,
    #[serde(rename = "totalCount")]
    pub total_count: usize,
    #[serde(rename = "hasMore")]
    pub has_more: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct ListfileInfo {
    pub source: String,
    pub path: Option<PathBuf>,
}
#[derive(Debug, Clone, Serialize)]
pub struct VerificationInfo {
    pub requested: bool,
    pub only_available: bool,
    pub checked: usize,
    pub readable: usize,
    pub unreadable: usize,
}

struct StorageInner {
    handle: Mutex<usize>,
    locale: u32,
    pub info: StorageInfo,
}
impl Drop for StorageInner {
    fn drop(&mut self) {
        if let Ok(mut handle) = self.handle.lock()
            && !is_invalid_handle(*handle as Handle)
        {
            unsafe { CascCloseStorage(*handle as Handle) };
            *handle = 0;
        }
    }
}
#[derive(Clone)]
pub struct Storage(Arc<StorageInner>);
struct NativeFile {
    handle: Handle,
}
impl Drop for NativeFile {
    fn drop(&mut self) {
        if !is_invalid_handle(self.handle) {
            unsafe { CascCloseFile(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}
struct NativeFind {
    handle: Handle,
}
impl Drop for NativeFind {
    fn drop(&mut self) {
        if !is_invalid_handle(self.handle) {
            unsafe { CascFindClose(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}
fn is_invalid_handle(handle: Handle) -> bool {
    handle.is_null() || handle == (-1isize as *mut c_void)
}

pub fn locale_mask(locale: Option<&str>) -> Result<(u32, String)> {
    let raw = locale.unwrap_or("all").trim();
    let (mask, name) = match raw.to_ascii_lowercase().as_str() {
        "all" | "*" => (0xFFFF_FFFF, "all"),
        "enus" | "en-us" => (0x2, "enUS"),
        "kokr" | "ko-kr" => (0x4, "koKR"),
        "frfr" | "fr-fr" => (0x10, "frFR"),
        "dede" | "de-de" => (0x20, "deDE"),
        "zhcn" | "zh-cn" => (0x40, "zhCN"),
        "eses" | "es-es" => (0x80, "esES"),
        "zhtw" | "zh-tw" => (0x100, "zhTW"),
        "engb" | "en-gb" => (0x200, "enGB"),
        "encn" | "en-cn" => (0x400, "enCN"),
        "entw" | "en-tw" => (0x800, "enTW"),
        "esmx" | "es-mx" => (0x1000, "esMX"),
        "ruru" | "ru-ru" => (0x2000, "ruRU"),
        "ptbr" | "pt-br" => (0x4000, "ptBR"),
        "itit" | "it-it" => (0x8000, "itIT"),
        "ptpt" | "pt-pt" => (0x10000, "ptPT"),
        _ => return Err(Error::InvalidPath(format!("unsupported locale {raw}"))),
    };
    Ok((mask, name.to_owned()))
}
pub fn data_root(input: &Path) -> Result<PathBuf> {
    let input = fs::canonicalize(input).unwrap_or_else(|_| input.to_path_buf());
    let name = input
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if name.eq_ignore_ascii_case("data") {
        return Ok(input);
    }
    if input.join("Data").is_dir() {
        return Ok(input.join("Data"));
    }
    if input
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("data"))
    {
        return input
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| Error::InvalidPath(input.display().to_string()));
    }
    Ok(input)
}
fn cstring(value: &str) -> Result<CString> {
    CString::new(value.as_bytes()).map_err(|_| Error::InvalidPath(value.to_owned()))
}
fn cstring_path(path: &Path) -> Result<CString> {
    CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| Error::InvalidPath(path.display().to_string()))
}
fn cstr(bytes: &[c_char]) -> Result<String> {
    let n = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    let raw = unsafe { slice::from_raw_parts(bytes.as_ptr() as *const u8, n) };
    String::from_utf8(raw.to_vec()).map_err(|_| Error::Filename)
}

impl Storage {
    pub fn open(root: &Path, product: &str, locale: Option<&str>) -> Result<Self> {
        let root = data_root(root)?;
        if !root.is_dir() {
            return Err(Error::InvalidPath(root.display().to_string()));
        }
        if product.is_empty()
            || product
                .bytes()
                .any(|b| !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        {
            return Err(Error::InvalidPath(format!("unsupported product {product}")));
        }
        let (locale_value, locale_name) = locale_mask(locale)?;
        let root_c = cstring_path(&root)?;
        let product_c = cstring(product)?;
        let mut args = OpenArgs {
            size: std::mem::size_of::<OpenArgs>(),
            local: ptr::null(),
            code: product_c.as_ptr(),
            region: ptr::null(),
            progress: ptr::null_mut(),
            progress_param: ptr::null_mut(),
            product_cb: ptr::null_mut(),
            product_param: ptr::null_mut(),
            locale: locale_value,
            flags: 0,
            build_key: ptr::null(),
            cdn: ptr::null(),
        };
        let mut handle = ptr::null_mut();
        if !unsafe { CascOpenStorageEx(root_c.as_ptr(), &mut args, false, &mut handle) }
            || is_invalid_handle(handle)
        {
            return Err(Error::Open(format!("{} product {product}", root.display())));
        }
        let mut local_count = 0u32;
        let mut needed = 0usize;
        unsafe {
            CascGetStorageInfo(
                handle,
                STORAGE_LOCAL_COUNT,
                &mut local_count as *mut _ as *mut c_void,
                std::mem::size_of::<u32>(),
                &mut needed,
            );
        }
        let mut native = NativeProduct {
            code: [0; 28],
            build: 0,
        };
        if !unsafe {
            CascGetStorageInfo(
                handle,
                STORAGE_PRODUCT,
                &mut native as *mut _ as *mut c_void,
                std::mem::size_of::<NativeProduct>(),
                &mut needed,
            )
        } {
            unsafe { CascCloseStorage(handle) };
            return Err(Error::Native(
                "CascGetStorageInfo(CascStorageProduct) failed".into(),
            ));
        }
        let info = StorageInfo {
            product: product.to_owned(),
            code_name: cstr(&native.code).unwrap_or_else(|_| product.to_owned()),
            build_number: native.build,
            local_file_count: local_count as u64,
            root,
            locale: locale_name,
        };
        Ok(Self(Arc::new(StorageInner {
            handle: Mutex::new(handle as usize),
            locale: locale_value,
            info,
        })))
    }
    pub fn info(&self) -> &StorageInfo {
        &self.0.info
    }
    fn read_open(
        &self,
        name: *const c_void,
        flags: u32,
        allow_partial: bool,
    ) -> Result<(Vec<u8>, bool)> {
        let storage = self
            .0
            .handle
            .lock()
            .map_err(|_| Error::Native("storage lock poisoned".into()))?;
        let mut file_handle = ptr::null_mut();
        if !unsafe {
            CascOpenFile(
                *storage as Handle,
                name,
                self.0.locale,
                flags,
                &mut file_handle,
            )
        } || is_invalid_handle(file_handle)
        {
            return Err(Error::Native("CascOpenFile failed".into()));
        }
        let file = NativeFile {
            handle: file_handle,
        };
        let mut size = 0u64;
        if !unsafe { CascGetFileSize64(file.handle, &mut size) } {
            return Err(Error::Native("CascGetFileSize64 failed".into()));
        }
        const MAX_READ_BYTES: u64 = 256 * 1024 * 1024;
        if size > MAX_READ_BYTES {
            return Err(Error::Native(format!(
                "file exceeds {MAX_READ_BYTES} byte read limit"
            )));
        }
        let mut out = vec![0u8; size as usize];
        if size == 0 {
            return Ok((out, true));
        }
        let mut got = 0u32;
        if !unsafe {
            CascReadFile(
                file.handle,
                out.as_mut_ptr() as *mut c_void,
                size as u32,
                &mut got,
            )
        } {
            return Err(Error::Native("CascReadFile failed".into()));
        }
        out.truncate(got as usize);
        let complete = got as u64 == size;
        if !complete && !allow_partial {
            return Err(Error::Native(
                "CascReadFile returned incomplete data".into(),
            ));
        }
        Ok((out, complete))
    }
    pub fn read_path(&self, path: &str) -> Result<Vec<u8>> {
        let path = cstring(path)?;
        self.read_open(path.as_ptr() as *const c_void, 0, false)
            .map(|v| v.0)
    }
    pub fn read_fdid(&self, fdid: u32) -> Result<Vec<u8>> {
        self.read_open(fdid as usize as *const c_void, OPEN_BY_FILEID, false)
            .map(|v| v.0)
    }
    pub fn read_fdid_partial(&self, fdid: u32) -> Result<(Vec<u8>, bool)> {
        self.read_open(fdid as usize as *const c_void, OPEN_BY_FILEID, true)
    }
    pub fn read_path_partial(&self, path: &str) -> Result<(Vec<u8>, bool)> {
        let path = cstring(path)?;
        self.read_open(path.as_ptr() as *const c_void, 0, true)
    }
    pub fn verify_path(&self, path: &str) -> Result<u64> {
        let path = cstring(path)?;
        self.verify_open(path.as_ptr() as *const c_void, 0)
    }
    pub fn verify_fdid(&self, fdid: u32) -> Result<u64> {
        self.verify_open(fdid as usize as *const c_void, OPEN_BY_FILEID)
    }
    fn verify_open(&self, name: *const c_void, flags: u32) -> Result<u64> {
        let storage = self
            .0
            .handle
            .lock()
            .map_err(|_| Error::Native("storage lock poisoned".into()))?;
        let mut file_handle = ptr::null_mut();
        if !unsafe {
            CascOpenFile(
                *storage as Handle,
                name,
                self.0.locale,
                flags,
                &mut file_handle,
            )
        } || is_invalid_handle(file_handle)
        {
            return Err(Error::Native("CascOpenFile failed".into()));
        }
        let file = NativeFile {
            handle: file_handle,
        };
        let mut size = 0u64;
        if !unsafe { CascGetFileSize64(file.handle, &mut size) } {
            return Err(Error::Native("CascGetFileSize64 failed".into()));
        }
        Ok(size)
    }
    pub fn find_native(
        &self,
        mask: &str,
        listfile: Option<&Path>,
        max: usize,
    ) -> Result<Vec<Entry>> {
        let mask = cstring(mask)?;
        let listfile = listfile.map(cstring_path).transpose()?;
        let listfile_ptr = listfile
            .as_ref()
            .map_or(ptr::null(), |value| value.as_ptr());
        let storage = self
            .0
            .handle
            .lock()
            .map_err(|_| Error::Native("storage lock poisoned".into()))?;
        let mut data = FindData {
            name: [0; FIND_NAME_LEN],
            ckey: [0; 16],
            ekey: [0; 16],
            tag: 0,
            size: 0,
            plain: ptr::null_mut(),
            fdid: INVALID_ID,
            locale: INVALID_ID,
            flags: INVALID_ID,
            spans: 0,
            available: 0,
            name_type: 0,
        };
        let find = unsafe {
            CascFindFirstFile(*storage as Handle, mask.as_ptr(), &mut data, listfile_ptr)
        };
        if is_invalid_handle(find) {
            return Ok(Vec::new());
        }
        let _find = NativeFind { handle: find };
        let mut output = Vec::new();
        loop {
            let path = cstr(&data.name)?;
            output.push(Entry {
                path,
                file_data_id: (data.fdid != INVALID_ID).then_some(data.fdid),
                size: Some(data.size),
                available: Some(data.available != 0),
                locale_flags: (data.locale != INVALID_ID).then_some(data.locale),
                source: "native",
                verification: Some(
                    if data.available != 0 {
                        "readable"
                    } else {
                        "unreadable"
                    }
                    .into(),
                ),
            });
            if output.len() >= max || !unsafe { CascFindNextFile(find, &mut data) } {
                break;
            }
        }
        Ok(output)
    }
}

pub fn normalize_branch(value: &str) -> Result<String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "retail" | "mainline" | "live" | "wow" => Ok("mainline".into()),
        "ptr" | "retail_ptr" | "wowt" | "beta" => Ok("ptr".into()),
        "classic" | "wow_classic" => Ok("classic".into()),
        "vanilla" | "era" | "classic_era" | "classicera" | "wow_classic_era" => {
            Ok("vanilla".into())
        }
        "tbc" | "bc" | "bcc" | "burning_crusade" => Ok("tbc".into()),
        "wrath" | "wotlk" => Ok("wrath".into()),
        "cata" | "cataclysm" => Ok("cata".into()),
        "mists" | "mop" => Ok("mists".into()),
        "forever" | "wowf" | "camelot" => Ok("forever".into()),
        other => Err(Error::InvalidPath(format!("unsupported branch {other}"))),
    }
}
pub fn branch_match(path: &str, branch: Option<&str>) -> bool {
    let Some(branch) = branch else {
        return true;
    };
    let Ok(branch) = normalize_branch(branch) else {
        return false;
    };
    let allowed: &[&str] = match branch.as_str() {
        "mainline" => &["mainline", "retail"],
        "ptr" => &["ptr", "mainline", "retail"],
        "forever" => &["forever", "wowf", "camelot"],
        "classic" => &["classic", "vanilla", "tbc", "wrath", "cata", "mists"],
        "vanilla" => &["classic", "vanilla"],
        "tbc" => &["classic", "tbc"],
        "wrath" => &["classic", "wrath"],
        "cata" => &["classic", "cata"],
        "mists" => &["classic", "mists"],
        _ => return true,
    };
    let known = [
        "mainline", "retail", "ptr", "classic", "vanilla", "tbc", "wrath", "cata", "mists",
        "forever", "wowf", "camelot",
    ];
    let segments: Vec<String> = path
        .replace('\\', "/")
        .split('/')
        .map(|s| s.to_ascii_lowercase())
        .collect();
    !segments
        .iter()
        .any(|segment| known.contains(&segment.as_str()) && !allowed.contains(&segment.as_str()))
}
pub fn wildcard_match(mask: &str, value: &str) -> bool {
    let pattern = mask.as_bytes();
    let text = value.as_bytes();
    let mut p = 0;
    let mut t = 0;
    let mut star = None;
    let mut star_text = 0;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p].eq_ignore_ascii_case(&text[t])) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            p += 1;
            star_text = t;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            star_text += 1;
            t = star_text;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}
fn parse_listfile_row(line: &[u8]) -> Option<(u32, &str)> {
    let line = std::str::from_utf8(line).ok()?.trim();
    let (id, path) = line.split_once(';')?;
    let id = id.trim().parse().ok()?;
    let path = path.trim();
    (!path.is_empty()).then_some((id, path))
}
pub fn search_listfile(
    path: &Path,
    mask: &str,
    branch: Option<&str>,
    max: usize,
) -> Result<(Vec<Entry>, usize)> {
    let file = File::open(path)?;
    let mmap = unsafe { Mmap::map(&file)? };
    let mut ranges = Vec::new();
    let mut start = 0;
    for newline in memchr_iter(b'\n', &mmap) {
        ranges.push((start, newline));
        start = newline + 1;
    }
    if start < mmap.len() {
        ranges.push((start, mmap.len()));
    }
    let rows: Vec<(u32, String)> = ranges
        .par_iter()
        .filter_map(|(start, end)| {
            let (id, path) = parse_listfile_row(&mmap[*start..*end])?;
            (wildcard_match(mask, path) && branch_match(path, branch))
                .then(|| (id, path.to_owned()))
        })
        .collect();
    let total = rows.len();
    let files = rows
        .into_iter()
        .take(max)
        .map(|(id, path)| Entry {
            path,
            file_data_id: Some(id),
            size: None,
            available: None,
            locale_flags: None,
            source: "listfile",
            verification: None,
        })
        .collect();
    Ok((files, total))
}
pub fn validate_output_relative(value: &str) -> Result<PathBuf> {
    if value.is_empty() || value.contains(':') || value.contains('\0') {
        return Err(Error::UnsafeOutput);
    }
    let path = Path::new(value);
    if path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        })
    {
        return Err(Error::UnsafePath);
    }
    Ok(path.to_path_buf())
}
pub fn safe_output_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let relative = validate_output_relative(relative)?;
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let target = root.join(relative);
    let mut current = root.clone();
    for component in target
        .strip_prefix(&root)
        .map_err(|_| Error::UnsafePath)?
        .components()
    {
        current.push(component.as_os_str());
        if current.exists() && fs::symlink_metadata(&current)?.file_type().is_symlink() {
            return Err(Error::UnsafePath);
        }
    }
    Ok(target)
}
pub fn default_listfile(storage: &Path) -> Option<PathBuf> {
    [
        storage.join("community-listfile.csv"),
        PathBuf::from("community-listfile.csv"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

/// Create an output relative to a held directory handle. No component is followed
/// through a symbolic link or Windows reparse point.
#[cfg(unix)]
pub fn write_extracted(root: &Path, relative: &str, bytes: &[u8], force: bool) -> Result<PathBuf> {
    use std::{
        io::Write,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
    };
    let relative = validate_output_relative(relative)?;
    fs::create_dir_all(root)?;
    let root_c = CString::new(root.as_os_str().as_bytes()).map_err(|_| Error::UnsafePath)?;
    let fd = unsafe {
        libc::open(
            root_c.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut dir = unsafe { File::from_raw_fd(fd) };
    let parts: Vec<_> = relative
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        return Err(Error::UnsafePath);
    }
    for part in &parts[..parts.len() - 1] {
        let name = CString::new(part.as_bytes()).map_err(|_| Error::UnsafePath)?;
        let made = unsafe { libc::mkdirat(dir.as_raw_fd(), name.as_ptr(), 0o755) };
        if made != 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(std::io::Error::last_os_error().into());
        }
        let next = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if next < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        dir = unsafe { File::from_raw_fd(next) };
    }
    let leaf = CString::new(parts.last().unwrap().as_bytes()).map_err(|_| Error::UnsafePath)?;
    let flags = libc::O_WRONLY
        | libc::O_CREAT
        | libc::O_NOFOLLOW
        | libc::O_CLOEXEC
        | if force { libc::O_TRUNC } else { libc::O_EXCL };
    let fd = unsafe { libc::openat(dir.as_raw_fd(), leaf.as_ptr(), flags, 0o644) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.write_all(bytes)?;
    Ok(root.join(relative))
}

#[cfg(windows)]
pub fn write_extracted(root: &Path, relative: &str, bytes: &[u8], force: bool) -> Result<PathBuf> {
    use std::{
        io::Write,
        os::windows::fs::{MetadataExt, OpenOptionsExt},
    };
    const OPEN_REPARSE: u32 = 0x0020_0000;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const REPARSE: u32 = 0x400;
    fn open_directory(path: &Path) -> Result<File> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        let file = fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .custom_flags(0x0220_0000)
            .open(path)?;
        if file.metadata()?.file_attributes() & 0x400 != 0 {
            return Err(Error::UnsafePath);
        }
        Ok(file)
    }
    let relative = validate_output_relative(relative)?;
    fs::create_dir_all(root)?;
    let mut held = vec![open_directory(root)?];
    let mut target = root.to_path_buf();
    let parts: Vec<_> = relative
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        return Err(Error::UnsafePath);
    }
    for part in &parts[..parts.len() - 1] {
        target.push(part);
        match fs::create_dir(&target) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        };
        held.push(open_directory(&target)?);
    }
    target.push(parts.last().unwrap());
    let mut opts = fs::OpenOptions::new();
    opts.write(true)
        .share_mode(3)
        .custom_flags(OPEN_REPARSE | BACKUP_SEMANTICS);
    if force {
        opts.create(true);
    } else {
        opts.create_new(true);
    }
    let mut file = opts.open(&target)?;
    if file.metadata()?.file_attributes() & REPARSE != 0 {
        return Err(Error::UnsafePath);
    }
    if force {
        file.set_len(0)?;
    }
    file.write_all(bytes)?;
    drop(held);
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locale_and_branch() {
        assert_eq!(locale_mask(Some("zhCN")).unwrap().0, 64);
        assert_eq!(locale_mask(Some("enUS")).unwrap().0, 2);
        assert!(locale_mask(Some("invalid")).is_err());
        assert!(branch_match("interface/shared/a.lua", Some("retail")));
        assert!(!branch_match("interface/classic/a.lua", Some("retail")));
        assert!(branch_match("interface/mainline/a.lua", Some("retail")));
        assert!(wildcard_match(
            "Interface/*/File?.lua",
            "interface/addons/file1.LUA"
        ));
    }
    #[test]
    fn extraction_rejects_escapes_and_preserves_existing_output() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        assert!(write_extracted(&root, "../outside", b"bad", false).is_err());
        assert!(validate_output_relative("/absolute/file").is_err());
        #[cfg(windows)]
        assert!(validate_output_relative("\\absolute\\file").is_err());
        assert!(write_extracted(&root, "name:stream", b"bad", false).is_err());
        let path = write_extracted(&root, "interface/test.txt", b"first", false).unwrap();
        assert!(write_extracted(&root, "interface/test.txt", b"second", false).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"first");
        write_extracted(&root, "interface/test.txt", b"second", true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
    }
    #[test]
    fn native_live_smoke_when_requested() {
        let Ok(root) = std::env::var("WOW_CASC_LIVE_TEST_ROOT") else {
            return;
        };
        for (product, build) in [("wow", 71586), ("wowf", 71619)] {
            for locale in ["enUS", "zhCN"] {
                let storage = Storage::open(Path::new(&root), product, Some(locale)).unwrap();
                assert_eq!(storage.info().build_number, build);
                assert_eq!(storage.info().code_name, product);
                let (bytes, complete) = storage.read_fdid_partial(1349477).unwrap();
                assert_eq!(&bytes[..4], b"WDC5");
                eprintln!(
                    "product={product} locale={locale} build={build} bytes={} complete={complete}",
                    bytes.len()
                );
            }
        }
    }
}
