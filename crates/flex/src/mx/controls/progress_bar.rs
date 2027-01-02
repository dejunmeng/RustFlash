//! mx.controls.ProgressBar：标准 Flex 进度条行为。
//!
//! 对齐 Flex SDK `mx.controls.ProgressBar`：
//! - `mode`：`"event"` | `"poll"` | `"manual"`。
//! - `minimum`（0）/`maximum`（100）/`value`；`setProgress(value, maximum)`。
//! - `indeterminate`：不确定模式（无百分比，绘制游动的条块）。
//! - `label` 格式串：`%1` = 已加载，`%2` = 总量，`%3` = 百分比（默认显示 "N%"）。
//! - `labelPlacement`：`"bottom"`（默认）| `"top"` | `"center"` | `"left"` | `"right"`。
//! - `direction`：`"left-to-right"`（默认）| `"right-to-left"`。
//! - `showLabel`（默认 true）。
//! - 事件：`progress`、`complete`。
//!
//! 绘制沿用 `DrawOp`（背景 + 填充 + 文本标签 + 不确定模式游条），后端无关。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px,
    SimpleFontMetrics, Size, TextMeasurer,
};

/// 进度条测量默认宽度（Flex `UIComponent.DEFAULT_MEASURED_WIDTH` = 160）。
pub const DEFAULT_WIDTH: Px = 160.0;
/// 进度条测量默认高度（Flex `UIComponent.DEFAULT_MEASURED_HEIGHT` = 22）。
pub const DEFAULT_HEIGHT: Px = 22.0;
/// 默认标签格式串（Flex 资源 `controls.label` = "LOADING %3%%"）。
pub const DEFAULT_LABEL: &str = "LOADING %3%%";
/// 不确定模式条块移动间隔（Flex 样式 `indeterminateMoveInterval` = 26）。
pub const INDETERMINATE_MOVE_INTERVAL: Px = 26.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressBarMode {
    Event,
    Poll,
    Manual,
}

impl ProgressBarMode {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "poll" => ProgressBarMode::Poll,
            "manual" => ProgressBarMode::Manual,
            _ => ProgressBarMode::Event,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            ProgressBarMode::Event => "event",
            ProgressBarMode::Poll => "poll",
            ProgressBarMode::Manual => "manual",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressLabelPlacement {
    Bottom,
    Top,
    Center,
    Left,
    Right,
}

impl ProgressLabelPlacement {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "top" => ProgressLabelPlacement::Top,
            "center" => ProgressLabelPlacement::Center,
            "left" => ProgressLabelPlacement::Left,
            "right" => ProgressLabelPlacement::Right,
            _ => ProgressLabelPlacement::Bottom,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            ProgressLabelPlacement::Bottom => "bottom",
            ProgressLabelPlacement::Top => "top",
            ProgressLabelPlacement::Center => "center",
            ProgressLabelPlacement::Left => "left",
            ProgressLabelPlacement::Right => "right",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProgressBar {
    pub mode: ProgressBarMode,
    pub minimum: Px,
    pub maximum: Px,
    pub value: Px,
    pub indeterminate: bool,
    /// `label`（默认 "LOADING %3%%"）；None 表示使用默认资源串。
    pub label: Option<String>,
    pub label_placement: ProgressLabelPlacement,
    pub direction_left_to_right: bool,
    pub show_label: bool,
    pub font_size: Px,
    /// 数值显示转换系数（对应 `conversion`，默认 1）。
    pub conversion: Px,
    /// 不确定模式/动画相位（宿主每帧推进）。
    pub phase: Px,
    pub progress_events: usize,
    pub complete_events: usize,
}

impl Default for ProgressBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressBar {
    pub fn new() -> Self {
        Self {
            mode: ProgressBarMode::Event,
            minimum: 0.0,
            maximum: 100.0,
            value: 0.0,
            indeterminate: false,
            label: None,
            label_placement: ProgressLabelPlacement::Bottom,
            direction_left_to_right: true,
            show_label: true,
            font_size: 11.0,
            conversion: 1.0,
            phase: 0.0,
            progress_events: 0,
            complete_events: 0,
        }
    }
    pub fn with_value(mut self, value: Px, maximum: Px) -> Self {
        self.set_progress(value, maximum);
        self
    }
    pub fn with_mode(mut self, mode: ProgressBarMode) -> Self {
        self.mode = mode;
        self
    }
    pub fn indeterminate(mut self) -> Self {
        self.indeterminate = true;
        self
    }
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// `setProgress(value, maximum)`：更新数值并约束到 `[minimum, maximum]`。
    pub fn set_progress(&mut self, value: Px, maximum: Px) {
        if maximum.is_finite() {
            self.maximum = maximum.max(self.minimum);
        }
        self.value = value.clamp(self.minimum, self.maximum);
        self.progress_events += 1;
        if self.percent_complete() >= 100.0 && self.value > 0.0 && !self.indeterminate {
            self.complete_events += 1;
        }
    }

