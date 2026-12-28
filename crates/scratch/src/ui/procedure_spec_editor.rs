//! `ui/ProcedureSpecEditor.as` 的 Rust 移植：自定义积木（procedure）规格编辑器。
//!
//! 对话框中的内联编辑器：白色底板、紫色 `blockShape`（CmdShape）、可横向排列
//! 的标签文本片段（TextField）与参数占位（BlockArg：b/n/s）；"Options" 展开按钮；
//! 展开后显示 4 个“添加输入/标签”按钮、图标、Run without screen refresh 复选框
//! 与删除当前片段按钮。
//!
//! # 与 AS3 的差异
//! - 无 Flash 显示树 / `TextField` / 焦点：
//!   - 行内元素用 [`SpecRowElement`] 表示（`Label(SpecTextField)` 或
//!     `Arg(SpecArg)`），保留 `attached` 以复刻 `removeChild` 后由
//!     `removeDeletedElementsFromRow` 清理的行为。
//!   - 焦点用 `focus_index: Option<usize>` 模拟 `stage.focus`；
//!     `focus_change(index, focus_in)` 显式传入当前焦点，仍保留
//!     “聚焦标签文字变黑/背景变 selectedLabelColor”的绘制数据。
//!   - 假设 stage 存在：`update_delete_button()` 不再因 `stage == null` 提前返回。
//! - `BlockArg` 的字段文本与 base 宽度用 [`SpecArg`] 近似（b 额外 +8、n 额外 +3、
//!   s 额外 0；宽度 = max(14, textWidth + 6 + extra)），高度统一 15。
//! - 原版 `TextFormat` 文字度量用 `watchers::approx_text_*`。
//! - `addSpecElements` 的参数名按顺序取 `input_names[i]`（修正原反编译代码里
//!   `i` 先自增导致从第二个名字开始的顺序问题；原版编辑已有积木时并不会
//!   显示错位，这里按预期语义实现）。
//! - 展开按钮启动的 `DialogBox.fixLayout()` 记录到 `dialog_fix_layout_calls`，
//!   仅当 `in_dialog` 为 true（宿主可设置）。
//! - 无位图资源：moreButton("reveal") 占位 10×10、deleteButton("removeItem")
//!   占位 16×16、checkbox 占位 14×14；按钮图标用 `Button::set_icon` 名称与尺寸记录。

use crate::blocks::block_shape::{BlockShape, BOOLEAN_SHAPE, CMD_SHAPE, NUMBER_SHAPE, RECT_SHAPE};
use crate::css;
use crate::specs;
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};
use crate::uiwidgets::{Button, IconButton};
use crate::value::Value;
use crate::watchers::{approx_text_height, approx_text_width};

pub const LABEL_COLOR: i32 = 8_861_887;
pub const SELECTED_LABEL_COLOR: i32 = 15_705_855;
pub const REVEAL_PLACEHOLDER_SIZE: f64 = 10.0;
pub const REMOVE_PLACEHOLDER_W: f64 = 16.0;
pub const REMOVE_PLACEHOLDER_H: f64 = 16.0;
pub const CHECKBOX_PLACEHOLDER_SIZE: f64 = 14.0;
pub const ARG_HEIGHT: f64 = 15.0;

/// 对应行内的 `TextField` 片段。
#[derive(Clone, Debug, PartialEq)]
pub struct SpecTextField {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub border_color: i32,
    pub background_color: i32,
    pub background: bool,
    pub is_input: bool,
    pub selectable: bool,
    pub text_color: i32,
    pub attached: bool,
}

impl SpecTextField {
    pub fn new(text: &str) -> Self {
        let tw = approx_text_width(text, 12, false) as f64;
        let width = if !text.is_empty() { 10.0f64.max(tw + 2.0) } else { 27.0 };
        let height = approx_text_height(12) as f64 + 5.0;
        Self {
            text: text.to_string(),
            x: 0.0,
            y: 0.0,
            width,
            height,
            border_color: 0,
            background_color: LABEL_COLOR,
            background: true,
            is_input: true,
            selectable: true,
            text_color: css::WHITE,
            attached: true,
        }
    }
}

/// 对应行内的 `BlockArg`（可编辑参数占位）。
#[derive(Clone, Debug, PartialEq)]
pub struct SpecArg {
    pub arg_type: char,
    pub text: String,
    pub arg_value: Value,
    pub is_editable: bool,
    pub is_number: bool,
    pub has_field: bool,
    pub restrict: Option<String>,
    pub editing: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub shape_name: String,
    pub shape_color: u32,
    pub text_color: i32,
    pub background_color: i32,
    pub attached: bool,
}

impl SpecArg {
    pub fn new(arg_type: char, text: &str) -> Self {
        let mut a = Self {
            arg_type,
            text: String::new(),
            arg_value: Value::String(String::new()),
            is_editable: true,
            is_number: arg_type == 'n',
            has_field: true,
            restrict: if arg_type == 'n' {
                Some("0-9e.\\-".to_string())
            } else {
                None
            },
            editing: false,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: ARG_HEIGHT,
            shape_name: match arg_type {
                'b' => "BooleanShape".to_string(),
                'n' => "NumberShape".to_string(),
                _ => "RectShape".to_string(),
            },
            shape_color: 0xFF_FFFF,
            text_color: css::WHITE,
            background_color: 0,
            attached: true,
        };
        a.set_arg_value(text);
        a
    }

