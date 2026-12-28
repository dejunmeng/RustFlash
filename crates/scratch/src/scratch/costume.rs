//! `ScratchCostume.as` 的 Rust 移植（图像、旋转中心、SVG 原始数据与 JSON 字段）。

use crate::flash::{BitmapData, Rectangle};
use crate::json::Json;
use crate::svgutils::{SvgDisplayRender, SvgElement, SvgScene, SVGImporter};
use crate::utils::bitmap_codec;

#[derive(Clone, Debug, Default)]
pub struct ScratchCostume {
    pub costume_name: String,
    pub bitmap: Option<BitmapData>,
    pub rotation_center_x: f64,
    pub rotation_center_y: f64,
    pub base_layer_bitmap: Option<BitmapData>,
    pub base_layer_id: i32,
    pub base_layer_md5: Option<String>,
    pub base_layer_data: Option<Vec<u8>>,
    /// 解析后的 SVG 根（原版 `svgRoot:SVGElement`）。
    pub svg_root: Option<SvgElement>,
    pub svg_width: f64,
    pub svg_height: f64,
    pub old_composite: Option<BitmapData>,
    pub text_layer_bitmap: Option<BitmapData>,
    pub text_layer_id: i32,
    pub text_layer_md5: Option<String>,
    pub text_layer_data: Option<Vec<u8>>,
    pub text: Option<String>,
    pub text_rect: Option<[f64; 4]>,
    pub text_color: Option<i32>,
    pub font_name: Option<String>,
    pub font_size: Option<f64>,
}

impl ScratchCostume {
    /// 位图造型构造：若 `rotation_center` 为 99999 则取位图中心。
    pub fn new_bitmap(name: &str, bitmap: BitmapData, cx: f64, cy: f64) -> Self {
        let (rcx, rcy) = if cx == 99999.0 || cy == 99999.0 {
            (
                if cx == 99999.0 { bitmap.width as f64 / 2.0 } else { cx },
                if cy == 99999.0 { bitmap.height as f64 / 2.0 } else { cy },
            )
        } else {
            (cx, cy)
        };
        Self {
            costume_name: name.to_string(),
            bitmap: Some(bitmap.clone()),
            rotation_center_x: rcx,
            rotation_center_y: rcy,
            base_layer_bitmap: Some(bitmap),
            base_layer_id: -1,
            base_layer_md5: None,
            base_layer_data: None,
            svg_root: None,
            svg_width: 0.0,
            svg_height: 0.0,
            old_composite: None,
            text_layer_bitmap: None,
            text_layer_id: -1,
            text_layer_md5: None,
            text_layer_data: None,
            text: None,
            text_rect: None,
            text_color: None,
            font_name: None,
            font_size: None,
        }
    }

    /// 对应 `new ScratchCostume(name, ByteArray, cx, cy)`（SVG 构造）。
    /// `cx/cy` 传 99999 时按 `computeCenter` 计算旋转中心。
    pub fn new_svg(name: &str, data: &[u8], cx: f64, cy: f64) -> Self {
        let mut c = Self::empty(name);
        c.rotation_center_x = cx;
        c.rotation_center_y = cy;
        if cx == 99999.0 || cy == 99999.0 {
            c.set_svg_data(data, true);
        } else {
            c.set_svg_data(data, false);
        }
        c
    }

    /// 空造型（`new ScratchCostume(name, null)`）。
    pub fn empty(name: &str) -> Self {
        Self {
            costume_name: name.to_string(),
            rotation_center_x: 0.0,
            rotation_center_y: 0.0,
            base_layer_id: -1,
            text_layer_id: -1,
            ..Self::default()
        }
    }

    /// 对应 `setSVGData(data, computeCenter)`：清空旧造型、导入 SVG 树、
    /// 计算 `svgWidth/svgHeight`（及可选的旋转中心），并同步加载内嵌图片。
    ///
    /// 原版 `setSVGData` 的 `app`/`fromEditor` 参数用于 UI 刷新，本 crate 无 UI 省略。
    pub fn set_svg_data(&mut self, data: &[u8], compute_center: bool) {
        self.clear_old_costume();
        self.base_layer_data = Some(data.to_vec());
        let text = String::from_utf8_lossy(bitmap_codec::strip_bom(data)).to_string();
        self.import_svg_text(&text, compute_center);
    }

