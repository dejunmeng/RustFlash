//! `caurina.transitions.Tweener`：补间引擎（静态类 → 实例化引擎）。
//!
//! `addTween(target, properties)`：`properties.time`（秒，默认 1）、
//! `delay`（秒）、`transition`（默认 `linear`）、`transitionParams`、
//! `onStart/onUpdate/onComplete/onOverwrite/onError` + `*Params`、
//! `rounded`、`skipUpdates`、`useFrames`、`waitFrames`、`count`，以及
//! 任意数值属性端点。`addCaller` 在延迟后回调。时间以毫秒计，
//! `updateTime` 推进毫秒时钟、`updateFrame` 推进帧时钟（`useFrames`
//! 的补间用帧时钟）；`setTimeScale` 缩放 `updateTime` 的增量。
//! 同目标同属性的新补间会覆盖旧补间并触发其 `onOverwrite`。

use super::equations::{builtin_transitions, EaseFn};
use super::tween::{
    Callback, SpecialProperty, SpecialPropertyModifier, SpecialPropertySplitter, Tween,
    TweenInfo, TweenTargetRef,
};
use std::collections::BTreeMap;
use std::rc::Rc;

pub const VERSION: &str = "AS3 1.31.74";

/// `addTween` 的属性包。
#[derive(Default)]
pub struct TweenProps {
    pub time: f64,
    pub delay: f64,
    pub transition: Option<String>,
    pub transition_params: Vec<f64>,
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
    pub skip_updates: bool,
    pub use_frames: bool,
    pub wait_frames: i32,
    pub count: i32,
    /// 数值属性端点（属性名 → 目标值）。
    pub values: Vec<(String, f64)>,
}

impl TweenProps {
    pub fn new() -> Self {
        Self {
            time: 1.0,
            count: 1,
            ..Default::default()
        }
    }
    pub fn to(mut self, name: &str, value: f64) -> Self {
        self.values.push((name.to_string(), value));
        self
    }
    pub fn transition(mut self, name: &str) -> Self {
        self.transition = Some(name.to_string());
        self
    }
    pub fn delay(mut self, seconds: f64) -> Self {
        self.delay = seconds;
        self
    }
    pub fn time(mut self, seconds: f64) -> Self {
        self.time = seconds;
        self
    }
}

pub struct Tweener {
    tween_list: Vec<Tween>,
    current_time: f64,
    current_frame: i32,
    time_scale: f64,
    engine_started: bool,
    transition_list: BTreeMap<String, EaseFn>,
    special_properties: BTreeMap<String, SpecialProperty>,
    special_modifiers: BTreeMap<String, (SpecialPropertyModifier, Vec<f64>)>,
    special_splitters: BTreeMap<String, (SpecialPropertySplitter, Vec<f64>)>,
    errors: Vec<String>,
}

impl Tweener {
    pub fn new() -> Self {
        let mut engine = Self {
            tween_list: Vec::new(),
            current_time: 0.0,
            current_frame: 0,
            time_scale: 1.0,
            engine_started: false,
            transition_list: BTreeMap::new(),
            special_properties: BTreeMap::new(),
            special_modifiers: BTreeMap::new(),
            special_splitters: BTreeMap::new(),
            errors: Vec::new(),
        };
        for (name, func) in builtin_transitions() {
            engine.register_transition(name, func);
        }
        engine
    }

