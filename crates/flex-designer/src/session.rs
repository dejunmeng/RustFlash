//! 交互会话：选择、拖动移动、8 向手柄缩放、属性编辑、撤销/重做与 MXML 应用。
//!
//! 所有方法都由 wasm 导出层转成 `rf_designer_*` C-ABI 调用；web UI 不直接
//! 操作模型，只消费 [`Designer::state_json`] 并调用这里的行为。

use crate::catalog::{find, CatalogEntry};
use crate::json;
use crate::model::{
    clamp_widget_in_rect, is_valid_id, normalize_color_hex, parse_bool, parse_items,
    ContainerKind, DesignerDoc, Widget,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Handle {
    pub const ALL: [Handle; 8] = [
        Handle::NW,
        Handle::N,
        Handle::NE,
        Handle::E,
        Handle::SE,
        Handle::S,
        Handle::SW,
        Handle::W,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Handle::N => "n",
            Handle::NE => "ne",
            Handle::E => "e",
            Handle::SE => "se",
            Handle::S => "s",
            Handle::SW => "sw",
            Handle::W => "w",
            Handle::NW => "nw",
        }
    }
    pub fn cursor(self) -> &'static str {
        match self {
            Handle::N | Handle::S => "ns-resize",
            Handle::E | Handle::W => "ew-resize",
            Handle::NE | Handle::SW => "nesw-resize",
            Handle::NW | Handle::SE => "nwse-resize",
        }
    }
    pub fn is_corner(self) -> bool {
        matches!(self, Handle::NW | Handle::NE | Handle::SE | Handle::SW)
    }
    fn moves_left(self) -> bool {
        matches!(self, Handle::W | Handle::NW | Handle::SW)
    }
    fn moves_right(self) -> bool {
        matches!(self, Handle::E | Handle::NE | Handle::SE)
    }
    fn moves_top(self) -> bool {
        matches!(self, Handle::N | Handle::NW | Handle::NE)
    }
    fn moves_bottom(self) -> bool {
        matches!(self, Handle::S | Handle::SW | Handle::SE)
    }
    pub fn point(self, w: &Widget) -> (f32, f32) {
        match self {
            Handle::NW => (w.x, w.y),
            Handle::N => (w.x + w.width * 0.5, w.y),
            Handle::NE => (w.x + w.width, w.y),
            Handle::E => (w.x + w.width, w.y + w.height * 0.5),
            Handle::SE => (w.x + w.width, w.y + w.height),
            Handle::S => (w.x + w.width * 0.5, w.y + w.height),
            Handle::SW => (w.x, w.y + w.height),
            Handle::W => (w.x, w.y + w.height * 0.5),
        }
    }
}

const HANDLE_HIT_RADIUS: f32 = 7.0;

pub fn hit_handle(w: &Widget, px: f32, py: f32) -> Option<Handle> {
    // 角手柄优先（小尺寸控件上边手柄可能与角手柄重叠）
    for h in Handle::ALL {
        if !h.is_corner() {
            continue;
        }
        let (hx, hy) = h.point(w);
        if (px - hx).abs() <= HANDLE_HIT_RADIUS && (py - hy).abs() <= HANDLE_HIT_RADIUS {
            return Some(h);
        }
    }
    for h in Handle::ALL {
        if h.is_corner() {
            continue;
        }
        let (hx, hy) = h.point(w);
        if (px - hx).abs() <= HANDLE_HIT_RADIUS && (py - hy).abs() <= HANDLE_HIT_RADIUS {
            return Some(h);
        }
    }
    None
}

enum Drag {
    Move {
        index: usize,
        offset: (f32, f32),
        last_pointer: (f32, f32),
        before: DesignerDoc,
        moved: bool,
    },
    Resize {
        index: usize,
        handle: Handle,
        start_rect: (f32, f32, f32, f32),
        last_pointer: (f32, f32),
        before: DesignerDoc,
        moved: bool,
    },
}

impl Drag {
    fn before(&self) -> &DesignerDoc {
        match self {
            Drag::Move { before, .. } | Drag::Resize { before, .. } => before,
        }
    }
    fn moved(&self) -> bool {
        match self {
            Drag::Move { moved, .. } | Drag::Resize { moved, .. } => *moved,
        }
    }
    fn last_pointer(&self) -> (f32, f32) {
        match self {
            Drag::Move { last_pointer, .. } | Drag::Resize { last_pointer, .. } => *last_pointer,
        }
    }
}

pub struct Designer {
    pub doc: DesignerDoc,
    pub selected: Option<usize>,
    pub status: String,
    pub error: Option<String>,
    undo_stack: Vec<DesignerDoc>,
    redo_stack: Vec<DesignerDoc>,
    drag: Option<Drag>,
}

impl Default for Designer {
    fn default() -> Self {
        Self::new_demo()
    }
}

impl Designer {
    pub fn new_demo() -> Self {
        let mut s = Self::from_doc(DesignerDoc::new_demo());
        s.status = "Demo form loaded — drag components from the toolbox onto the canvas".into();
        s
    }

    pub fn new_empty() -> Self {
        let mut s = Self::from_doc(DesignerDoc::new_empty());
        s.status = "New empty form".into();
        s
    }

    fn from_doc(doc: DesignerDoc) -> Self {
        Self {
            doc,
            selected: None,
            status: String::new(),
            error: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            drag: None,
        }
    }

    pub fn reset_demo(&mut self) {
        *self = Self::new_demo();
    }

    pub fn reset_empty(&mut self) {
        *self = Self::new_empty();
    }

    const UNDO_LIMIT: usize = 64;

    fn push_undo(&mut self, before: DesignerDoc) {
        self.undo_stack.push(before);
        if self.undo_stack.len() > Self::UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.drag = None;
        let current = std::mem::replace(&mut self.doc, prev);
        self.redo_stack.push(current);
        if let Some(i) = self.selected {
            let n = self.doc.flat_count();
            if i >= n {
                self.selected = if n == 0 { None } else { Some(n - 1) };
            }
        }
        self.error = None;
        self.status = "Undo".into();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.drag = None;
        let current = std::mem::replace(&mut self.doc, next);
        self.undo_stack.push(current);
        if let Some(i) = self.selected {
            let n = self.doc.flat_count();
            if i >= n {
                self.selected = if n == 0 { None } else { Some(n - 1) };
            }
        }
        self.error = None;
        self.status = "Redo".into();
        true
    }

