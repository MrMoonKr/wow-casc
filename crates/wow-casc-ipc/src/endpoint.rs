use sha2::{Digest, Sha256};

use crate::IpcError;

#[derive(Clone, Debug)]
pub struct Endpoint {
    #[cfg(unix)]
    pub(crate) parent: std::path::PathBuf,
    #[cfg(unix)]
    pub(crate) socket: std::path::PathBuf,
    #[cfg(windows)]
    pub(crate) pipe: Vec<u16>,
}

impl Endpoint {
    pub fn for_namespace(namespace: &str) -> Result<Self, IpcError> {
        let user = current_user_identity()?;
        let mut digest = Sha256::new();
        digest.update(b"wow-casc-ipc-endpoint-v2\0");
        digest.update(user.as_bytes());
        digest.update(b"\0");
        digest.update(namespace.as_bytes());
        let digest = digest.finalize();
        let id = digest[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();

        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let uid = unsafe { libc::geteuid() };
            let name = format!("wc-{uid}-{id}");
            let mut parent = std::env::temp_dir().join(&name);
            // Darwin has a 104-byte sun_path, including the terminating NUL.
            if parent.join("d.sock").as_os_str().as_bytes().len() >= 104 {
                parent = std::path::PathBuf::from("/tmp").join(name);
            }
            let socket = parent.join("d.sock");
            Ok(Self { parent, socket })
        }
        #[cfg(windows)]
        {
            let pipe = format!(r"\\.\pipe\wow-casc-ipc-v2-{id}")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            Ok(Self { pipe })
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = id;
            Err(IpcError::InvalidConfig(
                "local IPC is unsupported on this platform".into(),
            ))
        }
    }
}

#[cfg(unix)]
fn current_user_identity() -> Result<String, IpcError> {
    Ok(unsafe { libc::geteuid() }.to_string())
}

#[cfg(windows)]
pub(crate) fn current_user_identity_for_acl() -> Result<String, IpcError> {
    current_user_identity()
}

#[cfg(windows)]
fn current_user_identity() -> Result<String, IpcError> {
    process_user_identity(unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() })
}

#[cfg(windows)]
pub(crate) fn process_user_identity(
    process: windows_sys::Win32::Foundation::HANDLE,
) -> Result<String, IpcError> {
    use std::{ffi::c_void, ptr, slice};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, HANDLE, LocalFree},
        Security::Authorization::ConvertSidToStringSidW,
        Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::Threading::OpenProcessToken,
    };

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    let mut token: HANDLE = ptr::null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32).into());
    }
    let _token = Handle(token);
    let mut needed = 0u32;
    unsafe {
        GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
    }
    if needed < std::mem::size_of::<TOKEN_USER>() as u32 {
        return Err(std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32).into());
    }
    let mut storage = vec![0u64; (needed as usize).div_ceil(8)];
    if unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            storage.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32).into());
    }
    let user = unsafe { &*storage.as_ptr().cast::<TOKEN_USER>() };
    let mut string_sid = ptr::null_mut();
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut string_sid) } == 0 {
        return Err(std::io::Error::from_raw_os_error(unsafe { GetLastError() } as i32).into());
    }
    let mut length = 0usize;
    unsafe {
        while *string_sid.add(length) != 0 {
            length += 1;
        }
    }
    let sid = String::from_utf16_lossy(unsafe { slice::from_raw_parts(string_sid, length) });
    unsafe {
        LocalFree(string_sid.cast::<c_void>());
    }
    Ok(sid)
}
