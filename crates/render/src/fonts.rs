//! Device-font resolution and the external SWF font registry.
//!
//! Resolution follows Ruffle's model (with the extra ability to register
//! external SWF font resources):
//!
//! 1. If the EditText requests embedded outlines (`UseOutlines`) and a
//!    matching dictionary font with glyphs exists, use it.
//! 2. Otherwise resolve a device font by name:
//!    - fonts registered from external SWF resources (`rf_register_font`,
//!      e.g. `华文仿宋.swf`) match by resource/file name or by the font's
//!      internal descriptor name (`STFangsong`);
//!    - `_serif` / `_sans` / `_typewriter` and the well-known aliases used by
//!      Ruffle select one of the built-in outline fonts;
//!    - unknown names fall back to the built-in sans face (like Flash/Ruffle)
//!      and are recorded as requested font names so the web host can probe for
//!      a same-named `.swf` font resource.
//!
//! There is intentionally no bitmap fallback: characters missing from the
//! resolved outline font are still kept in the text, but render nothing with
//! zero advance (same as Ruffle).

use crate::builtin::builtin_styled;
use crate::swf::{parse_swf, Character, EditTextDef, FontDef};
use std::collections::HashMap;
use std::rc::Rc;

pub struct ResolvedFont {
    pub font: Rc<FontDef>,
    pub height: i32,
    /// Other registered external fonts tried glyph-by-glyph when the primary
    /// font has no shape for a character (e.g. 华文仿宋 as the default CJK font
    /// for EditText fields whose device font only provides Latin outlines).
    pub fallbacks: Vec<Rc<FontDef>>,
}

// 字体注册表是进程级全局状态，内部用 `Rc`（非 Send），故保持
// `static mut`，但所有访问都必须持有 REGISTRY_LOCK：并行测试里
// clear/register 与渲染读并发访问时，裸 `static mut` 会损坏 Rc
// 引用计数（曾触发 UB abort）。
static mut EXTERNAL_FONTS: Option<HashMap<String, Vec<Rc<FontDef>>>> = None;
static mut EXTERNAL_ORDER: Option<Vec<Rc<FontDef>>> = None;
static mut REQUESTED_FONTS: Option<Vec<String>> = None;
static REGISTRY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 仅测试用：注册表逻辑上是独占状态（各测试假设自己的注册唯一），
/// 并行运行时需串行化，避免 clear/register 互相干扰。
#[cfg(test)]
static FONT_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn registry_lock() -> std::sync::MutexGuard<'static, ()> {
    REGISTRY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[allow(static_mut_refs)]
fn external_slot() -> &'static mut HashMap<String, Vec<Rc<FontDef>>> {
    unsafe {
        let slot = &mut *std::ptr::addr_of_mut!(EXTERNAL_FONTS);
        if slot.is_none() {
            *slot = Some(HashMap::new());
        }
        slot.as_mut().unwrap()
    }
}

#[allow(static_mut_refs)]
fn external_order_slot() -> &'static mut Vec<Rc<FontDef>> {
    unsafe {
        let slot = &mut *std::ptr::addr_of_mut!(EXTERNAL_ORDER);
        if slot.is_none() {
            *slot = Some(Vec::new());
        }
        slot.as_mut().unwrap()
    }
}

fn external_fallback_fonts(exclude: &Rc<FontDef>) -> Vec<Rc<FontDef>> {
    let _g = registry_lock();
    external_order_slot()
        .iter()
        .filter(|f| !Rc::ptr_eq(f, exclude))
        .cloned()
        .collect()
}

fn resolved(font: Rc<FontDef>, height: i32) -> ResolvedFont {
    let fallbacks = external_fallback_fonts(&font);
    ResolvedFont { font, height, fallbacks }
}

#[allow(static_mut_refs)]
fn requests_slot() -> &'static mut Vec<String> {
    unsafe {
        let slot = &mut *std::ptr::addr_of_mut!(REQUESTED_FONTS);
        if slot.is_none() {
            *slot = Some(Vec::new());
        }
        slot.as_mut().unwrap()
    }
}

fn clean_name(name: &str) -> String {
    name.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string()
}

