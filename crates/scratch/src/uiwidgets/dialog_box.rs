//! `uiwidgets/DialogBox.as` 的 Rust 移植：模态对话框的数据/布局模型。
//!
//! 无 Flash 显示列表与文本输入控件，所有 `TextField`/`IconButton`/`Button`
//! 以数据记录保存；文字尺寸用 `watchers::approx_text_width/height` 近似。
//! 回调函数 `acceptFunction` 与按钮 `action` 改为动作标识字符串，通过
//! [`DialogBox::callbacks`] / [`DialogBox::last_action`] 暴露给宿主。
//!
//! 保留原版怪癖：
//! - `showOnStage` 的 x/y 为 `mouse + 10`（非居中时）并夹紧到窗口内；
//! - `fixSize` 先 `h=0; w=0`，字段高度固定 `heightPerField`，按钮高度总计
//!   只取第一颗按钮的高度；
//! - 静态 `confirm`/`notify` 中误写 `new DialogBox(param3).addTitle(...)`
//!   丢弃了新建的 DialogBox，因此返回的对话框没有标题（保留该行为）；
//! - `keyDown` 仅处理回车/数字键盘 Enter，不处理 Esc。

use std::collections::HashMap;

use crate::css;
use crate::watchers::{approx_text_height, approx_text_width};
use super::button::{Button, ButtonColor};
use super::icon_button::IconButton;

/// `fields` 字典中的输入框数据（对应 `TextField` 输入框）。
#[derive(Clone, Debug, PartialEq)]
pub struct DialogTextField {
    pub text: String,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub selectable: bool,
    pub is_input: bool,
    pub background: bool,
    pub border: bool,
    pub background_color: i32,
    pub border_color: i32,
}

impl DialogTextField {
    pub fn new(width: f64, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            width,
            height: 12.0 + 8.0,
            x: 0.0,
            y: 0.0,
            selectable: true,
            is_input: true,
            background: true,
            border: true,
            background_color: css::WHITE,
            border_color: css::BORDER_COLOR,
        }
    }
}

/// 只读标签数据（`makeLabel`）。
#[derive(Clone, Debug, PartialEq)]
pub struct DialogLabel {
    pub text: String,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub is_title: bool,
}

impl DialogLabel {
    pub fn new(text: impl Into<String>, is_title: bool) -> Self {
        let text = text.into();
        let size = if is_title { 14 } else { 12 };
        Self {
            width: approx_text_width(&text, size, false) as f64,
            height: approx_text_height(size) as f64,
            text,
            x: 0.0,
            y: 0.0,
            is_title,
        }
    }
}

/// `addWidget` 传入的控件占位：只保存尺寸以便布局。
#[derive(Clone, Debug, PartialEq)]
pub struct DialogWidget {
    /// 控件标识（原版 `widgetName` 为 `getQualifiedClassName` 结果）。
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
}

impl DialogWidget {
    pub fn new(name: impl Into<String>, width: f64, height: f64) -> Self {
        Self {
            name: name.into(),
            width,
            height,
            x: 0.0,
            y: 0.0,
        }
    }
}

/// `getField` 的返回值（文本或布尔）。
#[derive(Clone, Debug, PartialEq)]
pub enum DialogValue {
    Text(String),
    Bool(bool),
}

#[derive(Clone, Debug)]
pub struct DialogBox {
    pub fields: HashMap<String, DialogTextField>,
    pub boolean_fields: HashMap<String, IconButton>,
    pub widget: Option<DialogWidget>,
    pub title: Option<DialogLabel>,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    pub parent_attached: bool,
    pub visible: bool,
    /// 原版 `protected var buttons:Array`。
    pub buttons: Vec<Button>,
    /// 与 `buttons` 平行：`addButton` 生成的按钮点击时是否先调用 `cancel()`。
    pub button_cancel_first: Vec<bool>,
    pub labels_and_fields: Vec<(Option<String>, String)>,
    pub boolean_labels_and_fields: Vec<(Option<String>, String)>,
    pub text_lines: Vec<DialogLabel>,
    pub max_label_width: f64,
    pub max_field_width: f64,
    pub height_per_field: f64,
    pub accept_function: Option<String>,
    pub last_action: Option<String>,
    pub callbacks: Vec<String>,
    pub accept_calls: u32,
    pub cancel_calls: u32,
    pub focus_field: Option<String>,
    pub dragging: bool,
    pub drag_offset_x: f64,
    pub drag_offset_y: f64,
    pub background_drawn: bool,
    pub title_bar_height: f64,
}

