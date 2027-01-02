//! CPU painter: rasterizes a Flex `Tree` through `rustflash-render`.

use crate::core::{NodeId, Tree};
use crate::display::skin::{paint_tree, BitmapMap, PaintEnv};
use rustflash_render::geom::SRect;
use rustflash_render::raster::Raster;
use rustflash_render::swf::Character;
use std::collections::HashMap;
use std::rc::Rc;

pub struct CpuTarget {
    /// 布局尺寸（CSS 像素）。
    pub width: usize,
    pub height: usize,
    pub antialias: bool,
    pub background: u32,
    /// 设备像素 / 布局像素的整数倍率：栅格按 `width * scale` 绘制，
    /// 布局仍用 CSS 像素，浏览器缩放时布局随之重排（见 typed_ui::Runtime）。
    pub scale: usize,
}

impl CpuTarget {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, antialias: true, background: 0xFFFF_FFFF, scale: 1 }
    }

    pub fn with_scale(mut self, scale: usize) -> Self {
        self.scale = scale.max(1);
        self
    }
}

/// Stateful CPU painter. Unlike the stateless `paint_cpu_rgba` helper, this
/// retains the main raster and RGBA buffer so a dirty rectangle can be painted
/// without clearing or replacing pixels outside that rectangle.
pub struct CpuPainter {
    raster: Raster,
    rgba: Vec<u8>,
    width: usize,
    height: usize,
    scale: usize,
    background: u32,
    antialias: bool,
    initialized: bool,
}

impl CpuPainter {
    pub fn new(width: usize, height: usize, scale: usize, background: u32) -> Self {
        let scale = scale.max(1);
        Self {
            raster: Raster::new(width * scale, height * scale, true),
            rgba: Vec::new(),
            width,
            height,
            scale,
            background,
            antialias: true,
            initialized: false,
        }
    }

    pub fn antialias(&self) -> bool {
        self.antialias
    }

