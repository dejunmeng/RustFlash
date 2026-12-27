//! flexlib.controls.iconLoaderClasses：ICO / ICNS 图标解析器。
//!
//! 对齐 Legacy：`IIconParser` 的 `validIcon` / `sizes` / `data` / `parse()` /
//! `getIconForSize()`；ICO 走小端 ICONDIR + DIB 头，ICNS 走大端四字符码
//! 资源表（is32/il32/ih32/it32 + 8 位蒙版），含 Apple 未公开的 RLE 解码。

use std::collections::BTreeMap;

/// 解析后的图标像素（大端 ARGB 字节序列，行主序）。
#[derive(Clone, Debug, PartialEq)]
pub struct IconPixels {
    pub size: usize,
    pub pixels: Vec<u8>,
}

impl IconPixels {
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        let i = (y * self.size + x) * 4;
        u32::from_be_bytes(self.pixels[i..i + 4].try_into().unwrap())
    }
}

/// 图标解析器接口（对应 `IIconParser`）。
pub trait IIconParser {
    fn valid_icon(&self) -> bool;
    fn sizes(&self) -> &[usize];
    fn data(&self) -> Option<&[u8]>;
    fn set_data(&mut self, data: Vec<u8>);
    fn parse(&mut self);
    fn get_icon_for_size(&self, size: usize) -> Option<IconPixels>;
    /// 旧 API：从头部推断首个尺寸。
    fn parse_dimensions(&self, data: &[u8]) -> Option<(u32, u32)>;
    fn supports(&self, data: &[u8]) -> bool;
}

fn read_u16_le(data: &[u8], pos: &mut usize) -> Option<u16> {
    let b = data.get(*pos..*pos + 2)?;
    *pos += 2;
    Some(u16::from_le_bytes([b[0], b[1]]))
}
fn read_u32_le(data: &[u8], pos: &mut usize) -> Option<u32> {
    let b = data.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn read_u32_be(data: &[u8], pos: &mut usize) -> Option<u32> {
    let b = data.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// ICO 目录项（对应内部 `IconDirEntry`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconDirEntry {
    pub b_width: u8,
    pub b_height: u8,
    pub b_color_count: u8,
    pub b_reserved: u8,
    pub w_planes: u16,
    pub w_bit_count: u16,
    pub dw_bytes_in_res: u32,
    pub dw_image_offset: u32,
}

impl IconDirEntry {
    pub fn width(&self) -> usize {
        if self.b_width == 0 { 256 } else { self.b_width as usize }
    }
    pub fn height(&self) -> usize {
        if self.b_height == 0 { 256 } else { self.b_height as usize }
    }
}

/// DIB 头（对应内部 `BitmapInfoHeader`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BitmapInfoHeader {
    pub bi_size: u32,
    pub bi_width: u32,
    pub bi_height: u32,
    pub bi_planes: u16,
    pub bi_bit_count: u16,
    pub bi_compression: u32,
    pub bi_size_image: u32,
    pub bi_x_pels_per_meter: u32,
    pub bi_y_pels_per_meter: u32,
    pub bi_clr_used: u32,
    pub bi_clr_important: u32,
}

/// 单个 ICO 图标（对应内部 `IconImage`）：仅保留 XOR 像素（AND 蒙版 Legacy 不读）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconImage {
    pub header: BitmapInfoHeader,
    /// 色表字节（Legacy `icColors`；< 24bpp 时读取）。
    pub colors: Vec<u8>,
    pub xor: Vec<u8>,
    pub and_mask: Vec<u8>,
}

/// Windows 图标解析器（对应 `IcoParser`）。
#[derive(Clone, Debug, Default)]
pub struct IcoParser {
    data: Vec<u8>,
    valid_icon: bool,
    pub num_icons: usize,
    pub dir_entries: Vec<IconDirEntry>,
    pub images: BTreeMap<usize, IconImage>,
    sizes_cache: Vec<usize>,
}