impl DialogBox {
    /// 对应 `new DialogBox(acceptFunction)`；`accept_function` 为命名动作标识。
    pub fn new(accept_function: Option<&str>) -> Self {
        let label_h = approx_text_height(12) as f64;
        let field_h = 12.0 + 8.0;
        let height_per_field = label_h.max(field_h) + 10.0;
        Self {
            fields: HashMap::new(),
            boolean_fields: HashMap::new(),
            widget: None,
            title: None,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            parent_attached: false,
            visible: true,
            buttons: Vec::new(),
            button_cancel_first: Vec::new(),
            labels_and_fields: Vec::new(),
            boolean_labels_and_fields: Vec::new(),
            text_lines: Vec::new(),
            max_label_width: 0.0,
            max_field_width: 0.0,
            height_per_field,
            accept_function: accept_function.map(|s| s.to_string()),
            last_action: None,
            callbacks: Vec::new(),
            accept_calls: 0,
            cancel_calls: 0,
            focus_field: None,
            dragging: false,
            drag_offset_x: 0.0,
            drag_offset_y: 0.0,
            background_drawn: false,
            title_bar_height: css::TITLE_BAR_H as f64,
        }
    }

    pub fn add_title(&mut self, title: impl Into<String>) {
        self.title = Some(DialogLabel::new(title, true));
    }

    pub fn title_text(&self) -> Option<&str> {
        self.title.as_ref().map(|t| t.text.as_str())
    }

    /// 对应 `addText`：按换行拆分为多行标签。
    pub fn add_text(&mut self, text: &str) {
        for line in text.split('\n') {
            self.text_lines.push(DialogLabel::new(line, false));
        }
    }

    pub fn add_widget(&mut self, widget: DialogWidget) {
        self.widget = Some(widget);
    }

    pub fn add_field(
        &mut self,
        name: impl Into<String>,
        width: f64,
        default: Option<&str>,
        show_label: bool,
    ) {
        let name = name.into();
        if show_label {
            self.labels_and_fields
                .push((Some(format!("{}:", name)), name.clone()));
        } else {
            self.labels_and_fields.push((None, name.clone()));
        }
        let mut field = DialogTextField::new(width, default.unwrap_or(""));
        field.height = 12.0 + 8.0;
        self.fields.insert(name, field);
    }

    pub fn add_boolean(&mut self, name: impl Into<String>, value: bool, radio: bool) {
        let name = name.into();
        let mut b = IconButton::new("checkbox", 17.0, 17.0, radio);
        b.set_on(value);
        self.boolean_fields.insert(name.clone(), b);
        self.boolean_labels_and_fields
            .push((Some(format!("{}:", name)), name));
    }

    pub fn add_accept_cancel_buttons(&mut self, accept_label: Option<&str>) {
        if let Some(label) = accept_label {
            self.add_button(label, Some("__ACCEPT__"));
        }
        self.add_button("Cancel", Some("__CANCEL__"));
    }

    /// 对应 `addButton`：按钮回调包装为「先 `cancel()`，再执行 action」。
    pub fn add_button(&mut self, label: impl Into<String>, action: Option<&str>) {
        let b = Button::new(label, action);
        self.add_button_object(b, true);
    }

    /// 直接加入已构建的 `Button`（对应 WebCamPane 的 `addChild(addButton); buttons.push`）。
    pub fn add_button_object(&mut self, button: Button, cancel_first: bool) {
        self.buttons.push(button);
        self.button_cancel_first.push(cancel_first);
    }

