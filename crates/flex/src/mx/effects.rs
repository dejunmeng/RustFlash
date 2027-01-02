//! mx.effects.*：Flex 效果（Effect）族。
//!
//! 对齐 Flex SDK `mx.effects.*` 的核心语义：效果为非可视对象，带
//! `duration`（毫秒，默认 500）、`easingFunction`、`repeatCount`（默认 1）、
//! `repeatDelay`（默认 0）、`startDelay`（默认 0）；提供 `play()`/
//! `stop()`/`pause()`/`resume()`/`reverse()`/`end()`，并在 `tick(dt)` 推进时
//! 返回当前插值结果（`EffectSample`）。
//!
//! 支持：`Fade`、`Move`、`Resize`、`Zoom`、`Rotate`、`Blur`、`Glow`、
//! `Dissolve`、`WipeLeft/Right/Up/Down`、`Iris`、`AnimateProperty`、
//! `Parallel`、`Sequence`、`Pause`。

use crate::core::{
    BuildCtx, Component, DirtyFlags, Event, EventKind, NodeId, Px, Size, StyleValue, Tree,
};

/// 缓动函数（Flex 默认 `easingFunction = null` 即线性）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    /// Flex `mx.effects.easing.Bounce.easeOut` 一类可用 `Bounce`。
    BounceOut,
    ElasticOut,
}

impl Easing {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::EaseIn => t * t,
            Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Easing::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - 2.0 * (1.0 - t) * (1.0 - t)
                }
            }
            Easing::BounceOut => bounce_out(t),
            Easing::ElasticOut => elastic_out(t),
        }
    }
}

fn bounce_out(t: f32) -> f32 {
    if t < 1.0 / 2.75 {
        7.5625 * t * t
    } else if t < 2.0 / 2.75 {
        let t = t - 1.5 / 2.75;
        7.5625 * t * t + 0.75
    } else if t < 2.5 / 2.75 {
        let t = t - 2.25 / 2.75;
        7.5625 * t * t + 0.9375
    } else {
        let t = t - 2.625 / 2.75;
        7.5625 * t * t + 0.984375
    }
}

fn elastic_out(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let p = 0.3;
    let s = p / 4.0;
    (2f32.powf(-10.0 * t)) * ((t - s) * (2.0 * std::f32::consts::PI) / p).sin() + 1.0
}

/// 效果的一次插值采样结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectSample {
    pub alpha: Option<f32>,
    pub x: Option<Px>,
    pub y: Option<Px>,
    pub width: Option<Px>,
    pub height: Option<Px>,
    pub rotation: Option<f32>,
    pub scale_x: Option<f32>,
    pub scale_y: Option<f32>,
    pub blur_x: Option<f32>,
    pub blur_y: Option<f32>,
}