    fn import_svg_text(&mut self, text: &str, compute_center: bool) {
        let mut importer = SVGImporter::from_str(text);
        // 原版先 setSVGRoot（使用未加载图片的占位尺寸）再 loadAllImages 刷新 svgSprite；
        // 尺寸/旋转中心保持 setSVGRoot 阶段结果。
        self.set_svg_root(importer.root.as_ref(), compute_center);
        importer.load_all_images();
        if let Some(root) = importer.root {
            self.svg_root = Some(root);
        }
        self.rasterize_svg_bitmap();
    }

    /// 把 SVG 场景软光栅化为 ARGB 位图，供现有精灵渲染/命中测试复用。
    fn rasterize_svg_bitmap(&mut self) {
        let Some(root) = self.svg_root.as_ref() else {
            return;
        };
        let scene = SvgDisplayRender::new().render_as_sprite(root, false);
        if scene.items.is_empty() {
            self.bitmap = None;
            return;
        }
        let w = self.svg_width.ceil().max(1.0);
        let h = self.svg_height.ceil().max(1.0);
        if !w.is_finite() || !h.is_finite() || w > 4096.0 || h > 4096.0 {
            self.bitmap = None;
            return;
        }
        self.bitmap = Some(crate::svgutils::rasterize_scene(&scene, w as u32, h as u32));
    }

    /// 对应 `setSVGRoot(root, computeCenter)`：
    /// 优先使用 `viewBox`，其次 `width/height`，最后退回渲染包围盒。
    pub fn set_svg_root(&mut self, root: Option<&SvgElement>, compute_center: bool) {
        self.svg_root = root.cloned();
        let Some(root) = root else {
            self.svg_width = 0.0;
            self.svg_height = 0.0;
            if compute_center {
                self.rotation_center_x = 0.0;
                self.rotation_center_y = 0.0;
            }
            return;
        };
        let mut render = SvgDisplayRender::new();
        let scene = render.render_as_sprite(root, false);
        let mut rect: Option<Rectangle> = None;
        let view_box = root.get_string("viewBox", "");
        let parts: Vec<&str> = view_box.split(' ').collect();
        if parts.len() == 4 {
            rect = Some(Rectangle::new(
                crate::value::string_to_number(parts[0]),
                crate::value::string_to_number(parts[1]),
                crate::value::string_to_number(parts[2]),
                crate::value::string_to_number(parts[3]),
            ));
        }
        if rect.is_none() {
            let w = root.get_number("width", -1.0);
            let h = root.get_number("height", -1.0);
            if w >= 0.0 && h >= 0.0 {
                rect = Some(Rectangle::new(0.0, 0.0, w, h));
            }
        }
        let rect = rect.unwrap_or_else(|| bounds_from_scene(&scene));
        self.svg_width = rect.x + rect.width;
        self.svg_height = rect.y + rect.height;
        if compute_center {
            self.rotation_center_x = rect.x + rect.width / 2.0;
            self.rotation_center_y = rect.y + rect.height / 2.0;
        }
    }

    /// 对应 `displayObj().getBounds(displayObj)` 的扁平场景版本。
    pub fn display_scene(&self) -> Option<SvgScene> {
        let root = self.svg_root.as_ref()?;
        let mut render = SvgDisplayRender::new();
        Some(render.render_as_sprite(root, false))
    }

    fn clear_old_costume(&mut self) {
        self.bitmap = None;
        self.base_layer_bitmap = None;
        self.base_layer_md5 = None;
        self.base_layer_id = -1;
        self.base_layer_data = None;
        self.svg_root = None;
        self.svg_width = 0.0;
        self.svg_height = 0.0;
        self.old_composite = None;
        self.text_layer_bitmap = None;
        self.text_layer_id = -1;
        self.text_layer_md5 = None;
        self.text_layer_data = None;
        self.text = None;
        self.text_rect = None;
    }

    pub fn is_bitmap(&self) -> bool {
        self.base_layer_bitmap.is_some()
    }