    /// 对应 `showOnStage(stage, centered)`；返回最终 `(x, y)`。
    pub fn show_on_stage(
        &mut self,
        stage_width: f64,
        stage_height: f64,
        mouse_x: f64,
        mouse_y: f64,
        centered: bool,
    ) -> (f64, f64) {
        self.fix_layout();
        if centered {
            self.x = (stage_width - self.w) / 2.0;
            self.y = (stage_height - self.h) / 2.0;
        } else {
            self.x = mouse_x + 10.0;
            self.y = mouse_y + 10.0;
        }
        self.x = 0.0_f64.max(self.x.min(stage_width - self.w));
        self.y = 0.0_f64.max(self.y.min(stage_height - self.h));
        self.parent_attached = true;
        if !self.labels_and_fields.is_empty() {
            self.focus_field = Some(self.labels_and_fields[0].1.clone());
        }
        (self.x, self.y)
    }

    /// 对应 `accept()`：记录 acceptFunction 动作并移除对话框。
    pub fn accept(&mut self) {
        self.accept_calls += 1;
        if let Some(cb) = &self.accept_function {
            let cb = cb.clone();
            self.callbacks.push(cb);
            self.last_action = Some("accept".to_string());
        }
        self.parent_attached = false;
    }

    /// 对应 `cancel()`：仅移除对话框。
    pub fn cancel(&mut self) {
        self.cancel_calls += 1;
        self.last_action = Some("cancel".to_string());
        self.parent_attached = false;
    }

    pub fn get_field(&self, name: &str) -> Option<DialogValue> {
        if let Some(f) = self.fields.get(name) {
            return Some(DialogValue::Text(f.text.clone()));
        }
        if let Some(b) = self.boolean_fields.get(name) {
            return Some(DialogValue::Bool(b.is_on()));
        }
        None
    }

    pub fn set_field_text(&mut self, name: &str, text: impl Into<String>) -> bool {
        if let Some(f) = self.fields.get_mut(name) {
            f.text = text.into();
            true
        } else {
            false
        }
    }

    /// 点击第 `index` 个按钮：按需先 `cancel()`，返回按钮动作标识。
    pub fn trigger_button(&mut self, index: usize) -> Option<String> {
        let cancel_first = *self.button_cancel_first.get(index)?;
        let action = self.buttons.get_mut(index)?.click();
        if cancel_first {
            self.cancel();
        }
        if let Some(a) = &action {
            match a.as_str() {
                "__ACCEPT__" => self.accept(),
                "__CANCEL__" => self.cancel(),
                _ => {
                    self.last_action = Some(a.clone());
                }
            }
        }
        action
    }

    /// 对应 `focusChange`：在输入框之间循环切换焦点。
    pub fn focus_next(&mut self) {
        if self.labels_and_fields.is_empty() {
            self.focus_field = None;
            return;
        }
        let cur = self.focus_field.as_deref();
        let idx = self
            .labels_and_fields
            .iter()
            .position(|(_, n)| Some(n.as_str()) == cur);
        let next = match idx {
            Some(i) => (i + 1) % self.labels_and_fields.len(),
            None => 0,
        };
        self.focus_field = Some(self.labels_and_fields[next].1.clone());
    }

    /// 对应 `mouseDown(event.target == this)` 的拖拽开始；`mouse_x/y` 为舞台鼠标位置。
    pub fn mouse_down_on_self(&mut self, mouse_x: f64, mouse_y: f64) {
        self.dragging = true;
        self.drag_offset_x = mouse_x - self.x;
        self.drag_offset_y = mouse_y - self.y;
        self.last_action = None;
    }

    pub fn drag_to(&mut self, mouse_x: f64, mouse_y: f64) {
        if self.dragging {
            self.x = mouse_x - self.drag_offset_x;
            self.y = mouse_y - self.drag_offset_y;
        }
    }

