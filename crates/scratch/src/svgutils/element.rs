//! `SVGElement.as` 的 Rust 移植（SVG 树节点、属性与颜色解析）。
//!
//! 兼容行为：
//! - `attributes` 的假值（空字符串、数字0、false、NaN）会让 `getAttribute`
//!   返回默认值（原版 `return _loc_3 ? _loc_3 : param2`）；
//! - `clone()` 与原版一样不复制 `sub_elements`；
//! - `#RGB` 缩写按原版 `char0+char0+char1+char1+char2+char2` 展开
//!   （如 `#F70` -> `#FF7700`）；
//! - `getColorValue` 对未知/none/空返回 `0x808080`。

use crate::flash::{BitmapData, Matrix, Point};
use crate::svgutils::{PathCmd, SVGExport, SVGImportPath};
use crate::value::{number_to_string, string_to_number};
use std::cell::Cell;
use std::collections::HashMap;
use std::thread_local;

#[derive(Clone, Debug)]
pub enum SvgValue {
    String(String),
    Number(f64),
    Bool(bool),
    Points(Vec<(f64, f64)>),
    /// 已解析的 `url(#id)` 引用（渐变元素等）。
    Element(Box<SvgElement>),
}

impl PartialEq for SvgValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (SvgValue::String(a), SvgValue::String(b)) => a == b,
            (SvgValue::Number(a), SvgValue::Number(b)) => a == b,
            (SvgValue::Bool(a), SvgValue::Bool(b)) => a == b,
            (SvgValue::Points(a), SvgValue::Points(b)) => a == b,
            (SvgValue::Element(a), SvgValue::Element(b)) => {
                a.id == b.id && a.tag == b.tag && a.attributes == b.attributes
            }
            _ => false,
        }
    }
}

impl SvgValue {
    /// AS3 真值测试（`_loc ? _loc : default` 中的条件）。
    pub fn is_truthy(&self) -> bool {
        match self {
            SvgValue::String(s) => !s.is_empty(),
            SvgValue::Number(n) => *n != 0.0 && !n.is_nan(),
            SvgValue::Bool(b) => *b,
            SvgValue::Points(_) => true,
            SvgValue::Element(_) => true,
        }
    }

    /// 宽松数值转换（AS3 `Number(value)` 近似）。
    pub fn to_number(&self) -> f64 {
        match self {
            SvgValue::String(s) => string_to_number(s),
            SvgValue::Number(n) => *n,
            SvgValue::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            SvgValue::Points(p) => {
                if p.len() == 1 {
                    p[0].0
                } else if p.is_empty() {
                    0.0
                } else {
                    f64::NAN
                }
            }
            SvgValue::Element(_) => f64::NAN,
        }
    }

