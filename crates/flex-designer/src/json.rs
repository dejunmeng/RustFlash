//! 极简 JSON 字符串辅助（crate 不依赖 serde_json，保持 wasm 体积轻量）。

/// 转义 JSON 字符串内容（输出带双引号）。
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn number_f32(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = v.round();
    if (v - r).abs() < 0.0005 {
        format!("{}", r as i64)
    } else {
        let s = format!("{:.3}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn number_f64(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = v.round();
    if (v - r).abs() < 0.0005 {
        format!("{}", r as i64)
    } else {
        let s = format!("{:.4}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn bool_json(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}
