//! `uiwidgets/ScrollFrameContents.as` 的 Rust 移植：可滚动内容容器。
//!
//! 原版继承 `Sprite`，`updateSize()` 遍历子对象包围盒、在出现负坐标时把
//! 所有子对象平移补齐，并加上 `hExtra/vExtra` 以及父 `ScrollFrame` 的可见
//! 尺寸下限；然后调用 `setWidthHeight` 重绘背景并通知父级更新滚动条。
//!
//! 无显示列表：子对象用 [`FrameChild`] 的矩形数据（`x/y/width/height`）表示。
//! 父级可见尺寸由 `ScrollFrame` 写入 `parent_visible_w/h`，
//! `parent_is_frame` 只用于标记「由父级调用 update_scrollbar_visibility」；
//! 由于 Rust 无法从内容反调父对象，`ScrollFrame` 在调用 `update_size()` 后
//! 显式调用自己的 `update_scrollbar_visibility()`。

use crate::flash::BitmapData;

/// 子对象的最小矩形/名称模型（对应 `DisplayObject` 的 `x/y/width/height`）。
#[derive(Clone, Debug, PartialEq)]
pub struct FrameChild {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub visible: bool,
}

impl FrameChild {
    pub fn new(name: impl Into<String>, x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            name: name.into(),
            x,
            y,
            width,
            height,
            visible: true,
        }
    }
}

/// 背景填充类型（`texture` 存在时为位图填充，否则纯色）。
#[derive(Clone, Debug, PartialEq)]
pub enum FrameFill {
    Color(i32),
    Bitmap(BitmapData),
}

#[derive(Clone, Debug)]
pub struct ScrollFrameContents {
    pub color: i32,
    pub texture: Option<BitmapData>,
    pub h_extra: f64,
    pub v_extra: f64,
    /// `graphics.drawRect(0,0,width,height)` 的尺寸。
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub children: Vec<FrameChild>,
    /// 父 `ScrollFrame` 的可见宽高（`visibleW()/visibleH()`）。
    pub parent_visible_w: f64,
    pub parent_visible_h: f64,
    pub parent_is_frame: bool,
    /// 最近一次 `setWidthHeight` 使用的填充记录。
    pub last_fill: FrameFill,
    pub graphics_cleared: bool,
}

impl ScrollFrameContents {
    pub fn new() -> Self {
        Self {
            color: 14_737_632,
            texture: None,
            h_extra: 10.0,
            v_extra: 10.0,
            width: 0.0,
            height: 0.0,
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            children: Vec::new(),
            parent_visible_w: 0.0,
            parent_visible_h: 0.0,
            parent_is_frame: false,
            last_fill: FrameFill::Color(14_737_632),
            graphics_cleared: true,
        }
    }

    pub fn add_child(&mut self, child: FrameChild) -> usize {
        self.children.push(child);
        self.children.len() - 1
    }

    /// 对应 `clear()`：移除所有子对象并把 `x/y` 归零。
    pub fn clear(&mut self) {
        self.children.clear();
        self.x = 0.0;
        self.y = 0.0;
    }

    /// 对应 `setWidthHeight(w, h)`。
    pub fn set_width_height(&mut self, width: f64, height: f64) {
        self.width = width;
        self.height = height;
        self.graphics_cleared = true;
        self.last_fill = match &self.texture {
            Some(t) => FrameFill::Bitmap(t.clone()),
            None => FrameFill::Color(self.color),
        };
    }

    fn parent_is_attached(&self) -> bool {
        self.parent_is_frame
    }

    /// 对应 `updateSize()`；返回是否已改变尺寸。父级联动由 [`ScrollFrame`] 负责。
    pub fn update_size(&mut self) {
        let mut left = 0.0f64;
        let mut right = 0.0f64;
        let mut top = 0.0f64;
        let mut bottom = 0.0f64;
        for child in &self.children {
            left = left.min(child.x);
            top = top.min(child.y);
            right = right.max(child.x + child.width);
            bottom = bottom.max(child.y + child.height);
        }
        if left < 0.0 || top < 0.0 {
            let dx = 0.0f64.max(-left + 5.0);
            let dy = 0.0f64.max(-top + 5.0);
            for child in self.children.iter_mut() {
                child.x += dx;
                child.y += dy;
            }
            right += dx;
            bottom += dy;
        }
        right += self.h_extra;
        bottom += self.v_extra;
        if self.parent_is_attached() {
            let vis_w = (self.parent_visible_w - self.x) / self.scale_x;
            let vis_h = (self.parent_visible_h - self.y) / self.scale_y;
            right = right.max(vis_w);
            bottom = bottom.max(vis_h);
        }
        self.set_width_height(right, bottom);
    }
}

impl Default for ScrollFrameContents {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_size_children_shift_extras_and_parent_bounds() {
        let mut c = ScrollFrameContents::new();
        assert_eq!(c.color, 14_737_632);
        assert_eq!(c.h_extra, 10.0);
        assert_eq!(c.v_extra, 10.0);
        let a = c.add_child(FrameChild::new("a", 10.0, 20.0, 30.0, 40.0));
        let _b = c.add_child(FrameChild::new("b", 5.0, 5.0, 10.0, 10.0));
        c.update_size();
        // 无负坐标：right=40, bottom=60；+extras -> 50 x 70
        assert_eq!(c.width, 50.0);
        assert_eq!(c.height, 70.0);
        assert_eq!(c.children[a].x, 10.0);

        // 负坐标：dx=max(0, -(-4)+5)=9；dy=max(0,-(-3)+5)=8
        let mut c2 = ScrollFrameContents::new();
        c2.add_child(FrameChild::new("neg", -4.0, -3.0, 20.0, 10.0));
        c2.add_child(FrameChild::new("pos", 10.0, 10.0, 5.0, 5.0));
        c2.update_size();
        assert_eq!(c2.children[0].x, 5.0);
        assert_eq!(c2.children[0].y, 5.0);
        assert_eq!(c2.children[1].x, 19.0);
        assert_eq!(c2.children[1].y, 18.0);
        // right 原 max(16,15)+9=25, bottom 原 max(10,15)+8=23；+extras -> 35 x 33
        assert_eq!(c2.width, 35.0);
        assert_eq!(c2.height, 33.0);
        c2.clear();
        assert_eq!((c2.x, c2.y), (0.0, 0.0));
        assert!(c2.children.is_empty());

        // 父可见区下限：parent_visible=(200,150), x=10,y=20, scale=1
        // vis_w=190, vis_h=130
        let mut c3 = ScrollFrameContents::new();
        c3.parent_is_frame = true;
        c3.parent_visible_w = 200.0;
        c3.parent_visible_h = 150.0;
        c3.x = 10.0;
        c3.y = 20.0;
        c3.update_size();
        assert_eq!(c3.width, 190.0);
        assert_eq!(c3.height, 130.0);
        // 缩放 2：vis_w=(200-10)/2=95
        c3.scale_x = 2.0;
        c3.scale_y = 2.0;
        c3.update_size();
        assert_eq!(c3.width, 95.0);
        assert_eq!(c3.height, 65.0);
        // 纹理填充
        c3.texture = Some(BitmapData::new(2, 2));
        c3.set_width_height(30.0, 40.0);
        assert!(matches!(c3.last_fill, FrameFill::Bitmap(_)));
    }
}
