//! 可视化脚本编辑器（浏览器 `/web/editor.html` 使用）。
//!
//! 在原 Scratch 2.0 移植基础上补齐编辑器闭环：
//! - 按分类生成工具箱/调色板积木（控制台命令表的分类过滤、默认参数、分隔间距；
//!   Data / More Blocks 分类生成变量、列表与过程调用积木）；
//! - 编辑器整体软件绘制（舞台、角色列表、分类选择器、调色板、脚本区）；
//! - 把 [`ScriptsPane`] 的拖放状态机接到画布鼠标事件（工具箱拖入脚本区、
//!   脚本区内移动/拼接、拖出删除），并使用绝对布局坐标修正 AS3 无显示树时的
//!   目标点/命中测试；
//! - 所有变更写回 `ScratchObj.scripts`，可随 `rf_app_save_export` 导出 `.sb2`。
//!
//! 与原版差异：
//! - 没有 Flash TextField/字体度量：标签与输入框用 harmonia 的 7×9 点阵字体
//!   [`crate::font5x7`] 排布，积木高度/宽度为软件绘制近似；
//! - 积木轮廓为软件绘制的简化轮廓（矩形/圆角、C 型子栈、布尔/数字 reporter）；
//! - 菜单参数在调色板里只显示默认值，暂不弹出菜单编辑（双击/输入编辑未接入）；
//! - 调色板右侧的 reporter 复选框（watcher 开关）暂未绘制，但 reporter 可拖出。

use std::rc::Rc;

use crate::blocks::block::{assign_parents, Arg, Block, BlockRef};
use crate::blocks::block_shape::{
    FINAL_LOOP_SHAPE, HAT_SHAPE, IF_ELSE_SHAPE, LOOP_SHAPE,
};
use crate::flash::BitmapData;
use crate::font5x7;
use crate::scratch::obj::ObjRef;
use crate::specs::{self, CommandSpec};
use crate::ui::block_palette::BlockPalette;
use crate::value::Value;
use crate::app::ScratchApp;

pub const EDITOR_W: u32 = 1200;
pub const EDITOR_H: u32 = 720;

pub const TOP_H: f64 = 42.0;
pub const STAGE_X: f64 = 12.0;
pub const STAGE_Y: f64 = 52.0;
pub const STAGE_W: f64 = 480.0;
pub const STAGE_H: f64 = 360.0;

pub const SPRITES_X: f64 = 12.0;
pub const SPRITES_Y: f64 = 424.0;
pub const SPRITES_W: f64 = 480.0;
pub const SPRITES_H: f64 = 284.0;

pub const PALETTE_X: f64 = 504.0;
pub const PALETTE_Y: f64 = 48.0;
pub const PALETTE_W: f64 = 236.0;
pub const PALETTE_H: f64 = 660.0;

pub const SCRIPTS_X: f64 = 748.0;
pub const SCRIPTS_Y: f64 = 48.0;
pub const SCRIPTS_W: f64 = 440.0;
pub const SCRIPTS_H: f64 = 660.0;
pub const SCRIPTS_HEADER_H: f64 = 22.0;
pub const SCRIPTS_CTX_Y: f64 = SCRIPTS_Y + SCRIPTS_HEADER_H;

const BTN_GREEN: (f64, f64, f64, f64) = (170.0, 7.0, 78.0, 26.0);
const BTN_STOP: (f64, f64, f64, f64) = (254.0, 7.0, 60.0, 26.0);

#[derive(Clone)]
pub enum PaletteEntryKind {
    Block(BlockRef),
    Button(String),
}

#[derive(Clone)]
pub struct PaletteEntry {
    pub kind: PaletteEntryKind,
    /// 相对调色板内容区的矩形（积木根节点坐标与这里一致）。
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone)]
struct DragState {
    block: BlockRef,
    from_scripts: bool,
    grab_x: f64,
    grab_y: f64,
}

