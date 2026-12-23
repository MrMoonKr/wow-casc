use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        io::{AsRawFd, FromRawFd},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
    DaemonConfig, IpcError,
    endpoint::Endpoint,
    protocol::{Incoming, RequestEnvelope, ResponseEnvelope},
};

pub(crate) fn exchange(
    endpoint: &Endpoint,
    payload: &[u8],
    timeout: Duration,
    max_frame_bytes: usize,
) -> Result<Vec<u8>, IpcError> {
    raw_exchange(endpoint, payload, timeout, max_frame_bytes)
}

pub(crate) fn raw_exchange(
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
    validate_parent(&endpoint.parent).map_err(map_missing_endpoint)?;
    validate_socket(&endpoint.socket).map_err(map_missing_endpoint)?;
    let mut stream = connect_deadline(&endpoint.socket, deadline)?;
    validate_peer(&stream)?;
    write_frame(&mut stream, payload, deadline)?;
    read_frame(&mut stream, max_frame_bytes, deadline)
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
    ensure_private_parent(&endpoint.parent)?;
    // Hold this lock through cleanup. It serializes bind, stale removal and exit.
    let _startup_lock = startup_lock(endpoint)?;
    remove_stale_socket(endpoint)?;
    let pending = endpoint.parent.join("p.sock");
    remove_stale_socket_inner(
        &Endpoint {
            parent: endpoint.parent.clone(),
            socket: pending.clone(),
        },
        false,
    )?;
    let listener = UnixListener::bind(&pending)?;
    let pending_meta = fs::symlink_metadata(&pending)?;
    let _pending_cleanup = SocketCleanup {
        path: pending.clone(),
        dev: pending_meta.dev(),
        ino: pending_meta.ino(),
        uid: unsafe { libc::geteuid() },
    };
    fs::set_permissions(&pending, fs::Permissions::from_mode(0o600))?;
    fs::rename(&pending, &endpoint.socket)?;
    let socket_meta = fs::symlink_metadata(&endpoint.socket)?;
    if !socket_meta.file_type().is_socket() || socket_meta.uid() != unsafe { libc::geteuid() } {
        return Err(IpcError::InvalidConfig(
            "bound socket ownership or type check failed".into(),
        ));
    }
    let _cleanup = SocketCleanup {
        path: endpoint.socket.clone(),
        dev: socket_meta.dev(),
        ino: socket_meta.ino(),
        uid: unsafe { libc::geteuid() },
    };
    listener.set_nonblocking(true)?;

    let started = Instant::now();
    let mut last_activity = started;
    loop {
        let idle_left = config.idle_timeout.saturating_sub(last_activity.elapsed());
        if idle_left.is_zero() {
            return Ok(());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(true)?;
                if validate_peer(&stream).is_err() {
                    continue;
                }
                let remaining_idle = config.idle_timeout.saturating_sub(last_activity.elapsed());
                match serve_connection(&mut stream, &config, started, remaining_idle, handler) {
                    Ok(ConnectionOutcome::Request) | Ok(ConnectionOutcome::Control) => {
                        last_activity = Instant::now()
                    }
                    Ok(ConnectionOutcome::Stop) => return Ok(()),
                    Err(
                        IpcError::DeadlineExceeded
                        | IpcError::Protocol(_)
                        | IpcError::FrameTooLarge { .. },
                    ) => {}
                    Err(error) if matches!(error, IpcError::Io(ref e) if matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof | ErrorKind::ConnectionAborted | ErrorKind::WriteZero)) =>
                        {}
                    Err(error) => return Err(error),
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5).min(idle_left));
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

enum ConnectionOutcome {
    Request,
    Control,
    Stop,
}

fn serve_connection<F, E>(
    stream: &mut UnixStream,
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
    let incoming = match read_frame(stream, config.max_frame_bytes, deadline) {
        Ok(bytes) => match serde_json::from_slice::<RequestEnvelope>(&bytes) {
            Ok(envelope) => match envelope.validate() {
                Ok(incoming) => incoming,
                Err(error) => {
                    send_response(
                        stream,
                        ResponseEnvelope::failure(error.code, error.message),
                        config.max_frame_bytes,
                        deadline,
                    )?;
                    return Err(IpcError::Protocol("invalid request envelope".into()));
                }
            },
            Err(error) => {
                send_response(
                    stream,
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
    send_response(stream, response, config.max_frame_bytes, deadline)?;
    Ok(outcome)
}

fn send_response(
    stream: &mut UnixStream,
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
    write_frame(stream, &bytes, deadline)
}

fn write_frame(stream: &mut UnixStream, payload: &[u8], deadline: Instant) -> Result<(), IpcError> {
    let size = u32::try_from(payload.len()).map_err(|_| IpcError::FrameTooLarge {
        size: payload.len(),
        limit: u32::MAX as usize,
    })?;
    let mut frame = Vec::with_capacity(payload.len() + 4);
    frame.extend_from_slice(&size.to_le_bytes());
    frame.extend_from_slice(payload);
    write_all_deadline(stream, &frame, deadline)
}

fn read_frame(
    stream: &mut UnixStream,
    max_frame_bytes: usize,
    deadline: Instant,
) -> Result<Vec<u8>, IpcError> {
    let mut length = [0u8; 4];
    read_exact_deadline(stream, &mut length, deadline)?;
    let size = u32::from_le_bytes(length) as usize;
    if size > max_frame_bytes {
        return Err(IpcError::FrameTooLarge {
            size,
            limit: max_frame_bytes,
        });
    }
    let mut body = vec![0; size];
    read_exact_deadline(stream, &mut body, deadline)?;
    Ok(body)
}

fn read_exact_deadline(
    stream: &mut UnixStream,
    mut output: &mut [u8],
    deadline: Instant,
) -> Result<(), IpcError> {
    while !output.is_empty() {
        if Instant::now() >= deadline {
            return Err(IpcError::DeadlineExceeded);
        }
        match stream.read(output) {
            Ok(0) => {
                return Err(IpcError::Io(std::io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "IPC peer closed frame",
                )));
            }
            Ok(read) => output = &mut output[read..],
            Err(error) if error.kind() == ErrorKind::WouldBlock => wait_until(deadline)?,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

fn write_all_deadline(
    stream: &mut UnixStream,
    mut input: &[u8],
    deadline: Instant,
) -> Result<(), IpcError> {
    while !input.is_empty() {
        if Instant::now() >= deadline {
            return Err(IpcError::DeadlineExceeded);
        }
        match stream.write(input) {
            Ok(0) => {
                return Err(IpcError::Io(std::io::Error::new(
                    ErrorKind::WriteZero,
                    "IPC peer accepted no frame bytes",
                )));
            }
            Ok(written) => input = &input[written..],
            Err(error) if error.kind() == ErrorKind::WouldBlock => wait_until(deadline)?,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

fn wait_until(deadline: Instant) -> Result<(), IpcError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        Err(IpcError::DeadlineExceeded)
    } else {
        thread::sleep(Duration::from_millis(2).min(remaining));
        Ok(())
    }
}

fn map_connect_error(error: std::io::Error) -> IpcError {
    if matches!(
        error.kind(),
        ErrorKind::NotFound | ErrorKind::ConnectionRefused
    ) {
        IpcError::Unavailable
    } else {
        IpcError::Io(error)
    }
}

fn validate_parent(parent: &Path) -> Result<(), IpcError> {
    let metadata = fs::symlink_metadata(parent)?;
    if !metadata.is_dir()
        || metadata.file_type().is_symlink()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o777 != 0o700
    {
        return Err(IpcError::InvalidConfig(
            "IPC parent must be an owned real 0700 directory".into(),
        ));
    }
    Ok(())
}

fn ensure_private_parent(parent: &Path) -> Result<(), IpcError> {
    match DirBuilder::new().mode(0o700).create(parent) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    validate_parent(parent)
}

fn validate_socket(path: &Path) -> Result<fs::Metadata, IpcError> {
    validate_owned_socket(path, true)
}

fn validate_owned_socket(path: &Path, require_private: bool) -> Result<fs::Metadata, IpcError> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_socket()
        || metadata.uid() != unsafe { libc::geteuid() }
        || (require_private && metadata.mode() & 0o777 != 0o600)
    {
        return Err(IpcError::InvalidConfig(
            "IPC endpoint must be an owned real 0600 socket".into(),
        ));
    }
    Ok(metadata)
}

fn map_missing_endpoint(error: IpcError) -> IpcError {
    match error {
        IpcError::Io(error) => map_connect_error(error),
        other => other,
    }
}

fn startup_lock(endpoint: &Endpoint) -> Result<File, IpcError> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(endpoint.parent.join("daemon.lock"))?;
    let metadata = lock.metadata()?;
    if !metadata.is_file()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.mode() & 0o777 != 0o600
        || metadata.nlink() != 1
    {
        return Err(IpcError::InvalidConfig(
            "IPC startup lock must be an owned private regular file".into(),
        ));
    }
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        return if error.kind() == ErrorKind::WouldBlock {
            Err(IpcError::AlreadyRunning)
        } else {
            Err(error.into())
        };
    }
    Ok(lock)
}

fn remove_stale_socket(endpoint: &Endpoint) -> Result<(), IpcError> {
    remove_stale_socket_inner(endpoint, true)
}

fn remove_stale_socket_inner(endpoint: &Endpoint, require_private: bool) -> Result<(), IpcError> {
    validate_parent(&endpoint.parent)?;
    let metadata = match validate_owned_socket(&endpoint.socket, require_private) {
        Ok(metadata) => metadata,
        Err(IpcError::Io(error)) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    match connect_deadline(
        &endpoint.socket,
        Instant::now() + Duration::from_millis(100),
    ) {
        Ok(_) => return Err(IpcError::AlreadyRunning),
        Err(IpcError::Unavailable) => {}
        Err(error) => return Err(error),
    }
    let checked = validate_owned_socket(&endpoint.socket, require_private)?;
    if checked.dev() != metadata.dev() || checked.ino() != metadata.ino() {
        return Err(IpcError::AlreadyRunning);
    }
    // All participating servers hold daemon.lock across this identity check and unlink.
    fs::remove_file(&endpoint.socket)?;
    Ok(())
}

fn connect_deadline(path: &Path, deadline: Instant) -> Result<UnixStream, IpcError> {
    use std::{ffi::CString, mem, os::unix::ffi::OsStrExt};
    if Instant::now() >= deadline {
        return Err(IpcError::DeadlineExceeded);
    }
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| IpcError::InvalidConfig("socket path contains NUL".into()))?;
    let mut address: libc::sockaddr_un = unsafe { mem::zeroed() };
    address.sun_family = libc::AF_UNIX as _;
    let bytes = path.as_bytes_with_nul();
    if bytes.len() > address.sun_path.len() {
        return Err(IpcError::InvalidConfig(
            "Unix socket path is too long".into(),
        ));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(
            bytes.as_ptr(),
            address.sun_path.as_mut_ptr().cast(),
            bytes.len(),
        );
    }
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    stream.set_nonblocking(true)?;
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // BSD sockaddr_un includes a length byte, Linux does not.
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    {
        address.sun_len = mem::size_of::<libc::sockaddr_un>() as _;
    }
    let result = unsafe {
        libc::connect(
            fd,
            (&address as *const libc::sockaddr_un).cast(),
            mem::size_of_val(&address) as _,
        )
    };
    if result == 0 {
        return Ok(stream);
    }
    let error = std::io::Error::last_os_error();
    // Linux AF_UNIX returns EAGAIN for a full listen backlog, with no pending connect.
    if error.kind() == ErrorKind::WouldBlock {
        return Err(IpcError::DeadlineExceeded);
    }
    if error.raw_os_error() != Some(libc::EINPROGRESS) {
        return Err(map_connect_error(error));
    }
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(IpcError::DeadlineExceeded);
        }
        let mut poll = libc::pollfd {
            fd,
            events: libc::POLLOUT,
            revents: 0,
        };
        let result = unsafe {
            libc::poll(
                &mut poll,
                1,
                remaining.as_millis().clamp(1, i32::MAX as u128) as i32,
            )
        };
        if result < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(error.into());
        }
        if result == 0 {
            return Err(IpcError::DeadlineExceeded);
        }
        if let Some(error) = stream.take_error()? {
            return Err(map_connect_error(error));
        }
        return Ok(stream);
    }
}

fn validate_peer(stream: &UnixStream) -> Result<(), IpcError> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let uid = {
        let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of_val(&credentials) as libc::socklen_t;
        if unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut credentials as *mut libc::ucred).cast(),
                &mut len,
            )
        } != 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        if len as usize != std::mem::size_of_val(&credentials) {
            return Err(IpcError::Protocol("invalid peer credential size".into()));
        }
        credentials.uid
    };
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    let uid = {
        let mut uid = 0;
        let mut gid = 0;
        if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        uid
    };
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    )))]
    return Err(IpcError::InvalidConfig(
        "peer uid validation is unsupported on this Unix platform".into(),
    ));
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    if uid != unsafe { libc::geteuid() } {
        return Err(IpcError::Protocol(
            "Unix peer uid does not match current user".into(),
        ));
    }
    Ok(())
}