    /// 切换 CPU 光栅化的抗锯齿质量。交互拖动期间可临时关闭（4x 超采样
    /// 栅格化成本约为关闭时的 2.5~3 倍），结束后再恢复高质量。
    /// 已导出的 RGBA 帧缓冲保持有效；后续局部/完整重绘使用新的质量。
    pub fn set_antialias(&mut self, antialias: bool) {
        if self.antialias == antialias {
            return;
        }
        self.antialias = antialias;
        self.raster = Raster::new(
            self.width * self.scale.max(1),
            self.height * self.scale.max(1),
            antialias,
        );
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub fn resize(&mut self, width: usize, height: usize, scale: usize, background: u32) {
        let scale = scale.max(1);
        if self.width == width && self.height == height && self.scale == scale && self.background == background {
            return;
        }
        let antialias = self.antialias;
        *self = Self::new(width, height, scale, background);
        self.antialias = antialias;
        if !antialias {
            self.raster = Raster::new(
                self.width * self.scale.max(1),
                self.height * self.scale.max(1),
                false,
            );
        }
    }

    fn target(&self) -> CpuTarget {
        let mut target = CpuTarget::new(self.width, self.height)
            .with_scale(self.scale)
            .with_background(self.background);
        target.antialias = self.antialias;
        target
    }

    pub fn paint_full(&mut self, tree: &Tree, root: NodeId) {
        let target = self.target();
        let scale = target.scale.max(1);
        let w = target.width * scale;
        let h = target.height * scale;
        let aa: i32 = if target.antialias { 4 } else { 1 };
        let full = rustflash_render::geom::SRect::new(0, 0, w as i32, h as i32);
        let edge = rustflash_render::geom::SRect::new(0, 0, (w * aa as usize) as i32, (h * aa as usize) as i32);
        if self.raster.width != w || self.raster.height != h || self.raster.antialias != target.antialias {
            self.raster = Raster::new(w, h, target.antialias);
        }
        render_into(&mut self.raster, tree, root, &target, edge, full, None);
        self.raster.export_rgba(&mut self.rgba);
        self.initialized = true;
    }

    /// Paint only the supplied logical rectangle and export that same device
    /// rectangle. The first paint, resize, or a backend switch falls back to a
    /// full paint because there is no valid previous framebuffer yet.
    pub fn paint_region(&mut self, tree: &Tree, root: NodeId, region: crate::core::Rect) {
        let target = self.target();
        let scale = target.scale.max(1);
        let expected = target.width * scale * target.height * scale * 4;
        if !self.initialized || self.rgba.len() != expected {
            self.paint_full(tree, root);
            return;
        }
        let Some(device) = device_region(&target, region, 2) else { return };
        let w = target.width * scale;
        let h = target.height * scale;
        if self.raster.width != w
            || self.raster.height != h
            || self.raster.antialias != target.antialias
        {
            self.raster = Raster::new(w, h, target.antialias);
        }
        let aa: i32 = if target.antialias { 4 } else { 1 };
        let edge = rustflash_render::geom::SRect::new(
            device.xmin * aa,
            device.ymin * aa,
            device.xmax * aa,
            device.ymax * aa,
        );
        render_into(&mut self.raster, tree, root, &target, edge, device, Some(device));
        self.raster.export_rgba_rect(&mut self.rgba, device);
    }
}

impl CpuTarget {
    fn with_background(mut self, background: u32) -> Self {
        self.background = background;
        self
    }
}

fn clear_device_rect(raster: &mut Raster, rect: rustflash_render::geom::SRect) {
    let x0 = rect.xmin.clamp(0, raster.width as i32) as usize;
    let x1 = rect.xmax.clamp(0, raster.width as i32) as usize;
    let y0 = rect.ymin.clamp(0, raster.height as i32) as usize;
    let y1 = rect.ymax.clamp(0, raster.height as i32) as usize;
    for y in y0..y1 {
        let row = y * raster.width;
        for x in x0..x1 {
            raster.img[row + x] = 0;
            raster.alpha_img[row + x] = 0;
        }
    }
}

fn device_region(target: &CpuTarget, region: crate::core::Rect, padding: i32) -> Option<rustflash_render::geom::SRect> {
    let scale = target.scale.max(1) as i32;
    let w = (target.width * target.scale.max(1)) as i32;
    let h = (target.height * target.scale.max(1)) as i32;
    let x0 = ((region.x * scale as f32).floor() as i32 - padding).clamp(0, w);
    let y0 = ((region.y * scale as f32).floor() as i32 - padding).clamp(0, h);
    let x1 = (((region.x + region.w) * scale as f32).ceil() as i32 + padding).clamp(0, w);
    let y1 = (((region.y + region.h) * scale as f32).ceil() as i32 + padding).clamp(0, h);
    if x1 <= x0 || y1 <= y0 {
        None
    } else {
        Some(SRect::new(x0, y0, x1, y1))
    }
}

/// Shared full/partial renderer. `edge` is in main raster edge units;
/// `clear` is a device-pixel rectangle. `text_region` restricts text composition
/// to a device rectangle; `None` computes the full text bounding box.
fn render_into(
    raster: &mut Raster,
    tree: &Tree,
    root: NodeId,
    target: &CpuTarget,
    edge: rustflash_render::geom::SRect,
    clear: rustflash_render::geom::SRect,
    text_region: Option<rustflash_render::geom::SRect>,
) {
    let scale = target.scale.max(1);
    raster.begin_paint_clip(edge);
    let full_w = target.width * scale;
    let full_h = target.height * scale;
    if clear.xmin == 0 && clear.ymin == 0 && clear.xmax == full_w as i32 && clear.ymax == full_h as i32 {
        raster.img.fill(0);
        raster.alpha_img.fill(0);
    } else {
        clear_device_rect(raster, clear);
    }
    // A partial transparent pass must still clear its old pixels. Clearing is
    // done above even when the background alpha is zero.
    if target.background >> 24 != 0 {
        raster.add_background(target.background);
    }
    let hr = if target.antialias { 4 * scale as i32 } else { scale as i32 };
    let dictionary: HashMap<u16, Rc<Character>> = HashMap::new();
    let empty_tables: &[u8] = &[];
    let mut bitmaps: BitmapMap = HashMap::new();
    let mut text_caches: Vec<rustflash_render::shapes::ObjectCache> = Vec::new();
    {
        let mut env = PaintEnv {
            dictionary: &dictionary,
            bitmaps: &mut bitmaps,
            jpeg_tables: empty_tables,
            antialias: target.antialias,
        };
        paint_tree(tree, root, hr, hr * 2, &mut env, &mut |cache| {
            if cache.is_text {
                text_caches.push(cache.clone());
            } else {
                raster.add_object(cache, None);
            }
        });
    }
    raster.paint_bits();
    composite_text_groups(raster, text_caches, target, text_region, full_w, full_h, scale);
}

fn intersect_rect(a: SRect, b: SRect) -> SRect {
    SRect::new(
        a.xmin.max(b.xmin),
        a.ymin.max(b.ymin),
        a.xmax.min(b.xmax),
        a.ymax.min(b.ymax),
    )
}

#[allow(clippy::too_many_arguments)]
fn composite_text_group(
    raster: &mut Raster,
    text_caches: &[rustflash_render::shapes::ObjectCache],
    target: &CpuTarget,
    text_region: Option<SRect>,
    clip_override: Option<SRect>,
    full_w: usize,
    full_h: usize,
    scale: usize,
) {
    if text_caches.is_empty() {
        return;
    }
    let aa: i32 = if target.antialias { 4 } else { 1 };
    let tw = target.width * scale * 2;
    let th = target.height * scale * 2;
    thread_local! {
        static TEXT_RASTER: std::cell::RefCell<Option<Raster>> = const { std::cell::RefCell::new(None) };
    }
    let mut tr = TEXT_RASTER.with(|cell| {
        let mut slot = cell.borrow_mut();
        let need = match slot.as_ref() {
            Some(r) => r.width != tw || r.height != th || r.antialias != target.antialias,
            None => true,
        };
        if need {
            *slot = Some(Raster::new(tw, th, target.antialias));
        }
        slot.take().expect("text raster cached")
    });

    let (mut clip, mut composite) = if let Some(region) = text_region {
        let pad = 2 * aa;
        let align_down = |v: i32| (v.div_euclid(aa) * aa).max(0);
        let align_up = |v: i32, max: i32| ((v + aa - 1).div_euclid(aa) * aa).min(max);
        let clip = SRect::new(
            align_down(region.xmin * 2 * aa - pad),
            align_down(region.ymin * 2 * aa - pad),
            align_up(region.xmax * 2 * aa + pad, (tw * aa as usize) as i32),
            align_up(region.ymax * 2 * aa + pad, (th * aa as usize) as i32),
        );
        (clip, region)
    } else {
        let (mut xmin, mut xmax, mut ymin, mut ymax) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for cache in text_caches {
            for e in &cache.edges {
                for p in [e.a1, e.ctrl, e.a2] {
                    xmin = xmin.min(p.x);
                    xmax = xmax.max(p.x);
                    ymin = ymin.min(p.y);
                    ymax = ymax.max(p.y);
                }
            }
        }
        if xmin > xmax || ymin > ymax {
            TEXT_RASTER.with(|cell| *cell.borrow_mut() = Some(tr));
            return;
        }
        let max_x = (tw * aa as usize) as i32;
        let max_y = (th * aa as usize) as i32;
        let clip = SRect::new(
            (xmin.div_euclid(aa) * aa).max(0),
            (ymin.div_euclid(aa) * aa).max(0),
            ((xmax + aa - 1).div_euclid(aa) * aa).min(max_x),
            ((ymax + aa - 1).div_euclid(aa) * aa).min(max_y),
        );
        let div = 2 * aa;
        let composite = SRect::new(
            (clip.xmin.div_euclid(div)).max(0),
            (clip.ymin.div_euclid(div)).max(0),
            ((clip.xmax + div - 1).div_euclid(div)).min(full_w as i32),
            ((clip.ymax + div - 1).div_euclid(div)).min(full_h as i32),
        );
        (clip, composite)
    };

    if let Some(override_rect) = clip_override {
        let pad = 2 * aa;
        let override_text = SRect::new(
            override_rect.xmin * 2 * aa - pad,
            override_rect.ymin * 2 * aa - pad,
            override_rect.xmax * 2 * aa + pad,
            override_rect.ymax * 2 * aa + pad,
        );
        clip = intersect_rect(clip, override_text);
        composite = intersect_rect(composite, override_rect);
    }

    if clip.xmax > clip.xmin && clip.ymax > clip.ymin {
        tr.begin_paint_layer_clip(clip);
        for cache in text_caches {
            tr.add_object(cache, None);
        }
        tr.paint_bits();
        composite_text_layer(
            raster,
            &tr,
            composite.xmin.max(0) as usize,
            composite.ymin.max(0) as usize,
            composite.xmax.min(full_w as i32).max(0) as usize,
            composite.ymax.min(full_h as i32).max(0) as usize,
            full_w,
        );
    }
    TEXT_RASTER.with(|cell| *cell.borrow_mut() = Some(tr));
}

fn composite_text_groups(
    raster: &mut Raster,
    caches: Vec<rustflash_render::shapes::ObjectCache>,
    target: &CpuTarget,
    text_region: Option<SRect>,
    full_w: usize,
    full_h: usize,
    scale: usize,
) {
    if caches.is_empty() {
        return;
    }
    let aa: i32 = if target.antialias { 4 } else { 1 };
    let div = 2.0 * aa as f32;
    let mut group = Vec::new();
    let mut group_clip = None;
    for cache in caches {
        let cache_clip = cache.clip_rect.map(|(x0, y0, x1, y1)| {
            SRect::new(
                (x0 / div).floor() as i32,
                (y0 / div).floor() as i32,
                (x1 / div).ceil() as i32,
                (y1 / div).ceil() as i32,
            )
        });
        if group_clip != cache_clip {
            composite_text_group(
                raster, &group, target, text_region, group_clip, full_w, full_h, scale,
            );
            group.clear();
            group_clip = cache_clip;
        }
        group.push(cache);
    }
    composite_text_group(
        raster, &group, target, text_region, group_clip, full_w, full_h, scale,
    );
}

pub fn paint_cpu(tree: &Tree, root: NodeId, target: &CpuTarget) -> Raster {
    let scale = target.scale.max(1);
    let w = target.width * scale;
    let h = target.height * scale;
    let aa: i32 = if target.antialias { 4 } else { 1 };
    let mut raster = Raster::new(w, h, target.antialias);
    let full = rustflash_render::geom::SRect::new(0, 0, w as i32, h as i32);
    let edge = rustflash_render::geom::SRect::new(0, 0, (w * aa as usize) as i32, (h * aa as usize) as i32);
    render_into(&mut raster, tree, root, target, edge, full, None);
    raster
}

/// 将 2 倍分辨率的透明文本层以覆盖率混合到主光栅上（仅合成包围盒矩形）。
fn composite_text_layer(
    main: &mut Raster,
    text: &Raster,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    width: usize,
) {
    // 直接读取文本层的预乘 RGB 与覆盖率缓冲，避免整屏导出拷贝。
    // 下采样用 max 而非平均：亚像素细笔画（如宋体 '/' 仅约 0.4px 宽）
    // 经平均后被稀释成浅灰、看似断裂；取 2×2 中最大覆盖率的子像素
    // 保留笔画的峰值强度，效果接近 hinting 的「笔画吸附到整像素」。
    let tw = width * 2;
    for y in y0..y1 {
        for x in x0..x1 {
            let mut best_a = 0u32;
            let (mut best_r, mut best_g, mut best_b) = (0u32, 0u32, 0u32);
            for dy in 0..2usize {
                for dx in 0..2usize {
                    let ti = (2 * y + dy) * tw + (2 * x + dx);
                    if ti < text.img.len() && ti < text.alpha_img.len() {
                        let a = text.alpha_img[ti] as u32;
                        if a > best_a {
                            best_a = a;
                            let v = text.img[ti];
                            best_r = (v >> 16) as u32;
                            best_g = ((v >> 8) & 0xFF) as u32;
                            best_b = (v & 0xFF) as u32;
                        }
                    }
                }
            }
            if best_a == 0 {
                continue;
            }
            // 不再对所有文本提升覆盖率：全局 boost 会把内置西文字体的
            // 抗锯齿笔画压得过黑。保留 max 下采样即可保护细笔画，
            // 西文与中文都使用原始覆盖率合成。
            let a = best_a;
            let di = y * width + x;
            let dst = main.img[di];
            let dr = (dst >> 16) as u32;
            let dg = ((dst >> 8) & 0xFF) as u32;
            let db = (dst & 0xFF) as u32;
            let inv = 255 - a;
            let r = (best_r + dr * inv / 255).min(255);
            let g = (best_g + dg * inv / 255).min(255);
            let b = (best_b + db * inv / 255).min(255);
            main.img[di] = ((r << 16) | (g << 8) | b) as u32;
        }
    }
}

/// Render to RGBA8 pixels (width * scale × height * scale × 4).
pub fn paint_cpu_rgba(tree: &Tree, root: NodeId, target: &CpuTarget) -> Vec<u8> {
    let raster = paint_cpu(tree, root, target);
    let mut out = Vec::with_capacity(target.width * target.scale.max(1) * target.height * target.scale.max(1) * 4);
    raster.export_rgba(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Color, UiRoot};

    #[test]
    fn paints_background_and_text_pixels() {
        let mut root = UiRoot::new(120.0, 40.0);
        let id = root.mount(None, None);
        {
            let n = root.tree.node_mut(id);
            n.explicit = crate::core::Size::new(120.0, 40.0);
            n.actual = crate::core::Size::new(120.0, 40.0);
            n.background_color = Some(Color::from_rgb(255, 0, 0));
            n.text = "Flex".to_string();
            n.color = Color::from_rgb(0, 0, 0);
        }
        let target = CpuTarget::new(120, 40);
        let rgba = paint_cpu_rgba(&root.tree, id, &target);
        assert_eq!(rgba.len(), 120 * 40 * 4);
        // Top-left background is red.
        assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
        // 2 倍绘制倍率：帧缓冲为布局尺寸的 2 倍，文字仍落在画面内。
        let rgba2 = paint_cpu_rgba(&root.tree, id, &CpuTarget::new(120, 40).with_scale(2));
        assert_eq!(rgba2.len(), 240 * 80 * 4);
        assert_eq!(&rgba2[0..4], &[255, 0, 0, 255]);
        let dark2 = rgba2.chunks_exact(4).filter(|p| p[0] < 80 && p[1] < 80 && p[2] < 80).count();
        assert!(dark2 > 20, "expected scaled text pixels, got {dark2}");
        // Some dark glyph pixels must exist inside the text area.
        let dark = rgba.chunks_exact(4).filter(|p| p[0] < 80 && p[1] < 80 && p[2] < 80).count();
        assert!(dark > 5, "expected text pixels, got {dark}");
    }

    #[test]
    fn vertical_gradient_runs_top_to_bottom() {
        use crate::core::NodeId;
        let mut tree = Tree::new();
        let id: NodeId = tree.add_node("mx.core.UIComponent");
        {
            let n = tree.node_mut(id);
            n.actual = crate::core::Size::new(20.0, 20.0);
            n.visible = true;
            n.corner_radius = 0.0;
        }
        // 直接构造一个渐变按钮节点，检查顶部/底部像素颜色方向。
        {
            let n = tree.node_mut(id);
            n.class_name = "mx.controls.Button";
        }
        let target = CpuTarget::new(20, 20);
        let rgba = paint_cpu_rgba(&tree, id, &target);
        // 默认按钮顶部比底部亮（Halo 渐变）。
        let top = &rgba[(2 * 20 + 10) * 4..(2 * 20 + 10) * 4 + 3];
        let bottom = &rgba[(17 * 20 + 10) * 4..(17 * 20 + 10) * 4 + 3];
        assert!(top[0] > bottom[0] + 15, "top {:?} bottom {:?}", top, bottom);
    }

    #[test]
    fn dirty_region_matches_full_repaint() {
        for scale in [1, 2] {
            let mut root = UiRoot::new(120.0, 60.0);
            let id = root.mount(None, None);
            let child = root.mount(None, Some(id));
            {
                let n = root.tree.node_mut(id);
                n.explicit = crate::core::Size::new(120.0, 60.0);
                n.actual = crate::core::Size::new(120.0, 60.0);
                n.background_color = Some(Color::from_rgb(255, 255, 255));
                let n = root.tree.node_mut(child);
                n.explicit = crate::core::Size::new(80.0, 30.0);
                n.actual = crate::core::Size::new(80.0, 30.0);
                n.pos = (10.0, 10.0);
                n.background_color = Some(Color::from_rgb(255, 255, 255));
                n.text = "old".to_string();
                n.color = Color::from_rgb(0, 0, 0);
            }
            let target = CpuTarget::new(120, 60).with_scale(scale);
            let mut painter = CpuPainter::new(120, 60, scale, 0xFFFF_FFFF);
            painter.paint_full(&root.tree, id);
            root.tree.node_mut(child).text = "new text".to_string();
            painter.paint_region(&root.tree, id, crate::core::Rect::new(10.0, 10.0, 80.0, 30.0));
            let expected = paint_cpu_rgba(&root.tree, id, &target);
            if painter.rgba() != expected.as_slice() {
                let index = painter.rgba().iter().zip(expected.iter())
                    .position(|(a, b)| a != b).unwrap();
                panic!("scale {scale}: first difference at byte {index}: actual={} expected={}",
                    painter.rgba()[index], expected[index]);
            }
        }
    }
}

#[cfg(test)]
mod simsun_raster_tests {
    use super::*;
    use crate::core::{Color, UiRoot};