pub struct EditorState {
    pub entries: Vec<PaletteEntry>,
    pub palette_scroll: f64,
    pub scripts_scroll_x: f64,
    pub scripts_scroll_y: f64,
    pub category: i32,
    drag: Option<DragState>,
    pub status: String,
    pub mouse_stage_down: bool,
    /// 正在拖拽的舞台滑杆 watcher 索引。
    watcher_drag: Option<usize>,
    pub frame: BitmapData,
    pub synced: bool,
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorState {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            palette_scroll: 0.0,
            scripts_scroll_x: 0.0,
            scripts_scroll_y: 0.0,
            category: 1,
            drag: None,
            status: "Ready".to_string(),
            mouse_stage_down: false,
            watcher_drag: None,
            frame: BitmapData::new(EDITOR_W, EDITOR_H),
            synced: false,
        }
    }

    /// 项目安装/新建/加载后调用：进入编辑模式、视图切到当前对象、重建调色板与脚本布局。
    pub fn sync_project(&mut self, app: &mut ScratchApp) {
        if !app.edit_mode {
            app.set_edit_mode(true);
        }
        // 若当前查看的是舞台但项目里存在精灵（例如 new/load 时），保持 app 的选择；
        // 只有没有任何对象时才回退到舞台。
        let viewed = match app.viewed_obj() {
            Some(o) => o,
            None => {
                let obj = app
                    .interp
                    .obj_list
                    .iter()
                    .find(|o| !o.borrow().is_clone && !o.borrow().is_stage)
                    .cloned()
                    .unwrap_or_else(|| app.stage_pane.clone());
                app.select_sprite(obj.clone());
                obj
            }
        };
        app.scripts_part.scripts_pane.view_scripts_for(&viewed);
        layout_scripts(app);
        self.drag = None;
        self.mouse_stage_down = false;
        self.watcher_drag = None;
        self.palette_scroll = 0.0;
        self.scripts_scroll_x = 0.0;
        self.scripts_scroll_y = 0.0;
        let sel_cat = app.scripts_part.selector.selected_category;
        self.category = if sel_cat == 0 { 1 } else { sel_cat };
        self.select_category(app, self.category);
        self.status = format!(
            "Ready · {} · {} blocks",
            app.viewed_object
                .as_ref()
                .map(|o| o.borrow().obj_name.clone())
                .unwrap_or_else(|| "-".to_string()),
            self.entries.len()
        );
        self.synced = true;
    }

    /// 选择分类并重新生成调色板。
    pub fn select_category(&mut self, app: &mut ScratchApp, category: i32) {
        self.category = category;
        app.scripts_part.selector.select(category);
        self.rebuild_palette(app);
        self.palette_scroll = 0.0;
    }

    pub fn drag_active(&self) -> bool {
        self.drag.is_some()
    }

    pub fn selected_obj(&self, app: &ScratchApp) -> ObjRef {
        app.viewed_obj().unwrap_or_else(|| app.stage_pane.clone())
    }

    /// 当前调色板视口起点 y（分类选择器下方）。
    pub fn palette_view_y(&self, app: &ScratchApp) -> f64 {
        PALETTE_Y + 4.0 + app.scripts_part.selector.height + 8.0
    }

    pub fn palette_view_h(&self, app: &ScratchApp) -> f64 {
        (PALETTE_Y + PALETTE_H - 4.0) - self.palette_view_y(app)
    }

    fn palette_content_height(&self) -> f64 {
        let mut m = 0.0f64;
        for e in &self.entries {
            m = m.max(e.y + e.h);
        }
        m + 8.0
    }

    fn scripts_content_extent(app: &ScratchApp) -> (f64, f64) {
        let mut rw = 0.0f64;
        let mut rh = 0.0f64;
        for s in &app.scripts_part.scripts_pane.stacks {
            let b = s.borrow();
            rw = rw.max(b.x + b.width());
            rh = rh.max(b.y + b.height());
        }
        (rw + 30.0, rh + 30.0)
    }

    /// 重建当前分类的调色板积木列表（对应 PaletteBuilder.showBlocksForCategory）。
    pub fn rebuild_palette(&mut self, app: &mut ScratchApp) {
        let obj = self.selected_obj(app);
        let ctx = PaletteContext::from_app(app, &obj);
        let category = self.category;
        let color = if category == 9 {
            specs::runtime_variable_color()
        } else if category == 10 {
            specs::runtime_procedure_color()
        } else {
            specs::block_color(category)
        };
        let mut entries: Vec<PaletteEntry> = Vec::new();
        let mut next_y = 7.0f64;

        if category == 9 {
            // Data 分类：按钮 + 变量/列表 reporter + set/change + 列表积木 + 显示/隐藏监视器
            entries.push(PaletteEntry {
                kind: PaletteEntryKind::Button("Make a Variable".to_string()),
                x: 6.0,
                y: next_y,
                w: 156.0,
                h: 24.0,
            });
            next_y += 32.0;
            let var_color = specs::runtime_variable_color();
            for v in &ctx.vars {
                let b = Block::new_ref(v.clone(), "r", var_color, specs::GET_VAR);
                layout_block_root(&b, Some((6.0, next_y)));
                entries.push(entry_for_block(b, 6.0, next_y));
                next_y += entries.last().unwrap().h + 5.0;
            }
            if !ctx.vars.is_empty() {
                next_y += 10.0;
                let last = ctx.vars.last().cloned().unwrap_or_default();
                let setcs = specs::spec_for_op(specs::SET_VAR).unwrap();
                let b = make_palette_block(&setcs, color, &ctx, |_| {});
                // set %m.var to %s：默认值为最近变量名
                let mut blk = b.borrow_mut();
                if !blk.args.is_empty() {
                    blk.set_arg_value(0, Value::from(last.clone()));
                }
                drop(blk);
                layout_block_root(&b, Some((6.0, next_y)));
                entries.push(entry_for_block(b, 6.0, next_y));
                next_y += entries.last().unwrap().h + 5.0;
                let chgcs = specs::spec_for_op(specs::CHANGE_VAR).unwrap();
                let chg = make_palette_block(&chgcs, color, &ctx, |_| {});
                if !chg.borrow().args.is_empty() {
                    chg.borrow_mut().set_arg_value(0, Value::from(last.clone()));
                }
                layout_block_root(&chg, Some((6.0, next_y)));
                entries.push(entry_for_block(chg, 6.0, next_y));
                next_y += entries.last().unwrap().h + 5.0;
                next_y += 15.0;
            }
            entries.push(PaletteEntry {
                kind: PaletteEntryKind::Button("Make a List".to_string()),
                x: 6.0,
                y: next_y,
                w: 132.0,
                h: 24.0,
            });
            next_y += 32.0;
            let list_color = specs::runtime_list_color();
            for l in &ctx.lists {
                let b = Block::new_ref(l.clone(), "r", list_color, specs::GET_LIST);
                layout_block_root(&b, Some((6.0, next_y)));
                entries.push(entry_for_block(b, 6.0, next_y));
                next_y += entries.last().unwrap().h + 5.0;
            }
            if !ctx.lists.is_empty() {
                next_y += 10.0;
                let last_list = ctx.lists.last().cloned().unwrap_or_default();
                add_commands_for_category(
                    &mut entries,
                    &mut next_y,
                    app,
                    &ctx,
                    specs::LIST_CATEGORY,
                    list_color,
                    Some(&last_list),
                );
                next_y += 15.0;
            }
            if !ctx.vars.is_empty() || !ctx.lists.is_empty() {
                let monitor_default = ctx
                    .vars
                    .last()
                    .cloned()
                    .or_else(|| ctx.lists.last().cloned())
                    .unwrap_or_default();
                for op in ["showVariable:", "hideVariable:"] {
                    if let Some(cs) = specs::spec_for_op(op) {
                        let b = make_palette_block(&cs, color, &ctx, |_| {});
                        if !b.borrow().args.is_empty() {
                            b.borrow_mut()
                                .set_arg_value(0, Value::from(monitor_default.clone()));
                        }
                        layout_block_root(&b, Some((6.0, next_y)));
                        entries.push(entry_for_block(b, 6.0, next_y));
                        next_y += entries.last().unwrap().h + 5.0;
                    }
                }
            }
        } else if category == 10 {
            entries.push(PaletteEntry {
                kind: PaletteEntryKind::Button("Make a Block".to_string()),
                x: 6.0,
                y: next_y,
                w: 132.0,
                h: 24.0,
            });
            next_y += 32.0;
            let proc_color = specs::runtime_procedure_color();
            let defs = { obj.borrow().procedure_definitions() };
            for def in defs {
                let (spec, defaults) = {
                    let d = def.borrow();
                    (d.spec.clone(), d.default_arg_values.clone())
                };
                let b = Block::new_ref(spec, " ", proc_color, specs::CALL);
                {
                    let mut bb = b.borrow_mut();
                    if bb.args.is_empty() {
                        // 过程 spec 未解析出参数时按默认值补齐
                    }
                    for (i, v) in defaults.iter().enumerate() {
                        bb.set_arg_value(i, v.clone());
                    }
                }
                layout_block_root(&b, Some((6.0, next_y)));
                entries.push(entry_for_block(b, 6.0, next_y));
                next_y += entries.last().unwrap().h + 5.0;
            }
        } else {
            let is_stage = obj.borrow().is_stage;
            let category_name = specs::name_for_category(category);
            let mut effective = category;
            if is_stage
                && matches!(category_name, "Control" | "Looks" | "Motion" | "Pen" | "Sensing")
            {
                effective += 100;
            }
            add_commands_for_category(
                &mut entries,
                &mut next_y,
                app,
                &ctx,
                effective,
                color,
                None,
            );
        }

        self.entries = entries;

        // 同步到 ScriptsPart.palette 的 ScrollFrameContents 子矩形列表（模型层可见）。
        let children: Vec<crate::uiwidgets::scroll_frame_contents::FrameChild> = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let name = match &e.kind {
                    PaletteEntryKind::Block(b) => format!("block:{}{}", i, b.borrow().op),
                    PaletteEntryKind::Button(s) => format!("button:{}", s),
                };
                crate::uiwidgets::scroll_frame_contents::FrameChild {
                    name,
                    x: e.x,
                    y: e.y,
                    width: e.w,
                    height: e.h,
                    visible: true,
                }
            })
            .collect();
        let p = &mut app.scripts_part.palette;
        p.contents.children = children;
        p.contents.parent_is_frame = true;
        p.contents.parent_visible_w = PALETTE_W - 8.0;
        p.contents.parent_visible_h = 480.0;
        p.contents.update_size();
    }

    /// 当前调色板条目（供测试/宿主查询）。
    pub fn palette_blocks(&self) -> Vec<(usize, &BlockRef)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match &e.kind {
                PaletteEntryKind::Block(b) => Some((i, b)),
                _ => None,
            })
            .collect()
    }

    /// 查找指定 op 的调色板条目索引。
    pub fn palette_index_for_op(&self, op: &str) -> Option<usize> {
        self.entries.iter().position(|e| match &e.kind {
            PaletteEntryKind::Block(b) => b.borrow().op == op,
            _ => false,
        })
    }

    /// 条目在画布上的矩形 `(x, y, w, h)`（供鼠标命中/测试）。
    pub fn palette_entry_canvas_rect(&self, app: &ScratchApp, idx: usize) -> Option<(f64, f64, f64, f64)> {
        let e = self.entries.get(idx)?;
        Some((
            PALETTE_X + 2.0 + e.x,
            self.palette_view_y(app) - self.palette_scroll + e.y,
            e.w,
            e.h,
        ))
    }

    fn hit_palette_entry(&self, app: &ScratchApp, x: f64, y: f64) -> Option<usize> {
        let vy = self.palette_view_y(app);
        let vh = self.palette_view_h(app);
        if x < PALETTE_X + 2.0 || x > PALETTE_X + PALETTE_W - 2.0 || y < vy || y > vy + vh
        {
            return None;
        }
        let mx = x - (PALETTE_X + 2.0);
        let my = y - vy + self.palette_scroll;
        self.entries.iter().position(|e| {
            mx >= e.x && mx <= e.x + e.w && my >= e.y && my <= e.y + e.h
        })
    }

    fn mouse_to_scripts(&self, x: f64, y: f64) -> (f64, f64) {
        (
            x - SCRIPTS_X + self.scripts_scroll_x,
            y - SCRIPTS_CTX_Y + self.scripts_scroll_y,
        )
    }

    fn point_in_scripts_content(x: f64, y: f64) -> bool {
        x >= SCRIPTS_X
            && x <= SCRIPTS_X + SCRIPTS_W
            && y >= SCRIPTS_CTX_Y
            && y <= SCRIPTS_Y + SCRIPTS_H
    }

    fn hit_scripts_block(&self, app: &ScratchApp, x: f64, y: f64) -> Option<(usize, BlockRef)> {
        let (lx, ly) = self.mouse_to_scripts(x, y);
        let stacks = app.scripts_part.scripts_pane.stacks.clone();
        for (idx, stack) in stacks.iter().enumerate() {
            if hit_test_block_tree(stack, lx, ly) {
                return Some((idx, stack.clone()));
            }
        }
        None
    }

    /// 鼠标按下（画布坐标）。返回 1 表示需要启动/继续运行时循环（绿旗或舞台点击）。
    pub fn mouse_down(&mut self, app: &mut ScratchApp, x: f64, y: f64) -> i32 {
        // 顶栏按钮
        if rect_contains(BTN_GREEN, x, y) {
            app.stage_part.hide_play_button();
            app.start_green_flags();
            app.stage_part.thread_started();
            self.status = "Green flag".to_string();
            return 1;
        }
        if rect_contains(BTN_STOP, x, y) {
            app.stop_all();
            self.mouse_stage_down = false;
            self.watcher_drag = None;
            app.interp.mouse_down = false;
            self.status = "Stopped".to_string();
            return 0;
        }
        // 舞台
        if x >= STAGE_X && x <= STAGE_X + STAGE_W && y >= STAGE_Y && y <= STAGE_Y + STAGE_H
        {
            let sx = x - STAGE_X;
            let sy = y - STAGE_Y;
            app.set_stage_mouse_position(sx, sy);
            // Watcher 位于舞台覆盖层，优先于精灵。
            if let Some(idx) = app.interp.watcher_hit_test(sx, sy) {
                app.interp.mouse_down = false;
                self.mouse_stage_down = false;
                if app.interp.watcher_drag_begin(idx, sy) {
                    self.watcher_drag = Some(idx);
                }
                return 0;
            }
            app.interp.mouse_down = true;
            self.mouse_stage_down = true;
            let hit = app
                .interp
                .obj_list
                .iter()
                .rev()
                .find(|o| {
                    let ob = o.borrow();
                    ob.visible && crate::render::sprite_pixel_at(&ob, sx, sy).is_some()
                })
                .cloned();
            if let Some(h) = hit {
                app.interp.start_clicked_hats(&h);
                return 1;
            }
            return 0;
        }
        // 角色列表
        let objs = sprite_objects(app);
        for (i, obj) in objs.iter().enumerate() {
            let rect = sprite_row_rect(i);
            if rect_contains(rect, x, y) {
                app.select_sprite(obj.clone());
                self.after_view_change(app);
                return 0;
            }
        }
        // 分类选择器
        let sel_x = PALETTE_X + 2.0;
        let sel_y = PALETTE_Y + 2.0;
        if x >= sel_x && x <= sel_x + 208.0 && y >= sel_y && y <= sel_y + app.scripts_part.selector.height
        {
            let local_x = x - sel_x;
            let local_y = y - sel_y;
            let hit_cat = app
                .scripts_part
                .selector
                .items
                .iter()
                .rev()
                .find(|it| {
                    local_x >= it.x
                        && local_x <= it.x + it.width
                        && local_y >= it.y
                        && local_y <= it.y + it.height
                })
                .map(|it| it.category_id);
            if let Some(cat) = hit_cat {
                self.select_category(app, cat);
                self.status = format!("Category: {}", specs::name_for_category(cat));
            }
            return 0;
        }
        // 调色板条目
        if let Some(idx) = self.hit_palette_entry(app, x, y) {
            let entry = self.entries[idx].clone();
            match entry.kind {
                PaletteEntryKind::Button(label) => {
                    self.button_action(app, &label);
                    self.rebuild_palette(app);
                }
                PaletteEntryKind::Block(b) => {
                    let vy = self.palette_view_y(app);
                    let draw_x = PALETTE_X + 2.0 + entry.x;
                    let draw_y = vy - self.palette_scroll + entry.y;
                    let grab_x = (x - draw_x).max(0.0);
                    let grab_y = (y - draw_y).max(0.0);
                    let clone = b.borrow().duplicate(false);
                    {
                        let mut cb = clone.borrow_mut();
                        cb.parent = None;
                        cb.scale_x = 1.0;
                        cb.scale_y = 1.0;
                        cb.cache_as_bitmap = false;
                    }
                    let local = self.mouse_to_scripts(x, y);
                    {
                        let mut cb = clone.borrow_mut();
                        cb.x = local.0 - grab_x;
                        cb.y = local.1 - grab_y;
                    }
                    layout_block_root(&clone, Some((local.0 - grab_x, local.1 - grab_y)));
                    let sp = &mut app.scripts_part.scripts_pane;
                    sp.prepare_to_drag(&clone);
                    sp.update_feedback_for(&clone);
                    self.drag = Some(DragState {
                        block: clone,
                        from_scripts: false,
                        grab_x,
                        grab_y,
                    });
                    self.status = "Dragging from palette".to_string();
                }
            }
            return 0;
        }
        // 脚本区：拾取根栈并开始拖动
        if Self::point_in_scripts_content(x, y) {
            if let Some((idx, block)) = self.hit_scripts_block(app, x, y) {
                let is_proc = block.borrow().op == specs::PROCEDURE_DEF;
                if is_proc
                    && BlockPalette::has_callers(
                        &block,
                        &app.scripts_part.scripts_pane.stacks,
                    )
                {
                    self.status = "Cannot Delete: block definition has callers".to_string();
                    return 0;
                }
                let local = self.mouse_to_scripts(x, y);
                let (bx, by) = {
                    let b = block.borrow();
                    (b.x, b.y)
                };
                let grab_x = local.0 - bx;
                let grab_y = local.1 - by;
                {
                    let sp = &mut app.scripts_part.scripts_pane;
                    sp.stacks.remove(idx);
                }
                {
                    let mut b = block.borrow_mut();
                    b.parent = None;
                }
                layout_block_root(&block, Some((bx, by)));
                {
                    let sp = &mut app.scripts_part.scripts_pane;
                    sp.prepare_to_drag(&block);
                }
                self.drag = Some(DragState {
                    block,
                    from_scripts: true,
                    grab_x,
                    grab_y,
                });
                self.status = "Dragging block".to_string();
            }
        }
        0
    }

    pub fn mouse_move(&mut self, app: &mut ScratchApp, x: f64, y: f64) {
        if let Some(idx) = self.watcher_drag {
            let sx = x - STAGE_X;
            let sy = y - STAGE_Y;
            app.set_stage_mouse_position(sx, sy);
            app.interp.watcher_drag_move(idx, sx);
            return;
        }
        if self.mouse_stage_down && x >= STAGE_X && x <= STAGE_X + STAGE_W && y >= STAGE_Y && y <= STAGE_Y + STAGE_H {
            app.set_stage_mouse_position(x - STAGE_X, y - STAGE_Y);
        }
        let Some(drag) = self.drag.as_ref() else {
            return;
        };
        let local = self.mouse_to_scripts(x, y);
        let nx = local.0 - drag.grab_x;
        let ny = local.1 - drag.grab_y;
        {
            let mut b = drag.block.borrow_mut();
            b.x = nx;
            b.y = ny;
        }
        layout_block_root(&drag.block, Some((nx, ny)));
        let block = drag.block.clone();
        let sp = &mut app.scripts_part.scripts_pane;
        sp.update_feedback_for(&block);
    }

    /// 鼠标松开；返回 1 表示脚本已改变。
    pub fn mouse_up(&mut self, app: &mut ScratchApp, x: f64, y: f64) -> i32 {
        if let Some(idx) = self.watcher_drag.take() {
            let sx = x - STAGE_X;
            let sy = y - STAGE_Y;
            app.set_stage_mouse_position(sx, sy);
            app.interp.watcher_drag_end(idx, sx);
            app.interp.mouse_down = false;
            return 0;
        }
        if self.mouse_stage_down {
            self.mouse_stage_down = false;
            app.interp.mouse_down = false;
        }
        let Some(drag) = self.drag.take() else {
            return 0;
        };
        let in_scripts = Self::point_in_scripts_content(x, y);
        if in_scripts {
            let local = self.mouse_to_scripts(x, y);
            {
                let mut b = drag.block.borrow_mut();
                b.x = local.0 - drag.grab_x;
                b.y = local.1 - drag.grab_y;
            }
            layout_block_root(&drag.block, Some((local.0 - drag.grab_x, local.1 - drag.grab_y)));
            {
                let sp = &mut app.scripts_part.scripts_pane;
                sp.update_feedback_for(&drag.block);
                sp.handle_drop(Some(drag.block.clone()));
                sp.dragging_done();
            }
            layout_scripts(app);
            {
                let sp = &mut app.scripts_part.scripts_pane;
                sp.save_scripts(true);
                self.status = format!("Placed block · {} stacks", sp.stacks.len());
            }
            app.save_needed = true;
            assign_parents(&drag.block);
            1
        } else {
            {
                let sp = &mut app.scripts_part.scripts_pane;
                sp.dragging_done();
            }
            if drag.from_scripts {
                layout_scripts(app);
                app.scripts_part.scripts_pane.save_scripts(true);
                app.save_needed = true;
                self.status = "Deleted block".to_string();
                1
            } else {
                self.status = "Drop cancelled".to_string();
                0
            }
        }
    }

    pub fn wheel(&mut self, app: &ScratchApp, x: f64, y: f64, delta_y: f64) {
        if x >= PALETTE_X && x <= PALETTE_X + PALETTE_W && y >= PALETTE_Y && y <= PALETTE_Y + PALETTE_H {
            let max = (self.palette_content_height() - self.palette_view_h(app)).max(0.0);
            self.palette_scroll = (self.palette_scroll + delta_y).clamp(0.0, max);
        } else if x >= SCRIPTS_X && x <= SCRIPTS_X + SCRIPTS_W && y >= SCRIPTS_Y && y <= SCRIPTS_Y + SCRIPTS_H {
            let (cw, ch) = Self::scripts_content_extent(app);
            let max_y = (ch - (SCRIPTS_H - SCRIPTS_HEADER_H)).max(0.0);
            let max_x = (cw - SCRIPTS_W).max(0.0);
            self.scripts_scroll_y = (self.scripts_scroll_y + delta_y).clamp(0.0, max_y);
            self.scripts_scroll_x = self.scripts_scroll_x.clamp(0.0, max_x);
        }
    }

    fn after_view_change(&mut self, app: &mut ScratchApp) {
        // app.select_sprite 在编辑模式下已同步脚本面板与调色板调用记录；
        // 这里重建编辑器调色板并重新排布局。
        if let Some(obj) = app.viewed_obj() {
            app.scripts_part.scripts_pane.view_scripts_for(&obj);
        }
        layout_scripts(app);
        self.drag = None;
        self.watcher_drag = None;
        self.palette_scroll = 0.0;
        self.scripts_scroll_x = 0.0;
        self.scripts_scroll_y = 0.0;
        self.select_category(app, self.category);
        self.status = format!(
            "Selected {}",
            app.viewed_object
                .as_ref()
                .map(|o| o.borrow().obj_name.clone())
                .unwrap_or_default()
        );
    }

    fn button_action(&mut self, app: &mut ScratchApp, label: &str) {
        match label {
            "Make a Variable" => {
                let obj = self.selected_obj(app);
                let target = if obj.borrow().is_stage {
                    app.stage_pane.clone()
                } else {
                    app.stage_pane.clone()
                };
                let existing = target.borrow().var_names();
                let mut n = 1;
                let name = loop {
                    let cand = format!("variable{}", n);
                    if !existing.contains(&cand) {
                        break cand;
                    }
                    n += 1;
                };
                target.borrow_mut().lookup_or_create_own_var(&name);
                self.status = format!("Created variable {}", name);
            }
            "Make a List" => {
                let target = app.stage_pane.clone();
                let existing = target.borrow().list_names();
                let mut n = 1;
                let name = loop {
                    let cand = format!("list{}", n);
                    if !existing.contains(&cand) {
                        break cand;
                    }
                    n += 1;
                };
                target.borrow_mut().lookup_or_create_own_list(&name);
                self.status = format!("Created list {}", name);
            }
            "Make a Block" => {
                self.status = "Make a Block dialog not wired in this build".to_string();
            }
            _ => {}
        }
    }

    /// 绘制整个编辑器到内部帧缓冲，返回 ARGB 位图。
    pub fn render(&mut self, app: &mut ScratchApp) -> &BitmapData {
        let bmp = &mut self.frame;
        for p in &mut bmp.pixels {
            *p = 0xFFE8ECEF;
        }
        // 顶栏
        fill_rect(bmp, 0.0, 0.0, EDITOR_W as f64, TOP_H, 0xFFF5F6F7, None);
        fill_rect(bmp, 0.0, TOP_H - 1.0, EDITOR_W as f64, 1.0, 0xFFC9D1DA, None);
        draw_text_clip(bmp, 14.0, 15.0, "Scratch 2.0 Editor", 0xFF243248, None);
        draw_button(bmp, BTN_GREEN, 0xFF3FBF62, 0xFF2D9C4C, "Green Flag");
        draw_button(bmp, BTN_STOP, 0xFFE5484D, 0xFFC5383D, "Stop");
        let status = self.status.clone();
        draw_text_clip(bmp, 330.0, 15.0, &status, 0xFF334155, None);

        // 舞台
        let stage_bmp = crate::render::render_stage_bitmap(&app.interp);
        blit_bitmap(bmp, &stage_bmp, STAGE_X as i32, STAGE_Y as i32);
        draw_rect_outline(bmp, STAGE_X - 1.0, STAGE_Y - 1.0, STAGE_W + 2.0, STAGE_H + 2.0, 2.0, 0xFF9AA8B8, None);
        draw_text_clip(bmp, STAGE_X + 4.0, STAGE_Y - 13.0, "Stage", 0xFF334155, None);

        // 角色列表
        draw_sprite_pane(bmp, app);

        // 调色板
        draw_palette(bmp, app, &self.entries, self.palette_scroll);

        // 脚本区
        draw_scripts_pane(
            bmp,
            app,
            self.scripts_scroll_x,
            self.scripts_scroll_y,
        );

        bmp
    }
}

