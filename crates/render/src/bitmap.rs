//! Bitmap decoders: JPEG (DefineBits/JPEG2/JPEG3 + JPEGTables) and
//! DefineBitsLossless / DefineBitsLossless2 (formats 3, 4, 5).
//!
//! The C# port relied on GDI+ (`Image.FromStream`); the Rust/WASM build uses
//! the pure-Rust `jpeg-decoder` crate and miniz_oxide for zlib.

use crate::swf::BitmapDef;

#[derive(Clone, Debug)]
pub struct BitmapData {
    pub width: usize,
    pub height: usize,
    /// Pixels stored as 0xAARRGGBB.
    pub pixels: Vec<u32>,
}

#[inline]
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

fn strip_tables(tables: &[u8]) -> Vec<u8> {
    // JPEGTables is a standalone JPEG stream; remove its trailing EOI marker.
    let mut t = tables.to_vec();
    while t.len() >= 2 && t[t.len() - 2] == 0xFF && t[t.len() - 1] == 0xD9 {
        t.truncate(t.len() - 2);
    }
    // Remove leading SOI as well: the image data supplies its own.
    if t.len() >= 2 && t[0] == 0xFF && t[1] == 0xD8 {
        t.drain(0..2);
    }
    t
}

fn strip_leading_soi(data: &[u8]) -> &[u8] {
    if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xD8 {
        &data[2..]
    } else {
        data
    }
}

pub fn decode_jpeg(bytes: &[u8]) -> Result<BitmapData, String> {
    let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(bytes));
    let pixels = decoder.decode().map_err(|e| format!("jpeg: {}", e))?;
    let info = decoder.info().ok_or_else(|| "jpeg: no info".to_string())?;
    let w = info.width as usize;
    let h = info.height as usize;
    let mut out = vec![0xFF00_0000u32; w * h];
    match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            for i in 0..(w * h).min(pixels.len() / 3) {
                out[i] = rgb(pixels[i * 3], pixels[i * 3 + 1], pixels[i * 3 + 2]);
            }
        }
        jpeg_decoder::PixelFormat::L8 => {
            for i in 0..(w * h).min(pixels.len()) {
                let v = pixels[i];
                out[i] = rgb(v, v, v);
            }
        }
        jpeg_decoder::PixelFormat::L16 => {
            for i in 0..(w * h).min(pixels.len() / 2) {
                let v = pixels[i * 2];
                out[i] = rgb(v, v, v);
            }
        }
        jpeg_decoder::PixelFormat::CMYK32 => {
            for i in 0..(w * h).min(pixels.len() / 4) {
                let c = pixels[i * 4] as u32;
                let m = pixels[i * 4 + 1] as u32;
                let y = pixels[i * 4 + 2] as u32;
                let k = pixels[i * 4 + 3] as u32;
                let r = 255u32.saturating_sub((c * k) / 255) as u8;
                let g = 255u32.saturating_sub((m * k) / 255) as u8;
                let b = 255u32.saturating_sub((y * k) / 255) as u8;
                out[i] = rgb(r, g, b);
            }
        }
        _ => {}
    }
    Ok(BitmapData { width: w, height: h, pixels: out })
}

