//! `SVGImportPath.as` 的 Rust 移植：把 SVG 基本图形与 `d` 属性转换为
//! 绝对坐标的 `M/L/C/Q` 路径命令列表。
//!
//! 精确保留原版解析怪癖：
//! - `A/a` 弧命令被替换为 `M` 到弧终点（原版不实现弧）；
//! - 平滑曲线 `S/s/T/t` 的控制点按“延长上一条控制点”公式计算；
//! - 只有第一个 `M` 会记录闭合起点 `startX/startY`（后续子路径不更新）；
//! - `Z/z` 输出一条 `L` 回到起始点而不是关闭命令；
//! - 相对命令全部基于命令前的 `lastX/lastY`（先算局部变量再统一更新）。

use crate::svgutils::{PathCmd, SvgElement, SvgValue};

#[derive(Clone, Debug, Default)]
pub struct SVGImportPath {
    first_move: bool,
    start_x: f64,
    start_y: f64,
    last_x: f64,
    last_y: f64,
    last_cx: f64,
    last_cy: f64,
}

impl SVGImportPath {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn generate_path_cmds(&mut self, elem: &mut SvgElement) {
        let path = match elem.tag.as_str() {
            "circle" | "ellipse" => self.cmds_for_circle_or_ellipse(elem),
            "line" => self.cmds_for_line(elem),
            "path" => self.cmds_for_path(elem),
            "polygon" => self.cmds_for_polygon(elem),
            "polyline" => self.cmds_for_polyline(elem),
            "rect" => self.cmds_for_rect(elem),
            _ => return,
        };
        elem.path = path;
    }

    fn cmds_for_circle_or_ellipse(&self, elem: &SvgElement) -> Vec<PathCmd> {
        let cx = elem.get_number("cx", 100.0);
        let cy = elem.get_number("cy", 100.0);
        let (rx, ry) = if elem.tag == "circle" {
            let r = elem.get_number("r", 10.0);
            (r, r)
        } else {
            (elem.get_number("rx", 10.0), elem.get_number("ry", 5.0))
        };
        vec![
            PathCmd::M(cx, cy - ry),
            self.quarter_circle(true, cx, cy - ry, cx + rx, cy),
            self.quarter_circle(false, cx + rx, cy, cx, cy + ry),
            self.quarter_circle(true, cx, cy + ry, cx - rx, cy),
            self.quarter_circle(false, cx - rx, cy, cx, cy - ry),
        ]
    }

    fn quarter_circle(&self, first: bool, x: f64, y: f64, x2: f64, y2: f64) -> PathCmd {
        let k = 0.551784f64;
        let dx = x2 - x;
        let dy = y2 - y;
        if first {
            PathCmd::C(x + k * dx, y, x2, y2 - k * dy, x2, y2)
        } else {
            PathCmd::C(x, y + k * dy, x2 - k * dx, y2, x2, y2)
        }
    }

    fn cmds_for_line(&self, elem: &SvgElement) -> Vec<PathCmd> {
        vec![
            PathCmd::M(
                elem.get_number("x1", 0.0),
                elem.get_number("y1", 0.0),
            ),
            PathCmd::L(
                elem.get_number("x2", 0.0),
                elem.get_number("y2", 0.0),
            ),
        ]
    }

    fn cmds_for_polygon(&self, elem: &SvgElement) -> Vec<PathCmd> {
        let mut cmds = self.cmds_for_polyline(elem);
        if cmds.is_empty() {
            return cmds;
        }
        if let PathCmd::M(x, y) = cmds[0] {
            cmds.push(PathCmd::L(x, y));
        }
        cmds
    }

    fn cmds_for_polyline(&self, elem: &SvgElement) -> Vec<PathCmd> {
        let mut cmds = Vec::new();
        let points_attr = elem.get_attribute_or("points", SvgValue::String(String::new()));
        let points_text = match &points_attr {
            SvgValue::String(s) => s.clone(),
            other => other.to_attr_string(),
        };
        let nums = elem.extract_numeric_args(&points_text);
        if nums.len() < 4 {
            return cmds;
        }
        cmds.push(PathCmd::M(nums[0], nums[1]));
        let mut i = 2usize;
        while i + 1 < nums.len() {
            cmds.push(PathCmd::L(nums[i], nums[i + 1]));
            i += 2;
        }
        cmds
    }

    fn cmds_for_rect(&self, elem: &SvgElement) -> Vec<PathCmd> {
        let x = elem.get_number("x", 0.0);
        let y = elem.get_number("y", 0.0);
        let w = elem.get_number("width", 10.0);
        let h = elem.get_number("height", 10.0);
        vec![
            PathCmd::M(x, y),
            PathCmd::L(x + w, y),
            PathCmd::L(x + w, y + h),
            PathCmd::L(x, y + h),
            PathCmd::L(x, y),
        ]
    }