/// 效果种类与参数（`None` 表示沿用目标当前值，对齐 Flex 的 `*From`/`*To` 缺省语义）。
#[derive(Clone, Debug, PartialEq)]
pub enum EffectKind {
    Fade { alpha_from: Option<f32>, alpha_to: Option<f32> },
    Move { x_from: Option<Px>, x_to: Option<Px>, y_from: Option<Px>, y_to: Option<Px> },
    Resize { width_from: Option<Px>, width_to: Option<Px>, height_from: Option<Px>, height_to: Option<Px> },
    Zoom { zoom_width_from: Option<f32>, zoom_width_to: Option<f32>, zoom_height_from: Option<f32>, zoom_height_to: Option<f32> },
    Rotate { angle_from: Option<f32>, angle_to: Option<f32> },
    Blur { blur_x_from: Option<f32>, blur_x_to: Option<f32>, blur_y_from: Option<f32>, blur_y_to: Option<f32> },
    Glow,
    Dissolve { alpha_from: Option<f32> },
    Wipe { direction: WipeDirection, show_target: bool },
    Iris { show_target: bool },
    AnimateProperty { property: String, from_value: Option<f32>, to_value: Option<f32> },
    Pause,
    Parallel(Vec<Effect>),
    Sequence(Vec<Effect>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WipeDirection {
    Left,
    Right,
    Up,
    Down,
}

/// `mx.effects.Effect` 基类。
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    /// 毫秒（默认 500）。
    pub duration: f64,
    pub easing: Easing,
    /// 重复次数（默认 1）。
    pub repeat_count: i32,
    pub repeat_delay: f64,
    pub start_delay: f64,
    pub suspend_background_processing: bool,
    /// 播放进度 0..1。
    pub progress: f64,
    pub playing: bool,
    pub paused: bool,
    pub reversed: bool,
    /// 已经过的总时长（毫秒，不含 startDelay）。
    pub elapsed: f64,
    /// 目标当前值（用于缺省 From 值，`play()` 时由调用方设置）。
    pub target_alpha: f32,
    pub target_x: Px,
    pub target_y: Px,
    pub target_width: Px,
    pub target_height: Px,
    pub target_rotation: f32,
}

impl Effect {
    pub fn new(kind: EffectKind) -> Self {
        Self {
            kind,
            duration: 500.0,
            easing: Easing::Linear,
            repeat_count: 1,
            repeat_delay: 0.0,
            start_delay: 0.0,
            suspend_background_processing: false,
            progress: 0.0,
            playing: false,
            paused: false,
            reversed: false,
            elapsed: 0.0,
            target_alpha: 1.0,
            target_x: 0.0,
            target_y: 0.0,
            target_width: 0.0,
            target_height: 0.0,
            target_rotation: 0.0,
        }
    }
    pub fn fade() -> Self {
        Self::new(EffectKind::Fade { alpha_from: None, alpha_to: None })
    }
    pub fn move_() -> Self {
        Self::new(EffectKind::Move { x_from: None, x_to: None, y_from: None, y_to: None })
    }
    pub fn resize() -> Self {
        Self::new(EffectKind::Resize { width_from: None, width_to: None, height_from: None, height_to: None })
    }
    pub fn zoom() -> Self {
        Self::new(EffectKind::Zoom { zoom_width_from: None, zoom_width_to: None, zoom_height_from: None, zoom_height_to: None })
    }
    pub fn rotate() -> Self {
        Self::new(EffectKind::Rotate { angle_from: None, angle_to: None })
    }
    pub fn blur() -> Self {
        Self::new(EffectKind::Blur { blur_x_from: None, blur_x_to: None, blur_y_from: None, blur_y_to: None })
    }
    pub fn wipe(direction: WipeDirection) -> Self {
        Self::new(EffectKind::Wipe { direction, show_target: true })
    }
    pub fn pause() -> Self {
        Self::new(EffectKind::Pause)
    }
    pub fn with_duration(mut self, ms: f64) -> Self {
        self.duration = ms;
        self
    }
    pub fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }
    pub fn with_repeat(mut self, count: i32, delay: f64) -> Self {
        self.repeat_count = count;
        self.repeat_delay = delay;
        self
    }

    /// `play()`：开始播放。
    pub fn play(&mut self) {
        self.playing = true;
        self.paused = false;
        self.elapsed = 0.0;
        self.progress = 0.0;
    }
    /// `stop()`：停止并复位（不回到起始值，仅终止）。
    pub fn stop(&mut self) {
        self.playing = false;
        self.paused = false;
    }
    pub fn pause_effect(&mut self) {
        if self.playing {
            self.paused = true;
        }
    }
    pub fn resume(&mut self) {
        self.paused = false;
    }
    pub fn reverse(&mut self) {
        self.reversed = !self.reversed;
    }
    /// `end()`：直接跳到结束（progress = 1）并停止。
    pub fn end(&mut self) {
        self.progress = 1.0;
        self.elapsed = self.duration;
        self.playing = false;
        self.paused = false;
    }
    pub fn is_playing(&self) -> bool {
        self.playing && !self.paused
    }