/// 调色板生成所需的项目上下文快照。
struct PaletteContext {
    vars: Vec<String>,
    lists: Vec<String>,
    costumes: Vec<String>,
    sounds: Vec<String>,
    sprites: Vec<String>,
}

impl PaletteContext {
    fn from_app(app: &ScratchApp, obj: &ObjRef) -> Self {
        let (vars, lists, costumes, sounds) = {
            let ob = obj.borrow();
            (
                ob.var_names(),
                ob.list_names(),
                ob.costumes.iter().map(|c| c.costume_name.clone()).collect(),
                ob.sounds.iter().map(|s| s.sound_name.clone()).collect(),
            )
        };
        let sprites = sprite_objects(app)
            .into_iter()
            .filter(|o| !o.borrow().is_stage)
            .map(|o| o.borrow().obj_name.clone())
            .collect();
        Self {
            vars,
            lists,
            costumes,
            sounds,
            sprites,
        }
    }
}

fn sprite_objects(app: &ScratchApp) -> Vec<ObjRef> {
    let mut out = vec![app.stage_pane.clone()];
    for o in &app.interp.obj_list {
        let ob = o.borrow();
        if ob.is_clone || ob.is_stage {
            continue;
        }
        out.push(o.clone());
    }
    // 去重（obj_list 理论上不含舞台，但防御重复）
    let mut uniq: Vec<ObjRef> = Vec::new();
    for o in out {
        if !uniq.iter().any(|u| Rc::ptr_eq(u, &o)) {
            uniq.push(o);
        }
    }
    uniq
}