    pub fn to_attr_string(&self) -> String {
        match self {
            SvgValue::String(s) => s.clone(),
            SvgValue::Number(n) => number_to_string(*n),
            SvgValue::Bool(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            SvgValue::Points(pts) => pts
                .iter()
                .map(|(x, y)| format!("{},{}", number_to_string(*x), number_to_string(*y)))
                .collect::<Vec<_>>()
                .join(" "),
            SvgValue::Element(e) => format!("[object SVGElement {}]", e.tag),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            SvgValue::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            SvgValue::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_element(&self) -> Option<&SvgElement> {
        match self {
            SvgValue::Element(e) => Some(e),
            _ => None,
        }
    }
}

impl From<&str> for SvgValue {
    fn from(s: &str) -> Self {
        SvgValue::String(s.to_string())
    }
}
impl From<String> for SvgValue {
    fn from(s: String) -> Self {
        SvgValue::String(s)
    }
}
impl From<f64> for SvgValue {
    fn from(n: f64) -> Self {
        SvgValue::Number(n)
    }
}
impl From<i32> for SvgValue {
    fn from(n: i32) -> Self {
        SvgValue::Number(n as f64)
    }
}
impl From<bool> for SvgValue {
    fn from(b: bool) -> Self {
        SvgValue::Bool(b)
    }
}
impl From<Vec<(f64, f64)>> for SvgValue {
    fn from(p: Vec<(f64, f64)>) -> Self {
        SvgValue::Points(p)
    }
}

#[derive(Clone, Debug)]
pub struct ShapeProperties {
    pub fill_color: u32,
    pub fill_alpha: f64,
    pub stroke_color: u32,
    pub stroke_alpha: f64,
    pub stroke_width: f64,
}

impl Default for ShapeProperties {
    fn default() -> Self {
        Self {
            fill_color: 0,
            fill_alpha: 1.0,
            stroke_color: 16777215,
            stroke_alpha: 1.0,
            stroke_width: 1.0,
        }
    }
}

/// `SVGElement.renderImageOn` 的结果（原版直接改 `Bitmap` 显示对象属性）。
#[derive(Clone, Debug)]
pub struct SvgImageDraw {
    pub bitmap: BitmapData,
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub transform: Option<Matrix>,
}

/// `SVGElement.renderTextOn` 的文本属性（原版改 `TextField` 属性）。
#[derive(Clone, Debug)]
pub struct SvgTextDraw {
    pub text: String,
    pub font_family: String,
    pub font_size: f64,
    pub color: u32,
    pub bold: bool,
    pub italic: bool,
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub transform: Option<Matrix>,
    pub width: f64,
    pub height: f64,
}

thread_local! {
    static ELEMENT_ID_COUNTER: Cell<u64> = const { Cell::new(1) };
}

fn next_random_id() -> String {
    ELEMENT_ID_COUNTER.with(|c| {
        let n = c.get();
        c.set(n + 1);
        format!("ID{}", n)
    })
}

#[derive(Clone, Debug)]
pub struct SvgElement {
    pub tag: String,
    pub id: String,
    pub attributes: HashMap<String, SvgValue>,
    pub sub_elements: Vec<SvgElement>,
    pub bitmap: Option<BitmapData>,
    pub path: Vec<PathCmd>,
    pub text: String,
    pub transform: Option<Matrix>,
}

impl SvgElement {
    /// 对应 `new SVGElement(tag, id)`；`id` 为空时生成 `ID<n>`（原版 `ID` + Math.random()）。
    pub fn new(tag: impl Into<String>, id: impl Into<String>) -> Self {
        let id = id.into();
        let id = if id.is_empty() { next_random_id() } else { id };
        Self {
            tag: tag.into(),
            id,
            attributes: HashMap::new(),
            sub_elements: Vec::new(),
            bitmap: None,
            path: Vec::new(),
            text: String::new(),
            transform: None,
        }
    }

    /// 对应 `allElements`（前序遍历，包含自身）。
    pub fn all_elements(&self) -> Vec<&SvgElement> {
        let mut out = Vec::new();
        fn collect<'a>(e: &'a SvgElement, out: &mut Vec<&'a SvgElement>) {
            out.push(e);
            for c in &e.sub_elements {
                collect(c, out);
            }
        }
        collect(self, &mut out);
        out
    }

    /// 对应 `clone()`：按原版不复制 `sub_elements`（文档标注怪癖）。
    pub fn clone_element(&self) -> SvgElement {
        let mut attrs = HashMap::new();
        for (k, v) in &self.attributes {
            attrs.insert(k.clone(), v.clone());
        }
        SvgElement {
            tag: self.tag.clone(),
            id: self.id.clone(),
            attributes: attrs,
            sub_elements: Vec::new(),
            bitmap: self.bitmap.clone(),
            path: self.path.clone(),
            text: self.text.clone(),
            transform: self.transform.clone(),
        }
    }

    /// 供内部解析 `url(#gradient)` 使用：完整复制子树（原版属性保存引用）。
    pub fn deep_clone(&self) -> SvgElement {
        let mut c = self.clone_element();
        c.sub_elements = self.sub_elements.iter().map(|e| e.deep_clone()).collect();
        c
    }

    pub fn apply_shape_props(&mut self, props: &ShapeProperties, skip_stroke: bool) {
        let is_shape = self.tag == "path"
            || self.tag == "ellipse"
            || self.tag == "rect"
            || self.tag == "polylines"; // 原版拼写怪癖（不是 polyline）
        if is_shape {
            let fill = if props.fill_alpha > 0.0 {
                self.color_to_hex(props.fill_color)
            } else {
                "none".to_string()
            };
            self.set_attribute("fill", fill);
        }
        if (is_shape && !skip_stroke) || self.tag == "text" {
            if props.stroke_alpha > 0.0 {
                self.set_attribute("stroke", self.color_to_hex(props.stroke_color));
                self.set_attribute("stroke-width", props.stroke_width);
            } else {
                self.set_attribute("stroke", "none");
            }
        }
    }

    pub fn alpha(&self) -> f64 {
        let v = self.get_number("opacity", 1.0);
        if v >= 1.0 {
            1.0
        } else if v > 0.0 {
            v
        } else {
            0.0
        }
    }

    pub fn get_attribute(&self, name: &str) -> Option<&SvgValue> {
        self.attributes.get(name)
    }

    /// 对应 `getAttribute(name, defaultValue)`：假值属性返回默认值。
    pub fn get_attribute_or(&self, name: &str, default: SvgValue) -> SvgValue {
        match self.attributes.get(name) {
            Some(v) if v.is_truthy() => v.clone(),
            _ => default,
        }
    }

    pub fn get_string(&self, name: &str, default: &str) -> String {
        match self.attributes.get(name) {
            Some(v) if v.is_truthy() => v.to_attr_string(),
            _ => default.to_string(),
        }
    }

    pub fn get_number(&self, name: &str, default: f64) -> f64 {
        match self.attributes.get(name) {
            Some(v) if v.is_truthy() => v.to_number(),
            _ => default,
        }
    }

    pub fn set_attribute(&mut self, name: &str, value: impl Into<SvgValue>) {
        self.attributes.insert(name.to_string(), value.into());
    }

    pub fn delete_attribute(&mut self, name: &str) {
        self.attributes.remove(name);
    }

    pub fn delete_attributes(&mut self, names: &[&str]) {
        for n in names {
            self.attributes.remove(*n);
        }
    }

    /// 对应 `setAttribute(name, null)`：删除属性。
    pub fn set_attribute_nullable(&mut self, name: &str, value: Option<SvgValue>) {
        match value {
            Some(v) => {
                self.attributes.insert(name.to_string(), v);
            }
            None => {
                self.attributes.remove(name);
            }
        }
    }

    /// 提取数字列表（原版正则；这里支持省略前导0的 `.5`、e/E 指数与连写负号）。
    pub fn extract_numeric_args(&self, s: &str) -> Vec<f64> {
        let bytes = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'+' || b == b'-' || b.is_ascii_digit() || b == b'.' {
                let start = i;
                if b == b'+' || b == b'-' {
                    i += 1;
                }
                let mut digits = false;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    digits = true;
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == b'.' {
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        digits = true;
                        i += 1;
                    }
                }
                if !digits {
                    if start == i {
                        i += 1;
                    }
                    continue;
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let save = i;
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    let exp_start = i;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i == exp_start {
                        i = save;
                    }
                }
                let token = &s[start..i];
                if let Ok(v) = token.parse::<f64>() {
                    out.push(v);
                }
            } else {
                i += 1;
            }
        }
        out
    }