    fn cmds_for_path(&mut self, elem: &SvgElement) -> Vec<PathCmd> {
        let mut out = Vec::new();
        self.first_move = true;
        self.start_x = 0.0;
        self.start_y = 0.0;
        self.last_x = 0.0;
        self.last_y = 0.0;
        self.last_cx = 0.0;
        self.last_cy = 0.0;
        let d_attr = elem.get_attribute_or("d", SvgValue::String(String::new()));
        let d = match d_attr {
            SvgValue::String(s) => s,
            other => other.to_attr_string(),
        };
        // 原版正则 `[A-DF-Za-df-z][^A-Za-df-z]*`：e 保留在数字里（指数），
        // E 会被视为命令字母分隔（原版大小写字符类如此）。
        let mut segments: Vec<(char, String)> = Vec::new();
        let mut cur: Option<(char, String)> = None;
        for ch in d.chars() {
            if is_path_command_letter(ch) {
                if let Some(v) = cur.take() {
                    segments.push(v);
                }
                cur = Some((ch, String::new()));
            } else if let Some((_, rest)) = cur.as_mut() {
                rest.push(ch);
            }
        }
        if let Some(v) = cur.take() {
            segments.push(v);
        }
        for (cmd_ch, rest) in segments {
            let mut args = elem.extract_numeric_args(&rest);
            let arg_count = path_cmd_arg_count(cmd_ch);
            match arg_count {
                Some(0) => {
                    out.push(self.simple_path_command(cmd_ch, &args));
                    continue;
                }
                None => continue,
                Some(n) => {
                    while args.len() >= n {
                        out.push(self.simple_path_command(cmd_ch, &args));
                        args.drain(0..n);
                    }
                }
            }
        }
        out
    }

    fn simple_path_command(&mut self, cmd: char, args: &[f64]) -> PathCmd {
        let get = |i: usize| args.get(i).copied().unwrap_or(f64::NAN);
        match cmd {
            'A' => self.arc_cmd(args, false),
            'a' => self.arc_cmd(args, true),
            'C' => self.cubic_curve_cmd(args, false),
            'c' => self.cubic_curve_cmd(args, true),
            'H' => self.h_line_cmd(get(0)),
            'h' => self.h_line_cmd(self.last_x + get(0)),
            'L' => {
                let (x, y) = self.absolute_args(args);
                self.line_cmd(x, y)
            }
            'l' => {
                let (x, y) = self.relative_args(args);
                self.line_cmd(x, y)
            }
            'M' => {
                let (x, y) = self.absolute_args(args);
                self.move_cmd(x, y)
            }
            'm' => {
                let (x, y) = self.relative_args(args);
                self.move_cmd(x, y)
            }
            'Q' => self.quadratic_curve_cmd(args, false),
            'q' => self.quadratic_curve_cmd(args, true),
            'S' => self.cubic_curve_smooth_cmd(args, false),
            's' => self.cubic_curve_smooth_cmd(args, true),
            'T' => self.quadratic_curve_smooth_cmd(args, false),
            't' => self.quadratic_curve_smooth_cmd(args, true),
            'V' => self.v_line_cmd(get(0)),
            'v' => self.v_line_cmd(self.last_y + get(0)),
            'Z' | 'z' => self.close_path(),
            _ => PathCmd::M(self.last_x, self.last_y),
        }
    }

    fn absolute_args(&mut self, args: &[f64]) -> (f64, f64) {
        let x = args.first().copied().unwrap_or(f64::NAN);
        let y = args.get(1).copied().unwrap_or(f64::NAN);
        self.last_x = x;
        self.last_y = y;
        (x, y)
    }

    fn relative_args(&mut self, args: &[f64]) -> (f64, f64) {
        let dx = args.first().copied().unwrap_or(f64::NAN);
        let dy = args.get(1).copied().unwrap_or(f64::NAN);
        self.last_x += dx;
        self.last_y += dy;
        (self.last_x, self.last_y)
    }

    fn arc_cmd(&mut self, args: &[f64], relative: bool) -> PathCmd {
        let x = args.get(5).copied().unwrap_or(f64::NAN);
        let y = args.get(6).copied().unwrap_or(f64::NAN);
        self.last_x = if relative { self.last_x + x } else { x };
        self.last_y = if relative { self.last_y + y } else { y };
        PathCmd::M(self.last_x, self.last_y)
    }

    fn close_path(&mut self) -> PathCmd {
        self.last_x = self.start_x;
        self.last_y = self.start_y;
        self.first_move = true;
        PathCmd::L(self.last_x, self.last_y)
    }

