//! `caurina.transitions.properties.FilterShortcuts`：9 类 Flash 滤镜的
//! 数据模型与属性名映射（`"<Kind>_<field>"`，如 `Blur_blurX`）。
//!
//! 补间通过 [`FilterTarget`] 以数值属性访问滤镜字段；颜色类字段以
//! 0..=255 通道拆分为 `*_r` / `*_g` / `*_b`（与原版 `_Glow_color_r` 等
//! 拆分器一致）。未知滤镜类名对应原版的
//! `"Tweener FilterShortcuts Error :: Unknown filter class used"`。

use super::super::tween::TweenTarget;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterKind {
    Blur,
    Glow,
    DropShadow,
    Bevel,
    GradientGlow,
    GradientBevel,
    ColorMatrix,
    Convolution,
    DisplacementMap,
}

impl FilterKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            FilterKind::Blur => "Blur",
            FilterKind::Glow => "Glow",
            FilterKind::DropShadow => "DropShadow",
            FilterKind::Bevel => "Bevel",
            FilterKind::GradientGlow => "GradientGlow",
            FilterKind::GradientBevel => "GradientBevel",
            FilterKind::ColorMatrix => "ColorMatrix",
            FilterKind::Convolution => "Convolution",
            FilterKind::DisplacementMap => "DisplacementMap",
        }
    }
    pub fn from_str(name: &str) -> Option<Self> {
        Some(match name {
            "Blur" => FilterKind::Blur,
            "Glow" => FilterKind::Glow,
            "DropShadow" => FilterKind::DropShadow,
            "Bevel" => FilterKind::Bevel,
            "GradientGlow" => FilterKind::GradientGlow,
            "GradientBevel" => FilterKind::GradientBevel,
            "ColorMatrix" => FilterKind::ColorMatrix,
            "Convolution" => FilterKind::Convolution,
            "DisplacementMap" => FilterKind::DisplacementMap,
            _ => return None,
        })
    }
    /// 该滤镜的数值字段名（颜色字段以 `_r`/`_g`/`_b` 通道拆分）。
    pub fn fields(&self) -> &'static [&'static str] {
        match self {
            FilterKind::Blur => &["blurX", "blurY", "quality"],
            FilterKind::Glow => &[
                "alpha",
                "blurX",
                "blurY",
                "strength",
                "quality",
                "inner",
                "knockout",
                "color",
            ],
            FilterKind::DropShadow => &[
                "distance",
                "angle",
                "alpha",
                "blurX",
                "blurY",
                "strength",
                "quality",
                "inner",
                "knockout",
                "hideObject",
                "color",
            ],
            FilterKind::Bevel => &[
                "distance",
                "angle",
                "alpha",
                "blurX",
                "blurY",
                "strength",
                "quality",
                "knockout",
                "highlightAlpha",
                "highlightColor",
                "shadowAlpha",
                "shadowColor",
                "type",
            ],
            FilterKind::GradientGlow => &[
                "distance",
                "angle",
                "alpha",
                "blurX",
                "blurY",
                "strength",
                "quality",
                "knockout",
                "type",
            ],
            FilterKind::GradientBevel => &[
                "distance",
                "angle",
                "blurX",
                "blurY",
                "strength",
                "quality",
                "type",
            ],
            FilterKind::ColorMatrix => &[
                "matrix_ra", "matrix_rg", "matrix_rb", "matrix_ro", "matrix_rr",
                "matrix_ga", "matrix_gg", "matrix_gb", "matrix_go", "matrix_gr",
                "matrix_ba", "matrix_bg", "matrix_bb", "matrix_bo", "matrix_br",
                "matrix_aa", "matrix_ab", "matrix_ag", "matrix_ao", "matrix_ar",
            ],
            FilterKind::Convolution => &[
                "matrixX",
                "matrixY",
                "divisor",
                "bias",
                "alpha",
                "color",
                "preserveAlpha",
                "clamp",
            ],
            FilterKind::DisplacementMap => &[
                "mapPoint_x",
                "mapPoint_y",
                "componentX",
                "componentY",
                "scaleX",
                "scaleY",
                "alpha",
                "color",
                "mode",
            ],
        }
    }
}

pub fn property_name(kind: FilterKind, field: &str) -> String {
    format!("{}_{}", kind.as_str(), field)
}

/// 解析 `"<Kind>_<field>"`（含颜色通道拆分 `_r`/`_g`/`_b`）。
pub fn parse_property(name: &str) -> Option<(FilterKind, String)> {
    let (kind_name, field) = name.split_once('_')?;
    let kind = FilterKind::from_str(kind_name)?;
    Some((kind, field.to_string()))
}

#[derive(Clone, Debug, Default)]
pub struct FilterTarget {
    /// 键为 `property_name(kind, field)`（颜色字段为 `*_r/g/b`），值为数值。
    pub values: BTreeMap<String, f64>,
}

impl FilterTarget {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, kind: FilterKind, field: &str) -> Option<f64> {
        self.values.get(&property_name(kind, field)).copied()
    }
    pub fn set(&mut self, kind: FilterKind, field: &str, value: f64) {
        self.values.insert(property_name(kind, field), value);
    }
}

impl TweenTarget for FilterTarget {
    fn get_property(&self, name: &str) -> Option<f64> {
        self.values.get(name).copied()
    }
    fn set_property(&mut self, name: &str, value: f64) {
        self.values.insert(name.to_string(), value);
    }
}

pub const UNKNOWN_FILTER_ERROR: &str = "Tweener FilterShortcuts Error :: Unknown filter class used";