//! `blocks/BlockShape.as` 的 Rust 移植（几何/颜色/滤镜数据模型）。
//!
//! 原版继承 `flash.display.Shape`，用 `Graphics` 立即模式绘制 11 种积木轮廓。
//! 本 crate 不保留 Flash 显示树，因此这里保存形状、宽高、substack 高度、
//! 颜色、滤镜参数以及重绘标记；路径几何用 `height()`/`next_block_y()`/
//! `substack1y()`/`substack2y()` 等派生值表达，`redraw()` 只清标记并记录
//! 最近一次填充色，不产生像素。

/// 形状常量（对应 `BlockShape.Shape`）。
pub const RECT_SHAPE: i32 = 1;
pub const BOOLEAN_SHAPE: i32 = 2;
pub const NUMBER_SHAPE: i32 = 3;
pub const CMD_SHAPE: i32 = 4;
pub const FINAL_CMD_SHAPE: i32 = 5;
pub const CMD_OUTLINE_SHAPE: i32 = 6;
pub const HAT_SHAPE: i32 = 7;
pub const PROC_HAT_SHAPE: i32 = 8;
pub const LOOP_SHAPE: i32 = 9;
pub const FINAL_LOOP_SHAPE: i32 = 10;
pub const IF_ELSE_SHAPE: i32 = 11;

/// 轮廓几何常量。
pub const CORNER_INSET: i32 = 3;
pub const INNER_CORNER_INSET: i32 = 2;
pub const BOTTOM_BAR_H: i32 = 16;
pub const DIVIDER_H: i32 = 18;
pub const NOTCH_L1: i32 = 13;
pub const NOTCH_L2: i32 = 16;
pub const NOTCH_R1: i32 = 24;
pub const NOTCH_R2: i32 = 27;
pub const NOTCH_DEPTH: i32 = 3;
pub const EMPTY_SUBSTACK_H: i32 = 12;
pub const SUBSTACK_INSET: i32 = 15;

/// 滤镜参数记录（`blockShapeFilters()` / `dropFeedbackFilters()`）。
#[derive(Clone, Debug, PartialEq)]
pub enum BlockShapeFilter {
    Bevel {
        distance: f64,
        blur_x: f64,
        blur_y: f64,
        highlight_alpha: f64,
        shadow_alpha: f64,
    },
    Glow {
        color: i32,
        strength: f64,
        blur_x: f64,
        blur_y: f64,
        quality: i32,
        inner: bool,
        knockout: bool,
    },
}

#[derive(Clone, Debug)]
pub struct BlockShape {
    /// 注入的 `graphics.beginFill(color)` 颜色（`uint`）。
    pub color: u32,
    pub has_loop_arrow: bool,
    pub shape: i32,
    pub w: i32,
    pub top_h: i32,
    pub substack1_h: i32,
    pub substack2_h: i32,
    pub redraw_needed: bool,
    pub filters: Vec<BlockShapeFilter>,
    /// 最近一次 `redraw()` 的填充色与执行次数。
    pub last_fill_color: Option<u32>,
    pub redraw_count: u32,
    pub graphics_cleared_count: u32,
    pub x: f64,
    pub y: f64,
    /// 显示对象 `visible`（`ScriptsPane.feedbackShape` 会切换）。
    pub visible: bool,
}

impl BlockShape {
    /// 对应 `new BlockShape(shape=1, color=16777215)`。
    pub fn new(shape: i32, color: u32) -> Self {
        let mut s = Self {
            color,
            has_loop_arrow: false,
            shape: RECT_SHAPE,
            w: 0,
            top_h: 0,
            substack1_h: EMPTY_SUBSTACK_H,
            substack2_h: EMPTY_SUBSTACK_H,
            redraw_needed: true,
            filters: Vec::new(),
            last_fill_color: None,
            redraw_count: 0,
            graphics_cleared_count: 0,
            x: 0.0,
            y: 0.0,
            visible: true,
        };
        s.set_shape(shape);
        s.filters = vec![BlockShapeFilter::Bevel {
            distance: 1.0,
            blur_x: 3.0,
            blur_y: 3.0,
            highlight_alpha: 0.3,
            shadow_alpha: 0.6,
        }];
        s
    }

    /// 对应 `setShape(shape)`（原私有，此处公开供测试/复制）。
    pub fn set_shape(&mut self, shape: i32) {
        self.shape = shape;
    }