    fn extra_width(&self) -> f64 {
        match self.arg_type {
            'n' => 3.0,
            'b' => 8.0,
            _ => 0.0,
        }
    }

    fn recompute_width(&mut self) {
        let tw = approx_text_width(&self.text, 12, false) as f64;
        self.width = 14.0f64.max(tw + 6.0 + self.extra_width());
    }

    /// 对应 `setArgValue(value)`（文本显示与内部值）。
    pub fn set_arg_value(&mut self, text: &str) {
        self.text = text.to_string();
        self.arg_value = Value::String(text.to_string());
        self.recompute_width();
    }

    pub fn display_text(&self) -> String {
        self.text.clone()
    }

    /// 对应 `startEditing()`。
    pub fn start_editing(&mut self) {
        if self.is_editable {
            self.editing = true;
            if self.text.is_empty() {
                self.text = "  ".to_string();
            }
        }
    }
}

/// 行内元素（原版 `row` 数组里的 `TextField` 或 `BlockArg`）。
#[derive(Clone, Debug, PartialEq)]
pub enum SpecRowElement {
    Label(SpecTextField),
    Arg(SpecArg),
}

impl SpecRowElement {
    pub fn x(&self) -> f64 {
        match self {
            SpecRowElement::Label(l) => l.x,
            SpecRowElement::Arg(a) => a.x,
        }
    }
    pub fn y(&self) -> f64 {
        match self {
            SpecRowElement::Label(l) => l.y,
            SpecRowElement::Arg(a) => a.y,
        }
    }
    pub fn width(&self) -> f64 {
        match self {
            SpecRowElement::Label(l) => l.width,
            SpecRowElement::Arg(a) => a.width,
        }
    }
    pub fn height(&self) -> f64 {
        match self {
            SpecRowElement::Label(l) => l.height,
            SpecRowElement::Arg(a) => a.height,
        }
    }
    pub fn set_pos(&mut self, x: f64, y: f64) {
        match self {
            SpecRowElement::Label(l) => {
                l.x = x;
                l.y = y;
            }
            SpecRowElement::Arg(a) => {
                a.x = x;
                a.y = y;
            }
        }
    }
    pub fn is_attached(&self) -> bool {
        match self {
            SpecRowElement::Label(l) => l.attached,
            SpecRowElement::Arg(a) => a.attached,
        }
    }
    pub fn set_attached(&mut self, v: bool) {
        match self {
            SpecRowElement::Label(l) => l.attached = v,
            SpecRowElement::Arg(a) => a.attached = v,
        }
    }
}

/// 对应 `ReadStream.tokenize`（含 `%`/`?` 边界规则）。
pub fn tokenize_spec(spec: &str) -> Vec<String> {
    let chars: Vec<char> = spec.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        // skipWhiteSpace
        while i < chars.len() && (chars[i] as u32) <= 32 {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        let mut seen_percent = false;
        while i < chars.len() {
            let c = chars[i];
            if (c as u32) <= 32 {
                break;
            }
            if c == '%' {
                if i > start {
                    break;
                }
                seen_percent = true;
            }
            if c == '?' && seen_percent && i > start {
                break;
            }
            i += 1;
        }
        if i > start {
            out.push(chars[start..i].iter().collect());
        } else {
            // 理论上不会走到（'%'/'?' 也在上面推进），防止死循环
            i += 1;
        }
    }
    out
}

pub struct ProcedureSpecEditor {
    pub base_width: f64,
    pub base_height: f64,
    pub base_rect: Option<(f64, f64, f64, f64)>,
    pub block_shape: BlockShape,
    pub row: Vec<SpecRowElement>,
    pub more_label: UIPartLabel,
    pub more_button: IconButton,
    pub button_labels: Vec<UIPartLabel>,
    pub buttons: Vec<Button>,
    pub buttons_visible: bool,
    pub warp_checkbox: IconButton,
    pub warp_label: UIPartLabel,
    pub delete_button: IconButton,
    pub focus_index: Option<usize>,
    pub label_color: i32,
    pub selected_label_color: i32,
    pub in_dialog: bool,
    // 副作用记录
    pub dialog_fix_layout_calls: u32,
    pub save_needed_requests: u32,
    pub focus_requests: Vec<Option<usize>>,
    pub delete_button_clicks: u32,
    pub toggle_button_clicks: u32,
}

