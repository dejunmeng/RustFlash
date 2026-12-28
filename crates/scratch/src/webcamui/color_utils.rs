//! `webcamui/ColorUtils.as`：背景色采样、颜色范围判断与阈值遍历。
//!
//! 保留原版/反编译中的边界怪癖：
//! - `rgbThreshold` / `hslThreshold` 的循环终点是 `int(rect.width)` 与
//!   `int(rect.height)`，而不是 `rect.x + width` / `rect.y + height`；
//! - `inRange` 在 `low < high` 时返回**区间外**为真，`low > high` 时返回
//!   `value >= high && value <= low`（原版反编译逻辑）；
//! - `emptyPixel32(p, true)` 返回 0，否则返回 `p`。
//!
//! `rgbThreshold` / `hslThreshold` 的 AS3 闭包参数在反编译中损坏为
//! `ColorUtils.param4/param5`；Rust 侧还原为两个闭包参数（测试谓词、像素合成）。

use crate::flash::{BitmapData, Rectangle};

pub struct ColorUtils;

impl ColorUtils {
    /// 对应 `getBackgroundColor`：取左上与右上各 1/10 区域的平均 RGB。
    pub fn get_background_color(bitmap: &BitmapData) -> u32 {
        let w = bitmap.width as f64;
        let h = bitmap.height as f64;
        let mut sum_r = 0u32;
        let mut sum_g = 0u32;
        let mut sum_b = 0u32;
        let mut count = 0u32;
        let regions = [
            Rectangle::new(0.0, 0.0, w / 10.0, h / 10.0),
            Rectangle::new(w * 9.0 / 10.0, 0.0, w / 10.0, h / 10.0),
        ];
        for r in regions {
            // Flash BitmapData.getPixels 对矩形取整（向下）
            let x0 = r.x as i32;
            let y0 = r.y as i32;
            let x1 = (r.x + r.width) as i32;
            let y1 = (r.y + r.height) as i32;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    if xx < 0 || yy < 0 || xx >= bitmap.width as i32 || yy >= bitmap.height as i32 {
                        continue;
                    }
                    let p = bitmap.pixels[(yy as u32 * bitmap.width + xx as u32) as usize];
                    sum_r += (p >> 16) & 255;
                    sum_g += (p >> 8) & 255;
                    sum_b += p & 255;
                    count += 1;
                }
            }
        }
        if count == 0 {
            return 0;
        }
        let r = (sum_r as f64 / count as f64) as u32;
        let g = (sum_g as f64 / count as f64) as u32;
        let b = (sum_b as f64 / count as f64) as u32;
        (r << 16) | (g << 8) | b
    }

    /// 对应 `emptyPixel32`：第二参数为真时返回透明 0。
    pub fn empty_pixel32(pixel: u32, clear: bool) -> u32 {
        if clear {
            0
        } else {
            pixel
        }
    }

    /// 对应 `inRange`（注意区间外为真的怪癖）。
    pub fn in_range(value: f64, low: f64, high: f64) -> bool {
        if low < high {
            value <= low || value >= high
        } else {
            value <= low && value >= high
        }
    }

    /// 对应 `rgbThreshold`：按源位图像素计算阈值测试，再用 `compose` 合成目标位图。
    pub fn rgb_threshold<T, F>(
        target: &mut BitmapData,
        source: &BitmapData,
        rect: &Rectangle,
        test: T,
        compose: F,
    ) where
        T: Fn(u32, u32, u32) -> bool,
        F: Fn(u32, bool) -> u32,
    {
        let x_start = rect.x as i32;
        let y_start = rect.y as i32;
        let x_end = rect.width as i32;
        let y_end = rect.height as i32;
        for xx in x_start..x_end {
            for yy in y_start..y_end {
                if xx < 0
                    || yy < 0
                    || xx >= source.width as i32
                    || yy >= source.height as i32
                    || xx >= target.width as i32
                    || yy >= target.height as i32
                {
                    continue;
                }
                let sp = source.pixels[(yy as u32 * source.width + xx as u32) as usize];
                let r = (sp >> 16) & 255;
                let g = (sp >> 8) & 255;
                let b = sp & 255;
                let flag = test(r, g, b);
                let idx = (yy as u32 * target.width + xx as u32) as usize;
                let tp = target.pixels[idx];
                target.pixels[idx] = compose(tp, flag);
            }
        }
    }

    /// 对应 `hslThreshold`：与 `rgbThreshold` 类似但把源像素转 HSL 后测试。
    pub fn hsl_threshold<T, F>(
        target: &mut BitmapData,
        source: &BitmapData,
        rect: &Rectangle,
        test: T,
        compose: F,
    ) where
        T: Fn(f64, f64, f64) -> bool,
        F: Fn(u32, bool) -> u32,
    {
        let x_start = rect.x as i32;
        let y_start = rect.y as i32;
        let x_end = rect.width as i32;
        let y_end = rect.height as i32;
        for xx in x_start..x_end {
            for yy in y_start..y_end {
                if xx < 0
                    || yy < 0
                    || xx >= source.width as i32
                    || yy >= source.height as i32
                    || xx >= target.width as i32
                    || yy >= target.height as i32
                {
                    continue;
                }
                let sp = source.pixels[(yy as u32 * source.width + xx as u32) as usize] & 0x00FF_FFFF;
                let hsl = Self::rgb_to_hsl(sp);
                let flag = test(hsl[0], hsl[1], hsl[2]);
                let idx = (yy as u32 * target.width + xx as u32) as usize;
                let tp = target.pixels[idx];
                target.pixels[idx] = compose(tp, flag);
            }
        }
    }

    /// 对应 `rgbToComp`：返回 `[r,g,b]`。
    pub fn rgb_to_comp(color: u32) -> Vec<u32> {
        vec![(color >> 16) & 255, (color >> 8) & 255, color & 255]
    }

    /// 对应 `rgbToHsl`：返回 `[h, s, l]`（h 为 0..360，s/l 为 0..1）。
    pub fn rgb_to_hsl(color: u32) -> [f64; 3] {
        let r = ((color >> 16) & 255) as f64 / 255.0;
        let g = ((color >> 8) & 255) as f64 / 255.0;
        let b = (color & 255) as f64 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let mut h = 0.0;
        let mut s = 0.0;
        let l = (max + min) / 2.0;
        if max != min {
            let d = max - min;
            s = if l > 0.5 {
                d / (2.0 - max - min)
            } else {
                d / (max + min)
            };
            if max == r {
                h = (g - b) / d + if g < b { 6.0 } else { 0.0 };
            } else if max == g {
                h = (b - r) / d + 2.0;
            } else if max == b {
                h = (r - g) / d + 4.0;
            }
            h *= 60.0;
        }
        [h, s, l]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_conversion_and_range_quirk() {
        assert_eq!(ColorUtils::rgb_to_comp(0x112233), vec![0x11, 0x22, 0x33]);
        let hsl = ColorUtils::rgb_to_hsl(0xFF0000);
        assert!((hsl[0] - 0.0).abs() < 1e-9);
        assert!((hsl[1] - 1.0).abs() < 1e-9);
        assert!((hsl[2] - 0.5).abs() < 1e-9);
        let hsl = ColorUtils::rgb_to_hsl(0x00FF00);
        assert!((hsl[0] - 120.0).abs() < 1e-9);
        let hsl = ColorUtils::rgb_to_hsl(0x0000FF);
        assert!((hsl[0] - 240.0).abs() < 1e-9);
        assert_eq!(ColorUtils::empty_pixel32(7, true), 0);
        assert_eq!(ColorUtils::empty_pixel32(7, false), 7);
        // low<high：区间外为真
        assert!(ColorUtils::in_range(0.0, 10.0, 20.0));
        assert!(!ColorUtils::in_range(15.0, 10.0, 20.0));
        assert!(ColorUtils::in_range(30.0, 10.0, 20.0));
        // low>high：区间内
        assert!(ColorUtils::in_range(15.0, 20.0, 10.0));
    }

    #[test]
    fn background_color_and_thresholds() {
        // 10x10 位图：左列/右列（各 1 列）颜色红/蓝平均 -> (128,0,128)
        let mut bmp = BitmapData::new(10, 10);
        for y in 0..10u32 {
            bmp.pixels[(y * 10) as usize] = 0xFFFF0000;
            bmp.pixels[(y * 10 + 9) as usize] = 0xFF0000FF;
        }
        let bg = ColorUtils::get_background_color(&bmp);
        assert_eq!(bg, (127 << 16) | 127);
        let src = BitmapData::from_pixels(4, 4, vec![0xFFFF0000; 16]);
        let mut target = BitmapData::new(4, 4);
        // 矩形传 x=0,y=0,w=2,h=2（循环终点按 width/height，原版怪癖）
        ColorUtils::rgb_threshold(
            &mut target,
            &src,
            &Rectangle::new(0.0, 0.0, 2.0, 2.0),
            |r, g, b| r > 200 && g < 50 && b < 50,
            |p, flag| if flag { p | 0xFF00FF00 } else { p },
        );
        assert_eq!(target.pixels[0], 0xFF00FF00);
        assert_eq!(target.pixels[1], 0xFF00FF00);
        // x=2 不在 0..2 范围内
        assert_eq!(target.pixels[2], 0);
        // (1,1) 在范围内
        assert_eq!(target.pixels[5], 0xFF00FF00);
        // (2,2) 不在范围内
        assert_eq!(target.pixels[10], 0);
        let mut hsl_target = BitmapData::new(4, 4);
        ColorUtils::hsl_threshold(
            &mut hsl_target,
            &src,
            &Rectangle::new(0.0, 0.0, 1.0, 1.0),
            |h, _s, _l| h < 10.0,
            |_p, flag| if flag { 1 } else { 0 },
        );
        assert_eq!(hsl_target.pixels[0], 1);
        assert_eq!(hsl_target.pixels[1], 0);
    }
}