    /// 对应 `setWidthAndTopHeight(width, topHeight, redraw=false)`。
    pub fn set_width_and_top_height(&mut self, width: i32, top_h: i32, redraw: bool) {
        if width == self.w && top_h == self.top_h {
            return;
        }
        self.w = width;
        self.top_h = top_h;
        self.redraw_needed = true;
        if redraw {
            self.redraw();
        }
    }

    /// 对应 `setWidth(width)`。
    pub fn set_width(&mut self, width: i32) {
        if width == self.w {
            return;
        }
        self.w = width;
        self.redraw_needed = true;
    }

    /// 对应 `setColor(color)`。
    pub fn set_color(&mut self, color: u32) {
        self.color = color;
        self.redraw_needed = true;
    }

    /// 对应 `copyFeedbackShapeFrom(source, dropFeedback)`。
    pub fn copy_feedback_shape_from(&mut self, source: &BlockShape, drop_feedback: bool) {
        self.color = 37_887;
        self.set_shape(source.shape);
        self.w = source.w;
        self.top_h = source.top_h;
        if !drop_feedback && !self.can_have_substack1() {
            self.top_h = source.height();
        }
        self.substack1_h = source.substack1_h;
        self.substack2_h = source.substack2_h;
        self.filters = Self::drop_feedback_filters(drop_feedback);
        self.redraw_needed = true;
        self.redraw();
    }

    fn drop_feedback_filters(drop_feedback: bool) -> Vec<BlockShapeFilter> {
        if drop_feedback {
            vec![BlockShapeFilter::Glow {
                color: 16_777_215,
                strength: 5.0,
                blur_x: 8.0,
                blur_y: 8.0,
                quality: 2,
                inner: false,
                knockout: true,
            }]
        } else {
            vec![BlockShapeFilter::Glow {
                color: 16_777_215,
                strength: 12.0,
                blur_x: 6.0,
                blur_y: 6.0,
                quality: 1,
                inner: true,
                knockout: true,
            }]
        }
    }

    /// 派生 `Shape.height`：按原版各 `draw*` 路径的 y 极值计算。
    pub fn height(&self) -> i32 {
        match self.shape {
            RECT_SHAPE | BOOLEAN_SHAPE | NUMBER_SHAPE => self.top_h,
            FINAL_CMD_SHAPE => self.top_h,
            CMD_SHAPE | CMD_OUTLINE_SHAPE | HAT_SHAPE | PROC_HAT_SHAPE => {
                self.top_h + NOTCH_DEPTH
            }
            LOOP_SHAPE => {
                let arm_y = self.top_h + self.substack1_h - NOTCH_DEPTH;
                arm_y + BOTTOM_BAR_H + NOTCH_DEPTH
            }
            FINAL_LOOP_SHAPE => {
                let arm_y = self.top_h + self.substack1_h - NOTCH_DEPTH;
                arm_y + BOTTOM_BAR_H
            }
            IF_ELSE_SHAPE => {
                let arm1 = self.top_h + self.substack1_h - NOTCH_DEPTH;
                let arm2 = arm1 + DIVIDER_H + self.substack2_h - NOTCH_DEPTH;
                arm2 + BOTTOM_BAR_H + NOTCH_DEPTH
            }
            _ => self.top_h,
        }
    }

    /// 派生 `Shape.width`。
    pub fn width(&self) -> i32 {
        self.w
    }

    /// 对应 `nextBlockY()`：`ProcHatShape` 返回 `topH`，否则 `height - NotchDepth`。
    pub fn next_block_y(&self) -> i32 {
        if self.shape == PROC_HAT_SHAPE {
            self.top_h
        } else {
            self.height() - NOTCH_DEPTH
        }
    }

    /// 对应 `setSubstack1Height(h)`：最小 `EmptySubstackH=12`。
    pub fn set_substack1_height(&mut self, height: i32) {
        let h = height.max(EMPTY_SUBSTACK_H);
        if h != self.substack1_h {
            self.substack1_h = h;
            self.redraw_needed = true;
        }
    }

    /// 对应 `setSubstack2Height(h)`。
    pub fn set_substack2_height(&mut self, height: i32) {
        let h = height.max(EMPTY_SUBSTACK_H);
        if h != self.substack2_h {
            self.substack2_h = h;
            self.redraw_needed = true;
        }
    }

    pub fn can_have_substack1(&self) -> bool {
        self.shape >= LOOP_SHAPE
    }

    pub fn can_have_substack2(&self) -> bool {
        self.shape == IF_ELSE_SHAPE
    }

    pub fn substack1y(&self) -> i32 {
        self.top_h
    }