impl IcoParser {
    pub const BI_RGB: u32 = 0;
    pub const BI_BITFIELDS: u32 = 3;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn supports(data: &[u8]) -> bool {
        data.len() >= 6 && data[0] == 0 && data[1] == 0 && data[2] == 1 && data[3] == 0
    }

    pub fn valid_icon(&self) -> bool {
        self.valid_icon
    }
    pub fn data(&self) -> Option<&[u8]> {
        if self.data.is_empty() { None } else { Some(&self.data) }
    }
    pub fn set_data(&mut self, data: Vec<u8>) {
        self.data = data;
        self.valid_icon = false;
        self.dir_entries.clear();
        self.images.clear();
        self.sizes_cache.clear();
    }
    pub fn sizes(&self) -> Vec<usize> {
        self.sizes_cache.clone()
    }

    pub fn parse(&mut self) {
        self.valid_icon = self.parse_header() && self.parse_dirs() && self.parse_images();
    }

    fn parse_header(&mut self) -> bool {
        let mut pos = 0usize;
        match (read_u16_le(&self.data, &mut pos), read_u16_le(&self.data, &mut pos)) {
            (Some(0), Some(1)) => {}
            _ => return false,
        }
        match read_u16_le(&self.data, &mut pos) {
            Some(n) => self.num_icons = n as usize,
            None => return false,
        }
        true
    }

    fn parse_dirs(&mut self) -> bool {
        let mut pos = 6usize;
        for _ in 0..self.num_icons {
            let (Some(b_width), Some(b_height), Some(b_color_count), Some(b_reserved),
                 Some(w_planes), Some(w_bit_count), Some(dw_bytes_in_res), Some(dw_image_offset)) = (
                self.data.get(pos).copied(),
                self.data.get(pos + 1).copied(),
                self.data.get(pos + 2).copied(),
                self.data.get(pos + 3).copied(),
                read_u16_le(&self.data, &mut (pos + 4)),
                read_u16_le(&self.data, &mut (pos + 6)),
                read_u32_le(&self.data, &mut (pos + 8)),
                read_u32_le(&self.data, &mut (pos + 12)),
            ) else {
                return false;
            };
            pos += 16;
            self.dir_entries.push(IconDirEntry {
                b_width, b_height, b_color_count, b_reserved, w_planes, w_bit_count,
                dw_bytes_in_res, dw_image_offset,
            });
        }
        true
    }

    fn parse_images(&mut self) -> bool {
        for dir in self.dir_entries.clone() {
            let mut pos = dir.dw_image_offset as usize;
            let Some(header) = parse_dib_header(&self.data, &mut pos) else {
                return false;
            };
            if header.bi_bit_count < 24 {
                continue; // Legacy：< 24bpp 不支持
            }
            if header.bi_bit_count == 32 && header.bi_compression == Self::BI_BITFIELDS {
                pos += 12; // 3 DWORD 色表
            }
            // biHeight 包含 XOR 与 AND 两半，故像素行数取一半。
            let image_len = ((header.bi_height / 2) * header.bi_width * 4) as usize;
            let Some(xor) = self.data.get(pos..pos + image_len).map(|s| s.to_vec()) else {
                return false;
            };
            self.images.insert(dir.width(), IconImage { header, colors: Vec::new(), xor, and_mask: Vec::new() });
        }
        self.sizes_cache = self.images.keys().copied().collect();
        self.sizes_cache.sort_unstable_by(|a, b| b.cmp(a));
        true
    }

    /// Legacy `processImage`：BGRA 小端像素 → 大端 ARGB。
    pub fn process_image(xor: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(xor.len());
        for px in xor.chunks_exact(4) {
            out.extend_from_slice(&[px[3], px[2], px[1], px[0]]);
        }
        out
    }

    /// Legacy `mirrorBitmap`：关于水平轴翻转（DIB 自底向上存储）。
    pub fn mirror_pixels(size: usize, pixels: &[u8]) -> Vec<u8> {
        let mut out = pixels.to_vec();
        for y in 0..size / 2 {
            let y2 = size - 1 - y;
            for x in 0..size {
                let a = (y * size + x) * 4;
                let b = (y2 * size + x) * 4;
                let (ta, tb): ([u8; 4], [u8; 4]) = (
                    out[a..a + 4].try_into().unwrap(),
                    out[b..b + 4].try_into().unwrap(),
                );
                out[a..a + 4].copy_from_slice(&tb);
                out[b..b + 4].copy_from_slice(&ta);
            }
        }
        out
    }