    pub fn mouse_up(&mut self) {
        self.dragging = false;
    }

    /// 对应 `keyDown`：10（数字键盘 Enter）/13 触发 `accept()`。
    pub fn key_down(&mut self, key_code: i32) -> bool {
        if key_code == 10 || key_code == 13 {
            self.accept();
            true
        } else {
            false
        }
    }

    /// 对应 `fixSize`：计算对话框宽高并把背景绘制状态记录下来。
    pub fn fix_size(&mut self) {
        self.h = 0.0;
        self.w = 0.0;
        if let Some(t) = &self.title {
            self.w = self.w.max(t.width);
            self.h += 10.0 + t.height;
        }
        self.max_label_width = 0.0;
        self.max_field_width = 0.0;
        for (label, name) in &self.labels_and_fields {
            if let Some(l) = label {
                let lw = approx_text_width(l, 12, false) as f64;
                self.max_label_width = self.max_label_width.max(lw);
            }
            let fw = self.fields.get(name).map(|f| f.width).unwrap_or(0.0);
            self.max_field_width = self.max_field_width.max(fw);
            self.h += self.height_per_field;
        }
        for (label, name) in &self.boolean_labels_and_fields {
            if let Some(l) = label {
                let lw = approx_text_width(l, 12, false) as f64;
                self.max_label_width = self.max_label_width.max(lw);
            }
            let bw = self
                .boolean_fields
                .get(name)
                .map(|b| b.width)
                .unwrap_or(0.0);
            self.max_field_width = self.max_field_width.max(bw);
            self.h += self.height_per_field;
        }
        self.w = self
            .w
            .max(self.max_label_width + self.max_field_width + 5.0);
        if let Some(w) = &self.widget {
            self.w = self.w.max(w.width);
            self.h += 10.0 + w.height;
        }
        for line in &self.text_lines {
            self.w = self.w.max(line.width);
            self.h += line.height;
        }
        if !self.text_lines.is_empty() {
            self.h += 18.0;
        }
        let mut button_sum = 0.0;
        for b in &self.buttons {
            button_sum += b.width + 10.0;
        }
        self.w = self.w.max(button_sum);
        if !self.buttons.is_empty() {
            self.h += self.buttons[0].height + 15.0;
        }
        if !self.labels_and_fields.is_empty() || !self.boolean_labels_and_fields.is_empty() {
            self.h += 15.0;
        }
        self.w += 30.0;
        self.h += 10.0;
        self.draw_background();
    }

    fn draw_background(&mut self) {
        self.background_drawn = true;
        self.title_bar_height = css::TITLE_BAR_H as f64;
    }

    /// 对应 `fixLayout`：布局标题、字段、控件、文本和按钮。
    pub fn fix_layout(&mut self) {
        self.fix_size();
        let field_x = self.max_label_width + 17.0;
        let mut y = 15.0;
        if let Some(t) = self.title.as_mut() {
            t.x = (self.w - t.width) / 2.0;
            t.y = 5.0;
            y = t.y + t.height + 20.0;
        }
        for i in 0..self.labels_and_fields.len() {
            let (label, name) = self.labels_and_fields[i].clone();
            if let Some(l) = label {
                if let Some(lbl) = self.title.as_ref() {
                    let _ = lbl;
                }
                // 标签仅保存文本；布局坐标在临时标签上计算后回填到字段坐标。
                let lw = approx_text_width(&l, 12, false) as f64;
                let _lx = field_x - 5.0 - lw;
                let _ly = y;
            }
            if let Some(f) = self.fields.get_mut(&name) {
                f.x = field_x;
                f.y = y + 1.0;
            }
            y += self.height_per_field;
        }
        if let Some(w) = self.widget.as_mut() {
            w.x = (self.w - w.width) / 2.0;
            w.y = y;
            y = w.y + w.height + 15.0;
        }
        for i in 0..self.boolean_labels_and_fields.len() {
            let (label, name) = self.boolean_labels_and_fields[i].clone();
            if let Some(l) = label {
                let lw = approx_text_width(&l, 12, false) as f64;
                let _lx = field_x - 5.0 - lw;
                let _ly = y + 5.0;
            }
            if let Some(b) = self.boolean_fields.get_mut(&name) {
                b.x = field_x - 2.0;
                b.y = y + 5.0;
            }
            y += self.height_per_field;
        }
        for line in self.text_lines.iter_mut() {
            line.x = (self.w - line.width) / 2.0;
            line.y = y;
            y += line.height;
        }
        if !self.text_lines.is_empty() {
            let _ = y;
        }
        if !self.buttons.is_empty() {
            let mut total = (self.buttons.len() as f64 - 1.0) * 10.0;
            for b in &self.buttons {
                total += b.width;
            }
            let mut bx = (self.w - total) / 2.0;
            let by = self.h - (self.buttons[0].height + 15.0);
            for b in self.buttons.iter_mut() {
                b.x = bx;
                b.y = by;
                bx += b.width + 10.0;
            }
        }
    }

