//! flexlib.containers.AdvancedForm：`mx:Form` 扩展，提供 Reset / Undo / Redo 与校验汇总。
//!
//! 布局沿用竖向堆叠 + 标签列（见 `measure` / `update_display_list`）；
//! 数据层对照 Legacy `AdvancedForm.as`：
//! - 字段快照 `modelStack`：键 `"reset"` 为初始快照，其余为自增序号；
//! - `take_snapshot` / `do_undo` / `do_redo` / `reset_form`，边界与 Legacy 一致
//!   （`undoHistorySize` 默认 5，`undoCurrentIndex` 初值 -1，撤销守卫
//!   `index >= undoCounter - 1 - undoHistorySize && index > -2`）；
//! - 校验：`register_validator` 后 `is_valid` 先置 false，全部报告 VALID 后才为 true；
//!   `reset_values` 期间禁用校验器（Legacy 行为），恢复后不自动复算。
//!
//! 宿主在控件变化时调用 `notify_change` / `notify_focus_out` 触发快照；
//! Legacy 的键盘监听挂在 `parent` 上，Rust 侧由宿主调用 `handle_key_down`
//! （Ctrl+Z 撤销、Ctrl+Y 重做；Ctrl+Z 排除 NumericStepper 目标，与 Legacy 一致，
//! Ctrl+Y 在 Legacy 中没有该排除——保留这一不对称）。

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Px, Size, StyleValue};
use std::collections::HashMap;

pub const DEFAULT_ROW_GAP: Px = 6.0;
/// Legacy `resetSnapshotKey`。
pub const RESET_SNAPSHOT_KEY: &str = "reset";
/// Legacy 默认 `undoHistorySize`。
pub const DEFAULT_UNDO_HISTORY_SIZE: usize = 5;
/// Legacy 默认 `modelType`。
pub const DEFAULT_MODEL_TYPE: &str = "shared";

/// 表单字段种类（对应 Legacy 快照捕获的控件类型）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldKind {
    Text,
    TextArea,
    RadioButton,
    CheckBox,
    ComboBox,
    NumericStepper,
}

/// 字段值（Legacy 按控件类型分别取 `text` / `selected` / `selectedIndex` / `value`）。
#[derive(Clone, PartialEq, Debug)]
pub enum FieldValue {
    Text(String),
    Selected(bool),
    SelectedIndex(i32),
    Value(f32),
}

#[derive(Clone, Debug)]
pub struct FormField {
    pub id: String,
    pub kind: FieldKind,
    pub value: FieldValue,
}

impl FormField {
    pub fn text(id: impl Into<String>, value: impl Into<String>) -> Self {
        Self { id: id.into(), kind: FieldKind::Text, value: FieldValue::Text(value.into()) }
    }
    pub fn text_area(id: impl Into<String>, value: impl Into<String>) -> Self {
        Self { id: id.into(), kind: FieldKind::TextArea, value: FieldValue::Text(value.into()) }
    }
    pub fn check_box(id: impl Into<String>, selected: bool) -> Self {
        Self { id: id.into(), kind: FieldKind::CheckBox, value: FieldValue::Selected(selected) }
    }
    pub fn radio_button(id: impl Into<String>, selected: bool) -> Self {
        Self { id: id.into(), kind: FieldKind::RadioButton, value: FieldValue::Selected(selected) }
    }
    pub fn combo_box(id: impl Into<String>, selected_index: i32) -> Self {
        Self { id: id.into(), kind: FieldKind::ComboBox, value: FieldValue::SelectedIndex(selected_index) }
    }
    pub fn numeric_stepper(id: impl Into<String>, value: f32) -> Self {
        Self { id: id.into(), kind: FieldKind::NumericStepper, value: FieldValue::Value(value) }
    }
}

/// 校验器登记状态（Legacy `validators` 数组中的 `{reference, isValid}`）。
#[derive(Clone, Debug)]
pub struct ValidatorState {
    pub id: String,
    pub enabled: bool,
    pub is_valid: bool,
}

pub struct AdvancedForm {
    pub row_gap: Option<Px>,
    pub label_width: Px,
    pub undo_history_size: usize,
    pub model_type: String,
    pub is_valid: bool,
    /// 当前字段值（宿主维护）。
    pub fields: Vec<FormField>,
    /// 登记的校验器。
    pub validators: Vec<ValidatorState>,
    /// `modelStack`：快照键 -> (字段 id -> 值)。
    snapshots: HashMap<String, HashMap<String, FieldValue>>,
    undo_counter: usize,
    undo_current_index: i32,
    no_snapshot_flag: bool,
}

impl AdvancedForm {
    pub fn new() -> Self {
        Self {
            row_gap: None,
            label_width: 80.0,
            undo_history_size: DEFAULT_UNDO_HISTORY_SIZE,
            model_type: DEFAULT_MODEL_TYPE.to_string(),
            is_valid: true,
            fields: Vec::new(),
            validators: Vec::new(),
            snapshots: HashMap::new(),
            undo_counter: 0,
            undo_current_index: -1,
            no_snapshot_flag: false,
        }
    }

