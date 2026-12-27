//! Minimal dependency-free XML reader tailored for MXML documents.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct XmlNode {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
    pub text: String,
}

impl XmlNode {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    pub fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.name == name)
    }
    pub fn local_name(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or(&self.name)
    }
}

pub fn parse_xml(input: &str) -> Result<XmlNode, String> {
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'<' {
                i += 1;
            }
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&decode_entities(&input[start..i]));
            }
            continue;
        }
        if input[i..].starts_with("<!--") {
            i += 4;
            match input[i..].find("-->") {
                Some(p) => i += p + 3,
                None => return Err("unterminated XML comment".into()),
            }
            continue;
        }
        if input[i..].starts_with("<![CDATA[") {
            i += 9;
            match input[i..].find("]]>") {
                Some(p) => {
                    if let Some(top) = stack.last_mut() {
                        top.text.push_str(&input[i..i + p]);
                    }
                    i += p + 3;
                }
                None => return Err("unterminated CDATA".into()),
            }
            continue;
        }
        if input[i..].starts_with("<?") {
            match input[i..].find("?>") {
                Some(p) => i += p + 2,
                None => return Err("unterminated processing instruction".into()),
            }
            continue;
        }
        if input[i..].starts_with("<!") {
            match input[i..].find('>') {
                Some(p) => i += p + 1,
                None => return Err("unterminated declaration".into()),
            }
            continue;
        }
        if input[i..].starts_with("</") {
            i += 2;
            let start = i;
            while i < bytes.len() && bytes[i] != b'>' {
                i += 1;
            }
            if i >= bytes.len() {
                return Err("unterminated closing tag".into());
            }
            let name = input[start..i].trim().to_string();
            i += 1;
            let node = stack.pop().ok_or_else(|| format!("unexpected closing tag </{name}>"))?;
            if node.name != name {
                return Err(format!("mismatched closing tag </{name}> for <{}>", node.name));
            }
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            } else if root.is_none() {
                root = Some(node);
            } else {
                return Err("multiple root elements".into());
            }
            continue;
        }
        // Start tag.
        i += 1;
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }
        let name = input[start..i].to_string();
        if name.is_empty() {
            return Err("empty tag name".into());
        }
        let mut attrs = Vec::new();
        let mut self_close = false;
        loop {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                return Err(format!("unterminated tag <{name}>"));
            }
            if bytes[i] == b'>' {
                i += 1;
                break;
            }
            if bytes[i] == b'/' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                    self_close = true;
                    i += 2;
                    break;
                }
                return Err("stray '/' in tag".into());
            }
            let kstart = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'>' && bytes[i] != b'/' {
                i += 1;
            }
            let key = input[kstart..i].to_string();
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] != b'=' {
                return Err(format!("attribute {key} missing '='"));
            }
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
                return Err(format!("attribute {key} missing quote"));
            }
            let quote = bytes[i];
            i += 1;
            let vstart = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            if i >= bytes.len() {
                return Err(format!("unterminated attribute {key}"));
            }
            let val = decode_entities(&input[vstart..i]);
            i += 1;
            attrs.push((key, val));
        }
        let node = XmlNode { name, attrs, children: Vec::new(), text: String::new() };
        if self_close {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            } else if root.is_none() {
                root = Some(node);
            } else {
                return Err("multiple root elements".into());
            }
        } else {
            stack.push(node);
        }
    }
    if !stack.is_empty() {
        return Err(format!("unclosed tag <{}>", stack.last().unwrap().name));
    }
    root.ok_or_else(|| "empty XML document".into())
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp + 1..];
        if let Some(semi) = rest.find(';') {
            let ent = &rest[..semi];
            let decoded = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &rest[semi + 1..];
                continue;
            }
        }
        out.push('&');
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mxml_like_tree() {
        let src = r#"<?xml version="1.0"?>
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" layout="vertical">
  <mx:Script><![CDATA[ function f():void { if (a < b) {} } ]]></mx:Script>
  <mx:Label text="a &amp; b" fontSize="20"/>
  <!-- comment -->
  <mx:VBox><mx:Button label="OK"/></mx:VBox>
</mx:Application>"#;
        let root = parse_xml(src).unwrap();
        assert_eq!(root.name, "mx:Application");
        assert_eq!(root.local_name(), "Application");
        assert_eq!(root.attr("layout"), Some("vertical"));
        assert_eq!(root.children.len(), 3);
        assert!(root.child("mx:Script").unwrap().text.contains("a < b"));
        assert_eq!(root.child("mx:Label").unwrap().attr("text"), Some("a & b"));
        assert_eq!(root.child("mx:VBox").unwrap().child("mx:Button").unwrap().attr("label"), Some("OK"));
    }
}
