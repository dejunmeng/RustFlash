//! `SVGImporter.as` 的 Rust 移植：把 XML 解析为 `SvgElement` 树、继承属性、
//! 解析 `url(#id)` 引用并计算全局变换矩阵。
//!
//! 原版用 `Loader.loadBytes` 异步加载 `<image>` 的 data URI；本 crate 改为
//! 同步解码 PNG/JPEG base64（[`SVGImporter::load_all_images`]）。

use crate::flash::Matrix;
use crate::svgutils::element::SvgValue;
use crate::svgutils::{SVGExport, SVGImportPath, SvgElement, XmlNode};
use crate::utils::{base64, bitmap_codec};
use std::collections::HashMap;

const DEG_TO_RADIANS: f64 = 0.0174533;
const IGNORED_TAGS: &[&str] = &[
    "filter",
    "foreignObject",
    "marker",
    "metadata",
    "namedview",
    "pattern",
    "perspective",
    "pgf",
    "title",
    "use",
];

pub struct SVGImporter {
    pub root: Option<SvgElement>,
    pub elements: HashMap<String, SvgElement>,
}

impl SVGImporter {
    /// 对应 `new SVGImporter(xml)`。
    pub fn new(xml: &XmlNode) -> Self {
        let mut imp = Self {
            root: None,
            elements: HashMap::new(),
        };
        if xml.local_name() != "svg" {
            return imp;
        }
        let root = imp.extract_element(xml, &[]);
        imp.root = root;
        imp.resolve_url_refs();
        if let Some(mut root) = imp.root.take() {
            imp.compute_transforms_tree(&mut root, None);
            imp.root = Some(root);
        }
        imp
    }

    /// 便捷构造：解析 SVG 文本；XML 解析失败时返回空导入器（`root = None`）。
    pub fn from_str(xml: &str) -> Self {
        match XmlNode::parse(xml) {
            Some(node) => Self::new(&node),
            None => Self {
                root: None,
                elements: HashMap::new(),
            },
        }
    }

    fn extract_element(&mut self, node: &XmlNode, ctx: &[SvgElement]) -> Option<SvgElement> {
        let local = node.local_name();
        if IGNORED_TAGS.contains(&local) {
            return None;
        }
        let out = match local {
            "circle" | "clipPath" | "ellipse" | "image" | "line" | "path" | "polygon"
            | "polyline" | "rect" | "text" | "stop" => Some(self.read_basic(node, ctx)),
            "defs" => {
                self.read_defs(node, ctx);
                None
            }
            "g" => self.read_group(node, ctx),
            "linearGradient" | "radialGradient" => Some(self.read_gradient(node)),
            "svg" => Some(self.read_svg(node, ctx)),
            "switch" => self.read_switch(node, ctx),
            _ => None,
        };
        if let Some(ref e) = out {
            // 原版 readBasic 立刻把对象引用放进 elements；这里在最终子树完成后
            // 更新，保证 gradient/group 的 stops/children 反射到 elements 表。
            self.elements.insert(e.id.clone(), e.clone());
        }
        out
    }

    fn read_basic(&mut self, node: &XmlNode, ctx: &[SvgElement]) -> SvgElement {
        let id_attr = node.attr("id").unwrap_or("");
        let mut elem = SvgElement::new(node.local_name(), id_attr);
        if node.local_name() == "text" {
            elem.text = node.first_text().unwrap_or("").to_string();
        }
        for (raw_name, raw_value) in &node.attributes {
            if raw_name == "xmlns" || raw_name.starts_with("xmlns:") {
                continue;
            }
            let (prefix, local) = match raw_name.split_once(':') {
                Some((p, l)) => (Some(p), l),
                None => (None, raw_name.as_str()),
            };
            let namespace_ok = match prefix {
                None => true,
                Some("xlink") => true,
                Some(_) => false,
            };
            if !namespace_ok {
                continue;
            }
            let converted = self.convert_units(raw_value);
            if local == "style" {
                self.add_style_attributes(&mut elem, raw_value);
            } else {
                elem.attributes.insert(local.to_string(), converted);
            }
        }
        self.inherit_attributes(&mut elem, ctx);
        SVGImportPath::new().generate_path_cmds(&mut elem);
        elem
    }

