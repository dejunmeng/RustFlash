//! `filters/FilterPack.as` 的行为层移植。
//!
//! 原版滤镜由 AGAL Pixel Bender/Shader 内核实现（`FilterPack_*Kernel.as`），
//! 本 crate 没有 Flash Shader 运行时：
//! - 设置值、取值、clamp/取模规则、`duplicateFor`、`resetAllFilters` 与
//!   原版一致；
//! - [`FilterPack::build_filters`] 计算原版传给各 shader 的参数（`buildFilters`），
//!   供渲染层或测试使用，不执行 AGAL 字节码；
//! - 像素效果由 `render::apply_filters` 做 HSV/亮度近似。

use crate::scratch::obj::FilterPack;

/// 对应 `FilterPack.filterNames`。
pub const FILTER_NAMES: [&str; 7] = [
    "color",
    "fisheye",
    "whirl",
    "pixelate",
    "mosaic",
    "brightness",
    "ghost",
];

/// `buildFilters` 产出的滤镜参数项（按原版压入顺序排列）。
#[derive(Clone, Debug, PartialEq)]
pub enum BuiltFilter {
    Whirl {
        whirl_radians: f64,
        center_x: f64,
        center_y: f64,
        radius: f64,
        scale_x: f64,
        scale_y: f64,
    },
    Fisheye {
        scaled_power: f64,
        center_x: f64,
        center_y: f64,
    },
    Pixelate {
        pixel_size: f64,
    },
    Mosaic {
        count: f64,
        width: f64,
        height: f64,
    },
    Hsv {
        brightness_shift: f64,
        hue_shift: f64,
    },
}

impl FilterPack {
    /// 对应 `resetAllFilters`（`FilterPack` 所有已知滤镜归零）。
    pub fn reset_all_filters(&mut self) {
        self.reset_all();
    }

    /// 对应 `getFilterSetting`：未知名称或非数字返回 0。
    ///
    /// 本结构体字段恒为 f64，未知键返回 0，与 AS3 的 `!(v is Number)` 一致。
    pub fn get_filter_setting(&self, name: &str) -> f64 {
        match name {
            "color" | "fisheye" | "whirl" | "pixelate" | "mosaic" | "brightness"
            | "ghost" => self.get(name),
            _ => 0.0,
        }
    }

    /// 对应 `setFilter`：NaN 忽略，并执行 brightness/color/ghost 的边界规则。
    pub fn set_filter(&mut self, name: &str, value: f64) {
        self.set(name, value);
    }

    /// 对应 `duplicateFor(otherTarget)`：本 crate 的 FilterPack 不持有 target
    /// 引用，克隆设置即可。
    pub fn duplicate_for(&self) -> FilterPack {
        self.clone()
    }

    /// 对应 `buildFilters()` 的纯计算部分。
    ///
    /// - `target_width` / `target_height`：目标的未缩放包围盒宽高；
    /// - `stage_scale_x`：原版 `Scratch.app.stagePane.scaleX`；
    /// - `is_stage`：目标是否为舞台（决定基础缩放取 1 而不是 `stage_scale_x`）；
    /// - `cpu_is_x86`：原版 `Capabilities.cpuArchitecture != "x86"` 时返回空数组。
    ///
    /// 原版 `_loc_1 = targetObj.isStage ? 1 : stagePane.scaleX`，随后
    /// `_loc_2 = targetObj.width * _loc_1`、`_loc_3 = targetObj.height * _loc_1`。
    pub fn build_filters(
        &self,
        target_width: f64,
        target_height: f64,
        stage_scale_x: f64,
        is_stage: bool,
        cpu_is_x86: bool,
    ) -> Vec<BuiltFilter> {
        if !cpu_is_x86 {
            return Vec::new();
        }
        let base_scale = if is_stage { 1.0 } else { stage_scale_x };
        let w = target_width * base_scale;
        let h = target_height * base_scale;
        let mut out = Vec::new();
        if self.get("whirl") != 0.0 {
            let radians = std::f64::consts::PI * self.get("whirl") / 180.0;
            let (sx, sy) = if w > h { (h / w, 1.0) } else { (1.0, w / h) };
            out.push(BuiltFilter::Whirl {
                whirl_radians: radians,
                center_x: w / 2.0,
                center_y: h / 2.0,
                radius: w.min(h) / 2.0,
                scale_x: sx,
                scale_y: sy,
            });
        }
        if self.get("fisheye") != 0.0 {
            let scaled_power = (0.0f64).max((self.get("fisheye") + 100.0) / 100.0);
            out.push(BuiltFilter::Fisheye {
                scaled_power,
                center_x: w / 2.0,
                center_y: h / 2.0,
            });
        }
        if self.get("pixelate") != 0.0 {
            let mut pixel_size = self.get("pixelate").abs() / 10.0 + 1.0;
            if is_stage {
                pixel_size *= stage_scale_x;
            }
            let min_dim = w.min(h);
            pixel_size = pixel_size.min(min_dim);
            out.push(BuiltFilter::Pixelate { pixel_size });
        }
        if self.get("mosaic") != 0.0 {
            let count = crate::primitives::as3_round((self.get("mosaic").abs() + 10.0) / 10.0);
            let count = 1.0f64.max(count.min(w.min(h)));
            out.push(BuiltFilter::Mosaic {
                count,
                width: w,
                height: h,
            });
        }
        let brightness = self.get("brightness");
        let color = self.get("color");
        if brightness != 0.0 || color != 0.0 {
            let brightness_shift = (-100.0f64).max(brightness.min(100.0));
            let hue_shift = 360.0 * color / 200.0 % 360.0;
            out.push(BuiltFilter::Hsv {
                brightness_shift,
                hue_shift,
            });
        }
        out
    }
}