    pub fn is_svg(&self) -> bool {
        self.svg_root.is_some()
    }

    pub fn width(&self) -> f64 {
        if self.svg_root.is_some() {
            self.svg_width
        } else {
            self.bitmap.as_ref().map(|b| b.width as f64).unwrap_or(0.0)
        }
    }

    pub fn height(&self) -> f64 {
        if self.svg_root.is_some() {
            self.svg_height
        } else {
            self.bitmap.as_ref().map(|b| b.height as f64).unwrap_or(0.0)
        }
    }

    /// 对应 `ScratchCostume.thumbnail(w, h, isStage)`：生成 w×h 缩略图。
    /// 原版用 BitmapData.draw 与 Matrix 缩放居中；这里对位图做最近邻采样近似
    /// （SVG 造型未光栅化，返回透明底缩略图）。
    pub fn thumbnail(&self, w: u32, h: u32, is_stage: bool) -> BitmapData {
        let fill = 0x00FF_FFFFu32;
        let mut out = BitmapData::new(w, h);
        out.pixels = vec![fill; (w * h) as usize];
        let (bw, bh) = if is_stage {
            (480.0f64, 360.0f64)
        } else {
            let bw = self.width();
            let bh = self.height();
            if bw <= 0.0 || bh <= 0.0 {
                return out;
            }
            (bw, bh)
        };
        let Some(src) = self.bitmap.as_ref() else {
            return out;
        };
        if src.width == 0 || src.height == 0 {
            return out;
        }
        let scale = 1.0f64.min(w as f64 / bw).min(h as f64 / bh);
        let cx = bw / 2.0;
        let cy = bh / 2.0;
        let tx = w as f64 / 2.0 - scale * cx;
        let ty = h as f64 / 2.0 - scale * cy;
        for oy in 0..h {
            for ox in 0..w {
                // 逆变换到源位图坐标
                let sx = ((ox as f64 - tx) / scale).floor();
                let sy = ((oy as f64 - ty) / scale).floor();
                if sx < 0.0 || sy < 0.0 {
                    continue;
                }
                let sx = sx as u32;
                let sy = sy as u32;
                if sx >= src.width || sy >= src.height {
                    continue;
                }
                // 舞台缩略图源就是舞台尺寸 480x360，直接映射；
                // 非舞台源位图按自身尺寸映射到边界框。
                let src_x = if is_stage {
                    sx
                } else {
                    (sx as f64 * src.width as f64 / bw).floor() as u32
                };
                let src_y = if is_stage {
                    sy
                } else {
                    (sy as f64 * src.height as f64 / bh).floor() as u32
                };
                if src_x < src.width && src_y < src.height {
                    out.pixels[(oy * w + ox) as usize] =
                        src.pixels[(src_y * src.width + src_x) as usize];
                }
            }
        }
        out
    }

    pub fn duplicate(&self) -> Self {
        self.clone()
    }

    pub fn write_json(&self) -> Json {
        let mut o = Json::object();
        o.set("costumeName", Json::String(self.costume_name.clone()));
        o.set("baseLayerID", Json::Number(self.base_layer_id as f64));
        o.set(
            "baseLayerMD5",
            self.base_layer_md5
                .clone()
                .map(Json::String)
                .unwrap_or(Json::Null),
        );
        o.set("rotationCenterX", Json::Number(self.rotation_center_x));
        o.set("rotationCenterY", Json::Number(self.rotation_center_y));
        if let Some(text) = &self.text {
            o.set("text", Json::String(text.clone()));
            if let Some(r) = &self.text_rect {
                o.set(
                    "textRect",
                    Json::Array(r.iter().map(|v| Json::Number(*v)).collect()),
                );
            }
            if let Some(c) = self.text_color {
                o.set("textColor", Json::Number(c as f64));
            }
            if let Some(f) = &self.font_name {
                o.set("fontName", Json::String(f.clone()));
            }
            if let Some(s) = self.font_size {
                o.set("fontSize", Json::Number(s));
            }
            o.set("textLayerID", Json::Number(self.text_layer_id as f64));
            o.set(
                "textLayerMD5",
                self.text_layer_md5
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            );
        }
        o
    }

