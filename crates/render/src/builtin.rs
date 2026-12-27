//! Built-in Latin device fonts (ported from the C++ player's `unixfonts.cpp`).
//!
//! `assets/unixfonts.z` contains twelve DefineFont2 outline fonts: Times New
//! Roman / Arial / Courier New in regular, bold, italic and bold-italic
//! variants (character ids 1..23). They back the Ruffle-style default device
//! font families (`_serif`, `_sans`, `_typewriter`) when no external SWF font
//! resource has been registered for the requested name.

use crate::swf::{parse_swf, Character, FontDef};
use std::collections::HashMap;
use std::rc::Rc;

static FONT_SWF_Z: &[u8] = include_bytes!("../../../assets/unixfonts.z");

// 懒初始化只在持锁时进行一次，之后不再改动；读路径返回 &'static
// 安全（初始化通过互斥完成 happens-before）。裸 `static mut` 并发
// 首次访问会损坏 Rc 引用计数。
static mut BUILTIN_FONTS: Option<HashMap<u16, Rc<FontDef>>> = None;
static BUILTIN_INIT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[allow(static_mut_refs)]
fn fonts() -> &'static HashMap<u16, Rc<FontDef>> {
    {
        let _g = BUILTIN_INIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let slot = unsafe { &mut *std::ptr::addr_of_mut!(BUILTIN_FONTS) };
        if slot.is_none() {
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
            *slot = Some(map);
        }
    }
    unsafe { (*std::ptr::addr_of!(BUILTIN_FONTS)).as_ref().unwrap() }
}

pub fn builtin_font(id: u16) -> Option<Rc<FontDef>> {
    fonts().get(&id).cloned()
}

fn fallback_font() -> Rc<FontDef> {
    Rc::new(FontDef {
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
pub fn builtin_styled(base_id: u16, bold: bool, italic: bool) -> Rc<FontDef> {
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
