//! `SVGDisplayRender.as` 的 Rust 移植：把 `SvgElement` 树扁平化为绘制项列表
//! 并计算包围盒。
//!
//! 原版向 Flash `Sprite` 添加 `Bitmap`/`TextField`/`Shape` 显示对象；
//! 本 crate 无 Flash 显示树，改用 [`SvgDrawItem`] 描述可绘制内容。
//! 文本宽高仍使用 `watchers::approx_text_*` 近似（原版依赖 Flash 字体度量），
//! 路径包围盒按路径几何 + 描边宽度估算。

use crate::flash::{Matrix, Point, Rectangle};
use crate::svgutils::element::{SvgElement, SvgImageDraw, SvgTextDraw};
use crate::svgutils::{path_bounds, SVGPath, SvgRenderedPath};

#[derive(Clone, Debug)]
pub enum SvgDrawItem {
    Image(SvgImageDraw),
    Text(SvgTextDraw),
    Path {
        id: String,
        rendered: SvgRenderedPath,
        transform: Option<Matrix>,
        /// 局部路径包围盒（含描边扩展前的几何范围由 `path_bounds` 给出）
        local_bounds: Rectangle,
    },
}

impl SvgDrawItem {
    /// 计算绘制项在父坐标系中的包围盒（已应用 transform）。
    pub fn bounds(&self) -> Rectangle {
        match self {
            SvgDrawItem::Image(draw) => {
                // 原版先设置 Bitmap.x/y，再赋 transform.matrix；
                // Flash 中后者会整体覆盖 x/y，因此有 transform 时忽略 x/y 属性。
                let local = if draw.transform.is_some() {
                    Rectangle::new(0.0, 0.0, draw.bitmap.width as f64, draw.bitmap.height as f64)
                } else {
                    Rectangle::new(
                        draw.x,
                        draw.y,
                        draw.bitmap.width as f64,
                        draw.bitmap.height as f64,
                    )
                };
                apply_matrix_to_rect(draw.transform.as_ref(), &local)
            }
            SvgDrawItem::Text(draw) => {
                // Flash TextField 包围盒含 6/4 像素内边距；同上，有 transform 时 x/y 被覆盖。
                let local = if draw.transform.is_some() {
                    Rectangle::new(0.0, 0.0, draw.width + 6.0, draw.height + 4.0)
                } else {
                    Rectangle::new(draw.x, draw.y, draw.width + 6.0, draw.height + 4.0)
                };
                apply_matrix_to_rect(draw.transform.as_ref(), &local)
            }
            SvgDrawItem::Path {
                rendered,
                transform,
                local_bounds,
                ..
            } => {
                let mut local = *local_bounds;
                if let Some(stroke) = &rendered.stroke {
                    let half = stroke.width.abs() / 2.0;
                    local = Rectangle::new(
                        local.x - half,
                        local.y - half,
                        local.width + 2.0 * half,
                        local.height + 2.0 * half,
                    );
                }
                apply_matrix_to_rect(transform.as_ref(), &local)
            }
        }
    }