    pub fn read_json(&mut self, j: &Json) {
        self.costume_name = j.get_str("costumeName").unwrap_or_default();
        self.base_layer_id = j
            .get_f64("baseLayerID")
            .or_else(|| j.get_f64("imageID"))
            .map(|v| v as i32)
            .unwrap_or(-1);
        self.base_layer_md5 = j.get_str("baseLayerMD5");
        self.rotation_center_x = j.get_f64("rotationCenterX").unwrap_or(0.0);
        self.rotation_center_y = j.get_f64("rotationCenterY").unwrap_or(0.0);
        self.text = j.get_str("text");
        if self.text.is_some() {
            if let Some(arr) = j.get_array("textRect") {
                if arr.len() >= 4 {
                    self.text_rect = Some([
                        arr[0].as_f64().unwrap_or(0.0),
                        arr[1].as_f64().unwrap_or(0.0),
                        arr[2].as_f64().unwrap_or(0.0),
                        arr[3].as_f64().unwrap_or(0.0),
                    ]);
                }
            }
            self.text_color = j.get_f64("textColor").map(|v| v as i32);
            self.font_name = j.get_str("fontName");
            self.font_size = j.get_f64("fontSize");
            self.text_layer_id = j.get_f64("textLayerID").map(|v| v as i32).unwrap_or(-1);
            self.text_layer_md5 = j.get_str("textLayerMD5");
        }
    }

    /// 对应 `prepareToSave`：确保 baseLayerData/baseLayerMD5/textLayerData/textLayerMD5 已生成。
    pub fn prepare_to_save(&mut self) {
        if self.text_layer_bitmap.is_some() && self.text_layer_data.is_none() {
            if let Some(bmp) = &self.text_layer_bitmap {
                self.text_layer_data = Some(crate::utils::png::encode_png(bmp));
            }
            if self.text_layer_md5.is_none() {
                if let Some(data) = &self.text_layer_data {
                    self.text_layer_md5 = Some(format!(
                        "{}{}",
                        crate::utils::md5::hash_binary(data),
                        bitmap_codec::file_extension(data)
                    ));
                }
            }
        }
        if self.base_layer_data.is_none() {
            if let Some(bmp) = self.base_layer_bitmap.as_ref().or(self.bitmap.as_ref()) {
                let data = crate::utils::png::encode_png(bmp);
                self.base_layer_data = Some(data);
            }
        }
        if self.base_layer_md5.is_none() {
            if let Some(data) = &self.base_layer_data {
                self.base_layer_md5 = Some(format!(
                    "{}{}",
                    crate::utils::md5::hash_binary(data),
                    bitmap_codec::file_extension(data)
                ));
            }
        }
    }

    /// 在 `ProjectIO.installImagesAndSounds` 之后调用：把 `baseLayerData` 解析为
    /// 位图或 SVG 文本，并更新 composite 位图。
    pub fn decode_base_layer(&mut self) {
        let Some(data) = self.base_layer_data.clone() else {
            return;
        };
        if bitmap_codec::is_svg_data(&data) {
            let text = String::from_utf8_lossy(bitmap_codec::strip_bom(&data)).to_string();
            self.import_svg_text(&text, false);
            self.base_layer_bitmap = None;
        } else if let Ok(decoded) = bitmap_codec::decode_image(&data) {
            match decoded {
                bitmap_codec::DecodedImage::Bitmap(bmp) => {
                    self.base_layer_bitmap = Some(bmp.clone());
                    self.bitmap = Some(bmp);
                    self.svg_root = None;
                }
                bitmap_codec::DecodedImage::Svg(text) => {
                    self.import_svg_text(&text, false);
                    self.base_layer_bitmap = None;
                }
            }
        }
        if let Some(tdata) = self.text_layer_data.clone() {
            if let Ok(bitmap_codec::DecodedImage::Bitmap(bmp)) = bitmap_codec::decode_image(&tdata) {
                self.text_layer_bitmap = Some(bmp);
            }
        }
    }