    /// 选取尺寸：优先不大于请求的最大尺寸，否则最小尺寸（Legacy 降级循环）。
    pub fn pick_size(&self, requested: usize) -> Option<usize> {
        let mut sizes = self.sizes();
        sizes.sort_unstable();
        sizes.iter().copied().rev().find(|&s| s <= requested).or_else(|| sizes.first().copied())
    }

    pub fn get_icon_for_size(&self, size: usize) -> Option<IconPixels> {
        let picked = self.pick_size(size)?;
        let image = self.images.get(&picked)?;
        let argb = Self::process_image(&image.xor);
        let pixels = Self::mirror_pixels(picked, &argb);
        Some(IconPixels { size: picked, pixels })
    }

    fn dim(byte: u8) -> u32 {
        if byte == 0 { 256 } else { byte as u32 }
    }
}

impl IIconParser for IcoParser {
    fn valid_icon(&self) -> bool {
        self.valid_icon
    }
    fn sizes(&self) -> &[usize] {
        &self.sizes_cache
    }
    fn data(&self) -> Option<&[u8]> {
        IcoParser::data(self)
    }
    fn set_data(&mut self, data: Vec<u8>) {
        IcoParser::set_data(self, data);
    }
    fn parse(&mut self) {
        IcoParser::parse(self);
    }
    fn get_icon_for_size(&self, size: usize) -> Option<IconPixels> {
        IcoParser::get_icon_for_size(self, size)
    }
    fn parse_dimensions(&self, data: &[u8]) -> Option<(u32, u32)> {
        if !Self::supports(data) {
            return None;
        }
        Some((Self::dim(*data.get(6).unwrap_or(&0)), Self::dim(*data.get(7).unwrap_or(&0))))
    }
    fn supports(&self, data: &[u8]) -> bool {
        Self::supports(data)
    }
}

fn parse_dib_header(data: &[u8], pos: &mut usize) -> Option<BitmapInfoHeader> {
    Some(BitmapInfoHeader {
        bi_size: read_u32_le(data, pos)?,
        bi_width: read_u32_le(data, pos)?,
        bi_height: read_u32_le(data, pos)?,
        bi_planes: read_u16_le(data, pos)?,
        bi_bit_count: read_u16_le(data, pos)?,
        bi_compression: read_u32_le(data, pos)?,
        bi_size_image: read_u32_le(data, pos)?,
        bi_x_pels_per_meter: read_u32_le(data, pos)?,
        bi_y_pels_per_meter: read_u32_le(data, pos)?,
        bi_clr_used: read_u32_le(data, pos)?,
        bi_clr_important: read_u32_le(data, pos)?,
    })
}

fn four_char_code(s: &str) -> u32 {
    let mut b = [0u8; 4];
    b[..s.len().min(4)].copy_from_slice(s.as_bytes());
    u32::from_be_bytes(b)
}

/// Mac OS 图标解析器（对应 `IcnsParser`）。
#[derive(Clone, Debug, Default)]
pub struct IcnsParser {
    data: Vec<u8>,
    valid_icon: bool,
    pub bitmaps: BTreeMap<usize, Vec<u8>>,
    pub masks: BTreeMap<usize, Vec<u8>>,
    sizes_cache: Vec<usize>,
}

