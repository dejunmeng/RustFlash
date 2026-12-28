//! `uiwidgets/ScriptsPane.as` 的 Rust 移植。
//!
//! 脚本编辑区（继承自 `ScrollFrameContents`）：维护当前查看对象的脚本栈、拖放
//! 时的目标点计算（`INSERT_NORMAL/ABOVE/SUB1/SUB2`）、吸附反馈形状以及缩放/清理。
//!
//! # 与 AS3 的布局/显示差异
//! - 原版继承 `Sprite` 显示树，积木是真实子对象；这里用 `stacks: Vec<BlockRef>`
//!   表示当前脚本栈，并在修改后同步 `ScrollFrameContents.children` 供父滚动区计算尺寸。
//! - `feedback_shape` 原版是一个 `BlockShape` 子对象，这里独立保存并同步 `visible`。
//! - 积木参数的显示对象在 AS3 中有各自的本地坐标；这里参数目标点近似为所属积木
//!   的本地原点（`block_local_to_global(..., 0, 0)`），因此同一积木的多个参数
//!   共享目标点。布局宽度/高度来自 `Block.base: BlockShape`。
//! - 坐标换算使用 `contents.x/y` 与 `contents.scale_x/y` 近似 DisplayObject 的
//!   `localToGlobal`/`globalToLocal`（不含父滚动区的平移）。
//!
//! # 保留的原版怪癖
//! - `viewScriptsFor` 会清空子对象（包括构造时加入的 feedbackShape），之后
//!   `prepareToDrag` 才通过 `addFeedbackShape` 重新加入。
//! - `setScale` 同时把 `scaleX`、`scaleY` 设为 `param1`（经临时变量赋值）。
//! - `cleanup` 修改积木坐标后没有调用 `updateSize()`。
//! - `prepareToDrag` 把 `param1.scaleY` 设为 `scaleX` 而不是面板的 `scaleY`。

use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use crate::blocks::block::{assign_parents, Arg, Block, BlockRef};
use crate::blocks::block_shape::{BlockShape, RECT_SHAPE};
use crate::scratch::obj::ObjRef;
use crate::uiwidgets::menu::Menu;
use crate::uiwidgets::scroll_frame_contents::{FrameChild, ScrollFrameContents};
use crate::flash::BitmapData;

pub const INSERT_NORMAL: i32 = 0;
pub const INSERT_ABOVE: i32 = 1;
pub const INSERT_SUB1: i32 = 2;
pub const INSERT_SUB2: i32 = 3;
pub const SCALE_INCR: f64 = 1.431;

/// 拖放目标所指的显示对象（积木本体或某个积木参数）。
#[derive(Clone, Debug)]
pub enum TargetRef {
    /// 积木本体。
    Block(BlockRef),
    /// 参数位置当前嵌套的 reporter 积木。
    ArgBlock { owner: BlockRef, arg_index: usize },
    /// 参数位置当前是字面量 `BlockArg`。
    ArgLiteral { owner: BlockRef, arg_index: usize },
}

impl TargetRef {
    /// 反馈形状复制来源：原版 `copyFeedbackShapeFrom(target, true)` 使用目标的
    /// `base`；参数是 `BlockArg` 时原版也有 `base` 字段，这里退化为所属积木的 base。
    pub fn feedback_base(&self) -> BlockShape {
        match self {
            TargetRef::Block(b) => b.borrow().base.clone(),
            TargetRef::ArgBlock { owner, arg_index } => {
                let ob = owner.borrow();
                match ob.args.get(*arg_index) {
                    Some(Arg::Block(nested)) => nested.borrow().base.clone(),
                    _ => ob.base.clone(),
                }
            }
            TargetRef::ArgLiteral { owner, .. } => owner.borrow().base.clone(),
        }
    }

}

/// 一个候选拖放目标：全局坐标点、目标对象与插入模式。
#[derive(Clone, Debug)]
pub struct DropTarget {
    pub point: (f64, f64),
    pub target: TargetRef,
    pub insert_mode: i32,
}

/// 脚本编辑面板。
pub struct ScriptsPane {
    pub contents: ScrollFrameContents,
    /// 原版 `app:Scratch`；当前顶层未移植，用可选标识代替。
    pub app: Option<String>,
    pub viewed_obj: Option<ObjRef>,
    /// 当前显示在面板中的脚本栈（对应原版 Block 类型子对象）。
    pub stacks: Vec<BlockRef>,
    pub possible_targets: Vec<DropTarget>,
    pub nearest_target: Option<DropTarget>,
    pub feedback_shape: Option<BlockShape>,
    pub save_needed_calls: u32,
    pub palette_update_calls: u32,
    pub last_menu: Option<Menu>,
}

