//! `caurina.transitions.TweenListObj`：单个补间条目（属性级），以及
//! `PropertyInfoObj` 的字段载体。目标以 [`TweenTarget`] 抽象访问数值属性。

use std::collections::BTreeMap;
use std::rc::Rc;
use std::cell::RefCell;

use super::equations::EaseFn;

pub type Callback = Box<dyn FnMut(&[f64])>;

/// 数值属性目标（对应 AS3 的任意 Object / DisplayObject）。
pub trait TweenTarget {
    fn get_property(&self, name: &str) -> Option<f64>;
    fn set_property(&mut self, name: &str, value: f64);
}

pub type TweenTargetRef = Rc<RefCell<dyn TweenTarget>>;

impl std::fmt::Debug for dyn TweenTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TweenTarget")
    }
}

/// 通用数值属性容器（测试与演示用）。
#[derive(Clone, Debug, Default)]
pub struct TweenObject {
    pub values: BTreeMap<String, f64>,
}

impl TweenObject {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with(mut self, name: &str, value: f64) -> Self {
        self.values.insert(name.to_string(), value);
        self
    }
    pub fn get(&self, name: &str) -> Option<f64> {
        self.values.get(name).copied()
    }
}

impl TweenTarget for TweenObject {
    fn get_property(&self, name: &str) -> Option<f64> {
        self.values.get(name).copied()
    }
    fn set_property(&mut self, name: &str, value: f64) {
        self.values.insert(name.to_string(), value);
    }
}

/// 特殊属性：读取/写入走自定义函数（对应 `SpecialProperty`）。
pub struct SpecialProperty {
    pub get_value: Box<dyn Fn(&dyn TweenTarget) -> Option<f64>>,
    pub set_value: Box<dyn Fn(&mut dyn TweenTarget, f64)>,
    pub parameters: Vec<f64>,
}

/// 特殊属性修改器：过渡评估后对数值做二次变换（对应 `SpecialPropertyModifier`）。
pub type SpecialPropertyModifier = Box<dyn Fn(f64, &[f64]) -> f64>;

/// 特殊属性拆分器：一个数值端点拆成多个子属性（对应 `SpecialPropertySplitter`）。
pub type SpecialPropertySplitter = Box<dyn Fn(f64) -> Vec<(String, f64)>>;

/// 单条补间（对应 `TweenListObj` 的全部字段）。
pub struct Tween {
    pub target: TweenTargetRef,
    pub name: String,
    pub value_start: f64,
    pub value_complete: f64,
    pub time_start: f64,
    pub time_complete: f64,
    pub use_frames: bool,
    pub transition_name: String,
    pub transition: EaseFn,
    pub transition_params: Vec<f64>,
    pub skip_updates: bool,
    pub updates_skipped: i32,
    pub on_start: Option<Callback>,
    pub on_start_params: Vec<f64>,
    pub on_update: Option<Callback>,
    pub on_update_params: Vec<f64>,
    pub on_complete: Option<Callback>,
    pub on_complete_params: Vec<f64>,
    pub on_overwrite: Option<Callback>,
    pub on_overwrite_params: Vec<f64>,
    pub on_error: Option<Callback>,
    pub on_error_params: Vec<f64>,
    pub rounded: bool,
    pub is_paused: bool,
    pub time_paused: f64,
    pub is_caller: bool,
    pub count: i32,
    pub times_called: i32,
    pub wait_frames: i32,
    pub has_started: bool,
}

impl Tween {
    pub fn duration(&self) -> f64 {
        self.time_complete - self.time_start
    }
    pub fn is_finished(&self, now: f64) -> bool {
        now >= self.time_complete
    }
    pub fn is_waiting(&self, now: f64) -> bool {
        now < self.time_start
    }
}

impl std::fmt::Debug for Tween {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tween")
            .field("name", &self.name)
            .field("value_start", &self.value_start)
            .field("value_complete", &self.value_complete)
            .field("time_start", &self.time_start)
            .field("time_complete", &self.time_complete)
            .field("use_frames", &self.use_frames)
            .field("transition", &self.transition_name)
            .field("rounded", &self.rounded)
            .field("is_paused", &self.is_paused)
            .field("is_caller", &self.is_caller)
            .field("count", &self.count)
            .field("times_called", &self.times_called)
            .field("has_started", &self.has_started)
            .finish()
    }
}

/// `getTweens` 的快照（`TweenListObj.clone` 的只读视图）。
#[derive(Clone, Debug, PartialEq)]
pub struct TweenInfo {
    pub name: String,
    pub value_start: f64,
    pub value_complete: f64,
    pub time_start: f64,
    pub time_complete: f64,
    pub use_frames: bool,
    pub transition: String,
    pub rounded: bool,
    pub is_paused: bool,
    pub is_caller: bool,
    pub count: i32,
    pub times_called: i32,
    pub has_started: bool,
}

impl TweenInfo {
    pub fn from_tween(tween: &Tween) -> Self {
        Self {
            name: tween.name.clone(),
            value_start: tween.value_start,
            value_complete: tween.value_complete,
            time_start: tween.time_start,
            time_complete: tween.time_complete,
            use_frames: tween.use_frames,
            transition: tween.transition_name.clone(),
            rounded: tween.rounded,
            is_paused: tween.is_paused,
            is_caller: tween.is_caller,
            count: tween.count,
            times_called: tween.times_called,
            has_started: tween.has_started,
        }
    }
}