impl IcnsParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn supports(data: &[u8]) -> bool {
        data.len() >= 4 && &data[0..4] == b"icns"
    }

    pub fn valid_icon(&self) -> bool {
        self.valid_icon
    }
    pub fn data(&self) -> Option<&[u8]> {
        if self.data.is_empty() { None } else { Some(&self.data) }
    }
    pub fn set_data(&mut self, data: Vec<u8>) {
        self.data = data;
        self.valid_icon = false;
        self.bitmaps.clear();
        self.masks.clear();
        self.sizes_cache.clear();
    }

    pub fn parse(&mut self) {
        let mut pos = 0usize;
        let (Some(marker), Some(len)) = (read_u32_be(&self.data, &mut pos), read_u32_be(&self.data, &mut pos)) else {
            return;
        };
        if marker != four_char_code("icns") || len as usize != self.data.len() {
            return;
        }
        self.valid_icon = true;
        while self.data.len() - pos >= 4 {
            let Some(icon_type) = read_u32_be(&self.data, &mut pos) else { break };
            if !self.process_icon(icon_type, &mut pos) {
                break;
            }
        }
    }

    fn process_icon(&mut self, icon_type: u32, pos: &mut usize) -> bool {
        match icon_type {
            t if t == four_char_code("is32") => self.process_32_bit_icon(16, pos),
            t if t == four_char_code("s8mk") => self.process_8_bit_mask(16, pos),
            t if t == four_char_code("il32") => self.process_32_bit_icon(32, pos),
            t if t == four_char_code("l8mk") => self.process_8_bit_mask(32, pos),
            t if t == four_char_code("ih32") => self.process_32_bit_icon(48, pos),
            t if t == four_char_code("h8mk") => self.process_8_bit_mask(48, pos),
            t if t == four_char_code("it32") => self.process_32_bit_icon(128, pos),
            t if t == four_char_code("t8mk") => self.process_8_bit_mask(128, pos),
            _ => self.skip_icon(pos),
        }
    }

    fn skip_icon(&self, pos: &mut usize) -> bool {
        match read_u32_be(&self.data, pos) {
            Some(len) if len >= 8 => {
                *pos += (len - 8) as usize;
                true
            }
            _ => false,
        }
    }

    fn process_32_bit_icon(&mut self, size: usize, pos: &mut usize) -> bool {
        let Some(len) = read_u32_be(&self.data, pos) else { return false };
        if len < 8 {
            return false;
        }
        let body_len = (len - 8) as usize;
        let Some(raw) = self.data.get(*pos..*pos + body_len).map(|s| s.to_vec()) else {
            return false;
        };
        *pos += body_len;
        self.bitmaps.insert(size, decompress_bitmap(&raw, size * size));
        self.refresh_sizes();
        true
    }

    fn process_8_bit_mask(&mut self, size: usize, pos: &mut usize) -> bool {
        let Some(len) = read_u32_be(&self.data, pos) else { return false };
        if len < 8 {
            return false;
        }
        let body_len = (len - 8) as usize;
        let Some(raw) = self.data.get(*pos..*pos + body_len).map(|s| s.to_vec()) else {
            return false;
        };
        *pos += body_len;
        // Legacy：每个蒙版字节写为大端 int（alpha 在高字节）。
        let mut pixels = Vec::with_capacity(body_len * 4);
        for b in raw {
            pixels.extend_from_slice(&((b as u32) << 24).to_be_bytes());
        }
        self.masks.insert(size, pixels);
        self.refresh_sizes();
        true
    }

    fn refresh_sizes(&mut self) {
        self.sizes_cache = self
            .bitmaps
            .keys()
            .filter(|s| self.masks.contains_key(s))
            .copied()
            .collect();
        self.sizes_cache.sort_unstable_by(|a, b| b.cmp(a));
    }

    pub fn pick_size(&self, requested: usize) -> Option<usize> {
        let mut sizes = self.sizes_cache.clone();
        sizes.sort_unstable();
        sizes.iter().copied().rev().find(|&s| s <= requested).or_else(|| sizes.first().copied())
    }

    pub fn get_icon_for_size(&self, size: usize) -> Option<IconPixels> {
        let picked = self.pick_size(size)?;
        let bitmap = self.bitmaps.get(&picked)?;
        let mask = self.masks.get(&picked)?;
        if bitmap.len() != mask.len() {
            return None;
        }
        // Legacy `mergeAlpha`：保留位图的 RGB，取蒙版的高字节作 alpha。
        let mut pixels = Vec::with_capacity(bitmap.len());
        for (c, a) in bitmap.chunks_exact(4).zip(mask.chunks_exact(4)) {
            pixels.extend_from_slice(&[a[0], c[1], c[2], c[3]]);
        }
        Some(IconPixels { size: picked, pixels })
    }

    pub fn sizes_list(&self) -> Vec<usize> {
        self.sizes_cache.clone()
    }
}