impl ProcedureSpecEditor {
    /// 对应 `new ProcedureSpecEditor(spec, inputNames, warpFlag)`。
    pub fn new(spec: &str, input_names: &[String], warp_flag: bool) -> Self {
        let mut more_label = Self::make_label("Options", 12.0);
        let _ = &mut more_label;
        let mut more_button = IconButton::new("toggleButtons", REVEAL_PLACEHOLDER_SIZE, REVEAL_PLACEHOLDER_SIZE, false);
        more_button.image_name = Some("reveal".to_string());
        more_button.disable_mouseover();
        let mut warp_checkbox =
            IconButton::new("", CHECKBOX_PLACEHOLDER_SIZE, CHECKBOX_PLACEHOLDER_SIZE, false);
        warp_checkbox.image_name = Some("checkbox".to_string());
        let warp_label = Self::make_label("Run without screen refresh", 14.0);
        let mut delete_button =
            IconButton::new("deleteItem", REMOVE_PLACEHOLDER_W, REMOVE_PLACEHOLDER_H, false);
        delete_button.image_name = Some("removeItem".to_string());

        let block_shape = BlockShape::new(
            CMD_SHAPE,
            specs::runtime_procedure_color() as u32,
        );
        let mut ed = Self {
            base_width: 350.0,
            base_height: 10.0,
            base_rect: None,
            block_shape,
            row: Vec::new(),
            more_label,
            more_button,
            button_labels: Vec::new(),
            buttons: Vec::new(),
            buttons_visible: false,
            warp_checkbox,
            warp_label,
            delete_button,
            focus_index: None,
            label_color: LABEL_COLOR,
            selected_label_color: SELECTED_LABEL_COLOR,
            in_dialog: false,
            dialog_fix_layout_calls: 0,
            save_needed_requests: 0,
            focus_requests: Vec::new(),
            delete_button_clicks: 0,
            toggle_button_clicks: 0,
        };
        ed.set_width_height(350, 10);
        ed.block_shape.set_width_and_top_height(100, 25, true);
        ed.add_buttons_and_labels();
        ed.add_warp_checkbox();
        ed.add_spec_elements(spec, input_names);
        ed.warp_checkbox.set_on(warp_flag);
        ed.show_buttons(false);
        ed
    }

    fn set_width_height(&mut self, param1: i32, param2: i32) {
        self.base_width = param1 as f64;
        self.base_height = param2 as f64;
        self.base_rect = Some((0.0, 0.0, param1 as f64, param2 as f64));
    }

    fn make_label(text: &str, size: f64) -> UIPartLabel {
        let fmt = css::TextFormatSpec::new(css::FONT, size, css::TEXT_COLOR, false);
        UIPart::make_label(text, &fmt, 0.0, 0.0)
    }

    /// 对应 `clearRow()`。
    pub fn clear_row(&mut self) {
        self.row.clear();
    }

    /// 对应 `addSpecElements(spec, inputNames)`。
    pub fn add_spec_elements(&mut self, spec: &str, input_names: &[String]) {
        self.clear_row();
        let tokens = tokenize_spec(spec);
        let mut i = 0usize;
        for s in tokens {
            let chars: Vec<char> = s.chars().collect();
            if chars.len() >= 2 && chars[0] == '%' {
                let arg_spec = chars[1];
                let mut arg = match arg_spec {
                    'b' => Some(self.make_boolean_arg()),
                    'n' => Some(self.make_number_arg()),
                    's' => Some(self.make_string_arg()),
                    _ => None,
                };
                if let Some(a) = arg.as_mut() {
                    let name = input_names.get(i).cloned().unwrap_or_default();
                    a.set_arg_value(&name);
                    i += 1;
                    self.add_element(SpecRowElement::Arg(a.clone()));
                }
                continue;
            }
            let append_to_prev_label = matches!(self.row.last(), Some(SpecRowElement::Label(_)));
            if append_to_prev_label {
                if let Some(SpecRowElement::Label(l)) = self.row.last_mut() {
                    l.text.push(' ');
                    l.text.push_str(&s);
                    let tw = approx_text_width(&l.text, 12, false) as f64;
                    l.width = if l.text.is_empty() { 27.0 } else { 10.0f64.max(tw + 2.0) };
                    l.height = approx_text_height(12) as f64 + 5.0;
                }
                continue;
            }
            let label = self.make_text_field(&s);
            self.add_element(SpecRowElement::Label(label));
        }
        if self.row.is_empty() || matches!(self.row.last(), Some(SpecRowElement::Arg(_))) {
            let label = self.make_text_field("");
            self.add_element_attached_only(SpecRowElement::Label(label));
        }
        self.fix_layout();
    }

    fn add_element(&mut self, mut el: SpecRowElement) {
        el.set_attached(true);
        self.row.push(el);
    }

    fn add_element_attached_only(&mut self, mut el: SpecRowElement) {
        el.set_attached(true);
        self.row.push(el);
    }

    /// 对应 `spec()`：由行内容拼回规格字符串。
    pub fn spec(&self) -> String {
        let mut out = String::new();
        for el in &self.row {
            match el {
                SpecRowElement::Label(l) => out.push_str(&l.text),
                SpecRowElement::Arg(a) => {
                    out.push('%');
                    out.push(a.arg_type);
                }
            }
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        }
        if out.ends_with(' ') {
            out.pop();
        }
        out
    }

    /// 对应 `defaultArgValues()`。
    pub fn default_arg_values(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for el in &self.row {
            if let SpecRowElement::Arg(a) = el {
                let v = match a.arg_type {
                    'b' => Value::Bool(false),
                    'n' => Value::Number(1.0),
                    's' => Value::String(String::new()),
                    _ => Value::Number(0.0),
                };
                out.push(v);
            }
        }
        out
    }

    /// 对应 `warpFlag()`。
    pub fn warp_flag(&self) -> bool {
        self.warp_checkbox.is_on()
    }

