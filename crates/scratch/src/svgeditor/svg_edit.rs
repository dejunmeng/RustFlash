//! `svgeditor/SVGEdit.as` 的 Rust 移植：SVG 造型编辑器状态与装配。
//!
//! 原版继承 `Sprite`，包含 `workArea`/`canvasLayer`/`visibleArea`/`contentLayer`/
//! `toolsLayer`/`uiLayer` 等显示层、工具栏 `IconButton`、`ShapePropertyUI`、
//! 滚动条，并按 `toolMode` 创建以下工具之一：
//! `select`(ObjectTransformer)、`pathedit`、`ellipse`、`rect`、`text`、`path`、
//! `clone`、`eyedropper`、`paintbucket`；`front`/`back`/`group`/`ungroup`
//! 为瞬时工具（不切换 `toolMode`，直接操作当前选择）。
//!
//! 本 crate 没有 Flash 显示树/位图 `draw` 与 `Resources` 位图，因此：
//! - 图层用状态坐标（`work_area_x/y`、`visible_area_x/y`、`visible_mask_*`、
//!   `shape_ui` 几何等）表达，`content_layer` 用 [`RenderedSprite`] 持有可编辑对象；
//! - `toolsButtons` 复用 [`IconButton`] 状态模型（位图尺寸使用 24×24 占位）；
//! - 工具切换、选择保留/恢复、`front/back/group/ungroup`、`updateShapeUI`、
//!   `endCurrentTool`、`setShapeProperties`、`editCostume`、`saveSVG`、
//!   `translateContents` 等数据与字符串输出完整保留；
//! - `experimentPaintBucket` 原版用 `BitmapData.draw` 光栅化内容层后阈值+泛洪，
//!   这里无光栅器，仅对透明底做整幅填充近似（在文档与测试中标注）；
//! - 图标 `makeToolButton` 的位图/CSS 渐变绘制没有图像输出，保留按钮名称/开关状态。

use std::collections::HashMap;

use crate::flash::{BitmapData, Matrix, Point, Rectangle};
use crate::scratch::ScratchCostume;
use crate::svgeditor::objs::{SVGBitmap, SVGShape, SvgEditable};
use crate::svgeditor::renderer::RenderedSprite;
use crate::svgeditor::shape_property_ui::{ShapePropertyUI, TM_FILL};
use crate::svgeditor::tools::{
    CloneTool, EllipseTool, EyeDropperTool, ObjectTransformer, PaintBucketTool, PathEditTool,
    PathTool, RectangleTool, TextTool,
};
use crate::svgeditor::Selection;
use crate::svgutils::{ShapeProperties, SVGExport, SvgElement};
use crate::uiwidgets::{IconButton, Scrollbar};

pub const SCALE_SIZE: f64 = 1.0;
pub const TOOL_LIST: [&str; 16] = [
    "select",
    "pathedit",
    "space",
    "path",
    "rect",
    "ellipse",
    "text",
    "space",
    "clone",
    "eyedropper",
    "paintbucket",
    "space",
    "front",
    "back",
    "group",
    "ungroup",
];
pub const IMMEDIATE_TOOLS: [&str; 4] = ["back", "front", "group", "ungroup"];
pub const BMP_TOOL_LIST: [&str; 4] = ["wand", "lasso", "eraser", "slice"];
pub const UNIMPLEMENTED_TOOLS: [&str; 4] = ["wand", "lasso", "eraser", "slice"];
pub const CANVAS_WIDTH: f64 = 480.0;
pub const CANVAS_HEIGHT: f64 = 360.0;
pub const WORK_MARGIN: f64 = 25.0;
pub const EDITOR_BG_COLOR: u32 = 15790080;
pub const UI_BORDER_COLOR: u32 = 13421772;

/// 当前工具实例（对应 AS3 `currentTool:SVGTool` 的多种子类）。
pub enum ToolInstance {
    Select(ObjectTransformer),
    PathEdit(PathEditTool),
    Ellipse(EllipseTool),
    Rect(RectangleTool),
    Text(TextTool),
    Path(PathTool),
    Clone(CloneTool),
    EyeDropper(EyeDropperTool),
    PaintBucket(PaintBucketTool),
}

impl ToolInstance {
    pub fn name(&self) -> &'static str {
        match self {
            ToolInstance::Select(_) => "select",
            ToolInstance::PathEdit(_) => "pathedit",
            ToolInstance::Ellipse(_) => "ellipse",
            ToolInstance::Rect(_) => "rect",
            ToolInstance::Text(_) => "text",
            ToolInstance::Path(_) => "path",
            ToolInstance::Clone(_) => "clone",
            ToolInstance::EyeDropper(_) => "eyedropper",
            ToolInstance::PaintBucket(_) => "paintbucket",
        }
    }

    /// 对应 `currentTool is SVGEditTool`：可见区是否接收鼠标事件。
    pub fn is_edit_tool(&self) -> bool {
        matches!(
            self,
            ToolInstance::PathEdit(_)
                | ToolInstance::Text(_)
                | ToolInstance::EyeDropper(_)
                | ToolInstance::PaintBucket(_)
        )
    }

    pub fn as_select(&self) -> Option<&ObjectTransformer> {
        match self {
            ToolInstance::Select(t) => Some(t),
            _ => None,
        }
    }

    pub fn as_select_mut(&mut self) -> Option<&mut ObjectTransformer> {
        match self {
            ToolInstance::Select(t) => Some(t),
            _ => None,
        }
    }
}

pub struct SVGEdit {
    pub tool_mode: String,
    pub current_tool: Option<ToolInstance>,
    pub shape_ui: ShapePropertyUI,
    pub tools_buttons: HashMap<String, IconButton>,
    pub content_layer: RenderedSprite,
    pub renderer: crate::svgeditor::Renderer,
    pub target_costume: Option<ScratchCostume>,
    pub is_scene: bool,
    pub last_saved_svg: Option<Vec<u8>>,
    pub app_update_costume_requested: bool,
    pub w: i32,
    pub h: i32,
    pub work_area_x: f64,
    pub work_area_y: f64,
    pub visible_area_x: f64,
    pub visible_area_y: f64,
    pub visible_area_mouse_enabled: bool,
    pub visible_area_mouse_children: bool,
    pub visible_mask_width: f64,
    pub visible_mask_height: f64,
    pub h_scrollbar: Scrollbar,
    pub v_scrollbar: Scrollbar,
    pub h_scrollbar_visible: bool,
    pub v_scrollbar_visible: bool,
    pub scrollbar_thickness: i32,
    pub is_bg_drawn: bool,
    pub ui_panel_rect: Option<Rectangle>,
    pub cursors: HashMap<String, bool>,
    pub current_cursor: String,
    pub cursor_set_events: u32,
    pub highlight_animations: u32,
    pub use_experiment_paint_bucket: bool,
    pub tool_change_listeners: u32,
    pub save_count: u32,
    /// DisplayObject 坐标（供 `ImagesPart` 等布局使用）。
    pub x: f64,
    pub y: f64,
}

