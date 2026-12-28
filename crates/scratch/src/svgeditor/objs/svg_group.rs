//! `SVGGroup.as`：`<g>` 分组对象的可编辑包装。
//!
//! 原版继承 `Sprite`，`getElement()` 收集所有实现 `ISVGEditable` 的子对象；
//! Rust 侧用 `children: Vec<Box<dyn SvgEditable>>` 仅保存可编辑子对象。

use crate::flash::{Matrix, Rectangle};
use crate::svgutils::SvgElement;
use super::SvgEditable;

pub struct SVGGroup {
    pub element: SvgElement,
    pub transform: Matrix,
    pub children: Vec<Box<dyn SvgEditable>>,
}

impl SVGGroup {
    pub fn new(element: SvgElement) -> Self {
        Self {
            element,
            transform: Matrix::identity(),
            children: Vec::new(),
        }
    }

    pub fn add_child(&mut self, child: Box<dyn SvgEditable>) {
        self.children.push(child);
    }

    pub fn num_children(&self) -> usize {
        self.children.len()
    }

    pub fn get_child_mut(&mut self, index: usize) -> Option<&mut Box<dyn SvgEditable>> {
        self.children.get_mut(index)
    }

    /// 对应私有 `getSubElements()`。
    pub fn get_sub_elements(&mut self) -> Vec<SvgElement> {
        self.children.iter_mut().map(|c| c.get_element()).collect()
    }

    /// 对应 `clone()`：浅拷贝元素与矩阵、递归克隆子对象并重绘。
    pub fn clone_obj(&self) -> SVGGroup {
        let mut c = SVGGroup::new(self.element.clone_element());
        c.transform = self.transform;
        for child in &self.children {
            c.children.push(child.clone_editable());
        }
        c.redraw();
        c
    }
}

impl SvgEditable for SVGGroup {
    fn get_element(&mut self) -> SvgElement {
        self.element.sub_elements = self.get_sub_elements();
        self.element.transform = Some(self.transform);
        // clone_element 按原版怪癖不复制 sub_elements，但 getElement 的返回值
        // 需要携带当前子元素（原版返回同一 SVGElement 引用）。
        let mut out = self.element.clone_element();
        out.sub_elements = self.element.sub_elements.clone();
        out
    }

    fn redraw(&mut self) {
        // 原版：先读取元素自身的 transform 设到显示对象，再递归 redraw 子对象
        if let Some(m) = self.element.transform {
            self.transform = m;
        }
        for child in &mut self.children {
            child.redraw();
        }
    }

    fn clone_editable(&self) -> Box<dyn SvgEditable> {
        Box::new(self.clone_obj())
    }

    fn matrix(&self) -> Matrix {
        self.transform
    }
    fn set_matrix(&mut self, m: Matrix) {
        self.transform = m;
    }
    fn element(&self) -> &SvgElement {
        &self.element
    }
    fn element_mut(&mut self) -> &mut SvgElement {
        &mut self.element
    }
    fn local_bounds(&self) -> Rectangle {
        let mut acc: Option<Rectangle> = None;
        for child in &self.children {
            let r = child.bounds_in_parent();
            acc = Some(match acc {
                None => r,
                Some(a) => a.union(&r),
            });
        }
        acc.unwrap_or_else(|| Rectangle::new(0.0, 0.0, 0.0, 0.0))
    }
    fn is_group(&self) -> bool {
        true
    }
    fn take_children(&mut self) -> Option<Vec<Box<dyn SvgEditable>>> {
        Some(std::mem::take(&mut self.children))
    }
}