    /// 推进 `dt_ms` 毫秒；返回是否刚刚结束（`EffectEnd`）。
    pub fn tick(&mut self, dt_ms: f64) -> bool {
        if !self.playing || self.paused {
            return false;
        }
        if self.start_delay > 0.0 {
            let step = dt_ms.min(self.start_delay);
            self.start_delay -= step;
            let rem = dt_ms - step;
            if rem <= 0.0 {
                return false;
            }
            return self.tick(rem);
        }
        if !self.kind_needs_time() {
            return false;
        }
        let dur = self.duration.max(0.0);
        if dur == 0.0 {
            return self.finish_cycle();
        }
        self.elapsed += dt_ms;
        if self.elapsed >= dur {
            return self.finish_cycle();
        }
        self.progress = (self.elapsed / dur).clamp(0.0, 1.0);
        false
    }

    fn kind_needs_time(&self) -> bool {
        !matches!(self.kind, EffectKind::Pause)
    }

    fn finish_cycle(&mut self) -> bool {
        // repeatCount: 0 表示无限循环；1 表示播放一次；n 表示 n 次；>1 循环。
        if self.repeat_count == 0 || self.repeat_count > 1 {
            if self.repeat_count > 1 {
                self.repeat_count -= 1;
            }
            let delay = self.repeat_delay.min(0.0);
            let _ = delay;
            self.elapsed = 0.0;
            self.progress = 0.0;
            if self.repeat_delay > 0.0 {
                self.start_delay = self.repeat_delay;
            }
            return false;
        }
        self.progress = 1.0;
        self.elapsed = self.duration;
        self.playing = false;
        true
    }

