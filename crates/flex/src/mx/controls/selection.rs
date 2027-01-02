//! 轻量选择/输入类控件（非 AVM2）：CheckBox、RadioButton、NumericStepper、
//! ComboBox、ColorPicker、ToggleButtonBar、Text、VRule。

use crate::core::{
    BuildCtx, Color, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

#[derive(Default)]
pub struct CheckBox {
    pub label: String,
    pub selected: bool,
    pub clicks: usize,
    pub font_size: Px,
}

impl CheckBox {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), selected: false, clicks: 0, font_size: 12.0 }
    }
}

impl Component for CheckBox {
    fn class_name(&self) -> &'static str { "mx.controls.CheckBox" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
        n.selected = self.selected;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.selected = self.selected;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        Size::new(20.0 + 4.0 + m.w, m.h.max(18.0))
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.selected = !self.selected;
            ctx.tree.node_mut(id).selected = self.selected;
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

#[derive(Default)]
pub struct RadioButton {
    pub label: String,
    pub selected: bool,
    pub clicks: usize,
    pub font_size: Px,
    /// Flex `groupName`（默认 `radioGroup`）。
    pub group_name: String,
    /// Flex `value`（用于 `RadioButtonGroup.selectedValue`）。
    pub value: String,
    pub changes: usize,
    /// 上次与节点同步的选中态（用于检测外部直接改 `selected` 字段）。
    pub(crate) synced_selected: bool,
    pub(crate) synced: bool,
}

impl RadioButton {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            selected: false,
            clicks: 0,
            font_size: 12.0,
            group_name: super::radio_group::DEFAULT_GROUP_NAME.to_string(),
            value: String::new(),
            changes: 0,
            synced_selected: false,
            synced: false,
        }
    }
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.group_name = group.into();
        self
    }
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
}

