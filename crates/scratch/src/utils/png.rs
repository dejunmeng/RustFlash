//! 纯 Rust PNG 编解码（0xAARRGGBB 像素），用于 Scratch 造型资源。

use crate::flash::BitmapData;

const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (i, slot) in t.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *slot = c;
    }
    t
}

pub fn crc32(data: &[u8]) -> u32 {
    let table = crc_table();
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

fn read_u32_be(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// 解码 PNG 为 ARGB（alpha 未预乘）。支持常见 1/2/4/8/16 位、非隔行。
pub fn decode_png(data: &[u8]) -> Result<BitmapData, String> {
    if data.len() < 8 || data[..8] != PNG_SIG {
        return Err("invalid PNG signature".to_string());
    }
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    while pos + 12 <= data.len() {
        let len = read_u32_be(data, pos) as usize;
        let ctype = &data[pos + 4..pos + 8];
        if pos + 12 + len > data.len() {
            return Err("truncated PNG chunk".to_string());
        }
        let chunk = &data[pos + 8..pos + 8 + len];
        match ctype {
            b"IHDR" => {
                if len != 13 {
                    return Err("bad IHDR".to_string());
                }
                width = read_u32_be(chunk, 0);
                height = read_u32_be(chunk, 4);
                bit_depth = chunk[8];
                color_type = chunk[9];
                interlace = chunk[12];
            }
            b"PLTE" => {
                palette = chunk.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            }
            b"tRNS" => trns = chunk.to_vec(),
            b"IDAT" => idat.extend_from_slice(chunk),
            b"IEND" => break,
            _ => {}
        }
        pos += 12 + len;
    }
    if width == 0 || height == 0 {
        return Err("missing PNG IHDR".to_string());
    }
    if interlace != 0 {
        return Err("interlaced PNG not supported".to_string());
    }
    let channels: usize = match color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        other => return Err(format!("unsupported PNG color type {other}")),
    };
    let bits_per_pixel = channels * bit_depth as usize;
    let bpp = (bits_per_pixel + 7) / 8; // filter byte distance
    let stride = (width as usize * bits_per_pixel + 7) / 8;
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat)
        .map_err(|e| format!("PNG zlib: {:?}", e))?;
    if raw.len() < (stride + 1) * height as usize {
        return Err("truncated PNG image data".to_string());
    }
    let mut lines: Vec<Vec<u8>> = Vec::with_capacity(height as usize);
    let mut prev = vec![0u8; stride];
    for y in 0..height as usize {
        let base = y * (stride + 1);
        let filter = raw[base];
        let mut row = raw[base + 1..base + 1 + stride].to_vec();
        for i in 0..stride {
            let a = if i >= bpp { row[i - bpp] as i32 } else { 0 };
            let b = prev[i] as i32;
            let c = if i >= bpp { prev[i - bpp] as i32 } else { 0 };
            let x = row[i] as i32;
            let val = match filter {
                0 => x,
                1 => x + a,
                2 => x + b,
                3 => x + ((a + b) >> 1),
                4 => x + paeth(a, b, c),
                _ => return Err("bad PNG filter".to_string()),
            } & 0xFF;
            row[i] = val as u8;
        }
        prev = row.clone();
        lines.push(row);
    }
    let w = width as usize;
    let h = height as usize;
    let mut pixels = vec![0u32; w * h];
    for y in 0..h {
        let row = &lines[y];
        for x in 0..w {
            let (r, g, b, a) = match color_type {
                0 => {
                    let v = read_sample(row, x, bit_depth);
                    let g8 = scale_sample(v, bit_depth);
                    let a = if bit_depth < 8 && !trns.is_empty() && trns.len() >= 2 {
                        let tv = u16::from_be_bytes([trns[0], trns[1]]) as u32;
                        if v == tv { 0 } else { 255 }
                    } else {
                        255
                    };
                    (g8, g8, g8, a)
                }
                2 => {
                    let (r, g, b) = read_rgb(row, x, bit_depth);
                    (r, g, b, 255)
                }
                3 => {
                    let idx = read_sample(row, x, bit_depth) as usize;
                    let p = palette.get(idx).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(idx).copied().unwrap_or(255);
                    (p[0], p[1], p[2], a)
                }
                4 => {
                    let g = read_sample(row, x * 2, bit_depth);
                    let a = read_sample(row, x * 2 + 1, bit_depth);
                    let g8 = scale_sample(g, bit_depth);
                    (g8, g8, g8, scale_sample(a, bit_depth))
                }
                6 => {
                    let r = read_sample(row, x * 4, bit_depth);
                    let g = read_sample(row, x * 4 + 1, bit_depth);
                    let b = read_sample(row, x * 4 + 2, bit_depth);
                    let a = read_sample(row, x * 4 + 3, bit_depth);
                    (
                        scale_sample(r, bit_depth),
                        scale_sample(g, bit_depth),
                        scale_sample(b, bit_depth),
                        scale_sample(a, bit_depth),
                    )
                }
                _ => (0, 0, 0, 0),
            };
            pixels[y * w + x] = ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
        }
    }
    Ok(BitmapData::from_pixels(width, height, pixels))
}