    pub fn convert_to_path(&mut self) {
        let mut gen = SVGImportPath::new();
        gen.generate_path_cmds(self);
        self.delete_attributes(&["cx", "cy", "rx", "ry", "r"]);
        self.delete_attributes(&["x", "y", "width", "height"]);
        self.delete_attributes(&["x1", "y1", "x2", "y2"]);
        self.save_points_from_path();
        let d = SVGExport::path_cmds(&self.path);
        self.set_attribute("d", d);
        self.tag = "path".to_string();
    }

    pub fn save_points_from_path(&mut self) {
        if matches!(self.attributes.get("points"), Some(SvgValue::Points(_))) {
            return;
        }
        if self.tag != "path" || self.path.is_empty() {
            return;
        }
        let mut pts = Vec::with_capacity(self.path.len());
        for c in &self.path {
            let (x, y) = c.saved_point();
            pts.push((x, y));
        }
        self.set_attribute("points", pts);
    }

    pub fn set_path(&mut self, d: &str) {
        self.set_attribute("d", d);
        self.update_path();
    }

    pub fn update_path(&mut self) {
        let mut gen = SVGImportPath::new();
        gen.generate_path_cmds(self);
    }

    pub fn render_image_on(&self) -> SvgImageDraw {
        let bitmap = match &self.bitmap {
            Some(b) => b.clone(),
            None => {
                // 原版 getAttribute("width",10) -> new BitmapData(w,h,false,0xFF00FF)
                let w = self.get_number("width", 10.0).max(0.0) as u32;
                let h = self.get_number("height", 10.0).max(0.0) as u32;
                let mut bmp = BitmapData::new(w, h);
                for p in &mut bmp.pixels {
                    *p = 0xFFFF00FF;
                }
                bmp
            }
        };
        SvgImageDraw {
            bitmap,
            x: self.get_number("x", 0.0),
            y: self.get_number("y", 0.0),
            alpha: self.alpha(),
            transform: self.transform.clone(),
        }
    }

