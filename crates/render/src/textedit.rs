//! Dynamic EditText support: text storage, layout/line-breaking, cursor and
//! selection geometry, keyboard editing and mouse hit testing.
//!

use crate::fonts::resolve_edit_font;
use crate::geom::{SPoint, SRect};
use crate::swf::{Character, EditTextDef, FontDef};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

pub const CR: u16 = 13;
pub const LF: u16 = 10;
pub const PASSWORD_CHAR: u16 = b'*' as u16;
pub const INVALID_GLYPH: u16 = 0xFFFF;

#[derive(Clone, Debug)]
pub struct EditState {
    pub text: Vec<u16>,
    pub sel_start: usize,
    pub sel_end: usize,
    pub hscroll: i32,
    pub vscroll: usize,
    pub selecting: bool,
    pub mouse_down: bool,
    pub at_line_end: bool,
    pub click_time: f64,
    pub click_pos: (i32, i32),
    pub insert_mode: bool,
    pub var_synced: bool,
}

impl EditState {
    pub fn new(def: &EditTextDef) -> Self {
        Self {
            text: string_to_text(&def.initial_text),
            sel_start: 0,
            sel_end: 0,
            hscroll: 0,
            vscroll: 0,
            selecting: false,
            mouse_down: false,
            at_line_end: false,
            click_time: -1e9,
            click_pos: (i32::MIN, i32::MIN),
            insert_mode: true,
            var_synced: false,
        }
    }

    pub fn text_string(&self) -> String {
        text_to_string(&self.text)
    }

    pub fn set_text(&mut self, text: Vec<u16>) {
        self.text = text;
        let len = self.text.len();
        if self.sel_start > len {
            self.sel_start = len;
        }
        if self.sel_end > len {
            self.sel_end = len;
        }
        self.at_line_end = false;
        self.hscroll = 0;
        self.vscroll = 0;
    }

    pub fn selection_range(&self) -> (usize, usize) {
        if self.sel_start <= self.sel_end {
            (self.sel_start, self.sel_end)
        } else {
            (self.sel_end, self.sel_start)
        }
    }

    pub fn has_selection(&self) -> bool {
        self.sel_start != self.sel_end
    }

    pub fn clear_selection(&mut self) {
        self.sel_start = 0;
        self.sel_end = 0;
    }

    pub fn select_all(&mut self) {
        self.sel_start = self.text.len();
        self.sel_end = 0;
        self.hscroll = 0;
    }

    pub fn selected_string(&self) -> String {
        let (a, b) = self.selection_range();
        if a >= b {
            return String::new();
        }
        text_to_string(&self.text[a..b])
    }

    pub fn delete_selection(&mut self) -> bool {
        let (a, b) = self.selection_range();
        if a == b {
            return false;
        }
        self.text.drain(a..b);
        self.sel_start = a;
        self.sel_end = a;
        self.at_line_end = false;
        true
    }

    pub fn backspace(&mut self) -> bool {
        if self.has_selection() {
            return self.delete_selection();
        }
        if self.sel_end > 0 {
            let p = self.sel_end - 1;
            self.text.remove(p);
            self.sel_end = p;
            self.sel_start = p;
            self.at_line_end = false;
            true
        } else {
            false
        }
    }

    pub fn delete_forward(&mut self) -> bool {
        if self.has_selection() {
            return self.delete_selection();
        }
        if self.sel_end < self.text.len() {
            self.text.remove(self.sel_end);
            self.sel_start = self.sel_end;
            self.at_line_end = false;
            true
        } else {
            false
        }
    }

