//! flexlib.controls.Base64Image：解码 data:image base64 URI，保存字节、宽高并绘制位图。

use std::rc::Rc;

use crate::core::{BuildCtx, Component, DrawOp, DrawScene, LayoutCtx, NodeId, Px, Size};
use rustflash_render::bitmap::{decode_image, BitmapData};

/// 最小 base64 解码器（支持标准字母表与 = 填充，忽略空白）。
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut buf: Vec<u8> = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u8 = 0;
    for ch in input.bytes() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        if ch == b'=' {
            break;
        }
        let v = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            buf.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(buf)
}

/// 解析 `data:image/png;base64,....`，返回 (mime, bytes)。
pub fn parse_data_uri(uri: &str) -> Option<(String, Vec<u8>)> {
    let rest = uri.trim().strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let mime = meta
        .split(';')
        .next()
        .unwrap_or("application/octet-stream")
        .to_string();
    let bytes = decode_base64(payload)?;
    Some((mime, bytes))
}

/// 从 PNG 字节的 IHDR 读取宽高；非 PNG 返回 None。
pub fn png_dimensions(bytes: &[u8]) -> Option<(Px, Px)> {
    if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((w as Px, h as Px))
}

pub struct Base64Image {
    pub uri: String,
    pub mime: String,
    pub bytes: Vec<u8>,
    pub img_width: Px,
    pub img_height: Px,
    pub explicit_width: Option<Px>,
    pub explicit_height: Option<Px>,
    decoded: Option<Rc<BitmapData>>,
}

impl Base64Image {
    pub fn new() -> Self {
        Self {
            uri: String::new(),
            mime: String::new(),
            bytes: Vec::new(),
            img_width: 0.0,
            img_height: 0.0,
            explicit_width: None,
            explicit_height: None,
            decoded: None,
        }
    }
    pub fn from_data_uri(uri: impl Into<String>) -> Self {
        let mut s = Self::new();
        s.set_source(uri.into());
        s
    }
    /// 解析并保存字节与宽高（PNG 取 IHDR，否则宽高为 0 等显式尺寸）。
    pub fn set_source(&mut self, uri: String) {
        self.uri = uri.clone();
        self.decoded = None;
        self.bytes.clear();
        self.mime.clear();
        self.img_width = 0.0;
        self.img_height = 0.0;
        let parsed = parse_data_uri(&uri).or_else(|| {
            let bytes = decode_base64(uri.trim())?;
            let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                "image/png"
            } else if bytes.starts_with(b"GIF8") {
                "image/gif"
            } else if bytes.starts_with(&[0xFF, 0xD8]) {
                "image/jpeg"
            } else {
                "application/octet-stream"
            };
            Some((mime.to_string(), bytes))
        });
        if let Some((mime, bytes)) = parsed {
            if let Some((w, h)) = png_dimensions(&bytes) {
                self.img_width = w;
                self.img_height = h;
            }
            self.mime = mime;
            self.bytes = bytes;
        }
    }
    pub fn byte_len(&self) -> usize {
        self.bytes.len()
    }
    pub fn size(&self) -> Size {
        let w = self.explicit_width.unwrap_or(self.img_width);
        let h = self.explicit_height.unwrap_or(self.img_height);
        Size::new(w, h)
    }
}

impl Default for Base64Image {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Base64Image {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.Base64Image"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = format!("data:{};{}b", self.mime, self.bytes.len());
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = format!("data:{};{}b", self.mime, self.bytes.len());
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.size()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        if self.decoded.is_none() && !self.bytes.is_empty() {
            self.decoded = decode_image(&self.bytes).ok().map(Rc::new);
        }
        let n = ctx.tree.node_mut(id);
        n.actual = Size::new(w, h);
        n.custom_draw = self.decoded.as_ref().map(|img| {
            DrawScene::new(vec![DrawOp::Bitmap {
                x: 0.0,
                y: 0.0,
                w,
                h,
                image: img.clone(),
            }])
        });
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
