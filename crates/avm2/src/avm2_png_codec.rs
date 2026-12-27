//! Clean-room, std-only PNG codec plus a baseline JPEG
//! encoder, for later `BitmapData.encode` / Loader PNG
//! decoding integration. Uses only `miniz_oxide` (already a
//! workspace dependency) for zlib compression.
//!
//! Pixel conventions: `Vec<u32>` holds big-endian ARGB
//! (`A << 24 | R << 16 | G << 8 | B`), non-premultiplied,
//! matching `src/avm2_bitmapdata.rs`. `encode_png` emits
//! unpremultiplied RGBA (colorType 6) or RGB (colorType 2)
//! bytes; `decode_png` restores ARGB with alpha `0xFF` for
//! RGB sources.
//!
//! Pure Rust except `miniz_oxide`; standalone testable with
//! `rustc --edition 2021 --test src/avm2_png_codec.rs
//! --extern miniz_oxide=<rlib>`.

use std::fmt;

// ---------------------------------------------------------------------------
// CRC32 (PNG polynomial 0xEDB88320)
// ---------------------------------------------------------------------------

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c: u32 = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

static CRC_TABLE: [u32; 256] = crc_table();

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc = CRC_TABLE[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

// ---------------------------------------------------------------------------
// PNG chunk helpers
// ---------------------------------------------------------------------------

pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

// ---------------------------------------------------------------------------
// PNG encoding
// ---------------------------------------------------------------------------

/// Encode `width x height` big-endian ARGB pixels as a PNG.
/// `transparent` selects colorType 6 (RGBA) over colorType 2
/// (RGB). `fast_compression` uses zlib level 1, otherwise
/// level 6. Scanlines use filter type 0 (None).
pub fn encode_png(
    width: u32,
    height: u32,
    rgba_or_argb: &[u32],
    transparent: bool,
    fast_compression: bool,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("PNG dimensions must be non-zero".to_string());
    }
    if rgba_or_argb.len() != (width as usize) * (height as usize) {
        return Err(format!(
            "expected {} pixels, got {}",
            (width as usize) * (height as usize),
            rgba_or_argb.len()
        ));
    }
    let channels = if transparent { 4 } else { 3 };
    let mut raw = Vec::with_capacity(height as usize * (1 + width as usize * channels));
    for pixel_row in rgba_or_argb.chunks(width as usize) {
        raw.push(0u8); // filter: None
        for &pixel in pixel_row {
            raw.push(((pixel >> 16) & 0xFF) as u8);
            raw.push(((pixel >> 8) & 0xFF) as u8);
            raw.push((pixel & 0xFF) as u8);
            if transparent {
                raw.push((pixel >> 24) as u8);
            }
        }
    }
    let level = if fast_compression { 1 } else { 6 };
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, level);

    let mut out = Vec::with_capacity(compressed.len() + 64);
    out.extend_from_slice(&PNG_SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(if transparent { 6 } else { 2 }); // color type
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_chunk(&mut out, b"IHDR", &ihdr);
    // Split IDAT into chunks of at most 64 KiB.
    for chunk in compressed.chunks(65536) {
        write_chunk(&mut out, b"IDAT", chunk);
    }
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

// ---------------------------------------------------------------------------
// PNG decoding
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PngImage {
    pub width: u32,
    pub height: u32,
    /// Big-endian ARGB, non-premultiplied.
    pub pixels: Vec<u32>,
    pub has_alpha: bool,
}

fn paeth_predictor(left: i32, up: i32, up_left: i32) -> i32 {
    let p = left + up - up_left;
    let pa = (p - left).abs();
    let pb = (p - up).abs();
    let pc = (p - up_left).abs();
    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        up_left
    }
}

fn unfilter(
    raw: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    bit_depth: u8,
) -> Result<Vec<u8>, String> {
    let bits_per_pixel = channels * bit_depth as usize;
    let row_size = (width * bits_per_pixel + 7) / 8;
    let filter_bpp = ((bits_per_pixel + 7) / 8).max(1);
    let stride = row_size + 1;
    if raw.len() < stride * height {
        return Err("decompressed data is shorter than expected".to_string());
    }
    let mut out = Vec::with_capacity(row_size * height);
    for row in 0..height {
        let filter = raw[row * stride];
        let src = &raw[row * stride + 1..(row + 1) * stride];
        let up_row: Vec<u8> = if row == 0 {
            Vec::new()
        } else {
            out[(row - 1) * row_size..row * row_size].to_vec()
        };
        for i in 0..row_size {
            let left = if i >= filter_bpp {
                out[row * row_size + i - filter_bpp]
            } else {
                0
            };
            let up_val = if row > 0 { up_row[i] } else { 0 };
            let up_left = if row > 0 && i >= filter_bpp {
                up_row[i - filter_bpp]
            } else {
                0
            };
            let predictor = match filter {
                0 => 0,
                1 => left,
                2 => up_val,
                3 => ((i32::from(left) + i32::from(up_val)) / 2) as u8,
                4 => paeth_predictor(i32::from(left), i32::from(up_val), i32::from(up_left)) as u8,
                other => return Err(format!("unsupported PNG filter type {other}")),
            };
            out.push(src[i].wrapping_add(predictor));
        }
    }
    Ok(out)
}

