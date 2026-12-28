//! `ISVGEditable.as`：可编辑 SVG 对象的共同接口。
//!
//! 在 AS3 版本的 `getElement`/`redraw`/`clone` 之外，Rust 侧补充了显示对象
//! 变换矩阵、局部包围盒与类型判断方法，供 `Selection` 等数据层算法复用。

use crate::flash::{Matrix, Rectangle};
use crate::svgutils::SvgElement;

pub trait SvgEditable {
    /// 对应 `getElement()`：把当前显示对象的矩阵写回元素并返回元素副本。
    fn get_element(&mut self) -> SvgElement;
    /// 对应 `redraw()`：根据元素数据刷新渲染结果。
    fn redraw(&mut self);
    /// 对应 `clone()`：返回深拷贝（AS3 用 `element.clone()` 浅拷贝元素再重绘）。
    fn clone_editable(&self) -> Box<dyn SvgEditable>;

    /// 当前显示对象局部到父坐标的变换矩阵。
    fn matrix(&self) -> Matrix;
    fn set_matrix(&mut self, m: Matrix);
    /// 对象自身元素的只读/可变访问（代替 AS3 引用语义）。
    fn element(&self) -> &SvgElement;
    fn element_mut(&mut self) -> &mut SvgElement;
    /// 局部内容包围盒（不含自身变换矩阵）。
    fn local_bounds(&self) -> Rectangle;
    /// 对应 `getBounds` 在父坐标空间中的包围盒（含自身变换）。
    fn bounds_in_parent(&self) -> Rectangle {
        let m = self.matrix();
        crate::flash::display::bbox_of_transformed_rect(self.local_bounds(), &m)
    }
    fn is_group(&self) -> bool {
        false
    }
    fn is_text_field(&self) -> bool {
        false
    }
    fn is_shape(&self) -> bool {
        false
    }
    fn can_move_by_mouse(&self) -> bool {
        !self.is_text_field() || true
    }
    /// 若为 `SVGGroup`，取出其子对象列表（用于 `ungroup`）。
    fn take_children(&mut self) -> Option<Vec<Box<dyn SvgEditable>>> {
        None
    }
}
