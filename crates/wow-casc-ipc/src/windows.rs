use std::{
    ffi::c_void,
    io, ptr,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW,
    Security::SECURITY_ATTRIBUTES,
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, ReadFile,
        SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
            GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_TYPE_BYTE, PIPE_WAIT,
        },
        Threading::{
            CreateEventW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, WaitForSingleObject,
        },
    },
};

use crate::{
    DaemonConfig, IpcError,
    endpoint::Endpoint,
    protocol::{Incoming, RequestEnvelope, ResponseEnvelope},
};

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_IO_PENDING: u32 = 997;
const ERROR_PIPE_BUSY: u32 = 231;
const ERROR_PIPE_CONNECTED: u32 = 535;

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

pub(crate) struct DetachedChild(OwnedHandle);
impl DetachedChild {
    pub(crate) fn wait(&mut self) -> io::Result<()> {
        if unsafe { WaitForSingleObject(self.0.0, u32::MAX) } == WAIT_OBJECT_0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

// Rust's stable Command API inherits unrelated inheritable handles on Windows.
// Restrict inheritance to NUL explicitly so a daemon cannot keep caller pipes open.
pub(crate) fn spawn_detached(command: &std::process::Command) -> io::Result<DetachedChild> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
        InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION,
        STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
    };
    let mut line = Vec::new();
    for arg in std::iter::once(command.get_program()).chain(command.get_args()) {
        if !line.is_empty() {
            line.push(b' ' as u16);
        }
        let arg: Vec<u16> = arg.encode_wide().collect();
        if arg.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "process argument contains NUL",
            ));
        }
        line.extend(quote_arg(&arg));
    }
    line.push(0);
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: ptr::null_mut(),
        bInheritHandle: 1,
    };
    let nul_name = [b'N' as u16, b'U' as u16, b'L' as u16, 0];
    let nul = unsafe {
        CreateFileW(
            nul_name.as_ptr(),
            0x8000_0000 | 0x4000_0000,
            3,
            &attributes,
            OPEN_EXISTING,
            0x80,
            ptr::null_mut(),
        )
    };
    if nul == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let nul = OwnedHandle(nul);
    let mut size = 0;
    unsafe {
        InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size);
    }
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut storage = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
    let list = storage.as_mut_ptr().cast();
    if unsafe { InitializeProcThreadAttributeList(list, 1, 0, &mut size) } == 0 {
        return Err(io::Error::last_os_error());
    }
    struct AttributeList(windows_sys::Win32::System::Threading::LPPROC_THREAD_ATTRIBUTE_LIST);
    impl Drop for AttributeList {
        fn drop(&mut self) {
            unsafe {
                DeleteProcThreadAttributeList(self.0);
            }
        }
    }
    let list = AttributeList(list);
    if unsafe {
        UpdateProcThreadAttribute(
            list.0,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            (&nul.0 as *const HANDLE).cast(),
            std::mem::size_of::<HANDLE>(),
            ptr::null_mut(),
            ptr::null(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = nul.0;
    startup.StartupInfo.hStdOutput = nul.0;
    startup.StartupInfo.hStdError = nul.0;
    startup.lpAttributeList = list.0;
    let mut info = PROCESS_INFORMATION::default();
    const DETACHED_PROCESS: u32 = 8;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    if unsafe {
        CreateProcessW(
            ptr::null(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | EXTENDED_STARTUPINFO_PRESENT,
            ptr::null(),
            ptr::null(),
            &startup.StartupInfo,
            &mut info,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let _thread = OwnedHandle(info.hThread);
    Ok(DetachedChild(OwnedHandle(info.hProcess)))
}

fn quote_arg(arg: &[u16]) -> Vec<u16> {
    let mut quoted = vec![b'"' as u16];
    let mut slashes = 0;
    for &ch in arg {
        if ch == b'\\' as u16 {
            slashes += 1;
            continue;
        }
        if ch == b'"' as u16 {
            quoted.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2 + 1));
        } else {
            quoted.extend(std::iter::repeat_n(b'\\' as u16, slashes));
        }
        slashes = 0;
        quoted.push(ch);
    }
    quoted.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2));
    quoted.push(b'"' as u16);
    quoted
}

pub(crate) fn exchange(
    endpoint: &Endpoint,
    payload: &[u8],
    timeout: Duration,
    max_frame_bytes: usize,
) -> Result<Vec<u8>, IpcError> {
    raw_exchange(endpoint, payload, timeout, max_frame_bytes)
}

#[cfg(test)]
pub(crate) fn raw_exchange(
    endpoint: &Endpoint,
    payload: &[u8],
    timeout: Duration,
    max_frame_bytes: usize,
) -> Result<Vec<u8>, IpcError> {
    exchange_inner(endpoint, payload, timeout, max_frame_bytes)
}

#[cfg(not(test))]
fn raw_exchange(
    endpoint: &Endpoint,
    payload: &[u8],
    timeout: Duration,
    max_frame_bytes: usize,
) -> Result<Vec<u8>, IpcError> {
    exchange_inner(endpoint, payload, timeout, max_frame_bytes)
}

fn exchange_inner(
    endpoint: &Endpoint,
    payload: &[u8],
    timeout: Duration,
    max_frame_bytes: usize,
) -> Result<Vec<u8>, IpcError> {
    if payload.len() > max_frame_bytes {
        return Err(IpcError::FrameTooLarge {
            size: payload.len(),
            limit: max_frame_bytes,
        });
    }
    let deadline = Instant::now() + timeout;
    let handle = open_client_pipe(endpoint, deadline)?;
    write_frame(handle.0, payload, deadline)?;
    let response = read_frame(handle.0, max_frame_bytes, deadline)?;
    // The server may disconnect only after the client has consumed the response.
    write_all(handle.0, &[1], deadline)?;
    Ok(response)
}

fn open_client_pipe(endpoint: &Endpoint, deadline: Instant) -> Result<OwnedHandle, IpcError> {
    loop {
        if Instant::now() >= deadline {
            return Err(IpcError::DeadlineExceeded);
        }
        let handle = unsafe {
            CreateFileW(
                endpoint.pipe.as_ptr(),
                0x8000_0000 | 0x4000_0000,
                0,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                ptr::null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            let handle = OwnedHandle(handle);
            validate_peer_user(handle.0, true)?;
            return Ok(handle);
        }
        let error = unsafe { GetLastError() };
        if error == ERROR_FILE_NOT_FOUND {
            return Err(IpcError::Unavailable);
        }
        if error != ERROR_PIPE_BUSY && error != 233 {
            return Err(io::Error::from_raw_os_error(error as i32).into());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(IpcError::DeadlineExceeded);
        }
        let milliseconds = remaining
            .as_nanos()
            .div_ceil(1_000_000)
            .clamp(1, (u32::MAX - 1) as u128) as u32;
        if unsafe {
            windows_sys::Win32::System::Pipes::WaitNamedPipeW(endpoint.pipe.as_ptr(), milliseconds)
        } == 0
        {
            let wait_error = unsafe { GetLastError() };
            if wait_error == ERROR_FILE_NOT_FOUND {
                return Err(IpcError::Unavailable);
            }
            if wait_error == 121 {
                return Err(IpcError::DeadlineExceeded);
            }
            if wait_error != ERROR_PIPE_BUSY && wait_error != 233 {
                return Err(io::Error::from_raw_os_error(wait_error as i32).into());
            }
        }
    }
}

fn validate_peer_user(pipe: HANDLE, server: bool) -> Result<(), IpcError> {
    let mut pid = 0;
    let ok = unsafe {
        if server {
            GetNamedPipeServerProcessId(pipe, &mut pid)
        } else {
            GetNamedPipeClientProcessId(pipe, &mut pid)
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    let process = OwnedHandle(process);
    if crate::endpoint::process_user_identity(process.0)?
        != crate::endpoint::current_user_identity_for_acl()?
    {
        return Err(IpcError::Protocol(
            "named pipe peer user SID does not match current user".into(),
        ));
    }
    Ok(())
}

pub(crate) fn serve<F, E>(
    endpoint: &Endpoint,
    config: DaemonConfig,
    handler: &mut F,
) -> Result<(), IpcError>
where
    F: FnMut(Value) -> Result<Value, E>,
    E: std::fmt::Display,
{
    let security_descriptor = create_user_only_descriptor()?;
    let security_attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security_descriptor.0,
        bInheritHandle: 0,
    };
    let pipe = unsafe {
        CreateNamedPipeW(
            endpoint.pipe.as_ptr(),
            0x0000_0003 | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            64 * 1024,
            64 * 1024,
            0,
            &security_attributes,
        )
    };
    let pipe_error = if pipe == INVALID_HANDLE_VALUE {
        unsafe { GetLastError() }
    } else {
        0
    };
    drop(security_descriptor);
    if pipe == INVALID_HANDLE_VALUE {
        let error = pipe_error;
        if error == ERROR_ACCESS_DENIED || error == ERROR_PIPE_BUSY {
            return Err(IpcError::AlreadyRunning);
        }
        return Err(io::Error::from_raw_os_error(error as i32).into());
    }
    let pipe = OwnedHandle(pipe);
    let started = Instant::now();
    let mut last_activity = started;

    loop {
        let idle_left = config.idle_timeout.saturating_sub(last_activity.elapsed());
        if idle_left.is_zero() {
            return Ok(());
        }
        match connect_with_idle(pipe.0, idle_left) {
            Ok(false) => return Ok(()),
            Ok(true) => {}
            Err(IpcError::Io(error)) if ordinary_disconnect(&error) => {
                unsafe {
                    DisconnectNamedPipe(pipe.0);
                }
                continue;
            }
            Err(error) => return Err(error),
        }
        if validate_peer_user(pipe.0, false).is_err() {
            unsafe {
                DisconnectNamedPipe(pipe.0);
            }
            continue;
        }
        let remaining_idle = config.idle_timeout.saturating_sub(last_activity.elapsed());
        let result = serve_connection(pipe.0, &config, started, remaining_idle, handler);
        unsafe {
            DisconnectNamedPipe(pipe.0);
        }
        match result {
            Ok(ConnectionOutcome::Request) | Ok(ConnectionOutcome::Control) => {
                last_activity = Instant::now()
            }
            Ok(ConnectionOutcome::Stop) => return Ok(()),
            Err(
                IpcError::DeadlineExceeded | IpcError::Protocol(_) | IpcError::FrameTooLarge { .. },
            ) => {}
            Err(IpcError::Io(error)) if ordinary_disconnect(&error) => {}
            Err(error) => return Err(error),
        }
    }
}

fn ordinary_disconnect(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::UnexpectedEof
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::WriteZero
    ) || matches!(error.raw_os_error(), Some(109 | 232 | 233 | 995))
}

fn create_user_only_descriptor() -> Result<OwnedLocal, IpcError> {
    let sid = crate::endpoint::current_user_identity_for_acl()?;
    let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut descriptor: *mut c_void = ptr::null_mut();
    let mut size = 0u32;
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            &mut size,
        )
    } == 0
    {
        return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32).into());
    }
    Ok(OwnedLocal(descriptor))
}