    fn h_line_cmd(&mut self, x: f64) -> PathCmd {
        self.last_x = x;
        PathCmd::L(self.last_x, self.last_y)
    }

    fn line_cmd(&self, x: f64, y: f64) -> PathCmd {
        // args 已更新 lastX/lastY；保留 x/y 参数避免未使用告警
        let _ = (x, y);
        PathCmd::L(self.last_x, self.last_y)
    }

    fn move_cmd(&mut self, x: f64, y: f64) -> PathCmd {
        let _ = (x, y);
        if self.first_move {
            self.start_x = self.last_x;
            self.start_y = self.last_y;
            self.last_cx = self.last_x;
            self.last_cy = self.last_y;
            self.first_move = false;
        }
        PathCmd::M(self.last_x, self.last_y)
    }

    fn v_line_cmd(&mut self, y: f64) -> PathCmd {
        self.last_y = y;
        PathCmd::L(self.last_x, self.last_y)
    }

    fn cubic_curve_cmd(&mut self, args: &[f64], relative: bool) -> PathCmd {
        let get = |i: usize| args.get(i).copied().unwrap_or(f64::NAN);
        let x1 = if relative { self.last_x + get(0) } else { get(0) };
        let y1 = if relative { self.last_y + get(1) } else { get(1) };
        self.last_cx = if relative { self.last_x + get(2) } else { get(2) };
        self.last_cy = if relative { self.last_y + get(3) } else { get(3) };
        self.last_x = if relative { self.last_x + get(4) } else { get(4) };
        self.last_y = if relative { self.last_y + get(5) } else { get(5) };
        PathCmd::C(x1, y1, self.last_cx, self.last_cy, self.last_x, self.last_y)
    }

    fn cubic_curve_smooth_cmd(&mut self, args: &[f64], relative: bool) -> PathCmd {
        let get = |i: usize| args.get(i).copied().unwrap_or(f64::NAN);
        let x1 = self.last_x + (self.last_x - self.last_cx);
        let y1 = self.last_y + (self.last_y - self.last_cy);
        self.last_cx = if relative { self.last_x + get(0) } else { get(0) };
        self.last_cy = if relative { self.last_y + get(1) } else { get(1) };
        self.last_x = if relative { self.last_x + get(2) } else { get(2) };
        self.last_y = if relative { self.last_y + get(3) } else { get(3) };
        PathCmd::C(x1, y1, self.last_cx, self.last_cy, self.last_x, self.last_y)
    }

    fn quadratic_curve_cmd(&mut self, args: &[f64], relative: bool) -> PathCmd {
        let get = |i: usize| args.get(i).copied().unwrap_or(f64::NAN);
        self.last_cx = if relative { self.last_x + get(0) } else { get(0) };
        self.last_cy = if relative { self.last_y + get(1) } else { get(1) };
        self.last_x = if relative { self.last_x + get(2) } else { get(2) };
        self.last_y = if relative { self.last_y + get(3) } else { get(3) };
        PathCmd::Q(self.last_cx, self.last_cy, self.last_x, self.last_y)
    }

    fn quadratic_curve_smooth_cmd(&mut self, args: &[f64], relative: bool) -> PathCmd {
        let get = |i: usize| args.get(i).copied().unwrap_or(f64::NAN);
        self.last_cx = self.last_x + (self.last_x - self.last_cx);
        self.last_cy = self.last_y + (self.last_y - self.last_cy);
        self.last_x = if relative { self.last_x + get(0) } else { get(0) };
        self.last_y = if relative { self.last_y + get(1) } else { get(1) };
        PathCmd::Q(self.last_cx, self.last_cy, self.last_x, self.last_y)
    }
}

fn is_path_command_letter(ch: char) -> bool {
    matches!(ch, 'A'..='D' | 'F'..='Z' | 'a'..='d' | 'f'..='z')
}

