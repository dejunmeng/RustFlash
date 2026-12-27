//! Baseline JPEG decoder for Loader `load` / `loadBytes`
//! decoding of JFIF files. Pure Rust, std-only.
//!
//! Supported: SOF0 (baseline DCT, 8-bit precision),
//! 1-component (grayscale) and 3-component (YCbCr) images
//! with any sampling factors (4:4:4, 4:2:2, 4:2:0, 4:1:1,
//! ...), standard Huffman tables from DHT, DQT quant tables,
//! restart intervals (DRI) with RST markers, and byte
//! stuffing (`0xFF 0x00`). Progressive (SOF1/2), lossless
//! and arithmetic-coded streams are rejected with an error.
//!
//! Output pixels are straight (non-premultiplied)
//! `0xAARRGGBB` values with alpha `0xFF`, row-major.
//!
//! Integration note: this module is registered in
//! `src/lib.rs` so `cargo test --lib avm2_jpeg_decode`
//! works and tests can generate inputs via
//! `crate::avm2_png_codec::encode_jpeg_rgb`. The decoder
//! itself has no dependency on the encoder.

/// A decoded JPEG image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedJpeg {
    pub width: u32,
    pub height: u32,
    /// Row-major `0xAARRGGBB` pixels, alpha always `0xFF`.
    pub pixels: Vec<u32>,
}

/// Decode a baseline JPEG stream.
pub fn decode_jpeg(data: &[u8]) -> Result<DecodedJpeg, String> {
    let mut parser = Parser {
        data,
        pos: 0,
        width: 0,
        height: 0,
        precision: 0,
        components: Vec::new(),
        quant: [None; 4],
        dc_tables: [const { None }; 4],
        ac_tables: [const { None }; 4],
        restart_interval: 0,
        saw_sof: false,
    };
    parser.run()
}

// ---------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct HuffTable {
    counts: [u16; 16],
    symbols: Vec<u8>,
    first_code: [u32; 16],
    first_index: [usize; 16],
    max_code: [i32; 16],
}

impl HuffTable {
    fn new(counts: [u16; 16], symbols: Vec<u8>) -> Result<HuffTable, String> {
        let total: usize = counts.iter().map(|&c| c as usize).sum();
        if total != symbols.len() {
            return Err(format!(
                "DHT symbol count mismatch: counts sum {total}, {} symbols",
                symbols.len()
            ));
        }
        let mut first_code = [0u32; 16];
        let mut first_index = [0usize; 16];
        let mut max_code = [-1i32; 16];
        let mut code: u32 = 0;
        let mut index: usize = 0;
        for (len, &count) in counts.iter().enumerate() {
            first_code[len] = code;
            first_index[len] = index;
            if count > 0 {
                max_code[len] = (code + count as u32 - 1) as i32;
            }
            index += count as usize;
            code = (code + count as u32) << 1;
        }
        Ok(HuffTable {
            counts,
            symbols,
            first_code,
            first_index,
            max_code,
        })
    }
}

/// Standard JPEG zigzag order (k-th position in scan order
/// maps to the natural-order index), generated from
/// anti-diagonals to avoid transcription errors.
fn build_zigzag() -> [usize; 64] {
    let mut table = [0usize; 64];
    let mut n = 0usize;
    for sum in 0..16usize {
        let mut diagonal: Vec<(usize, usize)> = (0..=sum)
            .map(|i| (i, sum - i))
            .filter(|&(a, b)| a < 8 && b < 8)
            .collect();
        // Even anti-diagonals run down-left (row increases);
        // odd ones run up-right.
        if sum % 2 == 0 {
            diagonal.reverse();
        }
        for (row, col) in diagonal {
            table[n] = row * 8 + col;
            n += 1;
        }
    }
    debug_assert_eq!(n, 64);
    table
}