fn paeth(a: i32, b: i32, c: i32) -> i32 {
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn read_sample(row: &[u8], index: usize, bit_depth: u8) -> u32 {
    match bit_depth {
        16 => {
            let p = index * 2;
            u16::from_be_bytes([*row.get(p).unwrap_or(&0), *row.get(p + 1).unwrap_or(&0)]) as u32
        }
        8 => *row.get(index).unwrap_or(&0) as u32,
        4 => {
            let byte = *row.get(index / 2).unwrap_or(&0);
            if index % 2 == 0 { (byte >> 4) as u32 } else { (byte & 0x0F) as u32 }
        }
        2 => {
            let byte = *row.get(index / 4).unwrap_or(&0);
            let shift = 6 - (index % 4) * 2;
            ((byte >> shift) & 0x03) as u32
        }
        1 => {
            let byte = *row.get(index / 8).unwrap_or(&0);
            let shift = 7 - (index % 8);
            ((byte >> shift) & 0x01) as u32
        }
        _ => 0,
    }
}

fn scale_sample(v: u32, bit_depth: u8) -> u8 {
    match bit_depth {
        16 => (v >> 8) as u8,
        8 => v as u8,
        4 => (v * 17) as u8,
        2 => (v * 85) as u8,
        1 => (v * 255) as u8,
        _ => 0,
    }
}

fn read_rgb(row: &[u8], x: usize, bit_depth: u8) -> (u8, u8, u8) {
    if bit_depth == 16 {
        let r = read_sample(row, x * 3, 16);
        let g = read_sample(row, x * 3 + 1, 16);
        let b = read_sample(row, x * 3 + 2, 16);
        (scale_sample(r, 16), scale_sample(g, 16), scale_sample(b, 16))
    } else {
        let base = x * 3;
        (
            *row.get(base).unwrap_or(&0),
            *row.get(base + 1).unwrap_or(&0),
            *row.get(base + 2).unwrap_or(&0),
        )
    }
}

fn chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let mut crc_in = Vec::with_capacity(4 + data.len());
    crc_in.extend_from_slice(ctype);
    crc_in.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
}

/// 将 ARGB 像素编码为 RGBA PNG（`PNG Maker` 的基础路径）。
pub fn encode_png(bitmap: &BitmapData) -> Vec<u8> {
    let w = bitmap.width;
    let h = bitmap.height;
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        for x in 0..w as usize {
            let p = *bitmap.pixels.get(y * w as usize + x).unwrap_or(&0);
            raw.push(((p >> 16) & 0xFF) as u8);
            raw.push(((p >> 8) & 0xFF) as u8);
            raw.push((p & 0xFF) as u8);
            raw.push(((p >> 24) & 0xFF) as u8);
        }
    }
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    let mut out = Vec::new();
    out.extend_from_slice(&PNG_SIG);
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    for part in compressed.chunks(65536) {
        chunk(&mut out, b"IDAT", part);
    }
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_roundtrip_rgba() {
        let mut bmp = BitmapData::new(2, 2);
        bmp.pixels = vec![0xFF112233, 0x80445566, 0x00000000, 0xFFFF00AA];
        let bytes = encode_png(&bmp);
        let decoded = decode_png(&bytes).unwrap();
        assert_eq!(decoded.width, 2);
        assert_eq!(decoded.height, 2);
        assert_eq!(decoded.pixels, bmp.pixels);
    }
}