    /// 当前进度下的插值（已应用缓动与反转）。
    pub fn sample(&self) -> EffectSample {
        let mut t = if self.reversed { 1.0 - self.progress } else { self.progress } as f32;
        t = self.easing.apply(t);
        let lerp = |from: f32, to: f32| from + (to - from) * t;
        let mut s = EffectSample::default();
        match &self.kind {
            EffectKind::Fade { alpha_from, alpha_to } => {
                let from = alpha_from.unwrap_or(self.target_alpha);
                let to = alpha_to.unwrap_or(if alpha_from.is_some() { 1.0 - from } else { self.target_alpha });
                s.alpha = Some(lerp(from, to).clamp(0.0, 1.0));
            }
            EffectKind::Move { x_from, x_to, y_from, y_to } => {
                let fx = x_from.unwrap_or(self.target_x);
                let tx = x_to.unwrap_or(self.target_x);
                let fy = y_from.unwrap_or(self.target_y);
                let ty = y_to.unwrap_or(self.target_y);
                s.x = Some(lerp(fx, tx));
                s.y = Some(lerp(fy, ty));
            }
            EffectKind::Resize { width_from, width_to, height_from, height_to } => {
                let fw = width_from.unwrap_or(self.target_width);
                let tw = width_to.unwrap_or(self.target_width);
                let fh = height_from.unwrap_or(self.target_height);
                let th = height_to.unwrap_or(self.target_height);
                s.width = Some(lerp(fw, tw).max(0.0));
                s.height = Some(lerp(fh, th).max(0.0));
            }
            EffectKind::Zoom { zoom_width_from, zoom_width_to, zoom_height_from, zoom_height_to } => {
                let fw = zoom_width_from.unwrap_or(1.0);
                let tw = zoom_width_to.unwrap_or(1.0);
                let fh = zoom_height_from.unwrap_or(1.0);
                let th = zoom_height_to.unwrap_or(1.0);
                s.scale_x = Some(lerp(fw, tw));
                s.scale_y = Some(lerp(fh, th));
                s.width = Some(self.target_width * lerp(fw, tw));
                s.height = Some(self.target_height * lerp(fh, th));
            }
            EffectKind::Rotate { angle_from, angle_to } => {
                let from = angle_from.unwrap_or(self.target_rotation);
                let to = angle_to.unwrap_or(self.target_rotation);
                s.rotation = Some(lerp(from, to));
            }
            EffectKind::Blur { blur_x_from, blur_x_to, blur_y_from, blur_y_to } => {
                let fx = blur_x_from.unwrap_or(0.0);
                let tx = blur_x_to.unwrap_or(0.0);
                let fy = blur_y_from.unwrap_or(0.0);
                let ty = blur_y_to.unwrap_or(0.0);
                s.blur_x = Some(lerp(fx, tx));
                s.blur_y = Some(lerp(fy, ty));
            }
            EffectKind::Glow => {}
            EffectKind::Dissolve { alpha_from } => {
                let from = alpha_from.unwrap_or(self.target_alpha);
                s.alpha = Some(from * (1.0 - t));
            }
            EffectKind::Wipe { show_target, .. } => {
                let v = if *show_target { t } else { 1.0 - t };
                s.scale_x = Some(v);
                s.scale_y = Some(v);
                s.alpha = Some(if v <= 0.0 { 0.0 } else { 1.0 });
            }
            EffectKind::Iris { show_target } => {
                let v = if *show_target { t } else { 1.0 - t };
                s.scale_x = Some(v);
                s.scale_y = Some(v);
                s.alpha = Some(if v <= 0.0 { 0.0 } else { 1.0 });
            }
            EffectKind::AnimateProperty { from_value, to_value, .. } => {
                let from = from_value.unwrap_or(0.0);
                let to = to_value.unwrap_or(0.0);
                s.alpha = Some(lerp(from, to));
            }
            EffectKind::Pause => {}
            EffectKind::Parallel(children) => {
                let mut merged = EffectSample::default();
                for c in children {
                    let cs = c.sample_at(self.progress);
                    merge_sample(&mut merged, cs);
                }
                s = merged;
            }
            EffectKind::Sequence(children) => {
                // 按 duration 比例分配时间。
                let total: f64 = children.iter().map(|c| c.duration.max(1.0)).sum();
                let cur = self.progress * total;
                let mut acc = 0.0;
                for c in children {
                    let d = c.duration.max(1.0);
                    if cur <= acc + d || std::ptr::eq(c, children.last().unwrap()) {
                        let local = ((cur - acc) / d).clamp(0.0, 1.0);
                        s = c.sample_at(local);
                        break;
                    }
                    acc += d;
                }
            }
        }
        s
    }

    /// 以指定进度采样（供 Parallel/Sequence 组合使用）。
    pub fn sample_at(&self, progress: f64) -> EffectSample {
        let mut copy = self.clone();
        copy.progress = progress.clamp(0.0, 1.0);
        copy.sample()
    }
}

fn merge_sample(dst: &mut EffectSample, src: EffectSample) {
    if src.alpha.is_some() {
        dst.alpha = src.alpha;
    }
    if src.x.is_some() {
        dst.x = src.x;
    }
    if src.y.is_some() {
        dst.y = src.y;
    }
    if src.width.is_some() {
        dst.width = src.width;
    }
    if src.height.is_some() {
        dst.height = src.height;
    }
    if src.rotation.is_some() {
        dst.rotation = src.rotation;
    }
    if src.scale_x.is_some() {
        dst.scale_x = src.scale_x;
    }
    if src.scale_y.is_some() {
        dst.scale_y = src.scale_y;
    }
    if src.blur_x.is_some() {
        dst.blur_x = src.blur_x;
    }
    if src.blur_y.is_some() {
        dst.blur_y = src.blur_y;
    }
}

/// 构造 `Parallel` 效果。
pub fn parallel(children: Vec<Effect>) -> Effect {
    let dur = children
        .iter()
        .map(|c| c.duration + c.start_delay)
        .fold(0.0f64, f64::max);
    let mut e = Effect::new(EffectKind::Parallel(children));
    e.duration = dur;
    e
}