/// 兼容别名（名称大小写两种习惯）。
pub type SvgEdit = SVGEdit;

impl Default for SVGEdit {
    fn default() -> Self {
        Self::new()
    }
}

impl SVGEdit {
    /// 对应 `new SVGEdit(app)`；不需要 `Scratch` 引用，`app.viewedObj().updateCostume()`
    /// 改为记录 [`SVGEdit::app_update_costume_requested`]。
    pub fn new() -> Self {
        let mut edit = Self {
            tool_mode: String::new(),
            current_tool: None,
            shape_ui: ShapePropertyUI::new(),
            tools_buttons: HashMap::new(),
            content_layer: RenderedSprite::new(),
            renderer: crate::svgeditor::Renderer,
            target_costume: None,
            is_scene: false,
            last_saved_svg: None,
            app_update_costume_requested: false,
            w: 0,
            h: 0,
            x: 0.0,
            y: 0.0,
            work_area_x: 0.0,
            work_area_y: 0.0,
            visible_area_x: 0.0,
            visible_area_y: 0.0,
            visible_area_mouse_enabled: false,
            visible_area_mouse_children: false,
            visible_mask_width: 0.0,
            visible_mask_height: 0.0,
            h_scrollbar: Scrollbar::new(50.0, 9.0),
            v_scrollbar: Scrollbar::new(9.0, 50.0),
            h_scrollbar_visible: true,
            v_scrollbar_visible: true,
            scrollbar_thickness: 9,
            is_bg_drawn: false,
            ui_panel_rect: None,
            cursors: HashMap::new(),
            current_cursor: "auto".to_string(),
            cursor_set_events: 0,
            highlight_animations: 0,
            use_experiment_paint_bucket: false,
            tool_change_listeners: 0,
            save_count: 0,
        };
        edit.create_tools();
        let mut props = ShapeProperties::default();
        props.fill_color = 255;
        props.stroke_color = 0;
        props.stroke_width = 4.0;
        edit.shape_ui.update_ui(&props);
        edit.select_handler();
        edit.set_tool_mode("path");
        edit
    }

    fn create_tools(&mut self) {
        // 工具栏循环：space 使 y += 8；group 不累加高度导致 group/ungroup 重叠（怪癖）
        let mut y = 27.0f64;
        for name in TOOL_LIST {
            if name == "space" {
                y += 8.0;
                continue;
            }
            let is_immediate = IMMEDIATE_TOOLS.contains(&name);
            let mut btn = IconButton::new(name, 24.0, 24.0, !is_immediate);
            btn.is_momentary = is_immediate;
            btn.y = y;
            if name != "group" {
                y += btn.height;
            }
            self.tools_buttons.insert(name.to_string(), btn);
        }
        for name in BMP_TOOL_LIST {
            let mut btn = IconButton::new(name, 24.0, 24.0, true);
            btn.y = y;
            y += btn.height;
            if UNIMPLEMENTED_TOOLS.contains(&name) {
                btn.set_disabled(true, 0.4);
            }
            self.tools_buttons.insert(name.to_string(), btn);
        }
        self.shape_ui.x = 200.0;
        self.shape_ui.y = self.h as f64 - self.shape_ui.height - 40.0;
    }

    /// 对应 `setHScroll(param1)`。
    pub fn set_h_scroll(&mut self, value: f64) {
        self.visible_area_x = -value * self.max_scroll_h();
    }

    /// 对应 `setVScroll(param1)`。
    pub fn set_v_scroll(&mut self, value: f64) {
        self.visible_area_y = -value * self.max_scroll_v();
    }

    pub fn max_scroll_h(&self) -> f64 {
        (CANVAS_WIDTH - self.visible_mask_width).max(0.0)
    }

    pub fn max_scroll_v(&self) -> f64 {
        (CANVAS_HEIGHT - self.visible_mask_height).max(0.0)
    }

    /// 对应 `selectHandler`：根据当前选择刷新 ShapePropertyUI 与按钮禁用态。
    pub fn select_handler(&mut self) {
        self.shape_ui.toggle_fill_ui(true);
        let mut shape_el: Option<SvgElement> = None;
        let mut is_text = false;
        let mut has_selection = false;
        let mut len = 0usize;
        let mut is_group = false;
        if let Some(ToolInstance::Select(t)) = &self.current_tool {
            if let Some(sel) = &t.target_obj {
                has_selection = true;
                len = sel.selected_objects.len();
                is_group = sel.is_group();
                if sel.is_shape() {
                    shape_el = Some(sel.selected_objects[0].element().clone());
                } else if sel.is_text_field() {
                    is_text = true;
                }
            }
        }
        if let Some(el) = &shape_el {
            self.update_shape_ui_element(el);
        }
        if is_text {
            self.shape_ui.toggle_fill_ui(false);
        }
        self.set_button_disabled("group", !has_selection || len < 2);
        self.set_button_disabled("ungroup", !has_selection || !is_group);
        self.set_button_disabled("front", !has_selection);
        self.set_button_disabled("back", !has_selection);
    }

    fn set_button_disabled(&mut self, name: &str, disabled: bool) {
        if let Some(btn) = self.tools_buttons.get_mut(name) {
            btn.set_disabled(disabled, 0.4);
        }
    }

    /// 对应 `workAreaMouseHandler`：返回当前应设置的鼠标光标名。
    pub fn work_area_mouse_handler(&self, over: bool) -> String {
        if over && self.current_cursor != "auto" {
            self.current_cursor.clone()
        } else {
            "auto".to_string()
        }
    }

    /// 对应 `setCurrentCursor`；Linux 下未注册光标直接 return（保留原版怪癖）。
    pub fn set_current_cursor(
        &mut self,
        name: Option<&str>,
        bitmap_name: Option<&str>,
        hotspot: Option<Point>,
    ) -> bool {
        let key = match name {
            Some(n) => format!("paint_{}", n),
            None => "auto".to_string(),
        };
        if key == self.current_cursor {
            return false;
        }
        if key != "auto" && !self.cursors.contains_key(&key) {
            if Self::is_linux() {
                return false;
            }
            // 原版用 Resources.createBmp(bitmapName) 与 Mouse.registerCursor
            let _ = (bitmap_name, hotspot);
            self.cursors.insert(key.clone(), true);
        }
        self.current_cursor = key;
        self.cursor_set_events += 1;
        true
    }

    /// 对应 `isLinux()`：读取 `Capabilities.os`。
    pub fn is_linux() -> bool {
        cfg!(target_os = "linux")
    }