    pub fn set_undo_history_size(&mut self, size: usize) {
        self.undo_history_size = size;
    }

    /// 存储 `modelType`（Legacy setter 分支为空、从不赋值，getter 恒为 `"shared"`；
    /// Rust 侧修正为正常存储，默认仍为 `"shared"`）。
    pub fn set_model_type(&mut self, model_type: impl Into<String>) {
        self.model_type = model_type.into();
    }

    pub fn add_field(&mut self, field: FormField) {
        if let Some(existing) = self.fields.iter_mut().find(|f| f.id == field.id) {
            *existing = field;
        } else {
            self.fields.push(field);
        }
    }

    pub fn field(&self, id: &str) -> Option<&FormField> {
        self.fields.iter().find(|f| f.id == id)
    }

    pub fn field_value(&self, id: &str) -> Option<&FieldValue> {
        self.field(id).map(|f| &f.value)
    }

    pub fn set_field_value(&mut self, id: &str, value: FieldValue) -> bool {
        match self.fields.iter_mut().find(|f| f.id == id) {
            Some(f) => {
                f.value = value;
                true
            }
            None => false,
        }
    }

    /// 登记校验器（Legacy 在 `creationComplete` 时发现后 `isValid = false`，
    /// 每项 `isValid = false`）；重复登记忽略。
    pub fn register_validator(&mut self, id: impl Into<String>) {
        let id = id.into();
        if self.validators.iter().any(|v| v.id == id) {
            return;
        }
        self.validators.push(ValidatorState { id, enabled: true, is_valid: false });
        self.recompute_valid();
    }

    pub fn set_validator_valid(&mut self, id: &str, valid: bool) {
        if let Some(v) = self.validators.iter_mut().find(|v| v.id == id) {
            v.is_valid = valid;
            self.recompute_valid();
        }
    }

    pub fn validator_enabled(&self, id: &str) -> Option<bool> {
        self.validators.iter().find(|v| v.id == id).map(|v| v.enabled)
    }

    fn recompute_valid(&mut self) {
        // Legacy setValidFlag：tmpFlag 从 true 起与全部 isValid 求与（无校验器时为 true）。
        self.is_valid = self.validators.iter().all(|v| v.is_valid);
    }