    fn read_defs(&mut self, node: &XmlNode, ctx: &[SvgElement]) {
        let _ = self.read_basic(node, ctx);
        for child in node.elements() {
            let elem = self.extract_element(child, &[]);
            if let Some(e) = elem {
                self.elements.insert(e.id.clone(), e);
            }
        }
    }

    fn read_gradient(&mut self, node: &XmlNode) -> SvgElement {
        let mut elem = self.read_basic(node, &[]);
        for child in node.elements() {
            if let Some(e) = self.extract_element(child, &[]) {
                elem.sub_elements.push(e);
            }
        }
        elem
    }

    fn read_group(&mut self, node: &XmlNode, ctx: &[SvgElement]) -> Option<SvgElement> {
        let mut elem = self.read_basic(node, ctx);
        let mut new_ctx = Vec::with_capacity(ctx.len() + 1);
        new_ctx.push(elem.clone());
        new_ctx.extend_from_slice(ctx);
        for child in node.elements() {
            if let Some(e) = self.extract_element(child, &new_ctx) {
                elem.sub_elements.push(e);
            }
        }
        if elem.sub_elements.is_empty() {
            return None;
        }
        Some(elem)
    }

    fn read_svg(&mut self, node: &XmlNode, ctx: &[SvgElement]) -> SvgElement {
        let mut elem = self.read_basic(node, ctx);
        for child in node.elements() {
            if let Some(e) = self.extract_element(child, &[]) {
                elem.sub_elements.push(e);
            }
        }
        elem
    }

    fn read_switch(&mut self, node: &XmlNode, ctx: &[SvgElement]) -> Option<SvgElement> {
        let mut elem = self.read_basic(node, ctx);
        elem.tag = "g".to_string();
        let mut new_ctx = Vec::with_capacity(ctx.len() + 1);
        new_ctx.push(elem.clone());
        new_ctx.extend_from_slice(ctx);
        for child in node.elements() {
            if let Some(e) = self.extract_element(child, &new_ctx) {
                elem.sub_elements.push(e);
                return Some(elem);
            }
        }
        None
    }

    fn inherit_attributes(&self, elem: &mut SvgElement, ctx: &[SvgElement]) {
        let inheritable = [
            "fill",
            "fill-rule",
            "stroke",
            "stroke-width",
            "text-anchor",
            "font-family",
            "font-size",
            "font-style",
            "font-weight",
        ];
        for key in inheritable {
            if !elem.attributes.contains_key(key) {
                if let Some(v) = self.inherited_value(key, ctx) {
                    if v.is_truthy() {
                        elem.attributes.insert(key.to_string(), v);
                    }
                }
            }
        }
        let mut opacity = elem.get_number("opacity", 1.0);
        for c in ctx {
            opacity *= c.get_number("opacity", 1.0);
        }
        if opacity != 1.0 {
            elem.attributes
                .insert("opacity".to_string(), SvgValue::Number(opacity));
        }
    }

    fn inherited_value(&self, key: &str, ctx: &[SvgElement]) -> Option<SvgValue> {
        for e in ctx {
            if let Some(v) = e.attributes.get(key) {
                if v.is_truthy() {
                    return Some(v.clone());
                }
            }
        }
        None
    }

    pub fn has_unloaded_images(&self) -> bool {
        match &self.root {
            Some(root) => root
                .all_elements()
                .iter()
                .any(|e| e.tag == "image" && e.bitmap.is_none()),
            None => false,
        }
    }

    /// 同步加载所有 `<image>` 的 base64 data URI；返回是否全部成功。
    pub fn load_all_images(&mut self) -> bool {
        let mut any_missing = false;
        if let Some(root) = self.root.as_mut() {
            fn walk(e: &mut SvgElement, any_missing: &mut bool) {
                if e.tag == "image" && e.bitmap.is_none() {
                    if !load_image_element(e) {
                        *any_missing = true;
                    }
                }
                for c in &mut e.sub_elements {
                    walk(c, any_missing);
                }
            }
            walk(root, &mut any_missing);
        }
        !any_missing && !self.has_unloaded_images()
    }