    /// `ScratchCostume.emptySVG`: Scratch 默认空 SVG。
    pub fn empty_svg() -> Vec<u8> {
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"480\" height=\"360\" viewBox=\"0 0 480 360\"></svg>".to_vec()
    }

    /// `ScratchCostume.fileExtension`。
    pub fn file_extension(data: &[u8]) -> &'static str {
        bitmap_codec::file_extension(data)
    }
}

fn bounds_from_scene(scene: &SvgScene) -> Rectangle {
    scene.bounds
}

/// 从 SVG 文本提取宽高与 viewBox 原点；解析失败回退 480x360 / 0,0。
pub fn parse_svg_size(svg: &str) -> (f64, f64, f64, f64) {
    let head = &svg[..svg.len().min(4096)];
    let open_tag = match head.find("<svg") {
        Some(i) => {
            let rest = &head[i..];
            match rest.find('>') {
                Some(e) => &rest[..=e],
                None => rest,
            }
        }
        None => "",
    };
    let vx: Vec<f64> = attr(open_tag, "viewBox")
        .map(|s| {
            s.split(|c: char| c.is_whitespace() || c == ',')
                .filter_map(|p| p.parse::<f64>().ok())
                .collect()
        })
        .unwrap_or_default();
    if vx.len() == 4 {
        return (vx[2], vx[3], vx[0], vx[1]);
    }
    let w = attr(open_tag, "width").and_then(parse_len).unwrap_or(480.0);
    let h = attr(open_tag, "height").and_then(parse_len).unwrap_or(360.0);
    (w, h, 0.0, 0.0)
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut search = tag;
    loop {
        let idx = search.find(name)?;
        // 确保是属性名边界
        let after = &search[idx + name.len()..];
        let before_ok = idx == 0
            || !search[..idx]
                .chars()
                .next_back()
                .map(|c| c.is_alphanumeric() || c == '-' || c == '_')
                .unwrap_or(false);
        if before_ok {
            let trimmed = after.trim_start();
            if let Some(rest) = trimmed.strip_prefix('=') {
                let rest = rest.trim_start();
                if let Some(q) = rest.chars().next() {
                    if q == '"' || q == '\'' {
                        let body = &rest[1..];
                        if let Some(end) = body.find(q) {
                            return Some(&body[..end]);
                        }
                    }
                }
            }
        }
        if idx + 1 >= search.len() {
            return None;
        }
        search = &search[idx + 1..];
    }
}

