//! `ui/BlockPalette.as` 的 Rust 移植。
//!
//! 积木调色板的可滚动内容区（继承 `ScrollFrameContents`）。核心行为是
//! `handleDrop`：把拖回调色板的积木恢复原位；若要删除的是过程定义且仍有调用者，
//! 则拒绝删除并弹出通知对话框。
//!
//! 原版继承 `ScrollFrameContents`；这里以字段 `contents` 组合并在 `Deref/DerefMut`
//! 中转发。原版通过 `root as Scratch` 调用 `scriptsPane.saveScripts()` /
//! `updatePalette()`；当前顶层未移植，改为计数/回调记录供宿主消费。

use std::ops::{Deref, DerefMut};

use crate::blocks::block::{walk_blocks, BlockRef};
use crate::specs;
use crate::uiwidgets::scroll_frame_contents::ScrollFrameContents;

pub struct BlockPalette {
    pub contents: ScrollFrameContents,
    pub is_block_palette: bool,
    pub app: Option<String>,
    /// 丢弃过程定义被拒时的通知参数 `(title, message)`。
    pub notifications: Vec<(String, String)>,
    pub restore_calls: u32,
    pub save_scripts_calls: u32,
    pub update_palette_calls: u32,
    pub removed_from_parent_calls: u32,
}

impl BlockPalette {
    pub fn new() -> Self {
        let mut contents = ScrollFrameContents::new();
        contents.color = 14_737_632;
        Self {
            contents,
            is_block_palette: true,
            app: None,
            notifications: Vec::new(),
            restore_calls: 0,
            save_scripts_calls: 0,
            update_palette_calls: 0,
            removed_from_parent_calls: 0,
        }
    }

    /// 对应 `hasCallers(blockDef, app)`：在 `viewed_scripts` 中查找同 spec 的
    /// `call` 积木。
    pub fn has_callers(def: &BlockRef, viewed_scripts: &[BlockRef]) -> bool {
        let def_spec = def.borrow().spec.clone();
        let mut count = 0u32;
        for stack in viewed_scripts {
            walk_blocks(stack, &mut |b| {
                let bb = b.borrow();
                if bb.op == specs::CALL && bb.spec == def_spec {
                    count += 1;
                }
            });
        }
        count > 0
    }

    /// 对应 `handleDrop(param1)`：`viewed_scripts` 等价于原版 `app.viewedObj().scripts`。
    pub fn handle_drop(&mut self, dropped: Option<BlockRef>, viewed_scripts: &[BlockRef]) -> bool {
        let Some(block) = dropped else {
            return false;
        };
        let is_proc_def = block.borrow().op == specs::PROCEDURE_DEF;
        if is_proc_def && Self::has_callers(&block, viewed_scripts) {
            self.notifications.push((
                "Cannot Delete".to_string(),
                "To delete a block definition, first remove all uses of the block."
                    .to_string(),
            ));
            return false;
        }
        // 原版：if (block.parent) block.parent.removeChild(block)
        if block.borrow().parent.is_some() {
            self.removed_from_parent_calls += 1;
        }
        block.borrow_mut().restore_original_position();
        self.restore_calls += 1;
        self.save_scripts_calls += 1;
        self.update_palette_calls += 1;
        true
    }

    /// 原版静态 `strings()`。
    pub fn strings() -> [&'static str; 2] {
        [
            "Cannot Delete",
            "To delete a block definition, first remove all uses of the block.",
        ]
    }
}

impl Default for BlockPalette {
    fn default() -> Self {
        Self::new()
    }
}

impl Deref for BlockPalette {
    type Target = ScrollFrameContents;
    fn deref(&self) -> &Self::Target {
        &self.contents
    }
}

impl DerefMut for BlockPalette {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.contents
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block::Block;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn drop_restores_and_blocks_deleting_used_proc_def() {
        let mut p = BlockPalette::new();
        assert_eq!(p.color, 14_737_632);
        assert!(p.is_block_palette);
        let mut b = Block::new("move %n steps", " ", 0x4A6CD4, "forward:");
        b.x = 5.0;
        b.y = 6.0;
        b.save_original_position();
        b.x = 99.0;
        b.y = 88.0;
        let b = Rc::new(RefCell::new(b));
        assert!(p.handle_drop(Some(b.clone()), &[]));
        assert_eq!((b.borrow().x, b.borrow().y), (5.0, 6.0));
        assert!(p.handle_drop(None, &[]) == false);

        // 过程定义 + 调用者 -> 拒绝并通知
        let mut def = Block::new("do stuff", "p", 0x4A6CD4, "procDef");
        def.save_original_position();
        let def = Rc::new(RefCell::new(def));
        let mut call = Block::new("do stuff", " ", 0x4A6CD4, "call");
        call.spec = def.borrow().spec.clone();
        let call = Rc::new(RefCell::new(call));
        assert!(!p.handle_drop(Some(def.clone()), &[call]));
        assert_eq!(p.notifications.len(), 1);
        assert_eq!(p.notifications[0].0, "Cannot Delete");
        assert_eq!(p.save_scripts_calls, 1); // 仍为上一次成功 drop 的计数
    }
}
