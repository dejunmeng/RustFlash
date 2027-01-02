//! 节点 arena 与父子关系/尺寸解析/命中测试。

use super::node::{Node, NodeId};
use super::types::{resolve_dim, Px, Rect, Size};

#[derive(Default, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    /// NodeIds touched through `node_mut` / `add_node` since the last
    /// `UiRoot::validate`. Validation consumes only this queue instead of
    /// scanning every live node in the arena.
    dirty_queue: Vec<NodeId>,
}

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, class_name: &'static str) -> NodeId {
        let id = self.nodes.len();
        let mut node = Node::new(class_name);
        node.dirty_queued = true;
        self.nodes.push(node);
        self.dirty_queue.push(id);
        id
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    /// Tracked mutable access: ensures the node is considered by the next
    /// `UiRoot::validate`. Dirty flag mutations done through `node_mut`
    /// (including `node_mut(id).dirty.insert(...)`) are therefore queued
    /// automatically.
    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        if id < self.nodes.len() && !self.nodes[id].dirty_queued {
            self.nodes[id].dirty_queued = true;
            self.dirty_queue.push(id);
        }
        &mut self.nodes[id]
    }

    /// Untracked mutable access for validation internals that only clear or
    /// shift dirty flags and must not re-enqueue the node being processed.
    pub(crate) fn node_mut_no_queue(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id]
    }

    /// Move queued candidate NodeIds into `out` and clear their queued state.
    /// Dead tombstones are skipped. The caller may sort/dedup as needed.
    pub(crate) fn drain_dirty_queue(&mut self, out: &mut Vec<NodeId>) {
        out.clear();
        for id in self.dirty_queue.drain(..) {
            let Some(node) = self.nodes.get_mut(id) else {
                continue;
            };
            node.dirty_queued = false;
            if node.alive {
                out.push(id);
            }
        }
    }

    /// 返回仍然活跃的节点数。arena 长度不等于活跃节点数，因为删除的节点会
    /// 留下 tombstone，从而保证其他节点的 NodeId 稳定。
    pub fn len(&self) -> usize {
        self.nodes.iter().filter(|n| n.alive).count()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn ids(&self) -> Vec<NodeId> {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(id, n)| if n.alive { Some(id) } else { None })
            .collect()
    }

    /// Allocation-free check used by the unchanged-view fast path.
    pub fn any_dirty(&self) -> bool {
        self.nodes
            .iter()
            .any(|n| n.alive && !n.dirty.is_empty())
    }
    pub fn is_alive(&self, id: NodeId) -> bool {
        self.nodes.get(id).is_some_and(|n| n.alive)
    }

    /// Find the first live typed node with the exact stable key.
    pub fn find_by_key(&self, key: &str) -> Option<NodeId> {
        self.nodes
            .iter()
            .enumerate()
            .find(|(_, n)| n.alive && n.key.as_deref() == Some(key))
            .map(|(id, _)| id)
    }

    pub fn add_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(pid) = self.nodes[child].parent {
            self.nodes[pid].children.retain(|&c| c != child);
        }
        self.nodes[child].parent = Some(parent);
        if !self.nodes[parent].children.contains(&child) {
            self.nodes[parent].children.push(child);
        }
    }

    pub fn add_raw_child(&mut self, parent: NodeId, child: NodeId) {
        if let Some(pid) = self.nodes[child].parent {
            self.nodes[pid].raw_children.retain(|&c| c != child);
        }
        self.nodes[child].parent = Some(parent);
        if !self.nodes[parent].raw_children.contains(&child) {
            self.nodes[parent].raw_children.push(child);
        }
    }

    pub fn remove_child(&mut self, parent: NodeId, child: NodeId) {
        let n = &mut self.nodes[parent];
        n.children.retain(|&c| c != child);
        n.raw_children.retain(|&c| c != child);
        if !n.children.contains(&child) && !n.raw_children.contains(&child) {
            self.nodes[child].parent = None;
        }
    }

    pub fn contains(&self, parent: NodeId, child: NodeId) -> bool {
        let n = &self.nodes[parent];
        n.children.contains(&child) || n.raw_children.contains(&child)
    }

    pub fn set_child_index(&mut self, parent: NodeId, child: NodeId, index: usize) {
        let n = &mut self.nodes[parent];
        if let Some(pos) = n.children.iter().position(|&c| c == child) {
            n.children.remove(pos);
            let idx = index.min(n.children.len());
            n.children.insert(idx, child);
        }
    }

    pub fn num_children(&self, id: NodeId) -> usize {
        self.nodes[id].children.len()
    }
    pub fn get_child_at(&self, id: NodeId, index: usize) -> Option<NodeId> {
        self.nodes[id].children.get(index).copied()
    }

    /// 收集一个子树中的所有活跃节点（包括 rawChildren）。
    pub fn subtree_ids(&self, id: NodeId) -> Vec<NodeId> {
        let mut result = Vec::new();
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if !self.is_alive(current) || result.contains(&current) {
                continue;
            }
            result.push(current);
            let node = &self.nodes[current];
            stack.extend(node.children.iter().copied());
            stack.extend(node.raw_children.iter().copied());
        }
        result
    }

    /// 删除整棵子树，但保留 arena 中的 tombstone。被删除节点的 NodeId 不会
    /// 被后续 add_node 重用，因此 reconciliation 不会误匹配新旧节点。
    pub fn remove_subtree(&mut self, id: NodeId) {
        if !self.is_alive(id) {
            return;
        }
        let parent = self.nodes[id].parent;
        if let Some(pid) = parent {
            if self.is_alive(pid) {
                self.nodes[pid].children.retain(|&c| c != id);
                self.nodes[pid].raw_children.retain(|&c| c != id);
            }
        }
        let ids = self.subtree_ids(id);
        for current in ids {
            let node = &mut self.nodes[current];
            node.alive = false;
            node.parent = None;
            node.children.clear();
            node.raw_children.clear();
        }
    }

    pub fn resolve_actual(&mut self, id: NodeId, parent_avail: Option<Size>) -> Size {
        let (ex_w, ex_h, pct_w, pct_h, meas_w, meas_h, min_w, min_h, max_w, max_h) = {
            let n = &self.nodes[id];
            (
                n.explicit.w,
                n.explicit.h,
                n.percent.w,
                n.percent.h,
                n.measured.w,
                n.measured.h,
                n.min_size.w,
                n.min_size.h,
                n.max_size.w,
                n.max_size.h,
            )
        };
        let w = resolve_dim(ex_w, pct_w, meas_w, parent_avail.map(|s| s.w), min_w, max_w);
        let h = resolve_dim(ex_h, pct_h, meas_h, parent_avail.map(|s| s.h), min_h, max_h);
        let size = Size::new(w, h);
        self.nodes[id].actual = size;
        size
    }

    /// 节点在全局坐标系下的矩形（累加父坐标）。
    pub fn local_rect(&self, id: NodeId) -> Rect {
        let n = &self.nodes[id];
        let mut x = n.pos.0;
        let mut y = n.pos.1;
        let mut cur = n.parent;
        while let Some(pid) = cur {
            let p = &self.nodes[pid];
            x += p.pos.0;
            y += p.pos.1;
            cur = p.parent;
        }
        Rect::new(x, y, n.actual.w, n.actual.h)
    }

    /// 自顶向下命中测试（rawChildren 在上，内容子节点逆序）。
    pub fn hit_test(&self, root: NodeId, px: Px, py: Px) -> Option<NodeId> {
        self.hit_test_rec(root, px, py, 0.0, 0.0)
    }

    fn hit_test_rec(&self, id: NodeId, px: Px, py: Px, ox: Px, oy: Px) -> Option<NodeId> {
        let n = &self.nodes[id];
        if !n.visible {
            return None;
        }
        let x = ox + n.pos.0;
        let y = oy + n.pos.1;
        let rect = Rect::new(x, y, n.actual.w, n.actual.h);
        if !rect.contains(px, py) && id != 0 {
            return None;
        }
        if n.mouse_children {
            for &c in n.raw_children.iter().rev() {
                if let Some(hit) = self.hit_test_rec(c, px, py, x, y) {
                    return Some(hit);
                }
            }
            for &c in n.children.iter().rev() {
                if let Some(hit) = self.hit_test_rec(c, px, py, x, y) {
                    return Some(hit);
                }
            }
        }
        if n.button_mode || n.mouse_children {
            Some(id)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_children_and_index() {
        let mut t = Tree::new();
        let root = t.add_node("mx.core.Application");
        let a = t.add_node("mx.controls.Label");
        let b = t.add_node("mx.controls.Button");
        t.add_child(root, a);
        t.add_child(root, b);
        assert_eq!(t.num_children(root), 2);
        assert!(t.contains(root, a));
        t.set_child_index(root, b, 0);
        assert_eq!(t.get_child_at(root, 0), Some(b));
        t.remove_child(root, a);
        assert!(!t.contains(root, a));
        assert_eq!(t.node(a).parent, None);
    }

    #[test]
    fn resolve_and_hit_test() {
        let mut t = Tree::new();
        let root = t.add_node("mx.core.Application");
        t.node_mut(root).explicit = Size::new(200.0, 100.0);
        let btn = t.add_node("mx.controls.Button");
        t.node_mut(btn).pos = (10.0, 20.0);
        t.node_mut(btn).explicit = Size::new(50.0, 30.0);
        t.node_mut(btn).button_mode = true;
        t.add_child(root, btn);
        assert_eq!(t.resolve_actual(root, None), Size::new(200.0, 100.0));
        assert_eq!(t.resolve_actual(btn, Some(Size::new(200.0, 100.0))), Size::new(50.0, 30.0));
        assert_eq!(t.local_rect(btn), Rect::new(10.0, 20.0, 50.0, 30.0));
        assert_eq!(t.hit_test(root, 25.0, 30.0), Some(btn));
        assert_eq!(t.hit_test(root, 190.0, 90.0), Some(root));
    }
}