impl IIconParser for IcnsParser {
    fn valid_icon(&self) -> bool {
        self.valid_icon
    }
    fn sizes(&self) -> &[usize] {
        &self.sizes_cache
    }
    fn data(&self) -> Option<&[u8]> {
        IcnsParser::data(self)
    }
    fn set_data(&mut self, data: Vec<u8>) {
        IcnsParser::set_data(self, data);
    }
    fn parse(&mut self) {
        IcnsParser::parse(self);
    }
    fn get_icon_for_size(&self, size: usize) -> Option<IconPixels> {
        IcnsParser::get_icon_for_size(self, size)
    }
    fn parse_dimensions(&self, data: &[u8]) -> Option<(u32, u32)> {
        if !Self::supports(data) {
            return None;
        }
        // 解析头与首个资源类型推断尺寸；无有效资源时回退 16x16（旧占位行为）。
        let mut p = Self::new();
        p.set_data(data.to_vec());
        p.parse();
        p.sizes_cache.first().map(|s| (*s as u32, *s as u32)).or(Some((16, 16)))
    }
    fn supports(&self, data: &[u8]) -> bool {
        Self::supports(data)
    }
}

/// Apple RLE 解码（Legacy `decompressBitmap`）：逐通道（R/G/B）解压后组装 ARGB。
pub fn decompress_bitmap(bm: &[u8], channel_len: usize) -> Vec<u8> {
    let mut pos = 0usize;
    let mut channels = Vec::new();
    for _ in 0..3 {
        let mut channel = Vec::with_capacity(channel_len);
        while channel.len() < channel_len {
            let Some(b) = bm.get(pos).copied() else { break };
            pos += 1;
            if b & 0x80 != 0 {
                let Some(val) = bm.get(pos).copied() else { break };
                pos += 1;
                let run_len = (b - 125) as usize;
                channel.extend(std::iter::repeat_n(val, run_len));
            } else {
                let run_len = b as usize + 1;
                let Some(chunk) = bm.get(pos..pos + run_len).map(|s| s.to_vec()) else { break };
                pos += run_len;
                channel.extend(chunk);
            }
        }
        channel.truncate(channel_len);
        channels.push(channel);
    }
    let mut out = Vec::with_capacity(channel_len * 4);
    for i in 0..channel_len {
        let r = channels.get(0).and_then(|c| c.get(i)).copied().unwrap_or(0);
        let g = channels.get(1).and_then(|c| c.get(i)).copied().unwrap_or(0);
        let b = channels.get(2).and_then(|c| c.get(i)).copied().unwrap_or(0);
        out.extend_from_slice(&[0xFF, r, g, b]);
    }
    out
}

pub struct IconParserFactory;

impl IconParserFactory {
    /// Legacy `newParser`：读前 4 字节魔数选择解析器（不解析内容）。
    pub fn new_parser(data: &[u8]) -> Option<Box<dyn IIconParser>> {
        match data.get(0..4) {
            Some([0, 0, 1, 0]) => Some(Box::new(IcoParser::new())),
            Some(b"icns") => Some(Box::new(IcnsParser::new())),
            _ => None,
        }
    }

    /// 按数据头选择解析器（icns 优先，其次 ico）。
    pub fn parser_for(data: &[u8]) -> Option<Box<dyn IIconParser>> {
        let icns: Box<dyn IIconParser> = Box::new(IcnsParser::new());
        if icns.supports(data) {
            return Some(icns);
        }
        let ico: Box<dyn IIconParser> = Box::new(IcoParser::new());
        if ico.supports(data) {
            return Some(ico);
        }
        None
    }
}