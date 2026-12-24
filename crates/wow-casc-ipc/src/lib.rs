//! Local, per-user request/response transport for a long-lived application daemon.
//!
//! Applications keep their own state in the handler closure. The transport only
//! carries bounded JSON values and never depends on CASC or another application.

mod endpoint;
mod platform;
mod protocol;

use std::{
    ffi::OsStr,
    fmt::Display,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use endpoint::Endpoint;
use protocol::{ControlRequest, RawResponseEnvelope, RequestEnvelope, ResponseEnvelope};
use serde_json::{Value, value::RawValue};
use thiserror::Error;

pub use protocol::PROTOCOL_VERSION;

const DEFAULT_MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const MAX_CONFIGURED_FRAME_BYTES: usize = 256 * 1024 * 1024;
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_STARTUP_TIMEOUT: Duration = Duration::from_secs(8);

/// Configuration for one deterministic, current-user-only endpoint.
#[derive(Clone, Debug)]
pub struct DaemonConfig {
    namespace: String,
    idle_timeout: Duration,
    request_timeout: Duration,
    startup_timeout: Duration,
    max_frame_bytes: usize,
}

impl DaemonConfig {
    /// Derive the endpoint from an application namespace and the current OS user.
    pub fn for_current_user(namespace: impl Into<String>) -> Result<Self, IpcError> {
        let namespace = namespace.into();
        if namespace.is_empty() || namespace.len() > 128 || namespace.chars().any(char::is_control)
        {
            return Err(IpcError::InvalidConfig(
                "namespace must be 1..=128 printable characters".into(),
            ));
        }
        Ok(Self {
            namespace,
            idle_timeout: Duration::from_secs(300),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            startup_timeout: DEFAULT_STARTUP_TIMEOUT,
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
        })
    }

    /// Set the idle lifetime. The default is 300 seconds.
    pub fn with_idle_timeout(mut self, timeout: Duration) -> Self {
        self.idle_timeout = timeout;
        self
    }

    /// Bound each request/response transport exchange. The default is 10 seconds.
    pub fn with_request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    /// Bound on-demand daemon startup polling. The default is 8 seconds.
    pub fn with_startup_timeout(mut self, timeout: Duration) -> Self {
        self.startup_timeout = timeout;
        self
    }

    /// Set a bounded JSON frame size. Values above 256 MiB are rejected.
    pub fn with_max_frame_bytes(mut self, bytes: usize) -> Result<Self, IpcError> {
        if !(1..=MAX_CONFIGURED_FRAME_BYTES).contains(&bytes) {
            return Err(IpcError::InvalidConfig(format!(
                "max frame size must be 1..={MAX_CONFIGURED_FRAME_BYTES} bytes"
            )));
        }
        self.max_frame_bytes = bytes;
        Ok(self)
    }

    fn endpoint(&self) -> Result<Endpoint, IpcError> {
        Endpoint::for_namespace(&self.namespace)
    }
}

/// Transport and protocol failures.
#[derive(Debug, Error)]
pub enum IpcError {
    #[error("invalid daemon configuration: {0}")]
    InvalidConfig(String),
    #[error("local daemon endpoint is unavailable")]
    Unavailable,
    #[error("daemon endpoint is already owned by another server")]
    AlreadyRunning,
    #[error("IPC request deadline expired")]
    DeadlineExceeded,
    #[error("IPC frame exceeds configured limit ({size} > {limit} bytes)")]
    FrameTooLarge { size: usize, limit: usize },
    #[error("invalid IPC protocol message: {0}")]
    Protocol(String),
    #[error("daemon returned {code}: {message}")]
    Remote { code: String, message: String },
    #[error("failed to launch daemon: {0}")]
    Launch(String),
    #[error("daemon did not become available before startup deadline")]
    StartupTimeout,
    #[error("local IPC operation failed: {0}")]
    Io(#[from] std::io::Error),
}

/// A connected daemon client. Cloning is cheap and safe across caller threads.
#[derive(Clone, Debug)]
pub struct DaemonClient {
    config: DaemonConfig,
}

/// A point-in-time response from the daemon's control endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaemonStatus {
    pub running: bool,
    pub uptime: Option<Duration>,
}

impl DaemonClient {
    pub fn new(config: DaemonConfig) -> Self {
        Self { config }
    }

    /// Send one JSON value to the server's long-lived handler.
    pub fn request(&self, request: Value) -> Result<Value, IpcError> {
        self.request_until(request, deadline_after(self.config.request_timeout)?)
    }

    /// Send one JSON value and return the response payload as owned raw JSON.
    ///
    /// Envelope validation, remote errors, deadlines, framing and retry policy
    /// are identical to [`DaemonClient::request`]. The returned value borrows
    /// nothing from the client or the transport buffer.
    pub fn request_raw(&self, request: Value) -> Result<Box<RawValue>, IpcError> {
        self.request_raw_until(request, deadline_after(self.config.request_timeout)?)
    }

    fn request_until(&self, request: Value, deadline: Instant) -> Result<Value, IpcError> {
        let response = self.exchange_request_until(request, deadline)?;
        ResponseEnvelope::decode(&response)?.into_result()
    }

    fn request_raw_until(
        &self,
        request: Value,
        deadline: Instant,
    ) -> Result<Box<RawValue>, IpcError> {
        let response = self.exchange_request_until(request, deadline)?;
        RawResponseEnvelope::decode(&response)?.into_result()
    }

    fn exchange_request_until(
        &self,
        request: Value,
        deadline: Instant,
    ) -> Result<Vec<u8>, IpcError> {
        let body = serde_json::to_vec(&RequestEnvelope::request(request))
            .map_err(|e| IpcError::Protocol(e.to_string()))?;
        self.exchange_until(&body, deadline)
    }

    /// Query only this user's deterministic daemon endpoint.
    pub fn status(&self) -> Result<DaemonStatus, IpcError> {
        let body = serde_json::to_vec(&RequestEnvelope::control(ControlRequest::Status))
            .map_err(|e| IpcError::Protocol(e.to_string()))?;
        let response = match self.exchange(&body) {
            Ok(response) => response,
            Err(IpcError::Unavailable) => {
                return Ok(DaemonStatus {
                    running: false,
                    uptime: None,
                });
            }
            Err(error) => return Err(error),
        };
        let value = ResponseEnvelope::decode(&response)?.into_result()?;
        let running = value
            .get("running")
            .and_then(Value::as_bool)
            .ok_or_else(|| IpcError::Protocol("status response omitted boolean running".into()))?;
        let uptime_ms = value.get("uptime_ms").and_then(Value::as_u64);
        Ok(DaemonStatus {
            running,
            uptime: uptime_ms.map(Duration::from_millis),
        })
    }

    /// Ask this user's daemon to stop. Returns `false` when no daemon is running.
    pub fn stop(&self) -> Result<bool, IpcError> {
        let body = serde_json::to_vec(&RequestEnvelope::control(ControlRequest::Stop))
            .map_err(|e| IpcError::Protocol(e.to_string()))?;
        let response = match self.exchange(&body) {
            Ok(response) => response,
            Err(IpcError::Unavailable) => return Ok(false),
            Err(error) => return Err(error),
        };
        let value = ResponseEnvelope::decode(&response)?.into_result()?;
        value
            .get("stopped")
            .and_then(Value::as_bool)
            .ok_or_else(|| IpcError::Protocol("stop response omitted boolean stopped".into()))
    }

    /// Send a request, starting the supplied executable on demand when absent.
    ///
    /// `launch_args` are owned by the embedding application and should include
    /// its internal server-mode arguments. Child stdio is detached, and Windows
    /// launches are detached from the console. Concurrent launchers are safe because
    /// only one process can bind the endpoint.
    pub fn request_or_start<I, S>(
        &self,
        executable: impl AsRef<Path>,
        launch_args: I,
        request: Value,
    ) -> Result<Value, IpcError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.request_or_start_with(executable, launch_args, request, |request, deadline| {
            self.request_until(request, deadline)
        })
    }

    /// Send a request with on-demand startup, returning the response payload as
    /// owned raw JSON. Startup, retry, deadline and no-replay behavior match
    /// [`DaemonClient::request_or_start`].
    pub fn request_or_start_raw<I, S>(
        &self,
        executable: impl AsRef<Path>,
        launch_args: I,
        request: Value,
    ) -> Result<Box<RawValue>, IpcError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.request_or_start_with(executable, launch_args, request, |request, deadline| {
            self.request_raw_until(request, deadline)
        })
    }

    fn request_or_start_with<I, S, T, F>(
        &self,
        executable: impl AsRef<Path>,
        launch_args: I,
        request: Value,
        mut send: F,
    ) -> Result<T, IpcError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
        F: FnMut(Value, Instant) -> Result<T, IpcError>,
    {
        let deadline = deadline_after(self.config.startup_timeout)?;
        let mut attempt = || {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(IpcError::StartupTimeout);
            }
            let request_deadline = deadline.min(deadline_after(self.config.request_timeout)?);
            match send(request.clone(), request_deadline) {
                Err(IpcError::DeadlineExceeded) if request_deadline == deadline => {
                    Err(IpcError::StartupTimeout)
                }
                result => result,
            }
        };
        match attempt() {
            Ok(value) => return Ok(value),
            Err(IpcError::Unavailable) => {}
            Err(IpcError::DeadlineExceeded) if Instant::now() >= deadline => {
                return Err(IpcError::StartupTimeout);
            }
            Err(error) => return Err(error),
        }

        let mut command = Command::new(executable.as_ref());
        command
            .args(launch_args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        if Instant::now() >= deadline {
            return Err(IpcError::StartupTimeout);
        }
        // Process creation may itself block. Keep it inside the total startup budget.
        let (launched, result) = std::sync::mpsc::sync_channel(1);
        thread::spawn(move || {
            if Instant::now() >= deadline {
                return;
            }
            #[cfg(windows)]
            let child = platform::spawn_detached(&command);
            #[cfg(not(windows))]
            let child = command.spawn();
            match child {
                Ok(mut child) => {
                    let _ = launched.send(Ok(()));
                    // Reap the daemon when it exits, including a losing concurrent starter.
                    let _ = child.wait();
                }
                Err(error) => {
                    let _ = launched.send(Err(error.to_string()));
                }
            }
        });
        match result.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return Err(IpcError::Launch(error)),
            Err(_) => return Err(IpcError::StartupTimeout),
        }

        loop {
            match attempt() {
                Ok(value) => return Ok(value),
                Err(IpcError::Unavailable) => {}
                // A timed-out request may already have executed. Never replay it.
                Err(IpcError::DeadlineExceeded) if Instant::now() >= deadline => {
                    return Err(IpcError::StartupTimeout);
                }
                Err(error) => return Err(error),
            }
            if Instant::now() >= deadline {
                return Err(IpcError::StartupTimeout);
            }
            thread::sleep(
                Duration::from_millis(20).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
    }

    fn exchange(&self, body: &[u8]) -> Result<Vec<u8>, IpcError> {
        self.exchange_until(body, deadline_after(self.config.request_timeout)?)
    }

    fn exchange_until(&self, body: &[u8], deadline: Instant) -> Result<Vec<u8>, IpcError> {
        if body.len() > self.config.max_frame_bytes {
            return Err(IpcError::FrameTooLarge {
                size: body.len(),
                limit: self.config.max_frame_bytes,
            });
        }
        let endpoint = self.config.endpoint()?;
        let timeout = deadline.saturating_duration_since(Instant::now());
        if timeout.is_zero() {
            return Err(IpcError::DeadlineExceeded);
        }
        platform::exchange(&endpoint, body, timeout, self.config.max_frame_bytes)
    }
}

fn deadline_after(timeout: Duration) -> Result<Instant, IpcError> {
    Instant::now()
        .checked_add(timeout)
        .ok_or_else(|| IpcError::InvalidConfig("timeout exceeds the monotonic clock range".into()))
}

/// Run the daemon loop and reuse the handler closure for each application request.
///
/// The deadline bounds IPC reads and writes. A handler's own execution time is
/// controlled by the embedding application because it may own non-cancellable
/// storage work and caches.
pub fn serve<F, E>(config: DaemonConfig, mut handler: F) -> Result<(), IpcError>
where
    F: FnMut(Value) -> Result<Value, E>,
    E: Display,
{
    let endpoint = config.endpoint()?;
    platform::serve(&endpoint, config, &mut handler)
}

#[cfg(test)]
mod tests;