    fn translate_by(&mut self, dx: f64, dy: f64) {
        match self {
            SvgDrawItem::Image(draw) => {
                if let Some(m) = &mut draw.transform {
                    // 原版 child.x += -bounds.x：等价于在最外层左乘平移矩阵
                    m.tx += dx;
                    m.ty += dy;
                } else {
                    draw.x += dx;
                    draw.y += dy;
                }
            }
            SvgDrawItem::Text(draw) => {
                if let Some(m) = &mut draw.transform {
                    m.tx += dx;
                    m.ty += dy;
                } else {
                    draw.x += dx;
                    draw.y += dy;
                }
            }
            SvgDrawItem::Path { transform, .. } => {
                if let Some(m) = transform {
                    m.tx += dx;
                    m.ty += dy;
                } else {
                    *transform = Some(Matrix::new(1.0, 0.0, 0.0, 1.0, dx, dy));
                }
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SvgScene {
    pub items: Vec<SvgDrawItem>,
    pub bounds: Rectangle,
}

impl SvgScene {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            bounds: Rectangle::new(0.0, 0.0, 0.0, 0.0),
        }
    }
    pub fn width(&self) -> f64 {
        self.bounds.width
    }
    pub fn height(&self) -> f64 {
        self.bounds.height
    }
}

#[derive(Clone, Debug, Default)]
pub struct SVGDisplayRender {
    pub scene: SvgScene,
}

/// 兼容别名。
pub type SvgDisplayRender = SVGDisplayRender;

impl SVGDisplayRender {
    pub fn new() -> Self {
        Self::default()
    }

    /// 对应 `renderAsSprite(element, recenter)`。
    ///
    /// 返回扁平绘制场景；`recenter = true` 时把所有绘制项平移使包围盒左上角回到 (0,0)。
    pub fn render_as_sprite(&mut self, element: &SvgElement, recenter: bool) -> SvgScene {
        let mut items = Vec::new();
        for e in element.all_elements() {
            match e.tag.as_str() {
                "image" => {
                    items.push(SvgDrawItem::Image(e.render_image_on()));
                }
                "text" => {
                    if let Some(t) = e.render_text_on() {
                        items.push(SvgDrawItem::Text(t));
                    }
                }
                _ if !e.path.is_empty() => {
                    if let Some(rendered) = SVGPath::render(e) {
                        let local_bounds = path_bounds(&e.path)
                            .unwrap_or_else(|| Rectangle::new(0.0, 0.0, 0.0, 0.0));
                        items.push(SvgDrawItem::Path {
                            id: e.id.clone(),
                            rendered,
                            transform: e.transform.clone(),
                            local_bounds,
                        });
                    }
                }
                _ => {}
            }
        }
        let mut bounds = compute_scene_bounds(&items);
        if recenter && (bounds.x != 0.0 || bounds.y != 0.0) {
            let (dx, dy) = (-bounds.x, -bounds.y);
            for item in &mut items {
                item.translate_by(dx, dy);
            }
            bounds = Rectangle::new(0.0, 0.0, bounds.width, bounds.height);
        }
        self.scene = SvgScene { items, bounds };
        self.scene.clone()
    }

    pub fn render_sprite(element: &SvgElement, recenter: bool) -> SvgScene {
        let mut r = Self::new();
        r.render_as_sprite(element, recenter)
    }
}

fn compute_scene_bounds(items: &[SvgDrawItem]) -> Rectangle {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for item in items {
        let b = item.bounds();
        if !b.x.is_finite() || !b.width.is_finite() || !b.height.is_finite() {
            continue;
        }
        min_x = min_x.min(b.x);
        min_y = min_y.min(b.y);
        max_x = max_x.max(b.x + b.width);
        max_y = max_y.max(b.y + b.height);
    }
    if !min_x.is_finite() {
        return Rectangle::new(0.0, 0.0, 0.0, 0.0);
    }
    Rectangle::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

fn apply_matrix_to_rect(matrix: Option<&Matrix>, rect: &Rectangle) -> Rectangle {
    let Some(m) = matrix else {
        return *rect;
    };
    let corners = [
        Point::new(rect.x, rect.y),
        Point::new(rect.x + rect.width, rect.y),
        Point::new(rect.x + rect.width, rect.y + rect.height),
        Point::new(rect.x, rect.y + rect.height),
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for c in corners {
        let p = m.transform_point(c);
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    if !min_x.is_finite() {
        return *rect;
    }
    Rectangle::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::{SVGImportPath, SvgValue};

    #[test]
    fn flatten_render_scene_bounds_and_recenter() {
        let mut root = SvgElement::new("svg", "root");
        let mut r1 = SvgElement::new("rect", "r1");
        r1.set_attribute("x", "10");
        r1.set_attribute("y", "20");
        r1.set_attribute("width", "30");
        r1.set_attribute("height", "40");
        r1.set_attribute("fill", "#FF0000");
        r1.convert_to_path();
        root.sub_elements.push(r1);
        let mut r2 = SvgElement::new("rect", "r2");
        r2.set_attribute("x", "100");
        r2.set_attribute("y", "200");
        r2.set_attribute("width", "10");
        r2.set_attribute("height", "10");
        r2.set_attribute("transform", "translate(5, 6)");
        r2.transform = Some(Matrix::new(1.0, 0.0, 0.0, 1.0, 5.0, 6.0));
        r2.convert_to_path();
        root.sub_elements.push(r2);
        let mut render = SVGDisplayRender::new();
        let scene = render.render_as_sprite(&root, false);
        assert_eq!(scene.items.len(), 2);
        assert!((scene.bounds.x - 10.0).abs() < 1e-6);
        assert!((scene.bounds.y - 20.0).abs() < 1e-6);
        assert!((scene.bounds.width - 105.0).abs() < 1e-6);
        assert!((scene.bounds.height - 196.0).abs() < 1e-6);
        let centered = render.render_as_sprite(&root, true);
        assert!((centered.bounds.x).abs() < 1e-6);
        assert!((centered.bounds.y).abs() < 1e-6);
        assert!((centered.bounds.width - 105.0).abs() < 1e-6);
        assert!((centered.bounds.height - 196.0).abs() < 1e-6);
        let first_bounds = centered.items[0].bounds();
        assert!((first_bounds.x).abs() < 1e-6);
        assert!((first_bounds.y).abs() < 1e-6);

        // 文本与图像项
        let mut img_el = SvgElement::new("image", "img");
        img_el.bitmap = Some(crate::flash::BitmapData::new(20, 10));
        img_el.set_attribute("x", "5");
        img_el.set_attribute("y", "7");
        let mut text_el = SvgElement::new("text", "t");
        text_el.text = "Hi".to_string();
        text_el.set_attribute("x", "1");
        text_el.set_attribute("y", "2");
        text_el.set_attribute("font-size", "20");
        let mut svg = SvgElement::new("svg", "s");
        svg.sub_elements = vec![img_el, text_el];
        let scene2 = render.render_as_sprite(&svg, false);
        assert_eq!(scene2.items.len(), 2);
        assert!(matches!(scene2.items[0], SvgDrawItem::Image(_)));
        assert!(matches!(scene2.items[1], SvgDrawItem::Text(_)));

        // 渐变解析后的 Element fill 仍可渲染
        let mut grad = SvgElement::new("linearGradient", "g");
        grad.set_attribute("x1", "0");
        grad.set_attribute("x2", "1");
        let mut s1 = SvgElement::new("stop", "s1");
        s1.set_attribute("offset", "0");
        s1.set_attribute("stop-color", "#000000");
        let mut s2 = SvgElement::new("stop", "s2");
        s2.set_attribute("offset", "1");
        s2.set_attribute("stop-color", "#FFFFFF");
        grad.sub_elements = vec![s1, s2];
        let mut p = SvgElement::new("path", "p");
        let mut ip = SVGImportPath::new();
        p.set_attribute("d", "M0 0 L10 0 L10 10 Z");
        ip.generate_path_cmds(&mut p);
        p.set_attribute("fill", SvgValue::Element(Box::new(grad)));
        let mut svg3 = SvgElement::new("svg", "s");
        svg3.sub_elements.push(p);
        let scene3 = render.render_as_sprite(&svg3, false);
        assert_eq!(scene3.items.len(), 1);
    }

    #[test]
    fn image_transform_and_text_anchor_bounds() {
        let mut img_el = SvgElement::new("image", "img");
        img_el.bitmap = Some(crate::flash::BitmapData::new(10, 20));
        img_el.set_attribute("x", "4");
        img_el.set_attribute("y", "5");
        img_el.set_attribute("transform", "translate(100, 0) scale(2)");
        img_el.transform = Some(Matrix::new(2.0, 0.0, 0.0, 2.0, 100.0, 0.0));
        let mut svg = SvgElement::new("svg", "s");
        svg.sub_elements.push(img_el);
        let mut render = SVGDisplayRender::new();
        let scene = render.render_as_sprite(&svg, false);
        let b = scene.items[0].bounds();
        // transform.matrix 覆盖 Bitmap.x/y，局部 (0,0,10,20) 经 (2·x+100, 2·y) 变换
        assert!((b.x - 100.0).abs() < 1e-6);
        assert!((b.y - 0.0).abs() < 1e-6);
        assert!((b.width - 20.0).abs() < 1e-6);
        assert!((b.height - 40.0).abs() < 1e-6);
    }
}
