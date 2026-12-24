use super::{
    Db2DecodeOptions,
    binary::*,
    schema::{SchemaField, ValueKind},
};
use crate::Result;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

fn number(raw: u64, width: usize, signed_storage: bool, field: &SchemaField) -> Value {
    match field.kind {
        ValueKind::String => Value::Null,
        ValueKind::Float => json!(f32::from_bits(raw as u32)),
        ValueKind::Integer { signed } => {
            let source = if signed_storage && width < 64 {
                (((raw << (64 - width)) as i64) >> (64 - width)) as u64
            } else {
                raw
            };
            let target = field
                .width_hint
                .map(usize::from)
                .unwrap_or(width)
                .clamp(1, 64);
            if signed {
                json!(((source << (64 - target)) as i64) >> (64 - target))
            } else {
                json!(if target == 64 {
                    source
                } else {
                    source & ((1u64 << target) - 1)
                })
            }
        }
    }
}

fn raw_value(record: &[u8], info: &Storage, id: u32) -> Result<u64> {
    if info.kind == 2 {
        return Ok(u64::from(*info.common.get(&id).unwrap_or(&info.arg)));
    }
    let raw = bits(record, info.offset, info.width)?;
    if info.kind == 3 {
        return info
            .pallet
            .get(raw as usize)
            .copied()
            .map(u64::from)
            .ok_or_else(|| invalid("pallet index outside data"));
    }
    Ok(raw)
}

fn string_value(text: &str, budget: &mut usize) -> Result<Value> {
    if text.len() > 1024 * 1024 || text.len() > *budget {
        return Err(invalid("decoded strings exceed safety limit"));
    }
    *budget -= text.len();
    Ok(Value::String(text.to_owned()))
}

fn charge_bytes(size: usize, budget: &mut usize) -> Result<()> {
    *budget = budget
        .checked_sub(size)
        .ok_or_else(|| invalid("decoded output exceeds safety limit"))?;
    Ok(())
}

fn value_string_bytes(value: &Value) -> usize {
    match value {
        Value::String(text) => text.len(),
        Value::Array(values) => values.iter().map(value_string_bytes).sum(),
        _ => 0,
    }
}

fn string_at(
    b: &[u8],
    offset: i128,
    strings: &[(usize, usize, usize)],
    budget: &mut usize,
) -> Result<Value> {
    if offset < 0 {
        return Err(invalid("negative string offset"));
    }
    let offset = usize::try_from(offset).map_err(|_| invalid("string offset overflow"))?;
    for &(logical, physical, size) in strings {
        if offset >= logical && offset - logical < size {
            let data = range(b, physical + offset - logical, size - (offset - logical))?;
            let len = data
                .iter()
                .position(|v| *v == 0)
                .ok_or_else(|| invalid("unterminated string"))?;
            let text =
                std::str::from_utf8(&data[..len]).map_err(|_| invalid("invalid UTF-8 string"))?;
            return string_value(text, budget);
        }
    }
    Err(invalid("string points outside accessible string tables"))
}

fn sparse_row(
    record: &[u8],
    fields: &[SchemaField],
    structures: &[(i16, usize)],
    id: u32,
    relation: u32,
    budget: &mut usize,
) -> Result<Map<String, Value>> {
    let mut row = Map::new();
    let mut at = 0;
    let mut index = 0;
    for field in fields {
        if field.noninline {
            if field.id {
                row.insert(field.name.clone(), json!(id));
            } else if field.relation {
                row.insert(field.name.clone(), json!(relation));
            }
            continue;
        }
        let (size, _) = *structures
            .get(index)
            .ok_or_else(|| invalid("missing sparse field structure"))?;
        index += 1;
        let width = field
            .width_hint
            .map(i32::from)
            .unwrap_or(32 - i32::from(size));
        if !(1..=64).contains(&width) {
            return Err(invalid("invalid sparse numeric width"));
        }
        let width = width as usize;
        let mut values = Vec::with_capacity(field.count);
        for _ in 0..field.count {
            if field.kind == ValueKind::String {
                let rest = range(record, at, record.len().saturating_sub(at))?;
                let length = rest
                    .iter()
                    .position(|v| *v == 0)
                    .ok_or_else(|| invalid("unterminated sparse string"))?;
                values.push(string_value(
                    std::str::from_utf8(&rest[..length])
                        .map_err(|_| invalid("invalid sparse UTF-8"))?,
                    budget,
                )?);
                at += length + 1;
            } else {
                let raw = bits(record, at * 8, width)?;
                values.push(number(raw, width, false, field));
                at += width.div_ceil(8);
            }
        }
        row.insert(
            field.name.clone(),
            if field.id {
                json!(id)
            } else if field.count == 1 {
                values.pop().unwrap()
            } else {
                Value::Array(values)
            },
        );
    }
    Ok(row)
}

