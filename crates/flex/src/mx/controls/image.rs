//! mx.controls.Image：支持 data URI / Base64 PNG、JPEG 解码与位图绘制。

use std::rc::Rc;

use crate::core::{BuildCtx, Component, DrawOp, DrawScene, LayoutCtx, NodeId, Px, Size};
use rustflash_render::bitmap::{decode_image, BitmapData};

use crate::flexlib::controls::base64_image::{decode_base64, parse_data_uri};

pub struct Image {
    pub source: String,
    pub width: f32,
    pub height: f32,
    decoded: Option<Rc<BitmapData>>,
    decoded_source: String,
}

impl Image {
    pub fn new() -> Self {
        Self {
            source: String::new(),
            width: f32::NAN,
            height: f32::NAN,
            decoded: None,
            decoded_source: String::new(),
        }
    }

    fn ensure_decoded(&mut self) {
        if self.source == self.decoded_source {
            return;
        }
        self.decoded_source = self.source.clone();
        self.decoded = decode_source(&self.source);
    }

    pub fn bitmap(&mut self) -> Option<Rc<BitmapData>> {
        self.ensure_decoded();
        self.decoded.clone()
    }
}

/// 支持 `data:image/...;base64,...`、裸 Base64、或直接给定的 PNG/JPEG 字节文本。
pub(crate) fn decode_source(source: &str) -> Option<Rc<BitmapData>> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = if let Some((_, b)) = parse_data_uri(trimmed) {
        b
    } else if let Some(b) = decode_base64(trimmed) {
        b
    } else {
        return None;
    };
    decode_image(&bytes).ok().map(Rc::new)
}

impl Default for Image {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Image {
    fn class_name(&self) -> &'static str { "mx.controls.Image" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        if self.width.is_finite() { n.explicit.w = self.width; }
        if self.height.is_finite() { n.explicit.h = self.height; }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        if self.width.is_finite() { n.explicit.w = self.width; }
        if self.height.is_finite() { n.explicit.h = self.height; }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.ensure_decoded();
        let (iw, ih) = self
            .decoded
            .as_ref()
            .map(|b| (b.width as Px, b.height as Px))
            .unwrap_or((16.0, 16.0));
        Size::new(
            if self.width.is_finite() { self.width } else { iw },
            if self.height.is_finite() { self.height } else { ih },
        )
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.ensure_decoded();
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
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Color, UiRoot};
    use crate::display::cpu::{paint_cpu_rgba, CpuTarget};

    const PNG_2X2: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAF0lEQVR4nGP4z8DwHwwZGP43/P//nwEARk4IeZvz32MAAAAASUVORK5CYII=";

    #[test]
    fn data_uri_image_decodes_measures_and_paints() {
        let mut root = UiRoot::new(40.0, 20.0);
        let root_id = root.mount(None, None);
        let uri = format!("data:image/png;base64,{PNG_2X2}");
        let mut img = Image::new();
        img.source = uri;
        img.width = 20.0;
        img.height = 20.0;
        let id = root.mount(Some(Box::new(img)), Some(root_id));
        root.validate();
        assert_eq!(root.tree.node(id).actual, crate::core::Size::new(20.0, 20.0));
        assert!(root.tree.node(id).custom_draw.is_some());
        let mut target = CpuTarget::new(40, 20);
        target.background = 0xFFFF_FFFF;
        let rgba = paint_cpu_rgba(&root.tree, root_id, &target);
        let pixel = |x: usize, y: usize| {
            let i = (y * 40 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        };
        // 位图从 (0,0) 开始铺 20×20，2×2 四象限分别为红/绿/半透明蓝/透明。
        assert_eq!(pixel(5, 5), [255, 0, 0]);
        assert_eq!(pixel(15, 5), [0, 255, 0]);
        let blend = pixel(5, 15);
        assert!(blend[2] >= 250 && (120..=136).contains(&blend[0]), "blend={blend:?}");
        assert_eq!(pixel(15, 15), [255, 255, 255]);
    }

    #[test]
    fn image_without_data_keeps_placeholder_size() {
        let mut img = Image::new();
        img.width = 32.0;
        img.height = 24.0;
        let mut root = UiRoot::new(50.0, 50.0);
        let root_id = root.mount(None, None);
        let id = root.mount(Some(Box::new(img)), Some(root_id));
        root.validate();
        assert_eq!(root.tree.node(id).actual, crate::core::Size::new(32.0, 24.0));
        assert!(root.tree.node(id).custom_draw.is_none());
        let _ = Color::WHITE;
    }
}
