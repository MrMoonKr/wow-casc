#[cfg(unix)]
#[path = "unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;

#[cfg(any(unix, windows))]
pub(crate) use imp::{exchange, serve};

#[cfg(windows)]
pub(crate) use imp::spawn_detached;

#[cfg(test)]
pub(crate) use imp::raw_exchange;

#[cfg(test)]
pub(crate) use imp::{probe_oversized_header, probe_stalled_connection, write_partial_frame};