struct OwnedLocal(*mut c_void);
impl Drop for OwnedLocal {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::LocalFree(self.0);
            }
        }
    }
}

fn connect_with_idle(pipe: HANDLE, idle_left: Duration) -> Result<bool, IpcError> {
    let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    if event.is_null() {
        return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32).into());
    }
    let event = OwnedHandle(event);
    let mut overlapped = OVERLAPPED {
        hEvent: event.0,
        ..Default::default()
    };
    let connected = unsafe { ConnectNamedPipe(pipe, &mut overlapped) };
    if connected != 0 {
        return Ok(true);
    }
    let error = unsafe { GetLastError() };
    if error == ERROR_PIPE_CONNECTED {
        return Ok(true);
    }
    if error != ERROR_IO_PENDING {
        return Err(io::Error::from_raw_os_error(error as i32).into());
    }

    let deadline = Instant::now() + idle_left;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            cancel_and_join(pipe, &overlapped);
            return Ok(false);
        }
        let wait =
            unsafe { WaitForSingleObject(event.0, remaining.as_millis().clamp(1, 100) as u32) };
        if wait == WAIT_TIMEOUT {
            continue;
        }
        if wait != WAIT_OBJECT_0 {
            let error = unsafe { GetLastError() };
            cancel_and_join(pipe, &overlapped);
            return Err(io::Error::from_raw_os_error(error as i32).into());
        }
        let mut transferred = 0u32;
        if unsafe { GetOverlappedResult(pipe, &overlapped, &mut transferred, 0) } != 0 {
            return Ok(true);
        }
        let error = unsafe { GetLastError() };
        if error == ERROR_PIPE_CONNECTED {
            return Ok(true);
        }
        return Err(io::Error::from_raw_os_error(error as i32).into());
    }
}