fn sprite_row_rect(i: usize) -> (f64, f64, f64, f64) {
    (SPRITES_X + 8.0, SPRITES_Y + 28.0 + i as f64 * 26.0, SPRITES_W - 16.0, 24.0)
}

fn make_palette_block(
    cs: &CommandSpec,
    color: i32,
    ctx: &PaletteContext,
    _custom: impl FnOnce(&mut Block),
) -> BlockRef {
    let b = Block::new_ref(cs.spec.clone(), cs.kind.clone(), color, cs.op.clone());
    fill_default_args(&b, cs, ctx);
    layout_block_root(&b, None);
    b
}

fn fill_default_args(b: &BlockRef, cs: &CommandSpec, ctx: &PaletteContext) {
    let arg_len = b.borrow().args.len();
    let mut vals: Vec<Value> = cs.defaults.iter().map(|d| d.to_value()).collect();
    // 特殊 op 的默认参数（对应 ScratchObj.defaultArgsFor）
    match cs.op.as_str() {
        "broadcast:" | "doBroadcastAndWait" | "whenIReceive" => {
            vals = vec![Value::from("message1")];
        }
        "lookLike:" | "startScene" | "startSceneAndWait" | "switchScene"
        | "whenSceneStarts" => {
            if let Some(c) = ctx.costumes.last() {
                vals = vec![Value::from(c.clone())];
            }
        }
        "playSound:" | "doPlaySoundAndWait" => {
            if let Some(s) = ctx.sounds.last() {
                vals = vec![Value::from(s.clone())];
            }
        }
        "createCloneOf" => {
            if let Some(s) = ctx.sprites.last() {
                vals = vec![Value::from(s.clone())];
            }
        }
        "getAttribute:of:" => {
            let attr = vals
                .first()
                .cloned()
                .unwrap_or_else(|| Value::from("x position"));
            let spr = ctx
                .sprites
                .last()
                .cloned()
                .unwrap_or_else(|| "Stage".to_string());
            vals = vec![attr, Value::from(spr)];
        }
        _ => {}
    }
    vals.resize(arg_len, Value::from(""));
    // 按参数类型/菜单名补全空菜单默认值
    for i in 0..arg_len {
        let (arg_type, menu_name) = {
            let bb = b.borrow();
            match bb.args.get(i) {
                Some(Arg::Literal(a)) => (a.arg_type, a.menu_name.clone()),
                _ => ('s', String::new()),
            }
        };
        let is_empty = match vals.get(i) {
            None => true,
            Some(Value::String(s)) => s.is_empty(),
            Some(Value::Null) => true,
            _ => false,
        };
        if is_empty {
            let fallback = match menu_name.as_str() {
                "direction" => "90".to_string(),
                "effect" => "color".to_string(),
                "varName" | "var" | "varOrList" => ctx
                    .vars
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "variable".to_string()),
                "listName" | "list" => ctx
                    .lists
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "list".to_string()),
                "costume" => ctx
                    .costumes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| "costume1".to_string()),
                "scene" => ctx
                    .costumes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| "scene1".to_string()),
                "sound" => ctx
                    .sounds
                    .last()
                    .cloned()
                    .unwrap_or_else(|| "pop".to_string()),
                "spriteOrMouse" | "spriteOnly" | "spriteOrStage" => ctx
                    .sprites
                    .last()
                    .cloned()
                    .unwrap_or_else(|| "Stage".to_string()),
                "touching?" => "edge".to_string(),
                "key" => "space".to_string(),
                "broadcast" => "message1".to_string(),
                "attribute" => "x position".to_string(),
                "mathOp" => "sqrt".to_string(),
                "timeAndDate" => "minutes".to_string(),
                "scrollAlign" => "bottom-left".to_string(),
                "drum" => "1".to_string(),
                "instrument" => "1".to_string(),
                "booleanSensor" => "button pressed".to_string(),
                _ => {
                    if arg_type == 'd' {
                        "1".to_string()
                    } else {
                        String::new()
                    }
                }
            };
            if let Some(slot) = vals.get_mut(i) {
                *slot = Value::from(fallback);
            }
        }
    }
    {
        let mut bb = b.borrow_mut();
        for (i, v) in vals.iter().enumerate() {
            if i < arg_len {
                bb.set_arg_value(i, v.clone());
            }
        }
        bb.default_arg_values = vals.into_iter().take(arg_len).collect();
    }
}

fn add_commands_for_category(
    entries: &mut Vec<PaletteEntry>,
    next_y: &mut f64,
    app: &ScratchApp,
    ctx: &PaletteContext,
    category: i32,
    color: i32,
    list_name: Option<&str>,
) {
    let mut matched = 0i32;
    for cs in specs::commands() {
        if !cs.separator && cs.category == category {
            let implemented = app.interp.is_implemented(&cs.op);
            let c = if implemented { color } else { 5_263_440 };
            let b = make_palette_block(&cs, c, ctx, |_| {});
            if let Some(ln) = list_name {
                let mut bb = b.borrow_mut();
                for arg in bb.args.iter_mut() {
                    if let Arg::Literal(a) = arg {
                        if a.arg_type == 'm' && (a.menu_name == "listName" || a.menu_name == "list") {
                            a.arg_value = Value::from(ln);
                            a.display_menu_override = None;
                        }
                    }
                }
                bb.default_arg_values = bb
                    .args
                    .iter()
                    .map(|a| a.literal_value().unwrap_or_else(|| Value::from("")))
                    .collect();
            }
            layout_block_root(&b, Some((6.0, *next_y)));
            let h = b.borrow().height();
            let w = b.borrow().width();
            entries.push(PaletteEntry {
                kind: PaletteEntryKind::Block(b),
                x: 6.0,
                y: *next_y,
                w,
                h,
            });
            *next_y += h + 5.0;
            matched += 1;
        } else {
            if cs.separator && matched > 0 {
                // 原版：nextY += 10 * separator.length（"--"=20，"-"=10）
                *next_y += 10.0 * cs.spec.chars().count() as f64;
            }
            matched = 0;
        }
    }
}

fn entry_for_block(b: BlockRef, x: f64, y: f64) -> PaletteEntry {
    let (w, h) = {
        let bb = b.borrow();
        (bb.width(), bb.height())
    };
    PaletteEntry {
        kind: PaletteEntryKind::Block(b),
        x,
        y,
        w,
        h,
    }
}

// ---------------------------------------------------------------------------
// 积木布局：所有积木的 x/y 都保存为脚本区局部绝对坐标（嵌套积木亦然），
// 这样 ScriptsPane 的目标点计算、命中测试与软件绘制共用同一套坐标系。
// ---------------------------------------------------------------------------

fn clean_label(s: &str) -> String {
    let mut out = String::new();
    for part in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        let p = match part {
            "@turnRight" => "R",
            "@turnLeft" => "L",
            "@greenFlag" => "FLAG",
            "@stopSign" => "STOP",
            "@add" => "+",
            "@delete" => "x",
            _ => part,
        };
        out.push_str(p);
    }
    out
}

#[derive(Clone, Debug)]
enum Seg {
    Label(String),
    Arg(usize),
}

fn parse_segments(spec: &str) -> Vec<Seg> {
    let chars: Vec<char> = spec.chars().collect();
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut arg_idx = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '%' && i + 1 < chars.len() && "bcdmns".contains(chars[i + 1]) {
            if !buf.trim().is_empty() {
                out.push(Seg::Label(clean_label(&buf)));
            }
            buf.clear();
            out.push(Seg::Arg(arg_idx));
            arg_idx += 1;
            i += 2;
            if i < chars.len() && chars[i] == '.' {
                i += 1;
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric() || chars[i] == '_')
                {
                    i += 1;
                }
            }
            continue;
        }
        buf.push(chars[i]);
        i += 1;
    }
    if !buf.trim().is_empty() {
        out.push(Seg::Label(clean_label(&buf)));
    }
    out
}

#[derive(Clone)]
struct SegLayout {
    x: f64,
    w: f64,
    h: f64,
    kind: SegLayoutKind,
}

#[derive(Clone)]
enum SegLayoutKind {
    Label(String),
    ArgLiteral {
        arg_index: usize,
        arg_type: char,
        display: String,
        value_number: f64,
    },
    ArgBlock {
        arg_index: usize,
    },
}

struct BlockLayoutInfo {
    segments: Vec<SegLayout>,
    top_h: f64,
    width: f64,
}