/// Read one PNG sample, with low-bit-depth samples packed most-significant-bit
/// first. Sixteen-bit samples retain their original range.
fn png_sample(row: &[u8], sample: usize, bit_depth: u8) -> u16 {
    match bit_depth {
        1 | 2 | 4 => {
            let depth = bit_depth as usize;
            let per_byte = 8 / depth;
            let byte = row[sample / per_byte];
            let shift = 8 - depth - (sample % per_byte) * depth;
            ((u16::from(byte) >> shift) & ((1u16 << bit_depth) - 1)) as u16
        }
        8 => row[sample] as u16,
        16 => u16::from_be_bytes([row[sample * 2], row[sample * 2 + 1]]),
        _ => 0,
    }
}

fn png_sample_to_u8(sample: u16, bit_depth: u8) -> u8 {
    match bit_depth {
        1 => (sample * 255) as u8,
        2 => (sample * 85) as u8,
        4 => (sample * 17) as u8,
        8 => sample as u8,
        16 => (sample >> 8) as u8,
        _ => 0,
    }
}

pub fn decode_png(data: &[u8]) -> Result<PngImage, String> {
    if data.len() < 8 || data[..8] != PNG_SIGNATURE {
        return Err("invalid PNG signature".to_string());
    }
    let mut position = 8usize;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut bit_depth: Option<u8> = None;
    let mut color_type: Option<u8> = None;
    let mut interlace: Option<u8> = None;
    let mut idat: Vec<u8> = Vec::new();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut transparency: Vec<u8> = Vec::new();
    let mut saw_iend = false;
    while position + 8 <= data.len() {
        let length = u32::from_be_bytes(data[position..position + 4].try_into().unwrap()) as usize;
        let chunk_type = &data[position + 4..position + 8];
        let data_start = position + 8;
        let data_end = data_start
            .checked_add(length)
            .and_then(|end| end.checked_add(4))
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        if data_end > data.len() {
            return Err("truncated PNG chunk".to_string());
        }
        let chunk_data = &data[data_start..data_start + length];
        match chunk_type {
            b"IHDR" => {
                if length != 13 {
                    return Err("IHDR must be 13 bytes".to_string());
                }
                width = Some(u32::from_be_bytes(chunk_data[0..4].try_into().unwrap()));
                height = Some(u32::from_be_bytes(chunk_data[4..8].try_into().unwrap()));
                bit_depth = Some(chunk_data[8]);
                color_type = Some(chunk_data[9]);
                interlace = Some(chunk_data[12]);
            }
            b"IDAT" => idat.extend_from_slice(chunk_data),
            b"PLTE" => {
                if length % 3 != 0 || length == 0 || length > 768 {
                    return Err("invalid PNG palette".to_string());
                }
                palette = chunk_data
                    .chunks_exact(3)
                    .map(|c| [c[0], c[1], c[2]])
                    .collect();
            }
            b"tRNS" => transparency = chunk_data.to_vec(),
            b"IEND" => {
                saw_iend = true;
                break;
            }
            _ => {}
        }
        position = data_end;
    }
    if !saw_iend {
        return Err("missing IEND chunk".to_string());
    }
    let (width, height) = (
        width.ok_or_else(|| "missing IHDR".to_string())?,
        height.ok_or_else(|| "missing IHDR".to_string())?,
    );
    let bit_depth = bit_depth.ok_or_else(|| "missing IHDR".to_string())?;
    let color_type = color_type.ok_or_else(|| "missing IHDR".to_string())?;
    let interlace = interlace.ok_or_else(|| "missing IHDR".to_string())?;
    let channels = match color_type {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        other => return Err(format!("unsupported PNG color type {other}")),
    };
    let valid_depth = match color_type {
        0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
        2 | 4 | 6 => matches!(bit_depth, 8 | 16),
        3 => matches!(bit_depth, 1 | 2 | 4 | 8),
        _ => false,
    };
    if !valid_depth {
        return Err(format!("unsupported PNG bit depth {bit_depth}"));
    }
    if interlace != 0 {
        return Err("interlaced PNG is not supported".to_string());
    }
    if color_type == 3 && palette.is_empty() {
        return Err("indexed PNG is missing its palette".to_string());
    }
    if width == 0 || height == 0 {
        return Err("PNG dimensions must be non-zero".to_string());
    }
    // Once the header is valid, malformed pixel data produces a transparent
    // bitmap with the declared dimensions. In particular, Flash and Ruffle do
    // not reject the whole load when a zlib stream contains too few scanlines.
    let decoded = (|| -> Result<Vec<u32>, String> {
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat)
            .map_err(|error| format!("zlib decompression failed: {error:?}"))?;
        let pixels_bytes = unfilter(
            &raw,
            width as usize,
            height as usize,
            channels,
            bit_depth,
        )?;
        let row_size = (width as usize * channels * bit_depth as usize + 7) / 8;
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height as usize {
            let row = &pixels_bytes[y * row_size..(y + 1) * row_size];
            for x in 0..width as usize {
                let sample = |channel: usize| {
                    png_sample(row, x * channels + channel, bit_depth)
                };
                let (r, g, b, a) = match color_type {
                    0 => {
                        let v = png_sample_to_u8(sample(0), bit_depth);
                        (v, v, v, 0xFF)
                    }
                    2 => (
                        png_sample_to_u8(sample(0), bit_depth),
                        png_sample_to_u8(sample(1), bit_depth),
                        png_sample_to_u8(sample(2), bit_depth),
                        0xFF,
                    ),
                    3 => {
                        let index = sample(0) as usize;
                        let Some(color) = palette.get(index) else {
                            return Err("PNG palette index out of range".to_string());
                        };
                        (
                            color[0],
                            color[1],
                            color[2],
                            transparency.get(index).copied().unwrap_or(0xFF),
                        )
                    }
                    4 => {
                        let v = png_sample_to_u8(sample(0), bit_depth);
                        (v, v, v, png_sample_to_u8(sample(1), bit_depth))
                    }
                    6 => (
                        png_sample_to_u8(sample(0), bit_depth),
                        png_sample_to_u8(sample(1), bit_depth),
                        png_sample_to_u8(sample(2), bit_depth),
                        png_sample_to_u8(sample(3), bit_depth),
                    ),
                    _ => unreachable!(),
                };
                pixels.push((u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
            }
        }
        Ok(pixels)
    })();
    let pixels = match decoded {
        Ok(pixels) => pixels,
        Err(_) => {
            return Ok(PngImage {
                width,
                height,
                pixels: vec![0; width as usize * height as usize],
                has_alpha: true,
            });
        }
    };
    Ok(PngImage {
        width,
        height,
        pixels,
        has_alpha: matches!(color_type, 4 | 6) || !transparency.is_empty(),
    })
}

// ---------------------------------------------------------------------------
// Baseline JPEG encoder (bonus)
// ---------------------------------------------------------------------------

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const QUANT_LUM: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69,
    56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104,
    113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const QUANT_CHROM: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99,
    99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

fn scale_quant_table(base: &[u16; 64], quality: u8) -> [u16; 64] {
    let quality = quality.clamp(1, 100);
    let scale = if quality < 50 {
        5000 / quality as u32
    } else {
        200 - 2 * quality as u32
    };
    let mut table = [0u16; 64];
    for (i, &value) in base.iter().enumerate() {
        let scaled = ((value as u32 * scale + 50) / 100).clamp(1, 255);
        table[i] = scaled as u16;
    }
    table
}

struct HuffmanTable {
    codes: Vec<u32>,
    lengths: Vec<u8>,
}

impl HuffmanTable {
    fn new(bits: &[u8; 16], values: &[u8]) -> HuffmanTable {
        let mut codes = vec![0u32; values.len()];
        let mut lengths = vec![0u8; values.len()];
        let mut code: u32 = 0;
        let mut index = 0usize;
        for (length_index, &count) in bits.iter().enumerate() {
            let length = (length_index + 1) as u8;
            for _ in 0..count {
                codes[index] = code;
                lengths[index] = length;
                code += 1;
                index += 1;
            }
            code <<= 1;
        }
        HuffmanTable { codes, lengths }
    }

}

struct Huff {
    table: HuffmanTable,
    symbols: Vec<u8>,
}

impl Huff {
    fn new(bits: &[u8; 16], values: &[u8]) -> Huff {
        Huff {
            table: HuffmanTable::new(bits, values),
            symbols: values.to_vec(),
        }
    }

    fn lookup(&self, symbol: u8) -> (u32, u8) {
        let index = self
            .symbols
            .iter()
            .position(|&value| value == symbol)
            .expect("Huffman symbol not in table");
        (self.table.codes[index], self.table.lengths[index])
    }
}

// DC tables: the standard luminance table only covers
// categories 0..=8, but a quality-100 encode of a
// high-contrast block can produce DC differences in
// categories 9..=11. The chrominance distribution covers
// 0..=11, so it is used for both luminance and chroma
// (the decoder reads the DHT, so this is valid).
const DC_CHROM_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_CHROM_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
// AC tables: the standard distributions cover sizes
// 1..=10 only. Size-11 AC coefficients (magnitude >= 1024)
// occur at quality 100, so 16 size-11 symbols (0x0B, 0x1B,
// ..., 0xFB) are appended to AC_VALS with length-16 codes.
// Room is made by moving two length-12 symbols to length
// 16, keeping the Kraft sum <= 1 (see
// jpeg_huffman_tables_are_valid_prefix_codes).
const AC_LUM_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 2, 0, 0, 1, 0x8F];
const AC_CHROM_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 2, 0, 1, 2, 0x89];
const AC_VALS: [u8; 178] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
    0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52,
    0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25,
    0x26, 0x27, 0x28, 0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45,
    0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64,
    0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83,
    0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
    0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6,
    0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3,
    0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8,
    0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    // Size-11 coefficients, runs 0..=15 (appended: they get
    // the last, longest codes).
    0x0B, 0x1B, 0x2B, 0x3B, 0x4B, 0x5B, 0x6B, 0x7B, 0x8B, 0x9B, 0xAB, 0xBB,
    0xCB, 0xDB, 0xEB, 0xFB,
];

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    bits_filled: u32,
}

