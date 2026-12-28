//! `svgeditor/Selection.as` 的 Rust 移植：选中对象集合与旋转/缩放/组合操作。
//!
//! 原版依赖 Flash 显示树的 `parent`/`transform.matrix`/`getBounds(target)`；
//! 本 crate 的 [`SvgEditable`] 暴露了等价的矩阵、局部包围盒与元素可变访问，
//! 因此这里完整保留：
//! - 参考对象（`refDispObj`）的旋转/位置与 `getBounds(ref)` 坐标系换算；
//! - `startResize`/`scaleByMouse` 的 8 个手柄比例公式、Shift 等比（首字母大写判定）；
//! - `scaleAroundPoint` 的「平移-反旋-缩放-回旋-回移」矩阵顺序；
//! - `startRotation`/`doRotation` 围绕任意世界中心旋转；
//! - `group`/`ungroup` 以及 `cloneObjs`、`saveTransform`、`setShapeProperties`。
//!
//! 差异（文档标注）：`raise`/`lower` 只记录最近 Z 序操作（无父容器可调整）；
//! `getBounds` 使用对象矩阵与局部包围盒的复合变换近似 Flash 显示树。
//! `scaleByMouse` 接受参考对象局部坐标（同 Flash `refDispObj.mouseX/Y`），
//! 另提供 [`Selection::scale_by_mouse_world`] 接收世界坐标。

