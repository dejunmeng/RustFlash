//! `svgeditor/tools/ObjectTransformer.as`：选择框、缩放/旋转/移动控制器。
//!
//! 原版是挂在工具栏层上的 `Sprite`，内部有 8 个缩放方块手柄、1 个旋转
//! 圆手柄和 1 个移动圆手柄，监听鼠标/键盘并修改 `Selection` 与选中对象矩阵。
//! Rust 侧没有显示树与真实事件，故保留完整状态机与几何计算，把事件化为
//! 显式方法（`resize_down/move/up`、`move_down/move/up`、`rotate_down/move/up`、
//! `selection_box_*`、`key_pressed`）。关键行为：
//! - 选择新对象时工具矩阵重置为 `rotation = target.getRotation()`；`showUI` 用
//!   工具矩阵逆变换计算手柄局部坐标，末尾按原版把 `x/y` 归零（`tx=ty=0`）；
//! - `showUI` 中旋转手柄本应 `normalize(20)`，但原版对临时 Point 归一化的
//!   结果被丢弃，实际使用未归一化向量 `top - move`（怪癖，已保留）；
//! - `moveHandler` 中移动手柄 + Shift 时 `moveOffset = null`，鼠标移动只更新
//!   `moveHandle` 坐标，不移动选中对象；`centerMoved` 在松开时置位；
//! - `selectionBoxHandler` 框选时把矩形四边各扩展 20% 再 `containsRect`；
//! - `keyPressed` 中 Delete/Backspace 删除、方向键每次移动 1 像素、
//!   键码 99 不处理、103 (G) 切换 group/ungroup。

use crate::flash::{Matrix, Point, Rectangle};
use crate::svgeditor::objs::SvgEditable;
use crate::svgeditor::Selection;

pub const DASH_LENGTH: u32 = 3;
pub const DASH_COLOR: u32 = 13421772;
pub const GRP_DASH_LENGTH: u32 = 3;
pub const GRP_DASH_COLOR: u32 = 16489216;
pub const RESIZE_COLOR: u32 = 0;
pub const ROTATE_COLOR: u32 = 6710886;
pub const MOVE_COLOR: u32 = 52224;
pub const HT_RESIZER: u32 = 0;
pub const HT_ROTATOR: u32 = 1;
pub const HT_MOVER: u32 = 2;

pub const SCALE_HANDLES: [&str; 8] = [
    "topLeft",
    "top",
    "topRight",
    "right",
    "bottomRight",
    "bottom",
    "bottomLeft",
    "left",
];

/// 手柄外观数据（替代 `makeHandle` 里的 `Sprite.graphics` 绘制）。
#[derive(Clone, Debug, PartialEq)]
pub struct HandleVisual {
    pub handle_type: u32,
    pub color: u32,
    pub is_circle: bool,
    /// 方块手柄为矩形 (-3,-3,6,6)；圆手柄半径为 4。
    pub rect: Rectangle,
    pub radius: f64,
}

pub struct ObjectTransformer {
    pub target_obj: Option<Selection>,
    pub active_handle: Option<String>,
    /// 工具自身 `transform.matrix`（相对父层；父层/内容层坐标在无显示树模型
    /// 中视为同一世界坐标）。
    pub transform: Matrix,
    pub selection_rect: Rectangle,
    pub center_moved: bool,
    pub copied_objects: Vec<Box<dyn SvgEditable>>,
    pub moving_handle: bool,
    pub was_moved: bool,
    pub selection_origin: Option<Point>,
    pub initial_matrix: Matrix,
    pub initial_rotation: f64,
    pub initial_rotation2: f64,
    pub move_offset: Option<Point>,
    pub handles_visible: bool,
    pub top_left_handle: Point,
    pub top_handle: Point,
    pub top_right_handle: Point,
    pub right_handle: Point,
    pub bottom_right_handle: Point,
    pub bottom_handle: Point,
    pub bottom_left_handle: Point,
    pub left_handle: Point,
    pub rotate_handle: Point,
    pub move_handle: Point,
    pub change_events: u32,
    pub select_events: u32,
    pub keyboard_listening: bool,
    /// 工具自身变换矩阵是否在 `showUI()` 末尾归零（数据记录，原版怪癖）。
    pub last_show_reset_translation: bool,
}

impl Default for ObjectTransformer {
    fn default() -> Self {
        Self::new()
    }
}

fn element_key(obj: &dyn SvgEditable) -> String {
    let el = obj.element();
    format!("{}#{}", el.tag, el.id)
}