fn path_cmd_arg_count(cmd: char) -> Option<usize> {
    match cmd {
        'A' | 'a' => Some(7),
        'C' | 'c' => Some(6),
        'H' | 'h' | 'V' | 'v' => Some(1),
        'L' | 'l' | 'M' | 'm' | 'T' | 't' => Some(2),
        'Q' | 'q' | 'S' | 's' => Some(4),
        'Z' | 'z' => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elem_with_attr(tag: &str, name: &str, value: impl Into<SvgValue>) -> SvgElement {
        let mut e = SvgElement::new(tag, "t");
        e.set_attribute(name, value);
        e
    }

    #[test]
    fn shapes_rect_and_circle_paths() {
        let mut rect = SvgElement::new("rect", "r");
        rect.set_attribute("x", "10");
        rect.set_attribute("y", "20");
        rect.set_attribute("width", "30");
        rect.set_attribute("height", "40");
        let mut ip = SVGImportPath::new();
        ip.generate_path_cmds(&mut rect);
        assert_eq!(
            rect.path,
            vec![
                PathCmd::M(10.0, 20.0),
                PathCmd::L(40.0, 20.0),
                PathCmd::L(40.0, 60.0),
                PathCmd::L(10.0, 60.0),
                PathCmd::L(10.0, 20.0),
            ]
        );
        let mut circle = SvgElement::new("circle", "c");
        circle.set_attribute("cx", "50");
        circle.set_attribute("cy", "50");
        circle.set_attribute("r", "10");
        ip.generate_path_cmds(&mut circle);
        assert_eq!(circle.path[0], PathCmd::M(50.0, 40.0));
        assert!(matches!(circle.path[1], PathCmd::C(..)));
        assert_eq!(circle.path.len(), 5);
    }

    #[test]
    fn path_relative_commands_and_quirks() {
        let mut path = elem_with_attr("path", "d", "M10 10 l5 0 v10 h-5 z");
        let mut ip = SVGImportPath::new();
        ip.generate_path_cmds(&mut path);
        assert_eq!(
            path.path,
            vec![
                PathCmd::M(10.0, 10.0),
                PathCmd::L(15.0, 10.0),
                PathCmd::L(15.0, 20.0),
                PathCmd::L(10.0, 20.0),
                PathCmd::L(10.0, 10.0),
            ]
        );
        // 相对三次曲线与弧命令
        let mut p2 = elem_with_attr("path", "d", "M1 2 c1 1 2 2 3 3 s1 1 2 2 a5 5 0 0 1 7 8");
        ip.generate_path_cmds(&mut p2);
        assert_eq!(
            p2.path,
            vec![
                PathCmd::M(1.0, 2.0),
                PathCmd::C(2.0, 3.0, 3.0, 4.0, 4.0, 5.0),
                // 平滑控制点 = last + (last - lastC) = (4,5)+(4-3,5-4)=(5,6)
                PathCmd::C(5.0, 6.0, 5.0, 6.0, 6.0, 7.0),
                PathCmd::M(13.0, 15.0),
            ]
        );
        // 二次平滑：T 的控制点反射
        let mut p3 = elem_with_attr("path", "d", "M0 0 Q2 2 4 0 T8 0");
        ip.generate_path_cmds(&mut p3);
        assert_eq!(
            p3.path,
            vec![
                PathCmd::M(0.0, 0.0),
                PathCmd::Q(2.0, 2.0, 4.0, 0.0),
                // 反射点 = (4,0)+(4,0)-(2,2)=(6,-2)
                PathCmd::Q(6.0, -2.0, 8.0, 0.0),
            ]
        );
        // 子路径 M 不更新闭合起点（原版怪癖）：第二个 M 后 z 回到第一个起点
        let mut p4 = elem_with_attr("path", "d", "M0 0 L1 1 M5 5 L6 6 Z");
        ip.generate_path_cmds(&mut p4);
        assert_eq!(
            p4.path,
            vec![
                PathCmd::M(0.0, 0.0),
                PathCmd::L(1.0, 1.0),
                PathCmd::M(5.0, 5.0),
                PathCmd::L(6.0, 6.0),
                PathCmd::L(0.0, 0.0),
            ]
        );
    }

    #[test]
    fn polyline_polygon_and_convert_to_path() {
        let mut pl = elem_with_attr("polyline", "points", "0,0 10,0 10,10");
        let mut ip = SVGImportPath::new();
        ip.generate_path_cmds(&mut pl);
        assert_eq!(
            pl.path,
            vec![
                PathCmd::M(0.0, 0.0),
                PathCmd::L(10.0, 0.0),
                PathCmd::L(10.0, 10.0)
            ]
        );
        let mut pg = elem_with_attr("polygon", "points", "0 0 4 0 4 4");
        ip.generate_path_cmds(&mut pg);
        assert_eq!(pg.path.len(), 4);
        assert_eq!(pg.path[3], PathCmd::L(0.0, 0.0));
        pg.convert_to_path();
        assert_eq!(pg.tag, "path");
        assert_eq!(pg.get_string("d", ""), "M 0 0 L 4 0 L 4 4 L 0 0 ");
        // 原版怪癖：convertToPath 先 savePointsFromPath 再改 tag，
        // 此时 tag 仍是 polygon，points 不会被转成 Points 数组。
        assert!(matches!(pg.get_attribute("points"), Some(SvgValue::String(_))));
        pg.save_points_from_path();
        assert!(matches!(pg.get_attribute("points"), Some(SvgValue::Points(_))));
    }
}