fn block_segments(block: &Block) -> BlockLayoutInfo {
    let kind = block.kind.as_str();
    let is_reporter = block.is_reporter;
    let is_hat = block.is_hat;
    let base_top: f64 = if is_hat {
        30.0
    } else if is_reporter {
        22.0
    } else {
        24.0
    };
    let left_pad = if kind == "b" { 11.0 } else if is_reporter { 7.0 } else { 8.0 };
    let right_pad = if kind == "b" { 11.0 } else { 8.0 };
    let mut x = left_pad;
    let mut max_h = 0.0f64;
    let mut segs = Vec::new();
    for seg in parse_segments(&block.spec) {
        match seg {
            Seg::Label(text) => {
                let w = (font5x7::text_width(&text).max(3)) as f64;
                let h = font5x7::CELL_H as f64;
                segs.push(SegLayout {
                    x,
                    w,
                    h,
                    kind: SegLayoutKind::Label(text),
                });
                x += w + 3.0;
                max_h = max_h.max(h);
            }
            Seg::Arg(idx) => {
                match block.args.get(idx) {
                    Some(Arg::Literal(a)) => {
                        let display = a.display_text();
                        let (w, h) = match a.arg_type {
                            'b' => (42.0, 18.0),
                            'c' => (30.0, 18.0),
                            'n' | 'd' => {
                                let tw = font5x7::text_width(&display) as f64;
                                ((tw + 12.0).max(28.0), 18.0)
                            }
                            'm' => {
                                let tw = font5x7::text_width(&display) as f64;
                                ((tw + 16.0).max(42.0), 18.0)
                            }
                            _ => {
                                let tw = font5x7::text_width(&display) as f64;
                                ((tw + 12.0).max(36.0), 18.0)
                            }
                        };
                        let vn = a.arg_value.to_number();
                        segs.push(SegLayout {
                            x,
                            w,
                            h,
                            kind: SegLayoutKind::ArgLiteral {
                                arg_index: idx,
                                arg_type: a.arg_type,
                                display,
                                value_number: vn,
                            },
                        });
                        x += w + 3.0;
                        max_h = max_h.max(h);
                    }
                    Some(Arg::Block(nested)) => {
                        let (nw, nh) = {
                            let nb = nested.borrow();
                            (nb.width(), nb.height())
                        };
                        let w = nw.max(30.0);
                        let h = nh.max(18.0);
                        segs.push(SegLayout {
                            x,
                            w,
                            h,
                            kind: SegLayoutKind::ArgBlock { arg_index: idx },
                        });
                        x += w + 3.0;
                        max_h = max_h.max(h);
                    }
                    None => {
                        segs.push(SegLayout {
                            x,
                            w: 30.0,
                            h: 18.0,
                            kind: SegLayoutKind::ArgLiteral {
                                arg_index: idx,
                                arg_type: 's',
                                display: String::new(),
                                value_number: 0.0,
                            },
                        });
                        x += 33.0;
                        max_h = max_h.max(18.0);
                    }
                }
            }
        }
    }
    let top_h = base_top.max(max_h + 8.0);
    let mut width = x - 3.0 + right_pad;
    if kind == "c" || kind == "cf" || kind == "e" {
        width = width.max(80.0);
    } else if is_reporter {
        width = width.max(34.0);
    } else if is_hat {
        width = width.max(64.0);
    } else {
        width = width.max(56.0);
    }
    BlockLayoutInfo {
        segments: segs,
        top_h,
        width,
    }
}

/// 递归计算子树尺寸并填充 `arg_offsets`（不改变 x/y）。
fn layout_metrics(block: &BlockRef) {
    // 先递归布局 next 链：链上每一块都要有自己的 base 尺寸，
    // 否则 C 型积木的 substack 高度/后续位置会按默认 40x20 计算而重叠。
    let next = { block.borrow().next_block.clone() };
    if let Some(n) = &next {
        layout_metrics(n);
    }
    // 再递归布局参数里的嵌套 reporter
    let nested: Vec<BlockRef> = {
        let b = block.borrow();
        b.args
            .iter()
            .filter_map(|a| match a {
                Arg::Block(n) => Some(n.clone()),
                _ => None,
            })
            .collect()
    };
    for n in &nested {
        layout_metrics(n);
    }
    // 递归布局子栈（其高度由各块 base.height 决定）
    let (s1, s2) = {
        let b = block.borrow();
        (b.sub_stack1.clone(), b.sub_stack2.clone())
    };
    if let Some(s) = &s1 {
        layout_metrics(s);
    }
    if let Some(s) = &s2 {
        layout_metrics(s);
    }
    let s1_h = s1
        .as_ref()
        .map(|s| crate::blocks::block::chain_height(s).max(12))
        .unwrap_or(12);
    let s2_h = s2
        .as_ref()
        .map(|s| crate::blocks::block::chain_height(s).max(12))
        .unwrap_or(12);

    let info = {
        let b = block.borrow();
        block_segments(&b)
    };
    let mut arg_offsets: Vec<(f64, f64)> = vec![(0.0, 0.0); block.borrow().args.len()];
    for seg in &info.segments {
        if let SegLayoutKind::ArgLiteral { arg_index, .. }
        | SegLayoutKind::ArgBlock { arg_index } = seg.kind
        {
            if let Some(slot) = arg_offsets.get_mut(arg_index) {
                *slot = (seg.x, ((info.top_h - seg.h) / 2.0).max(0.0));
            }
        }
    }
    let mut b = block.borrow_mut();
    b.arg_offsets = arg_offsets;
    b.base.set_width_and_top_height(
        info.width.round() as i32,
        info.top_h.round() as i32,
        true,
    );
    if b.base.can_have_substack1() {
        b.base.set_substack1_height(s1_h);
    }
    if b.base.can_have_substack2() {
        b.base.set_substack2_height(s2_h);
    }
    // 保持 base.color 与 block.color 同步（例如编者修改颜色）
    b.base.color = b.color as u32;
}

/// 先布局尺寸，再从绝对坐标放置整棵树；根节点坐标使用 arg_root 或原值。
fn layout_block_root(block: &BlockRef, root: Option<(f64, f64)>) {
    layout_metrics(block);
    let (x, y) = match root {
        Some(p) => p,
        None => {
            let b = block.borrow();
            (b.x, b.y)
        }
    };
    place_tree(block, x, y);
}