fn selections_equivalent(a: &Selection, b: &Selection) -> bool {
    if a.selected_objects.len() != b.selected_objects.len() {
        return false;
    }
    a.selected_objects
        .iter()
        .zip(b.selected_objects.iter())
        .all(|(x, y)| element_key(x.as_ref()) == element_key(y.as_ref()) && x.matrix().equals(&y.matrix()))
}

impl ObjectTransformer {
    pub fn new() -> Self {
        Self {
            target_obj: None,
            active_handle: None,
            transform: Matrix::identity(),
            selection_rect: Rectangle::new(-5.0, -5.0, 5.0, 5.0),
            center_moved: false,
            copied_objects: Vec::new(),
            moving_handle: false,
            was_moved: false,
            selection_origin: None,
            initial_matrix: Matrix::identity(),
            initial_rotation: 0.0,
            initial_rotation2: 0.0,
            move_offset: None,
            handles_visible: true,
            top_left_handle: Point::new(0.0, 0.0),
            top_handle: Point::new(0.0, 0.0),
            top_right_handle: Point::new(0.0, 0.0),
            right_handle: Point::new(0.0, 0.0),
            bottom_right_handle: Point::new(0.0, 0.0),
            bottom_handle: Point::new(0.0, 0.0),
            bottom_left_handle: Point::new(0.0, 0.0),
            left_handle: Point::new(0.0, 0.0),
            rotate_handle: Point::new(0.0, 0.0),
            move_handle: Point::new(0.0, 0.0),
            change_events: 0,
            select_events: 0,
            keyboard_listening: false,
            last_show_reset_translation: false,
        }
    }

    pub fn local_to_global(&self, p: Point) -> Point {
        self.transform.transform_point(p)
    }

    pub fn global_to_local(&self, p: Point) -> Point {
        let mut inv = self.transform;
        inv.invert();
        inv.transform_point(p)
    }

    /// 对应 `makeHandle(type)` 的绘制参数。
    pub fn make_handle(handle_type: u32) -> HandleVisual {
        let color = match handle_type {
            HT_RESIZER => RESIZE_COLOR,
            HT_ROTATOR => ROTATE_COLOR,
            HT_MOVER => MOVE_COLOR,
            _ => 0,
        };
        let is_circle = handle_type == HT_ROTATOR || handle_type == HT_MOVER;
        let (rect, radius) = if is_circle {
            (
                Rectangle::new(-4.0, -4.0, 8.0, 8.0),
                4.0,
            )
        } else {
            (Rectangle::new(-3.0, -3.0, 6.0, 6.0), 0.0)
        };
        HandleVisual {
            handle_type,
            color,
            is_circle,
            rect,
            radius,
        }
    }

    pub fn handle_type_for_name(name: &str) -> u32 {
        match name {
            "rotate" => HT_ROTATOR,
            "move" => HT_MOVER,
            _ => HT_RESIZER,
        }
    }

    pub fn toggle_handles(&mut self, visible: bool) {
        self.handles_visible = visible;
    }

    pub fn init(&mut self) {
        let target = self.target_obj.take();
        self.select(target, false);
    }

    pub fn shutdown(&mut self) {
        self.select(None, false);
        self.keyboard_listening = false;
    }

    /// 对应 `select(target, moveOnSelect = false)`。
    pub fn select(&mut self, target: Option<Selection>, param2: bool) {
        // 原版 `this.targetObj == param1 && param1`（同对象）分支
        let same = match (&self.target_obj, &target) {
            (Some(old), Some(new)) => selections_equivalent(old, new),
            _ => false,
        };
        if same && target.is_some() {
            if param2 {
                self.move_down(false, false, Point::new(0.0, 0.0), false);
            }
            let rect = {
                let t = self.target_obj.as_ref().unwrap();
                t.get_bounds_in_space(&self.transform)
            };
            self.selection_rect = rect;
            self.center_moved = false;
            self.show_ui();
            return;
        }
        if let Some(mut old) = self.target_obj.take() {
            old.toggle_highlight(false);
            old.shutdown();
        }
        self.target_obj = target;
        self.handles_visible = self.target_obj.is_some();
        if self.target_obj.is_some() {
            {
                let t = self.target_obj.as_mut().unwrap();
                t.toggle_highlight(true);
            }
            // transform.matrix = new Matrix(); rotation = target.getRotation(contentLayer)
            let rotation = self.target_obj.as_ref().unwrap().get_rotation();
            let mut m = Matrix::identity();
            m.rotate(rotation.to_radians());
            self.transform = m;
            let rect = self.target_obj.as_ref().unwrap().get_bounds_in_space(&self.transform);
            self.selection_rect = rect;
            self.center_moved = false;
            self.show_ui();
            if param2 {
                self.move_down(false, false, Point::new(0.0, 0.0), true);
            }
            self.keyboard_listening = true;
        } else {
            self.keyboard_listening = false;
            self.transform = Matrix::identity();
            self.handles_visible = false;
        }
        self.select_events += 1;
    }