/// 供外部按原版顺序遍历滤镜名。
pub fn filter_names() -> &'static [&'static str] {
    &FILTER_NAMES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_behavior_clamps_and_defaults() {
        let mut fp = FilterPack::default();
        assert_eq!(fp.get_filter_setting("unknown"), 0.0);
        fp.set_filter("brightness", 250.0);
        assert_eq!(fp.get_filter_setting("brightness"), 100.0);
        fp.set_filter("brightness", -250.0);
        assert_eq!(fp.get_filter_setting("brightness"), -100.0);
        fp.set_filter("ghost", -5.0);
        assert_eq!(fp.get_filter_setting("ghost"), 0.0);
        fp.set_filter("color", 450.0);
        assert_eq!(fp.get_filter_setting("color"), 50.0);
        fp.set_filter("color", -50.0);
        assert_eq!(fp.get_filter_setting("color"), -50.0);
        fp.set_filter("whirl", f64::NAN);
        assert_eq!(fp.get_filter_setting("whirl"), 0.0);
        fp.set_filter("fisheye", -20.0);
        let dup = fp.duplicate_for();
        assert_eq!(dup.get_filter_setting("fisheye"), -20.0);
        fp.reset_all_filters();
        assert_eq!(fp.get_filter_setting("fisheye"), 0.0);
        assert_eq!(FILTER_NAMES.len(), 7);
    }

    #[test]
    fn filter_build_filters_matches_as3_math() {
        let mut fp = FilterPack::default();
        // 非 x86 直接返回空数组
        fp.set_filter("whirl", 90.0);
        assert!(fp.build_filters(100.0, 50.0, 1.0, false, false).is_empty());

        fp.set_filter("whirl", 90.0);
        fp.set_filter("fisheye", 50.0);
        fp.set_filter("pixelate", -20.0);
        fp.set_filter("mosaic", 25.0);
        fp.set_filter("brightness", 120.0);
        fp.set_filter("color", 50.0);
        let filters = fp.build_filters(200.0, 100.0, 2.0, false, true);
        // target w=400, h=200
        assert_eq!(filters.len(), 5);
        match &filters[0] {
            BuiltFilter::Whirl {
                whirl_radians,
                center_x,
                center_y,
                radius,
                scale_x,
                scale_y,
            } => {
                assert!((whirl_radians - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
                assert_eq!((*center_x, *center_y), (200.0, 100.0));
                assert_eq!(*radius, 100.0);
                assert_eq!((*scale_x, *scale_y), (0.5, 1.0));
            }
            other => panic!("unexpected {:?}", other),
        }
        assert_eq!(
            filters[1],
            BuiltFilter::Fisheye {
                scaled_power: 1.5,
                center_x: 200.0,
                center_y: 100.0
            }
        );
        assert_eq!(
            filters[2],
            BuiltFilter::Pixelate { pixel_size: 3.0 }
        );
        assert_eq!(
            filters[3],
            BuiltFilter::Mosaic {
                count: 4.0,
                width: 400.0,
                height: 200.0
            }
        );
        assert_eq!(
            filters[4],
            BuiltFilter::Hsv {
                brightness_shift: 100.0,
                hue_shift: 90.0
            }
        );
        // pixelate 在舞台目标额外乘 stagePane.scaleX
        let stage_filters = fp.build_filters(200.0, 100.0, 2.0, true, true);
        assert_eq!(
            stage_filters[2],
            BuiltFilter::Pixelate { pixel_size: 6.0 }
        );
    }
}