    pub fn select(&mut self, index: Option<i32>) -> bool {
        match index {
            Some(i) if i >= 0 && (i as usize) < self.doc.flat_count() => {
                let idx = i as usize;
                let changed = self.selected != Some(idx);
                self.selected = Some(idx);
                if let Some(w) = self.doc.widget_by_index(idx) {
                    self.status = format!(
                        "Selected {} ({})",
                        w.id,
                        w.entry().map(|e| e.label).unwrap_or(&w.tag)
                    );
                }
                self.error = None;
                changed
            }
            _ => {
                let changed = self.selected.is_some();
                self.selected = None;
                self.drag = None;
                self.status = "No selection".into();
                self.error = None;
                changed
            }
        }
    }

    pub fn add_component(&mut self, tag: &str, stage_x: f32, stage_y: f32) -> bool {
        let before = self.doc.clone();
        let target = self.doc.drop_target_at(stage_x, stage_y);
        match self
            .doc
            .add_in_container(tag, target.as_deref(), stage_x, stage_y)
        {
            Ok(idx) => {
                self.push_undo(before);
                self.selected = Some(idx);
                self.drag = None;
                if let Some(w) = self.doc.widget_by_index(idx) {
                    let label = w.entry().map(|e| e.label).unwrap_or(&w.tag);
                    self.status = format!("Added {} as {}", label, w.id);
                }
                self.error = None;
                true
            }
            Err(e) => {
                self.status = format!("Error: {e}");
                self.error = Some(e);
                false
            }
        }
    }

    pub fn delete_selected(&mut self) -> bool {
        let Some(i) = self.selected else {
            return false;
        };
        let Some(path) = self.doc.widget_path(i) else {
            self.selected = None;
            return false;
        };
        let before = self.doc.clone();
        let Some(removed) = self.doc.remove_widget_at(&path) else {
            self.selected = None;
            return false;
        };
        self.doc.reflow_all();
        self.push_undo(before);
        self.drag = None;
        let n = self.doc.flat_count();
        self.selected = if n == 0 { None } else { Some(i.min(n - 1)) };
        self.status = format!("Deleted {}", removed.id);
        self.error = None;
        true
    }

    pub fn duplicate_selected(&mut self) -> bool {
        let Some(i) = self.selected else {
            return false;
        };
        let Some(path) = self.doc.widget_path(i) else {
            return false;
        };
        let Some(original) = self.doc.widget_by_path(&path).cloned() else {
            return false;
        };
        let before = self.doc.clone();
        let mut used_ids = Vec::new();
        let Some(mut w) = clone_with_new_ids(&original, &self.doc, &mut used_ids) else {
            return false;
        };
        let new_root_id = w.id.clone();
        let parent_path = path[..path.len() - 1].to_vec();
        let sibling_index = path[path.len() - 1] + 1;
        let bounds = self.doc.parent_bounds(&path);
        w.x = self.doc.snap_value(w.x + 16.0);
        w.y = self.doc.snap_value(w.y + 16.0);
        if matches!(bounds.4, None | Some(ContainerKind::Absolute)) {
            clamp_widget_in_rect(&mut w, bounds.0, bounds.1, bounds.2, bounds.3);
        }
        let dx = w.x - original.x;
        let dy = w.y - original.y;
        for c in &mut w.children {
            DesignerDoc::translate_subtree(c, dx, dy);
        }
        let parent_opt = if parent_path.is_empty() {
            None
        } else {
            Some(parent_path.as_slice())
        };
        if !self.doc.insert_widget_at(parent_opt, sibling_index, w) {
            return false;
        }
        self.doc.reflow_all();
        let Some(idx) = self.doc.find_index(&new_root_id) else {
            return false;
        };
        self.push_undo(before);
        self.selected = Some(idx);
        self.drag = None;
        self.status = format!("Duplicated as {new_root_id}");
        self.error = None;
        true
    }

    /// 方向键微调（像素）：不做网格吸附，避免 1px 微调被拉回网格。
    pub fn nudge(&mut self, dx: f32, dy: f32) -> bool {
        let Some(i) = self.selected else {
            return false;
        };
        let Some(path) = self.doc.widget_path(i) else {
            return false;
        };
        let Some(old_w) = self.doc.widget_by_path(&path).cloned() else {
            return false;
        };
        let before_doc = self.doc.clone();
        let bounds = self.doc.parent_bounds(&path);
        let mut w = old_w.clone();
        w.x += dx;
        w.y += dy;
        if matches!(bounds.4, None | Some(ContainerKind::Absolute)) {
            clamp_widget_in_rect(&mut w, bounds.0, bounds.1, bounds.2, bounds.3);
        }
        let actual_dx = w.x - old_w.x;
        let actual_dy = w.y - old_w.y;
        if actual_dx == 0.0 && actual_dy == 0.0 {
            return false;
        }
        for c in &mut w.children {
            DesignerDoc::translate_subtree(c, actual_dx, actual_dy);
        }
        if let Some(slot) = self.doc.widget_by_path_mut(&path) {
            *slot = w;
        }
        self.doc.reflow_all();
        if self.doc == before_doc {
            return false;
        }
        let id = self
            .doc
            .widget_by_path(&path)
            .map(|w| w.id.clone())
            .unwrap_or_default();
        self.push_undo(before_doc);
        self.status = format!("Moved {id}");
        self.error = None;
        true
    }