/// 把整棵树放置到绝对坐标：根 (x,y)，next 在下方，substack 在左侧缩进 15px，
/// 嵌套 reporter 参数位于 arg_offsets（本地坐标 -> 绝对坐标）。
fn place_tree(block: &BlockRef, abs_x: f64, abs_y: f64) {
    let (next, s1, s2, args, offsets, base_next_y, s1y, s2y) = {
        let mut b = block.borrow_mut();
        b.x = abs_x;
        b.y = abs_y;
        let args: Vec<Option<BlockRef>> = b
            .args
            .iter()
            .map(|a| match a {
                Arg::Block(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        (
            b.next_block.clone(),
            b.sub_stack1.clone(),
            b.sub_stack2.clone(),
            args,
            b.arg_offsets.clone(),
            b.base.next_block_y(),
            b.base.substack1y(),
            b.base.substack2y(),
        )
    };
    for (i, nested) in args.into_iter().enumerate() {
        if let Some(n) = nested {
            let (ox, oy) = offsets.get(i).copied().unwrap_or((0.0, 0.0));
            place_tree(&n, abs_x + ox, abs_y + oy);
        }
    }
    if let Some(s) = s1 {
        place_tree(&s, abs_x + 15.0, abs_y + s1y as f64);
    }
    if let Some(s) = s2 {
        place_tree(&s, abs_x + 15.0, abs_y + s2y as f64);
    }
    if let Some(n) = next {
        place_tree(&n, abs_x, abs_y + base_next_y as f64);
    }
}

fn layout_scripts(app: &mut ScratchApp) {
    let stacks = app.scripts_part.scripts_pane.stacks.clone();
    for s in &stacks {
        let (x, y) = {
            let b = s.borrow();
            (b.x, b.y)
        };
        layout_block_root(s, Some((x, y)));
    }
    app.scripts_part.scripts_pane.update_size();
}

fn hit_test_block_tree(block: &BlockRef, px: f64, py: f64) -> bool {
    let (bx, by, w, h, next, s1, s2, args) = {
        let b = block.borrow();
        (
            b.x,
            b.y,
            b.width(),
            b.height(),
            b.next_block.clone(),
            b.sub_stack1.clone(),
            b.sub_stack2.clone(),
            b.args.clone(),
        )
    };
    if px >= bx && px <= bx + w && py >= by && py <= by + h {
        return true;
    }
    for a in args {
        if let Arg::Block(n) = a {
            if hit_test_block_tree(&n, px, py) {
                return true;
            }
        }
    }
    if let Some(s) = s1 {
        if hit_test_block_tree(&s, px, py) {
            return true;
        }
    }
    if let Some(s) = s2 {
        if hit_test_block_tree(&s, px, py) {
            return true;
        }
    }
    if let Some(n) = next {
        if hit_test_block_tree(&n, px, py) {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// 软件绘制
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Clip {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Clip {
    fn full(bmp: &BitmapData) -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: bmp.width as i32,
            y1: bmp.height as i32,
        }
    }
    fn rect(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            x0: x.floor() as i32,
            y0: y.floor() as i32,
            x1: (x + w).ceil() as i32,
            y1: (y + h).ceil() as i32,
        }
    }
    fn intersect(self, other: Clip) -> Clip {
        Clip {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }
}

fn put_px(bmp: &mut BitmapData, x: i32, y: i32, color: u32, clip: Clip) {
    if x < clip.x0 || x >= clip.x1 || y < clip.y0 || y >= clip.y1 {
        return;
    }
    if x < 0 || y < 0 || x >= bmp.width as i32 || y >= bmp.height as i32 {
        return;
    }
    bmp.pixels[y as usize * bmp.width as usize + x as usize] = color;
}

fn fill_rect(
    bmp: &mut BitmapData,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    color: u32,
    clip: Option<Clip>,
) {
    let full = Clip::full(bmp);
    let clip = clip.unwrap_or(full).intersect(full);
    let x0 = (x.floor() as i32).max(clip.x0).max(0);
    let y0 = (y.floor() as i32).max(clip.y0).max(0);
    let x1 = ((x + w).ceil() as i32).min(clip.x1).min(bmp.width as i32);
    let y1 = ((y + h).ceil() as i32).min(clip.y1).min(bmp.height as i32);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    for py in y0..y1 {
        let row = py as usize * bmp.width as usize;
        for px in x0..x1 {
            bmp.pixels[row + px as usize] = color;
        }
    }
}

fn fill_round_rect(
    bmp: &mut BitmapData,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
    color: u32,
    clip: Option<Clip>,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let full = Clip::full(bmp);
    let clip = clip.unwrap_or(full).intersect(full);
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let y0 = y.floor() as i32;
    let y1 = (y + h).ceil() as i32;
    for py in y0.max(clip.y0).max(0)..y1.min(clip.y1).min(bmp.height as i32) {
        let fy = py as f64 + 0.5;
        let mut inset = 0.0f64;
        if fy < y + r {
            let dy = (y + r) - fy;
            inset = r - (r * r - dy * dy).max(0.0).sqrt();
        } else if fy > y + h - r {
            let dy = fy - (y + h - r);
            inset = r - (r * r - dy * dy).max(0.0).sqrt();
        }
        let sx = (x + inset).ceil() as i32;
        let ex = (x + w - inset).floor() as i32;
        let sx = sx.max(clip.x0).max(0);
        let ex = ex.min(clip.x1).min(bmp.width as i32);
        if ex <= sx {
            continue;
        }
        let row = py as usize * bmp.width as usize;
        for px in sx..ex {
            bmp.pixels[row + px as usize] = color;
        }
    }
}

fn draw_rect_outline(
    bmp: &mut BitmapData,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    t: f64,
    color: u32,
    clip: Option<Clip>,
) {
    fill_rect(bmp, x, y, w, t, color, clip);
    fill_rect(bmp, x, y + h - t, w, t, color, clip);
    fill_rect(bmp, x, y, t, h, color, clip);
    fill_rect(bmp, x + w - t, y, t, h, color, clip);
}

fn draw_text_clip(
    bmp: &mut BitmapData,
    x: f64,
    y: f64,
    text: &str,
    color: u32,
    clip: Option<Clip>,
) {
    let full = Clip::full(bmp);
    let clip = clip.unwrap_or(full).intersect(full);
    let mut cx = x.round() as i32;
    let cy = y.round() as i32;
    for ch in text.chars() {
        let g = font5x7::glyph(ch);
        let gx0 = cx + g.bearing as i32;
        for gy in 0..font5x7::CELL_H as usize {
            let bits = g.rows[gy];
            for gx in 0..g.width as usize {
                if (bits >> gx) & 1 == 0 {
                    continue;
                }
                put_px(bmp, gx0 + gx as i32, cy + gy as i32, color, clip);
            }
        }
        cx += g.advance as i32;
    }
}

fn blit_bitmap(bmp: &mut BitmapData, src: &BitmapData, dx: i32, dy: i32) {
    for sy in 0..src.height as i32 {
        let ty = dy + sy;
        if ty < 0 || ty >= bmp.height as i32 {
            continue;
        }
        for sx in 0..src.width as i32 {
            let tx = dx + sx;
            if tx < 0 || tx >= bmp.width as i32 {
                continue;
            }
            let p = src.pixels[sy as usize * src.width as usize + sx as usize];
            let a = (p >> 24) & 0xFF;
            let dst = &mut bmp.pixels[ty as usize * bmp.width as usize + tx as usize];
            if a == 0 {
                continue;
            }
            if a == 255 {
                *dst = p;
            } else {
                // 简单 alpha 混合
                let dp = *dst;
                let inv = 255 - a;
                let r = (((p >> 16) & 0xFF) * a + ((dp >> 16) & 0xFF) * inv) / 255;
                let g = (((p >> 8) & 0xFF) * a + ((dp >> 8) & 0xFF) * inv) / 255;
                let b = ((p & 0xFF) * a + (dp & 0xFF) * inv) / 255;
                *dst = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }
    }
}

fn rgb_color(c: u32) -> u32 {
    (c & 0xFFFFFF) | 0xFF00_0000
}

fn darken(c: u32, factor: f64) -> u32 {
    let r = ((c >> 16) & 0xFF) as f64;
    let g = ((c >> 8) & 0xFF) as f64;
    let b = (c & 0xFF) as f64;
    let f = factor.clamp(0.0, 1.5);
    let r = (r * f).clamp(0.0, 255.0) as u32;
    let g = (g * f).clamp(0.0, 255.0) as u32;
    let b = (b * f).clamp(0.0, 255.0) as u32;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

fn fill_circle(bmp: &mut BitmapData, cx: f64, cy: f64, r: f64, color: u32, clip: Option<Clip>) {
    if r <= 0.0 {
        return;
    }
    let full = Clip::full(bmp);
    let clip = clip.unwrap_or(full).intersect(full);
    let x0 = (cx - r).floor() as i32;
    let x1 = (cx + r).ceil() as i32;
    let y0 = (cy - r).floor() as i32;
    let y1 = (cy + r).ceil() as i32;
    for py in y0.max(clip.y0).max(0)..y1.min(clip.y1).min(bmp.height as i32) {
        for px in x0.max(clip.x0).max(0)..x1.min(clip.x1).min(bmp.width as i32) {
            let dx = px as f64 + 0.5 - cx;
            let dy = py as f64 + 0.5 - cy;
            if dx * dx + dy * dy <= r * r {
                bmp.pixels[py as usize * bmp.width as usize + px as usize] = color;
            }
        }
    }
}

fn draw_button(
    bmp: &mut BitmapData,
    r: (f64, f64, f64, f64),
    fill: u32,
    border: u32,
    label: &str,
) {
    let (x, y, w, h) = r;
    fill_round_rect(bmp, x, y, w, h, 6.0, border, None);
    fill_round_rect(bmp, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 5.0, fill, None);
    let tw = font5x7::text_width(label) as f64;
    draw_text_clip(
        bmp,
        x + (w - tw) / 2.0,
        y + (h - font5x7::CELL_H as f64) / 2.0,
        label,
        0xFFFFFFFF,
        None,
    );
}

fn rect_contains(r: (f64, f64, f64, f64), x: f64, y: f64) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

fn draw_sprite_pane(bmp: &mut BitmapData, app: &ScratchApp) {
    fill_round_rect(
        bmp,
        SPRITES_X,
        SPRITES_Y,
        SPRITES_W,
        SPRITES_H,
        8.0,
        0xFFC9D1DA,
        None,
    );
    fill_round_rect(
        bmp,
        SPRITES_X + 1.0,
        SPRITES_Y + 1.0,
        SPRITES_W - 2.0,
        SPRITES_H - 2.0,
        7.0,
        0xFFF7F9FB,
        None,
    );
    draw_text_clip(bmp, SPRITES_X + 10.0, SPRITES_Y + 8.0, "Sprites", 0xFF243248, None);
    let objs = sprite_objects(app);
    let viewed = app.viewed_obj();
    let clip = Clip::rect(SPRITES_X + 2.0, SPRITES_Y + 24.0, SPRITES_W - 4.0, SPRITES_H - 26.0);
    for (i, obj) in objs.iter().enumerate() {
        let (rx, ry, rw, rh) = sprite_row_rect(i);
        if ry + rh < SPRITES_Y + 24.0 || ry > SPRITES_Y + SPRITES_H - 2.0 {
            continue;
        }
        let selected = viewed
            .as_ref()
            .map(|v| Rc::ptr_eq(v, obj))
            .unwrap_or(false);
        let fill = if selected { 0xFF4C97FF } else { 0xFFFFFFFF };
        let border = if selected { 0xFF3373CC } else { 0xFFD8E0E9 };
        fill_round_rect(bmp, rx, ry, rw, rh, 5.0, border, Some(clip));
        fill_round_rect(bmp, rx + 1.0, ry + 1.0, rw - 2.0, rh - 2.0, 4.0, fill, Some(clip));
        let ob = obj.borrow();
        let label = if ob.is_stage {
            "Stage".to_string()
        } else {
            format!("{} ({} scripts)", ob.obj_name, ob.scripts.len())
        };
        let text_color = if selected { 0xFFFFFFFF } else { 0xFF243248 };
        draw_text_clip(bmp, rx + 10.0, ry + 7.0, &label, text_color, Some(clip));
    }
}

fn draw_palette(
    bmp: &mut BitmapData,
    app: &ScratchApp,
    entries: &[PaletteEntry],
    scroll: f64,
) {
    fill_round_rect(
        bmp,
        PALETTE_X,
        PALETTE_Y,
        PALETTE_W,
        PALETTE_H,
        8.0,
        0xFFC9D1DA,
        None,
    );
    fill_round_rect(
        bmp,
        PALETTE_X + 1.0,
        PALETTE_Y + 1.0,
        PALETTE_W - 2.0,
        PALETTE_H - 2.0,
        7.0,
        0xFFE9EDF2,
        None,
    );
    let sel = &app.scripts_part.selector;
    let sx = PALETTE_X + 2.0;
    let sy = PALETTE_Y + 2.0;
    for item in &sel.items {
        let ix = sx + item.x;
        let iy = sy + item.y;
        if item.is_selected {
            fill_round_rect(bmp, ix, iy, item.width, item.height, 4.0, rgb_color(item.color), None);
            fill_round_rect(bmp, ix + 8.0, iy + 1.0, item.width - 9.0, item.height - 2.0, 3.0, rgb_color(item.color), None);
        } else {
            fill_round_rect(bmp, ix + 8.0, iy + 1.0, 7.0, item.height - 2.0, 2.0, rgb_color(item.color), None);
        }
        let tc = if item.is_selected { 0xFFFFFFFF } else { 0xFF243248 };
        draw_text_clip(bmp, ix + 18.0, iy + 4.0, &item.label_text, tc, None);
    }
    let view_y = PALETTE_Y + 4.0 + sel.height + 8.0;
    let view_h = (PALETTE_Y + PALETTE_H - 4.0) - view_y;
    let clip = Clip::rect(PALETTE_X + 2.0, view_y, PALETTE_W - 4.0, view_h);
    fill_rect(bmp, PALETTE_X + 2.0, view_y, PALETTE_W - 4.0, view_h, 0xFFF4F6F9, Some(clip));
    // 调色板内容
    let off_x = PALETTE_X + 2.0;
    let off_y = view_y - scroll;
    for entry in entries {
        match &entry.kind {
            PaletteEntryKind::Block(b) => {
                draw_block_tree(bmp, b, off_x, off_y, None, Some(clip));
            }
            PaletteEntryKind::Button(label) => {
                let bx = off_x + entry.x;
                let by = off_y + entry.y;
                if by + entry.h < view_y || by > view_y + view_h {
                    continue;
                }
                fill_round_rect(bmp, bx, by, entry.w, entry.h, 5.0, 0xFFC6D0DC, Some(clip));
                fill_round_rect(bmp, bx + 1.0, by + 1.0, entry.w - 2.0, entry.h - 2.0, 4.0, 0xFFFFFFFF, Some(clip));
                draw_text_clip(bmp, bx + 8.0, by + 7.0, label, 0xFF243248, Some(clip));
            }
        }
    }
    // 滚动条
    let content_h = entries
        .iter()
        .map(|e| e.y + e.h)
        .fold(0.0f64, f64::max)
        + 8.0;
    let max_scroll = (content_h - view_h).max(0.0);
    if max_scroll > 0.0 {
        let track_x = PALETTE_X + PALETTE_W - 8.0;
        fill_rect(bmp, track_x, view_y + 2.0, 4.0, view_h - 4.0, 0xFFDCE2E9, Some(clip));
        let thumb_h = ((view_h - 4.0) * (view_h / content_h)).max(18.0);
        let thumb_y = view_y + 2.0 + ((view_h - 4.0 - thumb_h) * (scroll / max_scroll));
        fill_round_rect(bmp, track_x, thumb_y, 4.0, thumb_h, 2.0, 0xFF9AA8B8, Some(clip));
    }
}

fn draw_scripts_pane(bmp: &mut BitmapData, app: &ScratchApp, scroll_x: f64, scroll_y: f64) {
    fill_round_rect(
        bmp,
        SCRIPTS_X,
        SCRIPTS_Y,
        SCRIPTS_W,
        SCRIPTS_H,
        8.0,
        0xFFC9D1DA,
        None,
    );
    fill_round_rect(
        bmp,
        SCRIPTS_X + 1.0,
        SCRIPTS_Y + 1.0,
        SCRIPTS_W - 2.0,
        SCRIPTS_H - 2.0,
        7.0,
        0xFFF7F8F9,
        None,
    );
    let viewed_name = app
        .viewed_obj()
        .map(|o| o.borrow().obj_name.clone())
        .unwrap_or_else(|| "-".to_string());
    let title = format!("Scripts: {}", viewed_name);
    draw_text_clip(bmp, SCRIPTS_X + 8.0, SCRIPTS_Y + 6.0, &title, 0xFF243248, None);
    fill_rect(bmp, SCRIPTS_X + 1.0, SCRIPTS_CTX_Y - 1.0, SCRIPTS_W - 2.0, 1.0, 0xFFDDE3EA, None);
    let clip = Clip::rect(
        SCRIPTS_X + 1.0,
        SCRIPTS_CTX_Y,
        SCRIPTS_W - 2.0,
        SCRIPTS_H - SCRIPTS_HEADER_H - 2.0,
    );
    // 纹理背景（Scratch 2 的浅色网格底）
    fill_rect(
        bmp,
        SCRIPTS_X + 1.0,
        SCRIPTS_CTX_Y,
        SCRIPTS_W - 2.0,
        SCRIPTS_H - SCRIPTS_HEADER_H - 2.0,
        0xFFF7F8F9,
        Some(clip),
    );
    for gy in (SCRIPTS_CTX_Y as i32..(SCRIPTS_Y + SCRIPTS_H) as i32).step_by(23) {
        for gx in (SCRIPTS_X as i32..(SCRIPTS_X + SCRIPTS_W) as i32).step_by(23) {
            put_px(bmp, gx, gy, 0xFFE5E9EE, clip);
            put_px(bmp, gx + 1, gy + 1, 0xFFE5E9EE, clip);
        }
    }
    let off_x = SCRIPTS_X + 1.0 - scroll_x;
    let off_y = SCRIPTS_CTX_Y - scroll_y;
    let stacks = app.scripts_part.scripts_pane.stacks.clone();
    for s in &stacks {
        draw_block_tree(bmp, s, off_x, off_y, None, Some(clip));
    }
    // 拖放反馈形状
    if let Some(fb) = app.scripts_part.scripts_pane.feedback_shape.as_ref() {
        if fb.visible {
            let fx = off_x + fb.x;
            let fy = off_y + fb.y;
            let fw = fb.width() as f64;
            let fh = fb.height() as f64;
            draw_rect_outline(bmp, fx - 2.0, fy - 2.0, fw + 4.0, fh + 4.0, 2.0, 0xFFFFFFFF, Some(clip));
            draw_rect_outline(bmp, fx - 1.0, fy - 1.0, fw + 2.0, fh + 2.0, 1.0, 0xFFFF8C1A, Some(clip));
        }
    }
}

fn draw_block_tree(
    bmp: &mut BitmapData,
    block: &BlockRef,
    off_x: f64,
    off_y: f64,
    _unused: Option<()>,
    clip: Option<Clip>,
) {
    let clip = clip.unwrap_or_else(|| Clip::full(bmp));
    let (bx, by, _kind, color_int, top_h, width, height, base, next, s1, s2, args, offsets) = {
        let b = block.borrow();
        (
            b.x,
            b.y,
            b.kind.clone(),
            b.color,
            b.base.top_h,
            b.width(),
            b.height(),
            b.base.clone(),
            b.next_block.clone(),
            b.sub_stack1.clone(),
            b.sub_stack2.clone(),
            b.args.clone(),
            b.arg_offsets.clone(),
        )
    };
    let ox = off_x + bx;
    let oy = off_y + by;
    let col = rgb_color(color_int as u32);
    let border = darken(col, 0.72);
    let shape = base.shape;
    if shape == LOOP_SHAPE || shape == FINAL_LOOP_SHAPE {
        // C 型循环：顶条、左竖条、底条
        fill_round_rect(bmp, ox, oy, width, top_h as f64, 4.0, border, Some(clip));
        fill_round_rect(bmp, ox + 1.0, oy + 1.0, width - 2.0, top_h as f64 - 2.0, 3.0, col, Some(clip));
        let bottom_top = height - 16.0;
        fill_rect(bmp, ox, oy + top_h as f64 - 1.0, 15.0, (bottom_top - top_h as f64 + 2.0).max(0.0), col, Some(clip));
        fill_rect(bmp, ox, oy + top_h as f64 - 1.0, 1.0, (bottom_top - top_h as f64 + 2.0).max(0.0), border, Some(clip));
        fill_round_rect(bmp, ox, oy + bottom_top, width, 16.0, 4.0, border, Some(clip));
        fill_round_rect(bmp, ox + 1.0, oy + bottom_top + 1.0, width - 2.0, 14.0, 3.0, col, Some(clip));
        // 循环箭头提示
        fill_circle(bmp, ox + width - 12.0, oy + top_h as f64 / 2.0, 3.5, 0xFFFFFFFF, Some(clip));
    } else if shape == IF_ELSE_SHAPE {
        let top_hf = top_h as f64;
        let hf = height as f64;
        fill_round_rect(bmp, ox, oy, width, top_hf, 4.0, border, Some(clip));
        fill_round_rect(bmp, ox + 1.0, oy + 1.0, width - 2.0, top_hf - 2.0, 3.0, col, Some(clip));
        let bottom_top = hf - 16.0;
        let div_top = top_hf + base.substack1_h as f64 - 3.0;
        fill_rect(bmp, ox, oy + top_hf - 1.0, 15.0, (bottom_top - top_hf + 2.0).max(0.0), col, Some(clip));
        fill_rect(bmp, ox, oy + top_hf - 1.0, 1.0, (bottom_top - top_hf + 2.0).max(0.0), border, Some(clip));
        fill_rect(bmp, ox, oy + div_top, width, 18.0, col, Some(clip));
        fill_rect(bmp, ox, oy + div_top, width, 1.0, border, Some(clip));
        fill_round_rect(bmp, ox, oy + bottom_top, width, 16.0, 4.0, border, Some(clip));
        fill_round_rect(bmp, ox + 1.0, oy + bottom_top + 1.0, width - 2.0, 14.0, 3.0, col, Some(clip));
        draw_text_clip(bmp, ox + 20.0, oy + base.substack2y() as f64 - 12.0, "else", 0xFFFFFFFF, Some(clip));
    } else if shape == HAT_SHAPE || shape == crate::blocks::block_shape::PROC_HAT_SHAPE {
        fill_round_rect(bmp, ox, oy, width, top_h as f64, 10.0, border, Some(clip));
        fill_round_rect(bmp, ox + 1.0, oy + 1.0, width - 2.0, top_h as f64 - 2.0, 9.0, col, Some(clip));
    } else if block.borrow().is_reporter {
        let radius = if shape == crate::blocks::block_shape::BOOLEAN_SHAPE {
            (top_h as f64 / 2.0).min(11.0)
        } else {
            6.0
        };
        fill_round_rect(bmp, ox, oy, width, top_h as f64, radius, border, Some(clip));
        fill_round_rect(bmp, ox + 1.0, oy + 1.0, width - 2.0, top_h as f64 - 2.0, (radius - 1.0).max(1.0), col, Some(clip));
    } else {
        fill_round_rect(bmp, ox, oy, width, top_h as f64, 5.0, border, Some(clip));
        fill_round_rect(bmp, ox + 1.0, oy + 1.0, width - 2.0, top_h as f64 - 2.0, 4.0, col, Some(clip));
    }

    // 文本与参数（复用与布局相同的 segment 计算）
    let info = {
        let b = block.borrow();
        block_segments(&b)
    };
    let text_y = oy + (info.top_h - font5x7::CELL_H as f64) / 2.0;
    for seg in &info.segments {
        let seg_x = ox + seg.x;
        match &seg.kind {
            SegLayoutKind::Label(text) => {
                draw_text_clip(bmp, seg_x, text_y, text, 0xFFFFFFFF, Some(clip));
            }
            SegLayoutKind::ArgLiteral {
                arg_index,
                arg_type,
                display,
                value_number,
            } => {
                let (ax, ay) = offsets
                    .get(*arg_index)
                    .copied()
                    .unwrap_or((seg.x, ((info.top_h - seg.h) / 2.0).max(0.0)));
                let rx = ox + ax;
                let ry = oy + ay;
                if *arg_type == 'c' {
                    let c = if *value_number >= 0.0 && *value_number <= 16_777_215.0 {
                        0xFF00_0000 | ((*value_number as u32) & 0xFFFFFF)
                    } else {
                        0xFF202020
                    };
                    fill_round_rect(bmp, rx, ry, seg.w, seg.h, 4.0, border, Some(clip));
                    fill_round_rect(bmp, rx + 1.0, ry + 1.0, seg.w - 2.0, seg.h - 2.0, 3.0, c, Some(clip));
                } else if *arg_type == 'b' {
                    fill_round_rect(bmp, rx, ry, seg.w, seg.h, 6.0, darken(col, 0.7), Some(clip));
                    fill_round_rect(bmp, rx + 1.0, ry + 1.0, seg.w - 2.0, seg.h - 2.0, 5.0, darken(col, 0.86), Some(clip));
                } else {
                    fill_round_rect(bmp, rx, ry, seg.w, seg.h, 4.0, border, Some(clip));
                    fill_round_rect(bmp, rx + 1.0, ry + 1.0, seg.w - 2.0, seg.h - 2.0, 3.0, 0xFFFFFFFF, Some(clip));
                    let tx = rx + 5.0;
                    let ty = ry + (seg.h - font5x7::CELL_H as f64) / 2.0;
                    draw_text_clip(bmp, tx, ty, display, 0xFF243248, Some(clip));
                    // 菜单小三角
                    if let Some(Arg::Literal(a)) = block.borrow().args.get(*arg_index) {
                        if a.arg_type == 'm' || a.arg_type == 'd' {
                            let tx2 = rx + seg.w - 8.0;
                            let ty2 = ry + seg.h / 2.0 - 1.0;
                            fill_rect(bmp, tx2, ty2, 4.0, 1.0, 0xFF66768C, Some(clip));
                            fill_rect(bmp, tx2 + 1.0, ty2 + 1.0, 2.0, 1.0, 0xFF66768C, Some(clip));
                        }
                    }
                }
            }
            SegLayoutKind::ArgBlock { .. } => {
                // 嵌套 reporter 由下面的 args 循环统一递归绘制
            }
        }
    }
    // 嵌套 reporter 参数
    for a in &args {
        if let Arg::Block(n) = a {
            draw_block_tree(bmp, n, off_x, off_y, None, Some(clip));
        }
    }
    if let Some(s) = &s1 {
        draw_block_tree(bmp, s, off_x, off_y, None, Some(clip));
    }
    if let Some(s) = &s2 {
        draw_block_tree(bmp, s, off_x, off_y, None, Some(clip));
    }
    if let Some(n) = &next {
        draw_block_tree(bmp, n, off_x, off_y, None, Some(clip));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block_shape::CMD_SHAPE;

    fn new_editor_app() -> (ScratchApp, EditorState) {
        let mut app = ScratchApp::new();
        app.install_new_project();
        app.set_project_name("EditorTest".to_string());
        app.fix_layout();
        let mut ed = EditorState::new();
        ed.sync_project(&mut app);
        (app, ed)
    }

    #[test]
    fn palette_generates_blocks_for_categories() {
        let (mut app, mut ed) = new_editor_app();
        ed.select_category(&mut app, 1);
        assert!(ed.palette_index_for_op("forward:").is_some());
        let idx = ed.palette_index_for_op("forward:").unwrap();
        let entry = &ed.entries[idx];
        match &entry.kind {
            PaletteEntryKind::Block(b) => {
                assert_eq!(b.borrow().spec, "move %n steps");
                assert_eq!(b.borrow().args.len(), 1);
                assert_eq!(b.borrow().args[0].literal_value().unwrap().to_number(), 10.0);
            }
            _ => panic!("expected block"),
        }
        // 模型层 palette contents 同步
        assert!(!app.scripts_part.palette.contents.children.is_empty());
        // 切换分类刷新
        ed.select_category(&mut app, 8);
        assert!(ed.palette_index_for_op("+").is_some());
        assert!(ed.palette_index_for_op("forward:").is_none());
        // 舞台视图中 Motion 分类使用 stage 专用 category(+100) 的积木
        app.select_sprite(app.stage_pane.clone());
        ed.sync_project(&mut app);
        ed.select_category(&mut app, 1);
        assert!(ed.palette_index_for_op("scrollRight").is_some());
    }

    #[test]
    fn drag_move_block_from_palette_to_scripts_and_export_roundtrip() {
        let (mut app, mut ed) = new_editor_app();
        ed.select_category(&mut app, 1);
        let idx = ed.palette_index_for_op("forward:").unwrap();
        let (rx, ry, rw, rh) = ed.palette_entry_canvas_rect(&app, idx).unwrap();
        let (cx, cy) = (rx + rw / 2.0, ry + rh / 2.0);
        assert_eq!(app.scripts_part.scripts_pane.stacks.len(), 0);
        assert_eq!(ed.mouse_down(&mut app, cx, cy), 0);
        assert!(ed.drag_active());
        // 拖到脚本区空白处
        let target = (SCRIPTS_X + 120.0, SCRIPTS_CTX_Y + 90.0);
        ed.mouse_move(&mut app, target.0, target.1);
        let changed = ed.mouse_up(&mut app, target.0, target.1);
        assert_eq!(changed, 1);
        assert!(!ed.drag_active());
        let sp = &app.scripts_part.scripts_pane;
        assert_eq!(sp.stacks.len(), 1);
        let root = sp.stacks[0].clone();
        {
            let b = root.borrow();
            assert_eq!(b.op, "forward:");
            assert_eq!(b.args[0].literal_value().unwrap().to_number(), 10.0);
            assert_eq!(b.base.shape, CMD_SHAPE);
        }
        // 已写回当前查看对象（Sprite1）
        let viewed = app.viewed_obj().unwrap();
        assert_eq!(viewed.borrow().scripts.len(), 1);
        assert!(Rc::ptr_eq(&viewed.borrow().scripts[0], &root));
        // 导出的 .sb2 中包含该脚本
        let data = crate::project_io::ProjectIO::new().encode_project(&mut app.interp);
        assert!(data.len() > 100);
        let loaded = crate::project_io::ProjectIO::new()
            .decode_project_from_data(&data)
            .expect("decode exported project");
        let sprite = loaded
            .sprites
            .iter()
            .find(|s| s.borrow().obj_name == "Sprite1")
            .unwrap();
        assert_eq!(sprite.borrow().scripts.len(), 1);
        assert_eq!(sprite.borrow().scripts[0].borrow().op, "forward:");
    }

    #[test]
    fn palette_blocks_join_existing_stack_and_move_within_scripts() {
        let (mut app, mut ed) = new_editor_app();
        ed.select_category(&mut app, 1);
        let idx = ed.palette_index_for_op("forward:").unwrap();
        let (rx, ry, rw, rh) = ed.palette_entry_canvas_rect(&app, idx).unwrap();
        ed.mouse_down(&mut app, rx + rw / 2.0, ry + rh / 2.0);
        let (tx, ty) = (SCRIPTS_X + 100.0, SCRIPTS_CTX_Y + 70.0);
        ed.mouse_move(&mut app, tx, ty);
        ed.mouse_up(&mut app, tx, ty);
        assert_eq!(app.scripts_part.scripts_pane.stacks.len(), 1);
        // 再拖一个同分类积木到第一个积木底部附近，应吸附插入 nextBlock
        let idx2 = ed.palette_index_for_op("turnRight:").unwrap();
        let (rx2, ry2, _rw2, _rh2) = ed.palette_entry_canvas_rect(&app, idx2).unwrap();
        // 靠近积木左上角拾取，使目标点（积木原点）吸附到栈底附近
        ed.mouse_down(&mut app, rx2 + 8.0, ry2 + 8.0);
        let root = app.scripts_part.scripts_pane.stacks[0].clone();
        let (gx, gy) = {
            let b = root.borrow();
            let base_next = b.base.next_block_y() as f64;
            (SCRIPTS_X + b.x, SCRIPTS_CTX_Y + b.y + base_next)
        };
        ed.mouse_move(&mut app, gx, gy);
        ed.mouse_up(&mut app, gx, gy);
        assert_eq!(app.scripts_part.scripts_pane.stacks.len(), 1);
        assert!(root.borrow().next_block.is_some());
        assert_eq!(
            root.borrow().next_block.as_ref().unwrap().borrow().op,
            "turnRight:"
        );
        // 拖动现有脚本栈到别处（不应删除/复制）
        let (sx, sy) = {
            let b = root.borrow();
            (SCRIPTS_X + b.x + 20.0, SCRIPTS_CTX_Y + b.y + 10.0)
        };
        ed.mouse_down(&mut app, sx, sy);
        assert!(ed.drag_active());
        ed.mouse_move(&mut app, sx + 60.0, sy + 40.0);
        ed.mouse_up(&mut app, sx + 60.0, sy + 40.0);
        assert_eq!(app.scripts_part.scripts_pane.stacks.len(), 1);
        // 拖到脚本区外（舞台）删除
        let (sx2, sy2) = {
            let b = app.scripts_part.scripts_pane.stacks[0].borrow();
            (SCRIPTS_X + b.x + 20.0, SCRIPTS_CTX_Y + b.y + 10.0)
        };
        ed.mouse_down(&mut app, sx2, sy2);
        ed.mouse_up(&mut app, STAGE_X + 50.0, STAGE_Y + 50.0);
        assert_eq!(app.scripts_part.scripts_pane.stacks.len(), 0);
        assert_eq!(app.viewed_obj().unwrap().borrow().scripts.len(), 0);
    }

    #[test]
    fn category_selector_click_changes_palette() {
        let (mut app, mut ed) = new_editor_app();
        // 点击 Operators 分类项（index 8, 第二列）
        let sel = &app.scripts_part.selector;
        let item = &sel.items[8];
        let cx = PALETTE_X + 2.0 + item.x + item.width / 2.0;
        let cy = PALETTE_Y + 2.0 + item.y + item.height / 2.0;
        let id = item.category_id;
        ed.mouse_down(&mut app, cx, cy);
        assert_eq!(ed.category, id);
        assert!(ed.palette_index_for_op("+").is_some());
        assert_eq!(app.scripts_part.selector.selected_category, id);
    }

    #[test]
    fn render_produces_non_background_pixels_for_stage_and_blocks() {
        let (mut app, mut ed) = new_editor_app();
        ed.select_category(&mut app, 1);
        let bmp = ed.render(&mut app).clone();
        assert_eq!((bmp.width, bmp.height), (EDITOR_W, EDITOR_H));
        // 舞台区域中心是白色舞台背景
        let p = bmp.pixels[(STAGE_Y as usize + 180) * bmp.width as usize + STAGE_X as usize + 240];
        assert_eq!(p & 0xFFFFFF, 0xFFFFFF);
        // 调色板里 Motion 积木含蓝色像素
        let mut blue = 0;
        for y in 120..400 {
            for x in 506..714 {
                let px = bmp.pixels[y * bmp.width as usize + x];
                if px & 0xFF0000 > 0x400000 && px & 0xFF < 0xE0 {
                    blue += 1;
                }
            }
        }
        assert!(blue > 500, "expected blue palette pixels, got {}", blue);
    }
}