    /// 原版 `renderTextOn`：构造文本布局参数（`x/y` 已应用 anchor/dx/dy）。
    pub fn render_text_on(&self) -> Option<SvgTextDraw> {
        if self.text.is_empty() {
            return None;
        }
        let font_size = self.get_number("font-size", 18.0);
        let weight = self.get_string("font-weight", "");
        let style = self.get_string("font-style", "");
        let stroke = self.get_attribute_or("stroke", SvgValue::String("black".into()));
        let color = self.get_color_value(&stroke) as u32;
        let dx = self.get_number("dx", 0.0);
        let dy = self.get_number("dy", 0.0);
        let anchor = self.get_string("text-anchor", "start");
        // Flash 文本基线与 ascent 依赖字体；这里用字号近似（文档标注）。
        let ascent = (font_size * 0.8).round();
        let text_width = crate::watchers::approx_text_width(&self.text, font_size.round() as i32, weight == "bold") as f64;
        let text_height = crate::watchers::approx_text_height(font_size.round() as i32) as f64;
        let mut x = self.get_number("x", 0.0) - 2.0;
        let mut y = self.get_number("y", 0.0) - ascent - 2.0;
        x += dx;
        y += dy;
        if anchor == "end" {
            x -= text_width;
        }
        if anchor == "middle" {
            x -= text_width / 2.0;
        }
        Some(SvgTextDraw {
            text: self.text.clone(),
            font_family: "LucidaBoldEmbedded".to_string(),
            font_size,
            color,
            bold: weight == "bold",
            italic: style == "italic",
            x,
            y,
            alpha: self.alpha(),
            transform: self.transform.clone(),
            width: text_width,
            height: text_height,
        })
    }

    pub fn color_to_hex(&self, color: u32) -> String {
        let mut s = format!("{:X}", color);
        while s.len() < 6 {
            s.insert(0, '0');
        }
        format!("#{}", s)
    }

