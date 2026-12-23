//! Bounded decoding of accessible WDC4/WDC5 DB2 records.

mod binary;
mod generic;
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
    if !options.table_name.is_empty() && schema::validated_table_name(&options.table_name).is_none()
    {
        return Err(CodecError::invalid("DB2", "invalid table name"));
    }
    let selected = schema::load_schema(
        &options.table_name,
        options.build,
        header.layout,
        options.dbd_cache_dir.as_deref(),
        options.offline,
    );
    let mut decoded = if let Some(selected) = selected {
        let mut decoded = records::decode(bytes, options, &header, &selected.fields)?;
        decoded["schemaSource"] = serde_json::json!("dbd");
        decoded["schemaAvailable"] = serde_json::json!(true);
        decoded
    } else {
        generic::decode(bytes, options, &header)?
    };
    decoded["table"] = serde_json::json!(options.table_name);
    Ok(decoded)
}

#[cfg(test)]
mod tests;