    /// Insert UTF-16 units at the cursor (respecting max length and overwrite
    /// mode). Control characters other than line breaks are dropped; characters
    /// without a glyph in the resolved font are kept and render with zero
    /// advance, matching Ruffle. Returns true if anything changed.
    pub fn insert_raw(&mut self, def: &EditTextDef, chars: &[u16]) -> bool {
        let filtered: Vec<u16> = chars
            .iter()
            .copied()
            .filter(|&code| code == CR || code == LF || (code >= 32 && code != 127))
            .collect();
        if filtered.is_empty() {
            return false;
        }
        let deleted = self.delete_selection();
        let max_len = if def.has_max && def.max_length != 0 { def.max_length as usize } else { 0 };

        if !self.insert_mode {
            // Overwrite mode: replace existing characters under the cursor.
            let mut insert_len = filtered.len();
            let write_end = self.sel_end + insert_len;
            if write_end > self.text.len() {
                if max_len != 0 && write_end > max_len {
                    if max_len <= self.sel_end {
                        return deleted;
                    }
                    insert_len = max_len - self.sel_end;
                }
                let new_len = self.sel_end + insert_len;
                self.text.resize(new_len, 0);
            }
            insert_len = insert_len.min(filtered.len());
            for (i, &c) in filtered[..insert_len].iter().enumerate() {
                self.text[self.sel_end + i] = c;
            }
            self.sel_start += insert_len;
            self.sel_end += insert_len;
            self.at_line_end = false;
            return true;
        }

        // Insert mode
        let mut insert_len = filtered.len();
        if max_len != 0 && self.text.len() + insert_len > max_len {
            if max_len <= self.text.len() {
                return deleted;
            }
            insert_len = max_len - self.text.len();
        }
        if insert_len == 0 {
            return deleted;
        }
        let pos = self.sel_end.min(self.text.len());
        let slice: Vec<u16> = filtered[..insert_len].to_vec();
        self.text.splice(pos..pos, slice);
        self.sel_end = pos + insert_len;
        self.sel_start = self.sel_end;
        self.at_line_end = false;
        true
    }

    /// Move the caret by a direction key. `layout` must match the current
    /// text. Returns true if the visual state changed.
    pub fn nav_key(&mut self, key: EditKey, ctrl: bool, shift: bool, layout: &EditLayout) -> bool {
        let old_start = self.sel_start;
        let old_end = self.sel_end;
        let old_at_end = self.at_line_end;
        let old_h = self.hscroll;
        let old_v = self.vscroll;
        let len = layout.display.len();
        let boundary = |pos: usize, text: &[u16]| -> bool {
            if pos >= text.len() {
                return true;
            }
            let c = text[pos];
            c == b' ' as u16 || c == b'-' as u16 || c == CR || c == LF
        };
        match key {
            EditKey::Left => {
                if ctrl {
                    while self.sel_end > 0 && boundary(self.sel_end - 1, &self.text) {
                        self.sel_end -= 1;
                    }
                    while self.sel_end > 0 && !boundary(self.sel_end - 1, &self.text) {
                        self.sel_end -= 1;
                    }
                } else if self.sel_end > 0 {
                    self.sel_end -= 1;
                }
                if !shift {
                    self.sel_start = self.sel_end;
                }
                self.at_line_end = false;
            }
            EditKey::Right => {
                if ctrl {
                    while self.sel_end < len && boundary(self.sel_end, &self.text) {
                        self.sel_end += 1;
                    }
                    while self.sel_end < len && !boundary(self.sel_end, &self.text) {
                        self.sel_end += 1;
                    }
                } else if self.sel_end < len {
                    self.sel_end += 1;
                }
                if !shift {
                    self.sel_start = self.sel_end;
                }
                self.at_line_end = false;
            }
            EditKey::Up => {
                let mut pos = self.sel_end;
                if pos != 0 && self.at_line_end {
                    pos -= 1;
                }
                if pos > len {
                    pos = len;
                }
                let seg = layout.line_index_for_pos(pos);
                let col = pos.saturating_sub(layout.segments[seg].start);
                if seg > 0 {
                    let t = &layout.segments[seg - 1];
                    let tlen = t.end.saturating_sub(t.start);
                    let target = t.start + col.min(tlen);
                    if shift {
                        self.sel_end = target;
                    } else {
                        self.sel_start = target;
                        self.sel_end = target;
                    }
                } else if shift {
                    self.sel_end = 0;
                } else {
                    self.sel_start = 0;
                    self.sel_end = 0;
                }
                self.at_line_end = false;
            }
            EditKey::Down => {
                let mut pos = self.sel_end;
                if self.at_line_end && pos != 0 {
                    pos -= 1;
                }
                if pos > len {
                    pos = len;
                }
                let seg = layout.line_index_for_pos(pos);
                let col = pos.saturating_sub(layout.segments[seg].start);
                if seg + 1 < layout.segments.len() {
                    let t = &layout.segments[seg + 1];
                    let tlen = t.end.saturating_sub(t.start);
                    let target = t.start + col.min(tlen);
                    if shift {
                        self.sel_end = target;
                    } else {
                        self.sel_start = target;
                        self.sel_end = target;
                    }
                } else if shift {
                    self.sel_end = len;
                } else {
                    self.sel_start = len;
                    self.sel_end = len;
                }
                self.at_line_end = false;
            }
            EditKey::Home => {
                let mut pos = self.sel_end;
                if pos != 0 && self.at_line_end {
                    pos -= 1;
                }
                pos = pos.min(len);
                let target = if ctrl { 0 } else { layout.segments[layout.line_index_for_pos(pos)].start };
                if shift {
                    self.sel_end = target;
                } else {
                    self.sel_start = target;
                    self.sel_end = target;
                }
                self.at_line_end = false;
            }
            EditKey::End => {
                if !self.at_line_end {
                    let pos = self.sel_end.min(len);
                    let seg = layout.line_index_for_pos(pos);
                    let s = &layout.segments[seg];
                    let target = if ctrl { len } else { s.end.min(len) };
                    if !ctrl && s.wrapped && target > s.start {
                        let last = self.text.get(target - 1).copied().unwrap_or(0);
                        if last == b' ' as u16 || last == b'-' as u16 {
                            self.at_line_end = true;
                        }
                    }
                    if shift {
                        self.sel_end = target;
                    } else {
                        self.sel_start = target;
                        self.sel_end = target;
                    }
                }
            }
            EditKey::PageUp => {
                if shift {
                    self.sel_end = 0;
                } else {
                    self.sel_start = 0;
                    self.sel_end = 0;
                }
                self.at_line_end = false;
            }
            EditKey::PageDown => {
                if shift {
                    self.sel_end = len;
                } else {
                    self.sel_start = len;
                    self.sel_end = len;
                }
                self.at_line_end = false;
            }
            _ => return false,
        }
        self.sel_end = self.sel_end.min(len);
        if !shift && matches!(key, EditKey::Left | EditKey::Right | EditKey::Up | EditKey::Down | EditKey::Home | EditKey::End | EditKey::PageUp | EditKey::PageDown) {
            self.sel_start = self.sel_end;
        }
        if old_start != self.sel_start || old_end != self.sel_end || old_at_end != self.at_line_end || old_h != self.hscroll || old_v != self.vscroll {
            true
        } else {
            // Still report false only if nothing at all changed.
            false
        }
    }

