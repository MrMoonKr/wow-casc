//! Format-derived raw fields when a semantic DBD definition is unavailable.

use super::{
    Db2DecodeOptions,
    binary::*,
    records,
    schema::{SchemaField, ValueKind},
};
use crate::{CodecError, Result};
use serde_json::{Value, json};

pub(super) fn decode(bytes: &[u8], options: &Db2DecodeOptions, header: &Header) -> Result<Value> {
    if header.flags & 1 != 0 {
        return Err(CodecError::unsupported(
            "DB2",
            "sparse records require DBD types to locate variable-length fields",
        ));
    }
    if header.info_size / 24 != header.fields {
        return Err(invalid(
            "generic field count does not match storage descriptors",
        ));
    }
    let mut fields = vec![SchemaField {
        name: "ID".into(),
        kind: ValueKind::Integer { signed: false },
        width_hint: Some(32),
        count: 1,
        noninline: true,
        id: true,
        relation: false,
    }];
    let mut storage = Vec::new();
    let inline_id = header.sections.iter().all(|section| section.ids == 0);
    for index in 0..header.fields {
        let at = header.info_offset + index * 24;
        let kind = u32_at(bytes, at + 8)?;
        let width = u16_at(bytes, at + 2)? as usize;
        let count = if kind == 4 {
            let count = u32_at(bytes, at + 20)? as usize;
            if count == 0 || count > 4096 {
                return Err(invalid("generic pallet array count exceeds limits"));
            }
            count
        } else if kind == 0 && width > 64 {
            if !width.is_multiple_of(32) {
                return Err(CodecError::unsupported(
                    "DB2",
                    "generic wide field is not a multiple of 32 bits",
                ));
            }
            width / 32
        } else {
            1
        };
        let name = format!("field_{index}");
        fields.push(SchemaField {
            name: name.clone(),
            kind: ValueKind::Integer { signed: kind == 5 },
            width_hint: None,
            count,
            noninline: false,
            id: inline_id && index == header.id_index,
            relation: false,
        });
        storage.push(json!({"name": name, "storageType": kind, "bitWidth": width}));
    }
    if header.sections.iter().any(|s| s.relations != 0) {
        fields.push(SchemaField {
            name: "relation_id".into(),
            kind: ValueKind::Integer { signed: false },
            width_hint: Some(32),
            count: 1,
            noninline: true,
            id: false,
            relation: true,
        });
    }
    let mut decoded = records::decode(bytes, options, header, &fields)?;
    decoded["schemaSource"] = json!("generic");
    decoded["schemaAvailable"] = json!(false);
    decoded["fieldStorage"] = json!(storage);
    // Missing semantic types are independent from missing record sections.
    decoded["warnings"].as_array_mut().expect("decoder warnings are an array").push(json!(
        "DBD schema unavailable. field_N columns contain raw storage integers or arrays. String offsets and floating-point bits have not been interpreted."
    ));
    Ok(decoded)
}