    /// 带回调版本：全部图片加载完成后回调 `root`（原版 `loadAllImages(whenDone)`）。
    pub fn load_all_images_with<F: FnOnce(&SvgElement)>(&mut self, when_done: F) {
        if self.load_all_images() {
            if let Some(root) = &self.root {
                when_done(root);
            }
        }
    }

    fn resolve_url_refs(&mut self) {
        let elements = self.elements.clone();
        if let Some(root) = self.root.as_mut() {
            resolve_refs_in(root, &elements);
        }
    }

    fn compute_transforms_tree(&self, elem: &mut SvgElement, parent: Option<&Matrix>) {
        let local = self.local_xform(elem);
        elem.transform = match (local, parent) {
            (None, p) => p.cloned(),
            (Some(l), None) => Some(l),
            (Some(l), Some(p)) => {
                let mut m = l;
                m.concat(p);
                Some(m)
            }
        };
        let current = elem.transform.clone();
        for child in &mut elem.sub_elements {
            self.compute_transforms_tree(child, current.as_ref());
        }
        if elem.transform.is_some() && matches!(elem.tag.as_str(), "g" | "svg" | "switch") {
            elem.transform = None;
        }
    }

    /// 对应 `localXForm`：解析 SVG `transform` 属性里的变换函数列表。
    pub fn local_xform(&self, elem: &SvgElement) -> Option<Matrix> {
        let raw = elem.attributes.get("transform")?;
        let attr_str = match raw {
            SvgValue::String(s) => s.clone(),
            SvgValue::Number(_) | SvgValue::Bool(_) | SvgValue::Points(_) => {
                raw.to_attr_string()
            }
            SvgValue::Element(_) => return None,
        };
        let mut acc = Matrix::identity();
        let matched = parse_transform_functions(&attr_str);
        for (name, args_str) in matched {
            let args = elem.extract_numeric_args(&args_str);
            let get = |i: usize| args.get(i).copied().unwrap_or(f64::NAN);
            let mut temp = Matrix::identity();
            match name.to_lowercase().as_str() {
                "translate" => {
                    temp.translate(get(0), if args.len() > 1 { get(1) } else { 0.0 });
                }
                "scale" => {
                    temp.scale(get(0), if args.len() > 1 { get(1) } else { get(0) });
                }
                "rotate" => {
                    if args.len() > 1 {
                        let cx = get(1);
                        let cy = if args.len() > 2 { get(2) } else { 0.0 };
                        temp.translate(-cx, -cy);
                        temp.rotate(get(0) * DEG_TO_RADIANS);
                        temp.translate(cx, cy);
                    } else {
                        temp.rotate(get(0) * DEG_TO_RADIANS);
                    }
                }
                "skewx" => {
                    temp.c = (get(0) * DEG_TO_RADIANS).tan();
                }
                "skewy" => {
                    temp.b = (get(0) * DEG_TO_RADIANS).tan();
                }
                "matrix" => {
                    temp = Matrix::new(get(0), get(1), get(2), get(3), get(4), get(5));
                }
                _ => {}
            }
            temp.concat(&acc);
            acc = temp;
        }
        Some(acc)
    }

