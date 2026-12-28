//! 轻量 XML 解析/序列化（供 `SVGImporter` / `SVGExport` 使用，替代 E4X `XML`）。
//!
//! 只覆盖 Scratch SVG 所需子集：元素、属性、文本、注释、CDATA、处理指令、
//! 常见实体（`&amp;`/`&lt;`/`&gt;`/`&quot;`/`&apos;`/数字实体）与自闭合标签。
//! 保留属性原始前缀（如 `xlink:href`），由 SVGImporter 按命名空间规则筛选。

#[derive(Clone, Debug, Default)]
pub struct XmlNode {
    pub name: String,
    /// 按源顺序保存的属性（名 -> 解码后的值）。
    pub attributes: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
    /// 直接文本子节点（对应 E4X `text()` 的多个文本节点）。
    pub text_parts: Vec<String>,
}

impl XmlNode {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            ..Self::default()
        }
    }

    /// E4X `localName()`：去掉命名空间前缀。
    pub fn local_name(&self) -> &str {
        match self.name.rsplit_once(':') {
            Some((_, local)) => local,
            None => &self.name,
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: &str) {
        if let Some((_, v)) = self.attributes.iter_mut().find(|(k, _)| k == name) {
            *v = value.to_string();
        } else {
            self.attributes.push((name.to_string(), value.to_string()));
        }
    }

    /// E4X `elements()`：仅子元素（不含文本节点）。
    pub fn elements(&self) -> &[XmlNode] {
        &self.children
    }

    /// E4X `text()[0]`：第一个直接文本节点。
    pub fn first_text(&self) -> Option<&str> {
        self.text_parts.first().map(|s| s.as_str())
    }

    /// 解析 XML 字符串（失败返回 `None`）。
    pub fn parse(input: &str) -> Option<XmlNode> {
        let text = input.strip_prefix('\u{feff}').unwrap_or(input);
        let bytes = text.as_bytes();
        let mut p = Parser { text, bytes, pos: 0 };
        p.skip_prolog();
        p.parse_element()
    }

    /// 序列化为 XML 文本（不做缩进美化；属性双引号转义）。
    pub fn to_xml_string(&self) -> String {
        let mut out = String::new();
        self.write_xml(&mut out);
        out
    }

    fn write_xml(&self, out: &mut String) {
        if self.name == "#comment" {
            out.push_str("<!--");
            out.push_str(&self.text_parts.join(""));
            out.push_str("-->");
            return;
        }
        out.push('<');
        out.push_str(&self.name);
        for (k, v) in &self.attributes {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            escape_xml_attr(v, out);
            out.push('"');
        }
        if self.children.is_empty() && self.text_parts.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for t in &self.text_parts {
            escape_xml_text(t, out);
        }
        for c in &self.children {
            c.write_xml(out);
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

pub fn escape_xml_text(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

pub fn escape_xml_attr(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi) = s[i..].find(';') {
                let ent = &s[i + 1..i + semi];
                let decoded = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => {
                        ent[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    i += semi + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn starts_with(&self, pat: &str) -> bool {
        self.text[self.pos..].starts_with(pat)
    }

    fn skip_prolog(&mut self) {
        loop {
            self.skip_ws();
            if self.starts_with("<?") {
                if let Some(end) = self.text[self.pos..].find("?>") {
                    self.pos += end + 2;
                    continue;
                }
                self.pos = self.bytes.len();
                return;
            }
            if self.starts_with("<!--") {
                if let Some(end) = self.text[self.pos..].find("-->") {
                    self.pos += end + 3;
                    continue;
                }
                self.pos = self.bytes.len();
                return;
            }
            if self.starts_with("<!DOCTYPE") || self.starts_with("<!doctype") {
                // 跳过 DOCTYPE（含可能的内部子集 [...]）。
                let mut depth = 0i32;
                while self.pos < self.bytes.len() {
                    let b = self.bytes[self.pos];
                    self.pos += 1;
                    if b == b'[' {
                        depth += 1;
                    } else if b == b']' {
                        depth -= 1;
                    } else if b == b'>' && depth <= 0 {
                        break;
                    }
                }
                continue;
            }
            if self.starts_with("<!") {
                if let Some(end) = self.text[self.pos..].find('>') {
                    self.pos += end + 1;
                    continue;
                }
                self.pos = self.bytes.len();
            }
            break;
        }
    }

    fn read_name(&mut self) -> String {
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == b'>' || b == b'/' || b == b'=' || b == b'<' {
                break;
            }
            self.pos += 1;
        }
        self.text[start..self.pos].to_string()
    }

    fn parse_element(&mut self) -> Option<XmlNode> {
        self.skip_ws();
        if !self.starts_with("<") || self.starts_with("</") {
            return None;
        }
        self.pos += 1;
        let name = self.read_name();
        if name.is_empty() {
            return None;
        }
        let mut node = XmlNode::new(&name);
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return None;
            }
            if self.starts_with("/>") {
                self.pos += 2;
                return Some(node);
            }
            if self.starts_with(">") {
                self.pos += 1;
                break;
            }
            let attr_name = self.read_name();
            if attr_name.is_empty() {
                self.pos += 1;
                continue;
            }
            self.skip_ws();
            let mut value = String::new();
            if self.starts_with("=") {
                self.pos += 1;
                self.skip_ws();
                if self.pos < self.bytes.len() {
                    let q = self.bytes[self.pos];
                    if q == b'"' || q == b'\'' {
                        self.pos += 1;
                        let start = self.pos;
                        while self.pos < self.bytes.len() && self.bytes[self.pos] != q {
                            self.pos += 1;
                        }
                        value = decode_entities(&self.text[start..self.pos]);
                        if self.pos < self.bytes.len() {
                            self.pos += 1;
                        }
                    } else {
                        let start = self.pos;
                        while self.pos < self.bytes.len()
                            && !self.bytes[self.pos].is_ascii_whitespace()
                            && self.bytes[self.pos] != b'>'
                        {
                            self.pos += 1;
                        }
                        value = decode_entities(&self.text[start..self.pos]);
                    }
                }
            }
            node.attributes.push((attr_name, value));
        }
        // children / text until closing tag
        loop {
            if self.pos >= self.bytes.len() {
                break;
            }
            if self.starts_with("</") {
                self.pos += 2;
                let _ = self.read_name();
                self.skip_ws();
                if self.starts_with(">") {
                    self.pos += 1;
                }
                break;
            }
            if self.starts_with("<!--") {
                if let Some(end) = self.text[self.pos..].find("-->") {
                    self.pos += end + 3;
                    continue;
                }
                self.pos = self.bytes.len();
                break;
            }
            if self.starts_with("<![CDATA[") {
                let start = self.pos + 9;
                if let Some(end) = self.text[start..].find("]]>") {
                    node.text_parts.push(self.text[start..start + end].to_string());
                    self.pos = start + end + 3;
                    continue;
                }
                self.pos = self.bytes.len();
                break;
            }
            if self.starts_with("<?") {
                if let Some(end) = self.text[self.pos..].find("?>") {
                    self.pos += end + 2;
                    continue;
                }
                self.pos = self.bytes.len();
                break;
            }
            if self.starts_with("<!") {
                if let Some(end) = self.text[self.pos..].find('>') {
                    self.pos += end + 1;
                    continue;
                }
                self.pos = self.bytes.len();
                break;
            }
            if self.starts_with("<") {
                let child = self.parse_element()?;
                node.children.push(child);
                continue;
            }
            let start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos] != b'<' {
                self.pos += 1;
            }
            let raw = &self.text[start..self.pos];
            if !raw.is_empty() {
                node.text_parts.push(decode_entities(raw));
            }
        }
        Some(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_svg_with_attrs_text_and_entities() {
        let s = r#"<?xml version="1.0"?>
<!-- c --><svg xmlns="http://www.w3.org/2000/svg" width="10px">
  <g transform="translate(1,2)"><path d="M0,0 L5,5" xlink:href="a&amp;b"/><text>Hi &lt;x&gt;</text></g>
  <rect x="1" y="2" width="3" height="4"/></svg>"#;
        let root = XmlNode::parse(s).unwrap();
        assert_eq!(root.local_name(), "svg");
        assert_eq!(root.attr("width"), Some("10px"));
        assert_eq!(root.children.len(), 2);
        let g = &root.children[0];
        assert_eq!(g.local_name(), "g");
        assert_eq!(g.children.len(), 2);
        assert_eq!(g.children[0].attr("xlink:href"), Some("a&b"));
        assert_eq!(g.children[1].first_text(), Some("Hi <x>"));
        let ser = root.to_xml_string();
        let reparsed = XmlNode::parse(&ser).unwrap();
        assert_eq!(reparsed.children.len(), 2);
        assert_eq!(reparsed.attr("width"), Some("10px"));
    }
}
