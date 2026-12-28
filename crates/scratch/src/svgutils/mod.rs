//! `svgutils/` 目录的 Rust 移植（SVG 造型导入、导出与路径/渲染几何）。
//!
//! 原版基于 Flash `XML`（E4X）与 `Graphics`/`Sprite`；本 crate：
//! - 用 [`xml::XmlNode`] 提供最小 XML 解析/序列化；
//! - [`element::SvgElement`] 保留原版属性字典、路径命令、变换矩阵、
//!   颜色解析（含 `getAttribute` 对假值的默认回退怪癖）；
//! - [`import_path::SVGImportPath`] 把 circle/ellipse/rect/line/polygon/
//!   polyline/line 与 SVG path `d` 转换为绝对 M/L/C/Q 命令；
//! - [`importer::SVGImporter`] 解析 SVG 树、继承属性、合并 transform、
//!   解析 `url(#id)` 引用并同步加载内嵌 `image`（data URI）；
//! - [`export::SVGExport`] 按原版字段顺序导出 SVG 文本；
//! - [`path::SVGPath`] 提供描边/渐变参数、渐变矩阵与贝塞尔展开几何；
//! - [`display_render::SVGDisplayRender`] 产出扁平绘制项与包围盒（无 Flash 显示树）。

pub mod display_render;
pub mod element;
pub mod export;
pub mod import_path;
pub mod importer;
pub mod path;
pub mod raster;
pub mod xml;

pub use display_render::{SvgDisplayRender, SvgDrawItem, SvgScene, SVGDisplayRender};
pub use element::{ShapeProperties, SvgElement, SvgImageDraw, SvgTextDraw, SvgValue};
pub use export::SVGExport;
pub use import_path::SVGImportPath;
pub use importer::SVGImporter;
pub use path::{
    path_bounds, SvgFillStyle, SvgGradientStop, SvgGradientType, SvgGraphicsCommand,
    SvgRenderedPath, SvgStrokeStyle, SvgWinding, SVGPath,
};
pub use raster::rasterize_scene;
pub use xml::XmlNode;

/// SVG 路径命令（绝对坐标；对应原版 `SVGElement.path` 数组里的命令数组）。
#[derive(Clone, Debug, PartialEq)]
pub enum PathCmd {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Q(f64, f64, f64, f64),
}

impl PathCmd {
    pub fn letter(&self) -> char {
        match self {
            PathCmd::M(..) => 'M',
            PathCmd::L(..) => 'L',
            PathCmd::C(..) => 'C',
            PathCmd::Q(..) => 'Q',
        }
    }

    /// 命令后数值参数（按原版数组顺序）。
    pub fn args(&self) -> Vec<f64> {
        match *self {
            PathCmd::M(x, y) | PathCmd::L(x, y) => vec![x, y],
            PathCmd::C(x1, y1, x2, y2, x, y) => vec![x1, y1, x2, y2, x, y],
            PathCmd::Q(x1, y1, x, y) => vec![x1, y1, x, y],
        }
    }

    pub fn last_point(&self) -> (f64, f64) {
        match *self {
            PathCmd::M(x, y) | PathCmd::L(x, y) => (x, y),
            PathCmd::C(_, _, _, _, x, y) | PathCmd::Q(_, _, x, y) => (x, y),
        }
    }

    /// 原版 `savePointsFromPath` 抽出的端点（M/L 取 (1,2)，C 取 (5,6)，Q 取 (3,4)）。
    pub fn saved_point(&self) -> (f64, f64) {
        self.last_point()
    }
}