impl ScriptsPane {
    pub fn new() -> Self {
        let mut contents = ScrollFrameContents::new();
        contents.v_extra = 40.0;
        contents.h_extra = 40.0;
        let mut p = ScriptsPane {
            contents,
            app: None,
            viewed_obj: None,
            stacks: Vec::new(),
            possible_targets: Vec::new(),
            nearest_target: None,
            feedback_shape: None,
            save_needed_calls: 0,
            palette_update_calls: 0,
            last_menu: None,
        };
        p.create_texture();
        p.add_feedback_shape();
        p
    }

    /// 原版 `createTexture()`：23×23 像素图案位图（底色 0xD7D7D7，
    /// 十字与角落点 0xCBCBCB，中心点 0xC8C8C8）。`BitmapData.setPixel` 在不透明位图上
    /// 保持 alpha=255，这里按 ARGB 存储。
    fn create_texture(&mut self) {
        let fill = 0xFFD7D7D7u32;
        let c2 = 0xFFCBCBCBu32;
        let c3 = 0xFFC8C8C8u32;
        let w = 23usize;
        let h = 23usize;
        let mut pixels = vec![fill; w * h];
        let mut set = |x: usize, y: usize, c: u32| {
            pixels[y * w + x] = c;
        };
        set(11, 0, c2);
        set(10, 1, c2);
        set(11, 1, c3);
        set(12, 1, c2);
        set(11, 2, c2);
        set(0, 11, c2);
        set(1, 10, c2);
        set(1, 11, c3);
        set(1, 12, c2);
        set(2, 11, c2);
        let mut data = BitmapData::new(w as u32, h as u32);
        data.pixels = pixels;
        self.contents.texture = Some(data);
    }

    /// 原版 `addFeedbackShape()`：创建（或重置）隐藏的 10×10 反馈块。
    pub fn add_feedback_shape(&mut self) {
        let fb = self.feedback_shape.get_or_insert_with(|| {
            BlockShape::new(RECT_SHAPE, 0xFFFFFF)
        });
        fb.set_width_and_top_height(10, 10, false);
        fb.visible = false;
    }

    pub fn hide_feedback_shape(&mut self) {
        if let Some(fb) = self.feedback_shape.as_mut() {
            fb.visible = false;
        }
    }

    // ---- 坐标系近似 ----

    fn local_to_global_xy(&self, lx: f64, ly: f64) -> (f64, f64) {
        let sx = self.contents.scale_x;
        let sy = self.contents.scale_y;
        (
            self.contents.x + lx * sx,
            self.contents.y + ly * sy,
        )
    }

    fn global_to_local_xy(&self, gx: f64, gy: f64) -> (f64, f64) {
        let sx = if self.contents.scale_x == 0.0 {
            1.0
        } else {
            self.contents.scale_x
        };
        let sy = if self.contents.scale_y == 0.0 {
            1.0
        } else {
            self.contents.scale_y
        };
        ((gx - self.contents.x) / sx, (gy - self.contents.y) / sy)
    }

    fn block_local_to_global(&self, block: &BlockRef, lx: f64, ly: f64) -> (f64, f64) {
        let br = block.borrow();
        self.local_to_global_xy(br.x + lx, br.y + ly)
    }

    /// 原版 `updateSize()`（继承自 ScrollFrameContents）：同步栈列表为子对象矩形，
    /// 再执行父级尺寸计算。注意原版的 feedbackShape 也可能作为子对象参与边界计算，
    /// 这里只同步脚本栈（隐藏反馈块不改变滚动尺寸）。
    pub fn update_size(&mut self) {
        let mut children = Vec::new();
        for (i, st) in self.stacks.iter().enumerate() {
            let br = st.borrow();
            children.push(FrameChild {
                name: format!("block{}", i),
                x: br.x,
                y: br.y,
                width: br.width(),
                height: br.height(),
                visible: br.visible,
            });
        }
        self.contents.children = children;
        self.contents.update_size();
    }

    pub fn all_stacks(&self) -> Vec<BlockRef> {
        self.stacks.clone()
    }

    /// 设置面板缩放（0..6 夹紧，最小 1/6）。
    pub fn set_scale(&mut self, param: f64) {
        let mut p = param;
        if p > 6.0 {
            p = 6.0;
        }
        if p < 1.0 / 6.0 {
            p = 1.0 / 6.0;
        }
        self.contents.scale_y = p;
        self.contents.scale_x = p;
        self.update_size();
    }

    pub fn bigger(&mut self) {
        let s = self.contents.scale_x * SCALE_INCR;
        self.set_scale(s);
    }

    pub fn smaller(&mut self) {
        let s = self.contents.scale_x / SCALE_INCR;
        self.set_scale(s);
    }

    pub fn normal(&mut self) {
        self.set_scale(1.0);
    }

    /// 原版 `handleTool(param1:String)`。
    pub fn handle_tool(&mut self, tool: &str) {
        if tool == "grow" {
            self.bigger();
        } else if tool == "shrink" {
            self.smaller();
        }
    }

