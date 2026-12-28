//! `SVGExport.as` 的 Rust 移植：把 `SvgElement` 树重新序列化为 SVG 文本。
//!
//! 输出结构与原版一致：根 `<svg>` 带命名空间与 Scratch 导出注释，子节点按
//! `g`/`image`/`text`/`path` 处理，渐变统一放进 `<defs>`，变换写为 `matrix(...)`。
//! 保留原版行为：
//! - `addTextNodeTo` 在存在 `stroke` 时会把元素的 `fill` 改成 `stroke`；
//! - 渐变的 id 每次 `defineGradient` 会跳号（`nextID` 被递增两次），得到 `grad_2, grad_4 …`；
//! - `setSVGWidthAndHeight` 用渲染包围盒的右/下边界向上取整。

use crate::flash::BitmapData;
use crate::svgutils::element::SvgValue;
use crate::svgutils::{PathCmd, SvgElement, SVGDisplayRender};
use crate::utils::{base64, png};

#[derive(Clone, Debug)]
struct ExportNode {
    name: String,
    attrs: Vec<(String, String)>,
    text: Option<String>,
    children: Vec<ExportNode>,
    comment: Option<String>,
}

impl ExportNode {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            attrs: Vec::new(),
            text: None,
            children: Vec::new(),
            comment: None,
        }
    }

    fn set_attr(&mut self, name: &str, value: &str) {
        if let Some((_, v)) = self.attrs.iter_mut().find(|(k, _)| k == name) {
            *v = value.to_string();
        } else {
            self.attrs.push((name.to_string(), value.to_string()));
        }
    }

    fn write(&self, out: &mut String) {
        if let Some(c) = &self.comment {
            out.push_str("<!--");
            out.push_str(c);
            out.push_str("-->");
            return;
        }
        out.push('<');
        out.push_str(&self.name);
        for (k, v) in &self.attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            crate::svgutils::xml::escape_xml_attr(v, out);
            out.push('"');
        }
        if self.text.is_none() && self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        if let Some(t) = &self.text {
            crate::svgutils::xml::escape_xml_text(t, out);
        }
        for c in &self.children {
            c.write(out);
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

pub struct SVGExport {
    root_el: SvgElement,
    defs_node: Option<ExportNode>,
    next_id: i64,
}

impl SVGExport {
    pub fn new(root: &SvgElement) -> Self {
        Self {
            root_el: root.deep_clone(),
            defs_node: None,
            next_id: 1,
        }
    }

    /// 对应 `svgData()`：UTF-8 字节。
    pub fn svg_data(&mut self) -> Vec<u8> {
        self.svg_string().into_bytes()
    }

    /// 对应 `svgString()`。
    pub fn svg_string(&mut self) -> String {
        self.defs_node = None;
        self.next_id = 1;
        let mut root = ExportNode::new("svg");
        root.set_attr("xmlns", "http://www.w3.org/2000/svg");
        root.set_attr("version", "1.1");
        root.set_attr("xmlns:xlink", "http://www.w3.org/1999/xlink");
        let mut comment = ExportNode::new("");
        comment.comment = Some(" Exported by Scratch - http://scratch.mit.edu/ ".to_string());
        root.children.push(comment);
        self.set_svg_width_and_height(&mut root);
        let children = self.root_el.sub_elements.clone();
        for child in &children {
            self.add_node_to(child, &mut root);
        }
        if let Some(defs) = self.defs_node.take() {
            root.children.insert(0, defs);
        }
        let mut out = String::new();
        root.write(&mut out);
        out
    }

    fn set_svg_width_and_height(&self, root: &mut ExportNode) {
        let mut render = SVGDisplayRender::new();
        let sprite = render.render_as_sprite(&self.root_el, false);
        let bounds = sprite.bounds;
        let w = (bounds.x + bounds.width).ceil();
        let h = (bounds.y + bounds.height).ceil();
        root.set_attr("width", &format_export_number(w));
        root.set_attr("height", &format_export_number(h));
    }

    fn add_node_to(&mut self, elem: &SvgElement, parent: &mut ExportNode) {
        match elem.tag.as_str() {
            "g" => self.add_group_node_to(elem, parent),
            "image" => self.add_image_node_to(elem, parent),
            "text" => self.add_text_node_to(elem, parent),
            _ if !elem.path.is_empty() => self.add_path_node_to(elem, parent),
            _ => {}
        }
    }

    fn add_group_node_to(&mut self, elem: &SvgElement, parent: &mut ExportNode) {
        if elem.sub_elements.is_empty() {
            return;
        }
        let mut node = self.create_node(elem, &[]);
        for child in &elem.sub_elements {
            self.add_node_to(child, &mut node);
        }
        self.set_transform(elem, &mut node);
        parent.children.push(node);
    }

    fn add_image_node_to(&mut self, elem: &SvgElement, parent: &mut ExportNode) {
        let Some(bitmap) = &elem.bitmap else {
            return;
        };
        let mut node = self.create_node(
            elem,
            &["x", "y", "width", "height", "opacity"],
        );
        let bytes = png::encode_png(bitmap);
        node.set_attr(
            "xlink:href",
            &format!("data:image/png;base64,{}", base64::encode(&bytes)),
        );
        self.set_transform(elem, &mut node);
        parent.children.push(node);
    }

    fn add_path_node_to(&mut self, elem: &SvgElement, parent: &mut ExportNode) {
        let mut node = self.create_node(
            elem,
            &["fill", "stroke", "stroke-width", "opacity"],
        );
        node.set_attr("d", &Self::path_cmds(&elem.path));
        self.set_transform(elem, &mut node);
        parent.children.push(node);
    }

    fn add_text_node_to(&mut self, elem: &SvgElement, parent: &mut ExportNode) {
        // 原版正则对应 trim 尾部空白（反编译显示成重复的 `$""`）
        let mut elem = elem.clone();
        let trimmed = elem.text.trim_end().to_string();
        if trimmed.is_empty() {
            return;
        }
        if let Some(stroke) = elem.get_attribute("stroke") {
            if stroke.is_truthy() {
                let stroke = stroke.clone();
                elem.set_attribute("fill", stroke);
            }
        }
        // addTextNodeTo 会原地修改元素；同步回内部树
        replace_in_tree(&mut self.root_el, &elem);
        let mut node = self.create_node(
            &elem,
            &[
                "fill",
                "stroke",
                "opacity",
                "x",
                "y",
                "dx",
                "dy",
                "text-anchor",
                "font-family",
                "font-size",
                "font-style",
                "font-weight",
            ],
        );
        node.text = Some(trimmed);
        self.set_transform(&elem, &mut node);
        parent.children.push(node);
    }

    fn create_node(&mut self, elem: &SvgElement, attrs: &[&str]) -> ExportNode {
        let mut node = ExportNode::new(&elem.tag);
        node.set_attr("id", &elem.id);
        for &key in attrs {
            let Some(val) = elem.get_attribute(key) else {
                continue;
            };
            if !val.is_truthy() {
                continue;
            }
            let text = match val {
                SvgValue::Number(n) if key == "fill" || key == "stroke" => {
                    elem.color_to_hex(num_to_u32(*n))
                }
                SvgValue::Element(grad) => {
                    if key == "fill" {
                        match self.define_gradient(grad) {
                            Some(v) => v,
                            None => continue,
                        }
                    } else {
                        continue;
                    }
                }
                SvgValue::Bool(_) => val.to_attr_string(),
                SvgValue::Number(n) => format_export_number(*n),
                SvgValue::String(s) => s.clone(),
                SvgValue::Points(_) => val.to_attr_string(),
            };
            if !text.is_empty() {
                node.set_attr(key, &text);
            }
        }
        node
    }

    fn set_transform(&self, elem: &SvgElement, node: &mut ExportNode) {
        if let Some(m) = &elem.transform {
            node.set_attr(
                "transform",
                &format!(
                    "matrix({}, {}, {}, {}, {}, {})",
                    format_export_number(m.a),
                    format_export_number(m.b),
                    format_export_number(m.c),
                    format_export_number(m.d),
                    format_export_number(m.tx),
                    format_export_number(m.ty)
                ),
            );
        }
    }

    fn define_gradient(&mut self, gradient: &SvgElement) -> Option<String> {
        let mut node = match gradient.tag.as_str() {
            "linearGradient" => {
                self.create_node(gradient, &["x1", "y1", "x2", "y2", "gradientUnits"])
            }
            "radialGradient" => {
                self.create_node(gradient, &["cx", "cy", "r", "fx", "fy", "gradientUnits"])
            }
            _ => return None,
        };
        // 原版此处递增两次 nextID，导致 grad_2, grad_4 …
        let id = self.next_id + 1;
        self.next_id = id + 1;
        let grad_id = format!("grad_{}", id);
        node.set_attr("id", &grad_id);
        for stop in &gradient.sub_elements {
            let mut stop_node = ExportNode::new("stop");
            let offset = stop.get_attribute_or("offset", SvgValue::Number(0.0));
            stop_node.set_attr("offset", &offset.to_attr_string());
            let stop_color = stop.get_attribute_or("stop-color", SvgValue::Number(0.0));
            stop_node.set_attr("stop-color", &stop_color.to_attr_string());
            if let Some(op) = stop.get_attribute("stop-opacity") {
                if op.is_truthy() {
                    stop_node.set_attr("stop-opacity", &op.to_attr_string());
                }
            }
            node.children.push(stop_node);
        }
        self.add_definition(node);
        Some(format!("url(#{})", grad_id))
    }

    fn add_definition(&mut self, node: ExportNode) {
        if self.defs_node.is_none() {
            self.defs_node = Some(ExportNode::new("defs"));
        }
        if let Some(defs) = self.defs_node.as_mut() {
            defs.children.push(node);
        }
    }

    /// 对应静态 `pathCmds`：整数直接输出，其余 `toFixed(3)`，每命令后缀空格。
    pub fn path_cmds(path: &[PathCmd]) -> String {
        let mut out = String::new();
        for cmd in path {
            out.push(cmd.letter());
            for n in cmd.args() {
                out.push(' ');
                out.push_str(&format_path_arg(n));
            }
            out.push(' ');
        }
        out
    }
}

fn format_path_arg(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    let as_int = n as i32;
    if n == as_int as f64 {
        format!("{}", as_int)
    } else {
        format!("{:.3}", n)
    }
}

fn format_export_number(n: f64) -> String {
    crate::value::number_to_string(n)
}

fn num_to_u32(n: f64) -> u32 {
    if !n.is_finite() {
        return 0;
    }
    let m = n.trunc().rem_euclid(4294967296.0);
    m as u32
}

fn replace_in_tree(tree: &mut SvgElement, replacement: &SvgElement) {
    for child in &mut tree.sub_elements {
        if child.id == replacement.id {
            *child = replacement.clone();
            return;
        }
        replace_in_tree(child, replacement);
    }
}

/// 让 BitmapData 类型在文档/编译期保持引用。
#[allow(dead_code)]
fn _bitmap_type(_: &BitmapData) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::{SVGImportPath, SvgElement};

    fn demo_root() -> SvgElement {
        let mut root = SvgElement::new("svg", "root");
        let mut rect = SvgElement::new("rect", "r1");
        rect.set_attribute("x", "10");
        rect.set_attribute("y", "20");
        rect.set_attribute("width", "30");
        rect.set_attribute("height", "40");
        rect.set_attribute("fill", "#FF0000");
        rect.set_attribute("stroke", "#0000FF");
        rect.set_attribute("stroke-width", "2");
        rect.set_attribute("opacity", "0.5");
        SVGImportPath::new().generate_path_cmds(&mut rect);
        rect.convert_to_path();
        root.sub_elements.push(rect);
        let mut text = SvgElement::new("text", "t1");
        text.text = "  Hello  ".to_string();
        text.set_attribute("x", "5");
        text.set_attribute("y", "6");
        text.set_attribute("stroke", "#00FF00");
        root.sub_elements.push(text);
        root
    }

    #[test]
    fn export_contains_header_comment_paths_and_text() {
        let root = demo_root();
        let mut export = SVGExport::new(&root);
        let svg = export.svg_string();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" xmlns:xlink=\"http://www.w3.org/1999/xlink\""));
        assert!(svg.contains("<!-- Exported by Scratch - http://scratch.mit.edu/ -->"));
        assert!(svg.contains("<path id=\"r1\""));
        assert!(svg.contains("fill=\"#FF0000\""));
        assert!(svg.contains("stroke=\"#0000FF\""));
        assert!(svg.contains("stroke-width=\"2\""));
        assert!(svg.contains("opacity=\"0.5\""));
        assert!(svg.contains("d=\"M 10 20 L 40 20 L 40 60 L 10 60 L 10 20 \""));
        // 文本：尾部空白去除；stroke 覆盖 fill；属性顺序
        assert!(svg.contains("<text id=\"t1\" fill=\"#00FF00\" stroke=\"#00FF00\" x=\"5\" y=\"6\">  Hello</text>"));
        // 包围盒 ceil 宽高：rect (10..40,20..60) + text? 至少覆盖 rect
        let parsed = crate::svgutils::XmlNode::parse(&svg).expect("parse exported");
        let width: f64 = parsed.attr("width").unwrap().parse().unwrap();
        let height: f64 = parsed.attr("height").unwrap().parse().unwrap();
        assert!(width >= 40.0);
        assert!(height >= 60.0);
    }

    #[test]
    fn export_gradient_ids_skip_and_defs_prepended() {
        let mut root = SvgElement::new("svg", "root");
        let mut grad = SvgElement::new("linearGradient", "g1");
        grad.set_attribute("x1", "0");
        grad.set_attribute("x2", "1");
        let mut s1 = SvgElement::new("stop", "s1");
        s1.set_attribute("offset", "0");
        s1.set_attribute("stop-color", "#FF0000");
        let mut s2 = SvgElement::new("stop", "s2");
        s2.set_attribute("offset", "1");
        s2.set_attribute("stop-color", "#0000FF");
        s2.set_attribute("stop-opacity", "0.25");
        grad.sub_elements = vec![s1, s2];
        let mut rect = SvgElement::new("rect", "r");
        rect.set_attribute("width", "10");
        rect.set_attribute("height", "10");
        rect.set_attribute("fill", SvgValue::Element(Box::new(grad.clone())));
        SVGImportPath::new().generate_path_cmds(&mut rect);
        rect.convert_to_path();
        root.sub_elements.push(rect);
        let mut export = SVGExport::new(&root);
        let svg = export.svg_string();
        assert!(svg.contains("fill=\"url(#grad_2)\""));
        assert!(svg.contains("<defs><linearGradient id=\"grad_2\" x1=\"0\" x2=\"1\">"));
        assert!(svg.contains("<stop offset=\"0\" stop-color=\"#FF0000\"/>"));
        assert!(svg.contains("<stop offset=\"1\" stop-color=\"#0000FF\" stop-opacity=\"0.25\"/>"));
        // defs 在注释之前
        let defs_pos = svg.find("<defs>").unwrap();
        let comment_pos = svg.find("<!--").unwrap();
        assert!(defs_pos < comment_pos);
        // 第二次导出重置 nextID，id 仍为 grad_2
        let svg2 = export.svg_string();
        assert!(svg2.contains("url(#grad_2)"));
    }

    #[test]
    fn path_cmds_number_formatting() {
        let path = vec![
            PathCmd::M(10.0, 0.5),
            PathCmd::C(1.23456, -2.0, 3.0, 4.0, 5.0, 6.0),
            PathCmd::Q(f64::NAN, 1.0, 2.0, 3.0),
        ];
        assert_eq!(
            SVGExport::path_cmds(&path),
            "M 10 0.500 C 1.235 -2 3 4 5 6 Q NaN 1 2 3 "
        );
    }
}
