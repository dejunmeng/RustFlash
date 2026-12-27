//! `caurina.transitions.properties.ColorShortcuts`：颜色变换快捷属性。
//!
//! 特殊属性：`color`（0xRRGGBB 染色：乘数归零、偏移取通道值）、
//! `colorTransform`（拆分为 8 个分量）、`brightness` / `contrast` /
//! `hue` / `saturation`（经颜色矩阵作用于目标的 `colorMatrix` 字段）。
//! 矩阵为标准 4×5 颜色矩阵（对应 Flash `ColorMatrixFilter`）。

use super::super::tween::TweenTarget;
use super::super::tweener::Tweener as Engine;
use super::aux_functions::{number_to_b, number_to_g, number_to_r};

/// `flash.geom.ColorTransform` 的 8 个分量。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColorTransform {
    pub red_multiplier: f64,
    pub green_multiplier: f64,
    pub blue_multiplier: f64,
    pub alpha_multiplier: f64,
    pub red_offset: f64,
    pub green_offset: f64,
    pub blue_offset: f64,
    pub alpha_offset: f64,
}

impl ColorTransform {
    pub fn identity() -> Self {
        Self {
            red_multiplier: 1.0,
            green_multiplier: 1.0,
            blue_multiplier: 1.0,
            alpha_multiplier: 1.0,
            ..Default::default()
        }
    }
    /// 染色：乘数归零、RGB 偏移取通道值（Tweener `_color_property_set`）。
    pub fn from_color(color: u32) -> Self {
        Self {
            red_offset: number_to_r(color),
            green_offset: number_to_g(color),
            blue_offset: number_to_b(color),
            ..Default::default()
        }
    }
    pub fn get(&self, name: &str) -> Option<f64> {
        Some(match name {
            "redMultiplier" => self.red_multiplier,
            "greenMultiplier" => self.green_multiplier,
            "blueMultiplier" => self.blue_multiplier,
            "alphaMultiplier" => self.alpha_multiplier,
            "redOffset" => self.red_offset,
            "greenOffset" => self.green_offset,
            "blueOffset" => self.blue_offset,
            "alphaOffset" => self.alpha_offset,
            _ => return None,
        })
    }
    pub fn set(&mut self, name: &str, value: f64) {
        match name {
            "redMultiplier" => self.red_multiplier = value,
            "greenMultiplier" => self.green_multiplier = value,
            "blueMultiplier" => self.blue_multiplier = value,
            "alphaMultiplier" => self.alpha_multiplier = value,
            "redOffset" => self.red_offset = value,
            "greenOffset" => self.green_offset = value,
            "blueOffset" => self.blue_offset = value,
            "alphaOffset" => self.alpha_offset = value,
            _ => {}
        }
    }
}

/// 带颜色变换的目标。
#[derive(Clone, Debug, Default)]
pub struct ColoredObject {
    pub transform: ColorTransform,
    /// `brightness`/`contrast`/`hue`/`saturation` 的 4×5 颜色矩阵。
    pub color_matrix: [[f64; 5]; 4],
}

impl ColoredObject {
    pub fn new() -> Self {
        Self {
            transform: ColorTransform::identity(),
            color_matrix: IDENTITY_MATRIX,
        }
    }
}

pub const IDENTITY_MATRIX: [[f64; 5]; 4] = [
    [1.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0, 0.0],
];

impl TweenTarget for ColoredObject {
    fn get_property(&self, name: &str) -> Option<f64> {
        self.transform.get(name)
    }
    fn set_property(&mut self, name: &str, value: f64) {
        self.transform.set(name, value);
    }
}

pub const COLOR_COMPONENTS: [&str; 8] = [
    "redMultiplier",
    "greenMultiplier",
    "blueMultiplier",
    "alphaMultiplier",
    "redOffset",
    "greenOffset",
    "blueOffset",
    "alphaOffset",
];

/// 亮度矩阵：通道乘数 `1 + v`（`v` 为 -1..=1）。
pub fn brightness_matrix(v: f64) -> [[f64; 5]; 4] {
    let m = 1.0 + v;
    [
        [m, 0.0, 0.0, 0.0, 0.0],
        [0.0, m, 0.0, 0.0, 0.0],
        [0.0, 0.0, m, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0, 0.0],
    ]
}

/// 对比度矩阵（以 0.5 为中心）：`c = (v + 1) * 255` 风格，`v` 为 -1..=1。
pub fn contrast_matrix(v: f64) -> [[f64; 5]; 4] {
    let factor = (v + 1.0) * 255.0;
    let offset = -128.0 * factor + 128.0;
    [
        [factor / 255.0, 0.0, 0.0, 0.0, offset],
        [0.0, factor / 255.0, 0.0, 0.0, offset],
        [0.0, 0.0, factor / 255.0, 0.0, offset],
        [0.0, 0.0, 0.0, 1.0, 0.0],
    ]
}

/// 色相旋转矩阵（度数），基于亮度 `0.3086 / 0.6094 / 0.0820`。
pub fn hue_matrix(angle_degrees: f64) -> [[f64; 5]; 4] {
    let rad = angle_degrees.to_radians();
    let (sin, cos) = rad.sin_cos();
    let lum = [0.3086, 0.6094, 0.0820];
    let mut m = [[0.0; 5]; 4];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = lum[j] * (1.0 - cos) + cos * if i == j { 1.0 } else { 0.0 }
                + lum[i] * sin * if i == 2 { -1.0 } else if i == 1 { 1.0 } else { 0.0 };
        }
    }
    m[3] = [0.0, 0.0, 0.0, 1.0, 0.0];
    m
}

/// 饱和度矩阵（`v` 为 0..=2，1 为原样），按亮度混合。
pub fn saturation_matrix(v: f64) -> [[f64; 5]; 4] {
    let lum = [0.3086, 0.6094, 0.0820];
    let mut m = [[0.0; 5]; 4];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = if i == j { lum[j] * (1.0 - v) + v } else { lum[j] * (1.0 - v) };
        }
    }
    m[3] = [0.0, 0.0, 0.0, 1.0, 0.0];
    m
}

/// 向引擎注册颜色特殊属性（目标须实现 8 分量读写，如 [`ColoredObject`]）。
pub fn init(engine: &mut Engine) {
    engine.register_special_property(
        "color",
        |target| {
            let r = target.get_property("redOffset")?;
            let g = target.get_property("greenOffset")?;
            let b = target.get_property("blueOffset")?;
            Some(
                (r.round() as u32) << 16 | (g.round() as u32) << 8 | (b.round() as u32),
            )
            .map(f64::from)
        },
        |target, value| {
            let color = value as u32;
            target.set_property("redMultiplier", 0.0);
            target.set_property("greenMultiplier", 0.0);
            target.set_property("blueMultiplier", 0.0);
            target.set_property("alphaMultiplier", 1.0);
            target.set_property("redOffset", number_to_r(color));
            target.set_property("greenOffset", number_to_g(color));
            target.set_property("blueOffset", number_to_b(color));
        },
        Vec::new(),
    );
    engine.register_special_property_splitter(
        "colorTransform",
        |_value| {
            COLOR_COMPONENTS
                .iter()
                .map(|name| (name.to_string(), 0.0))
                .collect()
        },
        Vec::new(),
    );
}