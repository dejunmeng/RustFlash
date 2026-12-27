//! `caurina.transitions.properties.DisplayShortcuts`：显示对象属性模型。
//!
//! 数值属性直接走 [`TweenTarget`]：`x`、`y`、`rotation`、`scaleX`、
//! `scaleY`、`alpha`、`width`、`height`、`currentFrame`；特殊属性：
//! `autoAlpha`（`alpha` 同时控制 `visible`）、`frame`（整型，≥1，
//! 对应 `gotoAndStop`）、`scrollRect` 拆分器（`x/y/width/height`）。

use super::super::tween::TweenTarget;
use super::super::tweener::Tweener as Engine;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default)]
pub struct DisplayState {
    pub x: f64,
    pub y: f64,
    pub rotation: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub alpha: f64,
    pub visible: bool,
    pub width: f64,
    pub height: f64,
    pub current_frame: i32,
    pub scroll_rect: Option<ScrollRect>,
}

impl DisplayState {
    pub fn new() -> Self {
        Self {
            scale_x: 1.0,
            scale_y: 1.0,
            alpha: 1.0,
            visible: true,
            current_frame: 1,
            ..Default::default()
        }
    }
}

impl TweenTarget for DisplayState {
    fn get_property(&self, name: &str) -> Option<f64> {
        Some(match name {
            "x" => self.x,
            "y" => self.y,
            "rotation" => self.rotation,
            "scaleX" => self.scale_x,
            "scaleY" => self.scale_y,
            "alpha" => self.alpha,
            "visible" => if self.visible { 1.0 } else { 0.0 },
            "width" => self.width,
            "height" => self.height,
            "currentFrame" => self.current_frame as f64,
            "scrollRect_x" => self.scroll_rect.map(|r| r.x).unwrap_or(0.0),
            "scrollRect_y" => self.scroll_rect.map(|r| r.y).unwrap_or(0.0),
            "scrollRect_width" => self.scroll_rect.map(|r| r.width).unwrap_or(0.0),
            "scrollRect_height" => self.scroll_rect.map(|r| r.height).unwrap_or(0.0),
            _ => return None,
        })
    }
    fn set_property(&mut self, name: &str, value: f64) {
        match name {
            "x" => self.x = value,
            "y" => self.y = value,
            "rotation" => self.rotation = value,
            "scaleX" => self.scale_x = value,
            "scaleY" => self.scale_y = value,
            "alpha" => self.alpha = value,
            "visible" => self.visible = value != 0.0,
            "width" => self.width = value,
            "height" => self.height = value,
            "currentFrame" => self.current_frame = value.round() as i32,
            "scrollRect_x" => self.scroll_rect = Some(ScrollRect {
                x: value,
                y: self.scroll_rect.map(|r| r.y).unwrap_or(0.0),
                width: self.scroll_rect.map(|r| r.width).unwrap_or(0.0),
                height: self.scroll_rect.map(|r| r.height).unwrap_or(0.0),
            }),
            "scrollRect_y" => self.scroll_rect = Some(ScrollRect {
                x: self.scroll_rect.map(|r| r.x).unwrap_or(0.0),
                y: value,
                width: self.scroll_rect.map(|r| r.width).unwrap_or(0.0),
                height: self.scroll_rect.map(|r| r.height).unwrap_or(0.0),
            }),
            "scrollRect_width" => self.scroll_rect = Some(ScrollRect {
                x: self.scroll_rect.map(|r| r.x).unwrap_or(0.0),
                y: self.scroll_rect.map(|r| r.y).unwrap_or(0.0),
                width: value,
                height: self.scroll_rect.map(|r| r.height).unwrap_or(0.0),
            }),
            "scrollRect_height" => self.scroll_rect = Some(ScrollRect {
                x: self.scroll_rect.map(|r| r.x).unwrap_or(0.0),
                y: self.scroll_rect.map(|r| r.y).unwrap_or(0.0),
                width: self.scroll_rect.map(|r| r.width).unwrap_or(0.0),
                height: value,
            }),
            _ => {}
        }
    }
}

/// 向引擎注册 `autoAlpha` / `frame` 特殊属性与 `scale` / `scrollRect` 拆分器。
pub fn init(engine: &mut Engine) {
    engine.register_special_property(
        "autoAlpha",
        |target| target.get_property("alpha"),
        |target, value| {
            target.set_property("alpha", value);
            target.set_property("visible", if value > 0.0 { 1.0 } else { 0.0 });
        },
        Vec::new(),
    );
    engine.register_special_property(
        "frame",
        |target| target.get_property("currentFrame"),
        |target, value| {
            target.set_property("currentFrame", value.max(1.0).round());
        },
        Vec::new(),
    );
    engine.register_special_property_splitter(
        "scale",
        |value| vec![("scaleX".to_string(), value), ("scaleY".to_string(), value)],
        Vec::new(),
    );
}