impl BitWriter {
    fn new() -> BitWriter {
        BitWriter {
            out: Vec::new(),
            acc: 0,
            bits_filled: 0,
        }
    }

    fn write_bits(&mut self, code: u32, length: u8) {
        self.acc = (self.acc << length) | (code & ((1u32 << length) - 1));
        self.bits_filled += length as u32;
        while self.bits_filled >= 8 {
            self.bits_filled -= 8;
            let byte = (self.acc >> self.bits_filled) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
        }
        self.acc &= (1u32 << self.bits_filled) - 1;
    }

    fn finish(&mut self) {
        if self.bits_filled > 0 {
            let byte = ((self.acc << (8 - self.bits_filled)) | ((1 << (8 - self.bits_filled)) - 1)) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
            self.acc = 0;
            self.bits_filled = 0;
        }
    }
}

fn category(value: i32) -> u8 {
    if value == 0 {
        return 0;
    }
    let magnitude = value.unsigned_abs();
    let mut bits = 0u8;
    let mut m = magnitude;
    while m > 0 {
        bits += 1;
        m >>= 1;
    }
    bits
}

fn write_huffman(writer: &mut BitWriter, table: &Huff, symbol: u8) {
    let (code, length) = table.lookup(symbol);
    writer.write_bits(code, length);
}