    /// 重新计算当前选择的边框并刷新手柄（对应 `select(this.targetObj)` 同对象分
    /// 支的行为）。
    pub fn refresh_same_selection(&mut self) {
        if self.target_obj.is_none() {
            return;
        }
        let rect = self
            .target_obj
            .as_ref()
            .unwrap()
            .get_bounds_in_space(&self.transform);
        self.selection_rect = rect;
        self.center_moved = false;
        self.show_ui();
    }

    pub fn get_selection(&self) -> Option<&Selection> {
        self.target_obj.as_ref()
    }

    pub fn get_selected_element(&self) -> Option<&dyn SvgEditable> {
        let t = self.target_obj.as_ref()?;
        if t.selected_objects.len() == 1 {
            Some(t.selected_objects[0].as_ref())
        } else {
            None
        }
    }

    pub fn delete_selection(&mut self) {
        if let Some(t) = &mut self.target_obj {
            t.remove();
        }
        self.select(None, false);
    }

    /// 对应 `edit(candidate, event)`：候选对象来自鼠标下。
    /// 返回是否处理了该对象（用于宿主端判断是否继续事件）。
    pub fn edit(
        &mut self,
        candidate: Option<Box<dyn SvgEditable>>,
        shift_key: bool,
        ctrl_key: bool,
    ) -> bool {
        let Some(cand) = candidate else {
            self.select(None, false);
            return true;
        };
        let key = element_key(cand.as_ref());
        let in_selection = self
            .target_obj
            .as_ref()
            .map(|t| {
                t.selected_objects
                    .iter()
                    .any(|o| element_key(o.as_ref()) == key)
            })
            .unwrap_or(false);
        if in_selection {
            if shift_key || ctrl_key {
                if let Some(t) = &mut self.target_obj {
                    t.selected_objects
                        .retain(|o| element_key(o.as_ref()) != key);
                }
                let empty = self
                    .target_obj
                    .as_ref()
                    .map(|t| t.selected_objects.is_empty())
                    .unwrap_or(true);
                if empty {
                    self.select(None, false);
                } else {
                    self.refresh_same_selection();
                }
            } else {
                // 原版 moveHandler(new MouseEvent(MOUSE_DOWN))：开始拖动
                self.move_down(false, false, Point::new(0.0, 0.0), false);
            }
            true
        } else {
            if self.target_obj.is_some() && (shift_key || ctrl_key) {
                if let Some(t) = &mut self.target_obj {
                    t.selected_objects.push(cand);
                }
                self.refresh_same_selection();
            } else {
                self.select(Some(Selection::new(vec![cand])), true);
            }
            // edit 在 else 分支末尾再派发一次 Event("select")
            self.select_events += 1;
            true
        }
    }

    /// 对应 `keyPressed`；`text_input_focus` 为真时直接忽略。
    /// 返回是否应派发 CHANGE 事件。
    pub fn key_pressed(
        &mut self,
        key_code: u32,
        ctrl_key: bool,
        text_input_focus: bool,
    ) -> bool {
        if text_input_focus {
            return false;
        }
        let mut changed = false;
        match key_code {
            46 | 8 => {
                // Keyboard.DELETE / BACKSPACE
                self.delete_selection();
                changed = true;
            }
            38 => {
                // UP
                self.transform.ty -= 1.0;
                self.update_target();
                changed = true;
            }
            40 => {
                // DOWN
                self.transform.ty += 1.0;
                self.update_target();
                changed = true;
            }
            37 => {
                // LEFT
                self.transform.tx -= 1.0;
                self.update_target();
                changed = true;
            }
            39 => {
                // RIGHT
                self.transform.tx += 1.0;
                self.update_target();
                changed = true;
            }
            99 => {
                // 'c'：原版仅把 changed 置 false，ctrlKey 分支为空
                let _ = ctrl_key;
                changed = false;
            }
            103 => {
                // 'g'：group / ungroup 切换
                if let Some(sel) = self.target_obj.take() {
                    let new_sel = if sel.is_group() {
                        sel.ungroup()
                    } else {
                        sel.group()
                    };
                    self.select(Some(new_sel), false);
                    changed = true;
                }
            }
            _ => {
                changed = false;
            }
        }
        if changed {
            self.change_events += 1;
        }
        changed
    }