    /// 对应 `setWidthHeight`：计算工作区/遮罩/滚动条布局。背景网格与遮罩
    /// 只有 `is_bg_drawn`/几何数据，不做实际绘制。
    pub fn set_width_height(&mut self, width: i32, height: i32) {
        self.w = width;
        self.h = height;
        let loc3 = WORK_MARGIN; // 25
        let select_right = self
            .tools_buttons
            .get("select")
            .map(|b| b.x + b.width)
            .unwrap_or(0.0);
        let loc4 = select_right.floor() + 5.0;
        let p2 = height as f64 - (self.shape_ui.height + 12.0);
        let p1 = width as f64 - loc4;
        let loc5 = ((p1 - CANVAS_WIDTH) * 0.5).floor().max(0.0);
        let loc6 = ((p2 - CANVAS_HEIGHT) * 0.5).floor().max(0.0);
        self.work_area_x = loc5 + loc4;
        self.work_area_y = loc6;
        if !self.is_bg_drawn {
            // visibleCanvas.graphics: beginBitmapFill(canvasGrid) + drawRect(0,0,480,360)
            self.is_bg_drawn = true;
        }
        // svgEditorMask fill 15790080 rect(0,0,w,h)
        self.shape_ui.x = 35.0;
        self.shape_ui.y = self.h as f64 - self.shape_ui.height;
        self.ui_panel_rect = Some(Rectangle::new(
            30.0,
            self.shape_ui.y - 7.0,
            self.w as f64 - 31.0,
            self.shape_ui.height + 6.0,
        ));
        self.work_area_x = loc5 + loc4;
        self.work_area_y = loc6;
        let loc8 = CANVAS_WIDTH.min(p1);
        let loc9 = CANVAS_HEIGHT.min(p2);
        self.visible_mask_width = loc8;
        self.visible_mask_height = loc9;
        let loc10 = 2.0f64;
        if CANVAS_WIDTH > self.visible_mask_width {
            let hh = self.h_scrollbar.h;
            self.h_scrollbar
                .set_width_height(self.visible_mask_width - 14.0, hh);
            self.h_scrollbar.x = loc10;
            self.h_scrollbar.y = self.visible_mask_height - self.h_scrollbar.h - loc10;
            self.h_scrollbar_visible = true;
        } else {
            self.h_scrollbar_visible = false;
        }
        if CANVAS_HEIGHT > self.visible_mask_height {
            let vw = self.v_scrollbar.w;
            self.v_scrollbar
                .set_width_height(vw, self.visible_mask_height - 2.0 * loc10);
            self.v_scrollbar.x = self.visible_mask_width - self.v_scrollbar.w - loc10;
            self.v_scrollbar.y = loc10;
            self.v_scrollbar_visible = true;
        } else {
            self.v_scrollbar_visible = false;
        }
        self.visible_area_x = 0.0;
        self.visible_area_y = 0.0;
        self.update_scrollbars();
        let _ = loc3;
    }

    /// 对应 `updateScrollbars()`。
    pub fn update_scrollbars(&mut self) {
        let h_pos = -self.visible_area_x / self.max_scroll_h();
        let h_size = self.visible_mask_width / CANVAS_WIDTH;
        self.h_scrollbar.update(h_pos, h_size);
        let v_pos = -self.visible_area_y / self.max_scroll_v();
        let v_size = self.visible_mask_height / CANVAS_HEIGHT;
        self.v_scrollbar.update(v_pos, v_size);
    }

    /// 对应 `stageKeyDownHandler`：Esc(27) 切回选择工具。
    pub fn stage_key_down_handler(&mut self, key_code: u32) -> bool {
        if key_code == 27 {
            self.set_tool_mode("select");
            true
        } else {
            false
        }
    }

    pub fn get_content_layer(&self) -> &RenderedSprite {
        &self.content_layer
    }

    pub fn get_content_layer_mut(&mut self) -> &mut RenderedSprite {
        &mut self.content_layer
    }

    /// 对应 `openCamera`/`showPanel`：无摄像头与面板 Sprite，记录请求面板名。
    pub fn open_camera(&mut self) -> Option<(f64, f64)> {
        // 原版创建 WebCamPane(savePhoto) 并居中显示；无面板宽高时记 (w/2,h/2)
        Some((self.w as f64 / 2.0, self.h as f64 / 2.0))
    }

    /// 对应 `showPanel(sprite)` 的居中坐标计算（面板尺寸由参数给出）。
    pub fn panel_position(&self, panel_width: f64, panel_height: f64) -> (f64, f64) {
        (
            (self.w as f64 - panel_width) / 2.0,
            (self.h as f64 - panel_height) / 2.0,
        )
    }

    /// 对应 `fromHex("#RRGGBB")`；空串返回 0。
    pub fn from_hex(param: &str) -> u32 {
        if param.is_empty() {
            return 0;
        }
        // 原版 `uint("0x" + param1.substr(1))`
        let digits = if param.starts_with('#') {
            &param[1..]
        } else {
            param
        };
        u32::from_str_radix(digits, 16).unwrap_or(0)
    }

    /// 对应 `updateShapeUI(ISVGEditable)`：仅 SVGShape 更新面板。
    pub fn update_shape_ui(&mut self, editable: &mut dyn SvgEditable) {
        if !editable.is_shape() {
            return;
        }
        let el = editable.get_element();
        self.update_shape_ui_element(&el);
    }

    pub fn update_shape_ui_element(&mut self, el: &SvgElement) {
        if el.tag != "path"
            && el.tag != "rect"
            && el.tag != "ellipse"
            && el.tag != "circle"
            && el.tag != "polygon"
            && el.tag != "polyline"
        {
            // 原版 `if (param1 is SVGShape)`；SVGShape 包装的标签不限于 path，
            // 但 selectHandler 只在该对象被判定为 shape 时调用。
        }
        let mut props = ShapeProperties::default();
        let stroke = el.get_string("stroke", "");
        if stroke == "none" {
            props.stroke_alpha = 0.0;
        } else {
            props.stroke_color = Self::from_hex(&stroke);
            let sw = el.get_string("stroke-width", "");
            props.stroke_width = sw.parse::<f64>().unwrap_or(f64::NAN);
        }
        let fill = el.get_string("fill", "");
        if fill == "none" {
            props.fill_alpha = 0.0;
        } else {
            props.fill_color = Self::from_hex(&fill);
        }
        self.shape_ui.update_ui(&props);
    }

