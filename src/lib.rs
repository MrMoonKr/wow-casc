use memchr::memchr_iter;
use memmap2::{Mmap, MmapMut};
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
#[cfg(windows)]
type NativeChar = u16;
#[cfg(not(windows))]
type NativeChar = c_char;
const OPEN_BY_FILEID: u32 = 3;
const STORAGE_LOCAL_COUNT: u32 = 0;
const STORAGE_PRODUCT: u32 = 4;
const INVALID_ID: u32 = u32::MAX;
/// Maximum accepted listfile size. This matches the bounded download path.
const MAX_LISTFILE_BYTES: u64 = 1024 * 1024 * 1024;
/// Maximum accepted listfile rows. This bounds scan work and count arithmetic.
const MAX_LISTFILE_ROWS: usize = 8_000_000;
/// Maximum UTF-8 path bytes in one listfile row.
const MAX_LISTFILE_PATH_BYTES: usize = 4096;
const MAX_LISTFILE_LINE_BYTES: usize = MAX_LISTFILE_PATH_BYTES + 64;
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
    local: *const NativeChar,
    code: *const NativeChar,
    region: *const NativeChar,
    progress: *mut c_void,
    progress_param: *mut c_void,
    product_cb: *mut c_void,
    product_param: *mut c_void,
    locale: u32,
    flags: u32,
    build_key: *const NativeChar,
    cdn: *const NativeChar,
}

