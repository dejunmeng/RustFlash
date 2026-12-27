//! Small CSS subset parser for MXML `<mx:Style>` blocks.

use crate::core::styles::{normalize_prop_name, parse_style_value, CssDecl, StyleManager};

/// Parse CSS rules into a `StyleManager`.
pub fn parse_css_into(css: &str, styles: &mut StyleManager) {
    let cleaned = strip_comments(css);
    let mut rest = cleaned.as_str();
    while let Some(open) = rest.find('{') {
        let selectors = rest[..open].trim();
        let Some(close_rel) = rest[open + 1..].find('}') else { break };
        let body = &rest[open + 1..open + 1 + close_rel];
        let mut decl = CssDecl::new();
        for part in body.split(';') {
            let Some(colon) = part.find(':') else { continue };
            let key = normalize_prop_name(part[..colon].trim());
            let val = part[colon + 1..].trim();
            if key.is_empty() || val.is_empty() {
                continue;
            }
            decl.set(key, parse_style_value(val));
        }
        for sel in selectors.split(',') {
            let sel = sel.trim();
            if sel.is_empty() {
                continue;
            }
            if let Some(class) = sel.strip_prefix('.') {
                styles.set_class_declaration(class.trim(), decl.clone());
            } else if let Some((ty, class)) = sel.split_once('.') {
                // Type.class: register as class declaration (type-qualified
                // matching is simplified to the class name for now).
                let _ = ty;
                styles.set_class_declaration(class.trim(), decl.clone());
            } else if !sel.starts_with('#') && !sel.starts_with('@') {
                styles.set_type_declaration(sel, decl.clone());
            }
        }
        rest = &rest[open + 1 + close_rel + 1..];
    }
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Color, StyleValue};

    #[test]
    fn parses_type_class_and_comment_rules() {
        let mut sm = StyleManager::new();
        parse_css_into(
            r#"
            /* header */
            WindowShade { corner-radius: 5; header-text-align: left; }
            .fancy, .alt { color: #FF0000; paddingLeft: 4; }
            "#,
            &mut sm,
        );
        let empty = Default::default();
        assert_eq!(
            sm.get_style("flexlib.containers.WindowShade", None, "cornerRadius", &empty).unwrap(),
            &StyleValue::Number(5.0)
        );
        assert_eq!(
            sm.get_style("mx.controls.Label", Some("fancy"), "color", &empty).unwrap(),
            &StyleValue::Color(Color::from_rgb(255, 0, 0))
        );
        assert_eq!(
            sm.get_style("mx.controls.Label", Some("alt"), "paddingLeft", &empty).unwrap(),
            &StyleValue::Number(4.0)
        );
    }
}