    /// 对应 `onColorChange`：把面板当前设置应用到当前选择或编辑对象并保存。
    pub fn on_color_change(&mut self) -> Option<Vec<u8>> {
        let props = self.shape_ui.settings();
        if self.tool_mode == "select" {
            if let Some(ToolInstance::Select(t)) = &mut self.current_tool {
                if let Some(sel) = &mut t.target_obj {
                    sel.set_shape_properties(&props);
                }
            }
        } else if self.tool_mode == "edit" {
            if let Some(tool) = &mut self.current_tool {
                match tool {
                    ToolInstance::PathEdit(t) => {
                        if let Some(shape) = &mut t.object {
                            shape.element.apply_shape_props(&props, false);
                            shape.redraw();
                        }
                    }
                    ToolInstance::Text(t) => {
                        if let Some(tf) = &mut t.object {
                            tf.element.apply_shape_props(&props, false);
                            tf.redraw();
                        }
                    }
                    ToolInstance::EyeDropper(t) => {
                        if let Some(obj) = &mut t.base.object {
                            obj.element_mut().apply_shape_props(&props, false);
                            obj.redraw();
                        }
                    }
                    ToolInstance::PaintBucket(t) => {
                        if let Some(obj) = &mut t.highlighted_obj {
                            obj.element_mut().apply_shape_props(&props, false);
                            obj.redraw();
                        }
                    }
                    _ => {}
                }
            }
        }
        self.save_svg()
    }

    /// 消费 `ShapePropertyUI` 的 CHANGE 事件（宿主鼠标操作后调用）。
    pub fn process_shape_ui_changes(&mut self) -> Option<Vec<u8>> {
        let changes = self.shape_ui.take_changes();
        if changes.is_empty() {
            None
        } else {
            self.on_color_change()
        }
    }

    fn path_edit_selection(pe: &mut PathEditTool, sel: &Selection) {
        if sel.selected_objects.len() != 1 {
            return;
        }
        let el = sel.selected_objects[0].element().clone_element();
        let allowed = match &pe.edit_tags {
            Some(tags) => tags.iter().any(|t| t == &el.tag),
            None => true,
        };
        if !allowed {
            return;
        }
        let shape = SVGShape::new(el);
        pe.edit_object(Some(shape));
    }

    fn raise_selection(&mut self) -> bool {
        if let Some(ToolInstance::Select(t)) = &mut self.current_tool {
            if let Some(sel) = &mut t.target_obj {
                sel.raise();
                return true;
            }
        }
        false
    }

    fn lower_selection(&mut self) -> bool {
        if let Some(ToolInstance::Select(t)) = &mut self.current_tool {
            if let Some(sel) = &mut t.target_obj {
                sel.lower();
                return true;
            }
        }
        false
    }

    fn group_selection(&mut self) {
        let mut did = false;
        if let Some(ToolInstance::Select(t)) = &mut self.current_tool {
            if let Some(sel) = t.target_obj.take() {
                // highlightElements(sel, false) 原版立即返回
                let new_sel = sel.group();
                t.select(None, false);
                t.select(Some(new_sel), false);
                did = true;
            }
        }
        if did {
            self.select_handler();
        }
    }

    fn ungroup_selection(&mut self) {
        let mut did = false;
        let mut animate = false;
        if let Some(ToolInstance::Select(t)) = &mut self.current_tool {
            if let Some(sel) = t.target_obj.take() {
                let mut new_sel = sel.ungroup();
                // highlightElements(newSel, true)：原版启动 25 帧辉光动画，
                // 结束时 toggleHighlight(true)；这里直接切换并计数。
                new_sel.toggle_highlight(true);
                t.select(None, false);
                t.select(Some(new_sel), false);
                did = true;
                animate = true;
            }
        }
        if animate {
            self.highlight_animations += 1;
        }
        if did {
            self.select_handler();
        }
    }

    /// 对应 `highlightElements(selection, separating)`。
    pub fn highlight_elements(&mut self, selection: Option<&mut Selection>, separating: bool) {
        if !separating {
            return;
        }
        self.highlight_animations += 1;
        if let Some(sel) = selection {
            sel.toggle_highlight(true);
        }
    }

    /// 对应 `setToolMode(param1)`：工具切换、选择保存/恢复及瞬时工具操作。
    pub fn set_tool_mode(&mut self, mode: &str) {
        if mode == self.tool_mode {
            return;
        }
        let immediate = IMMEDIATE_TOOLS.contains(&mode);
        let loc2 = self.current_tool.is_none() || !immediate;
        let mut saved_sel: Option<Selection> = None;
        let mut old_was_select = false;
        if self.current_tool.is_some() {
            if self.tool_mode == "select" {
                old_was_select = true;
                if loc2 {
                    if let Some(ToolInstance::Select(t)) = &mut self.current_tool {
                        saved_sel = t.target_obj.take();
                    }
                }
            }
            if loc2 {
                // 移除当前工具（相当于 removeChild 触发 shutdown）
                match &mut self.current_tool {
                    Some(ToolInstance::Select(t)) => t.shutdown(),
                    Some(ToolInstance::PathEdit(t)) => {
                        if let Some(shape) = t.object.take() {
                            if let Some(ctx) = &t.path_ctx {
                                let mut s = shape;
                                s.save_curves(ctx);
                            }
                        }
                    }
                    Some(ToolInstance::Text(t)) => t.shutdown(),
                    Some(ToolInstance::Path(t)) => {
                        t.cursor_bm_name = None;
                        t.drawn_pts = None;
                        t.svg_shape = None;
                        t.new_element = None;
                        t.new_object = None;
                    }
                    Some(ToolInstance::EyeDropper(t)) => t.shutdown(),
                    Some(ToolInstance::PaintBucket(t)) => t.shutdown(),
                    Some(ToolInstance::Clone(t)) => t.shutdown(),
                    Some(ToolInstance::Ellipse(_)) | Some(ToolInstance::Rect(_)) => {}
                    None => {}
                }
                self.current_tool = None;
                if let Some(btn) = self.tools_buttons.get_mut(&self.tool_mode) {
                    btn.turn_off();
                }
                if old_was_select {
                    self.select_handler();
                }
            }
        }
        match mode {
            "select" => {
                let mut t = ObjectTransformer::new();
                if let Some(sel) = saved_sel.take() {
                    t.select(Some(sel), false);
                }
                self.current_tool = Some(ToolInstance::Select(t));
            }
            "pathedit" => {
                self.current_tool = Some(ToolInstance::PathEdit(PathEditTool::new()));
            }
            "ellipse" => {
                self.current_tool = Some(ToolInstance::Ellipse(EllipseTool::new()));
            }
            "rect" => {
                self.current_tool = Some(ToolInstance::Rect(RectangleTool::new()));
            }
            "text" => {
                self.current_tool = Some(ToolInstance::Text(TextTool::new()));
            }
            "path" => {
                self.current_tool = Some(ToolInstance::Path(PathTool::new()));
            }
            "clone" => {
                self.current_tool = Some(ToolInstance::Clone(CloneTool::new(None)));
            }
            "eyedropper" => {
                self.current_tool = Some(ToolInstance::EyeDropper(EyeDropperTool::new()));
            }
            "paintbucket" => {
                self.current_tool = Some(ToolInstance::PaintBucket(PaintBucketTool::new()));
            }
            "front" => {
                if self.raise_selection() {
                    let _ = self.save_svg();
                }
            }
            "back" => {
                if self.lower_selection() {
                    let _ = self.save_svg();
                }
            }
            "group" => {
                self.group_selection();
            }
            "ungroup" => {
                self.ungroup_selection();
            }
            _ => {}
        }
        if loc2 {
            if self.current_tool.is_some() {
                if let Some(btn) = self.tools_buttons.get_mut(mode) {
                    btn.turn_on();
                }
            }
            let is_edit = self
                .current_tool
                .as_ref()
                .map(|t| t.is_edit_tool())
                .unwrap_or(false);
            self.visible_area_mouse_enabled = is_edit;
            self.visible_area_mouse_children = is_edit;
            self.tool_mode = mode.to_string();
            if let Some(sel) = saved_sel.take() {
                if let Some(ToolInstance::PathEdit(pe)) = &mut self.current_tool {
                    Self::path_edit_selection(pe, &sel);
                }
            }
            self.tool_change_listeners = if self.current_tool.is_some() { 1 } else { 0 };
            let has_target = self
                .current_tool
                .as_ref()
                .and_then(|t| t.as_select())
                .and_then(|t| t.target_obj.as_ref())
                .is_some();
            if has_target {
                self.select_handler();
            }
        }
        self.shape_ui
            .toggle_fill_ui(mode != "path" && mode != "text");
        if mode == "ellipse" || mode == "rect" || mode == "paintbucket" {
            self.shape_ui.set_mode(TM_FILL);
            if mode == "paintbucket" {
                self.shape_ui.select_last_opaque_fill();
            }
        }
        if !immediate && self.tools_buttons.contains_key(mode) {
            self.set_button_disabled(mode, false);
        }
    }

