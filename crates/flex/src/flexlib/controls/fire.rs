//! flexlib.controls.Fire：粒子火焰特效控件。
//!
//! 对齐 Legacy `Fire.as` 的机制（非粒子）：`createInput` 画全矩形径向渐变
//! （`colors` 内→外 + 尾随半透明黑 `0x000000` alpha 0.6，`angle` 90°，
//! `focalPointRatio` 0.6）；`makeNoise` 每帧把各八度偏移点按
//! `xSpeed`/`ySpeed` 推进，生成 Perlin 噪声（`wFactor`/`hFactor`、
//! `octaves=detail`、channel 7）作 `DisplacementMapFilter` 的位移图
//! （`displacementScaleX/Y` 50/50，`IGNORE` 边缘），输出以 `SCREEN`
//! 混合显示。Rust 侧模型复现偏移推进与参数语义；Perlin 扰动本身在
//! `display/skin.rs` 的 "fire" 皮肤绘制中以未扰动基底渐变近似
//! （Painter 为矢量几何，无逐像素缓冲，无法复现位移映射）。
//!
//! `heat`/`intensity`/`clicks` 为 Rust 演示侧的加热交互（点击升温），
//! Legacy 无此概念，保留以兼容演示页。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};

pub const FIRE_SIZE: Px = 40.0;
pub const HEAT_STEP: Px = 0.1;

pub struct Fire {
    pub intensity: Px,
    pub heat: Px,
    pub clicks: usize,
    pub w_factor: Px,
    pub h_factor: Px,
    pub displacement_scale_x: Px,
    pub displacement_scale_y: Px,
    pub y_speed: Px,
    pub x_speed: Px,
    pub angle: Px,
    pub fire_blend_mode: String,
    pub colors: Vec<u32>,
    pub detail: i32,
    pub delay: Px,
    pub burning: bool,
    pub initialized: bool,
    /// 各八度噪声偏移点（对应 Legacy 的 `a` 数组），每帧按速度推进。
    pub offsets: Vec<(Px, Px)>,
}

impl Fire {
    pub fn new() -> Self {
        Self {
            intensity: 1.0,
            heat: 0.0,
            clicks: 0,
            w_factor: 6.0,
            h_factor: 5.0,
            displacement_scale_x: 50.0,
            displacement_scale_y: 50.0,
            y_speed: 1.0,
            x_speed: 0.0,
            angle: 90.0,
            fire_blend_mode: "screen".to_string(),
            // Legacy: `_colors = [_color]`（默认单色 0xFF6600）
            colors: vec![0xFF6600],
            // Legacy: `_octaves = 2`
            detail: 2,
            delay: 0.0,
            burning: false,
            initialized: false,
            offsets: Vec::new(),
        }
    }
    pub fn measured_size(&self) -> Size {
        Size::new(FIRE_SIZE, FIRE_SIZE)
    }
    /// `color` 是 `colors[0]` 的别名（Legacy setter 把 `colors` 置为单元素数组）。
    pub fn color(&self) -> u32 {
        self.colors.first().copied().unwrap_or(0)
    }
    pub fn set_color(&mut self, value: u32) {
        self.colors = vec![value];
    }
    pub fn set_colors(&mut self, value: Vec<u32>) {
        self.colors = value;
    }
    /// `detail` 同时调整八度偏移点数组长度（对应 Legacy setter 的 `a` 增删）。
    pub fn set_detail(&mut self, value: i32) {
        self.detail = value.max(0);
        self.offsets.resize(self.detail.max(0) as usize, (0.0, 0.0));
    }
    /// 加热：heat 增加到 0..=1，intensity 随 heat 增强。
    pub fn heat_up(&mut self) {
        self.heat = (self.heat + HEAT_STEP).min(1.0);
        self.intensity = 1.0 + self.heat;
    }
    pub fn initialize(&mut self) {
        self.initialized = true;
        if self.offsets.len() < self.detail.max(0) as usize {
            self.offsets.resize(self.detail.max(0) as usize, (0.0, 0.0));
        }
    }
    pub fn start_burning(&mut self) {
        self.burning = true;
        if !self.initialized {
            self.initialize();
        }
    }
    pub fn stop_burning(&mut self) {
        self.burning = false;
    }
    /// 推进一帧（对应 Legacy `makeNoise` 的偏移推进部分）：每个八度偏移
    /// 点按 `xSpeed`/`ySpeed` 移动，随后生成 Perlin 位移图扰动输入渐变。
    /// 停火时不推进（Legacy 停火后保留最后一帧图像）。
    pub fn tick(&mut self) {
        if !self.burning {
            return;
        }
        for offset in &mut self.offsets {
            offset.0 += self.x_speed;
            offset.1 += self.y_speed;
        }
    }
    pub fn make_noise(&mut self) {
        self.tick();
    }
}

impl Default for Fire {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Fire {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.Fire"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::from_rgb(0xFF, 0x66, 0x00));
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        ctx.tree
            .node_mut(id)
            .style_overrides
            .insert("heat".into(), crate::core::StyleValue::Number(self.heat));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.heat_up();
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}