    const SONGTI_SWF: &[u8] = include_bytes!("../../../../assets/fonts/宋体.swf");
    const FANGSONG_SWF: &[u8] = include_bytes!("../../../../assets/fonts/华文仿宋.swf");

    fn paint_text(text: &str) -> Vec<u8> {
        let mut root = UiRoot::new(400.0, 60.0);
        let id = root.mount(None, None);
        {
            let n = root.tree.node_mut(id);
            n.explicit = crate::core::Size::new(400.0, 60.0);
            n.actual = crate::core::Size::new(400.0, 60.0);
            n.background_color = Some(Color::from_rgb(255, 255, 255));
            n.text = text.to_string();
            n.color = Color::from_rgb(0, 0, 0);
        }
        paint_cpu_rgba(&root.tree, id, &CpuTarget::new(400, 60))
    }

    #[test]
    fn fangsong_text_rasterizes_for_comparison() {
        let _ = rustflash_render::fonts::register_font_swf("华文仿宋", FANGSONG_SWF);
        for ch in "中文测试".chars() {
            let rgba = paint_text(&ch.to_string());
            let dark = rgba.chunks_exact(4).filter(|p| p[0] < 128 && p[1] < 128 && p[2] < 128).count();
            eprintln!("华文仿宋 char {ch} dark(<128) = {dark}");
        }
    }

