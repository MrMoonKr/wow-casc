//! Bounded decoding of accessible WDC4/WDC5 DB2 records.

mod binary;
mod records;
mod schema;

use crate::{CodecError, Result};
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct Db2DecodeOptions {
    pub table_name: String,
    pub build: Option<u32>,
    pub locale: Option<String>,
    pub limit: Option<usize>,
    /// Repeated `Field=Value` predicates, combined with AND.
    pub filter: Vec<String>,
    pub dbd_cache_dir: Option<PathBuf>,
    pub offline: bool,
}

pub fn decode_db2(bytes: &[u8], options: &Db2DecodeOptions) -> Result<serde_json::Value> {
    if bytes.len() > 256 * 1024 * 1024 {
        return Err(CodecError::InputTooLarge {
            format: "DB2",
            limit: 256 * 1024 * 1024,
        });
    }
    let header = binary::Header::parse(bytes)?;
    let selected = schema::load_schema(
        &options.table_name,
        options.build,
        header.layout,
        options.dbd_cache_dir.as_deref(),
        options.offline,
    )
    .ok_or_else(|| {
        CodecError::invalid(
            "DB2",
            format!(
                "DBD schema unavailable for {} layout {:08X}{}",
                options.table_name,
                header.layout,
                if options.offline { " (offline)" } else { "" }
            ),
        )
    })?;
    records::decode(bytes, options, &header, &selected.fields)
}

#[cfg(test)]
mod tests;