fn parse_len(s: &str) -> Option<f64> {
    let t = s.trim().trim_end_matches("px");
    t.parse::<f64>().ok()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_svg_data_viewbox_center_and_size() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="10 20 100 50">
            <rect x="10" y="20" width="100" height="50" fill="#FF0000"/>
        </svg>"##;
        let mut c = ScratchCostume::empty("cost1");
        c.set_svg_data(svg, true);
        // 原版 svgWidth = viewBox.x + viewBox.width, svgHeight = viewBox.y + viewBox.height
        assert_eq!(c.width(), 110.0);
        assert_eq!(c.height(), 70.0);
        // viewBox 优先于 width/height
        assert_eq!(c.rotation_center_x, 60.0);
        assert_eq!(c.rotation_center_y, 45.0);
        assert_eq!(c.base_layer_data.as_deref(), Some(&svg[..]));
        let root = c.svg_root.as_ref().expect("svgRoot");
        assert_eq!(root.tag, "svg");
        assert_eq!(root.sub_elements.len(), 1);
        // importer 保留原始 tag（rect），但已生成 path 命令供渲染
        assert_eq!(root.sub_elements[0].tag, "rect");
        assert_eq!(root.sub_elements[0].path.len(), 5);
        // display_scene 输出扁平绘制项
        let scene = c.display_scene().unwrap();
        assert_eq!(scene.items.len(), 1);
        assert!((scene.bounds.x - 10.0).abs() < 1e-6);
        assert!((scene.bounds.width - 100.0).abs() < 1e-6);
        // compute_center=false 不覆盖既有旋转中心
        let mut c2 = ScratchCostume::empty("cost2");
        c2.rotation_center_x = 7.0;
        c2.rotation_center_y = 8.0;
        c2.set_svg_data(svg, false);
        assert_eq!(c2.rotation_center_x, 7.0);
        assert_eq!(c2.rotation_center_y, 8.0);
        assert_eq!(c2.width(), 110.0);
    }

    #[test]
    fn set_svg_root_falls_back_to_width_height_then_bounds() {
        // 无 viewBox：使用 width/height 属性（100px 经 convertUnits 为数值 100）
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100px" height="40">
            <rect x="5" y="6" width="10" height="10"/>
        </svg>"#;
        let c = ScratchCostume::new_svg("c", svg, 99999.0, 99999.0);
        assert_eq!(c.svg_width, 100.0);
        assert_eq!(c.svg_height, 40.0);
        assert_eq!(c.rotation_center_x, 50.0);
        assert_eq!(c.rotation_center_y, 20.0);

        // 无 viewBox 且无 width/height：使用渲染包围盒
        let svg2 = br#"<svg xmlns="http://www.w3.org/2000/svg">
            <rect x="10" y="20" width="30" height="40"/>
        </svg>"#;
        let mut c2 = ScratchCostume::empty("c2");
        c2.set_svg_data(svg2, true);
        // 原版：svgWidth = bounds.x + bounds.width; svgHeight = bounds.y + bounds.height
        assert_eq!(c2.svg_width, 40.0);
        assert_eq!(c2.svg_height, 60.0);
        assert_eq!(c2.rotation_center_x, 25.0);
        assert_eq!(c2.rotation_center_y, 40.0);
    }

    #[test]
    fn svg_data_loads_inline_images_and_decode_base_layer_keeps_center() {
        let png = crate::utils::png::encode_png(&BitmapData::from_pixels(
            2,
            2,
            vec![0xFFFF0000; 4],
        ));
        let href = format!(
            "data:image/png;base64,{}",
            crate::utils::base64::encode(&png)
        );
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 20 20"><image x="1" y="2" width="2" height="2" xlink:href="{}"/></svg>"#,
            href
        );
        let mut c = ScratchCostume::empty("imgcost");
        c.set_svg_data(svg.as_bytes(), true);
        let root = c.svg_root.as_ref().unwrap();
        assert_eq!(root.sub_elements.len(), 1);
        assert_eq!(root.sub_elements[0].tag, "image");
        assert!(root.sub_elements[0].bitmap.is_some());
        // decode_base_layer 路径（来自 .sb2 的 baseLayerData）
        let mut c2 = ScratchCostume::empty("fromzip");
        c2.base_layer_data = Some(svg.as_bytes().to_vec());
        c2.rotation_center_x = 12.5;
        c2.rotation_center_y = 13.5;
        c2.decode_base_layer();
        assert_eq!(c2.svg_width, 20.0);
        assert_eq!(c2.svg_height, 20.0);
        assert_eq!(c2.rotation_center_x, 12.5);
        assert_eq!(c2.rotation_center_y, 13.5);
        assert!(c2.svg_root.as_ref().unwrap().sub_elements[0].bitmap.is_some());
        assert_eq!(c2.base_layer_data.as_deref(), Some(svg.as_bytes()));
    }

    #[test]
    fn cat_svg_costume_is_rasterized() {
        let sprite = crate::scratch::ScratchObj::new_sprite("Sprite1");
        sprite.borrow_mut().set_cat_costumes();
        let sb = sprite.borrow();
        let c = &sb.costumes[0];
        assert_eq!((c.width(), c.height()), (95.0, 111.0));
        let bmp = c.bitmap.as_ref().expect("cat bitmap rasterized");
        assert_eq!((bmp.width, bmp.height), (95, 111));
        let opaque = bmp.pixels.iter().filter(|p| (**p >> 24) > 0).count();
        assert!(opaque > 3000, "cat silhouette should cover a meaningful area, got {opaque}");
        let orange = bmp
            .pixels
            .iter()
            .filter(|p| {
                let r = (**p >> 16) & 0xFF;
                let g = (**p >> 8) & 0xFF;
                let b = **p & 0xFF;
                r > 220 && (130..=190).contains(&g) && b < 90
            })
            .count();
        assert!(orange > 1000, "cat should have orange fur pixels, got {orange}");
    }
}