fn decode_lossless(
    format: u8,
    width: usize,
    height: usize,
    data: &[u8],
    alpha: bool,
) -> Result<BitmapData, String> {
    let n = width * height;
    let mut out = vec![0xFF00_0000u32; n];
    match format {
        3 => {
            if data.is_empty() {
                return Err("lossless: empty".into());
            }
            let colors = (data[0] as usize) + 1;
            if alpha {
                // Palette (RGBA) and indices are both zlib-compressed
                let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&data[1..])
                    .map_err(|e| format!("lossless2 zlib: {:?}", e))?;
                let pal_bytes = colors * 4;
                let mut pal = Vec::with_capacity(colors);
                for i in 0..colors {
                    let o = i * 4;
                    if o + 3 < raw.len() {
                        pal.push(((raw[o + 3] as u32) << 24) | ((raw[o] as u32) << 16) | ((raw[o + 1] as u32) << 8) | raw[o + 2] as u32);
                    } else {
                        pal.push(0xFF00_0000);
                    }
                }
                let stride = (width + 3) & !3;
                for y in 0..height {
                    for x in 0..width {
                        let idx_pos = pal_bytes + y * stride + x;
                        if idx_pos < raw.len() {
                            let idx = raw[idx_pos] as usize;
                            if idx < pal.len() {
                                out[y * width + x] = pal[idx];
                            }
                        }
                    }
                }
            } else {
                // The palette and the row-padded index data are compressed
                // together as one zlib stream following the color count byte.
                let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&data[1..])
                    .map_err(|e| format!("lossless zlib: {:?}", e))?;
                let pal_bytes = colors * 3;
                let mut pal = Vec::with_capacity(colors);
                for i in 0..colors {
                    let o = i * 3;
                    if o + 2 < raw.len() {
                        pal.push(rgb(raw[o], raw[o + 1], raw[o + 2]));
                    } else {
                        pal.push(0xFF00_0000);
                    }
                }
                let stride = (width + 3) & !3;
                for y in 0..height {
                    for x in 0..width {
                        let idx_pos = pal_bytes + y * stride + x;
                        if idx_pos < raw.len() {
                            let idx = raw[idx_pos] as usize;
                            if idx < pal.len() {
                                out[y * width + x] = pal[idx];
                            }
                        }
                    }
                }
            }
        }
        4 => {
            let raw = miniz_oxide::inflate::decompress_to_vec_zlib(data)
                .map_err(|e| format!("lossless zlib: {:?}", e))?;
            if alpha {
                // DefineBitsLossless2 with format 4 is stored as 32-bit ARGB
                for i in 0..n {
                    let o = i * 4;
                    if o + 3 < raw.len() {
                        out[i] = ((raw[o + 3] as u32) << 24) | ((raw[o] as u32) << 16) | ((raw[o + 1] as u32) << 8) | raw[o + 2] as u32;
                    }
                }
            } else {
                let stride = (width * 2 + 3) & !3;
                for y in 0..height {
                    for x in 0..width {
                        let o = y * stride + x * 2;
                        if o + 1 < raw.len() {
                            let v = (raw[o] as u32) | ((raw[o + 1] as u32) << 8);
                            let r5 = ((v >> 10) & 0x1F) as u8;
                            let g5 = ((v >> 5) & 0x1F) as u8;
                            let b5 = (v & 0x1F) as u8;
                            out[y * width + x] = rgb((r5 << 3) | (r5 >> 2), (g5 << 3) | (g5 >> 2), (b5 << 3) | (b5 >> 2));
                        }
                    }
                }
            }
        }
        5 => {
            let raw = miniz_oxide::inflate::decompress_to_vec_zlib(data)
                .map_err(|e| format!("lossless zlib: {:?}", e))?;
            for i in 0..n {
                let o = i * 4;
                if o + 3 < raw.len() {
                    if alpha {
                        // DefineBitsLossless2 ARGB32 bytes are stored A,R,G,B.
                        out[i] = ((raw[o] as u32) << 24)
                            | ((raw[o + 1] as u32) << 16)
                            | ((raw[o + 2] as u32) << 8)
                            | raw[o + 3] as u32;
                    } else {
                        out[i] = rgb(raw[o + 1], raw[o + 2], raw[o + 3]);
                    }
                }
            }
        }
        _ => return Err(format!("lossless: unsupported format {}", format)),
    }
    Ok(BitmapData { width, height, pixels: out })
}

pub fn decode_bitmap(def: &BitmapDef, jpeg_tables: &[u8]) -> Result<BitmapData, String> {
    match def {
        BitmapDef::Jpeg { data, tables, .. } => {
            let mut stream: Vec<u8>;
            let bytes: &[u8] = if *tables && !jpeg_tables.is_empty() {
                stream = strip_tables(jpeg_tables);
                stream.extend_from_slice(strip_leading_soi(data));
                &stream
            } else {
                data
            };
            match decode_jpeg(bytes) {
                Ok(b) => Ok(b),
                Err(_) => {
                    // Try again with an explicit SOI marker
                    let mut s = Vec::with_capacity(bytes.len() + 2);
                    s.extend_from_slice(&[0xFF, 0xD8]);
                    s.extend_from_slice(strip_leading_soi(bytes));
                    decode_jpeg(&s)
                }
            }
        }
        BitmapDef::Lossless { format, width, height, data, alpha, .. } => {
            decode_lossless(*format, *width as usize, *height as usize, data, *alpha)
        }
    }
}

// ---------------------------------------------------------------------------
// PNG / 通用图片解码（供 Flex Image / Base64Image 使用）
// ---------------------------------------------------------------------------