    /// 对应 `inputNames()`。
    pub fn input_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for el in &self.row {
            if let SpecRowElement::Arg(a) = el {
                out.push(a.text.clone());
            }
        }
        out
    }

    fn add_buttons_and_labels(&mut self) {
        self.button_labels = vec![
            Self::make_label("Add a number input:", 14.0),
            Self::make_label("Add a string input:", 14.0),
            Self::make_label("Add a boolean input:", 14.0),
            Self::make_label("Add label text:", 14.0),
        ];
        self.buttons = Vec::new();
        let labels = ["", "", "", "text"];
        let actions = ["appendNumber", "appendString", "appendBoolean", "appendText"];
        for (lbl, act) in labels.iter().zip(actions.iter()) {
            self.buttons.push(Button::new(*lbl, Some(*act)));
        }
        // lightGray:int 在 AS3 中未赋值（默认 0）
        let light_gray: u32 = 0;
        self.buttons[0].set_icon("NumberShape", 25.0, 14.0);
        self.buttons[0].icon_shape = Some((NUMBER_SHAPE, light_gray, 25, 14));
        self.buttons[1].set_icon("RectShape", 22.0, 14.0);
        self.buttons[1].icon_shape = Some((RECT_SHAPE, light_gray, 22, 14));
        self.buttons[2].set_icon("BooleanShape", 25.0, 14.0);
        self.buttons[2].icon_shape = Some((BOOLEAN_SHAPE, light_gray, 25, 14));
    }

    fn add_warp_checkbox(&mut self) {
        self.warp_label = Self::make_label("Run without screen refresh", 14.0);
    }

    /// 对应 `makeLabel(text, size)`（TextField，12/14 号文本色）。
    pub fn make_label_text(&mut self, text: &str, size: f64) -> UIPartLabel {
        let l = Self::make_label(text, size);
        l
    }

    /// 对应 `toggleButtons()`。
    pub fn toggle_buttons(&mut self) {
        self.toggle_button_clicks += 1;
        let vis = !self.buttons_visible;
        self.show_buttons(vis);
    }

    /// 对应 `deleteItem()`：删除当前聚焦元素；若删空则追加空标签并设宽 27。
    pub fn delete_item(&mut self) {
        self.delete_button_clicks += 1;
        if let Some(fi) = self.focus_index {
            if fi < self.row.len() {
                let before = fi as isize - 1;
                self.row[fi].set_attached(false);
                if before > -1 {
                    self.set_focus(before as usize);
                }
                self.fix_layout();
            }
        }
        if self.row.is_empty() {
            let label = self.make_text_field("");
            self.add_element(SpecRowElement::Label(label));
            if let Some(SpecRowElement::Label(l)) = self.row.first_mut() {
                l.width = 27.0;
                l.height = approx_text_height(12) as f64 + 5.0;
            }
        }
    }

    /// 对应 `showButtons(show)`。
    pub fn show_buttons(&mut self, show: bool) {
        self.buttons_visible = show;
        for l in self.button_labels.iter_mut() {
            l.visible_flag = show;
        }
        self.warp_checkbox.visible = show;
        self.warp_label.visible_flag = show;
        self.more_button.set_on(show);
        let bw = self.base_width as i32;
        self.set_width_height(bw, if show { 215 } else { 55 });
        self.delete_button.visible = show && self.row.len() > 1;
        if self.in_dialog {
            self.dialog_fix_layout_calls += 1;
        }
    }

    fn make_boolean_arg(&mut self) -> SpecArg {
        let name = self.unused_arg_name("boolean");
        SpecArg::new('b', &name)
    }

    fn make_number_arg(&mut self) -> SpecArg {
        let name = self.unused_arg_name("number");
        SpecArg::new('n', &name)
    }

    fn make_string_arg(&mut self) -> SpecArg {
        let name = self.unused_arg_name("string");
        SpecArg::new('s', &name)
    }

    /// 对应 `unusedArgName(base)`。
    pub fn unused_arg_name(&self, base: &str) -> String {
        let mut names = Vec::new();
        for el in &self.row {
            if let SpecRowElement::Arg(a) = el {
                names.push(a.text.clone());
            }
        }
        let mut n = 1;
        while names.iter().any(|s| s == &format!("{}{}", base, n)) {
            n += 1;
        }
        format!("{}{}", base, n)
    }

    /// 对应 `appendObj(displayObject)`：追加并聚焦、重排。
    pub fn append_obj(&mut self, el: SpecRowElement) {
        self.row.push(el);
        let idx = self.row.len() - 1;
        self.focus_index = Some(idx);
        self.focus_requests.push(Some(idx));
        self.fix_layout();
        if self.in_dialog {
            self.dialog_fix_layout_calls += 1;
        }
    }

    fn make_text_field(&self, text: &str) -> SpecTextField {
        SpecTextField::new(text)
    }

    /// 模拟点击按钮 `index`（0 number / 1 string / 2 boolean / 3 text）。
    pub fn button_clicked(&mut self, index: usize) -> bool {
        match index {
            0 => {
                let a = self.make_number_arg();
                self.append_obj(SpecRowElement::Arg(a));
            }
            1 => {
                let a = self.make_string_arg();
                self.append_obj(SpecRowElement::Arg(a));
            }
            2 => {
                let a = self.make_boolean_arg();
                self.append_obj(SpecRowElement::Arg(a));
            }
            3 => {
                let l = self.make_text_field("");
                self.append_obj(SpecRowElement::Label(l));
            }
            _ => return false,
        }
        true
    }

    /// 对应 `removeDeletedElementsFromRow()`。
    pub fn remove_deleted_elements_from_row(&mut self) {
        let old = std::mem::take(&mut self.row);
        self.row = old.into_iter().filter(|e| e.is_attached()).collect();
    }

    /// 对应 `fixLayout()`。
    pub fn fix_layout(&mut self) {
        self.remove_deleted_elements_from_row();
        self.block_shape.x = 10.0;
        self.block_shape.y = 10.0;
        let mut loc1 = self.block_shape.x as f64 + 6.0;
        let loc2 = self.block_shape.y as f64 + 5.0;
        let mut loc3 = 0.0f64;
        for el in &self.row {
            loc3 = loc3.max(el.height());
        }
        for el in self.row.iter_mut() {
            let y = loc2 + ((loc3 - el.height()) / 2.0).trunc() + 1.0;
            el.set_pos(loc1, y);
            let w = el.width();
            let is_s_arg = matches!(el, SpecRowElement::Arg(a) if a.arg_type == 's');
            loc1 += w + 4.0;
            if is_s_arg {
                loc1 -= 2.0;
            }
        }
        let loc5 = 40.0f64.max(loc1 + 4.0 - self.block_shape.x as f64);
        let top_h = (loc3 + 11.0) as i32;
        self.block_shape.set_width_and_top_height(loc5 as i32, top_h, true);
        self.more_button.x = 0.0;
        self.more_button.y =
            self.block_shape.y as f64 + self.block_shape.height() as f64 + 12.0;
        self.more_label.x = 10.0;
        self.more_label.y = self.more_button.y - 4.0;
        let mut loc6 =
            self.block_shape.y as f64 + self.block_shape.height() as f64 + 30.0;
        for i in 0..self.buttons.len() {
            self.button_labels[i].x = self.block_shape.x as f64 + 45.0;
            self.button_labels[i].y = loc6;
            self.buttons[i].x = 240.0;
            self.buttons[i].y = loc6 - 4.0;
            loc6 += 30.0;
        }
        self.warp_checkbox.x = self.block_shape.x as f64 + 46.0;
        self.warp_checkbox.y = loc6 + 4.0;
        self.warp_label.x = self.warp_checkbox.x + 18.0;
        self.warp_label.y = self.warp_checkbox.y - 3.0;
        self.update_delete_button();
    }

    /// 对应 `click(event)` / `doubleClick(event)`：命中可编辑参数时开始编辑。
    pub fn click(&mut self, index: usize) {
        self.edit_arg(index);
    }

    pub fn double_click(&mut self, index: usize) {
        self.edit_arg(index);
    }

    /// 对应 `editArg(event)`。
    pub fn edit_arg(&mut self, index: usize) -> bool {
        if let Some(SpecRowElement::Arg(a)) = self.row.get_mut(index) {
            if a.is_editable {
                a.start_editing();
                self.focus_index = Some(index);
                return true;
            }
        }
        false
    }

    /// 对应 `mouseDown(event)`：命中 blockShape 时聚焦第一个 TextField。
    pub fn mouse_down(&mut self, local_x: f64, local_y: f64) -> bool {
        let bx = self.block_shape.x as f64;
        let by = self.block_shape.y as f64;
        let bw = self.block_shape.width() as f64;
        let bh = self.block_shape.height() as f64;
        if local_x >= bx
            && local_x <= bx + bw
            && local_y >= by
            && local_y <= by + bh
        {
            if let Some(idx) = self
                .row
                .iter()
                .position(|e| matches!(e, SpecRowElement::Label(_)))
            {
                self.set_focus(idx);
                return true;
            }
        }
        false
    }

    /// 对应 `textChange(event)`：更新该行文本宽度并重排。
    pub fn text_change(&mut self, index: usize) {
        if let Some(SpecRowElement::Label(_)) = self.row.get(index) {
            self.fix_label_width(index);
        } else if let Some(SpecRowElement::Arg(a)) = self.row.get_mut(index) {
            a.recompute_width();
        }
        self.fix_layout();
    }

    /// 对应 `fixLabelWidth(textField)`。
    pub fn fix_label_width(&mut self, index: usize) {
        if let Some(SpecRowElement::Label(l)) = self.row.get_mut(index) {
            let tw = approx_text_width(&l.text, 12, false) as f64;
            l.width = 10.0f64.max(tw + 6.0);
        }
    }

    /// 修改行内标签文本或参数文本（对应键盘输入后触发 CHANGE）。
    pub fn set_text(&mut self, index: usize, text: &str) {
        match self.row.get_mut(index) {
            Some(SpecRowElement::Label(l)) => {
                l.text = text.to_string();
                self.text_change(index);
            }
            Some(SpecRowElement::Arg(a)) => {
                a.set_arg_value(text);
                self.text_change(index);
            }
            _ => {}
        }
    }

    /// 对应 `setInitialFocus()`。
    pub fn set_initial_focus(&mut self) {
        if self.row.is_empty() {
            let l = self.make_text_field("");
            self.append_obj(SpecRowElement::Label(l));
        }
        if let Some(SpecRowElement::Label(l)) = self.row.get(0).cloned() {
            if l.text.is_empty() {
                if let Some(SpecRowElement::Label(lm)) = self.row.get_mut(0) {
                    lm.width = 27.0;
                    lm.height = approx_text_height(12) as f64 + 5.0;
                }
            } else {
                self.fix_label_width(0);
            }
            self.fix_layout();
        }
        self.set_focus(0);
    }

    /// 对应 `setFocus(displayObject)`。
    pub fn set_focus(&mut self, index: usize) {
        self.focus_index = Some(index);
        self.focus_requests.push(Some(index));
    }

    /// 对应 `focusChange(event)`：更新标签焦点配色。
    pub fn focus_change(&mut self, focused_index: Option<usize>, focus_in: bool) {
        self.focus_index = focused_index;
        for (i, el) in self.row.iter_mut().enumerate() {
            if let SpecRowElement::Label(l) = el {
                let focused = focused_index == Some(i);
                l.text_color = if focused { 0 } else { 16_777_215 };
                l.background_color = if focused {
                    self.selected_label_color
                } else {
                    self.label_color
                };
            }
        }
        if focus_in {
            self.update_delete_button();
        }
    }

    /// 对应 `updateDeleteButton()`：定位到当前（默认首个）元素的删除按钮。
    pub fn update_delete_button(&mut self) {
        // 原版 stage==null 时提前返回；Rust 无 stage，默认视为已挂载。
        let mut focus_item = if !self.row.is_empty() {
            Some(0usize)
        } else {
            None
        };
        if let Some(fi) = self.focus_index {
            if fi < self.row.len() {
                focus_item = Some(fi);
            }
        }
        if let Some(fi) = focus_item {
            let el = &self.row[fi];
            self.delete_button.x = el.x() + (el.width() / 2.0).trunc() - 6.0;
        }
        self.delete_button.visible = self.row.len() > 1;
        self.delete_button.y = -6.0;
    }

    /// 原版静态 `strings()`。
    pub fn strings() -> [&'static str; 4] {
        [
            "Add a number input:",
            "Add a string input:",
            "Add a boolean input:",
            "Add label text:",
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block::Shape;

    #[test]
    fn tokenize_and_spec_roundtrip() {
        assert_eq!(
            tokenize_spec("do %n and %s thing"),
            vec!["do", "%n", "and", "%s", "thing"]
        );
        assert_eq!(tokenize_spec("  %b%n?x"), vec!["%b", "%n", "?x"]);
        assert_eq!(tokenize_spec(""), Vec::<String>::new());

        let names = vec!["num1".to_string(), "str1".to_string()];
        let ed = ProcedureSpecEditor::new("do %n and %s thing", &names, true);
        assert!(ed.warp_flag());
        assert_eq!(ed.spec(), "do %n and %s thing");
        assert_eq!(
            ed.input_names(),
            vec!["num1".to_string(), "str1".to_string()]
        );
        assert_eq!(
            ed.default_arg_values(),
            vec![Value::Number(1.0), Value::String(String::new())]
        );
        // 行内容：Label("do"), Arg n, Label("and"), Arg s, Label("thing")
        assert_eq!(ed.row.len(), 5);
        assert!(matches!(&ed.row[0], SpecRowElement::Label(l) if l.text == "do"));
        assert!(matches!(&ed.row[1], SpecRowElement::Arg(a) if a.arg_type == 'n' && a.text == "num1"));
        assert!(matches!(&ed.row[2], SpecRowElement::Label(l) if l.text == "and"));
        assert!(matches!(&ed.row[3], SpecRowElement::Arg(a) if a.arg_type == 's' && a.text == "str1"));
        assert!(matches!(&ed.row[4], SpecRowElement::Label(l) if l.text == "thing"));
        assert!(!ed.buttons_visible);
        assert!(!ed.delete_button.visible);
        // 尾部无空 Label
        assert_eq!(ed.block_shape.shape, CMD_SHAPE);
        assert_eq!(ed.block_shape.color as i32, specs::runtime_procedure_color());

        // 合并相邻标签
        let ed2 = ProcedureSpecEditor::new("hello world", &[], false);
        assert_eq!(ed2.row.len(), 1);
        assert!(matches!(&ed2.row[0], SpecRowElement::Label(l) if l.text == "hello world"));
        assert_eq!(ed2.spec(), "hello world");
        // 末尾是参数时补一个空 Label
        let ed3 = ProcedureSpecEditor::new("%n", &["a".to_string()], false);
        assert_eq!(ed3.row.len(), 2);
        assert!(matches!(&ed3.row[1], SpecRowElement::Label(l) if l.text.is_empty()));
        assert_eq!(ed3.spec(), "%n");
        // 空 spec -> 一个空 Label
        let ed4 = ProcedureSpecEditor::new("", &[], false);
        assert_eq!(ed4.row.len(), 1);
        assert!(matches!(&ed4.row[0], SpecRowElement::Label(l) if l.text.is_empty()));
        // 字符串参数后间距 -2
        let ed5 = ProcedureSpecEditor::new("%s x", &["s1".to_string()], false);
        assert_eq!(ed5.spec(), "%s x");
    }

    #[test]
    fn options_buttons_delete_focus_and_layout() {
        let mut ed = ProcedureSpecEditor::new("do %n", &["number1".to_string()], false);
        assert_eq!(ed.base_width, 350.0);
        assert_eq!(ed.base_height, 55.0);
        assert_eq!(ed.base_rect, Some((0.0, 0.0, 350.0, 55.0)));
        assert_eq!(ed.more_button.action, "toggleButtons");
        assert_eq!(ed.more_button.image_name.as_deref(), Some("reveal"));
        assert!(ed.more_button.mouseover_disabled);
        assert_eq!(ed.buttons.len(), 4);
        assert_eq!(ed.buttons[0].action.as_deref(), Some("appendNumber"));
        assert_eq!(ed.buttons[3].label(), Some("text"));
        assert_eq!(
            ProcedureSpecEditor::strings(),
            [
                "Add a number input:",
                "Add a string input:",
                "Add a boolean input:",
                "Add label text:"
            ]
        );
        // 初始隐藏：按钮不可见，moreButton off
        assert!(!ed.more_button.is_on());
        assert!(ed.button_labels.iter().all(|l| !l.visible_flag));
        // 布局：blockShape 位于 (10,10)
        assert_eq!(ed.block_shape.x, 10.0);
        assert_eq!(ed.block_shape.y, 10.0);
        let max_h = ed.row.iter().map(|e| e.height() as i32).max().unwrap();
        assert_eq!(ed.block_shape.top_h, max_h + 11);
        assert_eq!(ed.block_shape.height(), ed.block_shape.top_h + 3); // CmdShape + NotchDepth
        // block 宽度 = max(40, loc1 + 4 - blockShape.x)
        let last = ed.row.last().unwrap();
        let mut loc1_end = last.x() + last.width() + 4.0;
        if matches!(last, SpecRowElement::Arg(a) if a.arg_type == 's') {
            loc1_end -= 2.0;
        }
        let expected_w = 40.0f64.max(loc1_end + 4.0 - ed.block_shape.x as f64) as i32;
        assert_eq!(ed.block_shape.width(), expected_w);
        let bh = ed.block_shape.height() as f64;
        assert_eq!(ed.more_button.x, 0.0);
        assert_eq!(ed.more_button.y, 10.0 + bh + 12.0);
        assert_eq!(ed.more_label.x, 10.0);
        assert_eq!(ed.more_label.y, ed.more_button.y - 4.0);
        let mut loc6 = 10.0 + bh + 30.0;
        for i in 0..4 {
            assert_eq!(ed.button_labels[i].x, 55.0);
            assert_eq!(ed.button_labels[i].y, loc6);
            assert_eq!(ed.buttons[i].x, 240.0);
            assert_eq!(ed.buttons[i].y, loc6 - 4.0);
            loc6 += 30.0;
        }
        assert_eq!(ed.warp_checkbox.x, 56.0);
        assert_eq!(ed.warp_checkbox.y, loc6 + 4.0);
        assert_eq!(ed.warp_label.x, 74.0);
        assert_eq!(ed.warp_label.y, loc6 + 1.0);
        // delete button 定位到第一元素（默认 focusItem=row[0]）
        let first_w = ed.row[0].width();
        assert_eq!(ed.delete_button.x, ed.row[0].x() + (first_w / 2.0).trunc() - 6.0);
        assert_eq!(ed.delete_button.y, -6.0);
        assert!(!ed.delete_button.visible); // 只有 2 行? row len=2 -> 但 showButtons(false) 覆盖 visible=false

        // 切换 Options 展开
        ed.toggle_buttons();
        assert!(ed.buttons_visible);
        assert_eq!(ed.dialog_fix_layout_calls, 0); // in_dialog=false
        assert!(ed.more_button.is_on());
        assert_eq!(ed.base_height, 215.0);
        assert!(ed.button_labels.iter().all(|l| l.visible_flag));
        assert!(ed.warp_label.visible_flag);
        assert!(ed.delete_button.visible); // row.len()==2

        // 点击添加数字输入
        ed.in_dialog = true;
        assert!(ed.button_clicked(0));
        assert_eq!(ed.input_names(), vec!["number1", "number2"]);
        assert_eq!(ed.spec(), "do %n %n");
        assert_eq!(ed.dialog_fix_layout_calls, 1);
        // 原行含尾部空 Label（索引 2），追加参数位于索引 3
        assert_eq!(ed.focus_index, Some(3));
        // number arg 宽度：max(14, textWidth+6+3)
        if let SpecRowElement::Arg(a) = &ed.row[3] {
            let tw = approx_text_width("number2", 12, false) as f64;
            assert_eq!(a.width, (tw + 6.0 + 3.0).max(14.0));
        } else {
            panic!("expected arg");
        }
        // 追加 string/boolean/text
        assert!(ed.button_clicked(1));
        assert!(ed.button_clicked(2));
        assert!(ed.button_clicked(3));
        assert_eq!(ed.input_names(), vec!["number1", "number2", "string1", "boolean1"]);
        assert_eq!(ed.spec(), "do %n %n %s %b");
        // boolean 默认值为 false（参数顺序：n, n, s, b）
        let defaults = ed.default_arg_values();
        assert_eq!(defaults[0], Value::Number(1.0));
        assert_eq!(defaults[2], Value::String(String::new()));
        assert_eq!(defaults[3], Value::Bool(false));
        // unusedArgName
        assert_eq!(ed.unused_arg_name("number"), "number3");
        assert_eq!(ed.unused_arg_name("boolean"), "boolean2");

        // edit arg
        let arg_idx = 1;
        assert!(ed.edit_arg(arg_idx));
        assert!(matches!(&ed.row[arg_idx], SpecRowElement::Arg(a) if a.editing));
        // 点击非参数不编辑
        assert!(!ed.edit_arg(0));

        // 聚焦标签并改颜色
        ed.focus_change(Some(0), true);
        if let SpecRowElement::Label(l) = &ed.row[0] {
            assert_eq!(l.text_color, 0);
            assert_eq!(l.background_color, SELECTED_LABEL_COLOR);
        }
        if let SpecRowElement::Arg(a) = &ed.row[1] {
            assert_eq!(a.text_color, css::WHITE);
        }
        ed.focus_change(None, false);
        if let SpecRowElement::Label(l) = &ed.row[0] {
            assert_eq!(l.text_color, 16_777_215);
            assert_eq!(l.background_color, LABEL_COLOR);
        }

        // 修改文本宽度与布局
        ed.set_text(0, "longer label");
        let tw = approx_text_width("longer label", 12, false) as f64;
        if let SpecRowElement::Label(l) = &ed.row[0] {
            assert_eq!(l.width, (tw + 6.0).max(10.0));
        }
        let _ = ed;
        let _ = Shape::Cmd;
    }

    #[test]
    fn deleting_to_empty_and_initial_focus() {
        let mut ed = ProcedureSpecEditor::new("abc", &[], false);
        assert_eq!(ed.row.len(), 1);
        ed.show_buttons(true);
        assert!(!ed.delete_button.visible); // 只有 1 行
        ed.delete_item(); // focus_index None -> 不删除；row 非空
        assert_eq!(ed.row.len(), 1);
        ed.set_focus(0);
        ed.delete_item();
        // 删除后 row 为空 -> append 空 Label 宽 27
        assert_eq!(ed.row.len(), 1);
        if let SpecRowElement::Label(l) = &ed.row[0] {
            assert_eq!(l.text, "");
            assert_eq!(l.width, 27.0);
        }
        // 多行删除聚焦第二项
        let mut ed2 = ProcedureSpecEditor::new("a %n b", &["n1".to_string()], false);
        assert_eq!(ed2.row.len(), 3);
        ed2.set_focus(1);
        ed2.delete_item();
        assert_eq!(ed2.row.len(), 2);
        // 焦点移到前一个元素（索引 0）
        assert_eq!(ed2.focus_index, Some(0));
        assert_eq!(ed2.spec(), "a b");
        // append 后 focus 更新
        assert!(ed2.button_clicked(2));
        assert_eq!(ed2.focus_index, Some(2));
        assert_eq!(ed2.spec(), "a b %b");
        // initial focus：空标签 width=27 / 非空修正宽度
        let mut ed3 = ProcedureSpecEditor::new("", &[], false);
        assert_eq!(ed3.row.len(), 1);
        if let SpecRowElement::Label(l) = &mut ed3.row[0] {
            l.width = 100.0;
        }
        ed3.set_initial_focus();
        assert_eq!(ed3.focus_index, Some(0));
        if let SpecRowElement::Label(l) = &ed3.row[0] {
            assert_eq!(l.width, 27.0);
        }
        let mut ed4 = ProcedureSpecEditor::new("hello", &[], false);
        ed4.set_initial_focus();
        if let SpecRowElement::Label(l) = &ed4.row[0] {
            let tw = approx_text_width("hello", 12, false) as f64;
            assert_eq!(l.width, (tw + 6.0).max(10.0));
        }
        // mouse_down 命中 blockShape 聚焦第一个 Label
        let mut ed5 = ProcedureSpecEditor::new("x %n", &["n1".to_string()], false);
        ed5.set_focus(1);
        let bx = ed5.block_shape.x as f64 + 1.0;
        let by = ed5.block_shape.y as f64 + 1.0;
        assert!(ed5.mouse_down(bx, by));
        assert_eq!(ed5.focus_index, Some(0));
        assert!(!ed5.mouse_down(0.0, 0.0));
        // mouse label action toggles
        ed5.show_buttons(true);
        ed5.toggle_buttons();
        assert!(!ed5.buttons_visible);
        assert_eq!(ed5.base_height, 55.0);
        assert!(!ed5.delete_button.visible);
        // 参数名去重
        let names = vec!["boolean1".to_string()];
        let mut ed6 = ProcedureSpecEditor::new("go %b", &names, false);
        assert_eq!(ed6.input_names(), vec!["boolean1"]);
        // 再添加 boolean -> 应避开已有 boolean1，得到 boolean2
        assert!(ed6.button_clicked(2));
        assert_eq!(ed6.input_names(), vec!["boolean1", "boolean2"]);
        // 删除 Attached false 的元素被清理
        ed6.row[0].set_attached(false);
        ed6.fix_layout();
        assert_eq!(ed6.row.len(), 3);
        assert!(matches!(&ed6.row[0], SpecRowElement::Arg(a) if a.arg_type == 'b'));
        // 尾部原有空 Label 位于两参数之间，拼接时被忽略
        assert_eq!(ed6.spec(), "%b %b");
    }
}