use crate::flash::{display::bbox_of_transformed_rect, Matrix, Point, Rectangle};
use crate::svgutils::{ShapeProperties, SvgElement};
use crate::svgeditor::objs::{SVGGroup, SvgEditable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionZOrder {
    Raise,
    Lower,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlobalBoundingPoints {
    pub top_left: Point,
    pub top_right: Point,
    pub bot_left: Point,
    pub bot_right: Point,
}

pub struct Selection {
    pub selected_objects: Vec<Box<dyn SvgEditable>>,
    pub ref_rotation: f64,
    pub ref_x: f64,
    pub ref_y: f64,
    pub ref_active: bool,
    pub initial_matrices: Vec<Matrix>,
    pub initial_temp_matrix: Matrix,
    pub temp_matrix: Matrix,
    pub rotation_center: Point,
    pub orig_rect: Rectangle,
    pub maintain_aspect_ratio: bool,
    pub highlighted: bool,
    pub removed: bool,
    pub last_z_order: Option<SelectionZOrder>,
    pub initial_bounds: Rectangle,
}

fn rotation_matrix(rotation_deg: f64) -> Matrix {
    let mut m = Matrix::identity();
    m.rotate(rotation_deg.to_radians());
    m
}

fn matrix_rotation_deg(m: &Matrix) -> f64 {
    m.b.atan2(m.a).to_degrees()
}

fn ref_matrix_from(rotation_deg: f64, x: f64, y: f64) -> Matrix {
    let mut m = rotation_matrix(rotation_deg);
    m.tx = x;
    m.ty = y;
    m
}

impl Selection {
    /// 对应 AS3 `clone()`：克隆选中对象并重新计算参考框。
    pub fn clone_selection(&self) -> Selection {
        Selection::new(self.clone_objs())
    }

    /// 对应 `new Selection(param1:Array)`。
    pub fn new(selected_objects: Vec<Box<dyn SvgEditable>>) -> Self {
        let mut s = Self {
            selected_objects,
            ref_rotation: 0.0,
            ref_x: 0.0,
            ref_y: 0.0,
            ref_active: true,
            initial_matrices: Vec::new(),
            initial_temp_matrix: Matrix::identity(),
            temp_matrix: Matrix::identity(),
            rotation_center: Point::new(0.0, 0.0),
            orig_rect: Rectangle::new(0.0, 0.0, 0.0, 0.0),
            maintain_aspect_ratio: false,
            highlighted: false,
            removed: false,
            last_z_order: None,
            initial_bounds: Rectangle::new(0.0, 0.0, 0.0, 0.0),
        };
        s.create_ref_object();
        s
    }

    fn create_ref_object(&mut self) {
        self.ref_active = true;
        if self.selected_objects.is_empty() {
            self.ref_rotation = 0.0;
            self.ref_x = 0.0;
            self.ref_y = 0.0;
            self.temp_matrix = Matrix::identity();
            self.initial_bounds = Rectangle::new(0.0, 0.0, 0.0, 0.0);
            return;
        }
        if self.selected_objects.len() == 1 {
            self.ref_rotation = matrix_rotation_deg(&self.selected_objects[0].matrix());
        } else {
            self.ref_rotation = 0.0;
        }
        // 原版先设 rotation，ref 仍在 (0,0) 计算 getBounds(ref)，再把 x/y 设为 bounds 左上
        let initial_ref = ref_matrix_from(self.ref_rotation, 0.0, 0.0);
        let rect = self.get_bounds_in_space(&initial_ref);
        self.initial_bounds = rect;
        self.ref_x = rect.x;
        self.ref_y = rect.y;
        self.temp_matrix = ref_matrix_from(self.ref_rotation, self.ref_x, self.ref_y);
        self.initial_temp_matrix = self.temp_matrix;
    }

    /// 当前参考对象（`refDispObj`）的局部到世界矩阵。
    pub fn ref_matrix(&self) -> Matrix {
        self.temp_matrix
    }

    /// 对应 `cloneObjs(contentLayer)`：克隆选中对象（含各自矩阵）。
    pub fn clone_objs(&self) -> Vec<Box<dyn SvgEditable>> {
        self.selected_objects
            .iter()
            .map(|o| o.clone_editable())
            .collect()
    }

    pub fn shutdown(&mut self) {
        self.ref_active = false;
    }

    pub fn contains_index(&self, index: usize) -> bool {
        index < self.selected_objects.len()
    }

    pub fn raise(&mut self) {
        self.last_z_order = Some(SelectionZOrder::Raise);
    }

    pub fn lower(&mut self) {
        self.last_z_order = Some(SelectionZOrder::Lower);
    }

    pub fn remove(&mut self) {
        if self.selected_objects.is_empty() {
            return;
        }
        self.selected_objects.clear();
        self.removed = true;
    }

    /// 对应 `group()`：多个对象移入新 `SVGGroup`，返回只含该组的新 Selection。
    pub fn group(mut self) -> Selection {
        if self.selected_objects.len() <= 1 {
            return self;
        }
        let objs = std::mem::take(&mut self.selected_objects);
        let mut group = SVGGroup::new(SvgElement::new("g", ""));
        group.children = objs;
        let boxed: Box<dyn SvgEditable> = Box::new(group);
        Selection::new(vec![boxed])
    }

    /// 对应 `ungroup()`：拆开单个组，子对象矩阵左乘组矩阵。
    pub fn ungroup(mut self) -> Selection {
        if !self.is_group() {
            return self;
        }
        let group_matrix = self.selected_objects[0].matrix();
        let children = self.selected_objects[0].take_children().unwrap_or_default();
        let mut new_children = Vec::with_capacity(children.len());
        for mut child in children {
            let mut m = child.matrix();
            // AS3: childMatrix.concat(groupMatrix) -> groupMatrix * childMatrix
            m.concat(&group_matrix);
            child.set_matrix(m);
            new_children.push(child);
        }
        // 原版 ungroup 从最后一个子节点向前 push 进新数组，Selection 中顺序反转（怪癖）
        new_children.reverse();
        self.selected_objects.clear();
        Selection::new(new_children)
    }

    pub fn is_group(&self) -> bool {
        self.selected_objects.len() == 1 && self.selected_objects[0].is_group()
    }

    pub fn is_text_field(&self) -> bool {
        self.selected_objects.len() == 1 && self.selected_objects[0].is_text_field()
    }

    pub fn can_move_by_mouse(&self) -> bool {
        !self.is_text_field() || self.selected_objects[0].can_move_by_mouse()
    }

    pub fn is_shape(&self) -> bool {
        self.selected_objects.len() == 1 && self.selected_objects[0].is_shape()
    }

    pub fn get_objs(&self) -> &[Box<dyn SvgEditable>] {
        &self.selected_objects
    }

    pub fn get_objs_mut(&mut self) -> &mut Vec<Box<dyn SvgEditable>> {
        &mut self.selected_objects
    }

    /// 对应 `saveTransform()`：把矩阵写入各元素 `transform="matrix(...)"`。
    pub fn save_transform(&mut self) {
        for obj in &mut self.selected_objects {
            let m = obj.matrix();
            let s = format!(
                "matrix({},{},{},{},{},{})",
                crate::value::number_to_string(m.a),
                crate::value::number_to_string(m.b),
                crate::value::number_to_string(m.c),
                crate::value::number_to_string(m.d),
                crate::value::number_to_string(m.tx),
                crate::value::number_to_string(m.ty),
            );
            let el = obj.element_mut();
            el.transform = Some(m);
            el.set_attribute("transform", s);
        }
    }

    /// 对应 `getRotation(parent)`：单对象返回其局部到父矩阵的旋转角度。
    pub fn get_rotation(&self) -> f64 {
        if self.selected_objects.len() == 1 {
            matrix_rotation_deg(&self.selected_objects[0].matrix())
        } else {
            0.0
        }
    }

    /// 对应 `getBounds(targetCoordinateSpace)`：把所有选中对象包围盒变换到
    /// 指定参考矩阵的局部坐标并求并集。
    pub fn get_bounds_in_space(&self, ref_matrix: &Matrix) -> Rectangle {
        if self.selected_objects.is_empty() {
            return Rectangle::new(0.0, 0.0, 0.0, 0.0);
        }
        let mut inv = *ref_matrix;
        inv.invert();
        let mut acc: Option<Rectangle> = None;
        for obj in &self.selected_objects {
            let combined = Matrix::mul(&inv, &obj.matrix());
            let r = bbox_of_transformed_rect(obj.local_bounds(), &combined);
            acc = Some(match acc {
                None => r,
                Some(a) => a.union(&r),
            });
        }
        acc.unwrap_or_else(|| Rectangle::new(0.0, 0.0, 0.0, 0.0))
    }

    /// `getBounds(self.refDispObj)`。
    pub fn get_bounds_ref(&self) -> Rectangle {
        self.get_bounds_in_space(&self.ref_matrix())
    }

    /// 世界/父坐标空间包围盒（`ref_matrix` 为单位矩阵时）。
    pub fn get_bounds_world(&self) -> Rectangle {
        self.get_bounds_in_space(&Matrix::identity())
    }

    pub fn start_resize(&mut self, handle: &str) {
        self.save_matrices();
        self.orig_rect = self.get_bounds_ref();
        self.maintain_aspect_ratio = handle != handle.to_lowercase();
    }

    fn save_matrices(&mut self) {
        self.initial_matrices = self
            .selected_objects
            .iter()
            .map(|o| o.matrix())
            .collect();
    }

    /// 对应 `scaleByMouse(param1:handle)`；`mouse` 为参考对象局部坐标。
    pub fn scale_by_mouse(&mut self, handle: &str, mouse: Point) {
        let r = self.orig_rect;
        let mut sx = 1.0;
        let mut sy = 1.0;
        let anchor_name;
        match handle {
            "topLeft" => {
                anchor_name = "bottomRight";
                sx = (r.right() - mouse.x) / r.width;
                sy = (r.bottom() - mouse.y) / r.height;
            }
            "top" => {
                anchor_name = "bottomRight";
                sy = (r.bottom() - mouse.y) / r.height;
            }
            "topRight" => {
                anchor_name = "bottomLeft";
                sx = (mouse.x - r.x) / r.width;
                sy = (r.bottom() - mouse.y) / r.height;
            }
            "right" => {
                anchor_name = "topLeft";
                sx = (mouse.x - r.x) / r.width;
            }
            "bottomLeft" => {
                anchor_name = "topRight";
                sx = (r.right() - mouse.x) / r.width;
                sy = (mouse.y - r.y) / r.height;
            }
            "bottom" => {
                anchor_name = "topLeft";
                sy = (mouse.y - r.y) / r.height;
            }
            "bottomRight" => {
                anchor_name = "topLeft";
                sx = (mouse.x - r.x) / r.width;
                sy = (mouse.y - r.y) / r.height;
            }
            "left" => {
                anchor_name = "bottomRight";
                sx = (r.right() - mouse.x) / r.width;
            }
            _ => {
                anchor_name = "bottomRight";
            }
        }
        // 锚点取手柄的对角（原版 `_loc_6 = _loc_2[_loc_5]`，_loc_5 是 anchor_name）
        let mut anchor_local = match anchor_name {
            "topLeft" => Point::new(r.x, r.y),
            "bottomRight" => Point::new(r.right(), r.bottom()),
            "topRight" => Point::new(r.right(), r.y),
            "bottomLeft" => Point::new(r.x, r.bottom()),
            _ => Point::new(r.right(), r.bottom()),
        };
        // refDispObj.parent.globalToLocal(ref.localToGlobal(anchor))，parent 为世界
        let ref_m = self.ref_matrix();
        anchor_local = ref_m.transform_point(Point::new(anchor_local.x, anchor_local.y));
        let anchor = anchor_local;
        if self.maintain_aspect_ratio {
            let m = sx.max(sy);
            sy = sx.max(sy);
            sx = m;
        }
        for i in 0..self.selected_objects.len() {
            let initial = self.initial_matrices.get(i).copied().unwrap_or_else(|| {
                self.selected_objects[i].matrix()
            });
            self.scale_around_point(i, anchor.x, anchor.y, sx, sy, initial);
        }
    }

    /// 便捷：`mouse` 为世界坐标，先经参考矩阵逆变换为局部坐标。
    pub fn scale_by_mouse_world(&mut self, handle: &str, world_mouse: Point) {
        let mut inv = self.ref_matrix();
        inv.invert();
        let local = inv.transform_point(world_mouse);
        self.scale_by_mouse(handle, local);
    }

    fn scale_around_point(
        &mut self,
        index: usize,
        ax: f64,
        ay: f64,
        sx: f64,
        sy: f64,
        initial: Matrix,
    ) {
        if index >= self.selected_objects.len() {
            return;
        }
        let angle = self.ref_rotation.to_radians();
        let mut m = initial;
        m.translate(-ax, -ay);
        m.rotate(-angle);
        m.scale(sx, sy);
        m.rotate(angle);
        m.translate(ax, ay);
        self.selected_objects[index].set_matrix(m);
    }

    /// 对应 `startRotation(globalPoint)`：`point` 为世界坐标。
    pub fn start_rotation(&mut self, point: Point) {
        self.rotation_center = point;
        self.save_matrices();
        self.initial_temp_matrix = self.temp_matrix;
    }

    /// 对应 `doRotation(angleRad)`。
    pub fn do_rotation(&mut self, angle: f64) {
        let center = self.rotation_center;
        for i in 0..self.selected_objects.len() {
            let mut m = self
                .initial_matrices
                .get(i)
                .copied()
                .unwrap_or_else(|| self.selected_objects[i].matrix());
            self.selected_objects[i].set_matrix(m);
            m.translate(-center.x, -center.y);
            m.rotate(angle);
            m.translate(center.x, center.y);
            self.selected_objects[i].set_matrix(m);
        }
        // refDispObj.globalToLocal(rotationCenter) 使用当前 ref 矩阵
        let mut inv = self.temp_matrix;
        inv.invert();
        let local_center = inv.transform_point(center);
        let mut m = self.initial_temp_matrix;
        m.translate(-local_center.x, -local_center.y);
        m.rotate(angle);
        m.translate(local_center.x, local_center.y);
        self.temp_matrix = m;
        self.ref_rotation = matrix_rotation_deg(&m);
        self.ref_x = m.tx;
        self.ref_y = m.ty;
    }

    /// 对应 `getGlobalBoundingPoints()`：返回参考对象的旋转后四角世界坐标。
    pub fn get_global_bounding_points(&self) -> GlobalBoundingPoints {
        let r = self.get_bounds_ref();
        let m = self.ref_matrix();
        GlobalBoundingPoints {
            top_left: m.transform_point(Point::new(r.x, r.y)),
            top_right: m.transform_point(Point::new(r.right(), r.y)),
            bot_left: m.transform_point(Point::new(r.x, r.bottom())),
            bot_right: m.transform_point(Point::new(r.right(), r.bottom())),
        }
    }

    /// 对应 `setTLPosition(targetPoint)`；`point` 为世界坐标。
    pub fn set_tl_position(&mut self, point: Point) {
        let rect = self.get_bounds_ref();
        let m = self.ref_matrix();
        let current_tl = m.transform_point(Point::new(rect.x, rect.y));
        let delta = Point::new(point.x - current_tl.x, point.y - current_tl.y);
        for obj in &mut self.selected_objects {
            let mut om = obj.matrix();
            om.tx += delta.x;
            om.ty += delta.y;
            obj.set_matrix(om);
        }
        self.ref_x += delta.x;
        self.ref_y += delta.y;
        self.temp_matrix.tx += delta.x;
        self.temp_matrix.ty += delta.y;
    }

    /// 对应 `setShapeProperties(props)`：应用到每个选中元素并重绘。
    pub fn set_shape_properties(&mut self, props: &ShapeProperties) {
        for obj in &mut self.selected_objects {
            obj.element_mut().apply_shape_props(props, false);
            obj.redraw();
        }
    }

    /// 对应 `toggleHighlight`：仅记录高亮状态（无滤镜队列）。
    pub fn toggle_highlight(&mut self, on: bool) {
        self.highlighted = on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgeditor::objs::SVGShape;

    fn rect_shape(x: f64, y: f64, w: f64, h: f64) -> SVGShape {
        let mut el = SvgElement::new("rect", "");
        el.set_attribute("x", x);
        el.set_attribute("y", y);
        el.set_attribute("width", w);
        el.set_attribute("height", h);
        el.convert_to_path();
        let mut sh = SVGShape::new(el);
        sh.redraw();
        sh
    }

    #[test]
    fn bounds_clone_and_save_transform_matrix_string() {
        let mut s = Selection::new(vec![Box::new(rect_shape(10.0, 20.0, 30.0, 40.0))]);
        assert!((s.ref_x - 10.0).abs() < 1e-9);
        assert!((s.ref_y - 20.0).abs() < 1e-9);
        let b = s.get_bounds_ref();
        assert!((b.width - 30.0).abs() < 1e-9);
        assert!((b.height - 40.0).abs() < 1e-9);
        assert_eq!(s.get_rotation(), 0.0);
        let clones = s.clone_objs();
        assert_eq!(clones.len(), 1);
        let mut m = Matrix::identity();
        m.translate(10.0, 20.0);
        s.selected_objects[0].set_matrix(m);
        s.save_transform();
        let el = s.selected_objects[0].element();
        assert_eq!(el.get_string("transform", ""), "matrix(1,0,0,1,10,20)");
        assert_eq!(el.transform, Some(m));
        assert!(s.is_shape());
        assert!(!s.is_group());
        // clone 修改不影响原对象
        m.translate(5.0, 0.0);
        s.selected_objects[0].set_matrix(m);
        assert_eq!(clones[0].matrix().tx, 0.0);
        // 高亮/删除/Z 序记录
        s.toggle_highlight(true);
        assert!(s.highlighted);
        s.raise();
        assert_eq!(s.last_z_order, Some(SelectionZOrder::Raise));
        s.remove();
        assert!(s.removed);
        assert!(s.selected_objects.is_empty());
    }

    #[test]
    fn group_ungroup_and_z_actions() {
        let s = Selection::new(vec![
            Box::new(rect_shape(0.0, 0.0, 10.0, 10.0)),
            Box::new(rect_shape(20.0, 0.0, 10.0, 10.0)),
        ]);
        let mut g = s.group();
        assert!(g.is_group());
        assert_eq!(g.selected_objects.len(), 1);
        // 组内 bounds 应包含两个矩形 [0..30]
        let b = g.get_bounds_world();
        assert!((b.width - 30.0).abs() < 1e-9);
        // 给组设置平移与缩放矩阵，然后 ungroup 应把组矩阵乘到子对象
        let mut gm = Matrix::identity();
        gm.scale(2.0, 2.0);
        gm.tx = 5.0;
        g.selected_objects[0].set_matrix(gm);
        let u = g.ungroup();
        assert_eq!(u.selected_objects.len(), 2);
        assert!(!u.is_group());
        // 原版 ungroup 对子对象逆序 push，新 Selection 顺序反转
        for obj in &u.selected_objects {
            let m0 = obj.matrix();
            assert!((m0.a - 2.0).abs() < 1e-9);
            // group * child: child matrix identity -> tx = 5
            assert!((m0.tx - 5.0).abs() < 1e-9);
        }
        // 单对象 group 原样返回
        let one = Selection::new(vec![Box::new(rect_shape(0.0, 0.0, 5.0, 5.0))]);
        let one_grouped = one.group();
        assert!(!one_grouped.is_group());
    }

    #[test]
    fn rotate_and_scale_around_anchor() {
        let mut s = Selection::new(vec![Box::new(rect_shape(0.0, 0.0, 10.0, 10.0))]);
        // 单对象 ref 在 (0,0)，局部 bounds 0..10
        s.start_resize("bottomRight");
        // 鼠标拖到 (20,20)：锚点 topLeft(0,0) 世界；sx=sy=2
        s.scale_by_mouse("bottomRight", Point::new(20.0, 20.0));
        let m = s.selected_objects[0].matrix();
        // 绕对角线锚点 topLeft(0,0) 放大 2 倍
        assert!((m.a - 2.0).abs() < 1e-9);
        assert!((m.d - 2.0).abs() < 1e-9);
        assert!(m.tx.abs() < 1e-9);
        assert!(m.ty.abs() < 1e-9);
        // Shift 等比（句柄首字母大写 -> maintain aspect）
        let mut s = Selection::new(vec![Box::new(rect_shape(0.0, 0.0, 10.0, 10.0))]);
        s.start_resize("bottomRight");
        s.maintain_aspect_ratio = true;
        s.scale_by_mouse("bottomRight", Point::new(30.0, 10.0)); // sx=3, sy=1 -> both3
        let m = s.selected_objects[0].matrix();
        assert!((m.a - 3.0).abs() < 1e-9);
        assert!((m.d - 3.0).abs() < 1e-9);
        // 旋转：绕世界 (0,0) 旋转 90°（弧度 PI/2）
        let mut s = Selection::new(vec![Box::new(rect_shape(0.0, 0.0, 10.0, 10.0))]);
        s.start_rotation(Point::new(0.0, 0.0));
        s.do_rotation(std::f64::consts::FRAC_PI_2);
        let m = s.selected_objects[0].matrix();
        // 旋转矩阵：[0,1,-1,0]；点 (1,0) -> (0,1)
        assert!(m.a.abs() < 1e-9);
        assert!((m.b - 1.0).abs() < 1e-9);
        assert!((m.c + 1.0).abs() < 1e-9);
        // tl position 平移
        let before_tx = s.selected_objects[0].matrix().tx;
        let pts = s.get_global_bounding_points();
        // 将左上角移到 (100, 100)
        s.set_tl_position(Point::new(100.0, 100.0));
        let after_tx = s.selected_objects[0].matrix().tx;
        assert!(((after_tx - before_tx) - (100.0 - pts.top_left.x)).abs() < 1e-6);
    }

    #[test]
    fn set_shape_properties_writes_both_fill_and_stroke() {
        let mut s = Selection::new(vec![Box::new(rect_shape(5.0, 5.0, 20.0, 20.0))]);
        let mut props = ShapeProperties::default();
        props.fill_color = 0x00FF00;
        props.stroke_color = 0x0000FF;
        props.stroke_width = 3.0;
        s.set_shape_properties(&props);
        let el = s.selected_objects[0].element();
        assert_eq!(el.get_string("fill", ""), "#00FF00");
        assert_eq!(el.get_string("stroke", ""), "#0000FF");
        assert!((el.get_number("stroke-width", 0.0) - 3.0).abs() < 1e-9);
    }
}