fn png_paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// 解码 8-bit PNG（灰度 / RGB / 调色板 / 灰度+Alpha / RGBA，非隔行）。
/// 输出 `BitmapData.pixels` 为 0xAARRGGBB。
pub fn decode_png(bytes: &[u8]) -> Result<BitmapData, String> {
    if bytes.len() < 8 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("png: bad signature".into());
    }
    let mut pos = 8usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut bit_depth = 8u8;
    let mut color_type = 6u8;
    let mut interlace = 0u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(len);
        if data_end + 4 > bytes.len() {
            break;
        }
        let data = &bytes[data_start..data_end];
        match kind {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err("png: short IHDR".into());
                }
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
                bit_depth = data[8];
                color_type = data[9];
                interlace = data[12];
            }
            b"PLTE" => {
                palette.clear();
                for c in data.chunks_exact(3) {
                    palette.push([c[0], c[1], c[2]]);
                }
            }
            b"tRNS" => trns = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos = data_end + 4;
    }
    if width == 0 || height == 0 {
        return Err("png: missing dimensions".into());
    }
    if interlace != 0 {
        return Err("png: interlaced images are not supported".into());
    }
    if bit_depth != 8 {
        return Err(format!("png: unsupported bit depth {}", bit_depth));
    }
    let channels = match color_type {
        0 => 1usize,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(format!("png: unsupported color type {}", color_type)),
    };
    if color_type == 3 && palette.is_empty() {
        return Err("png: missing palette".into());
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat)
        .map_err(|e| format!("png: zlib {:?}", e))?;
    let stride = width * channels;
    let expected = (stride + 1) * height;
    if raw.len() < expected {
        return Err("png: truncated image data".into());
    }
    let mut pixels_bytes = vec![0u8; stride * height];
    let bpp = channels;
    for y in 0..height {
        let src = y * (stride + 1);
        let filter = raw[src];
        let row = src + 1;
        let dst = y * stride;
        for x in 0..stride {
            let raw_v = raw[row + x];
            let left = if x >= bpp { pixels_bytes[dst + x - bpp] } else { 0 };
            let up = if y > 0 { pixels_bytes[dst - stride + x] } else { 0 };
            let up_left = if x >= bpp && y > 0 { pixels_bytes[dst - stride + x - bpp] } else { 0 };
            let val = match filter {
                0 => raw_v,
                1 => raw_v.wrapping_add(left),
                2 => raw_v.wrapping_add(up),
                3 => raw_v.wrapping_add(((left as u16 + up as u16) / 2) as u8),
                4 => raw_v.wrapping_add(png_paeth(left, up, up_left)),
                _ => return Err(format!("png: unsupported filter {}", filter)),
            };
            pixels_bytes[dst + x] = val;
        }
    }
    let mut out = vec![0xFF00_0000u32; width * height];
    for y in 0..height {
        for x in 0..width {
            let o = y * stride + x * channels;
            let argb = match color_type {
                0 => {
                    let g = pixels_bytes[o];
                    rgb(g, g, g)
                }
                2 => rgb(pixels_bytes[o], pixels_bytes[o + 1], pixels_bytes[o + 2]),
                3 => {
                    let idx = pixels_bytes[o] as usize;
                    let p = palette.get(idx).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(idx).copied().unwrap_or(255);
                    ((a as u32) << 24) | ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32
                }
                4 => {
                    let g = pixels_bytes[o] as u32;
                    let a = pixels_bytes[o + 1];
                    ((a as u32) << 24) | (g << 16) | (g << 8) | g
                }
                6 => ((pixels_bytes[o + 3] as u32) << 24)
                    | ((pixels_bytes[o] as u32) << 16)
                    | ((pixels_bytes[o + 1] as u32) << 8)
                    | pixels_bytes[o + 2] as u32,
                _ => 0,
            };
            out[y * width + x] = argb;
        }
    }
    Ok(BitmapData { width, height, pixels: out })
}

/// 根据魔数解码 PNG / JPEG。
pub fn decode_image(bytes: &[u8]) -> Result<BitmapData, String> {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        decode_png(bytes)
    } else if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        decode_jpeg(bytes)
    } else {
        Err("image: unsupported format".into())
    }
}

#[cfg(test)]
mod png_tests {
    use super::*;

    const PNG_2X2: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2,
        8, 6, 0, 0, 0, 114, 182, 13, 36, 0, 0, 0, 23, 73, 68, 65, 84, 120, 156, 99, 248, 207,
        192, 240, 31, 12, 25, 24, 254, 55, 252, 255, 255, 159, 1, 0, 70, 78, 8, 121, 155, 243,
        223, 99, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    #[test]
    fn decodes_png_rgba_pixels() {
        let img = decode_png(PNG_2X2).expect("decode png");
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(img.pixels.len(), 4);
        assert_eq!(img.pixels[0], 0xFFFF_0000);
        assert_eq!(img.pixels[1], 0xFF00_FF00);
        assert_eq!(img.pixels[2], 0x8000_00FF);
        assert_eq!(img.pixels[3], 0x00FF_FFFF);
    }
}