    fn apply_widget_property(
        &mut self,
        w: &mut Widget,
        key: &str,
        value: &str,
        parent_w: f32,
        parent_h: f32,
    ) -> Result<(), String> {
        let entry: &'static CatalogEntry = w.entry().ok_or_else(|| format!("Unknown component tag {}", w.tag))?;
        // 兼容 MXML 属性名（label/title/searchText/selectedColor/snapInterval/stepSize）
        let key = if entry.supports_text && key == entry.text_prop {
            "text"
        } else if entry.supports_prompt && key == entry.prompt_prop {
            "prompt"
        } else if entry.supports_color && key == "selectedColor" {
            "color"
        } else if entry.supports_range && (key == "snapInterval" || key == "stepSize") {
            "stepSize"
        } else {
            key
        };
        match key {
            "id" => {
                let id = value.trim();
                if !is_valid_id(id) {
                    return Err(format!(
                        "Invalid id \"{id}\": use letters, digits, '_' or '-' (must not start with a digit)"
                    ));
                }
                if id != w.id && self.doc.id_exists(id) {
                    return Err(format!("Duplicate component id \"{id}\""));
                }
                w.id = id.to_string();
            }
            "x" | "y" => {
                let v: f32 = value
                    .trim()
                    .parse()
                    .map_err(|_| format!("{key} must be a number"))?;
                if !v.is_finite() {
                    return Err(format!("{key} must be finite"));
                }
                match key {
                    "x" => w.x = v,
                    "y" => w.y = v,
                    _ => {}
                }
            }
            "width" | "height" => {
                let raw = value.trim();
                if let Some(pct) = raw.strip_suffix('%') {
                    let percent: f32 = pct.trim().parse().map_err(|_| {
                        format!("{key} must be a number or percentage")
                    })?;
                    if !percent.is_finite() {
                        return Err(format!("{key} must be finite"));
                    }
                    if percent <= 0.0 {
                        return Err(format!("{key} must be greater than zero"));
                    }
                    let parent = if key == "width" { parent_w } else { parent_h };
                    let pixels = parent * percent / 100.0;
                    if pixels <= 0.0 || !pixels.is_finite() {
                        return Err(format!("{key} must resolve to a positive size"));
                    }
                    if key == "width" {
                        w.width = pixels;
                        w.width_percent = Some(percent);
                    } else {
                        w.height = pixels;
                        w.height_percent = Some(percent);
                    }
                } else {
                    let v: f32 = raw
                        .parse()
                        .map_err(|_| format!("{key} must be a number or percentage"))?;
                    if !v.is_finite() {
                        return Err(format!("{key} must be finite"));
                    }
                    if v <= 0.0 {
                        return Err(format!("{key} must be greater than zero"));
                    }
                    if key == "width" {
                        w.width = v;
                        w.width_percent = None;
                    } else {
                        w.height = v;
                        w.height_percent = None;
                    }
                }
            }
            "text" => {
                if !entry.supports_text {
                    return Err(format!("{} has no editable text property", entry.label));
                }
                w.text = value.to_string();
            }
            "prompt" => {
                if !entry.supports_prompt {
                    return Err(format!("{} has no editable prompt property", entry.label));
                }
                w.prompt = value.to_string();
            }
            "fontSize" => {
                if !entry.supports_font_size {
                    return Err(format!("{} has no fontSize property", entry.label));
                }
                let v: f32 = value
                    .trim()
                    .parse()
                    .map_err(|_| "fontSize must be a number".to_string())?;
                if !(6.0..=96.0).contains(&v) {
                    return Err("fontSize must be between 6 and 96".into());
                }
                w.font_size = v;
            }
            "visible" | "enabled" | "selected" => {
                let b = parse_bool(value)?;
                match key {
                    "visible" => w.visible = b,
                    "enabled" => w.enabled = b,
                    "selected" => {
                        if !entry.supports_selected {
                            return Err(format!("{} is not selectable", entry.label));
                        }
                        w.selected = b;
                    }
                    _ => {}
                }
            }
            "items" => {
                if !entry.supports_items {
                    return Err(format!("{} has no item list", entry.label));
                }
                w.items = parse_items(value);
                if w.items.is_empty() {
                    w.selected_index = 0;
                } else {
                    let max = (w.items.len() - 1) as i32;
                    w.selected_index = w.selected_index.clamp(-1, max);
                }
            }
            "selectedIndex" => {
                if !entry.supports_selected_index {
                    return Err(format!("{} has no selectedIndex property", entry.label));
                }
                let mut idx: i32 = value
                    .trim()
                    .parse()
                    .map_err(|_| "selectedIndex must be an integer".to_string())?;
                if w.items.is_empty() {
                    idx = 0;
                } else {
                    idx = idx.clamp(-1, (w.items.len() - 1) as i32);
                }
                w.selected_index = idx;
            }
            "minimum" | "maximum" | "value" | "stepSize" => {
                if !entry.supports_range {
                    return Err(format!("{} has no numeric range", entry.label));
                }
                let v: f64 = value
                    .trim()
                    .parse()
                    .map_err(|_| format!("{key} must be a number"))?;
                if !v.is_finite() {
                    return Err(format!("{key} must be finite"));
                }
                if key == "stepSize" {
                    if v <= 0.0 {
                        return Err("stepSize must be greater than zero".into());
                    }
                    w.step_size = v;
                } else {
                    match key {
                        "minimum" => {
                            w.minimum = v;
                            if w.maximum < w.minimum {
                                w.maximum = w.minimum;
                            }
                        }
                        "maximum" => {
                            w.maximum = v;
                            if w.minimum > w.maximum {
                                w.minimum = w.maximum;
                            }
                        }
                        "value" => {
                            w.value = v;
                        }
                        _ => {}
                    }
                    if w.step_size <= 0.0 {
                        w.step_size = 1.0;
                    }
                    w.value = w.value.clamp(w.minimum, w.maximum);
                }
            }
            "color" => {
                if !entry.supports_color {
                    return Err(format!("{} has no color property", entry.label));
                }
                w.color = normalize_color_hex(value)
                    .ok_or_else(|| format!("Invalid color \"{value}\" (use #rrggbb)"))?;
            }
            _ => return Err(format!("Unknown property: {key}")),
        }
        Ok(())
    }

    pub fn set_property(&mut self, key: &str, value: &str) -> bool {
        let Some(i) = self.selected else {
            let msg = "No component selected".to_string();
            self.status = msg.clone();
            self.error = Some(msg);
            return false;
        };
        let Some(path) = self.doc.widget_path(i) else {
            self.selected = None;
            let msg = "No component selected".to_string();
            self.status = msg.clone();
            self.error = Some(msg);
            return false;
        };
        let Some(current) = self.doc.widget_by_path(&path).cloned() else {
            self.selected = None;
            let msg = "No component selected".to_string();
            self.status = msg.clone();
            self.error = Some(msg);
            return false;
        };
        let before_doc = self.doc.clone();
        let mut w = current.clone();
        let bounds = self.doc.parent_bounds(&path);
        if let Err(e) = self.apply_widget_property(&mut w, key, value, bounds.2, bounds.3) {
            self.status = format!("Error: {e}");
            self.error = Some(e);
            return false;
        }
        let can_clamp = matches!(bounds.4, None | Some(ContainerKind::Absolute));
        let geometry = matches!(key, "x" | "y" | "width" | "height");
        if geometry && can_clamp {
            clamp_widget_in_rect(&mut w, bounds.0, bounds.1, bounds.2, bounds.3);
        }
        if matches!(key, "x" | "y") {
            let dx = w.x - current.x;
            let dy = w.y - current.y;
            for c in &mut w.children {
                DesignerDoc::translate_subtree(c, dx, dy);
            }
        }
        let id = w.id.clone();
        if let Some(slot) = self.doc.widget_by_path_mut(&path) {
            *slot = w;
        }
        self.doc.reflow_all();
        if self.doc == before_doc {
            self.error = None;
            return false;
        }
        self.push_undo(before_doc);
        self.status = format!("Updated {key} on {id}");
        self.error = None;
        true
    }

