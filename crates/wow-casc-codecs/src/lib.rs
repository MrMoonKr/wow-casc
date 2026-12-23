//! Safe byte-oriented codecs used by wow-casc.

pub mod blp;
pub mod db2;
mod error;

pub use error::{CodecError, Result};
