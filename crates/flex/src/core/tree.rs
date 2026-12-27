//! 节点 arena 与父子关系/尺寸解析/命中测试。

use super::node::{Node, NodeId};
use super::types::{resolve_dim, Px, Rect, Size};

#[derive(Default, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, class_name: &'static str) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(Node::new(class_name));
        id
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }
    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id]
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn ids(&self) -> Vec<NodeId> {
        (0..self.nodes.len()).collect()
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