    /// 对应 `updateTarget()`：把 topLeftHandle 的全局位置同步为选择框左上角。
    pub fn update_target(&mut self) {
        if self.target_obj.is_none() {
            return;
        }
        let loc = self.local_to_global(self.top_left_handle);
        if let Some(t) = &mut self.target_obj {
            t.set_tl_position(loc);
        }
    }

    /// 对应 `showUI()`：根据目标全局包围点计算 10 个手柄局部坐标，
    /// 并在末尾把工具 x/y 归零（原版怪癖）。
    pub fn show_ui(&mut self) {
        let Some(t) = self.target_obj.as_ref() else {
            return;
        };
        let pts = t.get_global_bounding_points();
        let is_group = t.is_group();
        let _dash_length = if is_group {
            GRP_DASH_LENGTH
        } else {
            DASH_LENGTH
        };
        let _dash_color = if is_group {
            GRP_DASH_COLOR
        } else {
            DASH_COLOR
        };
        let mut inv = self.transform;
        inv.invert();
        let tl = inv.transform_point(pts.top_left);
        let tr = inv.transform_point(pts.top_right);
        let bl = inv.transform_point(pts.bot_left);
        let br = inv.transform_point(pts.bot_right);

        self.top_left_handle = tl;
        self.top_right_handle = tr;
        self.bottom_left_handle = bl;
        self.bottom_right_handle = br;
        if !self.center_moved {
            self.move_handle = Point::new((tl.x + br.x) / 2.0, (tl.y + br.y) / 2.0);
        }
        self.top_handle = Point::new((tl.x + tr.x) / 2.0, (tl.y + tr.y) / 2.0);
        self.left_handle = Point::new((tl.x + bl.x) / 2.0, (tl.y + bl.y) / 2.0);
        self.bottom_handle = Point::new((bl.x + br.x) / 2.0, (bl.y + br.y) / 2.0);
        self.right_handle = Point::new((tr.x + br.x) / 2.0, (tr.y + br.y) / 2.0);
        // 原版：_loc_8 = new Point(top - move); new Point(...).normalize(20) 的结果被丢弃
        let v = Point::new(
            self.top_handle.x - self.move_handle.x,
            self.top_handle.y - self.move_handle.y,
        );
        self.rotate_handle = Point::new(self.top_handle.x + v.x, self.top_handle.y + v.y);
        // _loc_9 = 0; y = 0; x = _loc_9;
        self.transform.tx = 0.0;
        self.transform.ty = 0.0;
        self.last_show_reset_translation = true;
    }

    /// 对应 `resizeHandler` 的 MOUSE_DOWN。
    pub fn resize_down(&mut self, handle: &str) -> bool {
        if !SCALE_HANDLES.contains(&handle) {
            return false;
        }
        let Some(t) = &mut self.target_obj else {
            return false;
        };
        self.active_handle = Some(handle.to_string());
        self.center_moved = false;
        t.start_resize(handle);
        true
    }

    /// 对应 `resizeHandler` 的 MOUSE_MOVE；输入为世界/舞台鼠标坐标。
    pub fn resize_move(&mut self, world_mouse: Point) -> bool {
        let Some(handle) = self.active_handle.clone() else {
            return false;
        };
        if !SCALE_HANDLES.contains(&handle.as_str()) {
            return false;
        }
        let Some(t) = &mut self.target_obj else {
            return false;
        };
        let mut inv_ref = t.ref_matrix();
        inv_ref.invert();
        let local = inv_ref.transform_point(world_mouse);
        t.scale_by_mouse(&handle, local);
        self.show_ui();
        true
    }

    /// 对应 `resizeHandler` 的 MOUSE_UP。
    pub fn resize_up(&mut self) -> bool {
        self.active_handle = None;
        let Some(t) = &mut self.target_obj else {
            return false;
        };
        t.save_transform();
        self.change_events += 1;
        true
    }

    /// 对应 `moveHandler` 的 MOUSE_DOWN。
    /// `event_target_is_move_handle` 对应 `event.target == moveHandle`。
    pub fn move_down(
        &mut self,
        event_target_is_move_handle: bool,
        shift_key: bool,
        parent_mouse: Point,
        param2: bool,
    ) -> bool {
        let Some(t) = &self.target_obj else {
            return false;
        };
        if !t.can_move_by_mouse() {
            return false;
        }
        if event_target_is_move_handle && shift_key {
            self.move_offset = None;
        } else {
            self.move_offset = Some(Point::new(
                parent_mouse.x - self.transform.tx,
                parent_mouse.y - self.transform.ty,
            ));
        }
        self.was_moved = param2;
        self.moving_handle = true;
        true
    }