    /// 对应 `selectTool(iconButton)`：相当于宿主点击工具按钮（`lastEvent` 不处理）。
    pub fn select_tool(&mut self, name: Option<&str>) {
        let mode = name.unwrap_or("select");
        self.set_tool_mode(mode);
    }

    /// 对应 `endCurrentTool(editable)`：切回选择工具并选中给定对象后保存。
    pub fn end_current_tool(&mut self, param1: Option<Box<dyn SvgEditable>>) {
        self.set_tool_mode("select");
        if let Some(obj) = param1 {
            if let Some(ToolInstance::Select(t)) = &mut self.current_tool {
                t.select(Some(Selection::new(vec![obj])), false);
            }
            self.select_handler();
        }
        let _ = self.save_svg();
    }

    /// 对应 `setShapeProperties(element, skipStroke)`。
    pub fn set_shape_properties(
        &mut self,
        element: &mut SvgElement,
        skip_stroke: bool,
    ) -> Option<Vec<u8>> {
        let props = self.shape_ui.settings();
        element.apply_shape_props(&props, skip_stroke);
        self.save_svg()
    }

    /// 对应 `editCostume(costume, forStage)`：位图路径插入位图；SVG 路径解析根
    /// 并渲染到内容层（原版 `SVGImporter.loadAllImages` 的异步回调在此同步完成）。
    pub fn edit_costume(&mut self, costume: &ScratchCostume, for_stage: bool) {
        self.is_scene = for_stage;
        self.reset_and_clear_content();
        self.target_costume = Some(costume.clone());
        if costume.is_bitmap() {
            let bmp = costume
                .base_layer_bitmap
                .clone()
                .or_else(|| costume.bitmap.clone());
            if let Some(b) = bmp {
                self.insert_bitmap(&b, &costume.costume_name, !self.is_scene);
            }
        } else {
            let root = if let Some(r) = &costume.svg_root {
                Some(r.deep_clone())
            } else if let Some(data) = &costume.base_layer_data {
                let mut tmp = ScratchCostume::empty(&costume.costume_name);
                tmp.set_svg_data(data, false);
                tmp.svg_root
            } else {
                None
            };
            if let Some(root) = root {
                let mut sprite = RenderedSprite::new();
                self.renderer.render_to_sprite(&mut sprite, &root);
                self.content_layer = sprite;
                if !self.is_scene {
                    let dx = CANVAS_WIDTH / 2.0 - costume.rotation_center_x;
                    let dy = CANVAS_HEIGHT / 2.0 - costume.rotation_center_y;
                    self.translate_contents(dx, dy);
                }
            }
        }
    }

    /// 对应 `resetAndClearContent()`。
    pub fn reset_and_clear_content(&mut self) {
        self.set_tool_mode("path");
        self.content_layer.children.clear();
    }

    /// 对应 `insertBitmap(bitmap, costumeName, centerIt)`。
    pub fn insert_bitmap(&mut self, bitmap: &BitmapData, name: &str, center_it: bool) {
        let mut elem = SvgElement::new("image", name);
        // 原版对非透明位图会 copyPixels 成透明新位图，结果像素等价，这里直接克隆
        elem.bitmap = Some(bitmap.clone());
        elem.set_attribute("x", 0.0);
        elem.set_attribute("y", 0.0);
        elem.set_attribute("width", bitmap.width as f64);
        elem.set_attribute("height", bitmap.height as f64);
        if center_it {
            let x = ((CANVAS_WIDTH - bitmap.width as f64) / 2.0).max(0.0);
            let y = ((CANVAS_HEIGHT - bitmap.height as f64) / 2.0).max(0.0);
            let mut m = Matrix::identity();
            m.translate(x, y);
            elem.transform = Some(m);
        }
        let mut obj = SVGBitmap::new(elem.clone());
        if let Some(m) = elem.transform {
            obj.transform = m;
        }
        obj.redraw();
        self.content_layer.add_child(Box::new(obj));
    }

    /// 对应 `addBitmap(bitmap, x, y)`（experimentPaintBucket 使用）。
    pub fn add_bitmap(&mut self, bitmap: &BitmapData, x: f64, y: f64) {
        let mut elem = SvgElement::new("image", "");
        elem.bitmap = Some(bitmap.clone());
        elem.set_attribute("width", bitmap.width as f64);
        elem.set_attribute("height", bitmap.height as f64);
        let mut obj = SVGBitmap::new(elem);
        obj.redraw();
        let mut m = Matrix::identity();
        m.translate(x, y);
        obj.transform = m;
        self.content_layer.add_child(Box::new(obj));
    }

    /// 内容层包围盒（等价 `contentLayer.getBounds(contentLayer)`）。
    pub fn content_bounds(&self) -> Rectangle {
        let mut acc: Option<Rectangle> = None;
        for child in &self.content_layer.children {
            let r = child.bounds_in_parent();
            acc = Some(match acc {
                None => r,
                Some(a) => a.union(&r),
            });
        }
        acc.unwrap_or_else(|| Rectangle::new(0.0, 0.0, 0.0, 0.0))
    }

    /// 对应 `translateContents(dx, dy)`。
    pub fn translate_contents(&mut self, dx: f64, dy: f64) {
        for child in &mut self.content_layer.children {
            let mut m = child.matrix();
            if !m.equals(&Matrix::identity()) || true {
                m.translate(dx, dy);
                child.set_matrix(m);
            }
        }
    }