    /// 对应 `getColorValue`：支持命名色、`#RGB`/`#RRGGBB`、`rgb()` 与百分比。
    pub fn get_color_value(&self, value: &SvgValue) -> i32 {
        let Some(s0) = value.as_str() else {
            return 8421504;
        };
        if s0.is_empty() || s0 == "none" {
            return 8421504;
        }
        let mut s = s0.to_string();
        if s.starts_with('#') {
            s = s[1..].to_string();
            if s.chars().count() < 6 {
                let c: Vec<char> = s.chars().collect();
                let get = |i: usize| c.get(i).copied().unwrap_or('\0');
                let mut expanded = String::new();
                for ch in [get(0), get(0), get(1), get(1), get(2), get(2)] {
                    if ch != '\0' {
                        expanded.push(ch);
                    }
                }
                // 原版 charAt 越界返回 ""；直接拼接空字符等价于跳过，
                // 对合法 3 位缩写得到 6 位。
                s = expanded;
            }
            return parse_hex_i32(&s);
        }
        if s.starts_with("rgb(") {
            if s.ends_with(')') {
                s = s[4..s.len() - 1].to_string();
            } else {
                s = s[4..].to_string();
            }
            let parts: Vec<&str> = s.split(',').collect();
            let p0 = parts.first().copied().unwrap_or("");
            let p1 = parts.get(1).copied().unwrap_or("");
            let p2 = parts.get(2).copied().unwrap_or("");
            if s.contains('%') {
                let r = color_percent(p0);
                let g = color_percent(p1);
                let b = color_percent(p2);
                return ((r << 16) | (g << 8) | b) as i32;
            }
            let r = color_component(p0);
            let g = color_component(p1);
            let b = color_component(p2);
            return ((r << 16) | (g << 8) | b) as i32;
        }
        get_color_by_name(&s) as i32
    }
}

fn parse_hex_i32(hex: &str) -> i32 {
    // AS3 int("0x" + hex)：最多 32 位截断为有符号整数
    let cleaned: String = hex.chars().take(8).collect();
    match u32::from_str_radix(&cleaned, 16) {
        Ok(v) => v as i32,
        Err(_) => 0,
    }
}

fn color_percent(param: &str) -> i32 {
    let s = match param.find('%') {
        Some(i) => &param[..i],
        None => param,
    };
    let v = (string_to_number(s) / 100.0).max(0.0).min(1.0);
    (255.0 * v) as i32
}

fn color_component(param: &str) -> i32 {
    string_to_number(param).max(0.0).min(255.0) as i32
}

fn get_color_by_name(name: &str) -> u32 {
    let lower = name.to_lowercase();
    NAMED_COLORS
        .binary_search_by(|(k, _)| k.cmp(&lower.as_str()))
        .map(|i| NAMED_COLORS[i].1)
        .unwrap_or(0)
}