fn strip_swf_ext(name: &str) -> &str {
    let t = name.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    let bytes = t.as_bytes();
    if bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".swf") {
        // The suffix is ASCII, so len-4 is guaranteed to be a char boundary.
        &t[..t.len() - 4]
    } else {
        t
    }
}

fn resource_stem(name: &str) -> String {
    let s = strip_swf_ext(name);
    s.rsplit(['/', '\\']).next().unwrap_or(s).to_string()
}

pub fn normalize_font_name(name: &str) -> String {
    strip_swf_ext(name).trim().to_lowercase()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DefaultFamily {
    Sans,
    Serif,
    Typewriter,
    JapaneseGothic,
    JapaneseGothicMono,
    JapaneseMincho,
}

impl DefaultFamily {
    fn from_default_name(name: &str) -> Option<Self> {
        match name {
            "_serif" => Some(Self::Serif),
            "_sans" => Some(Self::Sans),
            "_typewriter" => Some(Self::Typewriter),
            "_ゴシック" => Some(Self::JapaneseGothic),
            "_等幅" => Some(Self::JapaneseGothicMono),
            "_明朝" => Some(Self::JapaneseMincho),
            _ => None,
        }
    }

    /// Well-known device-font aliases (Ruffle's last-resort mapping, slightly
    /// improved by matching ASCII names case-insensitively).
    fn from_alias(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "times new roman" => Some(Self::Serif),
            "arial" | "helvetica" => Some(Self::Sans),
            "consolas" | "courier" | "courier new" | "nsimsun" => Some(Self::Typewriter),
            _ => {
                if lower.contains("ming") || name.contains('明') {
                    Some(Self::JapaneseMincho)
                } else if lower.contains("gothic") || name.contains("ゴシック") {
                    Some(Self::JapaneseGothic)
                } else if lower.contains("mincho") || name.contains("明朝") {
                    Some(Self::JapaneseMincho)
                } else {
                    None
                }
            }
        }
    }

    fn builtin_base(self) -> u16 {
        match self {
            Self::Serif | Self::JapaneseMincho => 1,
            Self::Sans | Self::JapaneseGothic => 9,
            Self::Typewriter | Self::JapaneseGothicMono => 17,
        }
    }
}

fn pick_font(candidates: &[Rc<FontDef>], bold: bool, italic: bool) -> Option<Rc<FontDef>> {
    if candidates.is_empty() {
        return None;
    }
    let want = [
        (bold, italic),
        (true, true),
        (false, false),
        (!bold, !italic),
        (true, false),
        (false, true),
    ];
    for (b, i) in want {
        if let Some(f) = candidates.iter().find(|f| f.bold == b && f.italic == i) {
            return Some(f.clone());
        }
    }
    candidates.first().cloned()
}

fn lookup_external(name: &str, bold: bool, italic: bool) -> Option<Rc<FontDef>> {
    let key = normalize_font_name(name);
    if key.is_empty() {
        return None;
    }
    let _g = registry_lock();
    let list = external_slot().get(&key)?;
    pick_font(list, bold, italic)
}

fn record_request(name: &str) {
    let display = clean_name(name);
    if display.is_empty() {
        return;
    }
    let key = normalize_font_name(&display);
    let _g = registry_lock();
    let list = requests_slot();
    if !list.iter().any(|s| normalize_font_name(s) == key) {
        list.push(display);
    }
}

pub fn requested_fonts() -> Vec<String> {
    let _g = registry_lock();
    requests_slot().clone()
}

pub fn reset_requests() {
    let _g = registry_lock();
    requests_slot().clear();
}