// ---------------------------------------------------------------------------
// Bit reader over the entropy-coded segment
// ---------------------------------------------------------------------------

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize, // next byte index to fetch
    current: u8,
    bits_left: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], pos: usize) -> BitReader<'a> {
        BitReader {
            data,
            pos,
            current: 0,
            bits_left: 0,
        }
    }

    /// Next bit, MSB first. `None` means a marker (restart
    /// or end-of-scan) was consumed instead of data.
    fn read_bit(&mut self) -> Option<bool> {
        if self.bits_left == 0 {
            if self.pos >= self.data.len() {
                return None;
            }
            let byte = self.data[self.pos];
            if byte == 0xFF {
                match self.data.get(self.pos + 1).copied() {
                    Some(0x00) => {
                        // Stuffed literal 0xFF.
                        self.pos += 2;
                        self.current = 0xFF;
                    }
                    Some(0xD0..=0xD7) => {
                        // Restart marker: consume, stop.
                        self.pos += 2;
                        return None;
                    }
                    _ => {
                        // Any other marker ends the scan.
                        self.pos += 1;
                        return None;
                    }
                }
            } else {
                self.pos += 1;
                self.current = byte;
            }
            self.bits_left = 8;
        }
        self.bits_left -= 1;
        Some(((self.current >> self.bits_left) & 1) != 0)
    }

    fn read_bits(&mut self, count: u32) -> Option<u32> {
        let mut value: u32 = 0;
        for _ in 0..count {
            value = (value << 1) | self.read_bit()? as u32;
        }
        Some(value)
    }

    /// Skip padding bits and consume the next restart
    /// marker. Called only at restart boundaries.
    fn expect_restart(&mut self) -> Result<(), String> {
        self.bits_left = 0;
        match (self.data.get(self.pos).copied(), self.data.get(self.pos + 1).copied()) {
            (Some(0xFF), Some(0xD0..=0xD7)) => {
                self.pos += 2;
                Ok(())
            }
            _ => Err("expected restart marker".to_string()),
        }
    }

    /// Byte index where the next marker scan should start.
    fn marker_scan_pos(&self) -> usize {
        self.pos
    }
}

fn decode_huffman(reader: &mut BitReader, table: &HuffTable) -> Result<u8, String> {
    let mut code: i32 = 0;
    for (len, &max) in table.max_code.iter().enumerate() {
        let Some(bit) = reader.read_bit() else {
            return Err("unexpected end of entropy data".to_string());
        };
        code = (code << 1) | bit as i32;
        if max >= 0 && code >= table.first_code[len] as i32 && code <= max {
            return Ok(table.symbols[table.first_index[len] + (code - table.first_code[len] as i32) as usize]);
        }
    }
    Err("invalid Huffman code".to_string())
}

fn read_category_value(reader: &mut BitReader, category: u8) -> Result<i32, String> {
    if category == 0 {
        return Ok(0);
    }
    let bits = reader
        .read_bits(category as u32)
        .ok_or("unexpected end of entropy data")? as i32;
    if bits < (1i32 << (category - 1)) {
        Ok(bits - ((1i32 << category) - 1))
    } else {
        Ok(bits)
    }
}

/// Decode one 8x8 block into zigzag order (quantized).
fn decode_block(reader: &mut BitReader, dc: &HuffTable, ac: &HuffTable, dc_pred: &mut i32) -> Result<[i32; 64], String> {
    let mut block = [0i32; 64];
    let category = decode_huffman(reader, dc)?;
    let diff = read_category_value(reader, category)?;
    let value = *dc_pred + diff;
    *dc_pred = value;
    block[0] = value;
    let mut k = 1usize;
    while k < 64 {
        let rs = decode_huffman(reader, ac)?;
        let run = (rs >> 4) as usize;
        let size = rs & 0x0F;
        if size == 0 {
            if run == 15 {
                k += 16; // ZRL
            } else {
                break; // EOB
            }
        } else {
            k += run;
            if k >= 64 {
                return Err("AC coefficient past end of block".to_string());
            }
            block[k] = read_category_value(reader, size)?;
            k += 1;
        }
    }
    Ok(block)
}

