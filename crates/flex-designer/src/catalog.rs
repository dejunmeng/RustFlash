//! 设计器工具箱组件目录（flexlib + MX）。
//!
//! 目录的唯一事实来源位于 `rustflash_flex::markup::catalog`，由 MXML 运行时、
//! 设计器与 `rust-mxmlc` 共享；本模块只做 re-export 并补充设计器前端使用的 JSON 输出。

use crate::json;

pub use rustflash_flex::markup::catalog::{
    find, find_exact, CatalogEntry, CodegenKind, CATALOG, CATEGORY_FLEXLIB_CONTAINERS,
    CATEGORY_FLEXLIB_CONTROLS, CATEGORY_MX_CONTAINERS, CATEGORY_MX_CONTROLS,
};

/// 输出工具箱与属性面板使用的目录 JSON。
pub fn catalog_json() -> String {
    let mut out = String::from("[");
    for (i, e) in CATALOG.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let defaults: Vec<String> = e.default_items.iter().map(|s| json::quote(s)).collect();
        out.push_str(&format!(
            concat!(
                "{{\"tag\":{},\"className\":{},\"label\":{},\"category\":{},\"description\":{},",
                "\"idPrefix\":{},\"defaultWidth\":{},\"defaultHeight\":{},\"minWidth\":{},\"minHeight\":{},",
                "\"flexlib\":{},\"supportsText\":{},\"textProp\":{},\"textLabel\":{},\"defaultText\":{},",
                "\"supportsPrompt\":{},\"promptProp\":{},\"promptLabel\":{},\"defaultPrompt\":{},",
                "\"supportsFontSize\":{},\"supportsItems\":{},\"itemsLabel\":{},\"defaultItems\":[{}],",
                "\"supportsSelectedIndex\":{},\"defaultSelectedIndex\":{},\"supportsSelected\":{},",
                "\"supportsRange\":{},\"defaultMin\":{},\"defaultMax\":{},\"defaultValue\":{},\"defaultStep\":{},",
                "\"supportsColor\":{},\"defaultColor\":{}}}"
            ),
            json::quote(e.tag),
            json::quote(e.class_name),
            json::quote(e.label),
            json::quote(e.category),
            json::quote(e.description),
            json::quote(e.id_prefix),
            json::number_f32(e.default_width),
            json::number_f32(e.default_height),
            json::number_f32(e.min_width),
            json::number_f32(e.min_height),
            json::bool_json(e.flexlib),
            json::bool_json(e.supports_text),
            json::quote(e.text_prop),
            json::quote(e.text_label),
            json::quote(e.default_text),
            json::bool_json(e.supports_prompt),
            json::quote(e.prompt_prop),
            json::quote(e.prompt_label),
            json::quote(e.default_prompt),
            json::bool_json(e.supports_font_size),
            json::bool_json(e.supports_items),
            json::quote(e.items_label),
            defaults.join(","),
            json::bool_json(e.supports_selected_index),
            e.default_selected_index,
            json::bool_json(e.supports_selected),
            json::bool_json(e.supports_range),
            json::number_f64(e.default_min),
            json::number_f64(e.default_max),
            json::number_f64(e.default_value),
            json::number_f64(e.default_step),
            json::bool_json(e.supports_color),
            json::quote(e.default_color),
        ));
    }
    out.push(']');
    out
}
