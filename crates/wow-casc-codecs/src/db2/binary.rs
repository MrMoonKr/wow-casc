use crate::{CodecError, Result};

pub(super) fn invalid(message: impl Into<String>) -> CodecError {
    CodecError::invalid("DB2", message)
}
pub(super) fn range(b: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    b.get(
        at..at
            .checked_add(len)
            .ok_or_else(|| invalid("range overflow"))?,
    )
    .ok_or_else(|| invalid(format!("truncated range at {at}, length {len}")))
}
pub(super) fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(range(b, at, 2)?.try_into().unwrap()))
}
pub(super) fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(range(b, at, 4)?.try_into().unwrap()))
}
pub(super) fn u64_at(b: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(range(b, at, 8)?.try_into().unwrap()))
}
pub(super) fn bits(b: &[u8], at: usize, width: usize) -> Result<u64> {
    if width == 0 || width > 64 {
        return Err(invalid("bit width must be 1..64"));
    }
    let data = range(b, at / 8, ((at % 8) + width).div_ceil(8))?;
    let mut value = 0u128;
    for (i, byte) in data.iter().enumerate() {
        value |= (*byte as u128) << (i * 8);
    }
    Ok(((value >> (at % 8)) & ((1u128 << width) - 1)) as u64)
}

#[derive(Debug)]
pub(super) struct Section {
    pub keyed: bool,
    pub offset: usize,
    pub count: usize,
    pub strings: usize,
    pub records_end: usize,
    pub ids: usize,
    pub relations: usize,
    pub map_count: usize,
    pub copies: usize,
}

pub(super) struct Header {
    pub format: String,
    pub count: usize,
    pub fields: usize,
    pub record_size: usize,
    pub layout: u32,
    pub locale: u32,
    pub flags: u16,
    pub id_index: usize,
    pub sections: Vec<Section>,
    pub info_offset: usize,
    pub info_size: usize,
    pub common_size: usize,
    pub pallet_size: usize,
    pub structures: Vec<(i16, usize)>,
}

impl Header {
    pub fn parse(b: &[u8]) -> Result<Self> {
        let magic = range(b, 0, 4)?;
        let base = match magic {
            b"WDC4" => 4,
            b"WDC5" => {
                if u32_at(b, 4)? != 5 {
                    return Err(invalid("unsupported WDC5 version"));
                }
                136
            }
            _ => return Err(CodecError::unsupported("DB2", "expected WDC4 or WDC5")),
        };
        range(b, 0, base + 68)?;
        let count = u32_at(b, base)? as usize;
        let fields = u32_at(b, base + 4)? as usize;
        let record_size = u32_at(b, base + 8)? as usize;
        let section_count = u32_at(b, base + 64)? as usize;
        let info_size = u32_at(b, base + 52)? as usize;
        if count > 1_000_000 || fields > 4096 || section_count > 4096 || record_size > 1_048_576 {
            return Err(invalid("header counts exceed safety limits"));
        }
        if !info_size.is_multiple_of(24) || info_size / 24 > 4096 {
            return Err(invalid("invalid storage info size"));
        }
        if record_size == 0 && count > 0 {
            return Err(invalid("zero record size"));
        }
        let sections_at = base + 68;
        range(b, sections_at, section_count * 40 + fields * 4 + info_size)?;
        let mut sections = Vec::new();
        let mut declared = 0usize;
        for i in 0..section_count {
            let p = sections_at + i * 40;
            let s = Section {
                keyed: u64_at(b, p)? != 0,
                offset: u32_at(b, p + 8)? as usize,
                count: u32_at(b, p + 12)? as usize,
                strings: u32_at(b, p + 16)? as usize,
                records_end: u32_at(b, p + 20)? as usize,
                ids: u32_at(b, p + 24)? as usize,
                relations: u32_at(b, p + 28)? as usize,
                map_count: u32_at(b, p + 32)? as usize,
                copies: u32_at(b, p + 36)? as usize,
            };
            declared = declared
                .checked_add(s.count + s.copies)
                .ok_or_else(|| invalid("row count overflow"))?;
            if declared > 1_000_000 || !s.ids.is_multiple_of(4) || s.map_count > 1_000_000 {
                return Err(invalid("invalid section counts"));
            }
            sections.push(s);
        }
        let structures_at = sections_at + section_count * 40;
        let mut structures = Vec::new();
        for i in 0..fields {
            structures.push((
                u16_at(b, structures_at + i * 4)? as i16,
                u16_at(b, structures_at + i * 4 + 2)? as usize,
            ));
        }
        Ok(Self {
            format: String::from_utf8_lossy(magic).into_owned(),
            count,
            fields,
            record_size,
            layout: u32_at(b, base + 20)?,
            locale: u32_at(b, base + 32)?,
            flags: u16_at(b, base + 36)?,
            id_index: u16_at(b, base + 38)? as usize,
            sections,
            info_offset: sections_at + section_count * 40 + fields * 4,
            info_size,
            common_size: u32_at(b, base + 56)? as usize,
            pallet_size: u32_at(b, base + 60)? as usize,
            structures,
        })
    }
}

#[derive(Debug)]
pub(super) struct Storage {
    pub offset: usize,
    pub width: usize,
    pub kind: u32,
    pub arg: u32,
    pub array: usize,
    pub pallet: Vec<u32>,
    pub common: std::collections::HashMap<u32, u32>,
}

pub(super) fn storage(b: &[u8], h: &Header) -> Result<(Vec<Storage>, usize)> {
    if h.pallet_size > 16 * 1024 * 1024 || h.common_size > 8 * 1024 * 1024 {
        return Err(invalid("storage metadata exceeds safety limit"));
    }
    let mut pallet = h.info_offset + h.info_size;
    let mut common = pallet
        .checked_add(h.pallet_size)
        .ok_or_else(|| invalid("metadata overflow"))?;
    let end = common
        .checked_add(h.common_size)
        .ok_or_else(|| invalid("metadata overflow"))?;
    range(b, pallet, h.pallet_size)?;
    range(b, common, h.common_size)?;
    let mut output = Vec::new();
    for at in (h.info_offset..h.info_offset + h.info_size).step_by(24) {
        let kind = u32_at(b, at + 8)?;
        let size = u32_at(b, at + 4)? as usize;
        if kind > 5 {
            return Err(CodecError::unsupported(
                "DB2",
                format!("storage type {kind}"),
            ));
        }
        let mut s = Storage {
            offset: u16_at(b, at)? as usize,
            width: u16_at(b, at + 2)? as usize,
            kind,
            arg: u32_at(b, at + 12)?,
            array: u32_at(b, at + 20)? as usize,
            pallet: Vec::new(),
            common: std::collections::HashMap::new(),
        };
        if kind == 3 || kind == 4 {
            if !size.is_multiple_of(4)
                || size > h.info_offset + h.info_size + h.pallet_size - pallet
            {
                return Err(invalid("invalid pallet size"));
            }
            for p in (pallet..pallet + size).step_by(4) {
                s.pallet.push(u32_at(b, p)?);
            }
            pallet += size;
        } else if kind == 2 {
            if !size.is_multiple_of(8) || size > end - common {
                return Err(invalid("invalid common data size"));
            }
            for p in (common..common + size).step_by(8) {
                s.common.insert(u32_at(b, p)?, u32_at(b, p + 4)?);
            }
            common += size;
        } else if size != 0 {
            return Err(invalid("unexpected additional storage data"));
        }
        output.push(s);
    }
    if pallet != h.info_offset + h.info_size + h.pallet_size || common != end {
        return Err(invalid("unconsumed storage data"));
    }
    Ok((output, end))
}