fn write_category_value(writer: &mut BitWriter, value: i32) {
    let cat = category(value);
    if cat > 0 {
        let bits = if value >= 0 {
            value as u32
        } else {
            (value - 1) as u32
        };
        writer.write_bits(bits, cat);
    }
}

fn forward_dct_and_quantize(samples: &[f64; 64], quant: &[u16; 64]) -> [i32; 64] {
    let mut out = [0i32; 64];
    for v in 0..8 {
        for u in 0..8 {
            let mut sum = 0.0f64;
            for y in 0..8 {
                for x in 0..8 {
                    sum += samples[y * 8 + x]
                        * (((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos())
                        * (((2 * y + 1) as f64 * v as f64 * std::f64::consts::PI / 16.0).cos());
                }
            }
            let cu = if u == 0 { 1.0 / 2.0f64.sqrt() } else { 1.0 };
            let cv = if v == 0 { 1.0 / 2.0f64.sqrt() } else { 1.0 };
            let value = 0.25 * cu * cv * sum;
            out[v * 8 + u] = (value / f64::from(quant[v * 8 + u])).round() as i32;
        }
    }
    out
}

fn encode_block(
    writer: &mut BitWriter,
    block: &[i32; 64],
    quant: &[u16; 64],
    prev_dc: &mut i32,
    dc_table: &Huff,
    ac_table: &Huff,
) {
    let dct = forward_dct_and_quantize(
        &block.iter().map(|&value| f64::from(value - 128)).collect::<Vec<_>>().try_into().unwrap(),
        quant,
    );
    let diff = dct[0] - *prev_dc;
    *prev_dc = dct[0];
    write_huffman(writer, dc_table, category(diff) as u8);
    write_category_value(writer, diff);
    // AC coefficients in zigzag order.
    let mut run = 0u8;
    for &index in ZIGZAG.iter().skip(1) {
        let value = dct[index];
        if value == 0 {
            run += 1;
        } else {
            while run > 15 {
                write_huffman(writer, ac_table, 0xF0);
                run -= 16;
            }
            write_huffman(writer, ac_table, (run << 4) | category(value));
            write_category_value(writer, value);
            run = 0;
        }
    }
    if run > 0 {
        write_huffman(writer, ac_table, 0x00); // EOB
    }
}

fn write_marker_segment(out: &mut Vec<u8>, marker: u8, payload: &[u8]) {
    out.push(0xFF);
    out.push(marker);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
}

fn write_dht_segment(out: &mut Vec<u8>, class: u8, id: u8, bits: &[u8; 16], values: &[u8]) {
    let mut payload = vec![(class << 4) | id];
    payload.extend_from_slice(bits);
    payload.extend_from_slice(values);
    write_marker_segment(out, 0xC4, &payload);
}

fn write_dqt_segment(out: &mut Vec<u8>, id: u8, table: &[u16; 64]) {
    let mut payload = vec![id];
    for &index in ZIGZAG.iter() {
        payload.push(table[index] as u8);
    }
    write_marker_segment(out, 0xDB, &payload);
}

/// Encode interleaved RGB bytes as a baseline 4:4:4 JPEG.
pub fn encode_jpeg_rgb(width: u32, height: u32, rgb: &[u8], quality: u8) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]); // SOI
    // APP0 / JFIF
    write_marker_segment(
        &mut out,
        0xE0,
        b"JFIF\0\x01\x01\x00\x00\x01\x00\x01\x00\x00",
    );
    let quant_lum = scale_quant_table(&QUANT_LUM, quality);
    let quant_chrom = scale_quant_table(&QUANT_CHROM, quality);
    write_dqt_segment(&mut out, 0, &quant_lum);
    write_dqt_segment(&mut out, 1, &quant_chrom);
    // SOF0
    let mut sof = vec![8u8]; // precision
    sof.extend_from_slice(&(height as u16).to_be_bytes());
    sof.extend_from_slice(&(width as u16).to_be_bytes());
    sof.push(3);
    sof.extend_from_slice(&[1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    write_marker_segment(&mut out, 0xC0, &sof);
    // DHT
    write_dht_segment(&mut out, 0, 0, &DC_CHROM_BITS, &DC_CHROM_VALS);
    write_dht_segment(&mut out, 0, 1, &DC_CHROM_BITS, &DC_CHROM_VALS);
    write_dht_segment(&mut out, 1, 0, &AC_LUM_BITS, &AC_VALS);
    write_dht_segment(&mut out, 1, 1, &AC_CHROM_BITS, &AC_VALS);
    // SOS
    write_marker_segment(
        &mut out,
        0xDA,
        &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0],
    );

    let dc_lum = Huff::new(&DC_CHROM_BITS, &DC_CHROM_VALS);
    let dc_chrom = Huff::new(&DC_CHROM_BITS, &DC_CHROM_VALS);
    let ac_lum = Huff::new(&AC_LUM_BITS, &AC_VALS);
    let ac_chrom = Huff::new(&AC_CHROM_BITS, &AC_VALS);
    let mut writer = BitWriter::new();
    let mut prev_dc = [0i32; 3];
    let get = |x: u32, y: u32, channel: usize| -> i32 {
        if x >= width || y >= height {
            let clamped_x = x.min(width - 1);
            let clamped_y = y.min(height - 1);
            i32::from(rgb[((clamped_y * width + clamped_x) * 3 + channel as u32) as usize])
        } else {
            i32::from(rgb[((y * width + x) * 3 + channel as u32) as usize])
        }
    };
    for block_y in (0..height).step_by(8) {
        for block_x in (0..width).step_by(8) {
            for channel in 0..3 {
                let mut block = [0i32; 64];
                for dy in 0..8 {
                    for dx in 0..8 {
                        let r = get(block_x + dx, block_y + dy, 0);
                        let g = get(block_x + dx, block_y + dy, 1);
                        let b = get(block_x + dx, block_y + dy, 2);
                        let value = match channel {
                            0 => (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64).round() as i32,
                            1 => (-0.1687 * r as f64 - 0.3313 * g as f64 + 0.5 * b as f64 + 128.0).round() as i32,
                            _ => (0.5 * r as f64 - 0.4187 * g as f64 - 0.0813 * b as f64 + 128.0).round() as i32,
                        };
                        block[(dy * 8 + dx) as usize] = value;
                    }
                }
                if channel == 0 {
                    encode_block(&mut writer, &block, &quant_lum, &mut prev_dc[0], &dc_lum, &ac_lum);
                } else {
                    encode_block(&mut writer, &block, &quant_chrom, &mut prev_dc[channel], &dc_chrom, &ac_chrom);
                }
            }
        }
    }
    writer.finish();
    out.extend_from_slice(&writer.out);
    out.extend_from_slice(&[0xFF, 0xD9]); // EOI
    out
}