    /// 对应 `saveSVG()`：序列化内容层为 SVG、写回 `target_costume` 并更新旋转中心。
    /// 返回生成的 SVG 字节（无目标造型时返回 None）。
    pub fn save_svg(&mut self) -> Option<Vec<u8>> {
        let mod_count = {
            let mut k = 0u32;
            self.target_costume.as_ref()?;
            k += 0;
            k
        };
        let _ = mod_count;
        let bounds = self.content_bounds();
        if !self.is_scene {
            self.translate_contents(-bounds.x, -bounds.y);
        }
        let costume_name = self
            .target_costume
            .as_ref()
            .map(|c| c.costume_name.clone())
            .unwrap_or_default();
        let mut root = SvgElement::new("svg", costume_name);
        for child in &mut self.content_layer.children {
            root.sub_elements.push(child.get_element());
        }
        let mut exporter = SVGExport::new(&root);
        let data = exporter.svg_data();
        if !self.is_scene {
            self.translate_contents(bounds.x, bounds.y);
        }
        if let Some(costume) = &mut self.target_costume {
            costume.set_svg_data(&data, false);
            costume.rotation_center_x = 240.0 - bounds.x;
            costume.rotation_center_y = 180.0 - bounds.y;
        }
        if !self.is_scene {
            self.app_update_costume_requested = true;
        }
        self.last_saved_svg = Some(data.clone());
        self.save_count += 1;
        Some(data)
    }

    /// 对应 `useExperimentPaintBucket()`：记录事件监听已注册。
    pub fn use_experiment_paint_bucket(&mut self) {
        self.use_experiment_paint_bucket = true;
    }

    /// 对应 `visibleAreaMouseDown`：当前工具为油漆桶时执行实验泛洪并拦截事件。
    pub fn visible_area_mouse_down(&mut self, stage_x: f64, stage_y: f64) -> bool {
        if matches!(self.current_tool, Some(ToolInstance::PaintBucket(_))) {
            self.experiment_paint_bucket(stage_x, stage_y);
            true
        } else {
            false
        }
    }

    /// 对应 `experimentPaintBucket(event)`。
    ///
    /// 原版调用 `BitmapData.draw(contentLayer)` 光栅化并用 `threshold`/`floodFill`；
    /// 本 crate 无 `BitmapData.draw`，这里对固定 480×360 透明底做近似：忽略内容层
    /// 既有像素，直接把整幅透明区域填充为当前填充色。点击点在可见区外时返回 false。
    pub fn experiment_paint_bucket(&mut self, stage_x: f64, stage_y: f64) -> bool {
        let local_x = stage_x - self.work_area_x - self.visible_area_x;
        let local_y = stage_y - self.work_area_y - self.visible_area_y;
        if local_x < 0.0
            || local_y < 0.0
            || local_x >= CANVAS_WIDTH
            || local_y >= CANVAS_HEIGHT
        {
            return false;
        }
        let fill_argb = 0xFF00_0000 | (self.shape_ui.settings().fill_color & 0x00FF_FFFF);
        let mut bmp = BitmapData::new(CANVAS_WIDTH as u32, CANVAS_HEIGHT as u32);
        for p in &mut bmp.pixels {
            *p = fill_argb;
        }
        self.add_bitmap(&bmp, 0.0, 0.0);
        let _ = self.save_svg();
        true
    }