    /// 对应 `moveHandler` 的 MOUSE_MOVE；输入为父层/世界鼠标坐标。
    pub fn move_move(&mut self, parent_mouse: Point) {
        if let Some(offset) = self.move_offset {
            self.transform.tx = parent_mouse.x - offset.x;
            self.transform.ty = parent_mouse.y - offset.y;
            self.update_target();
        } else {
            // moveOffset == null：只更新 moveHandle（工具局部鼠标坐标）
            let local = self.global_to_local(parent_mouse);
            self.move_handle = local;
        }
        self.was_moved = true;
    }

    /// 对应 `moveHandler` 的 MOUSE_UP。
    pub fn move_up(&mut self) -> bool {
        self.center_moved = self.move_offset.is_none();
        self.move_offset = None;
        self.moving_handle = false;
        let Some(t) = &mut self.target_obj else {
            return false;
        };
        t.save_transform();
        self.change_events += 1;
        true
    }

    /// 对应 `rotateHandler` 的 MOUSE_DOWN。
    pub fn rotate_down(&mut self) -> bool {
        if self.target_obj.is_none() {
            return false;
        }
        self.initial_matrix = self.transform;
        self.initial_rotation = (self.rotate_handle.y - self.move_handle.y)
            .atan2(self.rotate_handle.x - self.move_handle.x);
        let world_center = self.local_to_global(self.move_handle);
        self.target_obj
            .as_mut()
            .unwrap()
            .start_rotation(world_center);
        true
    }

    /// 对应 `rotateHandler` 的 MOUSE_MOVE；输入为世界/舞台鼠标坐标。
    pub fn rotate_move(&mut self, world_mouse: Point) {
        if self.target_obj.is_none() {
            return;
        }
        self.transform = self.initial_matrix;
        let local_mouse = self.global_to_local(world_mouse);
        let angle = (local_mouse.y - self.move_handle.y)
            .atan2(local_mouse.x - self.move_handle.x);
        let before = self.initial_matrix.clone();
        let point = before.transform_point(self.move_handle);
        let mut m = before;
        m.tx -= point.x;
        m.ty -= point.y;
        let delta = angle - self.initial_rotation;
        m.rotate(delta);
        m.tx += point.x;
        m.ty += point.y;
        self.transform = m;
        if let Some(t) = &mut self.target_obj {
            t.do_rotation(delta);
        }
    }

    /// 对应 `rotateHandler` 的 MOUSE_UP。
    pub fn rotate_up(&mut self) -> bool {
        let Some(t) = &mut self.target_obj else {
            return false;
        };
        t.save_transform();
        self.change_events += 1;
        true
    }

    /// 对应 `selectionBoxHandler` 的 MOUSE_DOWN。
    pub fn selection_box_down(&mut self, tools_mouse: Point) {
        self.selection_origin = Some(tools_mouse);
        self.select(None, false);
    }

    /// 计算当前拖拽框选矩形（`min/max` 包围）。
    pub fn selection_box_rect(&self, tools_mouse: Point) -> Option<Rectangle> {
        let origin = self.selection_origin?;
        let left = origin.x.min(tools_mouse.x);
        let top = origin.y.min(tools_mouse.y);
        let right = origin.x.max(tools_mouse.x);
        let bottom = origin.y.max(tools_mouse.y);
        Some(Rectangle::new(left, top, right - left, bottom - top))
    }

    /// 对应 `attemptSelect(rect)`：把矩形四边各扩展 20% 后挑选完全包含在
    /// 其中的对象下标。
    pub fn attempt_select_indices(
        rect: Rectangle,
        candidates: &[Box<dyn SvgEditable>],
    ) -> Vec<usize> {
        let ex = rect.width * 0.2;
        let ey = rect.height * 0.2;
        let expanded = Rectangle::new(
            rect.x - ex,
            rect.y - ey,
            rect.width + 2.0 * ex,
            rect.height + 2.0 * ey,
        );
        let mut out = Vec::new();
        for (i, c) in candidates.iter().enumerate() {
            let r = c.bounds_in_parent();
            let contained = expanded.x <= r.x
                && expanded.y <= r.y
                && expanded.right() >= r.right()
                && expanded.bottom() >= r.bottom();
            if contained && !out.contains(&i) {
                out.push(i);
            }
        }
        out
    }

