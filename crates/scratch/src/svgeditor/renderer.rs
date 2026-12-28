//! `Renderer.as`：把 `SVGElement` 树转换为可编辑显示对象集合。
//!
//! 原版 `renderToSprite(sprite, element)` 向 Flash `Sprite` 添加子对象；因为
//! 没有显示列表，这里定义 [`RenderedSprite`] 作为目标，并保留逐标签派发规则：
//! `g`/`image`/`text`/有 `path` 的其它元素分别生成对应对象。

use crate::svgutils::SvgElement;
use super::objs::{SVGBitmap, SVGGroup, SVGShape, SVGTextField, SvgEditable};

#[derive(Default)]
pub struct RenderedSprite {
    pub children: Vec<Box<dyn SvgEditable>>,
}

impl RenderedSprite {
    pub fn new() -> Self {
        Self::default()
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
}

/// 对应 `appendElementToSprite`（返回单个对象；忽略的标签返回 `None`）。
pub fn render_element_to_editable(element: &SvgElement) -> Option<Box<dyn SvgEditable>> {
    if element.tag == "g" {
        let mut group = SVGGroup::new(element.clone_element());
        // renderToSprite(group, element)
        render_to_group(&mut group, element);
        if let Some(m) = element.transform {
            group.transform = m;
        }
        Some(Box::new(group))
    } else if element.tag == "image" {
        let mut bmp = SVGBitmap::new(element.clone_element());
        bmp.redraw();
        if let Some(m) = element.transform {
            bmp.transform = m;
        }
        Some(Box::new(bmp))
    } else if element.tag == "text" {
        let mut tf = SVGTextField::new(element.clone_element());
        tf.selectable = false;
        // 原版直接 `param1.renderTextOn(_loc_5)`，不调用 redraw
        tf.text_draw = element.render_text_on();
        if let Some(d) = &tf.text_draw {
            tf.width = d.width;
            tf.height = d.height;
        }
        if let Some(m) = element.transform {
            tf.transform = m;
        }
        Some(Box::new(tf))
    } else if !element.path.is_empty() {
        let mut shape = SVGShape::new(element.clone_element());
        shape.redraw();
        if let Some(m) = element.transform {
            shape.transform = m;
        }
        Some(Box::new(shape))
    } else {
        None
    }
}

fn render_to_group(group: &mut SVGGroup, element: &SvgElement) {
    for sub in &element.sub_elements {
        if let Some(child) = render_element_to_editable(sub) {
            group.add_child(child);
        }
    }
}

pub struct Renderer;

impl Renderer {
    /// 对应 `renderToSprite(sprite, element)`：把 `element.subElements` 逐个
    /// 渲染加入 `target`（原版不渲染 element 自身）。
    pub fn render_to_sprite(&self, target: &mut RenderedSprite, element: &SvgElement) {
        for sub in &element.sub_elements {
            if let Some(child) = render_element_to_editable(sub) {
                target.add_child(child);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::SvgElement;

    #[test]
    fn renders_group_image_text_and_shape() {
        let mut root = SvgElement::new("svg", "root");
        let mut g = SvgElement::new("g", "g1");
        let mut rect = SvgElement::new("rect", "r1");
        rect.set_attribute("x", 0.0);
        rect.set_attribute("y", 0.0);
        rect.set_attribute("width", 10.0);
        rect.set_attribute("height", 10.0);
        rect.convert_to_path();
        g.sub_elements.push(rect);
        root.sub_elements.push(g);
        let mut img = SvgElement::new("image", "i1");
        img.set_attribute("width", 4.0);
        img.set_attribute("height", 3.0);
        root.sub_elements.push(img);
        let mut txt = SvgElement::new("text", "t1");
        txt.text = "Hi".to_string();
        txt.set_attribute("x", 5.0);
        txt.set_attribute("y", 20.0);
        root.sub_elements.push(txt);

        let mut target = RenderedSprite::new();
        Renderer.render_to_sprite(&mut target, &root);
        assert_eq!(target.num_children(), 3);
        // group 内包含 1 个 shape
        if let Some(child) = target.get_child_mut(0) {
            let el = child.get_element();
            assert_eq!(el.tag, "g");
            assert_eq!(el.sub_elements.len(), 1);
        }
        // image -> SVGBitmap 已 redraw，有 image draw
        if let Some(child) = target.get_child_mut(1) {
            let el = child.get_element();
            assert_eq!(el.tag, "image");
        }
        // text -> SVGTextField 有 text_draw
        if let Some(child) = target.get_child_mut(2) {
            let el = child.get_element();
            assert_eq!(el.tag, "text");
        }
        // 未识别且无 path 的标签被忽略（即使带子节点也不递归）
        let mut empty = SvgElement::new("q", "q1");
        assert!(render_element_to_editable(&empty).is_none());
        empty.sub_elements.push(SvgElement::new("g", "g2"));
        assert!(render_element_to_editable(&empty).is_none());
    }
}