    pub fn substack2y(&self) -> i32 {
        self.top_h + self.substack1_h + DIVIDER_H - NOTCH_DEPTH
    }

    /// 对应 `redraw()`：只在 `redrawNeeded` 时清空并执行绘制函数。
    pub fn redraw(&mut self) {
        if !self.redraw_needed {
            return;
        }
        self.graphics_cleared_count += 1;
        self.last_fill_color = Some(self.color);
        self.redraw_count += 1;
        self.redraw_needed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_geometry_substacks_and_redraw() {
        let mut b = BlockShape::new(CMD_SHAPE, 0x112233);
        assert_eq!(b.shape, CMD_SHAPE);
        assert_eq!(b.color, 0x112233);
        assert_eq!(b.substack1_h, 12);
        assert_eq!(b.substack2_h, 12);
        assert!(matches!(b.filters[0], BlockShapeFilter::Bevel { .. }));
        // setWidthAndTopHeight(95,22,true) 立即 redraw
        b.set_width_and_top_height(95, 22, true);
        assert_eq!(b.w, 95);
        assert_eq!(b.top_h, 22);
        assert!(!b.redraw_needed);
        assert_eq!(b.redraw_count, 1);
        assert_eq!(b.last_fill_color, Some(0x112233));
        // 同尺寸再次设置不重绘
        b.set_width_and_top_height(95, 22, true);
        assert_eq!(b.redraw_count, 1);
        // Cmd 高度 = topH + NotchDepth
        assert_eq!(b.height(), 25);
        assert_eq!(b.next_block_y(), 22);
        // FinalCmd 无底部凹槽
        let mut fc = BlockShape::new(FINAL_CMD_SHAPE, 0xFFFFFF);
        fc.set_width_and_top_height(50, 20, true);
        assert_eq!(fc.height(), 20);
        assert_eq!(fc.next_block_y(), 17);
        // Loop: arm = topH + substack1H - 3; height = arm + 16 + 3
        let mut lp = BlockShape::new(LOOP_SHAPE, 0xFFFFFF);
        lp.set_width_and_top_height(80, 25, false);
        assert!(lp.redraw_needed);
        lp.set_substack1_height(2); // 下限 12
        assert_eq!(lp.substack1_h, 12);
        assert_eq!(lp.substack1y(), 25);
        assert_eq!(lp.height(), 25 + 12 - 3 + 16 + 3);
        assert!(lp.can_have_substack1());
        assert!(!lp.can_have_substack2());
        // IfElse
        let mut ie = BlockShape::new(IF_ELSE_SHAPE, 0xFFFFFF);
        ie.set_width_and_top_height(100, 20, false);
        ie.set_substack1_height(40);
        ie.set_substack2_height(30);
        assert!(ie.can_have_substack2());
        assert_eq!(ie.substack2y(), 20 + 40 + 18 - 3);
        let arm1 = 20 + 40 - 3;
        let arm2 = arm1 + 18 + 30 - 3;
        assert_eq!(ie.height(), arm2 + 16 + 3);
        // ProcHat nextBlockY = topH
        let mut ph = BlockShape::new(PROC_HAT_SHAPE, 0xFFFFFF);
        ph.set_width_and_top_height(60, 30, false);
        assert_eq!(ph.next_block_y(), 30);
        assert_eq!(ph.height(), 33);
        // Bezier 形状 height = topH
        let mut num = BlockShape::new(NUMBER_SHAPE, 0xFFFFFF);
        num.set_width_and_top_height(40, 20, false);
        assert_eq!(num.height(), 20);

        // copyFeedbackShapeFrom
        let mut target = BlockShape::new(RECT_SHAPE, 0);
        target.copy_feedback_shape_from(&b, true);
        assert_eq!(target.color, 37_887);
        assert_eq!(target.shape, CMD_SHAPE);
        assert_eq!(target.w, 95);
        assert_eq!(target.top_h, 22);
        assert_eq!(target.last_fill_color, Some(37_887));
        assert!(matches!(
            target.filters[0],
            BlockShapeFilter::Glow { strength, quality, knockout, .. } if strength == 5.0 && quality == 2 && knockout
        ));
        // 非 dropFeedback 且 target 不能有 substack1 时 topH = source.height
        let mut target2 = BlockShape::new(CMD_SHAPE, 0);
        target2.copy_feedback_shape_from(&b, false);
        assert_eq!(target2.top_h, 25);
        assert!(matches!(
            target2.filters[0],
            BlockShapeFilter::Glow { strength, inner, .. } if strength == 12.0 && inner
        ));
    }
}