    /// 对应 `selectionBoxHandler` 的 MOUSE_MOVE。
    pub fn selection_box_move(&mut self, tools_mouse: Point) -> Option<Rectangle> {
        self.selection_box_rect(tools_mouse)
    }

    /// 对应 `selectionBoxHandler` 的 MOUSE_UP：结束框选并按结果建立 Selection
    /// （选中对象为传入候选的克隆）。返回选中的候选下标集合。
    pub fn selection_box_up(
        &mut self,
        tools_mouse: Point,
        candidates: &[Box<dyn SvgEditable>],
    ) -> Option<Vec<usize>> {
        let rect = self.selection_box_rect(tools_mouse)?;
        self.selection_origin = None;
        let indices = Self::attempt_select_indices(rect, candidates);
        let selected: Vec<Box<dyn SvgEditable>> = indices
            .iter()
            .map(|&i| candidates[i].clone_editable())
            .collect();
        if selected.is_empty() {
            self.select(None, false);
        } else {
            self.select(Some(Selection::new(selected)), false);
        }
        Some(indices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::SvgElement;
    use crate::svgeditor::objs::SVGShape;

    fn rect_shape(x: f64, y: f64, w: f64, h: f64, id: &str) -> SVGShape {
        let mut el = SvgElement::new("rect", id);
        el.set_attribute("x", x);
        el.set_attribute("y", y);
        el.set_attribute("width", w);
        el.set_attribute("height", h);
        el.convert_to_path();
        let mut s = SVGShape::new(el);
        s.redraw();
        s
    }

    #[test]
    fn handles_constants_visuals_and_select_show_ui_quirk() {
        let h = ObjectTransformer::make_handle(HT_RESIZER);
        assert_eq!(h.color, 0);
        assert!(!h.is_circle);
        assert_eq!(h.rect, Rectangle::new(-3.0, -3.0, 6.0, 6.0));
        let h = ObjectTransformer::make_handle(HT_ROTATOR);
        assert_eq!(h.color, 6710886);
        assert!(h.is_circle);
        assert!((h.radius - 4.0).abs() < 1e-9);
        let h = ObjectTransformer::make_handle(HT_MOVER);
        assert_eq!(h.color, 52224);
        assert!(h.is_circle);
        assert_eq!(DASH_COLOR, 13421772);
        assert_eq!(GRP_DASH_COLOR, 16489216);
        assert_eq!(SCALE_HANDLES.len(), 8);

        let mut tool = ObjectTransformer::new();
        assert_eq!(tool.selection_rect, Rectangle::new(-5.0, -5.0, 5.0, 5.0));
        let sel = Selection::new(vec![Box::new(rect_shape(10.0, 20.0, 30.0, 60.0, "r1"))]);
        tool.select(Some(sel), false);
        assert!(tool.handles_visible);
        assert_eq!(tool.select_events, 1);
        // showUI 坐标（世界=局部，无旋转）
        assert_eq!(tool.top_left_handle, Point::new(10.0, 20.0));
        assert_eq!(tool.top_right_handle, Point::new(40.0, 20.0));
        assert_eq!(tool.bottom_left_handle, Point::new(10.0, 80.0));
        assert_eq!(tool.bottom_right_handle, Point::new(40.0, 80.0));
        assert_eq!(tool.move_handle, Point::new(25.0, 50.0));
        assert_eq!(tool.top_handle, Point::new(25.0, 20.0));
        assert_eq!(tool.left_handle, Point::new(10.0, 50.0));
        assert_eq!(tool.bottom_handle, Point::new(25.0, 80.0));
        assert_eq!(tool.right_handle, Point::new(40.0, 50.0));
        // 原版旋转手柄未归一化：top + (top - move) = (25, 20) + (0, -30) = (25, -10)
        assert_eq!(tool.rotate_handle, Point::new(25.0, -10.0));
        // showUI 末尾把工具 x/y 归零
        assert_eq!(tool.transform.tx, 0.0);
        assert_eq!(tool.transform.ty, 0.0);
        assert!(tool.last_show_reset_translation);
        // selectionRect 为 getBounds(工具) 的结果（工具初始单位矩阵）
        assert!((tool.selection_rect.x - 10.0).abs() < 1e-9);
        assert!((tool.selection_rect.width - 30.0).abs() < 1e-9);
        assert!((tool.selection_rect.height - 60.0).abs() < 1e-9);
        tool.shutdown();
        assert!(tool.target_obj.is_none());
        assert!(!tool.handles_visible);
        assert!(!tool.keyboard_listening);
    }

    #[test]
    fn move_selection_with_offset_and_center_handle_quirk() {
        let mut tool = ObjectTransformer::new();
        let sel = Selection::new(vec![Box::new(rect_shape(0.0, 0.0, 10.0, 10.0, "r1"))]);
        tool.select(Some(sel), false);
        // 拖动：父鼠标 (100,100)，工具 tx/ty=0 => offset (100,100)
        assert!(tool.move_down(false, false, Point::new(100.0, 100.0), false));
        assert_eq!(tool.move_offset, Some(Point::new(100.0, 100.0)));
        tool.move_move(Point::new(115.0, 125.0));
        assert!(tool.was_moved);
        assert_eq!(tool.transform.tx, 15.0);
        assert_eq!(tool.transform.ty, 25.0);
        // 选择对象被移到 (15,25)
        let (bx, by) = {
            let b = tool.get_selection().unwrap().get_bounds_world();
            (b.x, b.y)
        };
        assert!((bx - 15.0).abs() < 1e-6);
        assert!((by - 25.0).abs() < 1e-6);
        assert!(tool.move_up());
        assert_eq!(tool.change_events, 1);
        // saveTransform 已写入 matrix(...)
        let m = tool.get_selection().unwrap().selected_objects[0]
            .element()
            .get_string("transform", "");
        assert_eq!(m, "matrix(1,0,0,1,15,25)");

        // 移动手柄 + Shift：moveOffset=null，只更新 moveHandle，不移动对象
        assert!(tool.move_down(true, true, Point::new(50.0, 60.0), false));
        assert_eq!(tool.move_offset, None);
        let before = tool.get_selection().unwrap().get_bounds_world();
        tool.move_move(Point::new(70.0, 80.0));
        let after = tool.get_selection().unwrap().get_bounds_world();
        assert!((after.x - before.x).abs() < 1e-9);
        // tool-local mouse = world mouse - (tx,ty) = (55,55)
        assert_eq!(tool.move_handle, Point::new(55.0, 55.0));
        tool.move_up();
        assert!(tool.center_moved);
        assert_eq!(tool.change_events, 2);
    }

    #[test]
    fn resize_bottom_right_scales_and_saves_matrix() {
        let mut tool = ObjectTransformer::new();
        let sel = Selection::new(vec![Box::new(rect_shape(0.0, 0.0, 10.0, 10.0, "r1"))]);
        tool.select(Some(sel), false);
        assert!(tool.resize_down("bottomRight"));
        assert_eq!(tool.active_handle.as_deref(), Some("bottomRight"));
        // 拖到 (20,20)：sx=sy=2，锚点 topLeft(0,0)
        assert!(tool.resize_move(Point::new(20.0, 20.0)));
        let m = tool.get_selection().unwrap().selected_objects[0].matrix();
        assert!((m.a - 2.0).abs() < 1e-9);
        assert!((m.d - 2.0).abs() < 1e-9);
        // showUI 刷新后边长为 20
        assert!((tool.bottom_right_handle.x - 20.0).abs() < 1e-6);
        assert!((tool.bottom_right_handle.y - 20.0).abs() < 1e-6);
        assert!(tool.resize_up());
        assert_eq!(tool.active_handle, None);
        assert_eq!(tool.change_events, 1);
        let attr = tool
            .get_selection()
            .unwrap()
            .selected_objects[0]
            .element()
            .get_string("transform", "");
        assert!(attr.starts_with("matrix(2,0,0,2,"));
        // 非法手柄名忽略
        assert!(!tool.resize_down("bogus"));
    }

    #[test]
    fn rotate_around_move_handle_and_save_transform() {
        let mut tool = ObjectTransformer::new();
        let sel = Selection::new(vec![Box::new(rect_shape(0.0, 0.0, 10.0, 10.0, "r1"))]);
        tool.select(Some(sel), false);
        // handes: move=(5,5), rotate=(5,-5); initialRotation = atan2(-10,0)? wait move to rotate: rotate.y-move.y=-10, x=0 -> -PI/2
        assert!(tool.rotate_down());
        assert!((tool.initial_rotation + std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // 鼠标移到世界 (15,5)：相对 moveHandle(5,5) 的角度=0 -> delta=+PI/2
        tool.rotate_move(Point::new(15.0, 5.0));
        let m = tool.get_selection().unwrap().selected_objects[0].matrix();
        assert!(m.a.abs() < 1e-9);
        assert!((m.b - 1.0).abs() < 1e-9);
        assert!((m.c + 1.0).abs() < 1e-9);
        // 工具变换也旋转了 90°
        assert!((tool.transform.b - 1.0).abs() < 1e-9);
        assert!(tool.rotate_up());
        assert_eq!(tool.change_events, 1);
        let attr = tool
            .get_selection()
            .unwrap()
            .selected_objects[0]
            .element()
            .get_string("transform", "");
        assert!(attr.starts_with("matrix("), "attr={}", attr);
        let inner = &attr[7..attr.len() - 1];
        let vals: Vec<f64> = inner
            .split(',')
            .map(|v| v.parse::<f64>().unwrap())
            .collect();
        assert_eq!(vals.len(), 6);
        assert!(vals[0].abs() < 1e-9);
        assert!((vals[1] - 1.0).abs() < 1e-9);
        assert!((vals[2] + 1.0).abs() < 1e-9);
        assert!(vals[3].abs() < 1e-9);
    }

    #[test]
    fn keyboard_group_ungroup_arrows_and_delete() {
        let mut tool = ObjectTransformer::new();
        let sel = Selection::new(vec![
            Box::new(rect_shape(0.0, 0.0, 10.0, 10.0, "r1")),
            Box::new(rect_shape(20.0, 0.0, 10.0, 10.0, "r2")),
        ]);
        tool.select(Some(sel), false);
        assert_eq!(tool.select_events, 1);
        // G 组合
        assert!(tool.key_pressed(103, false, false));
        assert!(tool.get_selection().unwrap().is_group());
        assert_eq!(tool.change_events, 1);
        // 再按 G 拆组（返回 Selection 顺序反转，仍 2 个）
        assert!(tool.key_pressed(103, false, false));
        assert!(!tool.get_selection().unwrap().is_group());
        assert_eq!(tool.get_selection().unwrap().selected_objects.len(), 2);
        assert_eq!(tool.change_events, 2);
        // 方向键右移 1 像素
        let before = tool.get_selection().unwrap().get_bounds_world();
        assert!(tool.key_pressed(39, false, false));
        let after = tool.get_selection().unwrap().get_bounds_world();
        assert!(((after.x - before.x) - 1.0).abs() < 1e-6);
        assert_eq!(tool.change_events, 3);
        // 文本输入聚焦时忽略
        assert!(!tool.key_pressed(39, false, true));
        // 'c' 不处理
        assert!(!tool.key_pressed(99, true, false));
        // Delete 清空选择
        assert!(tool.key_pressed(46, false, false));
        assert!(tool.get_selection().is_none());
        assert_eq!(tool.change_events, 4);
    }

    #[test]
    fn edit_add_remove_and_box_selection_expands_20_percent() {
        let mut tool = ObjectTransformer::new();
        let a = rect_shape(0.0, 0.0, 10.0, 10.0, "a");
        let b = rect_shape(20.0, 0.0, 10.0, 10.0, "b");
        assert!(tool.edit(Some(Box::new(a.clone())), false, false));
        assert_eq!(tool.get_selection().unwrap().selected_objects.len(), 1);
        // 原版 select(new, true) 会进入拖动状态
        assert!(tool.moving_handle);
        assert!(tool.was_moved);
        // Shift 追加
        assert!(tool.edit(Some(Box::new(b.clone())), true, false));
        assert_eq!(tool.get_selection().unwrap().selected_objects.len(), 2);
        // Shift 再点 a 移除
        assert!(tool.edit(Some(Box::new(a.clone())), true, false));
        assert_eq!(tool.get_selection().unwrap().selected_objects.len(), 1);
        // 点击空白清空
        tool.edit(None, false, false);
        assert!(tool.get_selection().is_none());

        // 框选：矩形 (0,0,10,10) 扩展 20% -> 宽高各 +4，范围 -2..12
        let candidates: Vec<Box<dyn SvgEditable>> = vec![Box::new(a), Box::new(b)];
        let rect = Rectangle::new(0.0, 0.0, 10.0, 10.0);
        let idx = ObjectTransformer::attempt_select_indices(rect, &candidates);
        assert_eq!(idx, vec![0]);

        tool.selection_box_down(Point::new(0.0, 0.0));
        assert!(tool.get_selection().is_none());
        let r = tool.selection_box_move(Point::new(10.0, 10.0)).unwrap();
        assert_eq!(r, Rectangle::new(0.0, 0.0, 10.0, 10.0));
        let picked = tool
            .selection_box_up(Point::new(10.0, 10.0), &candidates)
            .unwrap();
        assert_eq!(picked, vec![0]);
        assert_eq!(tool.get_selection().unwrap().selected_objects.len(), 1);
    }
}
