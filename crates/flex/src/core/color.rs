//! ARGB 颜色与最小混合工具。

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const TRANSPARENT: Color = Color(0x0000_0000);
    pub const BLACK: Color = Color(0xFF00_0000);
    pub const WHITE: Color = Color(0xFFFF_FFFF);

    pub const fn from_argb(a: u8, r: u8, g: u8, b: u8) -> Self {
        Color(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self::from_argb(0xFF, r, g, b)
    }
    /// `0xRRGGBB` 或 `0xAARRGGBB`（与 MXML 字面量一致）。
    pub const fn from_u32(v: u32) -> Self {
        Color(v)
    }
    pub const fn alpha(self) -> u8 {
        (self.0 >> 24) as u8
    }
    pub const fn red(self) -> u8 {
        (self.0 >> 16) as u8
    }
    pub const fn green(self) -> u8 {
        (self.0 >> 8) as u8
    }
    pub const fn blue(self) -> u8 {
        self.0 as u8
    }
    pub const fn to_argb(self) -> u32 {
        self.0
    }
    pub fn with_alpha(self, a: u8) -> Color {
        Color((self.0 & 0x00FF_FFFF) | ((a as u32) << 24))
    }
    /// 解析 MXML/CSS 颜色：#RRGGBB、0xRRGGBB、(0x)AARRGGBB、rgb(r,g,b)。
    pub fn parse(s: &str) -> Option<Color> {
        let t = s.trim();
        if let Some(hex) = t.strip_prefix('#') {
            let v = u32::from_str_radix(hex, 16).ok()?;
            return Some(if hex.len() <= 6 {
                Color(0xFF00_0000 | (v & 0x00FF_FFFF))
            } else {
                Color(v)
            });
        }
        if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
            let v = u32::from_str_radix(hex, 16).ok()?;
            return Some(Color(if hex.len() <= 6 {
                0xFF00_0000 | (v & 0x00FF_FFFF)
            } else {
                v
            }));
        }
        if let Some(inner) = t.strip_prefix("rgb(").and_then(|x| x.strip_suffix(')')) {
            let mut it = inner.split(',').map(|p| p.trim().parse::<u8>().ok());
            let r = it.next()??;
            let g = it.next()??;
            let b = it.next()??;
            return Some(Color::from_rgb(r, g, b));
        }
        None
    }
}

/// 源码顺序（非预乘）alpha 混合：src over dst，输入/输出均为 ARGB。
pub fn blend_over(src: Color, dst: Color) -> Color {
    let sa = src.alpha() as u32;
    if sa == 0 {
        return dst;
    }
    if sa == 255 {
        return src.with_alpha(dst.alpha().max(src.alpha()));
    }
    let da = dst.alpha() as u32;
    let out_a = sa * 255 + da * (255 - sa);
    if out_a == 0 {
        return Color::TRANSPARENT;
    }
    let mix = |sc: u32, dc: u32| -> u8 { ((sc * sa * 255 + dc * da * (255 - sa)) / out_a) as u8 };
    Color::from_argb(
        (out_a / 255) as u8,
        mix(src.red() as u32, dst.red() as u32),
        mix(src.green() as u32, dst.green() as u32),
        mix(src.blue() as u32, dst.blue() as u32),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_color_literals() {
        assert_eq!(Color::parse("#FF0000"), Some(Color::from_rgb(255, 0, 0)));
        assert_eq!(Color::parse("0xff0000"), Some(Color::from_rgb(255, 0, 0)));
        assert_eq!(Color::parse("#EFEFEF"), Some(Color::from_rgb(0xEF, 0xEF, 0xEF)));
        assert_eq!(Color::parse("rgb(1, 2, 3)"), Some(Color::from_rgb(1, 2, 3)));
        assert_eq!(Color::parse("not-a-color"), None);
    }

    #[test]
    fn alpha_blending() {
        let semi = Color::from_argb(128, 255, 0, 0);
        let out = blend_over(semi, Color::WHITE);
        assert!(out.red() > 200 && out.green() > 100);
        assert_eq!(blend_over(Color::TRANSPARENT, Color::WHITE), Color::WHITE);
        assert_eq!(blend_over(Color::BLACK, Color::WHITE), Color::BLACK);
    }
}