    #[test]
    fn slash_renders_continuously() {
        let _ = rustflash_render::fonts::register_font_swf("宋体", SONGTI_SWF);
        // 14px（五号）'/'：宋体斜画仅约 0.4px 宽，max 滤波合成后
        // 每行都应有深色像素，不得出现断裂行。
        let mut root = UiRoot::new(60.0, 40.0);
        let id = root.mount(None, None);
        {
            let n = root.tree.node_mut(id);
            n.explicit = crate::core::Size::new(60.0, 40.0);
            n.actual = crate::core::Size::new(60.0, 40.0);
            n.background_color = Some(Color::from_rgb(255, 255, 255));
            n.text = "/".to_string();
            n.color = Color::from_rgb(0, 0, 0);
            n.style_overrides.insert("fontSize".to_string(), crate::core::StyleValue::Number(14.0));
        }
        let rgba = paint_cpu_rgba(&root.tree, id, &CpuTarget::new(60, 40));
        let dark_rows: Vec<usize> = (0..40)
            .filter(|&y| (0..30).any(|x| rgba[(y * 60 + x) * 4] < 128))
            .collect();
        assert!(dark_rows.len() >= 10, "斜画深色行太少: {:?}", dark_rows);
        // 首末深色行之间不得有空行（否则斜画中间断裂）。
        let gaps = dark_rows.windows(2).filter(|w| w[1] - w[0] > 1).count();
        assert_eq!(gaps, 0, "斜画中间断裂 {gaps} 处，深色行: {:?}", dark_rows);
    }

