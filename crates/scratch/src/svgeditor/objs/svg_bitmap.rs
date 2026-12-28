//! `SVGBitmap.as`：内嵌位图对象的可编辑包装（`renderImageOn` 结果为数据模型）。

use crate::flash::{Matrix, Rectangle};
use crate::svgutils::{SvgElement, SvgImageDraw};
use super::SvgEditable;

#[derive(Clone, Debug)]
pub struct SVGBitmap {
    pub element: SvgElement,
    pub transform: Matrix,
    pub image: Option<SvgImageDraw>,
}

impl SVGBitmap {
    pub fn new(element: SvgElement) -> Self {
        Self {
            element,
            transform: Matrix::identity(),
            image: None,
        }
    }

    pub fn with_image(mut self, image: Option<SvgImageDraw>) -> Self {
        self.image = image;
        self
    }

    /// 对应 `clone()`：浅拷贝元素、复制矩阵并重绘。
    pub fn clone_obj(&self) -> SVGBitmap {
        let mut c = SVGBitmap::new(self.element.clone_element());
        c.transform = self.transform;
        c.image = self.image.clone();
        c.redraw();
        c
    }
}

impl SvgEditable for SVGBitmap {
    fn get_element(&mut self) -> SvgElement {
        self.element.transform = Some(self.transform);
        self.element.clone_element()
    }

    fn redraw(&mut self) {
        self.image = Some(self.element.render_image_on());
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
        if let Some(img) = &self.image {
            Rectangle::new(img.x, img.y, img.bitmap.width as f64, img.bitmap.height as f64)
        } else {
            let img = self.element.render_image_on();
            Rectangle::new(img.x, img.y, img.bitmap.width as f64, img.bitmap.height as f64)
        }
    }
}