    pub fn current_tool_name(&self) -> Option<&'static str> {
        self.current_tool.as_ref().map(|t| t.name())
    }

    pub fn current_selection(&self) -> Option<&Selection> {
        self.current_tool
            .as_ref()
            .and_then(|t| t.as_select())
            .and_then(|t| t.target_obj.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::ScratchCostume;
    use crate::svgeditor::objs::SVGShape;
    use crate::svgutils::SvgElement;

    fn path_shape(id: &str, fill: &str, stroke: &str, sw: &str) -> SVGShape {
        let mut el = SvgElement::new("path", id);
        el.set_attribute("d", "M0 0 L10 0 L10 10 L0 10 Z");
        el.set_attribute("fill", fill);
        el.set_attribute("stroke", stroke);
        if !sw.is_empty() {
            el.set_attribute("stroke-width", sw);
        }
        let mut s = SVGShape::new(el);
        s.redraw();
        s
    }

    #[test]
    fn constructor_tools_and_button_layout_quirks() {
        let ed = SVGEdit::new();
        assert_eq!(ed.tool_mode, "path");
        assert_eq!(ed.current_tool_name(), Some("path"));
        assert!(ed
            .tools_buttons
            .get("path")
            .unwrap()
            .is_on());
        assert_eq!(ed.tools_buttons.len(), 17);
        // 布局循环：初始 y=27；group 不累加高度 -> group 与 ungroup 同 y
        assert_eq!(ed.tools_buttons["select"].y, 27.0);
        assert_eq!(ed.tools_buttons["group"].y, ed.tools_buttons["ungroup"].y);
        // Path 工具下 toggleFillUI(false) 会把面板切到描边模式
        assert_eq!(ed.shape_ui.tool_mode, crate::svgeditor::shape_property_ui::TM_STROKE);
        // 未实现的位图工具禁用
        for n in UNIMPLEMENTED_TOOLS {
            assert!(ed.tools_buttons[n].is_disabled(), "{} should be disabled", n);
        }
        assert!(ed.tools_buttons["select"].is_radio_button);
        assert!(ed.tools_buttons["group"].is_momentary);
        // 初始 ShapeProperties fill=255 stroke=0 width=4
        let p = ed.shape_ui.settings();
        assert_eq!(p.fill_color, 255);
        assert_eq!(p.stroke_color, 0);
        assert_eq!(p.stroke_width, 4.0);
    }

    #[test]
    fn switching_tools_and_selection_preserved() {
        let mut ed = SVGEdit::new();
        // 构造一个选择交给 select 工具
        ed.set_tool_mode("select");
        assert_eq!(ed.tool_mode, "select");
        assert_eq!(ed.current_tool_name(), Some("select"));
        assert!(ed.tools_buttons["select"].is_on());
        assert!(!ed.tools_buttons["path"].is_on());
        assert!(ed.visible_area_mouse_enabled == false);

        let shape = path_shape("p1", "#FF0000", "#FFFFFF", "5");
        let el = shape.element.clone();
        ed.end_current_tool(Some(Box::new(shape)));
        assert_eq!(ed.tool_mode, "select");
        assert!(ed.current_selection().is_some());
        // end_current_tool 触发 selectHandler -> 从 shape 元素读取样式
        let p = ed.shape_ui.settings();
        assert_eq!(p.fill_color, 0xFF0000);
        assert_eq!(p.stroke_color, 0xFFFFFF);
        assert!((p.stroke_width - 5.0).abs() < 1e-6);
        // 单对象：group 禁用、ungroup 禁用、front/back 可用
        assert!(ed.tools_buttons["group"].is_disabled());
        assert!(ed.tools_buttons["ungroup"].is_disabled());
        assert!(!ed.tools_buttons["front"].is_disabled());
        assert!(!ed.tools_buttons["back"].is_disabled());

        // 切换到 pathedit：保留的选择传入 PathEditTool 并转换/编辑对象
        ed.set_tool_mode("pathedit");
        assert_eq!(ed.tool_mode, "pathedit");
        assert_eq!(ed.current_tool_name(), Some("pathedit"));
        if let Some(ToolInstance::PathEdit(pe)) = &ed.current_tool {
            assert!(pe.object.is_some());
            assert_eq!(pe.object.as_ref().unwrap().element.id, el.id);
        }
        assert!(ed.visible_area_mouse_enabled);
        // 切换到 rect：面板切到 FILL 模式
        ed.set_tool_mode("rect");
        assert_eq!(ed.tool_mode, "rect");
        assert_eq!(ed.shape_ui.tool_mode, crate::svgeditor::shape_property_ui::TM_FILL);
        // 切换到 text：面板切回 STROKE
        ed.set_tool_mode("text");
        assert_eq!(ed.shape_ui.tool_mode, crate::svgeditor::shape_property_ui::TM_STROKE);
        // 同模式再次切换是 no-op
        let before = ed.tools_buttons["text"].is_on();
        ed.set_tool_mode("text");
        assert_eq!(ed.tools_buttons["text"].is_on(), before);
    }

    #[test]
    fn immediate_front_back_group_ungroup_do_not_change_mode() {
        let mut ed = SVGEdit::new();
        ed.set_tool_mode("select");
        let a = path_shape("a", "#000000", "none", "");
        let b = path_shape("b", "#000000", "none", "");
        if let Some(ToolInstance::Select(t)) = &mut ed.current_tool {
            t.select(
                Some(Selection::new(vec![
                    Box::new(a.clone()),
                    Box::new(b.clone()),
                ])),
                false,
            );
        }
        ed.select_handler();
        assert!(!ed.tools_buttons["group"].is_disabled());
        assert!(ed.tools_buttons["ungroup"].is_disabled());

        // front / back 为瞬时工具：不改变 tool_mode 与 current_tool 类型
        ed.set_tool_mode("front");
        assert_eq!(ed.tool_mode, "select");
        assert_eq!(ed.current_tool_name(), Some("select"));
        if let Some(sel) = ed.current_selection() {
            assert_eq!(
                sel.last_z_order,
                Some(crate::svgeditor::SelectionZOrder::Raise)
            );
        }
        ed.set_tool_mode("back");
        assert_eq!(
            ed.current_selection().unwrap().last_z_order,
            Some(crate::svgeditor::SelectionZOrder::Lower)
        );
        assert_eq!(ed.tool_mode, "select");

        // group：仍保持 select 模式，选择变为单个 SVGGroup
        ed.set_tool_mode("group");
        assert_eq!(ed.tool_mode, "select");
        let sel = ed.current_selection().unwrap();
        assert!(sel.is_group());
        assert_eq!(sel.selected_objects.len(), 1);
        assert!(ed.tools_buttons["group"].is_disabled());
        assert!(!ed.tools_buttons["ungroup"].is_disabled());

        // ungroup：拆回 2 个对象，触发一次 highlight 动画
        ed.set_tool_mode("ungroup");
        assert_eq!(ed.tool_mode, "select");
        let sel = ed.current_selection().unwrap();
        assert!(!sel.is_group());
        assert_eq!(sel.selected_objects.len(), 2);
        assert_eq!(ed.highlight_animations, 1);
        assert!(ed.tools_buttons["ungroup"].is_disabled());
        assert!(!ed.tools_buttons["group"].is_disabled());
    }

    #[test]
    fn layout_visible_mask_scrollbars_and_cursor_escape() {
        let mut ed = SVGEdit::new();
        ed.set_width_height(400, 500);
        let h_ui = ed.shape_ui.height;
        // loc4 = floor(select.x+width)+5 = 29
        let loc4: f64 = 29.0;
        let p1: f64 = 400.0 - loc4;
        let p2: f64 = 500.0 - (h_ui + 12.0);
        let loc5: f64 = ((p1 - 480.0) / 2.0).floor().max(0.0);
        let loc6: f64 = ((p2 - 360.0) / 2.0).floor().max(0.0);
        assert!((ed.work_area_x - (loc5 + loc4)).abs() < 1e-9);
        assert!((ed.work_area_y - loc6).abs() < 1e-9);
        assert_eq!(ed.shape_ui.x, 35.0);
        assert!((ed.shape_ui.y - (500.0 - h_ui)).abs() < 1e-9);
        assert_eq!(ed.visible_mask_width, 371.0);
        assert!(ed.is_bg_drawn);
        // 宽度 371 < 480 -> 水平滚动条可见；高度 = min(360, p2)
        assert!(ed.h_scrollbar_visible);
        assert!(!ed.v_scrollbar_visible);
        assert!((ed.h_scrollbar.x - 2.0).abs() < 1e-9);
        assert!((ed.h_scrollbar.w - (371.0 - 14.0)).abs() < 1e-9);
        assert!((ed.max_scroll_h() - (480.0 - 371.0)).abs() < 1e-9);
        ed.set_h_scroll(0.5);
        assert!((ed.visible_area_x + 0.5 * 109.0).abs() < 1e-9);
        ed.set_v_scroll(0.25);
        assert!((ed.visible_area_y - 0.0).abs() < 1e-9);

        // 大窗口：无滚动条；updateScrollbars 产生 NaN 位置（0/0 原版行为）
        ed.set_width_height(800, 700);
        assert!(!ed.h_scrollbar_visible);
        assert!(!ed.v_scrollbar_visible);
        assert_eq!(ed.visible_mask_width, 480.0);
        assert_eq!(ed.visible_mask_height, 360.0);
        assert!(ed.h_scrollbar.scroll_value().is_nan());

        // 光标：注册/重复/自动；Esc 回到选择工具
        assert!(ed.set_current_cursor(Some("pencilCursor"), Some("pencilCursor"), Some(Point::new(0.0, 16.0))));
        assert_eq!(ed.current_cursor, "paint_pencilCursor");
        assert!(!ed.set_current_cursor(Some("pencilCursor"), None, None));
        assert!(ed.cursors.contains_key("paint_pencilCursor"));
        assert!(ed.set_current_cursor(None, None, None));
        assert_eq!(ed.work_area_mouse_handler(false), "auto");
        ed.set_current_cursor(Some("pencilCursor"), None, None);
        assert_eq!(ed.work_area_mouse_handler(true), "paint_pencilCursor");
        assert_eq!(ed.work_area_mouse_handler(false), "auto");
        assert!(ed.stage_key_down_handler(27));
        assert_eq!(ed.tool_mode, "select");
        assert!(!ed.stage_key_down_handler(13));
    }

    #[test]
    fn edit_svg_costume_save_svg_and_restore_translation() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><path d="M0 0 L10 0 L10 10 L0 10 Z" fill="#FF0000" stroke="none"/><path d="M10 0 L20 0 L20 10 L10 10 Z" fill="#00FF00" stroke="none"/></svg>"##;
        let mut costume = ScratchCostume::new_svg("c1", svg.as_bytes(), 10.0, 5.0);
        costume.rotation_center_x = 10.0;
        costume.rotation_center_y = 5.0;
        let mut ed = SVGEdit::new();
        ed.edit_costume(&costume, false);
        assert!(!ed.is_scene);
        assert_eq!(ed.tool_mode, "path");
        assert_eq!(ed.content_layer.num_children(), 2);
        // 非 scene：内容平移 (240-10, 180-5) = (230,175)
        let b = ed.content_bounds();
        assert!((b.x - 230.0).abs() < 1e-9);
        assert!((b.y - 175.0).abs() < 1e-9);
        let data = ed.save_svg().unwrap();
        let text = String::from_utf8(data.clone()).unwrap();
        assert!(text.starts_with("<svg"));
        assert!(text.contains("path"));
        // 保存后内容平移已恢复
        let b2 = ed.content_bounds();
        assert!((b2.x - 230.0).abs() < 1e-9);
        assert!((b2.y - 175.0).abs() < 1e-9);
        let c = ed.target_costume.as_ref().unwrap();
        assert_eq!(c.base_layer_data.as_deref(), Some(data.as_slice()));
        // rotationCenter = 240 - bounds.x(230) = 10; 180 - 175 = 5
        assert!((c.rotation_center_x - 10.0).abs() < 1e-9);
        assert!((c.rotation_center_y - 5.0).abs() < 1e-9);
        assert!(ed.app_update_costume_requested);
        assert_eq!(ed.save_count, 1);

        // scene 模式：不居中、不 translate，保存后旋转中心按 bounds.x/y
        let mut ed2 = SVGEdit::new();
        ed2.edit_costume(&costume, true);
        assert!(ed2.is_scene);
        let b = ed2.content_bounds();
        assert!((b.x - 0.0).abs() < 1e-9);
        let _ = ed2.save_svg().unwrap();
        let c2 = ed2.target_costume.as_ref().unwrap();
        assert!((c2.rotation_center_x - 240.0).abs() < 1e-9);
        assert!((c2.rotation_center_y - 180.0).abs() < 1e-9);
        assert!(!ed2.app_update_costume_requested);
    }

    #[test]
    fn edit_bitmap_costume_insert_bitmap_and_add_bitmap() {
        let bmp = BitmapData::from_pixels(20, 10, vec![0xFFFF0000; 200]);
        let costume = ScratchCostume::new_bitmap("b1", bmp.clone(), 10.0, 5.0);
        let mut ed = SVGEdit::new();
        ed.edit_costume(&costume, false);
        assert_eq!(ed.content_layer.num_children(), 1);
        // insertBitmap 居中：tx=(480-20)/2=230, ty=(360-10)/2=175
        let child = &ed.content_layer.children[0];
        assert_eq!(child.matrix().tx, 230.0);
        assert_eq!(child.matrix().ty, 175.0);
        assert_eq!(child.element().tag, "image");
        // add_bitmap 追加到指定位置
        ed.add_bitmap(&bmp, 5.0, 6.0);
        assert_eq!(ed.content_layer.num_children(), 2);
        let last = ed.content_layer.children.last().unwrap();
        assert_eq!(last.matrix().tx, 5.0);
        assert_eq!(last.matrix().ty, 6.0);
        assert_eq!(last.local_bounds().width, 20.0);
    }

    #[test]
    fn update_shape_ui_color_change_and_experiment_paint_bucket() {
        let mut ed = SVGEdit::new();
        ed.set_tool_mode("select");
        let shape = path_shape("r", "#112233", "none", "");
        let mut el_clone = shape.element.clone();
        ed.update_shape_ui(&mut shape.clone());
        let p = ed.shape_ui.settings();
        assert_eq!(p.fill_color, 0x112233);
        assert_eq!(p.stroke_alpha, 0.0);
        // stroke none 分支不解析 stroke-width，保持默认 1
        assert_eq!(p.stroke_width, 1.0);

        // select 工具下 onColorChange 应用到选择
        if let Some(ToolInstance::Select(t)) = &mut ed.current_tool {
            t.select(Some(Selection::new(vec![Box::new(shape)])), false);
        }
        ed.select_handler();
        let mut props = ed.shape_ui.settings();
        props.fill_color = 0xAA0000;
        props.stroke_color = 0x00AA00;
        props.stroke_alpha = 1.0;
        props.stroke_width = 3.0;
        ed.shape_ui.set_settings(&props);
        // 原版滑块/颜色变更派发 ONCHANGE；这里显式模拟派发后由 onColorChange 应用
        ed.shape_ui.dispatch_change();
        assert!(!ed.shape_ui.take_changes().is_empty());
        let _ = ed.on_color_change();
        if let Some(sel) = ed.current_selection() {
            let e = sel.selected_objects[0].element();
            assert_eq!(e.get_string("fill", ""), "#AA0000");
            assert_eq!(e.get_string("stroke", ""), "#00AA00");
        }
        // setShapeProperties 直接改元素并保存（无 targetCostume 时返回 None）
        let mut elem = SvgElement::new("path", "x");
        elem.set_attribute("fill", "#000000");
        elem.set_attribute("stroke", "#FFFFFF");
        elem.set_attribute("stroke-width", 1.0);
        assert!(ed.set_shape_properties(&mut elem, true).is_none());
        assert_eq!(elem.get_string("fill", ""), "#AA0000");
        assert_eq!(elem.get_string("stroke", ""), "#FFFFFF");

        // 油漆桶实验泛洪：选中油漆桶工具，点击可见区内 -> 增加 480×360 图像
        ed.set_tool_mode("paintbucket");
        ed.use_experiment_paint_bucket();
        assert!(ed.use_experiment_paint_bucket);
        let before = ed.content_layer.num_children();
        // 点可见区外：experimentPaintBucket 直接 return；事件仍被油漆桶拦截
        assert!(!ed.experiment_paint_bucket(-10.0, -10.0));
        assert!(ed.visible_area_mouse_down(-10.0, -10.0));
        assert_eq!(ed.content_layer.num_children(), before);
        assert!(ed.visible_area_mouse_down(10.0, 10.0));
        assert_eq!(ed.content_layer.num_children(), before + 1);
        let child = ed.content_layer.children.last().unwrap();
        assert_eq!(child.element().tag, "image");
        assert_eq!(child.local_bounds().width, 480.0);
        assert_eq!(child.local_bounds().height, 360.0);
        let _ = &mut el_clone;
    }
}