    /// Find cursor position for a mouse point in local twip coordinates.
    /// Returns (cursor_index, at_line_end).
    pub fn cursor_for_local(&self, layout: &EditLayout, local: SPoint) -> (usize, bool) {
        let m = &layout.metrics;
        let geoms = layout.line_geoms(self);
        if geoms.is_empty() {
            return (self.sel_end, false);
        }
        let vis = layout.visible_lines().max(1) as i32;
        let mut lineno_rel = (local.y - m.dev_bounds.ymin) / m.line_spacing.max(1);
        if lineno_rel < 0 {
            lineno_rel = 0;
        }
        if lineno_rel > vis - 1 {
            lineno_rel = vis - 1;
        }
        let mut lineno = lineno_rel as usize + self.vscroll;
        if lineno >= geoms.len() {
            lineno = geoms.len() - 1;
        }
        let g = &geoms[lineno];
        let mut index = g.vis_start;
        let mut at_line_end = false;
        let mut found = false;
        for i in 0..g.len {
            let cw = layout.widths.get(g.vis_start + i).copied().unwrap_or(0);
            let x = g.xs[i];
            if (local.x as i64) < (x as i64 + (cw / 2) as i64) {
                index = g.vis_start + i;
                found = true;
                break;
            }
        }
        if !found {
            index = g.vis_start + g.len;
            if g.wrapped && g.len > 0 {
                let last = layout.display.get(index - 1).copied().unwrap_or(0);
                if last == b' ' as u16 || last == b'-' as u16 {
                    at_line_end = true;
                }
            }
        }
        (index.min(self.text.len()), at_line_end)
    }

    pub fn select_word_at(&mut self, pos: usize) {
        let len = self.text.len();
        let mut end = pos.min(len);
        let mut start = end;
        let is_delim = |c: u16| c == b' ' as u16 || c == b'-' as u16 || c == CR || c == LF;
        // If the caret is just after a delimiter (e.g. end of a word), also
        // include the word before it like the C++ double-click handler.
        while end < len && !is_delim(self.text[end]) {
            end += 1;
        }
        while start > 0 && !is_delim(self.text[start - 1]) {
            start -= 1;
        }
        self.sel_start = start;
        self.sel_end = end;
    }