enum ConnectionOutcome {
    Request,
    Control,
    Stop,
}

fn serve_connection<F, E>(
    pipe: HANDLE,
    config: &DaemonConfig,
    started: Instant,
    remaining_idle: Duration,
    handler: &mut F,
) -> Result<ConnectionOutcome, IpcError>
where
    F: FnMut(Value) -> Result<Value, E>,
    E: std::fmt::Display,
{
    let deadline = Instant::now() + config.request_timeout.min(remaining_idle);
    let incoming = match read_frame(pipe, config.max_frame_bytes, deadline) {
        Ok(bytes) => match serde_json::from_slice::<RequestEnvelope>(&bytes) {
            Ok(envelope) => match envelope.validate() {
                Ok(incoming) => incoming,
                Err(error) => {
                    send_response(
                        pipe,
                        ResponseEnvelope::failure(error.code, error.message),
                        config.max_frame_bytes,
                        deadline,
                    )?;
                    return Err(IpcError::Protocol("invalid request envelope".into()));
                }
            },
            Err(error) => {
                send_response(
                    pipe,
                    ResponseEnvelope::failure("malformed_json", error.to_string()),
                    config.max_frame_bytes,
                    deadline,
                )?;
                return Err(IpcError::Protocol("malformed request JSON".into()));
            }
        },
        Err(error @ IpcError::FrameTooLarge { .. }) => {
            return Err(error);
        }
        Err(error) => return Err(error),
    };

    let (response, outcome) = match incoming {
        Incoming::Request(value) => {
            let response = match handler(value) {
                Ok(value) => ResponseEnvelope::success(value),
                Err(error) => ResponseEnvelope::failure("handler_error", error.to_string()),
            };
            (response, ConnectionOutcome::Request)
        }
        Incoming::Status => (
            ResponseEnvelope::success(json!({
                "running": true,
                "uptime_ms": started.elapsed().as_millis().min(u64::MAX as u128) as u64,
            })),
            ConnectionOutcome::Control,
        ),
        Incoming::Stop => (
            ResponseEnvelope::success(json!({"stopped": true})),
            ConnectionOutcome::Stop,
        ),
    };
    send_response(pipe, response, config.max_frame_bytes, deadline)?;
    Ok(outcome)
}