impl fmt::Display for PngImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PngImage {{ width: {}, height: {}, pixels: {}, has_alpha: {} }}",
            self.width,
            self.height,
            self.pixels.len(),
            self.has_alpha
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pixels(width: usize, height: usize) -> Vec<u32> {
        (0..width * height)
            .map(|i| {
                let r = ((i * 37) % 256) as u32;
                let g = ((i * 91) % 256) as u32;
                let b = ((i * 53) % 256) as u32;
                let a = 255 - ((i * 13) % 256) as u32;
                (a << 24) | (r << 16) | (g << 8) | b
            })
            .collect()
    }

    #[test]
    fn encode_decode_roundtrip_rgba() {
        let pixels = sample_pixels(7, 5);
        let encoded = encode_png(7, 5, &pixels, true, false).unwrap();
        let decoded = decode_png(&encoded).unwrap();
        assert_eq!(decoded.width, 7);
        assert_eq!(decoded.height, 5);
        assert!(decoded.has_alpha);
        assert_eq!(decoded.pixels, pixels);
    }

    #[test]
    fn encode_decode_roundtrip_rgb_fast() {
        let mut pixels = sample_pixels(16, 16);
        for pixel in &mut pixels {
            *pixel |= 0xFF00_0000;
        }
        let encoded = encode_png(16, 16, &pixels, false, true).unwrap();
        let decoded = decode_png(&encoded).unwrap();
        assert!(!decoded.has_alpha);
        assert_eq!(decoded.pixels, pixels);
    }

    #[test]
    fn png_signature_and_ihdr_fields() {
        let encoded = encode_png(2, 3, &sample_pixels(2, 3), true, true).unwrap();
        assert_eq!(&encoded[0..8], &PNG_SIGNATURE);
        assert_eq!(&encoded[8..12], 13u32.to_be_bytes());
        assert_eq!(&encoded[12..16], b"IHDR");
        let ihdr = &encoded[16..29];
        assert_eq!(u32::from_be_bytes(ihdr[0..4].try_into().unwrap()), 2);
        assert_eq!(u32::from_be_bytes(ihdr[4..8].try_into().unwrap()), 3);
        assert_eq!(ihdr[8], 8); // bit depth
        assert_eq!(ihdr[9], 6); // colorType RGBA
        let rgb = encode_png(1, 1, &sample_pixels(1, 1), false, false).unwrap();
        assert_eq!(rgb[25], 2); // colorType RGB
    }

    #[test]
    fn encode_png_validates_input() {
        assert!(encode_png(0, 1, &[], true, false).is_err());
        assert!(encode_png(2, 2, &[0], true, false).is_err());
    }

    #[test]
    fn decode_rejects_bad_signature() {
        assert!(decode_png(b"not a png").is_err());
        assert!(decode_png(&[]).is_err());
    }

    fn build_png_with_filter(
        width: u32,
        height: u32,
        channels: u8,
        filter: u8,
        raw_scanlines: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&PNG_SIGNATURE);
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.push(8);
        ihdr.push(if channels == 4 { 6 } else { 2 });
        ihdr.extend_from_slice(&[0, 0, 0]);
        write_chunk(&mut out, b"IHDR", &ihdr);
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(raw_scanlines, 6);
        write_chunk(&mut out, b"IDAT", &compressed);
        write_chunk(&mut out, b"IEND", &[]);
        let _ = filter;
        out
    }

    fn filter_row(filter: u8, row: &[u8], prev: &[u8], channels: usize) -> Vec<u8> {
        let mut filtered = Vec::with_capacity(row.len() + 1);
        filtered.push(filter);
        for i in 0..row.len() {
            let left = if i >= channels { row[i - channels] } else { 0 };
            let up = if prev.is_empty() { 0 } else { prev[i] };
            let up_left = if prev.is_empty() || i < channels { 0 } else { prev[i - channels] };
            let predictor = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((i32::from(left) + i32::from(up)) / 2) as u8,
                4 => paeth_predictor(i32::from(left), i32::from(up), i32::from(up_left)) as u8,
                _ => 0,
            };
            filtered.push(row[i].wrapping_sub(predictor));
        }
        filtered
    }

    #[test]
    fn malformed_scanlines_return_transparent_bitmap() {
        // The header declares two RGBA rows, but only one row is present.
        let png = build_png_with_filter(2, 2, 4, 0, &[0, 1, 2, 3, 255]);
        let decoded = decode_png(&png).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 2));
        assert_eq!(decoded.pixels, vec![0; 4]);
        assert!(decoded.has_alpha);
    }

    #[test]
    fn decode_all_filter_types() {
        // 3x3 RGBA image, one row per filter type.
        let rows: Vec<Vec<u8>> = vec![
            vec![10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255],
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
            vec![100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200, 210],
        ];
        let filters = [0u8, 1, 4];
        let mut raw = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let prev = if i == 0 { &[][..] } else { &rows[i - 1][..] };
            raw.extend_from_slice(&filter_row(filters[i], row, prev, 4));
        }
        let png = build_png_with_filter(3, 3, 4, 0, &raw);
        let decoded = decode_png(&png).unwrap();
        assert_eq!(decoded.width, 3);
        let expected: Vec<u32> = rows
            .iter()
            .flat_map(|row| row.chunks(4))
            .map(|chunk| {
                (u32::from(chunk[3]) << 24)
                    | (u32::from(chunk[0]) << 16)
                    | (u32::from(chunk[1]) << 8)
                    | u32::from(chunk[2])
            })
            .collect();
        assert_eq!(decoded.pixels, expected);
    }

    #[test]
    fn decode_sub_and_average_filters() {
        let rows: Vec<Vec<u8>> = vec![
            vec![5, 6, 7, 8, 9, 10, 11, 12],
            vec![20, 21, 22, 23, 24, 25, 26, 27],
        ];
        let mut raw = Vec::new();
        raw.extend_from_slice(&filter_row(1, &rows[0], &[], 4));
        raw.extend_from_slice(&filter_row(3, &rows[1], &rows[0], 4));
        let png = build_png_with_filter(2, 2, 4, 0, &raw);
        let decoded = decode_png(&png).unwrap();
        assert_eq!(
            decoded.pixels,
            vec![
                (8 << 24) | (5 << 16) | (6 << 8) | 7,
                (12 << 24) | (9 << 16) | (10 << 8) | 11,
                (23 << 24) | (20 << 16) | (21 << 8) | 22,
                (27 << 24) | (24 << 16) | (25 << 8) | 26,
            ]
        );
    }

    #[test]
    fn decode_multiple_idat_chunks() {
        // Take a valid PNG and split its IDAT into two chunks.
        let pixels = sample_pixels(4, 4);
        let encoded = encode_png(4, 4, &pixels, true, false).unwrap();
        let mut rebuilt = Vec::new();
        let mut position = 8usize;
        while position < encoded.len() {
            let length = u32::from_be_bytes(encoded[position..position + 4].try_into().unwrap()) as usize;
            let chunk_type = &encoded[position + 4..position + 8];
            let chunk_data = &encoded[position + 8..position + 8 + length];
            if chunk_type == b"IDAT" && length > 2 {
                let half = length / 2;
                write_chunk(&mut rebuilt, b"IDAT", &chunk_data[..half]);
                write_chunk(&mut rebuilt, b"IDAT", &chunk_data[half..]);
            } else {
                rebuilt.extend_from_slice(&encoded[position..position + 12 + length]);
            }
            position += 12 + length;
        }
        // The first 8 bytes (signature) were not copied; rebuild properly.
        let mut final_png = PNG_SIGNATURE.to_vec();
        final_png.extend_from_slice(&rebuilt);
        let decoded = decode_png(&final_png).unwrap();
        assert_eq!(decoded.pixels, pixels);
    }

    #[test]
    fn decode_rgb_sets_alpha_ff() {
        let pixels: Vec<u32> = (0..4)
            .map(|i| ((i * 40) << 16) | ((i * 30) << 8) | (i * 20))
            .collect();
        let encoded = encode_png(2, 2, &pixels, false, false).unwrap();
        let decoded = decode_png(&encoded).unwrap();
        assert!(decoded.pixels.iter().all(|pixel| pixel >> 24 == 0xFF));
        assert_eq!(
            decoded.pixels,
            pixels.iter().map(|pixel| pixel | 0xFF00_0000).collect::<Vec<_>>()
        );
    }

    #[test]
    fn crc32_known_value() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn jpeg_structure() {
        let mut rgb = Vec::new();
        for i in 0..(8 * 8 * 3) {
            rgb.push((i * 13 % 256) as u8);
        }
        let jpeg = encode_jpeg_rgb(8, 8, &rgb, 90);
        assert_eq!(&jpeg[0..2], &[0xFF, 0xD8]);
        assert_eq!(&jpeg[jpeg.len() - 2..], &[0xFF, 0xD9]);
        // Find SOF0.
        let mut index = 2usize;
        let mut found_sof0 = false;
        while index + 4 <= jpeg.len() {
            if jpeg[index] != 0xFF {
                break;
            }
            let marker = jpeg[index + 1];
            if marker == 0xDA {
                break;
            }
            if marker == 0x01 || marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) {
                index += 2;
                continue;
            }
            let length = u16::from_be_bytes(jpeg[index + 2..index + 4].try_into().unwrap()) as usize;
            if marker == 0xC0 {
                assert_eq!(length, 17);
                assert_eq!(jpeg[index + 4], 8); // precision
                assert_eq!(u16::from_be_bytes(jpeg[index + 5..index + 7].try_into().unwrap()), 8);
                assert_eq!(u16::from_be_bytes(jpeg[index + 7..index + 9].try_into().unwrap()), 8);
                assert_eq!(jpeg[index + 9], 3); // components
                found_sof0 = true;
            }
            index += 2 + length;
        }
        assert!(found_sof0);
    }

    #[test]
    fn jpeg_checkerboard_quality_100_no_panic() {
        // Alternating black/white blocks drive DC differences
        // into categories 9..=11 and AC coefficients into size
        // 11 at quality 100 (quantization step 1).
        let mut rgb = Vec::new();
        for y in 0..32 {
            for x in 0..32 {
                let v = if (x / 8 + y / 8) % 2 == 0 { 0 } else { 255 };
                rgb.extend_from_slice(&[v, v, v]);
            }
        }
        let jpeg = encode_jpeg_rgb(32, 32, &rgb, 100);
        assert_eq!(&jpeg[0..2], &[0xFF, 0xD8]);
        assert_eq!(&jpeg[jpeg.len() - 2..], &[0xFF, 0xD9]);
    }

    #[test]
    fn jpeg_random_noise_quality_100_no_panic() {
        let mut state: u32 = 0x1234_5678;
        let mut next = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        };
        let rgb: Vec<u8> = (0..64 * 64 * 3).map(|_| next()).collect();
        let jpeg = encode_jpeg_rgb(64, 64, &rgb, 100);
        assert_eq!(&jpeg[0..2], &[0xFF, 0xD8]);
        assert_eq!(&jpeg[jpeg.len() - 2..], &[0xFF, 0xD9]);
    }

    #[test]
    fn jpeg_huffman_tables_are_valid_prefix_codes() {
        // Kraft sum must be <= 1 and symbol counts must match
        // the bit-length distributions, or the DHT is invalid.
        for (bits, values) in [
            (&DC_CHROM_BITS, &DC_CHROM_VALS[..]),
            (&DC_CHROM_BITS, &DC_CHROM_VALS[..]),
            (&AC_LUM_BITS, &AC_VALS[..]),
            (&AC_CHROM_BITS, &AC_VALS[..]),
        ] {
            let total: usize = bits.iter().map(|&count| count as usize).sum();
            assert_eq!(total, values.len(), "symbol count mismatch");
            let kraft: f64 = bits
                .iter()
                .enumerate()
                .map(|(i, &count)| f64::from(count) / (1u64 << (i + 1)) as f64)
                .sum();
            assert!(kraft <= 1.0 + 1e-12, "Kraft sum {kraft} > 1");
        }
        // Every DC category 0..=11 and every AC (run, size)
        // with size 1..=11 must be present.
        for table in [&DC_CHROM_VALS[..], &DC_CHROM_VALS[..]] {
            for category in 0..=11u8 {
                assert!(table.contains(&category), "missing DC category {category}");
            }
        }
        for run in 0..16u8 {
            for size in 1..=11u8 {
                assert!(
                    AC_VALS.contains(&((run << 4) | size)),
                    "missing AC symbol run={run} size={size}"
                );
            }
        }
    }

    #[test]
    fn png_roundtrip_all_transparent_semi_transparent_solid_noise() {
        // All transparent.
        let pixels = vec![0x0000_0000u32; 8 * 8];
        let decoded = decode_png(&encode_png(8, 8, &pixels, true, false).unwrap()).unwrap();
        assert_eq!(decoded.pixels, pixels);
        assert!(decoded.has_alpha);
        // Semi-transparent straight-ARGB values (alpha 128).
        let pixels: Vec<u32> = (0..16u32)
            .map(|i| 0x8000_0000 | ((i * 17) << 16) | ((i * 31) << 8) | (i * 47))
            .collect();
        let decoded = decode_png(&encode_png(4, 4, &pixels, true, true).unwrap()).unwrap();
        assert_eq!(decoded.pixels, pixels);
        // Solid opaque color, encoded as RGB (transparent=false).
        let pixels = vec![0xFF12_3456u32; 16];
        let decoded = decode_png(&encode_png(4, 4, &pixels, false, false).unwrap()).unwrap();
        assert!(!decoded.has_alpha);
        assert_eq!(decoded.pixels, vec![0xFF12_3456u32; 16]);
        // Random noise, RGBA.
        let mut state: u32 = 0x9E37_79B9;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        let pixels: Vec<u32> = (0..64 * 64).map(|_| next()).collect();
        let decoded = decode_png(&encode_png(64, 64, &pixels, true, false).unwrap()).unwrap();
        assert_eq!(decoded.pixels, pixels);
        assert_eq!(decoded.width, 64);
        assert_eq!(decoded.height, 64);
    }

    #[test]
    fn jpeg_decodes_with_standard_decoder() {
        // Encode a smooth gradient at several qualities and
        // decode with the crate's jpeg-decoder (as Loader
        // would): dimensions must round-trip and colors must
        // stay close to the source.
        let mut rgb = Vec::new();
        for y in 0..32 {
            for x in 0..32 {
                rgb.extend_from_slice(&[x * 8, y * 8, (x + y) * 4]);
            }
        }
        for quality in [1u8, 50, 80, 100] {
            let encoded = encode_jpeg_rgb(32, 32, &rgb, quality);
            let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(&encoded));
            decoder.read_info().expect("jpeg info");
            let info = decoder.info().expect("jpeg info present");
            assert_eq!((info.width, info.height), (32, 32));
            let decoded = decoder.decode().expect("jpeg decode");
            assert_eq!(decoded.len(), 32 * 32 * 3);
            // Gradient is smooth: channels stay close, with
            // tolerance scaled to the quantization coarseness.
            let tolerance = if quality <= 10 {
                64
            } else if quality <= 50 {
                24
            } else {
                12
            };
            for (got, want) in decoded.iter().zip(rgb.iter()) {
                assert!(
                    (*got as i32 - *want as i32).unsigned_abs() <= tolerance,
                    "quality {quality}: {got} vs {want}"
                );
            }
        }
    }

    #[test]
    fn jpeg_quality_clamped_and_sizes() {
        let rgb = vec![128u8; 16 * 16 * 3];
        let low = encode_jpeg_rgb(16, 16, &rgb, 0);
        let high = encode_jpeg_rgb(16, 16, &rgb, 255);
        assert_eq!(&low[0..2], &[0xFF, 0xD8]);
        assert_eq!(&high[0..2], &[0xFF, 0xD8]);
        // Odd dimensions are padded internally but still encode.
        let odd = encode_jpeg_rgb(5, 3, &vec![200u8; 5 * 3 * 3], 50);
        assert_eq!(&odd[0..2], &[0xFF, 0xD8]);
    }
}