    pub fn set_doc_property(&mut self, key: &str, value: &str) -> bool {
        let before = self.doc.clone();
        match self.doc.set_doc_property(key, value) {
            Ok(true) => {
                self.push_undo(before);
                if let Some(i) = self.selected {
                    if i >= self.doc.flat_count() {
                        self.selected = None;
                    }
                }
                self.status = format!("Updated document {key}");
                self.error = None;
                true
            }
            Ok(false) => {
                self.error = None;
                false
            }
            Err(e) => {
                self.status = format!("Error: {e}");
                self.error = Some(e);
                false
            }
        }
    }

    pub fn apply_mxml(&mut self, src: &str) -> bool {
        match crate::mxml::parse(src, &self.doc) {
            Ok(new_doc) => {
                let before = self.doc.clone();
                if new_doc != self.doc {
                    self.push_undo(before);
                }
                self.doc = new_doc;
                self.selected = None;
                self.drag = None;
                self.status = format!("Applied MXML ({} components)", self.doc.flat_count());
                self.error = None;
                true
            }
            Err(e) => {
                self.status = format!("MXML error: {e}");
                self.error = Some(e);
                false
            }
        }
    }

    pub fn mxml(&self) -> String {
        self.doc.mxml()
    }

    pub fn clear_error(&mut self) {
        self.error = None;
    }

    pub fn pointer_down(&mut self, px: f32, py: f32) -> bool {
        self.error = None;
        // 已选中控件优先命中 8 向缩放手柄
        if let Some(i) = self.selected {
            if let Some(w) = self.doc.widget_by_index(i) {
                if w.visible {
                    if let Some(handle) = hit_handle(w, px, py) {
                        let start_rect = (w.x, w.y, w.width, w.height);
                        self.drag = Some(Drag::Resize {
                            index: i,
                            handle,
                            start_rect,
                            last_pointer: (px, py),
                            before: self.doc.clone(),
                            moved: false,
                        });
                        self.status = format!("Resizing {}", w.id);
                        return true;
                    }
                }
            }
        }
        if let Some(idx) = self.doc.hit_test(px, py) {
            let Some(w) = self.doc.widget_by_index(idx) else {
                return false;
            };
            let offset = (px - w.x, py - w.y);
            let id = w.id.clone();
            let label = w.entry().map(|e| e.label).unwrap_or(&w.tag);
            self.selected = Some(idx);
            self.drag = Some(Drag::Move {
                index: idx,
                offset,
                last_pointer: (px, py),
                before: self.doc.clone(),
                moved: false,
            });
            self.status = format!("Selected {id} ({label})");
            true
        } else if self.selected.is_some() {
            self.selected = None;
            self.drag = None;
            self.status = "No selection".into();
            true
        } else {
            false
        }
    }