fn send_response(
    pipe: HANDLE,
    response: ResponseEnvelope,
    max_frame_bytes: usize,
    deadline: Instant,
) -> Result<(), IpcError> {
    let mut bytes = response.encode();
    if bytes.len() > max_frame_bytes {
        bytes = ResponseEnvelope::failure(
            "response_too_large",
            "response exceeded configured frame limit",
        )
        .encode();
    }
    if bytes.len() > max_frame_bytes {
        return Err(IpcError::FrameTooLarge {
            size: bytes.len(),
            limit: max_frame_bytes,
        });
    }
    write_frame(pipe, &bytes, deadline)?;
    let mut ack = [0];
    read_exact(pipe, &mut ack, deadline)?;
    if ack != [1] {
        return Err(IpcError::Protocol(
            "invalid response acknowledgement".into(),
        ));
    }
    Ok(())
}

fn write_frame(pipe: HANDLE, payload: &[u8], deadline: Instant) -> Result<(), IpcError> {
    let size = u32::try_from(payload.len()).map_err(|_| IpcError::FrameTooLarge {
        size: payload.len(),
        limit: u32::MAX as usize,
    })?;
    write_all(pipe, &size.to_le_bytes(), deadline)?;
    write_all(pipe, payload, deadline)
}

fn read_frame(
    pipe: HANDLE,
    max_frame_bytes: usize,
    deadline: Instant,
) -> Result<Vec<u8>, IpcError> {
    let mut length = [0u8; 4];
    read_exact(pipe, &mut length, deadline)?;
    let size = u32::from_le_bytes(length) as usize;
    if size > max_frame_bytes {
        return Err(IpcError::FrameTooLarge {
            size,
            limit: max_frame_bytes,
        });
    }
    let mut body = vec![0; size];
    read_exact(pipe, &mut body, deadline)?;
    Ok(body)
}