pub(super) fn decode(
    b: &[u8],
    options: &Db2DecodeOptions,
    h: &Header,
    fields: &[SchemaField],
) -> Result<Value> {
    let sparse = h.flags & 1 != 0;
    let (info, metadata_end) = storage(b, h)?;
    if (!sparse && info.len() != h.fields)
        || fields.iter().filter(|f| !f.noninline).count() != h.fields
    {
        return Err(invalid(
            "DBD inline field count does not match storage descriptors",
        ));
    }
    let declared_rows: usize = h.sections.iter().map(|s| s.count + s.copies).sum();
    let elements: usize = fields.iter().map(|f| f.count).sum();
    if declared_rows.saturating_mul(elements) > 8_000_000 {
        return Err(invalid("decoded cell count exceeds safety limit"));
    }
    let filters: Vec<_> = options
        .filter
        .iter()
        .map(|text| {
            let (name, value) = text
                .split_once('=')
                .ok_or_else(|| invalid("filter must be Field=Value"))?;
            if !fields.iter().any(|f| f.name == name) {
                return Err(invalid(format!("unknown filter field {name}")));
            }
            Ok((name, value, serde_json::from_str::<Value>(value).ok()))
        })
        .collect::<Result<_>>()?;
    let mut warnings = Vec::new();
    let mut accessible = Vec::new();
    let mut strings = Vec::new();
    let mut logical_string = 0;
    let total_records: usize = h.sections.iter().map(|s| s.count * h.record_size).sum();
    let mut previous_records = 0;
    for (index, s) in h.sections.iter().enumerate() {
        let record_bytes = if sparse {
            s.records_end
                .checked_sub(s.offset)
                .ok_or_else(|| invalid("sparse records end precedes start"))?
        } else {
            s.count * h.record_size
        };
        let tail = s.ids + s.copies * 8 + s.map_count * 10 + s.relations;
        let size = record_bytes
            .checked_add(if sparse { 0 } else { s.strings })
            .and_then(|v| v.checked_add(tail))
            .ok_or_else(|| invalid("section size overflow"))?;
        if s.offset < metadata_end {
            return Err(invalid("section overlaps metadata"));
        }
        let data = b.get(
            s.offset
                ..s.offset
                    .checked_add(size)
                    .ok_or_else(|| invalid("section range overflow"))?,
        );
        if data.is_none()
            || (s.keyed
                && record_bytes > 0
                && data.unwrap()[..record_bytes].iter().all(|v| *v == 0))
        {
            warnings.push(format!("Section {index} unavailable or incomplete, skipped {} records. No cryptographic recovery attempted.", s.count));
        } else {
            if !sparse {
                strings.push((logical_string, s.offset + record_bytes, s.strings));
            }
            accessible.push((s, previous_records));
        }
        logical_string += s.strings;
        previous_records += record_bytes;
    }
    let mut rows = BTreeMap::<u32, Map<String, Value>>::new();
    let mut copies = Vec::new();
    let mut string_budget = 64 * 1024 * 1024;
    let row_key_bytes: usize = fields.iter().map(|f| f.name.len()).sum();
    for (s, previous) in accessible {
        let ids_at = if sparse {
            s.records_end
        } else {
            s.offset + s.count * h.record_size + s.strings
        };
        if s.ids != 0 && s.ids / 4 != s.count {
            return Err(invalid("ID list count mismatch"));
        }
        let copy_at = ids_at + s.ids;
        let relation_at =
            copy_at + s.copies * 8 + s.map_count * if h.flags & 2 != 0 { 10 } else { 6 };
        let mut relations = HashMap::new();
        if s.relations != 0 {
            if s.relations < 12 {
                return Err(invalid("truncated relationship header"));
            }
            let count = u32_at(b, relation_at)? as usize;
            if count > (s.relations - 12) / 8 {
                return Err(invalid("relationship count exceeds section"));
            }
            for i in 0..count {
                let p = relation_at + 12 + i * 8;
                let index = u32_at(b, p + 4)? as usize;
                if index >= s.count {
                    return Err(invalid("relationship row outside section"));
                }
                relations.insert(index, u32_at(b, p)?);
            }
        }
        for i in 0..s.copies {
            copies.push((u32_at(b, copy_at + i * 8)?, u32_at(b, copy_at + i * 8 + 4)?));
        }
        for i in 0..s.count {
            charge_bytes(row_key_bytes, &mut string_budget)?;
            if sparse {
                if s.map_count != s.count {
                    return Err(invalid("sparse offset-map record count mismatch"));
                }
                let map_at = copy_at + s.copies * 8;
                let record_at = u32_at(b, map_at + i * 6)? as usize;
                let record_len = u16_at(b, map_at + i * 6 + 4)? as usize;
                if record_at < s.offset
                    || record_at
                        .checked_add(record_len)
                        .is_none_or(|end| end > s.records_end)
                {
                    return Err(invalid("sparse record points outside record area"));
                }
                let map_ids_at =
                    map_at + s.map_count * 6 + if h.flags & 2 == 0 { s.relations } else { 0 };
                let id = if s.ids != 0 {
                    u32_at(b, ids_at + i * 4)?
                } else {
                    u32_at(b, map_ids_at + i * 4)?
                };
                let record = range(b, record_at, record_len)?;
                let row = sparse_row(
                    record,
                    fields,
                    &h.structures,
                    id,
                    relations.get(&i).copied().unwrap_or(0),
                    &mut string_budget,
                )?;
                if rows.insert(id, row).is_some() {
                    return Err(invalid("duplicate sparse record ID"));
                }
                continue;
            }
            let record = range(b, s.offset + i * h.record_size, h.record_size)?;
            let id = if s.ids != 0 {
                u32_at(b, ids_at + i * 4)?
            } else {
                let descriptor = info
                    .get(h.id_index)
                    .ok_or_else(|| invalid("missing inline ID descriptor"))?;
                u32::try_from(raw_value(record, descriptor, 0)?)
                    .map_err(|_| invalid("ID exceeds u32"))?
            };
            let mut row = Map::new();
            let mut field_index = 0;
            for field in fields {
                if field.id {
                    row.insert(field.name.clone(), json!(id));
                    if !field.noninline {
                        field_index += 1;
                    }
                    continue;
                }
                if field.noninline {
                    if field.relation {
                        row.insert(
                            field.name.clone(),
                            json!(relations.get(&i).copied().unwrap_or(0)),
                        );
                    }
                    continue;
                }
                let descriptor = &info[field_index];
                field_index += 1;
                let count = field.count;
                let width = if descriptor.kind == 0 {
                    descriptor.width / count
                } else if descriptor.kind == 2 || descriptor.kind == 3 || descriptor.kind == 4 {
                    32
                } else {
                    descriptor.width
                };
                if count == 0
                    || width == 0
                    || width > 64
                    || (descriptor.kind == 0 && descriptor.width % count != 0)
                {
                    return Err(invalid("unsupported field/array width"));
                }
                let raw = if descriptor.kind == 0 && count > 1 {
                    0
                } else {
                    raw_value(record, descriptor, id)?
                };
                let mut values = Vec::with_capacity(if count > 1 { count } else { 0 });
                let mut scalar = Value::Null;
                for element in 0..count {
                    let value = if descriptor.kind == 4 {
                        if descriptor.array != count {
                            return Err(invalid("DBD pallet array count mismatch"));
                        }
                        let index = usize::try_from(raw)
                            .ok()
                            .and_then(|v| v.checked_mul(count))
                            .and_then(|v| v.checked_add(element))
                            .ok_or_else(|| invalid("pallet array index overflow"))?;
                        u64::from(
                            *descriptor
                                .pallet
                                .get(index)
                                .ok_or_else(|| invalid("pallet array index outside data"))?,
                        )
                    } else if descriptor.kind == 0 && count > 1 {
                        bits(record, descriptor.offset + element * width, width)?
                    } else {
                        raw
                    };
                    let value = if field.kind == ValueKind::String {
                        if value == 0 {
                            Value::String(String::new())
                        } else {
                            string_at(
                                b,
                                previous as i128 - total_records as i128
                                    + (i * h.record_size) as i128
                                    + ((descriptor.offset + element * width) / 8) as i128
                                    + value as i128,
                                &strings,
                                &mut string_budget,
                            )?
                        }
                    } else {
                        number(value, width, descriptor.kind == 5, field)
                    };
                    if count == 1 {
                        scalar = value;
                    } else {
                        values.push(value);
                    }
                }
                row.insert(
                    field.name.clone(),
                    if count == 1 {
                        scalar
                    } else {
                        Value::Array(values)
                    },
                );
            }
            if rows.insert(id, row).is_some() {
                return Err(invalid("duplicate record ID"));
            }
        }
    }
    let mut destinations = std::collections::HashSet::new();
    for (destination, _) in &copies {
        if rows.contains_key(destination) || !destinations.insert(*destination) {
            return Err(invalid("duplicate copy destination ID"));
        }
    }
    // Copy chains are resolved in bounded passes. Inaccessible sources remain explicit.
    for _ in 0..copies.len().min(64) {
        let before = copies.len();
        for (destination, source) in std::mem::take(&mut copies) {
            if let Some(original) = rows.get(&source) {
                let string_bytes = original.values().map(value_string_bytes).sum::<usize>();
                charge_bytes(row_key_bytes + string_bytes, &mut string_budget)?;
                let mut row = original.clone();
                for field in fields.iter().filter(|f| f.id) {
                    row.insert(field.name.clone(), json!(destination));
                }
                rows.insert(destination, row);
            } else {
                copies.push((destination, source));
            }
        }
        if copies.is_empty() || before == copies.len() {
            break;
        }
    }
    if !copies.is_empty() {
        warnings.push(format!(
            "Skipped {} copy records with inaccessible or cyclic sources.",
            copies.len()
        ));
    }
    let readable = rows.len();
    let mut matched = 0;
    let mut selected = Vec::new();
    for row in rows.into_values() {
        if filters.iter().all(|(name, expected, parsed)| {
            row.get(*name).is_some_and(|value| {
                value
                    .as_str()
                    .map(|v| v == *expected)
                    .unwrap_or_else(|| parsed.as_ref().is_some_and(|wanted| value == wanted))
            })
        }) {
            matched += 1;
            if selected.len() < options.limit.unwrap_or(usize::MAX) {
                selected.push(row);
            }
        }
    }
    let incomplete = !warnings.is_empty();
    let mut decoded = json!({ "table": options.table_name, "format": h.format, "layoutHash": format!("{:08X}", h.layout),
        "locale": options.locale, "localeMask": h.locale, "declaredRecords": h.count,
        "readableRecords": readable, "matchedRecords": matched, "returnedRecords": selected.len(),
        "incomplete": incomplete, "warnings": warnings,
        "columns": fields.iter().map(|f| &f.name).collect::<Vec<_>>() });
    // Rows already contain JSON values. Move them without serializing every cell again.
    decoded["rows"] = Value::Array(selected.into_iter().map(Value::Object).collect());
    Ok(decoded)
}