// 由 Legacy/Scratch/Scratch2/svgutils/SVGElement.as 的 namedColors 生成并按名称排序。
pub static NAMED_COLORS: &[(&str, u32)] = &[
    ("aliceblue", 15792383),
    ("antiquewhite", 16444375),
    ("aqua", 65535),
    ("aquamarine", 8388564),
    ("azure", 15794175),
    ("beige", 16119260),
    ("bisque", 16770244),
    ("black", 0),
    ("blanchedalmond", 16772045),
    ("blue", 255),
    ("blueviolet", 9055202),
    ("brown", 10824234),
    ("burlywood", 14596231),
    ("cadetblue", 6266528),
    ("chartreuse", 8388352),
    ("chocolate", 13789470),
    ("coral", 16744272),
    ("cornflowerblue", 6591981),
    ("cornsilk", 16775388),
    ("crimson", 14423100),
    ("cyan", 65535),
    ("darkblue", 139),
    ("darkcyan", 35723),
    ("darkgoldenrod", 12092939),
    ("darkgray", 11119017),
    ("darkgreen", 25600),
    ("darkgrey", 11119017),
    ("darkkhaki", 12433259),
    ("darkmagenta", 9109643),
    ("darkolivegreen", 5597999),
    ("darkorange", 16747520),
    ("darkorchid", 10040012),
    ("darkred", 9109504),
    ("darksalmon", 15308410),
    ("darkseagreen", 9419919),
    ("darkslateblue", 4734347),
    ("darkslategray", 3100495),
    ("darkslategrey", 3100495),
    ("darkturquoise", 52945),
    ("darkviolet", 9699539),
    ("deeppink", 16716947),
    ("deepskyblue", 49151),
    ("dimgray", 6908265),
    ("dimgrey", 6908265),
    ("dodgerblue", 2003199),
    ("firebrick", 11674146),
    ("floralwhite", 16775920),
    ("forestgreen", 2263842),
    ("fuchsia", 16711935),
    ("gainsboro", 14474460),
    ("ghostwhite", 16316671),
    ("gold", 16766720),
    ("goldenrod", 14329120),
    ("gray", 8421504),
    ("green", 32768),
    ("greenyellow", 11403055),
    ("grey", 8421504),
    ("honeydew", 15794160),
    ("hotpink", 16738740),
    ("indianred", 13458524),
    ("indigo", 4915330),
    ("ivory", 16777200),
    ("khaki", 15787660),
    ("lavender", 15132410),
    ("lavenderblush", 16773365),
    ("lawngreen", 8190976),
    ("lemonchiffon", 16775885),
    ("lightblue", 11393254),
    ("lightcoral", 15761536),
    ("lightcyan", 14745599),
    ("lightgoldenrodyellow", 16448210),
    ("lightgray", 13882323),
    ("lightgreen", 9498256),
    ("lightgrey", 13882323),
    ("lightpink", 16758465),
    ("lightsalmon", 16752762),
    ("lightseagreen", 2142890),
    ("lightskyblue", 8900346),
    ("lightslategray", 7833753),
    ("lightslategrey", 7833753),
    ("lightsteelblue", 11584734),
    ("lightyellow", 16777184),
    ("lime", 65280),
    ("limegreen", 3329330),
    ("linen", 16445670),
    ("magenta", 16711935),
    ("maroon", 8388608),
    ("mediumaquamarine", 6737322),
    ("mediumblue", 205),
    ("mediumorchid", 12211667),
    ("mediumpurple", 9662680),
    ("mediumseagreen", 3978097),
    ("mediumslateblue", 8087790),
    ("mediumspringgreen", 64154),
    ("mediumturquoise", 4772300),
    ("mediumvioletred", 13047173),
    ("midnightblue", 1644912),
    ("mintcream", 16121850),
    ("mistyrose", 16770273),
    ("moccasin", 16770229),
    ("navajowhite", 16768685),
    ("navy", 128),
    ("oldlace", 16643558),
    ("olive", 8421376),
    ("olivedrab", 7048739),
    ("orange", 16753920),
    ("orangered", 16729344),
    ("orchid", 14315734),
    ("palegoldenrod", 15657130),
    ("palegreen", 10025880),
    ("paleturquoise", 11529966),
    ("palevioletred", 14184595),
    ("papayawhip", 16773077),
    ("peachpuff", 16767673),
    ("peru", 13468991),
    ("pink", 16761035),
    ("plum", 14524637),
    ("powderblue", 11591910),
    ("purple", 8388736),
    ("red", 16711680),
    ("rosybrown", 12357519),
    ("royalblue", 4286945),
    ("saddlebrown", 9127187),
    ("salmon", 16416882),
    ("sandybrown", 16032864),
    ("seagreen", 3050327),
    ("seashell", 16774638),
    ("sienna", 10506797),
    ("silver", 12632256),
    ("skyblue", 8900331),
    ("slateblue", 6970061),
    ("slategray", 7372944),
    ("slategrey", 7372944),
    ("snow", 16775930),
    ("springgreen", 65407),
    ("steelblue", 4620980),
    ("tan", 13808780),
    ("teal", 32896),
    ("thistle", 14204888),
    ("tomato", 16737095),
    ("turquoise", 4251856),
    ("violet", 15631086),
    ("wheat", 16113331),
    ("white", 16777215),
    ("whitesmoke", 16119285),
    ("yellow", 16776960),
    ("yellowgreen", 10145074),
];