/// Register fonts from an SWF font resource. `resource_name` is normally the
/// SWF file stem (e.g. `华文仿宋` for `华文仿宋.swf`); each font's internal
/// descriptor name is registered as an alias too. Returns the number of
/// outline fonts found.
pub fn register_font_swf(resource_name: &str, data: &[u8]) -> Result<usize, String> {
    let swf = parse_swf(data).map_err(|e| format!("解析字体 SWF 失败: {e}"))?;
    let mut fonts: Vec<(u16, Rc<FontDef>)> = Vec::new();
    for (id, ch) in swf.dictionary.iter() {
        if let Character::Font(f) = &**ch {
            if f.glyphs.is_empty() {
                continue;
            }
            fonts.push((*id, f.clone()));
        }
    }
    if fonts.is_empty() {
        return Err("SWF 中没有可用的矢量字体轮廓 (DefineFont2/3)".into());
    }
    fonts.sort_by_key(|(id, _)| *id);

    let stem = resource_stem(resource_name);
    let mut aliases: HashMap<String, Vec<Rc<FontDef>>> = HashMap::new();
    for (_, font) in &fonts {
        let mut keys: Vec<String> = Vec::new();
        if !stem.is_empty() {
            keys.push(stem.clone());
        }
        let internal = clean_name(&font.name);
        if !internal.is_empty() {
            keys.push(internal);
        }
        for k in keys {
            let key = normalize_font_name(&k);
            if key.is_empty() {
                continue;
            }
            let list = aliases.entry(key).or_default();
            if !list.iter().any(|existing| Rc::ptr_eq(existing, font)) {
                list.push(font.clone());
            }
        }
    }
    let _g = registry_lock();
    {
        let map = external_slot();
        for (key, list) in aliases {
            map.insert(key, list);
        }
    }
    {
        let order = external_order_slot();
        for (_, font) in &fonts {
            if !order.iter().any(|existing| Rc::ptr_eq(existing, font)) {
                order.push(font.clone());
            }
        }
    }
    Ok(fonts.len())
}

pub fn clear_fonts() {
    let _g = registry_lock();
    external_slot().clear();
    external_order_slot().clear();
}

pub fn registered_font_count() -> usize {
    let _g = registry_lock();
    let map = external_slot();
    let mut seen: Vec<usize> = Vec::new();
    for list in map.values() {
        for f in list {
            let p = Rc::as_ptr(f) as usize;
            if !seen.contains(&p) {
                seen.push(p);
            }
        }
    }
    seen.len()
}

fn find_embedded_by_name(
    dictionary: &HashMap<u16, Rc<Character>>,
    name: &str,
    bold: bool,
    italic: bool,
) -> Option<Rc<FontDef>> {
    let key = normalize_font_name(name);
    if key.is_empty() {
        return None;
    }
    let mut matches: Vec<(u16, Rc<FontDef>)> = Vec::new();
    for (id, ch) in dictionary.iter() {
        if let Character::Font(f) = &**ch {
            if !f.glyphs.is_empty() && normalize_font_name(&f.name) == key {
                matches.push((*id, f.clone()));
            }
        }
    }
    matches.sort_by_key(|(id, _)| *id);
    let list: Vec<Rc<FontDef>> = matches.into_iter().map(|(_, f)| f).collect();
    pick_font(&list, bold, italic)
}