impl Component for RadioButton {
    fn class_name(&self) -> &'static str { "mx.controls.RadioButton" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let group = self.group_name.clone();
        let value = self.value.clone();
        let selected = self.selected;
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
        n.selected = selected;
        n.style_overrides.insert(
            crate::mx::controls::radio_group::GROUP_KEY.to_string(),
            crate::core::StyleValue::Str(group),
        );
        n.style_overrides.insert(
            crate::mx::controls::radio_group::VALUE_KEY.to_string(),
            crate::core::StyleValue::Str(value),
        );
        crate::mx::controls::radio_group::set_checked(ctx.tree, id, selected);
        self.synced_selected = selected;
        self.synced = true;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let group = self.group_name.clone();
        let value = self.value.clone();
        {
            let n = ctx.tree.node_mut(id);
            n.text = self.label.clone();
            n.style_overrides.insert(
                crate::mx::controls::radio_group::GROUP_KEY.to_string(),
                crate::core::StyleValue::Str(group.clone()),
            );
            n.style_overrides.insert(
                crate::mx::controls::radio_group::VALUE_KEY.to_string(),
                crate::core::StyleValue::Str(value),
            );
        }
        let tree_checked = crate::mx::controls::radio_group::checked_of(ctx.tree, id)
            .unwrap_or_else(|| ctx.tree.node(id).selected);
        if self.selected != self.synced_selected {
            // 外部程序化修改了 `selected`：写入节点，并根据需要取消同组其它成员。
            if self.selected {
                crate::mx::controls::radio_group::select_in_group(
                    ctx.tree, id, &group,
                );
            } else {
                crate::mx::controls::radio_group::set_checked(ctx.tree, id, false);
            }
            self.synced_selected = self.selected;
        } else if tree_checked != self.selected {
            // 树状态被同组其它成员的选中改变：同步回组件字段。
            self.selected = tree_checked;
            self.synced_selected = tree_checked;
        }
        // 组被禁用时跟随禁用样式。
        let disabled = matches!(
            ctx.tree.node(id).style_overrides.get("radio_group_enabled"),
            Some(crate::core::StyleValue::Bool(false))
        );
        if disabled {
            self.selected = false;
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        Size::new(18.0 + 4.0 + m.w, m.h.max(18.0))
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let checked = crate::mx::controls::radio_group::checked_of(ctx.tree, id)
            .unwrap_or(self.selected);
        ctx.tree.node_mut(id).selected = checked;
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            let group = self.group_name.clone();
            if group.is_empty() {
                self.selected = true;
                crate::mx::controls::radio_group::set_checked(ctx.tree, id, true);
            } else {
                crate::mx::controls::radio_group::select_in_group(ctx.tree, id, &group);
                self.selected = true;
            }
            self.synced_selected = true;
            self.changes += 1;
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct NumericStepper {
    pub value: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub step_size: f64,
    pub clicks: usize,
}

impl Default for NumericStepper {
    fn default() -> Self {
        Self { value: 0.0, minimum: 0.0, maximum: 100.0, step_size: 1.0, clicks: 0 }
    }
}

impl Component for NumericStepper {
    fn class_name(&self) -> &'static str { "mx.controls.NumericStepper" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = format!("{}", self.value);
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(Color::WHITE);
        n.border_style = Some("solid".into());
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = format!("{}", self.value);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(60.0, 22.0)
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            // 右侧步进条（与绘制器一致：宽 15，距右缘 1）：上半区 +step，
            // 下半区 -step；条外的文本区点击保持原行为（+step）。
            let (w, h) = {
                let n = ctx.tree.node(id);
                (n.actual.w, n.actual.h)
            };
            let bw = 15.0f32.min(w);
            let in_strip = ev.local_x >= w - bw - 1.0 && ev.local_x < w - 1.0;
            let delta = if in_strip && ev.local_y >= h * 0.5 { -self.step_size } else { self.step_size };
            self.value = (self.value + delta).min(self.maximum).max(self.minimum);
            ctx.tree.node_mut(id).text = format!("{}", self.value);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

#[derive(Default)]
pub struct ComboBox {
    pub items: Vec<String>,
    pub selected_index: usize,
    pub open: bool,
    pub clicks: usize,
    pub font_size: Px,
}

impl ComboBox {
    pub fn new() -> Self {
        Self { items: Vec::new(), selected_index: 0, open: false, clicks: 0, font_size: 12.0 }
    }
    pub fn selected_label(&self) -> &str {
        self.items.get(self.selected_index).map(|s| s.as_str()).unwrap_or("")
    }
}

impl Component for ComboBox {
    fn class_name(&self) -> &'static str { "mx.controls.ComboBox" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.selected_label().to_string();
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(Color::WHITE);
        n.border_style = Some("solid".into());
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.selected_label().to_string();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let w = self
            .items
            .iter()
            .map(|it| SimpleFontMetrics.measure(it, self.font_size).w)
            .fold(0.0f32, f32::max);
        let m = SimpleFontMetrics.measure("Ag", self.font_size);
        Size::new((w + 28.0).max(80.0), m.h + 8.0)
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.open = !self.open;
            if !self.items.is_empty() {
                self.selected_index = (self.selected_index + 1) % self.items.len();
            }
            ctx.tree.node_mut(id).text = self.selected_label().to_string();
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct ColorPicker {
    pub selected_color: Color,
    pub clicks: usize,
}

impl Default for ColorPicker {
    fn default() -> Self {
        Self { selected_color: Color(0xFF000000), clicks: 0 }
    }
}

impl Component for ColorPicker {
    fn class_name(&self) -> &'static str { "mx.controls.ColorPicker" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.background_color = Some(self.selected_color);
        n.background_alpha = 1.0;
        n.border_style = Some("solid".into());
        n.button_mode = true;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(44.0, 22.0)
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            let pos = COLOR_PICKER_PALETTE
                .iter()
                .position(|c| *c == self.selected_color)
                .map(|i| (i + 1) % COLOR_PICKER_PALETTE.len())
                .unwrap_or(0);
            self.selected_color = COLOR_PICKER_PALETTE[pos];
            ctx.tree.node_mut(id).background_color = Some(self.selected_color);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

/// ColorPicker 点击时循环的默认颜色。
pub const COLOR_PICKER_PALETTE: [Color; 6] = [
    Color(0xFF000000),
    Color(0xFFE53935),
    Color(0xFF1E88E5),
    Color(0xFF43A047),
    Color(0xFFFDD835),
    Color(0xFF8E24AA),
];

#[derive(Default)]
pub struct ToggleButtonBar {
    pub items: Vec<String>,
    pub selected_index: Option<usize>,
    pub clicks: usize,
    pub font_size: Px,
}

impl ToggleButtonBar {
    pub fn new() -> Self {
        Self { items: Vec::new(), selected_index: None, clicks: 0, font_size: 12.0 }
    }
}

impl Component for ToggleButtonBar {
    fn class_name(&self) -> &'static str { "mx.controls.ToggleButtonBar" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false; // 整个条接收点击，按本地 x 计算选中项
        let mut x = 0.0f32;
        for (i, item) in self.items.iter().enumerate() {
            let child = ctx.tree.add_node("mx.controls.Button");
            let w = SimpleFontMetrics.measure(item, self.font_size).w + 20.0;
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.pos = (x, 0.0);
            cn.explicit = Size::new(w, 24.0);
            cn.measured = Size::new(w, 24.0);
            cn.actual = Size::new(w, 24.0);
            cn.background_color = if self.selected_index == Some(i) { Some(Color(0xFFDDDDDD)) } else { None };
            cn.selected = self.selected_index == Some(i);
            ctx.tree.add_child(id, child);
            x += w;
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let w: Px = self
            .items
            .iter()
            .map(|it| SimpleFontMetrics.measure(it, self.font_size).w + 20.0)
            .sum();
        Size::new(w, 24.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let mut x = 0.0f32;
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let iw = SimpleFontMetrics
                .measure(self.items.get(i).map(|s| s.as_str()).unwrap_or(""), self.font_size)
                .w
                + 20.0;
            let n = ctx.tree.node_mut(c);
            n.pos = (x, 0.0);
            n.actual = Size::new(iw, 24.0);
            n.background_color = if self.selected_index == Some(i) { Some(Color(0xFFDDDDDD)) } else { None };
            n.selected = self.selected_index == Some(i);
            x += iw;
        }
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            if !self.items.is_empty() {
                let mut x = 0.0f32;
                let mut idx = self.items.len() - 1;
                for (i, item) in self.items.iter().enumerate() {
                    let w = SimpleFontMetrics.measure(item, self.font_size).w + 20.0;
                    if ev.local_x < x + w {
                        idx = i;
                        break;
                    }
                    x += w;
                }
                self.selected_index = Some(idx);
            }
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct Text {
    pub text: String,
    pub font_size: Px,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), font_size: 12.0 }
    }
}

impl Component for Text {
    fn class_name(&self) -> &'static str { "mx.controls.Text" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.text.clone();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.text.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        SimpleFontMetrics.measure(&self.text, self.font_size)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

#[derive(Default)]
pub struct VRule;

impl Component for VRule {
    fn class_name(&self) -> &'static str { "mx.controls.VRule" }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(1.0, 0.0)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}