    /// 原版 `handleDrop(param1:*)`：把拖入的积木落到面板；`procDef` 触发调色板更新。
    pub fn handle_drop(&mut self, block: Option<BlockRef>) -> bool {
        let block = match block {
            Some(b) => b,
            None => return false,
        };
        let is_proc = block.borrow().op == crate::specs::PROCEDURE_DEF;
        self.block_dropped(block);
        if is_proc {
            self.palette_update_calls += 1;
        }
        true
    }

    /// 原版 `viewScriptsFor(param1:ScratchObj)`。
    pub fn view_scripts_for(&mut self, obj: &ObjRef) {
        self.save_scripts(false);
        self.stacks.clear();
        self.viewed_obj = Some(obj.clone());
        let scripts = obj.borrow().scripts.clone();
        for b in scripts {
            b.borrow_mut().cache_as_bitmap = true;
            assign_parents(&b);
            self.stacks.push(b);
        }
        self.update_size();
        self.contents.y = 0.0;
        self.contents.x = 0.0;
    }

    /// 对应 `viewScriptsFor(null)`：保存当前脚本并清空显示。
    ///
    /// 原版允许传 `null` 表示"不再显示任何对象的脚本"；Rust 版
    /// [`Self::view_scripts_for`] 只接受 `&ObjRef`，这里补上清空入口。
    pub fn clear_view(&mut self) {
        self.save_scripts(false);
        self.stacks.clear();
        self.viewed_obj = None;
        self.update_size();
        self.contents.x = 0.0;
        self.contents.y = 0.0;
    }

