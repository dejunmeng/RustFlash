//! mx.core.Repeater：按数据重复子项（对应 Flex `Repeater.as`）。
//!
//! 对齐 Flex SDK `mx.core.Repeater` 的核心语义：
//! - `dataProvider`（`data`）、`count`（默认 -1 表示全部）、`startingIndex`（默认 0）。
//! - `currentIndex`/`currentItem`：最后一次执行到的索引与项。
//! - `recycleChildren`：是否复用子项节点。
//! - `execute()`：按 `startingIndex`/`count` 重建重复子项，派发 `repeat` 事件（以
//!   `executions` 计数体现），并设置 `currentIndex`。
//! - 每个重复子项对应一个节点（`mx.controls.Label`，文本为数据项）。

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size, TextMeasurer};

/// `Repeater` 子项被视为一个节点时的类名。
pub const REPEATER_ITEM_CLASS: &str = "mx.controls.Label";

#[derive(Clone, Debug)]
pub struct Repeater {
    pub data: Vec<String>,
    /// 重复数量（None 等价于 Flex 的 -1：全部）。
    pub count: Option<usize>,
    pub starting_index: usize,
    pub recycle_children: bool,
    pub current_index: i32,
    pub executions: usize,
    pub font_size: Px,
    pub item_height: Px,
}

impl Default for Repeater {
    fn default() -> Self {
        Self::new()
    }
}

impl Repeater {
    pub fn new() -> Self {
        Self {
            data: Vec::new(),
            count: None,
            starting_index: 0,
            recycle_children: false,
            current_index: -1,
            executions: 0,
            font_size: 12.0,
            item_height: 16.0,
        }
    }
    pub fn with_data<I, S>(mut self, data: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.data = data.into_iter().map(Into::into).collect();
        self
    }
    pub fn with_count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
    pub fn with_starting_index(mut self, index: usize) -> Self {
        self.starting_index = index;
        self
    }

    /// 实际重复的项数（`startingIndex` 之后，受 `count` 限制）。
    pub fn effective_count(&self) -> usize {
        let remaining = self.data.len().saturating_sub(self.starting_index);
        match self.count {
            Some(c) => c.min(remaining),
            None => remaining,
        }
    }

    /// 当前执行的项列表。
    pub fn current_items(&self) -> &[String] {
        let n = self.effective_count();
        let start = self.starting_index.min(self.data.len());
        &self.data[start..start + n]
    }

    /// `currentItem`：最后执行的项。
    pub fn current_item(&self) -> Option<&str> {
        let items = self.current_items();
        if self.current_index < 0 {
            return None;
        }
        items.get(self.current_index as usize).map(|s| s.as_str())
    }

    /// `execute()`：按当前参数重建子项并记录执行。
    pub fn execute(&mut self, tree: &mut crate::core::Tree, id: NodeId) {
        // 清理旧子项。
        for c in tree.node(id).children.clone() {
            tree.remove_subtree(c);
        }
        let items = self.current_items().to_vec();
        for (i, item) in items.iter().enumerate() {
            let child = tree.add_node(REPEATER_ITEM_CLASS);
            let cn = tree.node_mut(child);
            cn.text = item.clone();
            cn.explicit = Size::new(80.0, self.item_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.pos = (0.0, i as Px * self.item_height);
            cn.style_overrides.insert(
                "repeater_index".to_string(),
                crate::core::StyleValue::Number(i as f32),
            );
            tree.add_child(id, child);
        }
        self.current_index = if items.is_empty() { -1 } else { items.len() as i32 - 1 };
        self.executions += 1;
        let _ = id;
    }
}

impl Component for Repeater {
    fn class_name(&self) -> &'static str {
        "mx.core.Repeater"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let items = self.current_items().to_vec();
        for (i, item) in items.iter().enumerate() {
            let child = ctx.tree.add_node(REPEATER_ITEM_CLASS);
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.explicit = Size::new(80.0, self.item_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.pos = (0.0, i as Px * self.item_height);
            cn.style_overrides.insert(
                "repeater_index".to_string(),
                crate::core::StyleValue::Number(i as f32),
            );
            ctx.tree.add_child(id, child);
        }
        self.current_index = if items.is_empty() { -1 } else { items.len() as i32 - 1 };
        self.executions += 1;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let expected = self.effective_count();
        if ctx.tree.node(id).children.len() != expected {
            self.execute(ctx.tree, id);
        }
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let n = self.effective_count();
        let w = self
            .current_items()
            .iter()
            .map(|s| crate::core::SimpleFontMetrics.measure(s, self.font_size).w)
            .fold(0.0f32, f32::max);
        let _ = ctx;
        Size::new(w, n as Px * self.item_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (0.0, i as Px * self.item_height);
            n.actual = Size::new(n.actual.w.max(80.0), self.item_height);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{DirtyFlags, UiRoot};

    #[test]
    fn repeater_creates_child_per_item() {
        let mut root = UiRoot::new(200.0, 200.0);
        let id = root.mount(
            Some(Box::new(Repeater::new().with_data(["A", "B", "C"]))),
            None,
        );
        root.validate();
        let r = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Repeater>())
            .unwrap();
        assert_eq!(r.current_index, 2);
        assert_eq!(r.executions, 1);
        assert_eq!(r.current_item(), Some("C"));
        assert_eq!(root.tree.node(id).children.len(), 3);
        assert_eq!(root.tree.node(id).measured.h, 48.0);
    }

    #[test]
    fn repeater_honors_starting_index_and_count() {
        let mut root = UiRoot::new(200.0, 200.0);
        let id = root.mount(
            Some(Box::new(
                Repeater::new()
                    .with_data(["A", "B", "C", "D"])
                    .with_starting_index(1)
                    .with_count(2),
            )),
            None,
        );
        root.validate();
        let r = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Repeater>())
            .unwrap();
        assert_eq!(r.effective_count(), 2);
        assert_eq!(r.current_items(), &["B".to_string(), "C".to_string()]);
        let children = &root.tree.node(id).children;
        assert_eq!(children.len(), 2);
        assert_eq!(root.tree.node(children[0]).text, "B");
        // 修改 count 后 commitProperties 重新执行。
        if let Some(comp) = root.component_mut(id).and_then(|c| c.as_any_mut()) {
            if let Some(r) = comp.downcast_mut::<Repeater>() {
                r.count = Some(3);
            }
        }
        root.tree.node_mut(id).dirty.insert(DirtyFlags::PROPERTIES);
        root.validate();
        let r = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Repeater>())
            .unwrap();
        assert_eq!(r.executions, 2);
        assert_eq!(root.tree.node(id).children.len(), 3);
    }
}
