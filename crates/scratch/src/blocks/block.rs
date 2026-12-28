//! `Block.as` / `BlockShape.as` 的形状与树结构部分。

use crate::blocks::BlockArg;
use crate::blocks::block_shape::{
    BlockShape, BOOLEAN_SHAPE, CMD_OUTLINE_SHAPE, CMD_SHAPE, FINAL_CMD_SHAPE, FINAL_LOOP_SHAPE,
    HAT_SHAPE, IF_ELSE_SHAPE, LOOP_SHAPE, NUMBER_SHAPE, PROC_HAT_SHAPE, RECT_SHAPE,
};
use crate::specs;
use crate::value::Value;
use std::cell::Cell;
use std::rc::{Rc, Weak};

pub type BlockRef = Rc<std::cell::RefCell<Block>>;

/// 积木参数：字面量（BlockArg）或嵌套 reporter 积木。
#[derive(Clone, Debug)]
pub enum Arg {
    Literal(BlockArg),
    Block(BlockRef),
}

impl Arg {
    pub fn as_literal(&self) -> Option<&BlockArg> {
        match self {
            Arg::Literal(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_block(&self) -> Option<&BlockRef> {
        match self {
            Arg::Block(b) => Some(b),
            _ => None,
        }
    }
    /// 菜单/字面量 argValue；嵌套积木返回 None（由解释器求值）。
    pub fn literal_value(&self) -> Option<Value> {
        match self {
            Arg::Literal(a) => Some(a.arg_value.clone()),
            Arg::Block(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Rect = 1,
    Boolean = 2,
    Number = 3,
    Cmd = 4,
    FinalCmd = 5,
    CmdOutline = 6,
    Hat = 7,
    ProcHat = 8,
    Loop = 9,
    FinalLoop = 10,
    IfElse = 11,
}

impl Shape {
    pub fn from_kind(kind: &str) -> Shape {
        match kind {
            "b" => Shape::Boolean,
            "r" => Shape::Number,
            "h" => Shape::Hat,
            "c" => Shape::Loop,
            "cf" => Shape::FinalLoop,
            "e" => Shape::IfElse,
            "f" => Shape::FinalCmd,
            "o" => Shape::CmdOutline,
            "p" => Shape::ProcHat,
            _ => Shape::Cmd,
        }
    }
    pub fn can_have_substack1(self) -> bool {
        matches!(self, Shape::Loop | Shape::FinalLoop | Shape::IfElse)
    }
    pub fn can_have_substack2(self) -> bool {
        self == Shape::IfElse
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub spec: String,
    pub op: String,
    /// 原版 `type` 字符（`" "`/`"r"`/`"b"`/`"c"`/`"e"`/`"h"`...）。
    pub kind: String,
    pub color: i32,
    pub args: Vec<Arg>,
    pub default_arg_values: Vec<Value>,
    pub parameter_names: Vec<String>,
    pub warp_proc_flag: bool,
    pub right_to_left: bool,
    pub is_hat: bool,
    pub is_reporter: bool,
    pub is_terminal: bool,
    pub parameter_index: Cell<i32>,
    pub next_block: Option<BlockRef>,
    pub sub_stack1: Option<BlockRef>,
    pub sub_stack2: Option<BlockRef>,
    pub x: f64,
    pub y: f64,
    /// 编辑器布局：各参数在积木本地坐标系中的位置 (x, y)。
    /// 无 Flash 显示树，由 EditorState 的布局计算填充；空时目标点回退到积木原点。
    pub arg_offsets: Vec<(f64, f64)>,
    /// 显示对象几何（BlockShape 基座；宽高由 `base` 给出）。
    pub base: BlockShape,
    pub scale_x: f64,
    pub scale_y: f64,
    pub visible: bool,
    pub cache_as_bitmap: bool,
    /// 父积木弱引用（用于 `isEmbeddedInProcHat` / `isEmbeddeParameter` 判定）。
    pub parent: Option<Weak<std::cell::RefCell<Block>>>,
    /// 父积木是否通过 `nextBlock` 链接到本积木（用于 `isEmbeddedInProcHat`）。
    pub parent_is_next: bool,
    /// 原版 `wasInScriptsPane` / `originalX` / `originalY`。
    pub was_in_scripts_pane: bool,
    pub original_x: f64,
    pub original_y: f64,
    pub shape: Shape,
    pub has_loop_arrow: bool,
    pub run_feedback: bool,
    /// 解释器缓存（原版 opFunction 缓存位）。
    pub prim_name: Option<String>,
}

impl Block {
    pub fn new(spec: impl Into<String>, kind: impl Into<String>, color: i32, op: impl Into<String>) -> Block {
        let kind_s = kind.into();
        let shape = Shape::from_kind(&kind_s);
        let is_reporter = matches!(shape, Shape::Boolean | Shape::Number | Shape::Rect) && (kind_s == "b" || kind_s == "r");
        let is_hat = matches!(shape, Shape::Hat | Shape::ProcHat);
        let is_terminal = matches!(shape, Shape::FinalCmd | Shape::FinalLoop);
        let spec_s = crate::translation::Translator::map(&spec.into());
        let op_s = op.into();
        let base_shape_code = match shape {
            Shape::Boolean => BOOLEAN_SHAPE,
            Shape::Number => NUMBER_SHAPE,
            Shape::Hat => HAT_SHAPE,
            Shape::ProcHat => PROC_HAT_SHAPE,
            Shape::Loop => LOOP_SHAPE,
            Shape::FinalLoop => FINAL_LOOP_SHAPE,
            Shape::IfElse => IF_ELSE_SHAPE,
            Shape::FinalCmd => FINAL_CMD_SHAPE,
            Shape::CmdOutline => CMD_OUTLINE_SHAPE,
            Shape::Rect => RECT_SHAPE,
            Shape::Cmd => CMD_SHAPE,
        };
        let mut base = BlockShape::new(base_shape_code, color as u32);
        let (def_w, def_h) = match shape {
            Shape::Boolean | Shape::Number | Shape::Rect => (40, 20),
            Shape::Loop | Shape::FinalLoop | Shape::IfElse => (80, 22),
            _ => (36, 22),
        };
        base.set_width_and_top_height(def_w, def_h, false);
        let mut b = Block {
            spec: spec_s.clone(),
            op: op_s.clone(),
            kind: kind_s,
            color,
            args: Vec::new(),
            default_arg_values: Vec::new(),
            parameter_names: Vec::new(),
            warp_proc_flag: false,
            right_to_left: crate::translation::Translator::right_to_left(),
            is_hat,
            is_reporter,
            is_terminal,
            parameter_index: Cell::new(-1),
            next_block: None,
            sub_stack1: None,
            sub_stack2: None,
            x: 0.0,
            y: 0.0,
            arg_offsets: Vec::new(),
            base,
            scale_x: 1.0,
            scale_y: 1.0,
            visible: true,
            cache_as_bitmap: false,
            parent: None,
            parent_is_next: false,
            was_in_scripts_pane: false,
            original_x: 0.0,
            original_y: 0.0,
            shape,
            has_loop_arrow: matches!(
                op_s.as_str(),
                "doForever" | "doForeverIf" | "doRepeat" | "doUntil"
            ),
            run_feedback: false,
            prim_name: None,
        };
        if b.op != specs::PROCEDURE_DEF {
            b.init_args_from_spec();
        }
        b
    }

    pub fn new_ref(spec: impl Into<String>, kind: impl Into<String>, color: i32, op: impl Into<String>) -> BlockRef {
        Rc::new(std::cell::RefCell::new(Block::new(spec, kind, color, op)))
    }

    fn init_args_from_spec(&mut self) {
        let placeholders = specs::parse_spec_args(&self.spec);
        self.args = placeholders
            .into_iter()
            .map(|(kind, menu_name)| {
                Arg::Literal(BlockArg::new(kind, Value::from(""), menu_name))
            })
            .collect();
    }

    /// 原版 `Block.setSpec` 的参数布局初始化（按 spec 占位符重建参数）。
    pub fn set_spec(&mut self, spec: impl Into<String>) {
        self.spec = spec.into();
        self.right_to_left = crate::translation::Translator::right_to_left();
        if self.op == specs::PROCEDURE_DEF {
            self.args.clear();
        } else {
            self.init_args_from_spec();
            // setSpec 之后 argTypes 由占位符决定；已有默认值在 BlockIO 里另行 setArg
        }
    }

    /// 设置参数：标量值写为 BlockArg，嵌套积木写为 Block。
    pub fn set_arg(&mut self, index: usize, value: BlockArgInput) {
        while self.args.len() <= index {
            self.args.push(Arg::Literal(BlockArg::new('s', Value::from(""), "")));
        }
        match value {
            BlockArgInput::Block(b) => {
                self.args[index] = Arg::Block(b);
            }
            BlockArgInput::Value(v) => {
                let (kind, menu_name) = match &self.args[index] {
                    Arg::Literal(a) => (a.arg_type, a.menu_name.clone()),
                    Arg::Block(_) => ('s', String::new()),
                };
                let mut a = BlockArg::new(kind, v, menu_name);
                // 原版 BlockArg 对数值菜单/布尔菜单的类型修正
                if a.arg_type == 'b' {
                    a.arg_value = Value::Bool(a.arg_value.to_bool());
                }
                self.args[index] = Arg::Literal(a);
            }
        }
    }

    pub fn set_arg_value(&mut self, index: usize, value: Value) {
        self.set_arg(index, BlockArgInput::Value(value));
    }

    /// 对 `mouse`/`edge` 旧值做 `_mouse_`/`_edge_` 规范化（原版 display 文案
    /// "mouse-pointer"/"edge" 另由 UI 完成）。
    pub fn fix_mouse_edge_refs(&mut self) {
        let ops = ["pointTowards:", "gotoSpriteOrMouse:", "distanceTo:", "touching:"];
        if !ops.contains(&self.op.as_str()) {
            return;
        }
        if let Some(arg0) = self.args.first_mut() {
            if let Arg::Literal(a) = arg0 {
                let v = a.arg_value.to_string_value();
                if v == "edge" || v == "_edge_" {
                    a.arg_value = Value::from("_edge_");
                    a.display_menu_override = Some("edge".to_string());
                } else if v == "mouse" || v == "_mouse_" {
                    a.arg_value = Value::from("_mouse_");
                    a.display_menu_override = Some("mouse-pointer".to_string());
                }
            }
        }
    }

    pub fn all_blocks_do(&self, f: &mut impl FnMut(&BlockRef)) {
        // 调用方通常从 Rc 开始遍历；这里由 BlockRef 版本实现。
        let _ = f;
        for arg in &self.args {
            if let Arg::Block(b) = arg {
                walk_blocks(b, f);
            }
        }
        if let Some(s1) = &self.sub_stack1 {
            walk_blocks(s1, f);
        }
        if let Some(s2) = &self.sub_stack2 {
            walk_blocks(s2, f);
        }
        if let Some(next) = &self.next_block {
            walk_blocks(next, f);
        }
    }

    pub fn insert_block(&mut self, block: BlockRef) {
        let old = self.next_block.take();
        if let Some(old_next) = old {
            append_block(&block, old_next);
        }
        self.next_block = Some(block);
    }

    pub fn insert_block_sub1(&mut self, block: BlockRef) {
        let old = self.sub_stack1.take();
        if let Some(old_sub) = old {
            append_block(&block, old_sub);
        }
        let chain_h = chain_height(&block);
        self.sub_stack1 = Some(block);
        self.base.set_substack1_height(chain_h);
    }

    pub fn insert_block_sub2(&mut self, block: BlockRef) {
        let old = self.sub_stack2.take();
        if let Some(old_sub) = old {
            append_block(&block, old_sub);
        }
        let chain_h = chain_height(&block);
        self.sub_stack2 = Some(block);
        self.base.set_substack2_height(chain_h);
    }

    /// 对应 `bottomBlock()`：沿 `nextBlock` 走到栈底。
    pub fn bottom_block(this: &BlockRef) -> BlockRef {
        let mut cur = this.clone();
        loop {
            let next = cur.borrow().next_block.clone();
            match next {
                Some(n) => cur = n,
                None => return cur,
            }
        }
    }

    /// `Block.height`（Sprite 高度）近似：由 `base.height()` 派生。
    pub fn height(&self) -> f64 {
        self.base.height() as f64
    }

    /// `Block.width`（Sprite 宽度）近似：由 `base.width()` 派生。
    pub fn width(&self) -> f64 {
        self.base.width() as f64
    }

    /// 便于测试/布局：直接设置积木基座宽高（`top_h` 为顶部高度）。
    pub fn set_base_size(&mut self, width: i32, top_h: i32) {
        self.base.set_width_and_top_height(width, top_h, true);
    }

    /// 对应 `isEmbeddedInProcHat()`：父积木为 `procDef` 且不是其 `nextBlock`。
    pub fn is_embedded_in_proc_hat(&self) -> bool {
        if let Some(parent) = self.parent.as_ref().and_then(|w| w.upgrade()) {
            let p = parent.borrow();
            if p.op == specs::PROCEDURE_DEF && !self.parent_is_next {
                return true;
            }
        }
        false
    }

    /// 对应 `isEmbeddeParameter()`：`getParam` 且父积木为 `proc_declaration`。
    pub fn is_embedded_parameter(&self) -> bool {
        if self.op != specs::GET_PARAM {
            return false;
        }
        if let Some(parent) = self.parent.as_ref().and_then(|w| w.upgrade()) {
            return parent.borrow().op == "proc_declaration";
        }
        false
    }

    /// 对应 `setTerminal(param1)`：把基座换成 `FinalCmdShape`/`CmdShape`。
    pub fn set_terminal(&mut self, terminal: bool) {
        self.is_terminal = terminal;
        let shape = if terminal {
            FINAL_CMD_SHAPE
        } else {
            CMD_SHAPE
        };
        let w = self.base.w;
        let top_h = self.base.top_h;
        let color = self.base.color;
        let mut new_base = BlockShape::new(shape, color);
        new_base.set_width_and_top_height(w, top_h, false);
        self.base = new_base;
    }

    /// 用嵌套 reporter 积木替换第 `index` 个参数；返回被替换的旧嵌套积木
    /// （如原参数是字面量则返回 None）。
    pub fn replace_arg_with_block(&mut self, index: usize, block: BlockRef) -> Option<BlockRef> {
        if index >= self.args.len() {
            return None;
        }
        let old = std::mem::replace(&mut self.args[index], Arg::Block(block));
        match old {
            Arg::Block(b) => Some(b),
            Arg::Literal(_) => None,
        }
    }

    pub fn top_block(this: &BlockRef) -> BlockRef {
        let mut cur = this.clone();
        loop {
            let parent_next = {
                // 原版通过显示对象 parent 向上找；我们的树没有 parent 指针，
                // 这里由调用方使用 Thread.top_block；保留单块返回。
                let _ = cur.borrow();
                None::<BlockRef>
            };
            if parent_next.is_none() {
                break;
            }
            cur = parent_next.unwrap();
        }
        cur
    }

    /// 原版 `saveOriginalPosition()`：记录原始坐标与是否原本在脚本区。
    /// 无显示树 parent 指向 ScriptsPane，这里用 `cache_as_bitmap` 近似？
    /// 原版以 `topBlock().parent is ScriptsPane` 判定；Rust 侧用 parent 是否存在
    /// 近似（在脚本栈中的积木已由 `assign_parents`/ScriptsPane 设置）。
    pub fn save_original_position(&mut self) {
        self.was_in_scripts_pane = self.parent.is_some();
        self.original_x = self.x;
        self.original_y = self.y;
    }

    /// 原版 `restoreOriginalPosition()`。
    pub fn restore_original_position(&mut self) {
        self.x = self.original_x;
        self.y = self.original_y;
    }

    /// 原版 `duplicate(forClone)`：深拷贝参数、nextBlock、subStack1/2；
    /// 非 clone 时复制坐标并保持嵌套结构（`color=-1` 的 clone 语义在 Rust 中
    /// 以 `default_color` 简化：for_clone 时颜色置 -1 的 base color 无意义）。
    pub fn duplicate(&self, for_clone: bool) -> BlockRef {
        let color = if for_clone { -1 } else { self.color };
        let mut nb = Block::new(self.spec.clone(), self.kind.clone(), color, self.op.clone());
        nb.parameter_names = self.parameter_names.clone();
        nb.default_arg_values = self.default_arg_values.clone();
        nb.warp_proc_flag = self.warp_proc_flag;
        nb.arg_offsets = self.arg_offsets.clone();
        // Block::new 已按 spec 初始化了占位参数；复制前先清空，避免参数重复。
        nb.args.clear();
        if for_clone {
            // 原版 copyArgsForClone 复制参数当前值；这里直接克隆参数列表
            for arg in &self.args {
                match arg {
                    Arg::Literal(a) => nb.args.push(Arg::Literal(a.clone())),
                    Arg::Block(b) => nb.args.push(Arg::Block(b.borrow().duplicate(for_clone))),
                }
            }
        } else {
            for arg in &self.args {
                match arg {
                    Arg::Literal(a) => nb.args.push(Arg::Literal(a.clone())),
                    Arg::Block(b) => nb.args.push(Arg::Block(b.borrow().duplicate(for_clone))),
                }
            }
        }
        if !for_clone {
            nb.base = self.base.clone();
            nb.x = self.x;
            nb.y = self.y;
        }
        if let Some(n) = &self.next_block {
            nb.next_block = Some(n.borrow().duplicate(for_clone));
        }
        if let Some(s1) = &self.sub_stack1 {
            nb.sub_stack1 = Some(s1.borrow().duplicate(for_clone));
        }
        if let Some(s2) = &self.sub_stack2 {
            nb.sub_stack2 = Some(s2.borrow().duplicate(for_clone));
        }
        Rc::new(std::cell::RefCell::new(nb))
    }

    pub fn display_spec(&self) -> &str {
        &self.spec
    }
}

/// 计算从 `block` 开始的整条命令栈高度之和（用于 substack 高度近似）。
pub fn chain_height(block: &BlockRef) -> i32 {
    let mut cur = Some(block.clone());
    let mut total = 0i32;
    while let Some(b) = cur {
        let br = b.borrow();
        total += br.base.height();
        cur = br.next_block.clone();
    }
    total
}

/// 把 `root` 树中直接包含的子积木（nextBlock/subStack1/subStack2/嵌套参数积木）
/// 的 `parent` 弱引用指向各自父积木；用于 `isEmbeddedInProcHat` 等判定。
pub fn assign_parents(root: &BlockRef) {
    let mut stack: Vec<BlockRef> = vec![root.clone()];
    while let Some(b) = stack.pop() {
        let children: Vec<(BlockRef, bool)> = {
            let br = b.borrow();
            let mut v = Vec::new();
            for arg in &br.args {
                if let Arg::Block(nested) = arg {
                    v.push((nested.clone(), false));
                }
            }
            if let Some(n) = &br.next_block {
                v.push((n.clone(), true));
            }
            if let Some(s) = &br.sub_stack1 {
                v.push((s.clone(), false));
            }
            if let Some(s) = &br.sub_stack2 {
                v.push((s.clone(), false));
            }
            v
        };
        for (child, is_next) in children {
            {
                let mut cb = child.borrow_mut();
                cb.parent = Some(Rc::downgrade(&b));
                cb.parent_is_next = is_next;
            }
            stack.push(child);
        }
    }
}

pub enum BlockArgInput {
    Value(Value),
    Block(BlockRef),
}

pub fn block_ref(block: Block) -> BlockRef {
    Rc::new(std::cell::RefCell::new(block))
}

pub fn append_block(block: &BlockRef, next: BlockRef) {
    let mut cur = block.clone();
    loop {
        let maybe_next = cur.borrow().next_block.clone();
        match maybe_next {
            Some(n) => cur = n,
            None => {
                cur.borrow_mut().next_block = Some(next);
                break;
            }
        }
    }
}

/// 原版 `Block.allBlocksDo`：遍历自身、参数中的 reporter、子栈与 nextBlock。
pub fn walk_blocks(block: &BlockRef, f: &mut impl FnMut(&BlockRef)) {
    f(block);
    let b = block.borrow();
    for arg in &b.args {
        if let Arg::Block(nested) = arg {
            walk_blocks(nested, f);
        }
    }
    if let Some(s1) = &b.sub_stack1 {
        walk_blocks(s1, f);
    }
    if let Some(s2) = &b.sub_stack2 {
        walk_blocks(s2, f);
    }
    if let Some(next) = &b.next_block {
        walk_blocks(next, f);
    }
}
