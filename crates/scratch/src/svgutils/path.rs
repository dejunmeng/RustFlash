//! `SVGPath.as` 的 Rust 移植：路径样式、渐变矩阵、贝塞尔展开与绘制命令生成。
//!
//! 原版通过 `flash.display.Graphics` 绘制；本 crate 产出等价的命令/样式数据，
//! 由未来软光栅渲染器消费。保留：
//! - 渐变包围盒只取每条命令的前两个参数（原版 `gradientBoxForPath` 怪癖）；
//! - `setGradient` 单色标时把 `getColorValue(number)` 落回默认灰色 0x808080；
//! - 三次贝塞尔展开为 4 段二次曲线（控制点/锚点序列与原版一致）。

use crate::flash::{Matrix, Point, Rectangle};
use crate::svgutils::{PathCmd, SvgElement, SvgValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvgGradientType {
    Linear,
    Radial,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgGradientStop {
    pub color: u32,
    pub alpha: f64,
    pub ratio: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SvgFillStyle {
    /// `beginFill(color, alpha)`。
    Solid { color: u32, alpha: f64 },
    /// `beginGradientFill(type, colors, alphas, ratios, matrix)`。
    Gradient {
        kind: SvgGradientType,
        stops: Vec<SvgGradientStop>,
        matrix: Matrix,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgStrokeStyle {
    pub width: f64,
    pub color: i32,
    pub alpha: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SvgGraphicsCommand {
    MoveTo { x: f64, y: f64 },
    LineTo { x: f64, y: f64 },
    CurveTo { control_x: f64, control_y: f64, anchor_x: f64, anchor_y: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvgWinding {
    NonZero,
    EvenOdd,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SvgRenderedPath {
    pub fill: Option<SvgFillStyle>,
    pub stroke: Option<SvgStrokeStyle>,
    pub commands: Vec<SvgGraphicsCommand>,
    pub winding: SvgWinding,
}

pub struct SVGPath;

impl SVGPath {
    /// 对应 `SVGPath.render(param1, graphics)`：返回绘制所需命令与样式。
    pub fn render(element: &SvgElement) -> Option<SvgRenderedPath> {
        if element.path.is_empty() {
            return None;
        }
        let box_rect = Self::gradient_box_for_path(&element.path);
        let (fill, stroke) = Self::border_and_fill(element, &box_rect);
        let mut commands = Vec::new();
        let mut last_x = 0.0f64;
        let mut last_y = 0.0f64;
        for cmd in &element.path {
            match *cmd {
                PathCmd::C(x1, y1, x2, y2, x, y) => {
                    draw_cubic_bezier(
                        Point::new(last_x, last_y),
                        Point::new(x1, y1),
                        Point::new(x2, y2),
                        Point::new(x, y),
                        &mut commands,
                    );
                }
                PathCmd::L(x, y) => commands.push(SvgGraphicsCommand::LineTo { x, y }),
                PathCmd::M(x, y) => commands.push(SvgGraphicsCommand::MoveTo { x, y }),
                PathCmd::Q(x1, y1, x, y) => {
                    commands.push(SvgGraphicsCommand::CurveTo {
                        control_x: x1,
                        control_y: y1,
                        anchor_x: x,
                        anchor_y: y,
                    });
                }
            }
            let (lx, ly) = cmd.last_point();
            last_x = lx;
            last_y = ly;
        }
        let winding = if element.get_string("fill-rule", "nonzero") == "nonzero" {
            SvgWinding::NonZero
        } else {
            SvgWinding::EvenOdd
        };
        Some(SvgRenderedPath {
            fill,
            stroke,
            commands,
            winding,
        })
    }

    /// 对应 `setBorderAndFill`。
    pub fn border_and_fill(
        element: &SvgElement,
        rect: &Rectangle,
    ) -> (Option<SvgFillStyle>, Option<SvgStrokeStyle>) {
        let opacity = element.get_number("opacity", 1.0).max(0.0).min(1.0);
        let stroke = match element.get_attribute("stroke") {
            Some(v) if v.is_truthy() && v.to_attr_string() != "none" => Some(SvgStrokeStyle {
                width: element.get_number("stroke-width", 1.0),
                color: element.get_color_value(v),
                alpha: opacity,
            }),
            _ => None,
        };
        let fill_val = element.get_attribute_or("fill", SvgValue::String("black".into()));
        let fill = if fill_val.to_attr_string() != "none" {
            match &fill_val {
                SvgValue::Element(gradient) => Self::gradient_fill(gradient, rect, opacity),
                other => Some(SvgFillStyle::Solid {
                    color: element.get_color_value(other) as u32,
                    alpha: opacity,
                }),
            }
        } else {
            // 原版用 0xFFFFFF + alpha 0.01 占位透明填充
            Some(SvgFillStyle::Solid {
                color: 16777215,
                alpha: 0.01,
            })
        };
        (fill, stroke)
    }

    /// 对应 `setGradient`。
    pub fn gradient_fill(
        gradient: &SvgElement,
        rect: &Rectangle,
        opacity: f64,
    ) -> Option<SvgFillStyle> {
        let mut colors = Vec::new();
        let mut alphas = Vec::new();
        let mut ratios = Vec::new();
        for stop in &gradient.sub_elements {
            let color_val = stop.get_attribute_or("stop-color", SvgValue::Number(0.0));
            // 原版 getColorValue 的参数若为 Number 0（缺省值）会走非 String 分支 -> 0x808080
            colors.push(stop.get_color_value(&color_val) as u32);
            let stop_opacity = stop.get_number("stop-opacity", 1.0);
            alphas.push(stop_opacity * opacity);
            ratios.push(255.0 * stop.get_number("offset", 0.0));
        }
        if colors.is_empty() {
            return Some(SvgFillStyle::Solid {
                color: 8421504,
                alpha: 1.0,
            });
        }
        if colors.len() == 1 {
            // 原版 `param2.getColorValue(_loc_5[0])` 传入 Number -> 返回默认灰
            let v = SvgValue::Number(colors[0] as f64);
            let color = gradient.get_color_value(&v) as u32;
            return Some(SvgFillStyle::Solid {
                color,
                alpha: 1.0,
            });
        }
        let stops: Vec<SvgGradientStop> = (0..colors.len())
            .map(|i| SvgGradientStop {
                color: colors[i],
                alpha: alphas[i],
                ratio: ratios[i],
            })
            .collect();
        let (kind, matrix) = if gradient.tag == "linearGradient" {
            (SvgGradientType::Linear, Self::linear_gradient_matrix(gradient, rect))
        } else if gradient.tag == "radialGradient" {
            (SvgGradientType::Radial, Self::radial_gradient_matrix(gradient, rect))
        } else {
            return None;
        };
        Some(SvgFillStyle::Gradient {
            kind,
            stops,
            matrix,
        })
    }

    /// 对应 `linearGradientMatrix`（原版反编译把 createGradientBox 调用写到临时对象上；
    /// 这里按实际使 `createGradientBox` 作用于返回矩阵，文档标注该反编译伪影）。
    pub fn linear_gradient_matrix(gradient: &SvgElement, rect: &Rectangle) -> Matrix {
        let x1 = gradient.get_number("x1", 0.0);
        let y1 = gradient.get_number("y1", 0.0);
        let x2 = gradient.get_number("x2", 1.0);
        let y2 = gradient.get_number("y2", 1.0);
        let angle = (y2 - y1).atan2(x2 - x1);
        create_gradient_box(rect.width, rect.height, angle, rect.x, rect.y)
    }

    /// 对应 `radialGradientMatrix`。
    pub fn radial_gradient_matrix(gradient: &SvgElement, rect: &Rectangle) -> Matrix {
        let user_space = gradient.get_string("gradientUnits", "") == "userSpaceOnUse";
        let mut r = gradient.get_number("r", 0.5).max(0.0);
        let mut cx = rect.x + rect.width * gradient.get_number("cx", 0.5);
        let mut cy = rect.y + rect.height * gradient.get_number("cy", 0.5);
        if user_space {
            r = gradient.get_number("r", 0.0).max(0.0) / rect.width;
            cx = gradient.get_number("cx", rect.width / 2.0);
            cy = gradient.get_number("cy", rect.height / 2.0);
        }
        let rx = rect.width * r;
        let ry = rect.height * r;
        create_gradient_box(2.0 * rx, 2.0 * ry, 0.0, cx - rx, cy - ry)
    }

    /// 对应 `gradientBoxForPath`：只扫描每条命令的 `[1],[2]` 两个坐标。
    pub fn gradient_box_for_path(path: &[PathCmd]) -> Rectangle {
        if path.is_empty() {
            return Rectangle::new(0.0, 0.0, 0.0, 0.0);
        }
        let first = path[0].args();
        let mut min_x = first.first().copied().unwrap_or(0.0);
        let mut min_y = first.get(1).copied().unwrap_or(0.0);
        let mut max_x = min_x;
        let mut max_y = min_y;
        for c in path {
            let args = c.args();
            let x = args.first().copied().unwrap_or(0.0);
            let y = args.get(1).copied().unwrap_or(0.0);
            if x < min_x {
                min_x = x;
            }
            if y < min_y {
                min_y = y;
            }
            if x > max_x {
                max_x = x;
            }
            if y > max_y {
                max_y = y;
            }
        }
        Rectangle::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }
}

/// Flash `Matrix.createGradientBox(width, height, rotation, tx, ty)`。
pub fn create_gradient_box(
    width: f64,
    height: f64,
    rotation: f64,
    tx: f64,
    ty: f64,
) -> Matrix {
    let cos = rotation.cos();
    let sin = rotation.sin();
    Matrix::new(
        cos * (width / 1638.4),
        sin * (width / 1638.4),
        -sin * (height / 1638.4),
        cos * (height / 1638.4),
        tx + width / 2.0,
        ty + height / 2.0,
    )
}

fn point_on_segment(p1: Point, p2: Point, t: f64) -> Point {
    Point::new(
        p1.x + (p2.x - p1.x) * t,
        p1.y + (p2.y - p1.y) * t,
    )
}

/// 对应 `drawCubicBezier`：把三次贝塞尔拆成 4 段 `CURVE_TO`（控制点+锚点）。
///
/// 原版反编译器对 `_loc_13.x` / `_loc_14.x` 赋值显示成重复调用
/// `pointOnSegment(...).x = ...` 的伪影；这里按语义修正为对点对象的修改。
pub fn draw_cubic_bezier(
    start: Point,
    c1: Point,
    c2: Point,
    end: Point,
    out: &mut Vec<SvgGraphicsCommand>,
) {
    let p8 = point_on_segment(start, c1, 3.0 / 4.0);
    let p9 = point_on_segment(end, c2, 3.0 / 4.0);
    let dx = (end.x - start.x) / 16.0;
    let dy = (end.y - start.y) / 16.0;
    let p12 = point_on_segment(start, c1, 3.0 / 8.0);
    let p13_base = point_on_segment(p8, p9, 3.0 / 8.0);
    let p13 = Point::new(p13_base.x - dx, p13_base.y - dy);
    let p14_base = point_on_segment(p9, p8, 3.0 / 8.0);
    let p14 = Point::new(p14_base.x + dx, p14_base.y + dy);
    let p15 = point_on_segment(end, c2, 3.0 / 8.0);
    let p16 = point_on_segment(p12, p13, 1.0 / 2.0);
    let p17 = point_on_segment(p8, p9, 1.0 / 2.0);
    let p18 = point_on_segment(p14, p15, 1.0 / 2.0);
    let pts = [p12, p16, p13, p17, p14, p18, p15, end];
    for pair in pts.chunks_exact(2) {
        out.push(SvgGraphicsCommand::CurveTo {
            control_x: pair[0].x,
            control_y: pair[0].y,
            anchor_x: pair[1].x,
            anchor_y: pair[1].y,
        });
    }
}

/// 由路径命令估算几何包围盒（供 SVGDisplayRender / SVGExport 使用）。
pub fn path_bounds(path: &[PathCmd]) -> Option<Rectangle> {
    if path.is_empty() {
        return None;
    }
    let mut bb = BoundsAcc::default();
    let mut cur = (0.0f64, 0.0f64);
    for cmd in path {
        match *cmd {
            PathCmd::M(x, y) | PathCmd::L(x, y) => {
                bb.include(x, y);
                cur = (x, y);
            }
            PathCmd::Q(cx, cy, x, y) => {
                bb.include(cur.0, cur.1);
                bb.include(cx, cy);
                bb.include(x, y);
                // 二次贝塞尔极值 t=(p0-p1)/(p0-2p1+p2)
                for (p0, p1, p2) in [(cur.0, cx, x), (cur.1, cy, y)] {
                    let denom = p0 - 2.0 * p1 + p2;
                    if denom.abs() > 1e-12 {
                        let t = (p0 - p1) / denom;
                        if t > 0.0 && t < 1.0 {
                            let v = (1.0 - t) * (1.0 - t) * p0
                                + 2.0 * (1.0 - t) * t * p1
                                + t * t * p2;
                            if (p0, p1, p2) == (cur.0, cx, x) {
                                let vy = (1.0 - t) * (1.0 - t) * cur.1
                                    + 2.0 * (1.0 - t) * t * cy
                                    + t * t * y;
                                bb.include(v, vy);
                            } else {
                                let vx = (1.0 - t) * (1.0 - t) * cur.0
                                    + 2.0 * (1.0 - t) * t * cx
                                    + t * t * x;
                                bb.include(vx, v);
                            }
                        }
                    }
                }
                cur = (x, y);
            }
            PathCmd::C(x1, y1, x2, y2, x, y) => {
                bb.include(cur.0, cur.1);
                bb.include(x1, y1);
                bb.include(x2, y2);
                bb.include(x, y);
                for t in cubic_extrema(cur.0, x1, x2, x) {
                    bb.include(cubic_at(cur.0, x1, x2, x, t), cubic_at(cur.1, y1, y2, y, t));
                }
                for t in cubic_extrema(cur.1, y1, y2, y) {
                    bb.include(cubic_at(cur.0, x1, x2, x, t), cubic_at(cur.1, y1, y2, y, t));
                }
                cur = (x, y);
            }
        }
    }
    bb.finish()
}

#[derive(Default)]
struct BoundsAcc {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    has: bool,
}

impl BoundsAcc {
    fn include(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if !self.has {
            self.min_x = x;
            self.max_x = x;
            self.min_y = y;
            self.max_y = y;
            self.has = true;
        } else {
            self.min_x = self.min_x.min(x);
            self.max_x = self.max_x.max(x);
            self.min_y = self.min_y.min(y);
            self.max_y = self.max_y.max(y);
        }
    }
    fn finish(self) -> Option<Rectangle> {
        if !self.has {
            return None;
        }
        Some(Rectangle::new(
            self.min_x,
            self.min_y,
            self.max_x - self.min_x,
            self.max_y - self.min_y,
        ))
    }
}

fn cubic_at(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    mt * mt * mt * p0 + 3.0 * mt * mt * t * p1 + 3.0 * mt * t * t * p2 + t * t * t * p3
}

fn cubic_extrema(p0: f64, p1: f64, p2: f64, p3: f64) -> Vec<f64> {
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = p1 - p0;
    let mut ts = Vec::new();
    if a.abs() < 1e-12 {
        if b.abs() > 1e-12 {
            let t = -c / b;
            if t > 0.0 && t < 1.0 {
                ts.push(t);
            }
        }
        return ts;
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return ts;
    }
    let r = disc.sqrt();
    for t in [(-b + r) / (2.0 * a), (-b - r) / (2.0 * a)] {
        if t > 0.0 && t < 1.0 {
            ts.push(t);
        }
    }
    ts
}

/// 仅让 SvgValue 导入保持可见（供兼容扩展）。
const _: Option<SvgValue> = None;

#[cfg(test)]
mod tests {
    use super::*;

    fn path_el(d: &str) -> SvgElement {
        let mut e = SvgElement::new("path", "p");
        e.set_attribute("d", d);
        e.update_path();
        e
    }

    #[test]
    fn gradient_box_and_cubic_bezier_expansion() {
        let path = vec![
            PathCmd::M(0.0, 0.0),
            PathCmd::C(10.0, 20.0, 30.0, 40.0, 100.0, 50.0),
            PathCmd::L(5.0, 60.0),
        ];
        let r = SVGPath::gradient_box_for_path(&path);
        // 原版只取每条命令的前两个参数：M(0,0)、C(10,20)、L(5,60)
        assert_eq!(r, Rectangle::new(0.0, 0.0, 10.0, 60.0));

        let mut cmds = Vec::new();
        draw_cubic_bezier(
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(20.0, 10.0),
            Point::new(30.0, 10.0),
            &mut cmds,
        );
        assert_eq!(cmds.len(), 4);
        match &cmds[3] {
            SvgGraphicsCommand::CurveTo {
                control_x,
                control_y,
                anchor_x,
                anchor_y,
            } => {
                assert!((*anchor_x - 30.0).abs() < 1e-9);
                assert!((*anchor_y - 10.0).abs() < 1e-9);
                assert!((*control_x - 26.25).abs() < 1e-9);
                assert!((*control_y - 10.0).abs() < 1e-9);
            }
            other => panic!("{:?}", other),
        }
    }

    #[test]
    fn render_simple_rect_and_gradient_style() {
        let mut rect = SvgElement::new("rect", "r");
        rect.set_attribute("width", "10");
        rect.set_attribute("height", "20");
        rect.set_attribute("fill", "#FF0000");
        rect.set_attribute("stroke", "#00FF00");
        rect.set_attribute("stroke-width", "2");
        rect.set_attribute("opacity", "0.5");
        rect.convert_to_path();
        let rendered = SVGPath::render(&rect).unwrap();
        assert_eq!(rendered.commands.len(), 5);
        assert_eq!(
            rendered.fill,
            Some(SvgFillStyle::Solid {
                color: 0xFF0000,
                alpha: 0.5
            })
        );
        assert_eq!(
            rendered.stroke,
            Some(SvgStrokeStyle {
                width: 2.0,
                color: 0x00FF00,
                alpha: 0.5
            })
        );
        assert_eq!(rendered.winding, SvgWinding::NonZero);
        rect.set_attribute("fill-rule", "evenodd");
        assert_eq!(SVGPath::render(&rect).unwrap().winding, SvgWinding::EvenOdd);
        // transparent fill-none
        rect.set_attribute("fill", "none");
        assert_eq!(
            SVGPath::render(&rect).unwrap().fill,
            Some(SvgFillStyle::Solid {
                color: 16777215,
                alpha: 0.01
            })
        );
    }

    #[test]
    fn gradient_matrices_and_single_stop_quirk() {
        let mut grad = SvgElement::new("linearGradient", "g");
        grad.set_attribute("x1", "0");
        grad.set_attribute("y1", "0");
        grad.set_attribute("x2", "10");
        grad.set_attribute("y2", "10");
        let mut s1 = SvgElement::new("stop", "s1");
        s1.set_attribute("offset", "0");
        s1.set_attribute("stop-color", "#FF0000");
        let mut s2 = SvgElement::new("stop", "s2");
        s2.set_attribute("offset", "1");
        s2.set_attribute("stop-color", "#0000FF");
        s2.set_attribute("stop-opacity", "0.5");
        grad.sub_elements = vec![s1, s2];
        let rect = Rectangle::new(0.0, 0.0, 100.0, 50.0);
        let fill = SVGPath::gradient_fill(&grad, &rect, 1.0).unwrap();
        match fill {
            SvgFillStyle::Gradient { kind, stops, matrix } => {
                assert_eq!(kind, SvgGradientType::Linear);
                assert_eq!(stops[0].color, 0xFF0000);
                assert_eq!(stops[0].ratio, 0.0);
                assert_eq!(stops[1].color, 0x0000FF);
                assert_eq!(stops[1].alpha, 0.5);
                assert_eq!(stops[1].ratio, 255.0);
                let expected = create_gradient_box(100.0, 50.0, std::f64::consts::FRAC_PI_4, 0.0, 0.0);
                assert!((matrix.a - expected.a).abs() < 1e-10);
                assert!((matrix.d - expected.d).abs() < 1e-10);
                assert_eq!((matrix.tx, matrix.ty), (50.0, 25.0));
            }
            other => panic!("{:?}", other),
        }
        // 单 stop 原版颜色 bug -> 0x808080（alpha 默认 1）
        grad.sub_elements.truncate(1);
        assert_eq!(
            SVGPath::gradient_fill(&grad, &rect, 0.8),
            Some(SvgFillStyle::Solid {
                color: 0x808080,
                alpha: 1.0
            })
        );
        // 无 stop -> 灰色
        grad.sub_elements.clear();
        assert_eq!(
            SVGPath::gradient_fill(&grad, &rect, 1.0),
            Some(SvgFillStyle::Solid {
                color: 0x808080,
                alpha: 1.0
            })
        );
        let mut rgrad = SvgElement::new("radialGradient", "rg");
        rgrad.set_attribute("gradientUnits", "userSpaceOnUse");
        rgrad.set_attribute("r", "25");
        rgrad.set_attribute("cx", "50");
        rgrad.set_attribute("cy", "25");
        let m = SVGPath::radial_gradient_matrix(&rgrad, &Rectangle::new(0.0, 0.0, 100.0, 50.0));
        let exp = create_gradient_box(50.0, 25.0, 0.0, 25.0, 12.5);
        assert!((m.a - exp.a).abs() < 1e-10);
        assert_eq!((m.tx, m.ty), (50.0, 25.0));
        let _ = path_el("M0 0");
    }
}