    #[test]
    fn cjk_not_lighter_than_latin() {
        let _ = rustflash_render::fonts::register_font_swf("宋体", SONGTI_SWF);
        let ink_of = |ch: &str| -> u64 {
            paint_text(ch)
                .chunks_exact(4)
                .map(|p| if p[0] < 250 { (255 - p[0]) as u64 } else { 0 })
                .sum()
        };
        let latin = ink_of("A");
        let cjk1 = ink_of("中");
        let cjk2 = ink_of("文");
        eprintln!("ink: A={latin} 中={cjk1} 文={cjk2}");
        // 回退字体（宋体）小字号下曾明显偏浅；现应与内置西文字体相当。
        assert!(cjk1 * 10 >= latin * 7, "中 墨量过轻: {cjk1} vs A {latin}");
        assert!(cjk2 * 10 >= latin * 7, "文 墨量过轻: {cjk2} vs A {latin}");
    }

    #[test]
    fn simsun_text_rasterizes_without_flooding() {
        let _ = rustflash_render::fonts::register_font_swf("宋体", SONGTI_SWF);
        // 逐字排查：单个字形不应把整屏涂黑。
        for ch in "中文测试Hello123，。".chars() {
            let rgba = paint_text(&ch.to_string());
            let dark = rgba.chunks_exact(4).filter(|p| p[0] < 128 && p[1] < 128 && p[2] < 128).count();
            eprintln!("char {ch} U+{:04X} dark(<128) pixels = {dark}", ch as u32);
            assert!(dark < 3000, "字 {ch} 深色像素过多: {dark}");
        }
        let rgba = paint_text("中文测试Hello 123");
        // 12px 小字号经抗锯齿后多为灰色，用 <128 阈值统计深色像素。
        let dark = rgba.chunks_exact(4).filter(|p| p[0] < 128 && p[1] < 128 && p[2] < 128).count();
        let white = rgba.chunks_exact(4).filter(|p| p[0] > 250 && p[1] > 250 && p[2] > 250).count();
        eprintln!("mixed dark={dark} white={white}");
        assert!(white > 15000, "背景应保持白色，实际白像素 {white}");
        assert!(dark > 100 && dark < 5000, "文字像素异常: {dark}");
    }
}