    /// 对应 `applyTransformToPath`：把矩阵应用到路径所有坐标点并更新 `d` 与 `stroke-width`。
    pub fn apply_transform_to_path(elem: &mut SvgElement, matrix: &Matrix) {
        for cmd in &mut elem.path {
            match cmd {
                crate::svgutils::PathCmd::M(x, y) | crate::svgutils::PathCmd::L(x, y) => {
                    let p = matrix.transform_point(crate::flash::Point::new(*x, *y));
                    *x = p.x;
                    *y = p.y;
                }
                crate::svgutils::PathCmd::C(x1, y1, x2, y2, x, y) => {
                    let p1 = matrix.transform_point(crate::flash::Point::new(*x1, *y1));
                    let p2 = matrix.transform_point(crate::flash::Point::new(*x2, *y2));
                    let p = matrix.transform_point(crate::flash::Point::new(*x, *y));
                    *x1 = p1.x;
                    *y1 = p1.y;
                    *x2 = p2.x;
                    *y2 = p2.y;
                    *x = p.x;
                    *y = p.y;
                }
                crate::svgutils::PathCmd::Q(x1, y1, x, y) => {
                    let p1 = matrix.transform_point(crate::flash::Point::new(*x1, *y1));
                    let p = matrix.transform_point(crate::flash::Point::new(*x, *y));
                    *x1 = p1.x;
                    *y1 = p1.y;
                    *x = p.x;
                    *y = p.y;
                }
            }
        }
        elem.set_attribute("d", SVGExport::path_cmds(&elem.path));
        let scale_x = (matrix.a * matrix.a + matrix.b * matrix.b).sqrt();
        let scale_y = (matrix.c * matrix.c + matrix.d * matrix.d).sqrt();
        if !(scale_x == 1.0 && scale_y == 1.0) {
            let width = scale_x.max(scale_y) * elem.get_number("stroke-width", 1.0);
            elem.set_attribute("stroke-width", width);
        }
    }

    pub fn is_translation_matrix(matrix: Option<&Matrix>) -> bool {
        match matrix {
            None => false,
            Some(m) => m.a == 1.0 && m.b == 0.0 && m.c == 0.0 && m.d == 1.0,
        }
    }

    fn add_style_attributes(&self, elem: &mut SvgElement, style: &str) {
        let cleaned: String = style.chars().filter(|c| !c.is_whitespace()).collect();
        for item in cleaned.split(';') {
            if item.is_empty() {
                continue;
            }
            let parts: Vec<&str> = item.split(':').collect();
            if parts.len() == 2 {
                elem.attributes.insert(
                    parts[0].to_string(),
                    self.convert_units(parts[1]),
                );
            }
        }
    }

    /// 对应 `convertUnits`：px/pt/pc/mm/cm/in 与百分比转数值，其余保留字符串。
    pub fn convert_units(&self, raw: &str) -> SvgValue {
        let chars: Vec<char> = raw.chars().collect();
        if let Some(&last) = chars.last() {
            if "xtcmn".contains(last) && chars.len() >= 3 {
                let third_from_end = chars[chars.len() - 3];
                if ".0123456789".contains(third_from_end) {
                    let unit: String = chars[chars.len() - 2..].iter().collect();
                    let prefix: String = chars[..chars.len() - 2].iter().collect();
                    let n = crate::value::string_to_number(&prefix);
                    match unit.as_str() {
                        "px" => return SvgValue::Number(n),
                        "pt" => return SvgValue::Number(n * 1.25),
                        "pc" => return SvgValue::Number(n * 15.0),
                        "mm" => return SvgValue::Number(n * 3.54331),
                        "cm" => return SvgValue::Number(n * 35.4331),
                        "in" => return SvgValue::Number(n * 90.0),
                        _ => {}
                    }
                }
            }
        }
        if chars.last() == Some(&'%') {
            let prefix: String = chars[..chars.len() - 1].iter().collect();
            let n = crate::value::string_to_number(&prefix);
            if !n.is_nan() {
                return SvgValue::Number(n / 100.0);
            }
        }
        SvgValue::String(raw.to_string())
    }
}