    /// Update vscroll/hscroll so the caret stays visible after editing or
    /// navigation. Mirrors `EditText::FindCursor`.
    pub fn ensure_cursor_visible(&mut self, def: &EditTextDef, layout: &EditLayout) {
        let len = layout.display.len();
        let pos = self.sel_end.min(len);
        // Vertical scroll
        let lineno = layout.line_index_for_pos(pos);
        let visible = layout.visible_lines().max(1);
        if self.vscroll > lineno {
            self.vscroll = lineno;
        } else if lineno.saturating_sub(self.vscroll) >= visible {
            self.vscroll = lineno - visible + 1;
        }
        let max_v = layout.max_vscroll();
        if self.vscroll > max_v {
            self.vscroll = max_v;
        }
        // Horizontal scroll (only when not word-wrapping)
        if def.word_wrap {
            self.hscroll = 0;
            return;
        }
        let seg = &layout.segments[lineno];
        let line_select_index = pos.saturating_sub(seg.start);
        let m = &layout.metrics;
        if self.hscroll >= line_select_index as i32 {
            self.hscroll = line_select_index as i32;
            let mut x = m.dev_bounds.xmin;
            let target = m.dev_bounds.xmin + (m.dev_bounds.xmax - m.dev_bounds.xmin) / 4;
            while x < target && self.hscroll > 0 {
                self.hscroll -= 1;
                let idx = seg.start + self.hscroll as usize;
                x += layout.widths.get(idx).copied().unwrap_or(0);
            }
        } else {
            let mut x = m.dev_bounds.xmin;
            for i in (self.hscroll as usize)..line_select_index {
                x += layout.widths.get(seg.start + i).copied().unwrap_or(0);
            }
            let mut guard = 0;
            while x > m.dev_bounds.xmax && guard < 100000 {
                guard += 1;
                let idx = seg.start + self.hscroll as usize;
                let w = layout.widths.get(idx).copied().unwrap_or(0);
                if w <= 0 {
                    if (self.hscroll as usize) >= line_select_index {
                        break;
                    }
                }
                x -= w;
                self.hscroll += 1;
                if (self.hscroll as usize) >= line_select_index {
                    break;
                }
            }
        }
        if self.hscroll < 0 {
            self.hscroll = 0;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKey {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Enter,
    Insert,
    SelectAll,
    Clear,
}

pub fn string_to_text(s: &str) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    for ch in s.chars() {
        let mut buf = [0u16; 2];
        for u in ch.encode_utf16(&mut buf) {
            out.push(*u);
        }
    }
    out
}

pub fn text_to_string(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

pub fn font_find_glyph(font: &FontDef, code: u16) -> Option<usize> {
    if !font.codes.is_empty() {
        // The code table is normally sorted; try binary search first and fall
        // back to a linear scan if it is not.
        let sorted = font.codes.windows(2).all(|w| w[0] <= w[1]);
        if sorted {
            match font.codes.binary_search(&code) {
                Ok(i) => {
                    return if i < font.glyphs.len() || font.glyphs.is_empty() { Some(i) } else { None };
                }
                Err(_) => return None,
            }
        }
        if let Some(i) = font.codes.iter().position(|&c| c == code) {
            return Some(i);
        }
        None
    } else if (code as usize) < font.glyphs.len() {
        Some(code as usize)
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub struct EditMetrics {
    pub font: Arc<FontDef>,
    pub height: i32,
    /// Glyph transform scale in 16.16 fixed point (height twips / em units).
    pub scale: i32,
    pub dev_ascent: i32,
    pub dev_descent: i32,
    pub line_spacing: i32,
    pub dev_height: i32,
    pub dev_bounds: SRect,
    pub lmargin: i32,
    pub rmargin: i32,
    pub indent: i32,
    pub leading: i32,
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub start: usize,
    pub end: usize,
    pub brk: Option<u16>,
    pub wrapped: bool,
    pub indent: i32,
}

#[derive(Clone, Debug)]
pub struct LineGeom {
    pub seg_index: usize,
    pub vis_start: usize,
    pub len: usize,
    pub xs: Vec<i32>,
    pub y: i32,
    pub wrapped: bool,
    pub brk: Option<u16>,
}

pub struct EditLayout {
    pub metrics: EditMetrics,
    /// Primary font first, then registered external fallback fonts.
    pub fonts: Vec<Arc<FontDef>>,
    pub display: Vec<u16>,
    pub glyphs: Vec<u16>,
    /// Index into fonts for each character's glyph.
    pub glyph_fonts: Vec<u16>,
    pub widths: Vec<i32>,
    pub segments: Vec<Segment>,
    pub align: u8,
    pub word_wrap: bool,
}

pub fn inset_rect(r: SRect, d: i32) -> SRect {
    if r.is_empty() {
        return r;
    }
    let mut o = SRect::new(r.xmin + d, r.ymin + d, r.xmax - d, r.ymax - d);
    if o.xmin > o.xmax || o.ymin > o.ymax {
        o = SRect::empty();
    }
    o
}

pub fn build_layout(def: &EditTextDef, state: &EditState, dictionary: &HashMap<u16, Rc<Character>>) -> EditLayout {
    let resolved = resolve_edit_font(def, dictionary);
    let font = resolved.font;
    let mut fonts: Vec<Arc<FontDef>> = Vec::with_capacity(1 + resolved.fallbacks.len());
    fonts.push(font.clone());
    fonts.extend(resolved.fallbacks);
    let height = resolved.height.max(1);
    let em = font.em.max(1) as i32;
    let scale = (((height as i64) * 65536i64) / (em as i64)) as i32;
    let dev_ascent = (font.ascent as i32).saturating_mul(height) / em;
    let dev_descent = (font.descent as i32).saturating_mul(height) / em;
    let leading = def.leading as i32;
    let mut line_spacing = dev_ascent + dev_descent + leading;
    if line_spacing <= 0 {
        line_spacing = height;
    }
    let dev_bounds = inset_rect(def.bounds, 40);
    let metrics = EditMetrics {
        font: font.clone(),
        height,
        scale,
        dev_ascent,
        dev_descent,
        line_spacing,
        dev_height: height,
        dev_bounds,
        lmargin: def.left_margin as i32,
        rmargin: def.right_margin as i32,
        indent: def.indent as i32,
        leading,
    };

    let text = &state.text;
    let n = text.len();
    let display: Vec<u16> = if def.password {
        vec![PASSWORD_CHAR; n]
    } else {
        text.clone()
    };
    let mut glyphs = vec![INVALID_GLYPH; n];
    let mut glyph_fonts = vec![0u16; n];
    let mut widths = vec![0i32; n];
    for i in 0..n {
        let code = display[i];
        if code == CR || code == LF || code == 0 {
            continue;
        }
        for (fi, f) in fonts.iter().enumerate() {
            let Some(g) = font_find_glyph(f, code) else { continue };
            if g >= 0xFFFE || g >= f.glyphs.len() {
                // A missing/empty outline in this face: try the next fallback.
                continue;
            }
            glyphs[i] = g as u16;
            glyph_fonts[i] = fi.min(u16::MAX as usize) as u16;
            let fem = f.em.max(1) as i32;
            let adv_u = f.advances.get(g).copied().unwrap_or((fem / 2) as u16) as i32;
            widths[i] = (adv_u.saturating_mul(height)) / fem;
            break;
        }
    }
    let box_w = metrics.dev_bounds.xmax - metrics.dev_bounds.xmin;
    let box_h = metrics.dev_bounds.ymax - metrics.dev_bounds.ymin;
    if box_w <= 0 || box_h <= 0 {
        // Degenerate bounds still allow layout (non-wrapping, unwrapped).
    }
    let width_avail = box_w - metrics.lmargin - metrics.rmargin;

    let mut segments: Vec<Segment> = Vec::new();
    if n == 0 {
        segments.push(Segment {
            start: 0,
            end: 0,
            brk: None,
            wrapped: false,
            indent: metrics.indent,
        });
    } else {
        let mut ls = 0usize;
        let mut wants_indent = true;
        loop {
            let mut le = ls;
            let mut brk: Option<u16> = None;
            while le < n {
                let c = display[le];
                if c == CR || c == LF {
                    brk = Some(c);
                    break;
                }
                le += 1;
            }
            let first_indent = if wants_indent { metrics.indent } else { 0 };
            if !def.word_wrap {
                segments.push(Segment {
                    start: ls,
                    end: le,
                    brk,
                    wrapped: false,
                    indent: first_indent,
                });
            } else {
                let mut seg_start = ls;
                let mut x = first_indent;
                let mut current_break: Option<usize> = None;
                let mut pos = ls;
                let mut first = true;
                loop {
                    if pos >= le {
                        segments.push(Segment {
                            start: seg_start,
                            end: le,
                            brk,
                            wrapped: false,
                            indent: if first { first_indent } else { 0 },
                        });
                        break;
                    }
                    let cw = widths[pos];
                    let nx = x.saturating_add(cw);
                    if nx > width_avail {
                        // Break before the overflowing character (or after the
                        // last breakable space/hyphen), matching C++
                        // CalculateLineStarts. The overflowing character is
                        // re-laid out from x=0 on the next line.
                        let new_start = match current_break {
                            Some(cb) if cb + 1 > seg_start && cb + 1 <= pos => cb + 1,
                            _ => pos.max(seg_start + 1),
                        };
                        let new_start = new_start.min(le);
                        segments.push(Segment {
                            start: seg_start,
                            end: new_start,
                            brk: None,
                            wrapped: true,
                            indent: if first { first_indent } else { 0 },
                        });
                        seg_start = new_start;
                        pos = new_start;
                        x = 0;
                        current_break = None;
                        first = false;
                        continue;
                    }
                    x = nx;
                    let c = display[pos];
                    if c == b' ' as u16 || c == b'-' as u16 {
                        current_break = Some(pos);
                    }
                    pos += 1;
                }
            }
            if let Some(b) = brk {
                ls = le + 1;
                wants_indent = b == CR;
                if ls > n {
                    break;
                }
                if ls == n {
                    segments.push(Segment {
                        start: n,
                        end: n,
                        brk: None,
                        wrapped: false,
                        indent: if wants_indent { metrics.indent } else { 0 },
                    });
                    break;
                }
            } else {
                break;
            }
        }
    }

    EditLayout {
        metrics,
        fonts,
        display,
        glyphs,
        glyph_fonts,
        widths,
        segments,
        align: def.align,
        word_wrap: def.word_wrap,
    }
}

impl EditLayout {
    pub fn visible_lines(&self) -> usize {
        let m = &self.metrics;
        if m.line_spacing <= 0 || m.dev_bounds.is_empty() {
            return 0;
        }
        let h = m.dev_bounds.ymax - m.dev_bounds.ymin;
        let mut v = (h - m.dev_ascent) / m.line_spacing;
        if v < 0 {
            v = 0;
        }
        (v + 1) as usize
    }

    pub fn max_vscroll(&self) -> usize {
        let visible = self.visible_lines();
        let num = self.segments.len();
        if num > visible {
            num - visible
        } else {
            0
        }
    }

    pub fn line_index_for_pos(&self, pos: usize) -> usize {
        let n = self.segments.len();
        if n == 0 {
            return 0;
        }
        for i in 0..n {
            let next_start = if i + 1 < n { self.segments[i + 1].start } else { self.display.len() + 1 };
            if pos < next_start {
                return i;
            }
        }
        n - 1
    }

    pub fn line_geoms(&self, state: &EditState) -> Vec<LineGeom> {
        let m = &self.metrics;
        let mut out = Vec::with_capacity(self.segments.len());
        for (idx, seg) in self.segments.iter().enumerate() {
            let raw_len = seg.end.saturating_sub(seg.start);
            let (vis_start, len) = if state.hscroll > 0 {
                let hs = state.hscroll as usize;
                if hs > raw_len {
                    (seg.start, 0)
                } else {
                    (seg.start + hs, raw_len - hs)
                }
            } else {
                (seg.start, raw_len)
            };
            let x0 = m.dev_bounds.xmin + m.lmargin + seg.indent;
            let mut x = x0;
            let mut xs: Vec<i32> = Vec::with_capacity(len + 1);
            let mut nchars = 0usize;
            for i in 0..len {
                xs.push(x);
                let cw = self.widths.get(vis_start + i).copied().unwrap_or(0);
                if !self.word_wrap && x + cw > m.dev_bounds.xmax - m.rmargin {
                    break;
                }
                x = x.saturating_add(cw);
                nchars += 1;
            }
            if nchars == len {
                xs.push(x);
            } else {
                // Clipped early: xs already has the position for the end.
            }
            let mut off = 0i32;
            let xw = xs[nchars] - xs[0];
            let box_w = m.dev_bounds.xmax - m.dev_bounds.xmin;
            // alignment is stored on the definition, passed via closure-free field below
            let align = self.align;
            match align {
                1 => off = box_w - xw,
                2 => off = (box_w - xw) >> 1,
                _ => {}
            }
            if off != 0 {
                for v in xs.iter_mut() {
                    *v = v.saturating_add(off);
                }
            }
            let y = m.dev_bounds.ymin + (idx as i32 - state.vscroll as i32) * m.line_spacing;
            out.push(LineGeom {
                seg_index: idx,
                vis_start,
                len: nchars,
                xs,
                y,
                wrapped: seg.wrapped,
                brk: seg.brk,
            });
        }
        out
    }
}