    pub fn pointer_move(&mut self, px: f32, py: f32) -> bool {
        let Some(mut drag) = self.drag.take() else {
            return false;
        };
        let changed = match &mut drag {
            Drag::Move {
                index,
                offset,
                last_pointer,
                moved,
                ..
            } => {
                *last_pointer = (px, py);
                let mut changed = false;
                if let Some(path) = self.doc.widget_path(*index) {
                    if let Some(old_w) = self.doc.widget_by_path(&path).cloned() {
                        let bounds = self.doc.parent_bounds(&path);
                        let free_move = matches!(bounds.4, None | Some(ContainerKind::Absolute));
                        if free_move {
                            let mut w = old_w.clone();
                            w.x = self.doc.snap_value(px - offset.0);
                            w.y = self.doc.snap_value(py - offset.1);
                            clamp_widget_in_rect(&mut w, bounds.0, bounds.1, bounds.2, bounds.3);
                            let dx = w.x - old_w.x;
                            let dy = w.y - old_w.y;
                            if dx != 0.0 || dy != 0.0 {
                                for c in &mut w.children {
                                    DesignerDoc::translate_subtree(c, dx, dy);
                                }
                                if let Some(slot) = self.doc.widget_by_path_mut(&path) {
                                    *slot = w;
                                }
                                self.doc.reflow_all();
                                if self.doc.widget_by_path(&path) != Some(&old_w) {
                                    *moved = true;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                changed
            }
            Drag::Resize {
                index,
                handle,
                start_rect,
                last_pointer,
                moved,
                ..
            } => {
                *last_pointer = (px, py);
                let mut changed = false;
                if let Some(path) = self.doc.widget_path(*index) {
                    if let Some(old_w) = self.doc.widget_by_path(&path).cloned() {
                        let bounds = self.doc.parent_bounds(&path);
                        let free_place = matches!(bounds.4, None | Some(ContainerKind::Absolute));
                        let mut w = old_w.clone();
                        let (sx, sy, sw, sh) = *start_rect;
                        let mut left = sx;
                        let mut top = sy;
                        let mut right = sx + sw;
                        let mut bottom = sy + sh;
                        let min_w = w.entry().map(|e| e.min_width).unwrap_or(20.0);
                        let min_h = w.entry().map(|e| e.min_height).unwrap_or(12.0);
                        let px_s = self.doc.snap_value(px);
                        let py_s = self.doc.snap_value(py);
                        if handle.moves_left() {
                            left = px_s;
                            if right - left < min_w {
                                left = right - min_w;
                            }
                        }
                        if handle.moves_right() {
                            right = px_s;
                            if right - left < min_w {
                                right = left + min_w;
                            }
                        }
                        if handle.moves_top() {
                            top = py_s;
                            if bottom - top < min_h {
                                top = bottom - min_h;
                            }
                        }
                        if handle.moves_bottom() {
                            bottom = py_s;
                            if bottom - top < min_h {
                                bottom = top + min_h;
                            }
                        }
                        w.x = left;
                        w.y = top;
                        w.width = right - left;
                        w.height = bottom - top;
                        if handle.moves_left() || handle.moves_right() {
                            w.width_percent = None;
                        }
                        if handle.moves_top() || handle.moves_bottom() {
                            w.height_percent = None;
                        }
                        if free_place {
                            clamp_widget_in_rect(&mut w, bounds.0, bounds.1, bounds.2, bounds.3);
                        } else {
                            // 流式布局容器的子组件位置由容器决定，只允许改变尺寸。
                            w.x = old_w.x;
                            w.y = old_w.y;
                        }
                        let dx = w.x - old_w.x;
                        let dy = w.y - old_w.y;
                        if dx != 0.0 || dy != 0.0 {
                            for c in &mut w.children {
                                DesignerDoc::translate_subtree(c, dx, dy);
                            }
                        }
                        if w != old_w {
                            if let Some(slot) = self.doc.widget_by_path_mut(&path) {
                                *slot = w;
                            }
                            self.doc.reflow_all();
                            if self.doc.widget_by_path(&path) != Some(&old_w) {
                                *moved = true;
                                changed = true;
                            }
                        }
                    }
                }
                changed
            }
        };
        self.drag = Some(drag);
        changed
    }

    pub fn pointer_up(&mut self, px: f32, py: f32) -> bool {
        let Some(mut drag) = self.drag.take() else {
            return false;
        };
        // 若指针从未真正移动（单击选择/单击手柄），不要用抬起坐标重新吸附几何。
        // 只有已经移动过、或抬起坐标与最后一次 pointermove 不同时才补一次最终移动。
        let need_final = drag.moved() || drag.last_pointer() != (px, py);
        let changed = if need_final {
            self.drag = Some(drag);
            let ch = self.pointer_move(px, py);
            drag = self.drag.take().expect("drag active during pointer_up");
            ch
        } else {
            false
        };
        let mut reparented = false;
        let mut status_override: Option<String> = None;
        if let Drag::Move { index, .. } = &drag {
            if let Some(path) = self.doc.widget_path(*index) {
                let parent_path = path[..path.len() - 1].to_vec();
                let current_parent = if parent_path.is_empty() {
                    None
                } else {
                    Some(parent_path.clone())
                };
                let target = self.doc.drop_target_excluding(px, py, &path);
                if target != current_parent {
                    let label = self
                        .doc
                        .widget_by_path(&path)
                        .map(|w| w.id.clone())
                        .unwrap_or_default();
                    let target_label = target
                        .as_deref()
                        .and_then(|p| self.doc.widget_by_path(p))
                        .map(|w| w.id.clone());
                    if let Some(new_idx) = self.doc.move_widget_to_parent(&path, target.as_deref()) {
                        self.selected = Some(new_idx);
                        reparented = true;
                        status_override = Some(match target_label {
                            Some(tid) => format!("Moved {label} into {tid}"),
                            None => format!("Moved {label} to canvas"),
                        });
                    }
                }
            }
        }
        if drag.moved() || reparented {
            let before = drag.before().clone();
            self.push_undo(before);
            let info = status_override.or_else(|| match &drag {
                Drag::Move { index, .. } => self
                    .doc
                    .widget_by_index(*index)
                    .map(|w| format!("Moved {}", w.id)),
                Drag::Resize { index, .. } => self
                    .doc
                    .widget_by_index(*index)
                    .map(|w| format!("Resized {}", w.id)),
            });
            if let Some(info) = info {
                self.status = info;
            }
            self.error = None;
            true
        } else {
            changed
        }
    }

    /// 拖放从工具箱拖出的新组件（坐标是舞台坐标，组件居中于落点）。
    pub fn drop_component(&mut self, tag: &str, stage_x: f32, stage_y: f32) -> bool {
        self.add_component(tag, stage_x, stage_y)
    }

    /// 状态 JSON：几何摘要、选中组件完整属性、组件树平铺列表、状态/错误、可用撤销重做。
    pub fn state_json(&self) -> String {
        fn rec(
            ws: &[Widget],
            depth: usize,
            parent_flat: Option<usize>,
            counter: &mut usize,
            out: &mut Vec<String>,
        ) {
            for w in ws {
                let idx = *counter;
                *counter += 1;
                let parent_json = match parent_flat {
                    Some(p) => p.to_string(),
                    None => "null".to_string(),
                };
                out.push(format!(
                    "{{\"index\":{},\"id\":{},\"tag\":{},\"label\":{},\"className\":{},\"x\":{},\"y\":{},\"width\":{},\"height\":{},\"visible\":{},\"enabled\":{},\"container\":{},\"depth\":{},\"parentIndex\":{}}}",
                    idx,
                    json::quote(&w.id),
                    json::quote(&w.tag),
                    json::quote(w.entry().map(|e| e.label).unwrap_or(&w.tag)),
                    json::quote(w.entry().map(|e| e.class_name).unwrap_or("")),
                    json::number_f32(w.x),
                    json::number_f32(w.y),
                    json::number_f32(w.width),
                    json::number_f32(w.height),
                    json::bool_json(w.visible),
                    json::bool_json(w.enabled),
                    json::bool_json(w.is_container()),
                    depth,
                    parent_json,
                ));
                rec(&w.children, depth + 1, Some(idx), counter, out);
            }
        }
        let mut widgets = Vec::new();
        let mut counter = 0usize;
        rec(&self.doc.widgets, 0, None, &mut counter, &mut widgets);
        let flat_count = counter;
        let selected_json = match self.selected {
            Some(i) if i < flat_count => self.doc.selected_json(i),
            _ => "null".into(),
        };
        let error_json = match &self.error {
            Some(e) => json::quote(e),
            None => "null".into(),
        };
        let drag_json = match &self.drag {
            Some(Drag::Move { index, .. }) => format!(
                "{{\"kind\":\"move\",\"index\":{},\"handle\":null}}",
                index
            ),
            Some(Drag::Resize { index, handle, .. }) => format!(
                "{{\"kind\":\"resize\",\"index\":{},\"handle\":{}}}",
                index,
                json::quote(handle.name())
            ),
            None => "null".into(),
        };
        let sel_index = match self.selected {
            Some(i) if i < flat_count => i.to_string(),
            _ => "null".into(),
        };
        format!(
            concat!(
                "{{\"width\":{},\"height\":{},\"rootTag\":{},\"background\":{},\"gridSize\":{},\"showGrid\":{},\"snapToGrid\":{},",
                "\"selectedIndex\":{},\"selected\":{},\"widgets\":[{}],",
                "\"status\":{},\"error\":{},\"canUndo\":{},\"canRedo\":{},\"drag\":{}}}"
            ),
            json::number_f32(self.doc.width),
            json::number_f32(self.doc.height),
            json::quote(&self.doc.root_tag),
            json::quote(&self.doc.background),
            json::number_f32(self.doc.grid_size),
            json::bool_json(self.doc.show_grid),
            json::bool_json(self.doc.snap_to_grid),
            sel_index,
            selected_json,
            widgets.join(","),
            json::quote(&self.status),
            error_json,
            json::bool_json(self.can_undo()),
            json::bool_json(self.can_redo()),
            drag_json,
        )
    }
}

fn make_unique_id_avoiding(entry: &CatalogEntry, doc: &DesignerDoc, used: &[String]) -> String {
    for n in 1..100_000 {
        let id = format!("{}{}", entry.id_prefix, n);
        if !doc.id_exists(&id) && !used.iter().any(|u| u == &id) {
            return id;
        }
    }
    format!("item{}", doc.flat_count() + used.len() + 1)
}

fn clone_with_new_ids(
    original: &Widget,
    doc: &DesignerDoc,
    used: &mut Vec<String>,
) -> Option<Widget> {
    let entry = find(&original.tag)?;
    let new_id = make_unique_id_avoiding(entry, doc, used);
    used.push(new_id.clone());
    let mut w = original.clone();
    w.id = new_id;
    w.children.clear();
    for child in &original.children {
        w.children.push(clone_with_new_ids(child, doc, used)?);
    }
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Designer {
        Designer::new_demo()
    }

    #[test]
    fn click_without_drag_keeps_exact_geometry() {
        let mut d = Designer::new_empty();
        let mut w = Widget::from_catalog(&find("flexlib:CanvasButton").unwrap(), "odd".into());
        w.x = 13.0;
        w.y = 17.0;
        d.doc.widgets.push(w);
        assert!(d.pointer_down(23.0, 27.0));
        // 没有移动，pointer_up 不需要提交任何变化
        assert!(!d.pointer_up(23.0, 27.0));
        assert_eq!(d.selected, Some(0));
        assert_eq!((d.doc.widgets[0].x, d.doc.widgets[0].y), (13.0, 17.0));
        assert!(!d.can_undo());
        assert!(d.status.starts_with("Selected odd"));
    }

    #[test]
    fn select_move_snap_and_undo() {
        let mut d = demo();
        let idx = d.doc.find_index("canvasButton1").unwrap();
        let w = d.doc.widgets[idx].clone();
        // 点在控件左上偏内 10px，避开手柄（未选中时没有手柄）
        let sx = w.x + 30.0;
        let sy = w.y + 18.0;
        assert!(d.pointer_down(sx, sy));
        assert_eq!(d.selected, Some(idx));
        // 拖动 15,9；snap 8 => x+16? 实际计算：offset=(30,18)，新指针 +15 => x+15 -> snap 到 8 的倍数
        assert!(d.pointer_move(sx + 15.0, sy + 9.0));
        let moved = &d.doc.widgets[idx];
        let expect_x = d.doc.snap_value(w.x + 15.0);
        let expect_y = d.doc.snap_value(w.y + 9.0);
        assert_eq!((moved.x, moved.y), (expect_x, expect_y));
        assert!(d.pointer_up(sx + 15.0, sy + 9.0));
        assert!(d.can_undo());
        assert_eq!(d.doc.widgets[idx].x, expect_x);
        assert!(d.undo());
        assert_eq!(d.doc.widgets[idx], w);
        assert!(d.redo());
        assert_eq!(d.doc.widgets[idx].x, expect_x);
    }

    #[test]
    fn resize_handles_update_geometry_and_min_size() {
        let mut d = demo();
        let idx = d.doc.find_index("canvasButton1").unwrap();
        d.selected = Some(idx);
        let w = d.doc.widgets[idx].clone();
        assert_eq!(hit_handle(&w, w.x, w.y), Some(Handle::NW));
        assert_eq!(hit_handle(&w, w.x + w.width, w.y + w.height), Some(Handle::SE));
        assert_eq!(hit_handle(&w, w.x + w.width * 0.5, w.y), Some(Handle::N));
        assert!(hit_handle(&w, w.x + w.width * 0.5, w.y + w.height * 0.5).is_none());
        // 从 SE 向右下拖 24,12（落点吸附到 8px 网格）
        let target_x = d.doc.snap_value(w.x + w.width + 24.0);
        let target_y = d.doc.snap_value(w.y + w.height + 12.0);
        assert!(d.pointer_down(w.x + w.width, w.y + w.height));
        assert!(d.pointer_move(target_x, target_y));
        assert!(d.pointer_up(target_x, target_y));
        let r = d.doc.widgets[idx].clone();
        assert_eq!(r.x, w.x);
        assert_eq!(r.y, w.y);
        assert_eq!(r.width, target_x - w.x);
        assert_eq!(r.height, target_y - w.y);
        // 拖到极小值，受 min_size 限制
        d.selected = Some(idx);
        assert!(d.pointer_down(r.x + r.width, r.y + r.height));
        assert!(d.pointer_move(r.x - 50.0, r.y - 50.0));
        assert!(d.pointer_up(r.x - 50.0, r.y - 50.0));
        let m = &d.doc.widgets[idx];
        assert!(m.width >= 60.0);
        assert!(m.height >= 24.0);
    }

    #[test]
    fn properties_validation_and_range_clamping() {
        let mut d = demo();
        assert!(d.add_component("mx:ComboBox", 400.0, 400.0));
        let idx = d.selected.unwrap();
        assert!(d.set_property("id", "colorBox"));
        assert_eq!(d.doc.widgets[idx].id, "colorBox");
        assert!(!d.set_property("id", "1bad"));
        assert!(d.error.as_ref().unwrap().contains("Invalid id"));
        assert_eq!(d.doc.widgets[idx].id, "colorBox");
        assert!(d.set_property("items", "Red\nGreen\nBlue"));
        assert_eq!(d.doc.widgets[idx].items.len(), 3);
        assert!(d.set_property("selectedIndex", "2"));
        assert_eq!(d.doc.widgets[idx].selected_index, 2);
        // 越界索引夹紧到 2，与当前值相同，因此不产生新变更
        assert!(!d.set_property("selectedIndex", "99"));
        assert_eq!(d.doc.widgets[idx].selected_index, 2);
        assert!(d.set_property("x", "5000"));
        assert!(d.doc.widgets[idx].x <= d.doc.width - d.doc.widgets[idx].width);
        assert!(!d.set_property("width", "-4"));
        assert!(d.error.as_ref().unwrap().contains("greater than zero"));
        assert!(!d.set_property("bogus", "1"));
        assert!(d.error.as_ref().unwrap().contains("Unknown property"));

        let sidx = d.doc.find_index("hSlider1").unwrap();
        assert!(d.select(Some(sidx as i32)));
        assert!(d.set_property("minimum", "20"));
        assert!(d.set_property("maximum", "10"));
        // maximum < minimum 会把 minimum 收到 maximum，并夹紧 value
        assert_eq!(d.doc.widgets[sidx].minimum, 10.0);
        assert_eq!(d.doc.widgets[sidx].value, 10.0);
        assert!(d.set_property("maximum", "50"));
        assert!(d.set_property("value", "999"));
        assert_eq!(d.doc.widgets[sidx].value, 50.0);
        assert!(d.set_property("stepSize", "2"));
        assert!(!d.set_property("selectedIndex", "0"));
        assert!(d.error.as_ref().unwrap().contains("selectedIndex"));

        let cidx = d.doc.find_index("checkBox1").unwrap();
        assert!(d.select(Some(cidx as i32)));
        assert!(d.set_property("selected", "false"));
        assert!(!d.doc.widgets[cidx].selected);
        assert!(!d.set_property("prompt", "x"));
    }

    #[test]
    fn add_duplicate_delete_nudge_and_doc_props() {
        let mut d = Designer::new_empty();
        assert!(d.add_component("flexlib:CanvasButton", 200.0, 150.0));
        let idx = d.selected.unwrap();
        let id1 = d.doc.widgets[idx].id.clone();
        assert!(d.duplicate_selected());
        let idx2 = d.selected.unwrap();
        assert_ne!(d.doc.widgets[idx2].id, id1);
        let before = d.doc.widgets[idx2].clone();
        assert!(d.nudge(3.0, 0.0));
        assert_eq!(d.doc.widgets[idx2].x, before.x + 3.0);
        assert!(d.delete_selected());
        assert_eq!(d.doc.widgets.len(), 1);
        assert!(d.doc.set_doc_property("width", "640").unwrap());
        assert_eq!(d.doc.width, 640.0);
        assert!(d.set_doc_property("showGrid", "false"));
        assert!(!d.doc.show_grid);
        assert!(d.set_doc_property("background", "#000"));
        assert_eq!(d.doc.background, "#000000");
        assert!(!d.set_doc_property("background", "notacolor"));
        assert_eq!(d.doc.background, "#000000");
    }

    #[test]
    fn apply_mxml_rejects_errors_and_commits_valid_text() {
        let mut d = Designer::new_empty();
        assert!(!d.apply_mxml("<mx:Application><mx:Unknown/></mx:Application>"));
        assert!(d.error.is_some());
        let src = r##"<mx:Application width="640" height="420" backgroundColor="#101820">
            <mx:Canvas id="designSurface" width="100%" height="100%">
                <mx:Button id="go" x="40" y="60" width="120" height="32" label="Go" fontSize="14"/>
                <flexlib:CanvasButton id="cb" x="200" y="60" width="140" height="36" label="Canvas"/>
            </mx:Canvas>
        </mx:Application>"##;
        assert!(d.apply_mxml(src));
        assert_eq!(d.doc.widgets.len(), 2);
        assert_eq!(d.doc.width, 640.0);
        assert_eq!(d.doc.widgets[0].id, "go");
        assert_eq!(d.doc.widgets[1].text, "Canvas");
        assert!(d.can_undo());
        assert!(d.undo());
        assert_eq!(d.doc.background, "#f7f9fc");
    }

    #[test]
    fn drop_into_container_creates_nested_child_and_moves_with_parent() {
        let mut d = Designer::new_empty();
        assert!(d.add_component("mx:Panel", 300.0, 200.0));
        assert_eq!(d.doc.widgets.len(), 1);
        assert!(d.add_component("mx:Button", 300.0, 200.0));
        // 按钮落入 Panel 成为子组件，而不是新增顶层组件。
        assert_eq!(d.doc.widgets.len(), 1);
        assert_eq!(d.doc.widgets[0].children.len(), 1);
        assert_eq!(d.selected, Some(1));
        let mxml = d.mxml();
        let panel_pos = mxml.find("<mx:Panel").unwrap();
        let btn_pos = mxml.find("<mx:Button").unwrap();
        let close_pos = mxml.rfind("</mx:Panel>").unwrap();
        assert!(panel_pos < btn_pos && btn_pos < close_pos, "mxml: {mxml}");
        let state = d.state_json();
        assert!(state.contains("\"depth\":1"));
        assert!(state.contains("\"parentIndex\":0"));
        assert!(state.contains("\"container\":true"));

        // 点击子组件选中子组件；点击 Panel 空白处选中 Panel。
        d.selected = None;
        let (cx, cy) = {
            let c = &d.doc.widgets[0].children[0];
            (c.x + c.width * 0.5, c.y + c.height * 0.5)
        };
        assert!(d.pointer_down(cx, cy));
        assert_eq!(d.selected, Some(1));
        d.selected = None;
        let (px, py) = {
            let p = &d.doc.widgets[0];
            (p.x + 4.0, p.bottom() - 4.0)
        };
        assert!(d.pointer_down(px, py));
        assert_eq!(d.selected, Some(0));

        // 拖动容器时子组件跟随移动。
        let before_panel = d.doc.widgets[0].x;
        let before_child = d.doc.widgets[0].children[0].x;
        let header_x = d.doc.widgets[0].x + 10.0;
        let header_y = d.doc.widgets[0].y + 6.0;
        assert!(d.pointer_down(header_x, header_y));
        assert!(d.pointer_move(header_x + 16.0, header_y + 8.0));
        assert!(d.pointer_up(header_x + 16.0, header_y + 8.0));
        let dx = d.doc.widgets[0].x - before_panel;
        assert_ne!(dx, 0.0);
        assert_eq!(d.doc.widgets[0].children[0].x - before_child, dx);

        // 复制容器会递归复制子组件并生成唯一 id。
        assert!(d.duplicate_selected());
        assert_eq!(d.doc.widgets.len(), 2);
        assert_eq!(d.doc.widgets[1].children.len(), 1);
        assert_ne!(
            d.doc.widgets[1].children[0].id,
            d.doc.widgets[0].children[0].id
        );
    }

    #[test]
    fn percentage_size_properties_roundtrip_and_pixel_input_clears_percent() {
        let mut d = Designer::new_empty();
        assert!(d.add_component("mx:Button", 200.0, 150.0));
        assert!(d.set_property("width", "50%"));
        assert!(d.set_property("height", "25%"));
        let w = &d.doc.widgets[d.selected.unwrap()];
        assert_eq!((w.width, w.height), (400.0, 150.0));
        assert_eq!((w.width_percent, w.height_percent), (Some(50.0), Some(25.0)));
        let selected = d.doc.selected_json(d.selected.unwrap());
        assert!(selected.contains("\"widthPercent\":50"));
        assert!(selected.contains("\"heightPercent\":25"));
        let text = d.mxml();
        assert!(text.contains("width=\"50%\""));
        assert!(text.contains("height=\"25%\""));

        assert!(d.set_property("width", "120"));
        let w = &d.doc.widgets[d.selected.unwrap()];
        assert_eq!(w.width, 120.0);
        assert_eq!(w.width_percent, None);
        assert_eq!(w.height_percent, Some(25.0));
        assert!(!d.set_property("width", "0%"));
        assert!(d.error.as_ref().unwrap().contains("greater than zero"));

        assert!(d.set_property("width", "50%"));
        assert!(d.set_doc_property("width", "400"));
        let w = &d.doc.widgets[d.selected.unwrap()];
        assert_eq!(w.width, 200.0);
        assert_eq!(w.width_percent, Some(50.0));
    }

    #[test]
    fn root_tag_can_be_changed_and_undone() {
        let mut d = Designer::new_empty();
        assert_eq!(d.doc.root_tag, "mx:Application");
        assert!(d.add_component("mx:Button", 200.0, 150.0));
        assert!(d.set_doc_property("rootTag", "mx:Panel"));
        assert_eq!(d.doc.root_tag, "mx:Panel");
        assert_eq!(d.doc.widgets[0].y, 24.0, "root Panel layout must be applied immediately");
        assert!(d.mxml().contains("<mx:Panel"));
        assert!(!d.set_doc_property("rootTag", "mx:Label"));
        assert!(d.error.as_ref().unwrap().contains("does not support child"));
        assert!(!d.set_doc_property("rootTag", "mx:Unknown"));
        assert!(d.undo());
        assert_eq!(d.doc.root_tag, "mx:Application");
        assert!(d.state_json().contains("\"rootTag\":\"mx:Application\""));
    }

    #[test]
    fn state_json_is_valid_shape() {
        let mut d = demo();
        let idx = d.doc.find_index("canvasButton1").unwrap();
        d.select(Some(idx as i32));
        let s = d.state_json();
        assert!(s.contains("\"selectedIndex\":"));
        assert!(s.contains("\"selected\":{"));
        assert!(s.contains("\"status\":"));
        assert!(s.contains("\"canUndo\":false"));
        assert!(s.contains("\"widgets\":["));
        assert!(s.ends_with('}'));
    }

    #[test]
    fn dragging_existing_component_into_container_reparents_it() {
        let mut d = Designer::new_empty();
        assert!(d.add_component("mx:Panel", 550.0, 350.0));
        assert!(d.add_component("mx:CanvasButton", 120.0, 120.0));
        let btn = d.doc.widget_by_index(1).unwrap().clone();
        assert_eq!(d.doc.widgets.len(), 2);
        // 拖动按钮到面板内部并松开。
        let sx = btn.x + 20.0;
        let sy = btn.y + 10.0;
        assert!(d.pointer_down(sx, sy));
        let target_x = 560.0;
        let target_y = 360.0;
        assert!(d.pointer_move(target_x, target_y));
        assert!(d.pointer_up(target_x, target_y));
        assert_eq!(d.doc.widgets.len(), 1);
        assert_eq!(d.doc.widgets[0].children.len(), 1);
        assert_eq!(d.doc.widgets[0].id, "panel1");
        assert_eq!(d.doc.widgets[0].children[0].id, "canvasButton1");
        assert_eq!(d.selected, Some(1)); // 前序：panel=0，child=1
        // 再次拖出到画布空白区域。
        let child_abs = {
            let c = &d.doc.widgets[0].children[0];
            (c.x + c.width * 0.5, c.y + c.height * 0.5)
        };
        assert!(d.pointer_down(child_abs.0, child_abs.1));
        // 流式布局中的子组件位置由父容器管理；拖动到容器外松开时重新挂载到舞台。
        d.pointer_move(80.0, 80.0);
        assert!(d.pointer_up(80.0, 80.0));
        assert_eq!(d.doc.widgets.len(), 2);
        assert_eq!(d.doc.widgets[0].children.len(), 0);
    }

    #[test]
    fn drop_outside_deselects_and_handles_roundtrip_through_mxml() {
        let mut d = Designer::new_demo();
        let idx = d.doc.find_index("panel1").unwrap();
        d.select(Some(idx as i32));
        assert!(d.pointer_down(5.0, 590.0));
        assert!(d.selected.is_none());
        // 选中的面板在 demo 中位于最右侧，拖出画布会被夹回
        assert!(d.drop_component("flexlib:PromptingTextInput", 400.0, 400.0));
        let m = d.mxml();
        assert!(m.contains("<flexlib:PromptingTextInput"));
        assert!(d.apply_mxml(&m));
        assert_eq!(d.doc.widgets.len(), 10);
    }
}