fn read_exact(pipe: HANDLE, mut output: &mut [u8], deadline: Instant) -> Result<(), IpcError> {
    while !output.is_empty() {
        let read = read_once(pipe, output, deadline)?;
        if read == 0 {
            return Err(IpcError::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "IPC peer closed frame",
            )));
        }
        output = &mut output[read..];
    }
    Ok(())
}

fn write_all(pipe: HANDLE, mut input: &[u8], deadline: Instant) -> Result<(), IpcError> {
    while !input.is_empty() {
        let written = write_once(pipe, input, deadline)?;
        if written == 0 {
            return Err(IpcError::Io(io::Error::new(
                io::ErrorKind::WriteZero,
                "IPC peer accepted no frame bytes",
            )));
        }
        input = &input[written..];
    }
    Ok(())
}

fn read_once(pipe: HANDLE, output: &mut [u8], deadline: Instant) -> Result<usize, IpcError> {
    if Instant::now() >= deadline {
        return Err(IpcError::DeadlineExceeded);
    }
    let (event, overlapped) = new_overlapped()?;
    let mut transferred = 0u32;
    let ok = unsafe {
        ReadFile(
            pipe,
            output.as_mut_ptr(),
            output.len().min(u32::MAX as usize) as u32,
            &mut transferred,
            overlapped,
        )
    };
    finish_io(pipe, event, overlapped, ok, &mut transferred, deadline)?;
    Ok(transferred as usize)
}

fn write_once(pipe: HANDLE, input: &[u8], deadline: Instant) -> Result<usize, IpcError> {
    if Instant::now() >= deadline {
        return Err(IpcError::DeadlineExceeded);
    }
    let (event, overlapped) = new_overlapped()?;
    let mut transferred = 0u32;
    let ok = unsafe {
        WriteFile(
            pipe,
            input.as_ptr(),
            input.len().min(u32::MAX as usize) as u32,
            &mut transferred,
            overlapped,
        )
    };
    finish_io(pipe, event, overlapped, ok, &mut transferred, deadline)?;
    Ok(transferred as usize)
}

fn new_overlapped() -> Result<(OwnedHandle, *mut OVERLAPPED), IpcError> {
    let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    if event.is_null() {
        return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32).into());
    }
    let event = OwnedHandle(event);
    let mut overlapped = Box::new(OVERLAPPED::default());
    overlapped.hEvent = event.0;
    let ptr = Box::into_raw(overlapped);
    // The operation completion is joined in finish_io before the box and event are dropped.
    Ok((event, ptr))
}

fn finish_io(
    pipe: HANDLE,
    event: OwnedHandle,
    overlapped: *mut OVERLAPPED,
    started: i32,
    transferred: &mut u32,
    deadline: Instant,
) -> Result<(), IpcError> {
    let error = if started == 0 {
        unsafe { GetLastError() }
    } else {
        0
    };
    if started == 0 && error != ERROR_IO_PENDING {
        unsafe {
            drop(Box::from_raw(overlapped));
        }
        return Err(io::Error::from_raw_os_error(error as i32).into());
    }
    if started == 0 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let wait_ms = if remaining.is_zero() {
            0
        } else {
            remaining
                .as_nanos()
                .div_ceil(1_000_000)
                .clamp(1, (u32::MAX - 1) as u128) as u32
        };
        let wait = unsafe { WaitForSingleObject(event.0, wait_ms) };
        if wait != WAIT_OBJECT_0 {
            let error = unsafe { GetLastError() };
            cancel_and_join(pipe, unsafe { &*overlapped });
            unsafe {
                drop(Box::from_raw(overlapped));
            }
            return if wait == WAIT_TIMEOUT {
                Err(IpcError::DeadlineExceeded)
            } else {
                Err(io::Error::from_raw_os_error(error as i32).into())
            };
        }
        if unsafe { GetOverlappedResult(pipe, overlapped, transferred, 0) } == 0 {
            let error = unsafe { GetLastError() };
            unsafe {
                drop(Box::from_raw(overlapped));
            }
            return Err(io::Error::from_raw_os_error(error as i32).into());
        }
    }
    unsafe {
        drop(Box::from_raw(overlapped));
    }
    Ok(())
}