/// 构造 `Sequence` 效果。
pub fn sequence(children: Vec<Effect>) -> Effect {
    let dur: f64 = children.iter().map(|c| c.duration + c.start_delay).sum();
    let mut e = Effect::new(EffectKind::Sequence(children));
    e.duration = dur;
    e
}

/// 把一次效果采样写入目标节点：位置/尺寸写入节点布局字段，透明度/旋转/
/// 缩放/模糊写入 `style_overrides`（渲染后端与自绘层按约定读取）。
pub fn apply_sample(tree: &mut Tree, target: NodeId, sample: &EffectSample) {
    if !tree.is_alive(target) {
        return;
    }
    {
        let n = tree.node_mut(target);
        if let Some(x) = sample.x {
            n.pos.0 = x;
        }
        if let Some(y) = sample.y {
            n.pos.1 = y;
        }
    }
    let mut resize = false;
    {
        let n = tree.node_mut(target);
        if sample.alpha.is_some() {
            n.style_overrides
                .insert("alpha".to_string(), StyleValue::Number(sample.alpha.unwrap()));
        }
        if sample.rotation.is_some() {
            n.style_overrides
                .insert("rotation".to_string(), StyleValue::Number(sample.rotation.unwrap()));
        }
        if sample.scale_x.is_some() {
            n.style_overrides
                .insert("scaleX".to_string(), StyleValue::Number(sample.scale_x.unwrap()));
        }
        if sample.scale_y.is_some() {
            n.style_overrides
                .insert("scaleY".to_string(), StyleValue::Number(sample.scale_y.unwrap()));
        }
        if sample.blur_x.is_some() {
            n.style_overrides
                .insert("blurX".to_string(), StyleValue::Number(sample.blur_x.unwrap()));
        }
        if sample.blur_y.is_some() {
            n.style_overrides
                .insert("blurY".to_string(), StyleValue::Number(sample.blur_y.unwrap()));
        }
        if sample.width.is_some() || sample.height.is_some() {
            let mut sz = n.explicit;
            if let Some(w) = sample.width {
                sz.w = w;
            }
            if let Some(h) = sample.height {
                sz.h = h;
            }
            n.explicit = sz;
            resize = true;
        }
    }
    if resize {
        tree.node_mut(target).dirty.insert(DirtyFlags::MEASURE);
    }
}

/// 效果播放器组件：把 `Effect` 绑定到目标节点，由 `UiRoot::advance_time`
/// 逐帧推进，播放结束派发 `EventKind::EffectEnd`。
#[derive(Clone, Debug)]
pub struct EffectPlayer {
    pub effect: Effect,
    pub target: Option<NodeId>,
    pub started: usize,
    pub completed: usize,
    pub last_sample: EffectSample,
    /// 是否在结束时自动重新播放（循环效果）。
    pub loop_forever: bool,
    pub ended_events: usize,
}

impl EffectPlayer {
    pub fn new(effect: Effect) -> Self {
        Self {
            effect,
            target: None,
            started: 0,
            completed: 0,
            last_sample: EffectSample::default(),
            loop_forever: false,
            ended_events: 0,
        }
    }
    pub fn with_target(mut self, target: NodeId) -> Self {
        self.target = Some(target);
        self
    }
    /// `play()`：从头开始播放（记录开始次数）。
    pub fn play(&mut self) {
        self.effect.play();
        self.started += 1;
    }
    pub fn stop(&mut self) {
        self.effect.stop();
    }
    pub fn pause_effect(&mut self) {
        self.effect.pause_effect();
    }
    pub fn resume(&mut self) {
        self.effect.resume();
    }
    pub fn reverse(&mut self) {
        self.effect.reverse();
    }
    pub fn end(&mut self) {
        self.effect.end();
        if let Some(t) = self.target {
            self.last_sample = self.effect.sample();
            let _ = t;
        }
    }
    pub fn is_playing(&self) -> bool {
        self.effect.is_playing()
    }
    /// 推进效果并把采样应用到目标节点（测试/宿主可直接调用）。
    pub fn advance(&mut self, tree: &mut Tree, dt_ms: f64) -> bool {
        if !self.effect.playing || self.effect.paused {
            return false;
        }
        let ended = self.effect.tick(dt_ms);
        self.last_sample = self.effect.sample();
        if let Some(t) = self.target {
            apply_sample(tree, t, &self.last_sample);
        }
        if ended && self.loop_forever {
            self.completed += 1;
            self.effect.play();
        }
        true
    }
}