    /// 供测试读取已布局标签位置（原版标签对象直接在 `labelsAndFields` 中）。
    pub fn label_layout(&self) -> Vec<(Option<String>, f64, f64)> {
        let field_x = self.max_label_width + 17.0;
        let mut y = 15.0;
        if let Some(t) = &self.title {
            y = t.y + t.height + 20.0;
        }
        let mut out = Vec::new();
        for (label, _name) in &self.labels_and_fields {
            if let Some(l) = label {
                let lw = approx_text_width(l, 12, false) as f64;
                out.push((Some(l.clone()), field_x - 5.0 - lw, y));
            } else {
                out.push((None, 0.0, y));
            }
            y += self.height_per_field;
        }
        out
    }

    fn make_named_button(label: &str, action: &str) -> Button {
        let b = Button::new(label, Some(action));
        b
    }

    /// 对应静态 `ask`：返回已配置的对话框（由宿主挂载到舞台）。
    /// 原版 `done` 包装器在 accept 后读取 `fields["answer"].text`，这里把该
    /// 动作标识设为 `"dialog.ask"`。
    pub fn ask(
        question: &str,
        default_answer: &str,
        accept_action: Option<&str>,
    ) -> DialogBox {
        let mut d = DialogBox::new(Some("dialog.ask"));
        let _ = accept_action;
        d.add_title(question);
        d.add_field("answer", 120.0, Some(default_answer), false);
        let ok = Self::make_named_button("OK", "__ACCEPT__");
        d.add_button_object(ok, false);
        d
    }

    /// 对应静态 `confirm`：保留原版丢弃 `new DialogBox(...).addTitle(...)` 的怪癖，
    /// 因此返回的对话框没有标题。
    pub fn confirm(_title: &str, accept_action: Option<&str>) -> DialogBox {
        let mut d = DialogBox::new(accept_action);
        // 原版：new DialogBox(param3).addTitle(param1);（丢弃标题）
        let _discarded = {
            let mut x = DialogBox::new(accept_action);
            x.add_title(_title);
            x
        };
        d.add_accept_cancel_buttons(Some("OK"));
        d
    }

    /// 对应静态 `notify`：同样保留丢弃标题的怪癖（原版 `_loc_5` 未 addTitle）。
    pub fn notify(_title: &str, message: &str, _accept_action: Option<&str>) -> DialogBox {
        let mut d = DialogBox::new(None);
        let _discarded = {
            let mut x = DialogBox::new(_accept_action);
            x.add_title(_title);
            x
        };
        d.add_text(message);
        let ok = Self::make_named_button("OK", "__CANCEL__");
        d.add_button_object(ok, false);
        d
    }
}

impl Default for DialogBox {
    fn default() -> Self {
        Self::new(None)
    }
}