fn cancel_and_join(pipe: HANDLE, overlapped: &OVERLAPPED) {
    unsafe {
        CancelIoEx(pipe, overlapped);
        let mut transferred = 0u32;
        GetOverlappedResult(pipe, overlapped, &mut transferred, 1);
    }
}

#[cfg(test)]
pub(crate) fn write_partial_frame(
    endpoint: &Endpoint,
    declared_len: u32,
    bytes: &[u8],
) -> Result<(), IpcError> {
    let handle = open_client_pipe(endpoint, Instant::now() + Duration::from_secs(1))?;
    let deadline = Instant::now() + Duration::from_secs(1);
    write_all(handle.0, &declared_len.to_le_bytes(), deadline)?;
    write_all(handle.0, bytes, deadline)
}

#[cfg(test)]
pub(crate) fn probe_stalled_connection(
    endpoint: &Endpoint,
    hold_for: Duration,
) -> Result<(), IpcError> {
    let _handle = open_client_pipe(endpoint, Instant::now() + Duration::from_secs(1))?;
    std::thread::sleep(hold_for);
    Ok(())
}

#[cfg(test)]
pub(crate) fn probe_oversized_header(
    endpoint: &Endpoint,
    declared_size: u32,
    timeout: Duration,
) -> Result<(), IpcError> {
    let handle = open_client_pipe(endpoint, Instant::now() + timeout)?;
    let deadline = Instant::now() + timeout;
    write_all(handle.0, &declared_size.to_le_bytes(), deadline)?;
    let mut byte = [0u8; 1];
    match read_once(handle.0, &mut byte, deadline) {
        Err(IpcError::Io(error)) if ordinary_disconnect(&error) => Ok(()),
        Err(IpcError::DeadlineExceeded) => Err(IpcError::Protocol(
            "server did not reject oversized frame".into(),
        )),
        Err(error) => Err(error),
        Ok(_) => Err(IpcError::Protocol(
            "oversized request unexpectedly received a response".into(),
        )),
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;
    use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, EqualSid, GetAce, GetSecurityDescriptorDacl,
    };

    #[test]
    fn user_only_descriptor_has_one_allow_ace_for_current_sid() {
        let descriptor = create_user_only_descriptor().unwrap();
        let mut present = 0;
        let mut defaulted = 0;
        let mut acl = ptr::null_mut();
        assert_ne!(
            unsafe {
                GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut acl, &mut defaulted)
            },
            0
        );
        assert_ne!(present, 0);
        assert!(!acl.is_null());
        assert_eq!(unsafe { (*acl).AceCount }, 1);
        let mut ace = ptr::null_mut();
        assert_ne!(unsafe { GetAce(acl, 0, &mut ace) }, 0);
        let ace = unsafe { &*ace.cast::<ACCESS_ALLOWED_ACE>() };
        assert_eq!(ace.Header.AceType, 0); // ACCESS_ALLOWED_ACE_TYPE
        assert_eq!(ace.Mask, 0x1000_0000); // GENERIC_ALL
        let expected: Vec<u16> = crate::endpoint::current_user_identity_for_acl()
            .unwrap()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut sid = ptr::null_mut();
        assert_ne!(
            unsafe { ConvertStringSidToSidW(expected.as_ptr(), &mut sid) },
            0
        );
        let sid = OwnedLocal(sid);
        assert_ne!(
            unsafe { EqualSid((&ace.SidStart as *const u32).cast_mut().cast(), sid.0) },
            0
        );
    }
}