/// Resolve the outline font used to draw an EditText field.
pub fn resolve_edit_font(def: &EditTextDef, dictionary: &HashMap<u16, Rc<Character>>) -> ResolvedFont {
    let height = if def.font_height > 0 { def.font_height as i32 } else { 360 };

    let referenced: Option<Rc<FontDef>> = def.font_id.and_then(|fid| {
        if fid == 0 {
            return None;
        }
        dictionary.get(&fid).and_then(|ch| match &**ch {
            Character::Font(f) => Some(f.clone()),
            _ => None,
        })
    });

    // Ruffle: font_class wins over the referenced font descriptor name; with
    // neither, the default is Times New Roman.
    let font_class = def.font_class.as_deref().map(clean_name).filter(|s| !s.is_empty());
    let ref_name = referenced.as_ref().map(|f| clean_name(&f.name)).filter(|s| !s.is_empty());
    let requested_name = font_class
        .or(ref_name)
        .unwrap_or_else(|| "Times New Roman".to_string());

    let bold = referenced.as_ref().map(|f| f.bold).unwrap_or(false);
    let italic = referenced.as_ref().map(|f| f.italic).unwrap_or(false);

    // 1. Embedded outlines when requested and available.
    if def.use_outlines {
        if let Some(f) = referenced.as_ref() {
            if !f.glyphs.is_empty() {
                return resolved(f.clone(), height);
            }
        }
        if let Some(f) = find_embedded_by_name(dictionary, &requested_name, bold, italic) {
            return resolved(f, height);
        }
    }

    // 2. Device font by name. Multiple comma-separated names are supported
    // (Flash/Ruffle trim only around commas).
    let is_list = requested_name.contains(',');
    let candidates: Vec<&str> = requested_name.split(',').collect();
    for raw in candidates.iter() {
        let cand = if is_list { raw.trim() } else { *raw };
        if cand.is_empty() {
            continue;
        }
        if let Some(f) = lookup_external(cand, bold, italic) {
            return resolved(f, height);
        }
        // Remember the requested name so the host can look for a same-named
        // `.swf` font resource (e.g. 华文仿宋.swf) and register it later.
        record_request(cand);
        if let Some(fam) = DefaultFamily::from_default_name(cand).or_else(|| DefaultFamily::from_alias(cand)) {
            return resolved(builtin_styled(fam.builtin_base(), bold, italic), height);
        }
    }

    // Unknown device font: Flash/Ruffle fall back to sans.
    resolved(builtin_styled(DefaultFamily::Sans.builtin_base(), bold, italic), height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{SRect, STransform};
    use crate::shapes::{build_edit_text_object, BuildCtx, ObjectCache};
    use crate::swf::EditTextDef;
    use crate::textedit::EditState;
    use std::collections::HashMap;

    const SIMSUN_SWF: &[u8] = include_bytes!("../../../web/fonts/宋体.swf");

    fn edit_def(font_class: &str) -> EditTextDef {
        EditTextDef {
            id: 0,
            bounds: SRect::new(0, 0, 8000, 2000),
            font_id: None,
            font_class: Some(font_class.to_string()),
            font_height: 360,
            text_color: 0,
            align: 0,
            left_margin: 0,
            right_margin: 0,
            indent: 0,
            leading: 0,
            variable_name: String::new(),
            initial_text: String::new(),
            has_text: true,
            word_wrap: false,
            multiline: false,
            password: false,
            border: false,
            no_select: true,
            read_only: true,
            was_static: false,
            auto_size: false,
            use_outlines: false,
            has_layout: true,
            has_max: false,
            max_length: 0,
            html: false,
            advanced_rendering: false,
            grid_fit: 0,
            thickness: 0.0,
            sharpness: 0.0,
        }
    }

    fn def(font_class: &str, text: &str) -> EditTextDef {
        EditTextDef {
            id: 0,
            bounds: SRect::new(0, 0, 12000, 3000),
            font_id: None,
            font_class: Some(font_class.to_string()),
            font_height: 360,
            text_color: 0xFF00_0000,
            align: 0,
            left_margin: 0,
            right_margin: 0,
            indent: 0,
            leading: 0,
            variable_name: String::new(),
            initial_text: text.to_string(),
            has_text: true,
            word_wrap: false,
            multiline: false,
            password: false,
            border: false,
            no_select: true,
            read_only: true,
            was_static: false,
            auto_size: false,
            use_outlines: false,
            has_layout: true,
            has_max: false,
            max_length: 0,
            html: false,
            advanced_rendering: false,
            grid_fit: 0,
            thickness: 0.0,
            sharpness: 0.0,
        }
    }

    fn edge_count(font_class: &str, text: &str) -> usize {
        let d = def(font_class, text);
        let dict0: HashMap<u16, Rc<Character>> = HashMap::new();
        let resolved = resolve_edit_font(&d, &dict0);
        let st = EditState::new(&d);
        let dict: HashMap<u16, Rc<Character>> = HashMap::new();
        let mut bitmaps: HashMap<u16, Option<Rc<crate::bitmap::BitmapData>>> = HashMap::new();
        let mut ctx = BuildCtx {
            dictionary: &dict,
            bitmaps: &mut bitmaps,
            jpeg_tables: &[],
            antialias: true,
        };
        let mut cache = ObjectCache::new();
        build_edit_text_object(&mut ctx, &mut cache, &d, &STransform::identity(), 0, &st, false, false);
        cache.edges.len()
    }

    #[test]
    fn simsun_swf_registers_resolves_and_renders() {
        let _g = super::FONT_TEST_LOCK.lock().unwrap();
        clear_fonts();
        let n = register_font_swf("宋体", SIMSUN_SWF).expect("宋体.swf 应可注册");
        assert_eq!(n, 1);
        let dict: HashMap<u16, Rc<Character>> = HashMap::new();
        for name in ["宋体", "SimSun", "simsun"] {
            let resolved = resolve_edit_font(&edit_def(name), &dict);
            assert_eq!(resolved.font.name, "SimSun", "name={name}");
            assert_eq!(resolved.font.em, 1024);
            assert!(resolved.font.ascent > 0 && resolved.font.descent > 0);
            for code in [0x41u16, 0x30, 0x4E2D, 0x6587, 0xFF0C, 0x3002] {
                let g = crate::textedit::font_find_glyph(&resolved.font, code)
                    .unwrap_or_else(|| panic!("{name} 缺字形 U+{code:04X}"));
                assert!(!resolved.font.glyphs[g].is_empty(), "{name} U+{code:04X} 无轮廓");
            }
        }
        // 字形轮廓应真正产生绘制边（直接与经 Arial 回退两条路径）。
        assert!(edge_count("宋体", "中文测试") > 100);
        assert!(edge_count("Arial", "中文测试") > 100);
        assert!(edge_count("宋体", "Hello 123") > 20);
        clear_fonts();
    }
}

#[cfg(test)]
mod glyph_bbox_tests {
    use super::*;
    use crate::geom::{SRect, STransform};
    use crate::shapes::{build_edit_text_object, BuildCtx, ObjectCache};
    use crate::swf::EditTextDef;
    use crate::textedit::EditState;
    use std::collections::HashMap;

    const SONGTI_SWF: &[u8] = include_bytes!("../../../web/fonts/宋体.swf");
    const FANGSONG_SWF: &[u8] = include_bytes!("../../../web/fonts/华文仿宋.swf");

    fn wen_edges(font_class: &str) {
        let d = EditTextDef {
            id: 0,
            bounds: SRect::new(0, 0, 12000, 3000),
            font_id: None,
            font_class: Some(font_class.to_string()),
            font_height: 240,
            text_color: 0xFF00_0000,
            align: 0,
            left_margin: 0,
            right_margin: 0,
            indent: 0,
            leading: 0,
            variable_name: String::new(),
            initial_text: "文".to_string(),
            has_text: true,
            word_wrap: false,
            multiline: false,
            password: false,
            border: false,
            no_select: true,
            read_only: true,
            was_static: false,
            auto_size: false,
            use_outlines: false,
            has_layout: true,
            has_max: false,
            max_length: 0,
            html: false,
            advanced_rendering: false,
            grid_fit: 0,
            thickness: 0.0,
            sharpness: 0.0,
        };
        let st = EditState::new(&d);
        let dict: HashMap<u16, Rc<Character>> = HashMap::new();
        let mut bitmaps: HashMap<u16, Option<Rc<crate::bitmap::BitmapData>>> = HashMap::new();
        let mut ctx = BuildCtx { dictionary: &dict, bitmaps: &mut bitmaps, jpeg_tables: &[], antialias: true };
        let mut cache = ObjectCache::new();
        build_edit_text_object(&mut ctx, &mut cache, &d, &STransform::identity(), 0, &st, false, false);
        let (mut xmin, mut xmax, mut ymin, mut ymax) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for e in &cache.edges {
            for p in [e.a1, e.ctrl, e.a2] {
                xmin = xmin.min(p.x); xmax = xmax.max(p.x);
                ymin = ymin.min(p.y); ymax = ymax.max(p.y);
            }
        }
        eprintln!("{font_class} edges={} bbox x[{xmin},{xmax}] y[{ymin},{ymax}]", cache.edges.len());
        for e in &cache.edges {
            eprintln!("  a1=({},{}) ctrl=({},{}) a2=({},{}) line={} dir={} fill_rule={} contour={}",
                e.a1.x, e.a1.y, e.ctrl.x, e.ctrl.y, e.a2.x, e.a2.y, e.is_line, e.dir, e.fill_rule, e.contour);
        }
    }

    #[test]
    fn wen_rasterize_direct_fangsong() {
        let _g = super::FONT_TEST_LOCK.lock().unwrap();
        clear_fonts();
        register_font_swf("华文仿宋", FANGSONG_SWF).unwrap();
        let dark = rasterize_wen("华文仿宋");
        eprintln!("华文仿宋 direct raster dark = {dark}");
        clear_fonts();
    }

    #[test]
    fn wen_rasterize_direct() {
        let _g = super::FONT_TEST_LOCK.lock().unwrap();
        clear_fonts();
        register_font_swf("宋体", SONGTI_SWF).unwrap();
        let dark = rasterize_wen("宋体");
        eprintln!("宋体 direct raster dark = {dark}");
        clear_fonts();
    }

    fn rasterize_wen(font_class: &str) -> usize {
        rasterize_text(font_class, "文")
    }

    fn rasterize_text(font_class: &str, text: &str) -> usize {
        let d = EditTextDef {
            id: 0,
            bounds: SRect::new(0, 0, 12000, 3000),
            font_id: None,
            font_class: Some(font_class.to_string()),
            font_height: 240,
            text_color: 0xFF00_0000,
            align: 0,
            left_margin: 0,
            right_margin: 0,
            indent: 0,
            leading: 0,
            variable_name: String::new(),
            initial_text: text.to_string(),
            has_text: true,
            word_wrap: false,
            multiline: false,
            password: false,
            border: false,
            no_select: true,
            read_only: true,
            was_static: false,
            auto_size: false,
            use_outlines: false,
            has_layout: true,
            has_max: false,
            max_length: 0,
            html: false,
            advanced_rendering: false,
            grid_fit: 0,
            thickness: 0.0,
            sharpness: 0.0,
        };
        let st = EditState::new(&d);
        let dict: HashMap<u16, Rc<Character>> = HashMap::new();
        let mut bitmaps: HashMap<u16, Option<Rc<crate::bitmap::BitmapData>>> = HashMap::new();
        let mut ctx = BuildCtx { dictionary: &dict, bitmaps: &mut bitmaps, jpeg_tables: &[], antialias: true };
        let mut cache = ObjectCache::new();
        build_edit_text_object(&mut ctx, &mut cache, &d, &STransform::identity(), 0, &st, false, false);
        let mut raster = crate::raster::Raster::new(400, 300, true);
        raster.begin_paint();
        raster.add_background(0xFFFF_FFFF);
        raster.add_object(&cache, None);
        raster.paint_bits();
        let mut out = Vec::new();
        raster.export_rgba(&mut out);
        if font_class == "宋体" {
            for row in 0..20 {
                let mut line = String::new();
                for col in 0..20 {
                    let mut d = 0;
                    for dy in 0..15 {
                        for dx in 0..20 {
                            let i = ((row * 15 + dy) * 400 + col * 20 + dx) * 4;
                            if out[i] < 128 && out[i + 1] < 128 && out[i + 2] < 128 {
                                d += 1;
                            }
                        }
                    }
                    line.push(if d > 100 { '#' } else if d > 20 { '+' } else if d > 0 { '.' } else { ' ' });
                }
                eprintln!("{line}");
            }
        }
        out.chunks_exact(4).filter(|p| p[0] < 128 && p[1] < 128 && p[2] < 128).count()
    }

    #[test]
    fn simsun_single_chars_rasterize() {
        let _g = super::FONT_TEST_LOCK.lock().unwrap();
        clear_fonts();
        register_font_swf("宋体", SONGTI_SWF).unwrap();
        for ch in ['一', 'H', '口', '中', '文', '测', '试'] {
            let dark = rasterize_text("宋体", &ch.to_string());
            eprintln!("宋体 char {ch} direct dark = {dark}");
            assert!(dark < 5000, "字 {ch} 深色像素过多: {dark}");
        }
        clear_fonts();
    }

    #[test]
    fn wen_glyph_edge_bbox_simsun() {
        let _g = super::FONT_TEST_LOCK.lock().unwrap();
        clear_fonts();
        register_font_swf("宋体", SONGTI_SWF).unwrap();
        wen_edges("宋体");
        clear_fonts();
    }

    #[test]
    fn wen_glyph_edge_bbox_fangsong() {
        let _g = super::FONT_TEST_LOCK.lock().unwrap();
        clear_fonts();
        register_font_swf("华文仿宋", FANGSONG_SWF).unwrap();
        wen_edges("华文仿宋");
        clear_fonts();
    }
}
