//! Built-in Latin device fonts (ported from the C++ player's `unixfonts.cpp`).
//!
//! `assets/unixfonts.z` contains twelve DefineFont2 outline fonts: Times New
//! Roman / Arial / Courier New in regular, bold, italic and bold-italic
//! variants (character ids 1..23). They back the Ruffle-style default device
//! font families (`_serif`, `_sans`, `_typewriter`) when no external SWF font
//! resource has been registered for the requested name.

use crate::swf::{parse_swf, Character, FontDef};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

static FONT_SWF_Z: &[u8] = include_bytes!("../../../assets/unixfonts.z");

// 懒初始化只执行一次（`OnceLock` 保证同步）；字体以 `Arc` 共享，允许
// 跨线程并行渲染安全克隆/读取（此前 `static mut` + `Rc` 会在并行测试中
// 损坏非原子引用计数并触发 UB）。
static BUILTIN_FONTS: OnceLock<HashMap<u16, Arc<FontDef>>> = OnceLock::new();

fn fonts() -> &'static HashMap<u16, Arc<FontDef>> {
    BUILTIN_FONTS.get_or_init(|| {
        let mut map = HashMap::new();
        if let Ok(raw) = miniz_oxide::inflate::decompress_to_vec_zlib(FONT_SWF_Z) {
            if let Ok(swf) = parse_swf(&raw) {
                for (id, ch) in swf.dictionary.iter() {
                    if let Character::Font(f) = &**ch {
                        map.insert(*id, f.clone());
                    }
                }
            }
        }
        map
    })
}

pub fn builtin_font(id: u16) -> Option<Arc<FontDef>> {
    fonts().get(&id).cloned()
}

fn fallback_font() -> Arc<FontDef> {
    Arc::new(FontDef {
        id: 1,
        name: "Times New Roman".into(),
        glyphs: Vec::new(),
        codes: Vec::new(),
        advances: Vec::new(),
        ascent: 800,
        descent: 200,
        leading: 0,
        em: 1024,
        bold: false,
        italic: false,
    })
}

/// Pick one of the twelve built-in outline fonts by family base id (1 = serif,
/// 9 = sans, 17 = typewriter) and style. Falls back to the regular face and
/// finally to Times Roman if an asset is missing.
pub fn builtin_styled(base_id: u16, bold: bool, italic: bool) -> Arc<FontDef> {
    let mut id = base_id;
    if bold {
        id = id.saturating_add(2);
    }
    if italic {
        id = id.saturating_add(4);
    }
    builtin_font(id)
        .or_else(|| builtin_font(base_id))
        .or_else(|| builtin_font(1))
        .unwrap_or_else(fallback_font)
}