/// 仅用于消除未使用导入告警的占位（Point 供路径/渲染扩展使用）。
const _: Option<Point> = None;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_value_rules_and_hex_short_expansion() {
        let e = SvgElement::new("path", "p1");
        assert_eq!(e.get_color_value(&SvgValue::from("red")), 0xFF0000);
        assert_eq!(e.get_color_value(&SvgValue::from("none")), 0x808080);
        assert_eq!(e.get_color_value(&SvgValue::from("")), 0x808080);
        assert_eq!(e.get_color_value(&SvgValue::from("BLUE")), 0x0000FF);
        // #F70 -> FF7700（原版怪癖）
        assert_eq!(e.get_color_value(&SvgValue::from("#F70")), 0xFF7700);
        assert_eq!(e.get_color_value(&SvgValue::from("#FF8000")), 0xFF8000);
        assert_eq!(e.get_color_value(&SvgValue::from("rgb(255, 128, 0)")), 0xFF8000);
        // 百分比用 255 * clamp(x) 截断：50% -> 127
        assert_eq!(
            e.get_color_value(&SvgValue::from("rgb(100%, 50%, 0%)")),
            0xFF7F00
        );
        assert_eq!(e.get_color_value(&SvgValue::Number(123.0)), 0x808080);
    }

    #[test]
    fn attributes_truthy_defaults_and_color_hex() {
        let mut e = SvgElement::new("rect", "r");
        e.set_attribute("opacity", 0.0_f64);
        // 数字 0 是假值 -> getAttribute 回退默认值
        assert_eq!(e.get_number("opacity", 1.0), 1.0);
        e.set_attribute("opacity", "0");
        assert_eq!(e.get_number("opacity", 1.0), 0.0);
        e.set_attribute("x", 5.0_f64);
        assert_eq!(e.get_number("x", 0.0), 5.0);
        assert_eq!(e.get_string("missing", "abc"), "abc");
        assert_eq!(e.color_to_hex(0x0A0B0C), "#0A0B0C");
        assert_eq!(e.color_to_hex(0x123456), "#123456");
        assert_eq!(e.alpha(), 0.0);
        e.set_attribute("opacity", "0.5");
        assert_eq!(e.alpha(), 0.5);
    }

    #[test]
    fn numeric_extraction_and_clone_quirk() {
        let e = SvgElement::new("svg", "root");
        assert_eq!(
            e.extract_numeric_args("M10-5L.5 2e2,3.25"),
            vec![10.0, -5.0, 0.5, 200.0, 3.25]
        );
        let mut child = SvgElement::new("g", "g1");
        child.sub_elements.push(SvgElement::new("path", "p1"));
        child.set_attribute("fill", "red");
        let cl = child.clone_element();
        // 原版 clone() 不复制 subElements
        assert!(cl.sub_elements.is_empty());
        assert_eq!(cl.get_string("fill", ""), "red");
    }

    #[test]
    fn apply_shape_props_uses_polylines_typo() {
        let mut props = ShapeProperties::default();
        props.fill_color = 0xFF0000;
        props.stroke_color = 0x00FF00;
        let mut poly = SvgElement::new("polyline", "pl");
        poly.apply_shape_props(&props, false);
        // 原版只认 "polylines" 拼写：polyline 不改 fill；stroke 也不因 !is_shape 改
        assert_eq!(poly.get_string("fill", ""), "");
        assert_eq!(poly.get_string("stroke", ""), "");
        let mut rect = SvgElement::new("rect", "r");
        rect.apply_shape_props(&props, false);
        assert_eq!(rect.get_string("fill", ""), "#FF0000");
        assert_eq!(rect.get_string("stroke", ""), "#00FF00");
        assert_eq!(rect.get_number("stroke-width", 0.0), 1.0);
        rect.apply_shape_props(&props, true);
        assert_eq!(rect.get_string("stroke", ""), "#00FF00"); // skipStroke 时保留旧值
    }
}