fn idct_dequantize(block: &[i32; 64], quant: &[u16; 64], zigzag: &[usize; 64]) -> [u8; 64] {
    // Dequantize into natural order.
    let mut coef = [0.0f64; 64];
    for k in 0..64 {
        coef[zigzag[k]] = block[k] as f64 * quant[zigzag[k]] as f64;
    }
    let mut out = [0u8; 64];
    for y in 0..8 {
        for x in 0..8 {
            let mut sum = 0.0f64;
            for v in 0..8 {
                let cv = if v == 0 { 1.0 / 2.0f64.sqrt() } else { 1.0 };
                for u in 0..8 {
                    let cu = if u == 0 { 1.0 / 2.0f64.sqrt() } else { 1.0 };
                    sum += cu
                        * cv
                        * coef[v * 8 + u]
                        * (((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos())
                        * (((2 * y + 1) as f64 * v as f64 * std::f64::consts::PI / 16.0).cos());
                }
            }
            let value = 0.25 * sum;
            out[y * 8 + x] = (value.round() + 128.0).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Marker parsing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Component {
    id: u8,
    h: u8,
    v: u8,
    tq: usize,
}

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
    width: u32,
    height: u32,
    precision: u8,
    components: Vec<Component>,
    quant: [Option<[u16; 64]>; 4],
    dc_tables: [Option<HuffTable>; 4],
    ac_tables: [Option<HuffTable>; 4],
    restart_interval: u32,
    saw_sof: bool,
}

impl<'a> Parser<'a> {
    fn read_u8(&mut self) -> Result<u8, String> {
        self.data
            .get(self.pos)
            .copied()
            .map(|b| {
                self.pos += 1;
                b
            })
            .ok_or_else(|| "unexpected end of JPEG data".to_string())
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        let hi = self.read_u8()?;
        let lo = self.read_u8()?;
        Ok((hi as u16) << 8 | lo as u16)
    }

    /// Read the next marker (skipping fill bytes), returning
    /// its code. Assumes `self.pos` points at a 0xFF byte or
    /// before the first marker.
    fn next_marker(&mut self) -> Result<u8, String> {
        while self.pos < self.data.len() && self.data[self.pos] != 0xFF {
            self.pos += 1;
        }
        if self.pos >= self.data.len() {
            return Err("unexpected end of JPEG data".to_string());
        }
        // Skip repeated 0xFF fill bytes.
        while self.pos + 1 < self.data.len() && self.data[self.pos + 1] == 0xFF {
            self.pos += 1;
        }
        let marker = self
            .data
            .get(self.pos + 1)
            .copied()
            .ok_or_else(|| "truncated marker".to_string())?;
        self.pos += 2;
        Ok(marker)
    }

    fn segment_length(&mut self) -> Result<usize, String> {
        let length = self.read_u16()? as usize;
        if length < 2 || self.pos + length - 2 > self.data.len() {
            return Err("invalid or truncated segment length".to_string());
        }
        Ok(length - 2)
    }

    fn skip_segment(&mut self, payload_len: usize) -> Result<(), String> {
        if self.pos + payload_len > self.data.len() {
            return Err("truncated segment".to_string());
        }
        self.pos += payload_len;
        Ok(())
    }

    fn parse_dqt(&mut self) -> Result<(), String> {
        let payload_len = self.segment_length()?;
        let end = self.pos + payload_len;
        while self.pos < end {
            let header = self.read_u8()?;
            let precision = header >> 4;
            let id = (header & 0x0F) as usize;
            if id >= 4 {
                return Err("quantization table id out of range".to_string());
            }
            let mut table = [0u16; 64];
            let zigzag = build_zigzag();
            for k in 0..64 {
                let value = if precision == 0 {
                    self.read_u8()? as u16
                } else if precision == 1 {
                    self.read_u16()?
                } else {
                    return Err("invalid DQT precision".to_string());
                };
                table[zigzag[k]] = value;
            }
            self.quant[id] = Some(table);
        }
        Ok(())
    }

    fn parse_dht(&mut self) -> Result<(), String> {
        let payload_len = self.segment_length()?;
        let end = self.pos + payload_len;
        while self.pos < end {
            let header = self.read_u8()?;
            let class = header >> 4;
            let id = (header & 0x0F) as usize;
            if id >= 4 || class > 1 {
                return Err("invalid DHT header".to_string());
            }
            let mut counts = [0u16; 16];
            for count in counts.iter_mut() {
                *count = self.read_u8()? as u16;
            }
            let total: usize = counts.iter().map(|&c| c as usize).sum();
            if self.pos + total > end {
                return Err("truncated DHT symbols".to_string());
            }
            let symbols = self.data[self.pos..self.pos + total].to_vec();
            self.pos += total;
            let table = HuffTable::new(counts, symbols)?;
            if class == 0 {
                self.dc_tables[id] = Some(table);
            } else {
                self.ac_tables[id] = Some(table);
            }
        }
        Ok(())
    }

    fn parse_sof0(&mut self) -> Result<(), String> {
        let _payload_len = self.segment_length()?;
        self.precision = self.read_u8()?;
        if self.precision != 8 {
            return Err("only 8-bit precision is supported".to_string());
        }
        self.height = self.read_u16()? as u32;
        self.width = self.read_u16()? as u32;
        let ncomp = self.read_u8()?;
        if ncomp == 0 || ncomp > 4 {
            return Err("invalid component count".to_string());
        }
        self.components.clear();
        for _ in 0..ncomp {
            let id = self.read_u8()?;
            let sampling = self.read_u8()?;
            let h = sampling >> 4;
            let v = sampling & 0x0F;
            if h == 0 || v == 0 || h > 4 || v > 4 {
                return Err("invalid sampling factors".to_string());
            }
            let tq = self.read_u8()? as usize;
            if tq >= 4 {
                return Err("quantization table id out of range".to_string());
            }
            self.components.push(Component { id, h, v, tq });
        }
        self.saw_sof = true;
        Ok(())
    }

    fn parse_dri(&mut self) -> Result<(), String> {
        let _payload_len = self.segment_length()?;
        self.restart_interval = self.read_u16()? as u32;
        Ok(())
    }

    fn parse_sos(&mut self) -> Result<DecodedJpeg, String> {
        let _payload_len = self.segment_length()?;
        if !self.saw_sof {
            return Err("SOS before SOF0".to_string());
        }
        let ncomp = self.read_u8()?;
        if ncomp as usize != self.components.len() {
            return Err("SOS component count does not match SOF0".to_string());
        }
        // Map component id -> (dc table, ac table).
        let mut selectors: Vec<(u8, usize, usize)> = Vec::new();
        for _ in 0..ncomp {
            let id = self.read_u8()?;
            let tables = self.read_u8()?;
            selectors.push((id, (tables >> 4) as usize, (tables & 0x0F) as usize));
        }
        let _ss = self.read_u8()?;
        let _se = self.read_u8()?;
        let _ah_al = self.read_u8()?;

        // Resolve quant and Huffman tables per component.
        let mut decoded_components: Vec<DecodedComponent> = Vec::new();
        let hmax = self.components.iter().map(|c| c.h).max().unwrap_or(1);
        let vmax = self.components.iter().map(|c| c.v).max().unwrap_or(1);
        for (component, &(id, dc_id, ac_id)) in self
            .components
            .iter()
            .zip(selectors.iter())
        {
            if component.id != id {
                return Err("SOS component order does not match SOF0".to_string());
            }
            let quant = self
                .quant
                .get(component.tq)
                .and_then(|q| q.as_ref())
                .ok_or("missing quantization table")?;
            let dc = self
                .dc_tables
                .get(dc_id)
                .and_then(|t| t.as_ref())
                .ok_or("missing DC Huffman table")?;
            let ac = self
                .ac_tables
                .get(ac_id)
                .and_then(|t| t.as_ref())
                .ok_or("missing AC Huffman table")?;
            // Plane dimensions rounded up to whole blocks.
            let plane_w = ((self.width as usize * component.h as usize).div_ceil(hmax as usize) + 7) / 8 * 8;
            let plane_h = ((self.height as usize * component.v as usize).div_ceil(vmax as usize) + 7) / 8 * 8;
            decoded_components.push(DecodedComponent {
                component: component.clone(),
                quant: quant.clone(),
                dc: dc.clone(),
                ac: ac.clone(),
                plane: vec![0u8; plane_w * plane_h],
                plane_w,
                plane_h,
            });
        }

        let mut reader = BitReader::new(self.data, self.pos);
        let zigzag = build_zigzag();
        let mcus_x = (self.width as usize).div_ceil((hmax as usize) * 8);
        let mcus_y = (self.height as usize).div_ceil((vmax as usize) * 8);
        let mut dc_preds = vec![0i32; decoded_components.len()];
        let mut restart_count: u32 = 0;
        for my in 0..mcus_y {
            for mx in 0..mcus_x {
                if self.restart_interval > 0
                    && restart_count > 0
                    && restart_count % self.restart_interval == 0
                {
                    reader.expect_restart()?;
                    dc_preds.iter_mut().for_each(|pred| *pred = 0);
                }
                for (ci, decoded) in decoded_components.iter_mut().enumerate() {
                    for by in 0..decoded.component.v {
                        for bx in 0..decoded.component.h {
                            let block = decode_block(
                                &mut reader,
                                &decoded.dc,
                                &decoded.ac,
                                &mut dc_preds[ci],
                            )?;
                            let pixels = idct_dequantize(&block, &decoded.quant, &zigzag);
                            let ox = (mx * decoded.component.h as usize + bx as usize) * 8;
                            let oy = (my * decoded.component.v as usize + by as usize) * 8;
                            for row in 0..8 {
                                decoded.plane[(oy + row) * decoded.plane_w + ox..(oy + row) * decoded.plane_w + ox + 8]
                                    .copy_from_slice(&pixels[row * 8..row * 8 + 8]);
                            }
                        }
                    }
                }
                restart_count += 1;
            }
        }

        // Resume marker parsing after the scan.
        self.pos = reader.marker_scan_pos();

        Ok(self.assemble(decoded_components, hmax, vmax))
    }

    fn assemble(
        &self,
        components: Vec<DecodedComponent>,
        hmax: u8,
        vmax: u8,
    ) -> DecodedJpeg {
        let mut pixels = vec![0u32; self.width as usize * self.height as usize];
        if components.len() == 1 {
            let comp = &components[0];
            for y in 0..self.height as usize {
                for x in 0..self.width as usize {
                    let sx = x * comp.component.h as usize / hmax as usize;
                    let sy = y * comp.component.v as usize / vmax as usize;
                    let gray = comp.plane[sy * comp.plane_w + sx] as u32;
                    pixels[y * self.width as usize + x] = 0xFF00_0000 | (gray << 16) | (gray << 8) | gray;
                }
            }
            return DecodedJpeg {
                width: self.width,
                height: self.height,
                pixels,
            };
        }
        if components.len() != 3 {
            // CMYK and other multi-component encodings are
            // not supported by this baseline decoder.
            // Fall back to the first component as gray.
            let comp = &components[0];
            for y in 0..self.height as usize {
                for x in 0..self.width as usize {
                    let sx = x * comp.component.h as usize / hmax as usize;
                    let sy = y * comp.component.v as usize / vmax as usize;
                    let gray = comp.plane[sy * comp.plane_w + sx] as u32;
                    pixels[y * self.width as usize + x] = 0xFF00_0000 | (gray << 16) | (gray << 8) | gray;
                }
            }
            return DecodedJpeg {
                width: self.width,
                height: self.height,
                pixels,
            };
        }
        // JFIF YCbCr -> RGB (full-range BT.601).
        let y_comp = &components[0];
        let cb_comp = &components[1];
        let cr_comp = &components[2];
        for y in 0..self.height as usize {
            for x in 0..self.width as usize {
                let sample = |comp: &DecodedComponent| -> f64 {
                    let sx = x * comp.component.h as usize / hmax as usize;
                    let sy = y * comp.component.v as usize / vmax as usize;
                    comp.plane[sy * comp.plane_w + sx] as f64
                };
                let yv = sample(y_comp);
                let cb = sample(cb_comp) - 128.0;
                let cr = sample(cr_comp) - 128.0;
                let r = (yv + 1.402 * cr).round().clamp(0.0, 255.0) as u32;
                let g = (yv - 0.344136 * cb - 0.714136 * cr).round().clamp(0.0, 255.0) as u32;
                let b = (yv + 1.772 * cb).round().clamp(0.0, 255.0) as u32;
                pixels[y * self.width as usize + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }
        DecodedJpeg {
            width: self.width,
            height: self.height,
            pixels,
        }
    }

    fn run(&mut self) -> Result<DecodedJpeg, String> {
        if self.data.len() < 2 || self.data[0] != 0xFF || self.data[1] != 0xD8 {
            return Err("missing JPEG SOI marker".to_string());
        }
        self.pos = 2;
        loop {
            let marker = self.next_marker()?;
            match marker {
                0xD9 => {
                    return Err("EOI before SOS".to_string());
                }
                0xC0 => self.parse_sof0()?,
                0xC1 | 0xC2 | 0xC3 => {
                    return Err("unsupported SOF (not baseline SOF0)".to_string());
                }
                0xDB => self.parse_dqt()?,
                0xC4 => self.parse_dht()?,
                0xDD => self.parse_dri()?,
                0xDA => {
                    return self.parse_sos();
                }
                0xD8 | 0x01 | 0xD0..=0xD7 => {
                    // Standalone markers: nothing to do.
                }
                _ => {
                    let payload_len = self.segment_length()?;
                    self.skip_segment(payload_len)?;
                }
            }
        }
    }
}

struct DecodedComponent {
    component: Component,
    quant: [u16; 64],
    dc: HuffTable,
    ac: HuffTable,
    plane: Vec<u8>,
    plane_w: usize,
    plane_h: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::avm2_png_codec::encode_jpeg_rgb;

    fn decode_encoded(width: u32, height: u32, rgb: &[u8], quality: u8) -> DecodedJpeg {
        let encoded = encode_jpeg_rgb(width, height, rgb, quality);
        assert_eq!(&encoded[0..2], &[0xFF, 0xD8], "SOI");
        assert_eq!(&encoded[encoded.len() - 2..], &[0xFF, 0xD9], "EOI");
        decode_jpeg(&encoded).expect("decode_jpeg")
    }

    #[test]
    fn solid_color_roundtrip() {
        // Pure red 16x16 at quality 80 and 100.
        let rgb: Vec<u8> = (0..16 * 16).flat_map(|_| [255u8, 0, 0]).collect();
        for quality in [80u8, 100] {
            let decoded = decode_encoded(16, 16, &rgb, quality);
            assert_eq!((decoded.width, decoded.height), (16, 16));
            for &pixel in &decoded.pixels {
                let (r, g, b) = (((pixel >> 16) & 0xFF) as i32, ((pixel >> 8) & 0xFF) as i32, (pixel & 0xFF) as i32);
                assert!((r - 255).unsigned_abs() <= 8, "r {r} q{quality}");
                assert!(g.unsigned_abs() <= 8, "g {g} q{quality}");
                assert!(b.unsigned_abs() <= 8, "b {b} q{quality}");
            }
        }
    }

    #[test]
    fn gradient_roundtrip() {
        let mut rgb = Vec::new();
        for y in 0..32 {
            for x in 0..32 {
                rgb.extend_from_slice(&[x * 8, y * 8, (x + y) * 4]);
            }
        }
        for (quality, tolerance) in [(80u8, 16i32), (100, 8)] {
            let decoded = decode_encoded(32, 32, &rgb, quality);
            assert_eq!((decoded.width, decoded.height), (32, 32));
            for (i, &pixel) in decoded.pixels.iter().enumerate() {
                let want = &rgb[i * 3..i * 3 + 3];
                let got = [((pixel >> 16) & 0xFF) as i32, ((pixel >> 8) & 0xFF) as i32, (pixel & 0xFF) as i32];
                for channel in 0..3 {
                    assert!(
                        (got[channel] - want[channel] as i32).unsigned_abs() <= tolerance as u32,
                        "quality {quality} pixel {i} channel {channel}: {} vs {}",
                        got[channel],
                        want[channel]
                    );
                }
            }
        }
    }

    #[test]
    fn checkerboard_roundtrip() {
        let mut rgb = Vec::new();
        for y in 0..32 {
            for x in 0..32 {
                let v = if (x / 8 + y / 8) % 2 == 0 { 0 } else { 255 };
                rgb.extend_from_slice(&[v, v, v]);
            }
        }
        for quality in [80u8, 100] {
            let decoded = decode_encoded(32, 32, &rgb, quality);
            assert_eq!((decoded.width, decoded.height), (32, 32));
            // Block interiors stay near the source value.
            for &(x, y, want) in &[(4usize, 4usize, 0i32), (28, 4, 255), (4, 28, 255), (28, 28, 0)] {
                let pixel = decoded.pixels[y * 32 + x];
                let r = ((pixel >> 16) & 0xFF) as i32;
                assert!((r - want).unsigned_abs() <= 32, "quality {quality} at ({x},{y}): {r} vs {want}");
            }
        }
    }

    #[test]
    fn odd_dimensions_roundtrip() {
        let mut rgb = Vec::new();
        for y in 0..5 {
            for x in 0..7 {
                rgb.extend_from_slice(&[x * 30, y * 50, 128]);
            }
        }
        let decoded = decode_encoded(7, 5, &rgb, 90);
        assert_eq!((decoded.width, decoded.height), (7, 5));
        assert_eq!(decoded.pixels.len(), 35);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(decode_jpeg(&[]).is_err());
        assert!(decode_jpeg(&[0xFF, 0xD8]).is_err());
        assert!(decode_jpeg(b"not a jpeg").is_err());
        // Truncated encoder output must not panic.
        let encoded = encode_jpeg_rgb(16, 16, &vec![128u8; 16 * 16 * 3], 80);
        assert!(decode_jpeg(&encoded[..encoded.len() / 2]).is_err());
    }


    #[test]
    fn known_one_by_one_gray_jpeg() {
        // Self-generated minimal 1x1 grayscale baseline JPEG:
        // quant table all 1s, trivial Huffman tables whose
        // single code "0" is DC category 0 (resp. EOB), and
        // one entropy byte 0x00. DC 0 decodes to gray 128.
        let mut data: Vec<u8> = vec![0xFF, 0xD8];
        data.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
        data.extend(std::iter::repeat_n(0x01u8, 64));
        data.extend_from_slice(&[
            0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00,
        ]);
        for header in [0x00u8, 0x10] {
            data.extend_from_slice(&[0xFF, 0xC4, 0x00, 0x14, header, 0x01]);
            data.extend(std::iter::repeat_n(0u8, 15));
            data.push(0x00); // symbol 0
        }
        data.extend_from_slice(&[
            0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x00, 0xFF, 0xD9,
        ]);
        let decoded = decode_jpeg(&data).expect("1x1 gray JPEG");
        assert_eq!((decoded.width, decoded.height), (1, 1));
        assert_eq!(decoded.pixels, vec![0xFF80_8080]);
    }
}