    pub fn get_version(&self) -> &'static str {
        VERSION
    }
    pub fn errors(&self) -> &[String] {
        &self.errors
    }
    pub fn current_time(&self) -> f64 {
        self.current_time
    }
    pub fn current_frame(&self) -> i32 {
        self.current_frame
    }
    pub fn is_engine_started(&self) -> bool {
        self.engine_started
    }
    pub fn set_time_scale(&mut self, scale: f64) {
        self.time_scale = scale;
    }
    pub fn time_scale(&self) -> f64 {
        self.time_scale
    }
    pub fn get_current_tweening_time(&self) -> f64 {
        self.current_time
    }

    pub fn register_transition(&mut self, name: &str, func: EaseFn) {
        self.transition_list.insert(name.to_lowercase(), func);
    }

    pub fn register_special_property(
        &mut self,
        name: &str,
        get_value: impl Fn(&dyn super::tween::TweenTarget) -> Option<f64> + 'static,
        set_value: impl Fn(&mut dyn super::tween::TweenTarget, f64) + 'static,
        parameters: Vec<f64>,
    ) {
        self.special_properties.insert(
            name.to_string(),
            SpecialProperty {
                get_value: Box::new(get_value),
                set_value: Box::new(set_value),
                parameters,
            },
        );
    }

    pub fn register_special_property_modifier(
        &mut self,
        name: &str,
        modify: impl Fn(f64, &[f64]) -> f64 + 'static,
        parameters: Vec<f64>,
    ) {
        self.special_modifiers
            .insert(name.to_string(), (Box::new(modify), parameters));
    }

    pub fn register_special_property_splitter(
        &mut self,
        name: &str,
        split: impl Fn(f64) -> Vec<(String, f64)> + 'static,
        parameters: Vec<f64>,
    ) {
        self.special_splitters
            .insert(name.to_string(), (Box::new(split), parameters));
    }

    /// 添加补间；过渡名未知或属性不可读时记录错误并返回 `false`。
    pub fn add_tween(&mut self, target: TweenTargetRef, mut props: TweenProps) -> bool {
        let transition_name = props.transition.clone().unwrap_or_else(|| "linear".to_string());
        let transition = match self.transition_list.get(&transition_name.to_lowercase()) {
            Some(func) => *func,
            None => {
                self.errors.push(format!(
                    "Tweener: unknown transition '{transition_name}'"
                ));
                return false;
            }
        };
        if props.values.is_empty() {
            return false;
        }
        let (time_start, time_complete) = if props.use_frames {
            let start = self.current_frame as f64 + props.wait_frames as f64;
            (start, start + props.time)
        } else {
            let start = self.current_time + props.delay * 1000.0;
            (start, start + props.time * 1000.0)
        };
        let count = if props.count <= 0 { 1 } else { props.count };
        let mut callbacks_attached = false;
        for (name, value_complete) in std::mem::take(&mut props.values) {
            // 拆分器：一个端点拆成多个子属性补间
            let expanded: Vec<(String, f64)> = if let Some((split, _)) =
                self.special_splitters.get(&name)
            {
                split(value_complete)
            } else {
                vec![(name.clone(), value_complete)]
            };
            let expanded_len = expanded.len();
            for (sub_name, sub_value) in expanded {
                self.remove_matching(target.clone(), &sub_name);
                let mut tween = Tween {
                    target: target.clone(),
                    name: sub_name,
                    value_start: 0.0,
                    value_complete: sub_value,
                    time_start,
                    time_complete,
                    use_frames: props.use_frames,
                    transition_name: transition_name.clone(),
                    transition,
                    transition_params: props.transition_params.clone(),
                    skip_updates: props.skip_updates,
                    updates_skipped: 0,
                    on_start: None,
                    on_start_params: props.on_start_params.clone(),
                    on_update: None,
                    on_update_params: props.on_update_params.clone(),
                    on_complete: None,
                    on_complete_params: props.on_complete_params.clone(),
                    on_overwrite: None,
                    on_overwrite_params: props.on_overwrite_params.clone(),
                    on_error: None,
                    on_error_params: props.on_error_params.clone(),
                    rounded: props.rounded,
                    is_paused: false,
                    time_paused: 0.0,
                    is_caller: false,
                    count,
                    times_called: 0,
                    wait_frames: props.wait_frames,
                    has_started: false,
                };
                // 回调只挂在第一个子补间上，避免拆分后重复调用
                if !callbacks_attached {
                    callbacks_attached = true;
                    tween.on_start = props.on_start.take();
                    tween.on_update = props.on_update.take();
                    tween.on_complete = props.on_complete.take();
                    tween.on_overwrite = props.on_overwrite.take();
                    tween.on_error = props.on_error.take();
                }
                let _ = expanded_len;
                self.tween_list.push(tween);
            }
        }
        self.engine_started = true;
        true
    }

    /// 延迟回调：`delay` 秒后调用 `callback(params)`，`count` 次重复。
    pub fn add_caller(
        &mut self,
        target: TweenTargetRef,
        delay: f64,
        count: i32,
        wait_frames: i32,
        use_frames: bool,
        callback: Callback,
        params: Vec<f64>,
    ) {
        let (time_start, time_complete) = if use_frames {
            let start = self.current_frame as f64 + wait_frames as f64;
            (start, start)
        } else {
            let start = self.current_time + delay * 1000.0;
            (start, start)
        };
        self.tween_list.push(Tween {
            target,
            name: "caller".to_string(),
            value_start: 0.0,
            value_complete: 0.0,
            time_start,
            time_complete,
            use_frames,
            transition_name: "linear".to_string(),
            transition: super::equations::ease_none,
            transition_params: Vec::new(),
            skip_updates: false,
            updates_skipped: 0,
            on_start: None,
            on_start_params: Vec::new(),
            on_update: None,
            on_update_params: Vec::new(),
            on_complete: Some(callback),
            on_complete_params: params,
            on_overwrite: None,
            on_overwrite_params: Vec::new(),
            on_error: None,
            on_error_params: Vec::new(),
            rounded: false,
            is_paused: false,
            time_paused: 0.0,
            is_caller: true,
            count: if count <= 0 { 1 } else { count },
            times_called: 0,
            wait_frames,
            has_started: false,
        });
        self.engine_started = true;
    }

    /// 推进毫秒时钟（增量受 `timeScale` 缩放）。
    pub fn update_time(&mut self, delta_ms: f64) {
        self.current_time += delta_ms * self.time_scale;
        self.update_tweens();
    }

    /// 推进一帧（帧时钟 +1），`useFrames` 补间按帧更新。
    pub fn update_frame(&mut self) {
        self.current_frame += 1;
        self.update_tweens();
    }

    /// 逐帧入口：同时推进帧时钟与默认 16.7ms 的时间时钟。
    pub fn on_enter_frame(&mut self) {
        self.current_frame += 1;
        self.current_time += 1000.0 / 60.0 * self.time_scale;
        self.update_tweens();
    }

    fn update_tweens(&mut self) {
        let mut i = self.tween_list.len();
        while i > 0 {
            i -= 1;
            if self.tween_list[i].is_paused {
                continue;
            }
            let now = if self.tween_list[i].use_frames {
                self.current_frame as f64
            } else {
                self.current_time
            };
            if self.tween_list[i].is_waiting(now) {
                continue;
            }
            let finished = self.update_tween_by_index(i, now);
            if finished {
                self.tween_list.remove(i);
                if self.tween_list.is_empty() {
                    self.engine_started = false;
                }
            }
        }
    }

    /// 更新单条补间；返回 `true` 表示已完成全部次数、应移除。
    fn update_tween_by_index(&mut self, index: usize, now: f64) -> bool {
        // 先取回调与标量快照，避免借用冲突
        let (name, target, mut value_start, value_complete, time_start, time_complete, transition,
             transition_params, rounded, skip_updates, is_caller, count, times_called,
             has_started) = {
            let t = &self.tween_list[index];
            (
                t.name.clone(),
                t.target.clone(),
                t.value_start,
                t.value_complete,
                t.time_start,
                t.time_complete,
                t.transition,
                t.transition_params.clone(),
                t.rounded,
                t.skip_updates,
                t.is_caller,
                t.count,
                t.times_called,
                t.has_started,
            )
        };
        let duration = (time_complete - time_start).max(f64::EPSILON);

        if !has_started {
            let start = if is_caller {
                0.0
            } else {
                self.read_property(&target, &name).unwrap_or(0.0)
            };
            self.tween_list[index].value_start = start;
            value_start = start;
            self.tween_list[index].has_started = true;
            let params = self.tween_list[index].on_start_params.clone();
            if let Some(on_start) = &mut self.tween_list[index].on_start {
                on_start(&params);
            }
        }

        if now >= time_complete {
            if !is_caller {
                let value = if rounded { value_complete.round() } else { value_complete };
                self.write_property(&target, &name, value);
            }
            let params = self.tween_list[index].on_complete_params.clone();
            if let Some(on_complete) = &mut self.tween_list[index].on_complete {
                on_complete(&params);
            }
            let times_called = times_called + 1;
            self.tween_list[index].times_called = times_called;
            if times_called < count {
                // 重复：平移时间窗，等待下一次（onComplete 已触发）
                self.tween_list[index].time_start += duration;
                self.tween_list[index].time_complete += duration;
                self.tween_list[index].has_started = false;
                return false;
            }
            return true;
        }
        if is_caller {
            return false;
        }
        if skip_updates {
            self.tween_list[index].updates_skipped += 1;
            return false;
        }
        let elapsed = (now - time_start).min(duration);
        let mut value = transition(value_start, value_complete, elapsed, duration, &transition_params);
        if let Some((modifier, params)) = self.special_modifiers.get(&name) {
            value = modifier(value, params);
        }
        if rounded {
            value = value.round();
        }
        self.write_property(&target, &name, value);
        let params = self.tween_list[index].on_update_params.clone();
        if let Some(on_update) = &mut self.tween_list[index].on_update {
            on_update(&params);
        }
        false
    }

    fn read_property(&self, target: &TweenTargetRef, name: &str) -> Option<f64> {
        if let Some(special) = self.special_properties.get(name) {
            return (special.get_value)(&*target.borrow());
        }
        target.borrow().get_property(name)
    }

    fn write_property(&self, target: &TweenTargetRef, name: &str, value: f64) {
        if let Some(special) = self.special_properties.get(name) {
            (special.set_value)(&mut *target.borrow_mut(), value);
        } else {
            target.borrow_mut().set_property(name, value);
        }
    }

    /// 移除同目标同属性的既有补间并触发其 `onOverwrite`。
    fn remove_matching(&mut self, target: TweenTargetRef, name: &str) {
        let mut i = self.tween_list.len();
        while i > 0 {
            i -= 1;
            let matched = Rc::ptr_eq(&self.tween_list[i].target, &target)
                && self.tween_list[i].name == name
                && !self.tween_list[i].is_caller;
            if matched {
                let mut tween = self.tween_list.remove(i);
                if let Some(mut on_overwrite) = tween.on_overwrite.take() {
                    on_overwrite(&tween.on_overwrite_params);
                }
            }
        }
    }

    pub fn is_tweening(&self, target: &TweenTargetRef, property: Option<&str>) -> bool {
        self.tween_list.iter().any(|t| {
            Rc::ptr_eq(&t.target, target)
                && property.map(|p| t.name == p).unwrap_or(true)
                && !t.is_paused
        })
    }

    pub fn get_tweens(
        &self,
        target: &TweenTargetRef,
        property: Option<&str>,
    ) -> Vec<TweenInfo> {
        self.tween_list
            .iter()
            .filter(|t| {
                Rc::ptr_eq(&t.target, target)
                    && property.map(|p| t.name == p).unwrap_or(true)
            })
            .map(TweenInfo::from_tween)
            .collect()
    }

    pub fn get_tween_count(&self, target: &TweenTargetRef, property: Option<&str>) -> i32 {
        self.get_tweens(target, property).len() as i32
    }

    pub fn pause_tweens(&mut self, target: &TweenTargetRef, properties: Option<&[&str]>) {
        for tween in &mut self.tween_list {
            if Rc::ptr_eq(&tween.target, target)
                && !tween.is_paused
                && properties.map(|ps| ps.contains(&tween.name.as_str())).unwrap_or(true)
            {
                tween.is_paused = true;
                tween.time_paused = if tween.use_frames {
                    self.current_frame as f64
                } else {
                    self.current_time
                };
            }
        }
    }

    pub fn resume_tweens(&mut self, target: &TweenTargetRef, properties: Option<&[&str]>) {
        for tween in &mut self.tween_list {
            if Rc::ptr_eq(&tween.target, target)
                && tween.is_paused
                && properties.map(|ps| ps.contains(&tween.name.as_str())).unwrap_or(true)
            {
                let now = if tween.use_frames {
                    self.current_frame as f64
                } else {
                    self.current_time
                };
                let shift = now - tween.time_paused;
                tween.time_start += shift;
                tween.time_complete += shift;
                tween.is_paused = false;
            }
        }
    }

    pub fn pause_all_tweens(&mut self) {
        for tween in &mut self.tween_list {
            if !tween.is_paused {
                tween.is_paused = true;
                tween.time_paused = if tween.use_frames {
                    self.current_frame as f64
                } else {
                    self.current_time
                };
            }
        }
    }

    pub fn resume_all_tweens(&mut self) {
        for target_set in self
            .tween_list
            .iter()
            .map(|t| Rc::clone(&t.target))
            .collect::<Vec<_>>()
        {
            self.resume_tweens(&target_set, None);
        }
    }

    pub fn remove_tweens(&mut self, target: &TweenTargetRef, properties: Option<&[&str]>) {
        self.tween_list.retain(|t| {
            !(Rc::ptr_eq(&t.target, target)
                && properties.map(|ps| ps.contains(&t.name.as_str())).unwrap_or(true))
        });
        if self.tween_list.is_empty() {
            self.engine_started = false;
        }
    }

    pub fn remove_all_tweens(&mut self) {
        self.tween_list.clear();
        self.engine_started = false;
    }

    /// 移除与时间窗 `[time_start, time_complete]` 重叠的补间（对应
    /// `removeTweensByTime`；`target` 为 `None` 时不限目标）。
    pub fn remove_tweens_by_time(
        &mut self,
        time_start: f64,
        time_complete: f64,
        target: Option<&TweenTargetRef>,
    ) {
        self.tween_list.retain(|t| {
            let in_range = t.time_start < time_complete && t.time_complete > time_start;
            !(in_range && target.map(|tg| Rc::ptr_eq(&t.target, tg)).unwrap_or(true))
        });
    }
}

impl Default for Tweener {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Tweener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tweener")
            .field("current_time", &self.current_time)
            .field("current_frame", &self.current_frame)
            .field("time_scale", &self.time_scale)
            .field("engine_started", &self.engine_started)
            .field("tween_count", &self.tween_list.len())
            .field("transitions", &self.transition_list.len())
            .finish()
    }
}