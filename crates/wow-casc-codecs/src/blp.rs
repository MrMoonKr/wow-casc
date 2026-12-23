//! BLP2 decoding to PNG bytes.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, RgbaImage};

use crate::{CodecError, Result};

const BLP2_HEADER_SIZE: usize = 148;
const BLP2_PALETTE_END: usize = BLP2_HEADER_SIZE + 256 * 4;
const MAX_BLP_BYTES: usize = 256 * 1024 * 1024;
const MAX_BLP_DIMENSION: u32 = 16_384;
const MAX_BLP_PIXELS: u64 = 67_108_864;

/// Decode the top mip level of a BLP2 texture and encode it as PNG.
///
/// Paletted, BGRA, and DXT1/3/5 payloads are accepted. Every mip locator is
/// range-checked before handing bytes to the BLP decoder.
pub fn encode_blp_png(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() > MAX_BLP_BYTES {
        return Err(CodecError::InputTooLarge {
            format: "BLP2",
            limit: MAX_BLP_BYTES,
        });
    }
    if bytes.len() < BLP2_HEADER_SIZE {
        return Err(CodecError::invalid("BLP2", "truncated header"));
    }
    if &bytes[..4] != b"BLP2" {
        return Err(CodecError::invalid("BLP2", "expected BLP2 signature"));
    }
    if read_u32(bytes, 4)? != 1 {
        return Err(CodecError::unsupported(
            "BLP2",
            "JPEG content mode is outside the direct-image codec path",
        ));
    }

    let encoding = bytes[8];
    let alpha_depth = bytes[9];
    let alpha_encoding = bytes[10];
    let has_mipmaps = bytes[11] != 0;
    let width = read_u32(bytes, 12)?;
    let height = read_u32(bytes, 16)?;
    if width == 0 || height == 0 || width > MAX_BLP_DIMENSION || height > MAX_BLP_DIMENSION {
        return Err(CodecError::invalid(
            "BLP2",
            "dimensions are zero or exceed limits",
        ));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_BLP_PIXELS {
        return Err(CodecError::invalid("BLP2", "pixel count exceeds limits"));
    }
    if !matches!(encoding, 1..=3) {
        return Err(CodecError::unsupported(
            "BLP2",
            format!("encoding {encoding}"),
        ));
    }
    if has_mipmaps && (width > (1 << 15) || height > (1 << 15)) {
        return Err(CodecError::invalid(
            "BLP2",
            "mipmap count would exceed the header",
        ));
    }
    if encoding == 1 && !matches!(alpha_depth, 0 | 1 | 4 | 8) {
        return Err(CodecError::unsupported(
            "BLP2",
            format!("paletted alpha depth {alpha_depth}"),
        ));
    }
    if encoding == 2 && !matches!(alpha_encoding, 0 | 1 | 7) {
        return Err(CodecError::unsupported(
            "BLP2",
            format!("DXT alpha encoding {alpha_encoding}"),
        ));
    }

    let offsets_start = 20;
    let sizes_start = offsets_start + 16 * 4;
    let levels = if has_mipmaps {
        (u32::BITS - width.max(height).leading_zeros()) as usize
    } else {
        1
    }
    .min(16);
    for level in 0..levels {
        let offset = read_u32(bytes, offsets_start + level * 4)? as usize;
        let size = read_u32(bytes, sizes_start + level * 4)? as usize;
        if offset == 0 && size == 0 {
            if level == 0 {
                return Err(CodecError::invalid("BLP2", "top mip is missing"));
            }
            break;
        }
        let end = offset
            .checked_add(size)
            .ok_or_else(|| CodecError::invalid("BLP2", "mipmap range overflow"))?;
        if offset < BLP2_HEADER_SIZE || end > bytes.len() || size == 0 {
            return Err(CodecError::invalid(
                "BLP2",
                format!("mipmap {level} points outside the input"),
            ));
        }
        let mip_width = (width >> level).max(1) as usize;
        let mip_height = (height >> level).max(1) as usize;
        let mip_pixels = mip_width
            .checked_mul(mip_height)
            .ok_or_else(|| CodecError::invalid("BLP2", "mipmap pixel count overflow"))?;
        let minimum = match encoding {
            1 => {
                if offset < BLP2_PALETTE_END {
                    return Err(CodecError::invalid(
                        "BLP2",
                        "paletted mip overlaps its palette",
                    ));
                }
                mip_pixels + ((mip_pixels * alpha_depth as usize).div_ceil(8))
            }
            2 => {
                if offset < BLP2_PALETTE_END {
                    return Err(CodecError::invalid(
                        "BLP2",
                        "DXT mip overlaps the reserved palette area",
                    ));
                }
                let blocks = mip_width.div_ceil(4) * mip_height.div_ceil(4);
                blocks * if alpha_encoding == 0 { 8 } else { 16 }
            }
            3 => {
                if offset < BLP2_PALETTE_END {
                    return Err(CodecError::invalid(
                        "BLP2",
                        "BGRA mip overlaps the reserved palette area",
                    ));
                }
                mip_pixels * 4
            }
            _ => unreachable!(),
        };
        if size < minimum {
            return Err(CodecError::invalid(
                "BLP2",
                format!("mipmap {level} is shorter than its encoding requires"),
            ));
        }
    }

    if encoding != 1 && bytes.len() < BLP2_PALETTE_END {
        return Err(CodecError::invalid(
            "BLP2",
            "truncated BLP2 reserved/palette area",
        ));
    }

    let offset = read_u32(bytes, offsets_start)? as usize;
    let size = read_u32(bytes, sizes_start)? as usize;
    let data = &bytes[offset..offset + size];
    let mut rgba = vec![0u8; pixels as usize * 4];
    match encoding {
        1 => {
            for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let palette = BLP2_HEADER_SIZE + data[i] as usize * 4;
                pixel.copy_from_slice(&[
                    bytes[palette + 2],
                    bytes[palette + 1],
                    bytes[palette],
                    255,
                ]);
                let alpha = &data[pixels as usize..];
                pixel[3] = match alpha_depth {
                    0 => 255,
                    1 => ((alpha[i / 8] >> (i % 8)) & 1) * 255,
                    4 => ((alpha[i / 2] >> ((i % 2) * 4)) & 15) * 17,
                    8 => alpha[i],
                    _ => unreachable!(),
                };
            }
        }
        2 => {
            let format = match alpha_encoding {
                0 => texpresso::Format::Bc1,
                1 => texpresso::Format::Bc2,
                7 => texpresso::Format::Bc3,
                _ => unreachable!(),
            };
            // Pass the entire checked block grid, including partial edge blocks.
            format.decompress(data, width as usize, height as usize, &mut rgba);
        }
        3 => {
            for (pixel, bgra) in rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(data.as_chunks::<4>().0.iter())
            {
                pixel.copy_from_slice(&[bgra[2], bgra[1], bgra[0], bgra[3]]);
            }
        }
        _ => unreachable!(),
    }
    let rgba = DynamicImage::ImageRgba8(
        RgbaImage::from_raw(width, height, rgba)
            .ok_or_else(|| CodecError::invalid("BLP2", "invalid RGBA buffer"))?,
    );
    let mut png = Cursor::new(Vec::new());
    rgba.write_to(&mut png, ImageFormat::Png)
        .map_err(|error| CodecError::Png(error.to_string()))?;
    Ok(png.into_inner())
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let range = offset
        .checked_add(4)
        .ok_or_else(|| CodecError::invalid("BLP2", "header offset overflow"))?;
    let value = bytes
        .get(offset..range)
        .ok_or_else(|| CodecError::invalid("BLP2", "truncated header field"))?;
    Ok(u32::from_le_bytes(
        value.try_into().expect("fixed four-byte range"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(
        width: u32,
        height: u32,
        encoding: u8,
        alpha: u8,
        alpha_encoding: u8,
        payload: &[u8],
    ) -> Vec<u8> {
        let mut b = vec![0u8; BLP2_PALETTE_END];
        b[..4].copy_from_slice(b"BLP2");
        b[4..8].copy_from_slice(&1u32.to_le_bytes());
        b[8..11].copy_from_slice(&[encoding, alpha, alpha_encoding]);
        b[12..16].copy_from_slice(&width.to_le_bytes());
        b[16..20].copy_from_slice(&height.to_le_bytes());
        b[20..24].copy_from_slice(&(BLP2_PALETTE_END as u32).to_le_bytes());
        b[84..88].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        b.extend_from_slice(payload);
        b
    }

    fn pixels(b: &[u8]) -> RgbaImage {
        image::load_from_memory_with_format(&encode_blp_png(b).unwrap(), ImageFormat::Png)
            .unwrap()
            .into_rgba8()
    }

    #[test]
    fn npot_dxt1_3_5_preserve_every_edge_pixel() {
        let colors = [
            (0xf800u16, [255, 0, 0]),
            (0x07e0, [0, 255, 0]),
            (0x001f, [0, 0, 255]),
            (0xffff, [255, 255, 255]),
        ];
        for alpha_encoding in [0, 1, 7] {
            let mut payload = Vec::new();
            for (endpoint, _) in colors {
                match alpha_encoding {
                    1 => payload.extend_from_slice(&[255; 8]),
                    7 => payload.extend_from_slice(&[127, 127, 0, 0, 0, 0, 0, 0]),
                    _ => (),
                }
                payload.extend_from_slice(&endpoint.to_le_bytes());
                payload.extend_from_slice(&endpoint.to_le_bytes());
                payload.extend_from_slice(&[0; 4]);
            }
            let decoded = pixels(&fixture(5, 5, 2, 8, alpha_encoding, &payload));
            assert_eq!(decoded.dimensions(), (5, 5));
            for y in 0..5 {
                for x in 0..5 {
                    let color = colors[((y / 4) * 2 + x / 4) as usize].1;
                    assert_eq!(
                        decoded.get_pixel(x, y).0,
                        [
                            color[0],
                            color[1],
                            color[2],
                            if alpha_encoding == 7 { 127 } else { 255 }
                        ]
                    );
                }
            }
        }
    }

    #[test]
    fn npot_bgra_swizzles_and_preserves_alpha() {
        let payload: Vec<u8> = (0..21u8).flat_map(|i| [i, i + 1, i + 2, i + 3]).collect();
        let decoded = pixels(&fixture(7, 3, 3, 8, 0, &payload));
        for (i, pixel) in decoded.pixels().enumerate() {
            let i = i as u8;
            assert_eq!(pixel.0, [i + 2, i + 1, i, i + 3]);
        }
    }

    #[test]
    fn paletted_all_alpha_depths_have_real_pixels() {
        for (alpha, data, expected) in [
            (0, vec![1, 1], [255, 255]),
            (1, vec![1, 1, 2], [0, 255]),
            (4, vec![1, 1, 0xf3], [51, 255]),
            (8, vec![1, 1, 31, 99], [31, 99]),
        ] {
            let mut b = fixture(2, 1, 1, alpha, 0, &data);
            b[152..156].copy_from_slice(&[10, 20, 30, 0]);
            let decoded = pixels(&b);
            assert_eq!(decoded.get_pixel(0, 0).0, [30, 20, 10, expected[0]]);
            assert_eq!(decoded.get_pixel(1, 0).0, [30, 20, 10, expected[1]]);
        }
    }

    #[test]
    fn truncated_and_hostile_mip_ranges_fail() {
        let good = fixture(1, 1, 3, 8, 0, &[1, 2, 3, 4]);
        for len in 0..good.len() {
            assert!(encode_blp_png(&good[..len]).is_err());
        }
        let mut bad = good;
        bad[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(encode_blp_png(&bad).is_err());
    }
}
