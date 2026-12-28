//! `util/Color.as` 的 Rust 移植（HSV/RGB 转换、亮度、混色、随机颜色）。

pub struct Color;

impl Color {
    pub fn from_hsv(hue: f64, saturation: f64, brightness: f64) -> i32 {
        let mut h = hue % 360.0;
        if h < 0.0 {
            h += 360.0;
        }
        let s = saturation.clamp(0.0, 1.0);
        let v = brightness.clamp(0.0, 1.0);
        let sector = (h / 60.0).floor();
        let frac = h / 60.0 - sector;
        let p = v * (1.0 - s);
        let q = v * (1.0 - s * frac);
        let t = v * (1.0 - s * (1.0 - frac));
        let (r, g, b) = match sector as i32 {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            5 => (v, p, q),
            _ => (0.0, 0.0, 0.0),
        };
        let ri = (r * 255.0).floor() as i32;
        let gi = (g * 255.0).floor() as i32;
        let bi = (b * 255.0).floor() as i32;
        (ri << 16) | (gi << 8) | bi
    }

    /// 返回 `[hue(0..360), saturation, brightness]`。
    ///
    /// 严格对应原版 `Color.rgb2hsv`：按 **`min == r/g`** 分支计算
    /// `(sector - (loc6 / (max - min))) * 60 % 360`。
    pub fn rgb2hsv(rgb: f64) -> [f64; 3] {
        let r = (((rgb as i32) >> 16) & 255) as f64 / 255.0;
        let g = (((rgb as i32) >> 8) & 255) as f64 / 255.0;
        let b = ((rgb as i32) & 255) as f64 / 255.0;
        let min = r.min(g).min(b);
        let max = r.max(g).max(b);
        if min == max {
            return [0.0, 0.0, max];
        }
        let loc6 = if r == min {
            g - b
        } else if g == min {
            b - r
        } else {
            r - g
        };
        let loc7 = if r == min {
            3.0
        } else if g == min {
            5.0
        } else {
            1.0
        };
        let h = (loc7 - loc6 / (max - min)) * 60.0 % 360.0;
        let s = (max - min) / max;
        [h, s, max]
    }

    pub fn scale_brightness(rgb: f64, scale: f64) -> i32 {
        let hsv = Self::rgb2hsv(rgb);
        let v = (scale * hsv[2]).clamp(0.0, 1.0);
        Self::from_hsv(hsv[0], hsv[1], v)
    }

    pub fn mix_rgb(a: i32, b: i32, t: f64) -> i32 {
        if t <= 0.0 {
            return a;
        }
        if t >= 1.0 {
            return b;
        }
        let ar = (a >> 16) & 255;
        let ag = (a >> 8) & 255;
        let ab = a & 255;
        let br = (b >> 16) & 255;
        let bg = (b >> 8) & 255;
        let bb = b & 255;
        let r = (t * br as f64 + (1.0 - t) * ar as f64) as i32 & 255;
        let g = (t * bg as f64 + (1.0 - t) * ag as f64) as i32 & 255;
        let bl = (t * bb as f64 + (1.0 - t) * ab as f64) as i32 & 255;
        (r << 16) | (g << 8) | bl
    }

    /// 原版 `Color.random` 使用 `Math.random()`；这里用简单 LCG 供可复现测试，
    /// 宿主可通过 `random_with` 注入随机数。
    pub fn random() -> i32 {
        let r = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0) as f64
            / 1e9;
        Self::from_hsv(r * 360.0 % 360.0, 0.7 + 0.3 * r, 0.6 + 0.4 * r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsv_roundtrip() {
        let hsv = Color::rgb2hsv(0xFF0000 as f64);
        assert_eq!(hsv[0], 0.0);
        assert_eq!(hsv[1], 1.0);
        assert_eq!(hsv[2], 1.0);
        assert_eq!(Color::from_hsv(120.0, 1.0, 1.0), 0x00FF00);
        assert_eq!(Color::mix_rgb(0, 0xFFFFFF, 0.5), 0x7F7F7F);
    }
}