    /// 原版 `saveScripts(param1:Boolean)`。
    pub fn save_scripts(&mut self, save_needed: bool) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        obj.borrow_mut().scripts = self.stacks.clone();
        if save_needed {
            self.save_needed_calls += 1;
        }
    }

    /// 原版 `menu()`：返回脚本区缩放/清理菜单（回调以动作名记录在 `function_calls`）。
    pub fn menu(&mut self) -> Menu {
        let mut m = Menu::with_defaults(None);
        m.add_callback_item("bigger", "bigger", true);
        m.add_callback_item("normal size", "normal", true);
        m.add_callback_item("smaller", "smaller", true);
        m.add_line();
        m.add_callback_item("cleanup", "cleanup", true);
        self.last_menu = Some(m.clone());
        m
    }

    /// 映射菜单回调动作（`bigger`/`normal`/`smaller`/`cleanup`）。
    pub fn perform_menu_action(&mut self, action: &str) -> bool {
        match action {
            "bigger" => self.bigger(),
            "normal" => self.normal(),
            "smaller" => self.smaller(),
            "cleanup" => self.cleanup(),
            _ => return false,
        }
        true
    }

    // ---- 拖放目标 ----

    /// 原版 `reporterAllowedInStack`（私有，恒为 true）。
    pub fn reporter_allowed_in_stack(&self, _block: &BlockRef, _stack: &BlockRef) -> bool {
        true
    }

    /// 原版 `prepareToDrag(param1:Block)`。
    pub fn prepare_to_drag(&mut self, block: &BlockRef) {
        self.find_targets_for(block);
        self.nearest_target = None;
        let sx = self.contents.scale_x;
        {
            let mut b = block.borrow_mut();
            b.scale_y = sx;
            b.scale_x = sx;
        }
        self.add_feedback_shape();
    }

    /// 原版 `draggingDone()`。
    pub fn dragging_done(&mut self) {
        self.hide_feedback_shape();
        self.possible_targets.clear();
        self.nearest_target = None;
    }

    /// 原版 `findTargetsFor(param1:Block)`：收集所有可放置目标。
    pub fn find_targets_for(&mut self, block: &BlockRef) {
        self.possible_targets.clear();
        let (is_reporter, is_hat, block_h) = {
            let b = block.borrow();
            (b.is_reporter, b.is_hat, b.height())
        };
        let is_terminal = Block::bottom_block(block).borrow().is_terminal;
        let stacks = self.stacks.clone();
        for stack in stacks {
            if is_reporter {
                if self.reporter_allowed_in_stack(block, &stack) {
                    self.find_reporter_targets_in(&stack);
                }
            } else if !stack.borrow().is_reporter {
                let stack_is_hat = stack.borrow().is_hat;
                if !is_terminal && !stack_is_hat {
                    let point = self.block_local_to_global(&stack, 0.0, -(block_h - 3.0));
                    self.possible_targets.push(DropTarget {
                        point,
                        target: TargetRef::Block(stack.clone()),
                        insert_mode: INSERT_ABOVE,
                    });
                }
                if !is_hat {
                    self.find_command_targets_in(&stack, is_terminal);
                }
            }
        }
    }

    /// 原版 `findCommandTargetsIn(param1:Block, param2:Boolean)`。
    pub fn find_command_targets_in(&mut self, start: &BlockRef, is_terminal_flag: bool) {
        let mut cur = Some(start.clone());
        while let Some(b) = cur {
            let (next, sub1, sub2, is_term, base_next_y, can1, can2, s1y, s2y) = {
                let br = b.borrow();
                (
                    br.next_block.clone(),
                    br.sub_stack1.clone(),
                    br.sub_stack2.clone(),
                    br.is_terminal,
                    br.base.next_block_y(),
                    br.base.can_have_substack1(),
                    br.base.can_have_substack2(),
                    br.base.substack1y(),
                    br.base.substack2y(),
                )
            };
            if !is_term && (!is_terminal_flag || next.is_none()) {
                let point = self.block_local_to_global(&b, 0.0, base_next_y as f64 - 3.0);
                self.possible_targets.push(DropTarget {
                    point,
                    target: TargetRef::Block(b.clone()),
                    insert_mode: INSERT_NORMAL,
                });
            }
            if can1 {
                let point = self.block_local_to_global(&b, 15.0, s1y as f64);
                self.possible_targets.push(DropTarget {
                    point,
                    target: TargetRef::Block(b.clone()),
                    insert_mode: INSERT_SUB1,
                });
            }
            if can2 {
                let point = self.block_local_to_global(&b, 15.0, s2y as f64);
                self.possible_targets.push(DropTarget {
                    point,
                    target: TargetRef::Block(b.clone()),
                    insert_mode: INSERT_SUB2,
                });
            }
            if let Some(s1) = sub1 {
                self.find_command_targets_in(&s1, is_terminal_flag);
            }
            if let Some(s2) = sub2 {
                self.find_command_targets_in(&s2, is_terminal_flag);
            }
            cur = next;
        }
    }

    /// 原版 `findReporterTargetsIn(param1:Block)`：遍历参数、子栈与 nextBlock。
    pub fn find_reporter_targets_in(&mut self, start: &BlockRef) {
        let mut cur = Some(start.clone());
        while let Some(b) = cur {
            let (args, next, sub1, sub2, arg_offsets) = {
                let br = b.borrow();
                let args: Vec<(usize, Option<BlockRef>)> = br
                    .args
                    .iter()
                    .enumerate()
                    .map(|(i, arg)| match arg {
                        Arg::Block(nested) => (i, Some(nested.clone())),
                        Arg::Literal(_) => (i, None),
                    })
                    .collect();
                (
                    args,
                    br.next_block.clone(),
                    br.sub_stack1.clone(),
                    br.sub_stack2.clone(),
                    br.arg_offsets.clone(),
                )
            };
            for (idx, nested) in args {
                let (ox, oy) = arg_offsets
                    .get(idx)
                    .copied()
                    .unwrap_or((0.0, 0.0));
                let point = self.block_local_to_global(&b, ox, oy);
                let target = match &nested {
                    Some(_n) => TargetRef::ArgBlock {
                        owner: b.clone(),
                        arg_index: idx,
                    },
                    None => TargetRef::ArgLiteral {
                        owner: b.clone(),
                        arg_index: idx,
                    },
                };
                self.possible_targets.push(DropTarget {
                    point,
                    target,
                    insert_mode: INSERT_NORMAL,
                });
                if let Some(n) = nested {
                    self.find_reporter_targets_in(&n);
                }
            }
            if let Some(s1) = sub1 {
                self.find_reporter_targets_in(&s1);
            }
            if let Some(s2) = sub2 {
                self.find_reporter_targets_in(&s2);
            }
            cur = next;
        }
    }

    /// 原版 `nearestTargetForBlockIn(param1:Block, param2:Array)`：阈值 reporter=15、
    /// 其它=25，仅考虑 `dropCompatible` 的目标。
    pub fn nearest_target_for_block_in(
        &self,
        block: &BlockRef,
        targets: &[DropTarget],
    ) -> Option<DropTarget> {
        let (bx, by, is_reporter) = {
            let b = block.borrow();
            (b.x, b.y, b.is_reporter)
        };
        let max_dist = if is_reporter { 15.0 } else { 25.0 };
        let mut best = 100000.0f64;
        let mut nearest: Option<DropTarget> = None;
        // 原版还计算了第二个点 (x, y + height - 3) 但从未使用；保留该形状。
        let _unused_bottom = (bx, by + block.borrow().height() - 3.0);
        for t in targets {
            let dx = bx - t.point.0;
            let dy = by - t.point.1;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < best && dist < max_dist && self.drop_compatible(block, t) {
                best = dist;
                nearest = Some(t.clone());
            }
        }
        if best < max_dist {
            nearest
        } else {
            None
        }
    }

    /// 原版 `dropCompatible(param1:Block, param2:Array)`。
    pub fn drop_compatible(&self, block: &BlockRef, target: &DropTarget) -> bool {
        let br = block.borrow();
        if !br.is_reporter {
            return true;
        }
        // 目标显示对象如果是 Block，检查嵌入过程帽/参数声明；BlockArg 不检查。
        match &target.target {
            TargetRef::Block(tb) => {
                let tb = tb.borrow();
                if tb.is_embedded_in_proc_hat() || tb.is_embedded_parameter() {
                    return false;
                }
            }
            TargetRef::ArgBlock { owner, arg_index } => {
                if let Some(Arg::Block(nested)) = owner.borrow().args.get(*arg_index) {
                    let nb = nested.borrow();
                    if nb.is_embedded_in_proc_hat() || nb.is_embedded_parameter() {
                        return false;
                    }
                }
            }
            TargetRef::ArgLiteral { .. } => {}
        }
        // 目标类型/菜单名提取。
        let (target_type, owner_kind, menu_name) = match &target.target {
            TargetRef::Block(tb) => {
                let t = tb.borrow();
                (t.kind.clone(), None, None)
            }
            TargetRef::ArgBlock { owner, arg_index } => {
                let ob = owner.borrow();
                let kind = ob.kind.clone();
                match ob.args.get(*arg_index) {
                    Some(Arg::Block(n)) => (n.borrow().kind.clone(), Some(kind), None),
                    _ => (" ".to_string(), Some(kind), None),
                }
            }
            TargetRef::ArgLiteral { owner, arg_index } => {
                let ob = owner.borrow();
                let kind = ob.kind.clone();
                match ob.args.get(*arg_index) {
                    Some(Arg::Literal(a)) => {
                        (a.arg_type.to_string(), Some(kind), Some(a.menu_name.clone()))
                    }
                    _ => (" ".to_string(), Some(kind), None),
                }
            }
        };
        if target_type == "m" {
            if owner_kind.as_deref() == Some("h") {
                return false;
            }
            const MENUS: [&str; 8] = [
                "broadcast",
                "costume",
                "scene",
                "sound",
                "spriteOnly",
                "spriteOrMouse",
                "spriteOrStage",
                "touching",
            ];
            return menu_name
                .as_deref()
                .map(|n| MENUS.contains(&n))
                .unwrap_or(false);
        }
        if target_type == "b" {
            return br.kind == "b";
        }
        true
    }

    /// 原版 `updateFeedbackFor(param1:Block)`：更新吸附目标并显示/定位反馈形状。
    pub fn update_feedback_for(&mut self, block: &BlockRef) {
        let nearest = self.nearest_target_for_block_in(block, &self.possible_targets);
        if let Some(t) = &nearest {
            let (lx, ly) = self.global_to_local_xy(t.point.0, t.point.1);
            if self.feedback_shape.is_none() {
                self.add_feedback_shape();
            }
            let is_reporter = block.borrow().is_reporter;
            if is_reporter {
                let src = t.target.feedback_base();
                if let Some(fb) = self.feedback_shape.as_mut() {
                    fb.x = lx;
                    fb.y = ly;
                    fb.visible = true;
                    fb.copy_feedback_shape_from(&src, true);
                }
            } else {
                let src = block.borrow().base.clone();
                if let Some(fb) = self.feedback_shape.as_mut() {
                    fb.x = lx;
                    fb.y = ly;
                    fb.visible = true;
                    fb.copy_feedback_shape_from(&src, false);
                }
            }
        } else {
            self.hide_feedback_shape();
        }
        self.nearest_target = nearest;
    }

    /// 原版 `blockDropped(param1:Block)`：落块、替换参数/插入栈并保存。
    pub fn block_dropped(&mut self, block: BlockRef) {
        let (gx, gy) = {
            let b = block.borrow();
            (b.x, b.y)
        };
        let (lx, ly) = self.global_to_local_xy(gx, gy);
        {
            let mut b = block.borrow_mut();
            b.x = lx;
            b.y = ly;
            b.scale_x = 1.0;
            b.scale_y = 1.0;
        }
        let nearest = self.nearest_target.clone();
        if nearest.is_none() {
            block.borrow_mut().cache_as_bitmap = true;
            self.stacks.push(block.clone());
            assign_parents(&block);
        } else {
            block.borrow_mut().cache_as_bitmap = false;
            let is_reporter = block.borrow().is_reporter;
            if is_reporter {
                if let Some(t) = nearest {
                    if let TargetRef::ArgLiteral { owner, arg_index }
                    | TargetRef::ArgBlock { owner, arg_index } = t.target
                    {
                        let displaced = {
                            let mut ob = owner.borrow_mut();
                            if arg_index < ob.args.len() {
                                let old = std::mem::replace(
                                    &mut ob.args[arg_index],
                                    Arg::Block(block.clone()),
                                );
                                match old {
                                    Arg::Block(old_block) => Some(old_block),
                                    Arg::Literal(_) => None,
                                }
                            } else {
                                None
                            }
                        };
                        assign_parents(&owner);
                        if let Some(old_block) = displaced {
                            // 原版 replaceArgWithBlock 把旧 Block 移回 ScriptsPane，
                            // 放在 owningBlock 右侧 (width+5, 垂直居中)。
                            let (ox, oy) = {
                                let ob = owner.borrow();
                                let oh = old_block.borrow().height();
                                (ob.x + ob.width() + 5.0, ob.y + (ob.height() - oh) / 2.0)
                            };
                            {
                                let mut old = old_block.borrow_mut();
                                old.x = ox;
                                old.y = oy;
                                old.parent = None;
                            }
                            self.stacks.push(old_block.clone());
                            assign_parents(&old_block);
                        }
                    }
                }
            } else if let Some(t) = nearest {
                match (t.insert_mode, t.target) {
                    (INSERT_NORMAL, TargetRef::Block(owner)) => {
                        owner.borrow_mut().insert_block(block.clone());
                        assign_parents(&owner);
                    }
                    (INSERT_ABOVE, TargetRef::Block(target_block)) => {
                        if let Some(idx) =
                            self.stacks.iter().position(|s| Rc::ptr_eq(s, &target_block))
                        {
                            let (tx, ty) = {
                                let tb = target_block.borrow();
                                (tb.x, tb.y)
                            };
                            let bh = block.borrow().height();
                            // 原版 insertBlockAbove：dropped.x = target.x；
                            // dropped.y = target.y - dropped.height + NotchDepth(3)。
                            {
                                let mut b = block.borrow_mut();
                                b.x = tx;
                                b.y = ty - bh + 3.0;
                            }
                            let bottom = Block::bottom_block(&block);
                            bottom.borrow_mut().insert_block(target_block.clone());
                            self.stacks[idx] = block.clone();
                            assign_parents(&block);
                        } else {
                            self.stacks.push(block.clone());
                            assign_parents(&block);
                        }
                    }
                    (INSERT_SUB1, TargetRef::Block(owner)) => {
                        owner.borrow_mut().insert_block_sub1(block.clone());
                        assign_parents(&owner);
                    }
                    (INSERT_SUB2, TargetRef::Block(owner)) => {
                        owner.borrow_mut().insert_block_sub2(block.clone());
                        assign_parents(&owner);
                    }
                    _ => {
                        self.stacks.push(block.clone());
                        assign_parents(&block);
                    }
                }
            }
        }
        self.save_scripts(true);
        self.update_size();
    }

    /// 原版 `cleanup()`：把脚本栈按 x 排序后分列排布（列内按 y 排序）。
    /// 保留原版行为：不调用 `updateSize()`。
    pub fn cleanup(&mut self) {
        let ten = 10.0f64;
        self.stacks.sort_by(|a, b| {
            a.borrow()
                .x
                .partial_cmp(&b.borrow().x)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let sorted = self.stacks.clone();
        let mut columns: Vec<Vec<BlockRef>> = Vec::new();
        for stack in sorted {
            let mut placed = false;
            for col in &mut columns {
                let fits = col.iter().all(|other| {
                    let (sy, sh, oy, oh) = {
                        let sb = stack.borrow();
                        let ob = other.borrow();
                        (sb.y, sb.height(), ob.y, ob.height())
                    };
                    let sb = stack.borrow();
                    let _ = sb;
                    // 原版：other.y > stack.y + stack.height ||
                    //       other.y + other.height < stack.y
                    !(oy > sy + sh || oy + oh < sy)
                });
                if fits {
                    col.push(stack.clone());
                    placed = true;
                    break;
                }
            }
            if !placed {
                columns.push(vec![stack]);
            }
        }
        let mut widths: Vec<f64> = Vec::new();
        for col in &mut columns {
            col.sort_by(|a, b| {
                a.borrow()
                    .y
                    .partial_cmp(&b.borrow().y)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let mut w = 0.0f64;
            for b in col.iter() {
                w = w.max(b.borrow().width());
            }
            widths.push(w);
        }
        let mut loc5 = ten;
        for (ci, col) in columns.iter().enumerate() {
            let mut loc8 = ten;
            for b in col {
                {
                    let mut bm = b.borrow_mut();
                    bm.x = loc5;
                    bm.y = loc8;
                }
                loc8 += b.borrow().height() + ten;
            }
            loc5 += widths[ci] + ten;
        }
    }
}

impl Default for ScriptsPane {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for ScriptsPane {
    type Target = ScrollFrameContents;
    fn deref(&self) -> &Self::Target {
        &self.contents
    }
}

impl DerefMut for ScriptsPane {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.contents
    }
}

// 让 `Rc<RefCell<Block>>` 在文档/调试中可比较。
#[allow(dead_code)]
fn _weak_ptr_eq(a: &BlockRef, b: &BlockRef) -> bool {
    Rc::ptr_eq(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block::Shape;
    use std::cell::RefCell;
    use crate::scratch::obj::ScratchObj;
    use crate::value::Value;

    fn make_stack(kind: &str, spec: &str, op: &str, x: f64, y: f64, w: i32, h: i32) -> BlockRef {
        let mut b = Block::new(spec, kind, 0x4A6CD4, op);
        b.x = x;
        b.y = y;
        b.set_base_size(w, h);
        Rc::new(RefCell::new(b))
    }

    #[test]
    fn constructor_texture_feedback_and_view_save() {
        let mut pane = ScriptsPane::new();
        assert_eq!(pane.contents.h_extra, 40.0);
        assert_eq!(pane.contents.v_extra, 40.0);
        let tex = pane.contents.texture.as_ref().expect("texture");
        assert_eq!((tex.width, tex.height), (23, 23));
        assert_eq!(tex.pixels[0], 0xFFD7D7D7);
        assert_eq!(tex.pixels[11], 0xFFCBCBCB);
        assert_eq!(tex.pixels[1 * 23 + 11], 0xFFC8C8C8);
        // feedbackShape 构造后为隐藏 10x10
        let fb = pane.feedback_shape.as_ref().unwrap();
        assert!(!fb.visible);
        assert_eq!((fb.w, fb.top_h), (10, 10));

        // viewScriptsFor：保存到 viewedObj、清空并装载
        let obj = ScratchObj::new_sprite("Sprite1");
        let s1 = make_stack(" ", "move (10) steps", "forward:", 12.0, 20.0, 80, 22);
        obj.borrow_mut().scripts.push(s1.clone());
        pane.view_scripts_for(&obj);
        assert_eq!(pane.stacks.len(), 1);
        assert!(pane.stacks[0].borrow().cache_as_bitmap);
        assert_eq!(pane.contents.x, 0.0);
        assert_eq!(pane.contents.y, 0.0);

        // 修改后 saveScripts(true) 写回并计数
        pane.stacks.clear();
        pane.save_scripts(true);
        assert_eq!(obj.borrow().scripts.len(), 0);
        assert_eq!(pane.save_needed_calls, 1);
    }

    #[test]
    fn targets_for_command_and_insert_normal_sub1() {
        let mut pane = ScriptsPane::new();
        let repeat = make_stack("c", "repeat (10)", "doRepeat", 10.0, 10.0, 100, 22);
        let target = make_stack(" ", "move (10) steps", "forward:", 10.0, 80.0, 80, 22);
        pane.stacks.push(repeat.clone());
        pane.stacks.push(target.clone());

        let drop = make_stack(" ", "say []", "say:", 20.0, 20.0, 70, 22);
        let view_obj = ScratchObj::new_sprite("Sprite2");
        pane.viewed_obj = Some(view_obj);
        pane.prepare_to_drag(&drop);
        // 应有：repeat 上方(ABOVE)、repeat 内(NORMAL)、repeat 子栈1(SUB1)；
        // target 上方(ABOVE)、target 内(NORMAL)；drop 不是 hat 所以可入子栈
        let modes: Vec<i32> = pane.possible_targets.iter().map(|t| t.insert_mode).collect();
        assert!(modes.contains(&INSERT_ABOVE));
        assert!(modes.contains(&INSERT_NORMAL));
        assert!(modes.contains(&INSERT_SUB1));
        assert!(!modes.contains(&INSERT_SUB2));

        // 把 drop 吸附到 repeat 子栈1 目标（(10+15,10+substack1y)）附近
        let s1y = repeat.borrow().base.substack1y() as f64;
        let global = pane.block_local_to_global(&repeat, 15.0, s1y);
        {
            let mut db = drop.borrow_mut();
            db.x = global.0;
            db.y = global.1;
        }
        pane.update_feedback_for(&drop);
        assert!(pane.nearest_target.is_some());
        assert_eq!(pane.nearest_target.as_ref().unwrap().insert_mode, INSERT_SUB1);
        assert!(pane.feedback_shape.as_ref().unwrap().visible);

        pane.block_dropped(drop.clone());
        assert!(repeat.borrow().sub_stack1.is_some());
        assert!(Rc::ptr_eq(
            repeat.borrow().sub_stack1.as_ref().unwrap(),
            &drop
        ));
        assert_eq!(pane.stacks.len(), 2); // drop 不在根栈列表
        assert!(pane.save_needed_calls >= 1);
    }

    #[test]
    fn insert_above_and_cleanup_and_scale() {
        let mut pane = ScriptsPane::new();
        let a = make_stack(" ", "say []", "say:", 30.0, 70.0, 80, 22);
        let b = make_stack(" ", "say []", "say:", 10.0, 10.0, 50, 22);
        pane.stacks.push(a.clone());
        pane.stacks.push(b.clone());
        let drop = make_stack(" ", "wait (1) secs", "wait:elapsed:from:", 30.0, 30.0, 90, 22);
        pane.prepare_to_drag(&drop);
        // 吸附到 a 上方
        let p = pane.block_local_to_global(&a, 0.0, -(drop.borrow().height() - 3.0));
        {
            let mut db = drop.borrow_mut();
            db.x = p.0;
            db.y = p.1;
        }
        pane.update_feedback_for(&drop);
        assert_eq!(
            pane.nearest_target.as_ref().map(|t| t.insert_mode),
            Some(INSERT_ABOVE)
        );
        pane.block_dropped(drop.clone());
        // drop 成为新根栈，a 接到 drop 后面
        assert!(pane.stacks.iter().any(|s| Rc::ptr_eq(s, &drop)));
        // 根列表第 0 项被替换为 drop；drop 链尾接 a
        assert!(Rc::ptr_eq(&drop, &pane.stacks[0]));
        let a2 = pane.stacks[0].borrow().next_block.clone().unwrap();
        assert!(Rc::ptr_eq(&a2, &a));
        assert!(a.borrow().next_block.is_none());

        // cleanup：按 x 排序分列（b.x=50? b 10, drop 30）→ b 列、drop 列
        pane.stacks[0].borrow_mut().x = 100.0;
        pane.stacks[1].borrow_mut().x = 20.0;
        pane.cleanup();
        assert_eq!(pane.stacks[0].borrow().x, 10.0);
        assert_eq!(pane.stacks[1].borrow().x, 10.0 + pane.stacks[0].borrow().width() + 10.0);
        assert_eq!(pane.stacks[0].borrow().y, 10.0);

        // 缩放夹紧
        pane.set_scale(100.0);
        assert_eq!(pane.contents.scale_x, 6.0);
        assert_eq!(pane.contents.scale_y, 6.0);
        pane.set_scale(0.001);
        assert!((pane.contents.scale_x - 1.0 / 6.0).abs() < 1e-9);
    }

    #[test]
    fn reporter_drop_replaces_arg_and_drop_compatible() {
        let mut pane = ScriptsPane::new();
        let mut owner = Block::new("set [x] to (10)", " ", 0x4A6CD4, "setVar:to:");
        owner.set_base_size(140, 22);
        owner.set_arg_value(0, Value::from("x"));
        owner.set_arg_value(1, Value::from("10"));
        let owner = Rc::new(RefCell::new(owner));
        pane.stacks.push(owner.clone());

        // reporter 拖入：4 个参数目标（x 字面量 + 10 字面量）? spec 参数占位为 2
        let rep = make_stack("r", "((1) + (2))", "add", 0.0, 0.0, 60, 20);
        pane.prepare_to_drag(&rep);
        assert_eq!(pane.possible_targets.len(), 2);
        // 距离阈值：reporter=15；放在 owner 原点
        pane.nearest_target = None;
        pane.update_feedback_for(&rep);
        assert!(pane.nearest_target.is_some());
        assert!(pane.feedback_shape.as_ref().unwrap().visible);
        let color_before = pane.feedback_shape.as_ref().unwrap().color;

        // drop 到参数 [1]（值 10）位置；由于目标点相同，nearest 取第一个参数（值 x）
        pane.block_dropped(rep.clone());
        let ob = owner.borrow();
        assert!(matches!(ob.args[0], Arg::Block(_)));
        assert!(!pane.stacks.iter().any(|s| Rc::ptr_eq(s, &rep)));
        drop(ob);
        // 反馈形状复制：reporter 复制目标的 base（这里 owner 的 color 置 37887）
        assert_ne!(color_before, 0);

        // Boolean reporter 只能放入 "b" 类型参数
        let mut cond = Block::new("if %b", "e", 0x4A6CD4, "doIf");
        cond.set_base_size(100, 22);
        let cond = Rc::new(RefCell::new(cond));
        pane.stacks.clear();
        pane.stacks.push(cond.clone());
        let btarget = DropTarget {
            point: (0.0, 0.0),
            target: TargetRef::ArgLiteral {
                owner: cond.clone(),
                arg_index: 0,
            },
            insert_mode: INSERT_NORMAL,
        };
        let num_rep = make_stack("r", "(1)", "getParam", 0.0, 0.0, 40, 20);
        let bool_rep = make_stack("b", "<>", "not", 0.0, 0.0, 40, 20);
        // doIf spec "if %b" 解析出的参数类型是 'b'
        assert!(!pane.drop_compatible(&num_rep, &btarget));
        assert!(pane.drop_compatible(&bool_rep, &btarget));
        let _: Shape = Shape::Cmd;
    }

    #[test]
    fn menu_tool_and_handle_drop_proc_updates_palette() {
        let mut pane = ScriptsPane::new();
        let m = pane.menu();
        assert_eq!(m.all_items.len(), 5); // 4 项 + 1 分隔线
        assert!(pane.perform_menu_action("bigger"));
        assert!((pane.contents.scale_x - SCALE_INCR).abs() < 1e-9);
        assert!(pane.perform_menu_action("normal"));
        assert_eq!(pane.contents.scale_x, 1.0);
        assert!(pane.perform_menu_action("smaller"));
        assert!((pane.contents.scale_x - 1.0 / SCALE_INCR).abs() < 1e-9);
        pane.handle_tool("grow");
        assert!(pane.contents.scale_x > 1.0 / SCALE_INCR);

        let mut proc = Block::new("define test", "p", 0x4A6CD4, "procDef");
        proc.set_base_size(100, 22);
        let proc = Rc::new(RefCell::new(proc));
        assert!(pane.handle_drop(Some(proc)));
        assert_eq!(pane.palette_update_calls, 1);
        assert!(!pane.handle_drop(None));
    }
}