fn resolve_refs_in(elem: &mut SvgElement, elements: &HashMap<String, SvgElement>) {
    let keys: Vec<String> = elem.attributes.keys().cloned().collect();
    for key in keys {
        let replacement = match elem.attributes.get(&key) {
            Some(SvgValue::String(s)) if !s.is_empty() && s.starts_with("url(#") => {
                if let Some(close) = s.find(')') {
                    if close >= 5 {
                        let id = &s[5..close];
                        elements.get(id).map(|target| SvgValue::Element(Box::new(target.deep_clone())))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(v) = replacement {
            elem.attributes.insert(key, v);
        }
    }
    for child in &mut elem.sub_elements {
        resolve_refs_in(child, elements);
    }
}

fn parse_transform_functions(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            // 向前取函数名（\w+）
            let mut start = i;
            while start > 0 {
                let prev = bytes[start - 1] as char;
                if prev.is_ascii_alphanumeric() || prev == '_' {
                    start -= 1;
                } else {
                    break;
                }
            }
            let name = s[start..i].to_string();
            if let Some(rel_end) = s[i + 1..].find(')') {
                let content = s[i + 1..i + 1 + rel_end].to_string();
                if !name.is_empty() {
                    out.push((name, content));
                }
                i = i + 1 + rel_end + 1;
            } else {
                break;
            }
        } else {
            i += 1;
        }
    }
    out
}

fn load_image_element(elem: &mut SvgElement) -> bool {
    let href = match elem.attributes.get("href") {
        Some(v) if v.is_truthy() => v.to_attr_string(),
        _ => return false,
    };
    // 原版 data = data.slice(data.indexOf(",") + 1)
    let encoded = match href.find(',') {
        Some(i) => &href[i + 1..],
        None => href.as_str(),
    };
    let Some(bytes) = base64::decode(encoded) else {
        return false;
    };
    match bitmap_codec::decode_image(&bytes) {
        Ok(bitmap_codec::DecodedImage::Bitmap(bmp)) => {
            elem.bitmap = Some(bmp);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::PathCmd;

    #[test]
    fn import_svg_tree_inherit_units_and_transforms() {
        let xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="100px" height="50" viewBox="0 0 100 50">
  <defs>
    <linearGradient id="g1" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#FF0000"/>
      <stop offset="1" stop-color="#0000FF" stop-opacity="0.5"/>
    </linearGradient>
  </defs>
  <g fill="red" opacity="0.5" transform="translate(10,20) scale(2)">
    <rect id="r1" x="0" y="0" width="5" height="5" style="stroke:#00ff00; stroke-width: 2pt"/>
    <path id="p1" d="M0 0 L10 0" fill="url(#g1)" fill-rule="evenodd"/>
  </g>
  <text id="t1" x="5" y="10" font-size="12">Hello &amp; Hi</text>
</svg>"##;
        let imp = SVGImporter::from_str(xml);
        let root = imp.root.as_ref().expect("root");
        assert_eq!(root.tag, "svg");
        assert_eq!(root.get_number("width", -1.0), 100.0);
        assert_eq!(root.get_string("height", ""), "50");
        assert_eq!(root.sub_elements.len(), 2); // defs 不进树；g + text
        let g = &root.sub_elements[0];
        assert_eq!(g.tag, "g");
        // group 自身属性 fill=red opacity=0.5；子元素继承 fill 并能再次叠乘 opacity（原版怪癖）
        assert_eq!(g.get_string("fill", ""), "red");
        let r1 = &g.sub_elements[0];
        assert_eq!(r1.tag, "rect");
        assert_eq!(r1.get_string("stroke", ""), "#00ff00");
        // 2pt -> 2.5
        assert_eq!(r1.get_number("stroke-width", 0.0), 2.5);
        // rect 路径
        assert_eq!(r1.path.len(), 5);
        // 变换：translate(10,20) scale(2) 按原版 concat 顺序
        let m = r1.transform.as_ref().expect("transform");
        let p = m.transform_point(crate::flash::Point::new(5.0, 5.0));
        assert!((p.x - 20.0).abs() < 1e-9);
        assert!((p.y - 30.0).abs() < 1e-9);
        // fill url 解析为 Element
        let p1 = &g.sub_elements[1];
        let grad = p1.get_attribute("fill").and_then(|v| v.as_element()).expect("gradient ref");
        assert_eq!(grad.tag, "linearGradient");
        assert_eq!(grad.sub_elements.len(), 2);
        assert_eq!(p1.get_string("fill-rule", ""), "evenodd");
        assert_eq!(imp.elements.get("g1").unwrap().sub_elements.len(), 2);
        // text
        let t1 = &root.sub_elements[1];
        assert_eq!(t1.text, "Hello & Hi");
        assert_eq!(t1.get_number("font-size", 0.0), 12.0);
        // 根 svg 的 transform 被清空（computeTransforms 规则）
        assert!(root.transform.is_none());
        // group 自身也清空 transform，子元素保留全局 transform
        assert!(g.transform.is_none());
        // applyTransformToPath 更新坐标与 stroke-width
        let mut pclone = p1.clone_element();
        pclone.path = p1.path.clone();
        pclone.transform = None;
        SVGImporter::apply_transform_to_path(&mut pclone, &Matrix::new(2.0, 0.0, 0.0, 2.0, 10.0, 20.0));
        assert_eq!(pclone.path[1], PathCmd::L(30.0, 20.0));
        assert_eq!(pclone.get_string("d", ""), "M 10 20 L 30 20 ");
        assert_eq!(pclone.get_number("stroke-width", 0.0), 2.0);
    }

    #[test]
    fn transform_parser_rotate_skew_and_units() {
        let imp = SVGImporter::from_str("<svg/>");
        assert_eq!(imp.convert_units("10px"), SvgValue::Number(10.0));
        assert_eq!(imp.convert_units("3in"), SvgValue::Number(270.0));
        assert_eq!(imp.convert_units("50%"), SvgValue::Number(0.5));
        assert_eq!(imp.convert_units("10").to_attr_string(), "10");
        assert_eq!(imp.convert_units("0%"), SvgValue::Number(0.0));
        let mut e = SvgElement::new("path", "p");
        e.set_attribute("transform", "rotate(90, 10, 0)");
        let m = imp.local_xform(&e).unwrap();
        let p = m.transform_point(crate::flash::Point::new(10.0, 0.0));
        assert!((p.x - 10.0).abs() < 1e-5);
        assert!((p.y - 0.0).abs() < 1e-5);
        let p2 = m.transform_point(crate::flash::Point::new(11.0, 0.0));
        // degToRadians=0.0174533 -> 90deg 略小于 π/2
        assert!((p2.x - 10.0).abs() < 1e-5);
        assert!((p2.y - 0.9999995).abs() < 1e-3);
        e.set_attribute("transform", "skewX(45) skewY(45)");
        let m = imp.local_xform(&e).unwrap();
        assert!((m.c - 1.0).abs() < 1e-5);
        assert!((m.b - 1.0).abs() < 1e-5);
    }

    #[test]
    fn switch_ignores_tags_and_loads_inline_png_image() {
        let png = crate::utils::png::encode_png(&crate::flash::BitmapData::from_pixels(1, 1, vec![0xFFFF0000]));
        let href = format!("data:image/png;base64,{}", base64::encode(&png));
        let xml = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
            <title>ignore</title>
            <switch><foreignObject/><rect id="chosen" x="1" y="2" width="3" height="4"/><circle id="notused"/></switch>
            <image id="img" x="1" y="2" width="1" height="1" xlink:href="{}"/>
            </svg>"#,
            href
        );
        let mut imp = SVGImporter::from_str(&xml);
        {
            let root = imp.root.as_ref().unwrap();
            assert_eq!(root.sub_elements.len(), 2);
            assert_eq!(root.sub_elements[0].tag, "g");
            assert_eq!(root.sub_elements[0].sub_elements.len(), 1);
            assert_eq!(root.sub_elements[0].sub_elements[0].id, "chosen");
        }
        assert!(imp.has_unloaded_images());
        assert!(imp.load_all_images());
        assert!(!imp.has_unloaded_images());
        let img = &imp.root.as_ref().unwrap().sub_elements[1];
        assert_eq!(img.tag, "image");
        assert_eq!(img.bitmap.as_ref().unwrap().pixels[0], 0xFFFF0000);
    }
}