    /// 完成百分比（Flex `percentComplete` 语义）。
    pub fn percent_complete(&self) -> Px {
        if self.value < self.minimum || self.maximum < self.minimum {
            return 0.0;
        }
        if (self.maximum - self.minimum).abs() < f32::EPSILON {
            return 0.0;
        }
        let perc = 100.0 * (self.value - self.minimum) / (self.maximum - self.minimum);
        if perc.is_nan() || perc < 0.0 {
            0.0
        } else if perc > 100.0 {
            100.0
        } else {
            perc
        }
    }

    /// 标签格式串（对应 Flex `label` getter，默认 "LOADING %3%%"）。
    pub fn label_template(&self) -> &str {
        self.label.as_deref().unwrap_or(DEFAULT_LABEL)
    }

    /// 按 Flex `getFullLabelText()` 规则格式化标签文本。
    pub fn display_label(&self) -> String {
        let template = self.label_template();
        let current = self.value.max(0.0) / self.conversion.max(f32::EPSILON);
        let total = self.maximum.max(0.0) / self.conversion.max(f32::EPSILON);
        if self.indeterminate {
            let mut s = template.replace("%1", &format!("{}", current.floor()));
            s = s.replace("%2", "??");
            s = s.replace("%3", "");
            s = s.replace("%%", "");
            s
        } else {
            let pct = self.percent_complete().floor();
            let mut s = template.replace("%1", &format!("{}", current.floor()));
            s = s.replace("%2", &format!("{}", total.floor()));
            s = s.replace("%3", &format!("{}", pct));
            s.replace("%%", "%")
        }
    }
}

/// 替换 Flex 标签格式串中的 `%1`/`%2`/`%3` 与 `%%`（确定模式）。
pub fn format_label(template: &str, loaded: Px, total: Px, percent: Px) -> String {
    let mut s = template.replace("%1", &format_num(loaded));
    s = s.replace("%2", &format_num(total));
    s = s.replace("%3", &format_num(percent));
    s.replace("%%", "%")
}

fn format_num(v: Px) -> String {
    format!("{}", v.floor() as i64)
}

impl Component for ProgressBar {
    fn class_name(&self) -> &'static str {
        "mx.controls.ProgressBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.display_label();
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.display_label();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let label_h = if self.show_label && self.label_placement == ProgressLabelPlacement::Bottom {
            SimpleFontMetrics.measure("0%", self.font_size).h
        } else {
            0.0
        };
        Size::new(DEFAULT_WIDTH, DEFAULT_HEIGHT + label_h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops: Vec<DrawOp> = Vec::new();
        let label = self.display_label();
        let label_m = SimpleFontMetrics.measure(&label, self.font_size);
        // 标签位置预留
        let (bar_x, bar_y, bar_w, bar_h) = match self.label_placement {
            ProgressLabelPlacement::Bottom if self.show_label => (0.0, 0.0, w, (h - label_m.h - 2.0).max(8.0)),
            ProgressLabelPlacement::Top if self.show_label => (0.0, label_m.h + 2.0, w, (h - label_m.h - 2.0).max(8.0)),
            ProgressLabelPlacement::Left if self.show_label => (
                label_m.w + 4.0,
                0.0,
                (w - label_m.w - 4.0).max(8.0),
                h,
            ),
            ProgressLabelPlacement::Right if self.show_label => (
                0.0,
                0.0,
                (w - label_m.w - 4.0).max(8.0),
                h,
            ),
            _ => (0.0, 0.0, w, h),
        };
        ops.push(DrawOp::Rect {
            x: bar_x,
            y: bar_y,
            w: bar_w,
            h: bar_h,
            fill: Some(0xFFF2F2F2),
            border: Some((0xFFA8A8A8, 1.0)),
        });
        let inner_x = bar_x + 1.0;
        let inner_y = bar_y + 1.0;
        let inner_w = (bar_w - 2.0).max(0.0);
        let inner_h = (bar_h - 2.0).max(0.0);
        if self.indeterminate {
            // 游动条块：1/4 宽度，按 phase 移动。
            let seg_w = (inner_w * 0.25).max(8.0);
            let range = (inner_w - seg_w).max(0.0);
            let offset = if range > 0.0 {
                (self.phase.rem_euclid(1.0)) * (inner_w + seg_w) - seg_w
            } else {
                0.0
            };
            let sx = inner_x + offset.max(0.0).min(range);
            ops.push(DrawOp::Rect {
                x: sx,
                y: inner_y,
                w: seg_w,
                h: inner_h,
                fill: Some(0xFF4A90D9),
                border: None,
            });
        } else {
            let frac = (self.percent_complete() / 100.0).clamp(0.0, 1.0);
            let fill_w = inner_w * frac;
            let fx = if self.direction_left_to_right {
                inner_x
            } else {
                inner_x + inner_w - fill_w
            };
            if fill_w > 0.0 {
                ops.push(DrawOp::Rect {
                    x: fx,
                    y: inner_y,
                    w: fill_w,
                    h: inner_h,
                    fill: Some(0xFF4A90D9),
                    border: None,
                });
            }
        }
        if self.show_label {
            let (lx, ly) = match self.label_placement {
                ProgressLabelPlacement::Top => ((w - label_m.w) * 0.5, 0.0),
                ProgressLabelPlacement::Bottom => ((w - label_m.w) * 0.5, h - label_m.h),
                ProgressLabelPlacement::Center => ((w - label_m.w) * 0.5, (h - label_m.h) * 0.5),
                ProgressLabelPlacement::Left => (0.0, (h - label_m.h) * 0.5),
                ProgressLabelPlacement::Right => (w - label_m.w, (h - label_m.h) * 0.5),
            };
            let color = if self.label_placement == ProgressLabelPlacement::Center {
                0xFFFFFFFF
            } else {
                0xFF333333
            };
            ops.push(DrawOp::Text {
                pivot_x: 0.0,
                pivot_y: 0.0,
                offset_x: lx,
                offset_y: ly,
                text: label,
                w: label_m.w + 2.0,
                h: label_m.h,
                size: self.font_size,
                color,
                angle_deg: 0.0,
            });
        }
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(ops));
        n.text = self.display_label();
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::EffectEnd || ev.kind == EventKind::Change {
            // 宿主可推进不确定模式相位。
            self.phase = (self.phase + 0.1).rem_euclid(1.0);
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn progress_label_formats() {
        let mut pb = ProgressBar::new();
        pb.set_progress(50.0, 100.0);
        assert_eq!(pb.percent_complete(), 50.0);
        // 默认模板 "LOADING %3%%"。
        assert_eq!(pb.display_label(), "LOADING 50%");
        assert_eq!(format_label("%1 of %2 (%3%%)", 3.0, 4.0, 75.0), "3 of 4 (75%)");
    }

    #[test]
    fn progress_clamps_and_draws() {
        let mut root = UiRoot::new(300.0, 100.0);
        let id = root.mount(Some(Box::new(ProgressBar::new().with_value(150.0, 100.0))), None);
        root.validate();
        let pb = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<ProgressBar>())
            .unwrap();
        assert_eq!(pb.value, 100.0);
        assert_eq!(pb.complete_events, 1);
        assert!(root.tree.node(id).custom_draw.is_some());
    }

    #[test]
    fn indeterminate_label_has_no_percent() {
        let pb = ProgressBar::new().indeterminate();
        assert_eq!(pb.display_label(), "LOADING ");
        assert_eq!(pb.percent_complete(), 0.0);
    }
}