struct SocketCleanup {
    path: std::path::PathBuf,
    dev: u64,
    ino: u64,
    uid: u32,
}
impl Drop for SocketCleanup {
    fn drop(&mut self) {
        if let Ok(metadata) = fs::symlink_metadata(&self.path) {
            if metadata.file_type().is_socket()
                && metadata.dev() == self.dev
                && metadata.ino() == self.ino
                && metadata.uid() == self.uid
            {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn raw_socket(endpoint: &Endpoint) -> Result<UnixStream, IpcError> {
    UnixStream::connect(&endpoint.socket).map_err(map_connect_error)
}

#[cfg(test)]
pub(crate) fn write_partial_frame(
    endpoint: &Endpoint,
    header_size: u32,
    bytes: &[u8],
) -> Result<(), IpcError> {
    let mut stream = raw_socket(endpoint)?;
    stream.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(1);
    write_all_deadline(&mut stream, &header_size.to_le_bytes(), deadline)?;
    write_all_deadline(&mut stream, bytes, deadline)
}

#[cfg(test)]
pub(crate) fn probe_stalled_connection(
    endpoint: &Endpoint,
    hold_for: Duration,
) -> Result<(), IpcError> {
    let _stream = raw_socket(endpoint)?;
    thread::sleep(hold_for);
    Ok(())
}

#[cfg(test)]
pub(crate) fn probe_oversized_header(
    endpoint: &Endpoint,
    declared_size: u32,
    timeout: Duration,
) -> Result<(), IpcError> {
    let mut stream = raw_socket(endpoint)?;
    stream.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    write_all_deadline(&mut stream, &declared_size.to_le_bytes(), deadline)?;
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => return Ok(()),
            Ok(_) => {
                return Err(IpcError::Protocol(
                    "oversized request unexpectedly received a response".into(),
                ));
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => wait_until(deadline)?,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn endpoint(label: &str) -> Endpoint {
        let namespace = format!(
            "unix-security-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        Endpoint::for_namespace(&namespace).unwrap()
    }

    #[test]
    fn strict_parent_socket_permissions_and_symlink_checks() {
        let endpoint = endpoint("modes");
        ensure_private_parent(&endpoint.parent).unwrap();
        assert_eq!(
            fs::symlink_metadata(&endpoint.parent).unwrap().mode() & 0o777,
            0o700
        );
        fs::set_permissions(&endpoint.parent, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(validate_parent(&endpoint.parent).is_err());
        fs::set_permissions(&endpoint.parent, fs::Permissions::from_mode(0o700)).unwrap();
        let target = endpoint.parent.join("marker");
        fs::write(&target, b"keep").unwrap();
        symlink(&target, &endpoint.socket).unwrap();
        assert!(validate_socket(&endpoint.socket).is_err());
        assert!(remove_stale_socket(&endpoint).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"keep");
        fs::remove_file(&endpoint.socket).unwrap();
        fs::remove_file(&target).unwrap();
        fs::remove_dir(&endpoint.parent).unwrap();
    }

    #[test]
    fn startup_lock_is_exclusive_and_stale_socket_cleanup_preserves_live_socket() {
        let endpoint = endpoint("lock");
        ensure_private_parent(&endpoint.parent).unwrap();
        let lock = startup_lock(&endpoint).unwrap();
        assert!(matches!(
            startup_lock(&endpoint),
            Err(IpcError::AlreadyRunning)
        ));
        let listener = UnixListener::bind(&endpoint.socket).unwrap();
        fs::set_permissions(&endpoint.socket, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(matches!(
            remove_stale_socket(&endpoint),
            Err(IpcError::AlreadyRunning)
        ));
        assert!(endpoint.socket.exists());
        drop(listener);
        remove_stale_socket(&endpoint).unwrap();
        assert!(!endpoint.socket.exists());
        drop(lock);
        let lock = startup_lock(&endpoint).unwrap();
        drop(lock);
        fs::remove_file(endpoint.parent.join("daemon.lock")).unwrap();
        fs::remove_dir(&endpoint.parent).unwrap();
    }

    #[test]
    fn cleanup_does_not_remove_replacement_socket_and_zero_connect_budget_expires() {
        let endpoint = endpoint("replacement");
        ensure_private_parent(&endpoint.parent).unwrap();
        let first = UnixListener::bind(&endpoint.socket).unwrap();
        let metadata = fs::symlink_metadata(&endpoint.socket).unwrap();
        let cleanup = SocketCleanup {
            path: endpoint.socket.clone(),
            dev: metadata.dev(),
            ino: metadata.ino(),
            uid: metadata.uid(),
        };
        fs::remove_file(&endpoint.socket).unwrap();
        let second = UnixListener::bind(&endpoint.socket).unwrap();
        drop(cleanup);
        assert!(endpoint.socket.exists());
        assert!(matches!(
            connect_deadline(&endpoint.socket, Instant::now()),
            Err(IpcError::DeadlineExceeded)
        ));
        fs::remove_file(&endpoint.socket).unwrap();
        drop(first);
        drop(second);
        fs::remove_dir(&endpoint.parent).unwrap();
    }

    #[test]
    fn pending_socket_recovers_crash_before_chmod_without_relaxing_public_socket() {
        let endpoint = endpoint("pending");
        ensure_private_parent(&endpoint.parent).unwrap();
        let lock = startup_lock(&endpoint).unwrap();
        let listener = UnixListener::bind(&endpoint.socket).unwrap();
        fs::set_permissions(&endpoint.socket, fs::Permissions::from_mode(0o755)).unwrap();
        drop(listener);
        assert!(remove_stale_socket(&endpoint).is_err());
        remove_stale_socket_inner(&endpoint, false).unwrap();
        assert!(!endpoint.socket.exists());
        drop(lock);
        fs::remove_file(endpoint.parent.join("daemon.lock")).unwrap();
        fs::remove_dir(&endpoint.parent).unwrap();
    }

    #[test]
    fn local_socket_peer_credentials_match_current_user() {
        let (first, second) = UnixStream::pair().unwrap();
        validate_peer(&first).unwrap();
        validate_peer(&second).unwrap();
    }
}