impl Component for EffectPlayer {
    fn class_name(&self) -> &'static str {
        "mx.effects.EffectPlayer"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(0.0, 0.0);
        n.include_in_layout = false;
        n.mouse_children = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut crate::core::LayoutCtx) -> Size {
        Size::default()
    }
    fn advance_time(&mut self, id: NodeId, ctx: &mut BuildCtx, dt_ms: f64) -> bool {
        if !self.effect.playing || self.effect.paused {
            return false;
        }
        let was_playing = self.effect.playing;
        let ended = self.effect.tick(dt_ms);
        self.last_sample = self.effect.sample();
        if let Some(t) = self.target {
            apply_sample(ctx.tree, t, &self.last_sample);
        }
        let finished = ended || (was_playing && !self.effect.playing);
        if finished {
            if self.loop_forever {
                self.completed += 1;
                self.effect.play();
            } else {
                self.completed += 1;
                self.ended_events += 1;
                ctx.events.push(Event::with_target(EventKind::EffectEnd, id));
            }
        }
        true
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

    #[test]
    fn fade_effect_interpolates_alpha() {
        let mut e = Effect::fade().with_duration(100.0);
        e.kind = EffectKind::Fade { alpha_from: Some(0.0), alpha_to: Some(1.0) };
        e.play();
        assert!(e.is_playing());
        e.tick(50.0);
        let s = e.sample();
        assert!((s.alpha.unwrap() - 0.5).abs() < 1e-4);
        // 结束。
        assert!(e.tick(60.0));
        assert!(!e.is_playing());
        assert_eq!(e.sample().alpha, Some(1.0));
    }

    #[test]
    fn move_effect_uses_target_defaults() {
        let mut e = Effect::move_().with_duration(100.0);
        e.target_x = 10.0;
        e.target_y = 20.0;
        e.kind = EffectKind::Move { x_from: None, x_to: Some(110.0), y_from: None, y_to: Some(220.0) };
        e.play();
        e.tick(25.0);
        let s = e.sample();
        assert_eq!(s.x, Some(35.0));
        assert_eq!(s.y, Some(70.0));
    }

    #[test]
    fn repeat_and_pause_handling() {
        let mut e = Effect::fade().with_duration(100.0).with_repeat(2, 0.0);
        e.play();
        assert!(!e.tick(100.0)); // 第一次结束但仍继续
        assert_eq!(e.repeat_count, 1);
        assert!(e.tick(100.0));
        assert!(!e.is_playing());

        let mut p = Effect::pause().with_duration(200.0);
        p.play();
        assert!(!p.tick(50.0));
        p.pause_effect();
        assert!(!p.is_playing());
        p.resume();
        assert!(p.is_playing());
    }

    #[test]
    fn parallel_and_sequence() {
        let mut a = Effect::new(EffectKind::Fade { alpha_from: Some(1.0), alpha_to: Some(0.0) }).with_duration(100.0);
        a.play();
        let mut b = Effect::new(EffectKind::Rotate { angle_from: Some(0.0), angle_to: Some(90.0) }).with_duration(100.0);
        b.play();
        let mut par = parallel(vec![a.clone(), b.clone()]);
        let mut seq = sequence(vec![a.clone(), b.clone()]);
        par.play();
        seq.play();
        par.tick(50.0);
        seq.tick(50.0);
        let ps = par.sample();
        assert!((ps.alpha.unwrap() - 0.5).abs() < 1e-4);
        assert!((ps.rotation.unwrap() - 45.0).abs() < 1e-3);
        // Sequence 在 25% 处只执行第一个效果。
        let ss = seq.sample();
        assert!((ss.alpha.unwrap() - 0.5).abs() < 1e-4);
        assert_eq!(ss.rotation, None);
        // 75% 处进入第二个效果。
        seq.tick(100.0);
        let ss = seq.sample();
        assert!((ss.rotation.unwrap() - 45.0).abs() < 1e-3);
    }

    #[test]
    fn easing_values() {
        assert_eq!(Easing::Linear.apply(0.5), 0.5);
        assert!((Easing::EaseIn.apply(0.5) - 0.25).abs() < 1e-6);
        assert!((Easing::EaseOut.apply(0.5) - 0.75).abs() < 1e-6);
        assert!(Easing::EaseInOut.apply(0.5) > 0.4);
        assert!((Easing::BounceOut.apply(0.0) - 0.0).abs() < 1e-6);
        assert!((Easing::BounceOut.apply(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn effect_player_drives_node_and_emits_effect_end() {
        use crate::core::UiRoot;
        let mut root = UiRoot::new(200.0, 200.0);
        let target = root.mount(None, None);
        {
            let n = root.tree.node_mut(target);
            n.explicit = Size::new(20.0, 20.0);
            n.actual = Size::new(20.0, 20.0);
        }
        let mut e = Effect::move_().with_duration(100.0);
        e.kind = EffectKind::Move {
            x_from: Some(0.0),
            x_to: Some(100.0),
            y_from: Some(0.0),
            y_to: Some(50.0),
        };
        let player = EffectPlayer::new(e).with_target(target);
        let pid = root.mount(Some(Box::new(player)), None);
        {
            let comp = root.component_mut(pid).unwrap().as_any_mut().unwrap();
            comp.downcast_mut::<EffectPlayer>().unwrap().play();
        }
        root.advance_time(50.0);
        assert_eq!(root.tree.node(target).pos, (50.0, 25.0));
        assert!(root.tree.node(pid).dirty.contains(DirtyFlags::DISPLAY_LIST));
        root.advance_time(60.0);
        assert_eq!(root.tree.node(target).pos, (100.0, 50.0));
        root.flush_events();
        let p = root
            .component(pid)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<EffectPlayer>())
            .unwrap();
        assert_eq!(p.completed, 1);
        assert_eq!(p.ended_events, 1);
        assert!(!p.is_playing());
        // 结束不再推进。
        root.advance_time(10.0);
        let p = root
            .component(pid)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<EffectPlayer>())
            .unwrap();
        assert_eq!(p.completed, 1);
    }

    #[test]
    fn apply_sample_writes_style_overrides_and_size() {
        use crate::core::{StyleValue, UiRoot};
        let mut root = UiRoot::new(100.0, 100.0);
        let id = root.mount(None, None);
        let s = EffectSample {
            alpha: Some(0.5),
            rotation: Some(45.0),
            scale_x: Some(2.0),
            scale_y: Some(0.25),
            width: Some(80.0),
            height: Some(40.0),
            blur_x: Some(2.0),
            blur_y: Some(3.0),
            x: None,
            y: None,
        };
        apply_sample(&mut root.tree, id, &s);
        let n = root.tree.node(id);
        assert_eq!(n.style_overrides.get("alpha"), Some(&StyleValue::Number(0.5)));
        assert_eq!(n.style_overrides.get("rotation"), Some(&StyleValue::Number(45.0)));
        assert_eq!(n.style_overrides.get("scaleX"), Some(&StyleValue::Number(2.0)));
        assert_eq!(n.style_overrides.get("blurY"), Some(&StyleValue::Number(3.0)));
        assert_eq!((n.explicit.w, n.explicit.h), (80.0, 40.0));
        assert!(n.dirty.contains(DirtyFlags::MEASURE));
    }
}