// 让测试/WebCamPane 可以给忽略的字段触发器使用统一颜色常量而不产生未用导入。
#[allow(dead_code)]
fn _keep_color(_: ButtonColor) -> i32 {
    css::WHITE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_fields_widget_buttons_and_callbacks() {
        let mut d = DialogBox::new(Some("onAccept"));
        d.add_title("Test Dialog");
        d.add_field("name", 120.0, Some("abc"), true);
        d.add_boolean("flag", true, false);
        d.add_widget(DialogWidget::new("MyWidget", 200.0, 100.0));
        d.add_text("line one\nline two");
        d.add_accept_cancel_buttons(Some("OK"));
        d.fix_layout();
        // 宽：widget 200 > 按钮组合；最后 +30
        assert_eq!(d.w, 230.0);
        // 高：title(10+~17) + field 30 + bool 30 + widget(10+100) + 2行文本(~30)
        // + 18 + 按钮(25+15) + 字段额外 15 + 10
        assert!(d.h > 250.0);
        assert_eq!(d.title.as_ref().unwrap().x, (d.w - d.title.as_ref().unwrap().width) / 2.0);
        assert_eq!(d.title.as_ref().unwrap().y, 5.0);
        let w = d.widget.as_ref().unwrap();
        assert_eq!(w.x, (d.w - w.width) / 2.0);
        assert!(d.background_drawn);
        assert_eq!(d.get_field("name"), Some(DialogValue::Text("abc".to_string())));
        assert_eq!(d.get_field("flag"), Some(DialogValue::Bool(true)));
        assert_eq!(d.get_field("missing"), None);
        assert_eq!(d.buttons.len(), 2);
        // 第一个按钮 OK："__ACCEPT__" -> 先 cancel 再 accept
        let act = d.trigger_button(0);
        assert_eq!(act, Some("__ACCEPT__".to_string()));
        assert_eq!(d.accept_calls, 1);
        assert_eq!(d.cancel_calls, 1);
        assert_eq!(d.callbacks, vec!["onAccept".to_string()]);
        assert!(!d.parent_attached);
    }

    #[test]
    fn show_on_stage_drag_focus_key_and_static_quirks() {
        let mut d = DialogBox::new(None);
        d.add_title("Q");
        d.add_field("a", 100.0, Some("x"), false);
        d.add_field("b", 100.0, None, false);
        let (x, y) = d.show_on_stage(800.0, 600.0, 10.0, 20.0, false);
        assert_eq!((x, y), (20.0, 30.0));
        assert!(d.parent_attached);
        assert_eq!(d.focus_field.as_deref(), Some("a"));
        d.focus_next();
        assert_eq!(d.focus_field.as_deref(), Some("b"));
        d.focus_next();
        assert_eq!(d.focus_field.as_deref(), Some("a"));
        // 居中并夹紧
        let (cx, cy) = d.show_on_stage(100.0, 100.0, 0.0, 0.0, true);
        assert_eq!((cx, cy), (0.0, 0.0));
        // 拖拽
        d.x = 40.0;
        d.y = 50.0;
        d.mouse_down_on_self(50.0, 60.0);
        assert!(d.dragging);
        d.drag_to(80.0, 90.0);
        assert_eq!((d.x, d.y), (70.0, 80.0));
        let dx = d.x;
        d.mouse_up();
        assert!(!d.dragging);
        assert_eq!(d.x, dx);
        // keyDown
        assert!(!d.key_down(27));
        assert_eq!(d.accept_calls, 0);
        assert!(d.key_down(10));
        assert_eq!(d.accept_calls, 1);
        // 静态 confirm/notify 丢标题怪癖
        let c = DialogBox::confirm("Title", None);
        assert!(c.title.is_none());
        assert_eq!(c.buttons.len(), 2);
        let n = DialogBox::notify("Title", "a\nb", None);
        assert!(n.title.is_none());
        assert_eq!(n.text_lines.len(), 2);
        let a = DialogBox::ask("Your name?", "Joe", None);
        assert_eq!(a.title_text(), Some("Your name?"));
        assert_eq!(a.get_field("answer"), Some(DialogValue::Text("Joe".to_string())));
    }
}
