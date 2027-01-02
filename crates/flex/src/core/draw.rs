//! 自定义矢量绘制指令列表（供自绘组件在保留节点上追加图形与文字）。
//!
//! `skin.rs` 在绘制完节点皮肤与内建文本后，会按顺序重放 `Node.custom_draw`
//! 中的指令；坐标均为节点本地逻辑像素。文字指令通过独立的旋转/缩放矩阵
//! 生成 EditText 字形轮廓，因此支持任意角度与竖排标签。

use std::rc::Rc;
use rustflash_render::bitmap::BitmapData;

/// 一条自绘指令。
#[derive(Clone, Debug)]
pub enum DrawOp {
    /// 实心/描边线段（由四边形填充实现，避免描边闭合差异）。
    Line { x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: u32 },
    /// 直角矩形（可带填充和边框）。
    Rect { x: f32, y: f32, w: f32, h: f32, fill: Option<u32>, border: Option<(u32, f32)> },
    /// 圆角矩形（可带填充和边框）。
    RoundRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Option<u32>,
        border: Option<(u32, f32)>,
    },
    /// 椭圆/圆（可带填充和边框）。
    Circle { cx: f32, cy: f32, r: f32, fill: Option<u32>, border: Option<(u32, f32)> },
    /// 实心多边形。
    Polygon { points: Vec<(f32, f32)>, color: u32 },
    /// 位图：把已解码的 RGBA 位图绘制到本地矩形 `(x, y, w, h)`（自动缩放）。
    Bitmap {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        image: Rc<BitmapData>,
    },
    /// 文本：以 `(pivot_x, pivot_y)` 为旋转/定位枢轴，文本布局盒左上角位于
    /// `(offset_x, offset_y)`（均相对枢轴），整体绕枢轴旋转 `angle_deg` 度（顺时针）。
    Text {
        pivot_x: f32,
        pivot_y: f32,
        offset_x: f32,
        offset_y: f32,
        text: String,
        w: f32,
        h: f32,
        size: f32,
        color: u32,
        angle_deg: f32,
    },
}

/// 自定义绘制场景；`Rc` 包装使声明树比较与节点克隆保持 O(1)。
#[derive(Clone, Debug)]
pub struct DrawScene {
    pub ops: Rc<Vec<DrawOp>>,
    /// Optional node-local rectangle used to clip custom text at render time.
    /// Vector geometry is expected to be clipped by the component already.
    pub clip_rect: Option<(f32, f32, f32, f32)>,
}

impl DrawScene {
    pub fn new(ops: Vec<DrawOp>) -> Self {
        Self { ops: Rc::new(ops), clip_rect: None }
    }
    pub fn from_rc(ops: Rc<Vec<DrawOp>>) -> Self {
        Self { ops, clip_rect: None }
    }
    pub fn with_clip_rect(mut self, rect: (f32, f32, f32, f32)) -> Self {
        self.clip_rect = Some(rect);
        self
    }
}

impl PartialEq for DrawScene {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.ops, &other.ops) && self.clip_rect == other.clip_rect
    }
}