unsafe extern "C" {
    fn CascOpenStorageEx(
        path: *const NativeChar,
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
        listfile: *const NativeChar,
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
    cache_id: u64,
}
const RAW_CACHE_BYTES: usize = 32 * 1024 * 1024;
const RAW_CACHE_ENTRIES: usize = 1024;
#[derive(Clone, PartialEq, Eq)]
enum RawKey {
    Id(u32),
    Path(String),
}
#[derive(Default)]
struct RawCache {
    entries: std::collections::VecDeque<(u64, RawKey, Arc<[u8]>)>,
    bytes: usize,
}
impl RawCache {
    fn get(&mut self, context: u64, key: &RawKey, max: u64) -> Result<Option<Arc<[u8]>>> {
        let Some(index) = self
            .entries
            .iter()
            .position(|(id, k, _)| *id == context && k == key)
        else {
            return Ok(None);
        };
        let entry = self.entries.remove(index).expect("cache index exists");
        if entry.2.len() as u64 > max {
            self.entries.push_front(entry);
            return Err(Error::Native(format!("file exceeds {max} byte read limit")));
        }
        let data = entry.2.clone();
        self.entries.push_front(entry);
        Ok(Some(data))
    }
    fn insert(&mut self, context: u64, key: RawKey, data: Arc<[u8]>) {
        if data.len() > RAW_CACHE_BYTES {
            return;
        }
        if let Some(i) = self
            .entries
            .iter()
            .position(|(id, k, _)| *id == context && *k == key)
        {
            let old = self.entries.remove(i).expect("cache index exists");
            self.bytes -= old.2.len();
        }
        while self.entries.len() >= RAW_CACHE_ENTRIES || self.bytes + data.len() > RAW_CACHE_BYTES {
            let Some(old) = self.entries.pop_back() else {
                break;
            };
            self.bytes -= old.2.len();
        }
        self.bytes += data.len();
        self.entries.push_front((context, key, data));
    }
    fn remove_context(&mut self, context: u64) {
        self.entries.retain(|(id, _, bytes)| {
            if *id == context {
                self.bytes -= bytes.len();
                false
            } else {
                true
            }
        });
    }
}
static RAW_CACHE: std::sync::LazyLock<Mutex<RawCache>> =
    std::sync::LazyLock::new(|| Mutex::new(RawCache::default()));
static NEXT_STORAGE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
impl Drop for StorageInner {
    fn drop(&mut self) {
        if let Ok(mut cache) = RAW_CACHE.lock() {
            cache.remove_context(self.cache_id);
        }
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
    #[cfg(windows)]
    let input = casc_storage_path(input);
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
#[cfg(windows)]
fn native_path(path: &Path) -> Result<Vec<NativeChar>> {
    use std::os::windows::ffi::OsStrExt;
    let mut value: Vec<NativeChar> = path.as_os_str().encode_wide().collect();
    if value.contains(&0) {
        return Err(Error::InvalidPath(path.display().to_string()));
    }
    value.push(0);
    Ok(value)
}
#[cfg(not(windows))]
fn native_path(path: &Path) -> Result<CString> {
    use std::os::unix::ffi::OsStrExt;
    CString::new(path.as_os_str().as_bytes())
        .map_err(|_| Error::InvalidPath(path.display().to_string()))
}
#[cfg(windows)]
fn native_text(value: &str) -> Result<Vec<NativeChar>> {
    use std::os::windows::ffi::OsStrExt;
    let mut chars: Vec<NativeChar> = std::ffi::OsStr::new(value).encode_wide().collect();
    if chars.contains(&0) {
        return Err(Error::InvalidPath(value.to_owned()));
    }
    chars.push(0);
    Ok(chars)
}
#[cfg(not(windows))]
fn native_text(value: &str) -> Result<CString> {
    CString::new(value.as_bytes()).map_err(|_| Error::InvalidPath(value.to_owned()))
}
#[cfg(windows)]
fn casc_storage_path(path: PathBuf) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let prefix: Vec<u16> = r"\\?\".encode_utf16().collect();
    let unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
    if wide.starts_with(&unc) {
        let mut normal = vec![b'\\' as u16, b'\\' as u16];
        normal.extend_from_slice(&wide[unc.len()..]);
        PathBuf::from(std::ffi::OsString::from_wide(&normal))
    } else if wide.starts_with(&prefix)
        && wide.len() > 6
        && wide[5] == b':' as u16
        && wide[6] == b'\\' as u16
    {
        PathBuf::from(std::ffi::OsString::from_wide(&wide[prefix.len()..]))
    } else {
        path
    }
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
        let root_c = native_path(&root)?;
        let product_c = native_text(product)?;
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
            cache_id: NEXT_STORAGE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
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
        self.read_open_bounded(name, flags, allow_partial, 256 * 1024 * 1024)
    }
    fn read_open_bounded(
        &self,
        name: *const c_void,
        flags: u32,
        allow_partial: bool,
        max_bytes: u64,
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
        if size > max_bytes {
            return Err(Error::Native(format!(
                "file exceeds {max_bytes} byte read limit"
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
    pub fn read_path_bounded(&self, path: &str, max_bytes: u64) -> Result<Vec<u8>> {
        let path = cstring(path)?;
        self.read_open_bounded(
            path.as_ptr() as *const c_void,
            0,
            false,
            max_bytes.min(256 * 1024 * 1024),
        )
        .map(|v| v.0)
    }
    pub fn read_fdid_bounded(&self, fdid: u32, max_bytes: u64) -> Result<Vec<u8>> {
        self.read_open_bounded(
            fdid as usize as *const c_void,
            OPEN_BY_FILEID,
            false,
            max_bytes.min(256 * 1024 * 1024),
        )
        .map(|v| v.0)
    }
    fn read_cached(
        &self,
        key: RawKey,
        max_bytes: u64,
        allow_partial: bool,
    ) -> Result<(Arc<[u8]>, bool)> {
        let max_bytes = max_bytes.min(256 * 1024 * 1024);
        if let Some(data) = RAW_CACHE
            .lock()
            .map_err(|_| Error::Native("raw cache lock poisoned".into()))?
            .get(self.0.cache_id, &key, max_bytes)?
        {
            return Ok((data, true));
        }
        let (data, complete) = match &key {
            RawKey::Id(id) => self.read_open_bounded(
                *id as usize as *const c_void,
                OPEN_BY_FILEID,
                allow_partial,
                max_bytes,
            )?,
            RawKey::Path(path) => {
                let path = cstring(path)?;
                self.read_open_bounded(path.as_ptr() as *const c_void, 0, allow_partial, max_bytes)?
            }
        };
        let data: Arc<[u8]> = data.into();
        if complete {
            RAW_CACHE
                .lock()
                .map_err(|_| Error::Native("raw cache lock poisoned".into()))?
                .insert(self.0.cache_id, key, data.clone());
        }
        Ok((data, complete))
    }
    pub fn read_fdid_cached(
        &self,
        fdid: u32,
        max_bytes: u64,
        allow_partial: bool,
    ) -> Result<(Arc<[u8]>, bool)> {
        self.read_cached(RawKey::Id(fdid), max_bytes, allow_partial)
    }
    pub fn read_path_cached(
        &self,
        path: &str,
        max_bytes: u64,
        allow_partial: bool,
    ) -> Result<(Arc<[u8]>, bool)> {
        self.read_cached(RawKey::Path(path.to_owned()), max_bytes, allow_partial)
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
        let listfile = listfile.map(native_path).transpose()?;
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
    if line.len() > MAX_LISTFILE_LINE_BYTES {
        return None;
    }
    let line = std::str::from_utf8(line).ok()?.trim();
    let (id, path) = line.split_once(';')?;
    let id = id.trim().parse().ok()?;
    let path = path.trim();
    (path.len() <= MAX_LISTFILE_PATH_BYTES && !path.is_empty()).then_some((id, path))
}

fn listfile_chunk_matches(
    mmap: &Mmap,
    start: usize,
    end: usize,
    mask: &str,
    branch: Option<&str>,
    retain: usize,
) -> (usize, Vec<(u32, String)>) {
    let mut total = 0;
    let mut selected = Vec::with_capacity(retain.min(1024));
    let mut line_start = start;
    for newline in memchr_iter(b'\n', &mmap[start..end]) {
        let line_end = start + newline;
        if let Some((id, path)) = parse_listfile_row(&mmap[line_start..line_end])
            && wildcard_match(mask, path)
            && branch_match(path, branch)
        {
            total += 1;
            if selected.len() < retain {
                selected.push((id, path.to_owned()));
            }
        }
        line_start = line_end + 1;
    }
    if line_start < end
        && let Some((id, path)) = parse_listfile_row(&mmap[line_start..end])
        && wildcard_match(mask, path)
        && branch_match(path, branch)
    {
        total += 1;
        if selected.len() < retain {
            selected.push((id, path.to_owned()));
        }
    }
    (total, selected)
}
#[derive(Clone, PartialEq, Eq)]
struct ListfileStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    created: Option<std::time::SystemTime>,
    identity: (u64, u64),
}
fn listfile_stamp(file: &File) -> Result<ListfileStamp> {
    let metadata = file.metadata()?;
    #[cfg(unix)]
    let identity = {
        use std::os::unix::fs::MetadataExt;
        (metadata.dev(), metadata.ino())
    };
    #[cfg(windows)]
    let identity = windows_file_identity(file)?;
    #[cfg(not(any(unix, windows)))]
    let identity = (0, 0);
    Ok(ListfileStamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
        created: metadata.created().ok(),
        identity,
    })
}
#[cfg(windows)]
fn windows_file_identity(file: &File) -> Result<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct Info {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    unsafe extern "system" {
        fn GetFileInformationByHandle(handle: *mut std::ffi::c_void, info: *mut Info) -> i32;
    }
    let mut info: Info = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok((
        u64::from(info.volume),
        (u64::from(info.index_high) << 32) | u64::from(info.index_low),
    ))
}
/// A bounded mapping and validated row index retained for repeated searches.
pub struct Listfile {
    path: PathBuf,
    stamp: ListfileStamp,
    mmap: Mmap,
    chunks: Vec<(usize, usize)>,
    matches: Mutex<std::collections::VecDeque<MatchIndex>>,
}
struct MatchIndex {
    mask: String,
    branch: Option<String>,
    offsets: Arc<Vec<(u32, u32)>>,
}
const MAX_INDEX_MATCHES: usize = 131_072;
const MAX_INDEXES: usize = 4;
impl Listfile {
    pub fn open(path: &Path) -> Result<Self> {
        let path = fs::canonicalize(path)?;
        let mut file = File::open(&path)?;
        let stamp = listfile_stamp(&file)?;
        let file_len = file.metadata()?.len();
        if file_len > MAX_LISTFILE_BYTES {
            return Err(Error::InvalidPath(format!(
                "listfile exceeds {} byte limit",
                MAX_LISTFILE_BYTES
            )));
        }
        use std::io::Read;
        let length = usize::try_from(file_len)
            .map_err(|_| Error::InvalidPath("listfile too large".into()))?;
        let mut writable = MmapMut::map_anon(length.max(1))?;
        file.read_exact(&mut writable[..length])?;
        let mmap = writable.make_read_only()?;
        let bytes = &mmap[..length];
        let chunk_count = rayon::current_num_threads().saturating_mul(4).clamp(1, 64);
        let target_bytes = (bytes.len() / chunk_count).max(1);
        let mut next_target = target_bytes;
        let mut chunk_start = 0usize;
        let mut chunks = Vec::with_capacity(chunk_count);
        let mut row_count = 0usize;
        let mut line_start = 0usize;
        for newline in memchr_iter(b'\n', bytes) {
            if newline.saturating_sub(line_start) > MAX_LISTFILE_LINE_BYTES {
                return Err(Error::InvalidPath(
                    "listfile row exceeds path/line limit".into(),
                ));
            }
            row_count += 1;
            if row_count > MAX_LISTFILE_ROWS {
                return Err(Error::InvalidPath("listfile exceeds row limit".into()));
            }
            line_start = newline + 1;
            if line_start >= next_target && chunk_start < line_start {
                chunks.push((chunk_start, line_start));
                chunk_start = line_start;
                next_target = chunk_start.saturating_add(target_bytes);
            }
        }
        if line_start < bytes.len() {
            if bytes.len() - line_start > MAX_LISTFILE_LINE_BYTES {
                return Err(Error::InvalidPath(
                    "listfile row exceeds path/line limit".into(),
                ));
            }
            row_count += 1;
            if row_count > MAX_LISTFILE_ROWS {
                return Err(Error::InvalidPath("listfile exceeds row limit".into()));
            }
        }
        if chunk_start < bytes.len() {
            chunks.push((chunk_start, bytes.len()));
        }
        if listfile_stamp(&File::open(&path)?)? != stamp {
            return Err(Error::InvalidPath("listfile changed during mapping".into()));
        }
        Ok(Self {
            path,
            stamp,
            mmap,
            chunks,
            matches: Mutex::new(std::collections::VecDeque::new()),
        })
    }
    pub fn is_current(&self, path: &Path) -> bool {
        fs::canonicalize(path)
            .ok()
            .is_some_and(|canonical| canonical == self.path)
            && File::open(path)
                .ok()
                .and_then(|file| listfile_stamp(&file).ok())
                .is_some_and(|stamp| stamp == self.stamp)
    }
    /// Delivers matches in file order in batches of at most eight, while counting all matches.
    pub fn visit_batches<F>(
        &self,
        mask: &str,
        branch: Option<&str>,
        mut visitor: F,
    ) -> Result<usize>
    where
        F: FnMut(Vec<Entry>) -> bool,
    {
        let cached = {
            let mut cache = self
                .matches
                .lock()
                .map_err(|_| Error::Native("listfile index lock poisoned".into()))?;
            if let Some(position) = cache
                .iter()
                .position(|item| item.mask == mask && item.branch.as_deref() == branch)
            {
                let item = cache.remove(position).expect("index position exists");
                let offsets = item.offsets.clone();
                cache.push_front(item);
                Some(offsets)
            } else {
                None
            }
        };
        let (counts, total, offsets) = if let Some(offsets) = cached {
            (Vec::new(), offsets.len(), Some(offsets))
        } else {
            let counts: Vec<usize> = self
                .chunks
                .par_iter()
                .map(|(start, end)| {
                    listfile_chunk_matches(&self.mmap, *start, *end, mask, branch, 0).0
                })
                .collect();
            let total: usize = counts.iter().sum();
            let offsets = if total <= MAX_INDEX_MATCHES {
                let parts: Vec<Vec<(u32, u32)>> = self
                    .chunks
                    .par_iter()
                    .zip(counts.par_iter())
                    .map(|((start, end), count)| {
                        let mut found = Vec::with_capacity(*count);
                        if *count == 0 {
                            return found;
                        }
                        let mut position = *start;
                        for newline in memchr_iter(b'\n', &self.mmap[*start..*end]) {
                            let stop = *start + newline;
                            if let Some((_, path)) = parse_listfile_row(&self.mmap[position..stop])
                                && wildcard_match(mask, path)
                                && branch_match(path, branch)
                            {
                                found.push((position as u32, stop as u32));
                            }
                            position = stop + 1;
                        }
                        if position < *end
                            && let Some((_, path)) = parse_listfile_row(&self.mmap[position..*end])
                            && wildcard_match(mask, path)
                            && branch_match(path, branch)
                        {
                            found.push((position as u32, *end as u32));
                        }
                        found
                    })
                    .collect();
                let offsets = Arc::new(parts.into_iter().flatten().collect::<Vec<_>>());
                let mut cache = self
                    .matches
                    .lock()
                    .map_err(|_| Error::Native("listfile index lock poisoned".into()))?;
                if cache.len() >= MAX_INDEXES {
                    cache.pop_back();
                }
                cache.push_front(MatchIndex {
                    mask: mask.to_owned(),
                    branch: branch.map(str::to_owned),
                    offsets: offsets.clone(),
                });
                Some(offsets)
            } else {
                None
            };
            (counts, total, offsets)
        };
        let mut batch = Vec::with_capacity(8);
        let mut deliver = true;
        if let Some(offsets) = offsets {
            for &(start, end) in offsets.iter() {
                let Some((id, path)) = parse_listfile_row(&self.mmap[start as usize..end as usize])
                else {
                    continue;
                };
                batch.push(Entry {
                    path: path.to_owned(),
                    file_data_id: Some(id),
                    size: None,
                    available: None,
                    locale_flags: None,
                    source: "listfile",
                    verification: None,
                });
                if batch.len() == 8
                    && !visitor(std::mem::replace(&mut batch, Vec::with_capacity(8)))
                {
                    deliver = false;
                    break;
                }
            }
        } else {
            'chunks: for ((start, end), count) in self.chunks.iter().zip(&counts) {
                if *count == 0 {
                    continue;
                }
                for line in self.mmap[*start..*end].split(|byte| *byte == b'\n') {
                    if let Some((id, path)) = parse_listfile_row(line)
                        && wildcard_match(mask, path)
                        && branch_match(path, branch)
                    {
                        batch.push(Entry {
                            path: path.to_owned(),
                            file_data_id: Some(id),
                            size: None,
                            available: None,
                            locale_flags: None,
                            source: "listfile",
                            verification: None,
                        });
                        if batch.len() == 8
                            && !visitor(std::mem::replace(&mut batch, Vec::with_capacity(8)))
                        {
                            deliver = false;
                            break 'chunks;
                        }
                    }
                }
            }
        }
        if deliver && !batch.is_empty() {
            visitor(batch);
        }
        Ok(total)
    }
}
pub fn visit_listfile_batches<F>(
    path: &Path,
    mask: &str,
    branch: Option<&str>,
    visitor: F,
) -> Result<usize>
where
    F: FnMut(Vec<Entry>) -> bool,
{
    Listfile::open(path)?.visit_batches(mask, branch, visitor)
}
pub fn search_listfile(
    path: &Path,
    mask: &str,
    branch: Option<&str>,
    max: usize,
) -> Result<(Vec<Entry>, usize)> {
    let mut files = Vec::new();
    let total = visit_listfile_batches(path, mask, branch, |batch| {
        files.extend(batch.into_iter().take(max.saturating_sub(files.len())));
        files.len() < max
    })?;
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
            unix::{ffi::OsStrExt, fs::MetadataExt},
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
    let base_flags = libc::O_WRONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK;
    let fd = if force {
        let existing = unsafe { libc::openat(dir.as_raw_fd(), leaf.as_ptr(), base_flags, 0) };
        if existing >= 0 {
            existing
        } else if std::io::Error::last_os_error().kind() == std::io::ErrorKind::NotFound {
            let create_flags = base_flags | libc::O_CREAT | libc::O_EXCL;
            unsafe { libc::openat(dir.as_raw_fd(), leaf.as_ptr(), create_flags, 0o644) }
        } else {
            existing
        }
    } else {
        let create_flags = base_flags | libc::O_CREAT | libc::O_EXCL;
        unsafe { libc::openat(dir.as_raw_fd(), leaf.as_ptr(), create_flags, 0o644) }
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(Error::UnsafePath);
    }
    if force {
        file.set_len(0)?;
    }
    file.write_all(bytes)?;
    Ok(root.join(relative))
}

#[cfg(windows)]
pub fn write_extracted(root: &Path, relative: &str, bytes: &[u8], force: bool) -> Result<PathBuf> {
    use std::{
        io::Write,
        os::windows::{
            fs::{MetadataExt, OpenOptionsExt},
            io::AsRawHandle,
        },
    };
    #[repr(C)]
    struct FileInfo {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    unsafe extern "system" {
        fn GetFileInformationByHandle(handle: *mut std::ffi::c_void, info: *mut FileInfo) -> i32;
    }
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
        .share_mode(0)
        .custom_flags(OPEN_REPARSE | BACKUP_SEMANTICS);
    if force {
        opts.create(true);
    } else {
        opts.create_new(true);
    }
    let mut file = opts.open(&target)?;
    let metadata = file.metadata()?;
    let mut info: FileInfo = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if metadata.file_attributes() & REPARSE != 0 || !metadata.is_file() || info.links != 1 {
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
    fn listfile_selection_is_ordered_and_counts_all_matches() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("listfile.csv");
        fs::write(
            &path,
            b"1;interface/retail/first.lua\n2;interface/retail/second.lua\n3;interface/classic/third.lua\n4;interface/retail/fourth.lua\n",
        )
        .unwrap();
        let (entries, total) =
            search_listfile(&path, "interface/*/*.lua", Some("retail"), 2).unwrap();
        assert_eq!(total, 3);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].file_data_id, Some(1));
        assert_eq!(entries[1].file_data_id, Some(2));
    }

    #[test]
    fn batches_skip_unavailable_before_result_limit_and_count_all() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("list.csv");
        let rows: String = (1..=30).map(|id| format!("{id};file{id}.lua\n")).collect();
        fs::write(&path, rows).unwrap();
        let mut selected = Vec::new();
        let mut largest_batch = 0;
        let total = visit_listfile_batches(&path, "*.lua", None, |batch| {
            largest_batch = largest_batch.max(batch.len());
            for entry in batch {
                if entry.file_data_id.unwrap() > 9 {
                    selected.push(entry.file_data_id.unwrap());
                }
                if selected.len() == 2 {
                    return false;
                }
            }
            true
        })
        .unwrap();
        assert_eq!(total, 30);
        assert_eq!(selected, [10, 11]);
        assert!(largest_batch <= 8);
    }

    #[test]
    fn bounded_match_indexes_preserve_order_count_and_broad_fallback() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("list.csv");
        let rows: String = (0..=MAX_INDEX_MATCHES)
            .map(|id| format!("{id};dir/file{id}.lua\n"))
            .collect();
        fs::write(&path, rows).unwrap();
        let list = Listfile::open(&path).unwrap();
        let mut first = Vec::new();
        let total = list
            .visit_batches("dir/file12*.lua", None, |batch| {
                first.extend(batch.into_iter().map(|entry| entry.file_data_id.unwrap()));
                first.len() < 8
            })
            .unwrap();
        assert!(total > first.len());
        let mut second = Vec::new();
        let cached_total = list
            .visit_batches("dir/file12*.lua", None, |batch| {
                second.extend(batch.into_iter().map(|entry| entry.file_data_id.unwrap()));
                second.len() < 8
            })
            .unwrap();
        assert_eq!(total, cached_total);
        assert_eq!(first, second);
        assert_eq!(list.matches.lock().unwrap().len(), 1);
        for mask in ["*1.lua", "*2.lua", "*3.lua", "*4.lua", "*5.lua"] {
            list.visit_batches(mask, None, |_| false).unwrap();
        }
        assert_eq!(list.matches.lock().unwrap().len(), MAX_INDEXES);
        let mut broad = Vec::new();
        let count = list
            .visit_batches("*.lua", None, |batch| {
                broad.extend(batch.into_iter().map(|entry| entry.file_data_id.unwrap()));
                false
            })
            .unwrap();
        assert_eq!(count, MAX_INDEX_MATCHES + 1);
        assert_eq!(broad, (0..8).collect::<Vec<_>>());
        assert_eq!(list.matches.lock().unwrap().len(), MAX_INDEXES);
        assert!(
            !list
                .matches
                .lock()
                .unwrap()
                .iter()
                .any(|entry| entry.mask == "*.lua")
        );
    }

    #[cfg(windows)]
    #[test]
    fn extraction_force_rejects_hardlink() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        fs::create_dir(&root).unwrap();
        let outside = temp.path().join("outside");
        fs::write(&outside, b"keep").unwrap();
        fs::hard_link(&outside, root.join("alias")).unwrap();
        assert!(write_extracted(&root, "alias", b"clobber", true).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"keep");
    }

    #[cfg(windows)]
    #[test]
    fn verbatim_paths_keep_absolute_semantics() {
        assert_eq!(
            casc_storage_path(PathBuf::from(r"\\?\C:\WoW\Data")),
            PathBuf::from(r"C:\WoW\Data")
        );
        assert_eq!(
            casc_storage_path(PathBuf::from(r"\\?\UNC\server\share\Data")),
            PathBuf::from(r"\\server\share\Data")
        );
        let volume = PathBuf::from(r"\\?\Volume{1234}\Data");
        assert_eq!(casc_storage_path(volume.clone()), volume);
    }

    #[cfg(windows)]
    #[test]
    fn native_path_encoding_preserves_non_ascii() {
        let path = Path::new(r"C:\WoW\非ASCII\Data");
        let encoded = native_path(path).unwrap();
        assert!(
            encoded
                .windows(2)
                .any(|pair| pair == ['非' as u16, 'A' as u16])
        );
        assert_eq!(encoded.last(), Some(&0));
    }

    #[cfg(unix)]
    #[test]
    fn extraction_force_rejects_fifo_and_hardlink() {
        use std::{os::unix::ffi::OsStrExt, time::Instant};

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        fs::create_dir_all(&root).unwrap();
        let fifo = root.join("fifo");
        let fifo_c = CString::new(fifo.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo_c.as_ptr(), 0o644) }, 0);
        let started = Instant::now();
        assert!(write_extracted(&root, "fifo", b"blocked", true).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(1));

        let original = root.join("original");
        fs::write(&original, b"keep").unwrap();
        let alias = root.join("alias");
        fs::hard_link(&original, &alias).unwrap();
        assert!(write_extracted(&root, "alias", b"clobber", true).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"keep");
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
                let (cached_bytes, cached_complete) = storage
                    .read_fdid_cached(1349477, 256 * 1024 * 1024, true)
                    .unwrap();
                assert_eq!(&*cached_bytes, bytes.as_slice());
                assert_eq!(cached_complete, complete);
                if !complete {
                    assert!(
                        storage
                            .read_fdid_cached(1349477, 256 * 1024 * 1024, false)
                            .is_err()
                    );
                }
                if product == "wow" && locale == "enUS" {
                    let size = storage.verify_fdid(1349477).unwrap();
                    assert_eq!(storage.read_fdid_bounded(1349477, size).unwrap(), bytes);
                    assert!(storage.read_fdid_bounded(1349477, size - 1).is_err());
                    let path = "interface/tooltips/chatbubble.blp";
                    let size = storage.verify_path(path).unwrap();
                    assert_eq!(
                        storage.read_path_bounded(path, size).unwrap(),
                        storage.read_path(path).unwrap()
                    );
                    assert!(storage.read_path_bounded(path, size - 1).is_err());
                }
                eprintln!(
                    "product={product} locale={locale} build={build} bytes={} complete={complete}",
                    bytes.len()
                );
            }
        }
    }

    #[test]
    fn raw_cache_is_bounded_and_separates_contexts_and_limits() {
        let mut cache = RawCache::default();
        let key = RawKey::Id(42);
        cache.insert(1, key.clone(), Arc::from(&b"abcd"[..]));
        assert_eq!(&*cache.get(1, &key, 4).unwrap().unwrap(), b"abcd");
        assert!(cache.get(1, &key, 3).is_err());
        assert!(cache.get(2, &key, 4).unwrap().is_none());
        cache.insert(2, key.clone(), Arc::from(&b"ef"[..]));
        cache.remove_context(1);
        assert!(cache.get(1, &key, 4).unwrap().is_none());
        assert_eq!(&*cache.get(2, &key, 2).unwrap().unwrap(), b"ef");
        for id in 0..RAW_CACHE_ENTRIES + 1 {
            cache.insert(3, RawKey::Id(id as u32), Arc::from(&b"a"[..]));
        }
        assert!(cache.entries.len() <= RAW_CACHE_ENTRIES);
        cache.insert(4, RawKey::Id(1), Arc::from(vec![0u8; RAW_CACHE_BYTES]));
        assert!(cache.bytes <= RAW_CACHE_BYTES);
        assert_eq!(cache.entries.len(), 1);
    }
}
