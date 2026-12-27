//! 基础几何与枚举（逻辑像素，f32）。

pub type Px = f32;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Size {
    pub w: Px,
    pub h: Px,
}

impl Size {
    pub const fn new(w: Px, h: Px) -> Self {
        Self { w, h }
    }
    pub fn max(self, o: Size) -> Size {
        Size::new(self.w.max(o.w), self.h.max(o.h))
    }
    pub fn min(self, o: Size) -> Size {
        Size::new(self.w.min(o.w), self.h.min(o.h))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect {
    pub x: Px,
    pub y: Px,
    pub w: Px,
    pub h: Px,
}

impl Rect {
    pub const fn new(x: Px, y: Px, w: Px, h: Px) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> Px {
        self.x + self.w
    }
    pub fn bottom(&self) -> Px {
        self.y + self.h
    }
    pub fn contains(&self, px: Px, py: Px) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct EdgeMetrics {
    pub left: Px,
    pub top: Px,
    pub right: Px,
    pub bottom: Px,
}

impl EdgeMetrics {
    pub const fn new(left: Px, top: Px, right: Px, bottom: Px) -> Self {
        Self { left, top, right, bottom }
    }
    pub fn horizontal(&self) -> Px {
        self.left + self.right
    }
    pub fn vertical(&self) -> Px {
        self.top + self.bottom
    }
    pub fn add(&mut self, o: EdgeMetrics) {
        self.left += o.left;
        self.top += o.top;
        self.right += o.right;
        self.bottom += o.bottom;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScrollPolicy {
    Auto,
    Off,
    On,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

impl HAlign {
    /// Flex `getHorizontalAlignValue()`：Left=0, Center=0.5, Right=1。
    pub fn factor(self) -> Px {
        match self {
            HAlign::Left => 0.0,
            HAlign::Center => 0.5,
            HAlign::Right => 1.0,
        }
    }
    pub fn parse(s: &str) -> HAlign {
        match s {
            "center" => HAlign::Center,
            "right" => HAlign::Right,
            _ => HAlign::Left,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

impl VAlign {
    pub fn factor(self) -> Px {
        match self {
            VAlign::Top => 0.0,
            VAlign::Middle => 0.5,
            VAlign::Bottom => 1.0,
        }
    }
    pub fn parse(s: &str) -> VAlign {
        match s {
            "middle" => VAlign::Middle,
            "bottom" => VAlign::Bottom,
            _ => VAlign::Top,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoxDirection {
    Horizontal,
    Vertical,
}

/// 按 Flex 语义解析实际尺寸：explicit > percent(若父尺寸已知) > measured，再夹紧 min/max。
pub fn resolve_dim(
    explicit: Px,
    percent: Px,
    measured: Px,
    parent_avail: Option<Px>,
    min: Px,
    max: Px,
) -> Px {
    let mut v = if explicit.is_finite() {
        explicit
    } else if percent.is_finite() {
        match parent_avail {
            Some(p) => p * (percent / 100.0),
            None => measured,
        }
    } else {
        measured
    };
    if min.is_finite() {
        v = v.max(min);
    }
    if max.is_finite() {
        v = v.min(max);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_and_alignment() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert!(r.contains(10.0, 20.0));
        assert!(!r.contains(110.0, 20.0));
        assert_eq!(HAlign::parse("center").factor(), 0.5);
        assert_eq!(VAlign::parse("bottom").factor(), 1.0);
    }

    #[test]
    fn resolves_actual_size() {
        assert_eq!(resolve_dim(80.0, f32::NAN, 40.0, None, f32::NAN, f32::NAN), 80.0);
        assert_eq!(resolve_dim(f32::NAN, 50.0, 40.0, Some(200.0), f32::NAN, f32::NAN), 100.0);
        assert_eq!(resolve_dim(f32::NAN, f32::NAN, 40.0, None, 50.0, 60.0), 50.0);
        assert_eq!(resolve_dim(f32::NAN, f32::NAN, 99.0, None, f32::NAN, 60.0), 60.0);
    }
}