    pub fn undo_counter(&self) -> usize {
        self.undo_counter
    }
    pub fn undo_current_index(&self) -> i32 {
        self.undo_current_index
    }
    pub fn snapshot_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.snapshots.keys().cloned().collect();
        keys.sort();
        keys
    }

    fn snapshot_key(counter: i32) -> String {
        if counter >= 0 {
            counter.to_string()
        } else {
            RESET_SNAPSHOT_KEY.to_string()
        }
    }

    /// Legacy `snapshotValues`：把当前全部字段值写入 `modelStack[key]`（合并写入）。
    fn snapshot_values(&mut self, key: &str) {
        let entry = self.snapshots.entry(key.to_string()).or_default();
        for f in &self.fields {
            entry.insert(f.id.clone(), f.value.clone());
        }
    }

    fn latest_snapshot(&self) -> Option<&HashMap<String, FieldValue>> {
        if self.undo_current_index > -1 {
            self.snapshots.get(&self.undo_current_index.to_string())
        } else {
            self.snapshots.get(RESET_SNAPSHOT_KEY)
        }
    }

    /// Legacy `takeSnapshot`：撤销尾巴存在时先截断，再以 `undoCounter` 为键存快照。
    pub fn take_snapshot(&mut self) {
        if self.no_snapshot_flag {
            return;
        }
        if self.undo_current_index < self.undo_counter as i32 - 1 {
            self.undo_counter = (self.undo_current_index + 1) as usize;
        }
        self.snapshot_values(&self.undo_counter.to_string());
        self.undo_current_index = self.undo_counter as i32;
        self.undo_counter += 1;
    }

    pub fn can_undo(&self) -> bool {
        let index = self.undo_current_index - 1;
        index >= self.undo_counter as i32 - 1 - self.undo_history_size as i32 && index > -2
    }

    pub fn can_redo(&self) -> bool {
        self.undo_current_index + 1 < self.undo_counter as i32
    }

    /// Legacy `doUndo`：恢复前一快照；无可撤销项时返回 false。
    pub fn do_undo(&mut self) -> bool {
        self.no_snapshot_flag = true;
        let restored = if self.can_undo() {
            self.undo_current_index -= 1;
            self.reset_values(&Self::snapshot_key(self.undo_current_index))
        } else {
            false
        };
        self.no_snapshot_flag = false;
        restored
    }

    /// Legacy `doRedo`：恢复后一快照；无可重做项时返回 false。
    pub fn do_redo(&mut self) -> bool {
        self.no_snapshot_flag = true;
        let restored = if self.can_redo() {
            self.undo_current_index += 1;
            self.reset_values(&Self::snapshot_key(self.undo_current_index))
        } else {
            false
        };
        self.no_snapshot_flag = false;
        restored
    }

    /// Legacy `resetForm`：先恢复初始快照（若已取），再清空历史并重取初始快照。
    pub fn reset_form(&mut self) {
        if self.snapshots.contains_key(RESET_SNAPSHOT_KEY) {
            self.reset_values(RESET_SNAPSHOT_KEY);
        }
        self.undo_counter = 0;
        self.undo_current_index = -1;
        self.snapshots.clear();
        self.snapshot_values(RESET_SNAPSHOT_KEY);
    }

    /// Legacy `resetValues`：禁用校验器、按快照恢复字段、重新启用校验器；
    /// 快照缺失时 Legacy 抛错，Rust 返回 false 且不改动字段。
    fn reset_values(&mut self, key: &str) -> bool {
        let Some(snapshot) = self.snapshots.get(key).cloned() else {
            return false;
        };
        for v in &mut self.validators {
            v.enabled = false;
            v.is_valid = false;
        }
        self.is_valid = false;
        for (id, value) in snapshot {
            self.set_field_value(&id, value);
        }
        for v in &mut self.validators {
            v.enabled = true;
        }
        true
    }

    /// Legacy `myKeyDownHandler`：Ctrl+Z（90）撤销（NumericStepper 目标除外），
    /// Ctrl+Y（89）重做。返回是否已处理。
    pub fn handle_key_down(&mut self, ctrl: bool, key_code: u32, target_is_stepper: bool) -> bool {
        if !ctrl {
            return false;
        }
        match key_code {
            90 if !target_is_stepper => {
                self.do_undo();
                true
            }
            89 => {
                self.do_redo();
                true
            }
            _ => false,
        }
    }

    /// Legacy `controlChange`：RadioButton 仅在被取消选中时快照，其余控件变化即快照。
    pub fn notify_change(&mut self, id: &str) {
        let radio_selected = matches!(
            self.field(id),
            Some(f) if f.kind == FieldKind::RadioButton && matches!(f.value, FieldValue::Selected(true))
        );
        if radio_selected {
            return;
        }
        if self.field(id).is_some() {
            self.take_snapshot();
        }
    }

    /// Legacy `textInputChange`：TextInput/TextArea 失焦且与最新快照不同时才快照；
    /// 无快照记录时不处理。
    pub fn notify_focus_out(&mut self, id: &str) {
        let Some(field) = self.field(id) else {
            return;
        };
        if !matches!(field.kind, FieldKind::Text | FieldKind::TextArea) {
            return;
        }
        let current = field.value.clone();
        let latest = self.latest_snapshot().and_then(|m| m.get(id).cloned());
        if let Some(prev) = latest {
            if prev != current {
                self.take_snapshot();
            }
        }
    }
}

impl Default for AdvancedForm {
    fn default() -> Self {
        Self::new()
    }
}

fn padding(ctx: &LayoutCtx, id: NodeId) -> (Px, Px, Px, Px) {
    let get = |k: &str| -> Px {
        match ctx.tree.node(id).style_overrides.get(k) {
            Some(StyleValue::Number(v)) => *v,
            _ => 0.0,
        }
    };
    (get("paddingLeft"), get("paddingTop"), get("paddingRight"), get("paddingBottom"))
}

impl Component for AdvancedForm {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.AdvancedForm"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = "AdvancedForm".to_string();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let (pl, pt, pr, pb) = padding(ctx, id);
        let gap = self.row_gap.unwrap_or(DEFAULT_ROW_GAP);
        let children = ctx.tree.node(id).children.clone();
        let mut max_w = 0.0f32;
        let mut sum_h = 0.0f32;
        let mut visible_count = 0usize;
        for c in children {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            let sz = if n.actual.w > 0.0 && n.actual.h > 0.0 {
                n.actual
            } else {
                n.explicit_or_measured()
            };
            max_w = max_w.max(sz.w + self.label_width);
            sum_h += sz.h;
            visible_count += 1;
        }
        if visible_count > 1 {
            sum_h += gap * (visible_count - 1) as f32;
        }
        Size::new(max_w + pl + pr, sum_h + pt + pb)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, _h: f32) {
        let (pl, pt, _pr, _pb) = padding(ctx, id);
        let gap = self.row_gap.unwrap_or(DEFAULT_ROW_GAP);
        let inner_w = (w - pl - self.label_width).max(0.0);
        let mut y = pt;
        for c in ctx.tree.node(id).children.clone() {
            let (include, visible, actual, pw) = {
                let n = ctx.tree.node(c);
                (n.include_in_layout, n.visible, n.actual, n.percent.w)
            };
            if !include || !visible {
                continue;
            }
            let n = ctx.tree.node_mut(c);
            if pw.is_finite() {
                n.actual.w = inner_w * pw / 100.0;
            }
            let ch = actual.h;
            // 控件列在标签列右侧
            n.pos = (pl + self.label_width, y);
            y += ch + gap;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}