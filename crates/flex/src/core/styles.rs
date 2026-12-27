//! 样式值、CSS 声明与 StyleManager（类型/类/内联选择器子集）。

use super::color::Color;
use super::types::Px;
use std::collections::HashMap;

pub type StyleMap = HashMap<String, StyleValue>;

#[derive(Clone, Debug, PartialEq)]
pub enum ClassRef {
    Mx(&'static str),
    Flexlib(&'static str),
    Embedded(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum StyleValue {
    Number(Px),
    Bool(bool),
    Str(String),
    Color(Color),
    Numbers(Vec<Px>),
    ClassRef(ClassRef),
}

impl StyleValue {
    pub fn as_f32(&self) -> Option<Px> {
        match self {
            StyleValue::Number(v) => Some(*v),
            StyleValue::Numbers(v) => v.first().copied(),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            StyleValue::Bool(v) => Some(*v),
            StyleValue::Str(s) => match s.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            StyleValue::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    pub fn as_color(&self) -> Option<Color> {
        match self {
            StyleValue::Color(c) => Some(*c),
            _ => None,
        }
    }
    pub fn as_class_ref(&self) -> Option<&ClassRef> {
        match self {
            StyleValue::ClassRef(c) => Some(c),
            _ => None,
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct CssDecl {
    pub props: StyleMap,
}

impl CssDecl {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set(&mut self, key: impl Into<String>, value: StyleValue) {
        self.props.insert(key.into(), value);
    }
    pub fn get(&self, key: &str) -> Option<&StyleValue> {
        self.props.get(key)
    }
}

/// 解析 CSS 属性名（连字符转驼峰），如 `background-color` -> `backgroundColor`。
pub fn normalize_prop_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for ch in name.trim().chars() {
        if ch == '-' {
            upper = true;
            continue;
        }
        if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// 解析样式字符串字面量为 StyleValue（供 CSS/MXML 使用）。
pub fn parse_style_value(raw: &str) -> StyleValue {
    let t = raw.trim();
    if let Some(inner) = t
        .strip_prefix("ClassReference(")
        .and_then(|x| x.strip_suffix(')'))
    {
        let name = inner.trim().trim_matches('\'').trim_matches('"');
        let cr = if let Some(rest) = name.strip_prefix("mx.") {
            // 已知 mx 类名由静态注册表决定；此处安全地回退为 Flexlib 以外的名字
            match rest {
                "controls.LinkButton" => ClassRef::Mx("mx.controls.LinkButton"),
                "controls.Button" => ClassRef::Mx("mx.controls.Button"),
                _ => ClassRef::Mx("mx.controls.Button"),
            }
        } else if name.contains("flexlib.") {
            ClassRef::Flexlib("flexlib")
        } else {
            ClassRef::Mx("mx.controls.Button")
        };
        return StyleValue::ClassRef(cr);
    }
    if let Some(c) = Color::parse(t) {
        return StyleValue::Color(c);
    }
    if t == "true" {
        return StyleValue::Bool(true);
    }
    if t == "false" {
        return StyleValue::Bool(false);
    }
    if t.contains(',') {
        if let Ok(v) = t
            .split(',')
            .map(|s| s.trim().parse::<Px>())
            .collect::<Result<Vec<_>, _>>()
        {
            return StyleValue::Numbers(v);
        }
    }
    if let Ok(v) = t.parse::<Px>() {
        return StyleValue::Number(v);
    }
    StyleValue::Str(t.trim_matches('\'').trim_matches('"').to_string())
}

#[derive(Default, Debug, Clone)]
pub struct StyleManager {
    /// 类型选择器，如 "WindowShade" / "Form"
    pub type_decls: HashMap<String, CssDecl>,
    /// 类选择器（不含点），如 "linkButtonWindowShade"
    pub class_decls: HashMap<String, CssDecl>,
    /// 组件内置默认值，按完整类名，如 "flexlib.containers.WindowShade"
    pub inline_defaults: HashMap<String, CssDecl>,
}

impl StyleManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_type_declaration(&mut self, selector: &str, decl: CssDecl) {
        self.type_decls.insert(selector.to_string(), decl);
    }
    pub fn set_class_declaration(&mut self, selector: &str, decl: CssDecl) {
        let name = selector.trim_start_matches('.').to_string();
        self.class_decls.insert(name, decl);
    }
    pub fn set_inline_defaults(&mut self, class_name: &str, decl: CssDecl) {
        self.inline_defaults.insert(class_name.to_string(), decl);
    }

    /// 取值优先级：节点内联覆盖 > styleName 类声明 > 内置默认 > 类型选择器。
    pub fn get_style<'a>(
        &'a self,
        class_name: &str,
        style_name: Option<&str>,
        key: &str,
        inline: &'a StyleMap,
    ) -> Option<&'a StyleValue> {
        if let Some(v) = inline.get(key) {
            return Some(v);
        }
        if let Some(sn) = style_name {
            if let Some(d) = self.class_decls.get(sn) {
                if let Some(v) = d.get(key) {
                    return Some(v);
                }
            }
        }
        if let Some(d) = self.inline_defaults.get(class_name) {
            if let Some(v) = d.get(key) {
                return Some(v);
            }
        }
        let short = class_name.rsplit('.').next().unwrap_or(class_name);
        if let Some(d) = self.type_decls.get(short) {
            if let Some(v) = d.get(key) {
                return Some(v);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_value_and_name_normalization() {
        assert_eq!(normalize_prop_name("background-color"), "backgroundColor");
        assert_eq!(normalize_prop_name("corner-radius"), "cornerRadius");
        assert_eq!(parse_style_value("#EFEFEF"), StyleValue::Color(Color::from_rgb(0xEF, 0xEF, 0xEF)));
        assert_eq!(parse_style_value("1,1"), StyleValue::Numbers(vec![1.0, 1.0]));
        assert_eq!(parse_style_value("250"), StyleValue::Number(250.0));
        assert_eq!(
            parse_style_value("ClassReference('mx.controls.LinkButton')"),
            StyleValue::ClassRef(ClassRef::Mx("mx.controls.LinkButton"))
        );
        assert_eq!(parse_style_value("left"), StyleValue::Str("left".to_string()));
    }

    #[test]
    fn style_resolution_order() {
        let mut sm = StyleManager::new();
        let mut cls = CssDecl::new();
        cls.set("cornerRadius", StyleValue::Number(10.0));
        sm.set_class_declaration("linkButtonWindowShade", cls);
        let mut defaults = CssDecl::new();
        defaults.set("cornerRadius", StyleValue::Number(2.0));
        defaults.set("headerTextAlign", StyleValue::Str("left".to_string()));
        sm.set_inline_defaults("flexlib.containers.WindowShade", defaults);
        let mut ty = CssDecl::new();
        ty.set("paddingTop", StyleValue::Number(10.0));
        sm.set_type_declaration("WindowShade", ty);

        let inline = StyleMap::new();
        let v = sm
            .get_style(
                "flexlib.containers.WindowShade",
                Some("linkButtonWindowShade"),
                "cornerRadius",
                &inline,
            )
            .unwrap();
        assert_eq!(v.as_f32(), Some(10.0));
        let v = sm
            .get_style("flexlib.containers.WindowShade", None, "headerTextAlign", &inline)
            .unwrap();
        assert_eq!(v.as_str(), Some("left"));
        let v = sm
            .get_style("flexlib.containers.WindowShade", None, "paddingTop", &inline)
            .unwrap();
        assert_eq!(v.as_f32(), Some(10.0));
    }
}
