//! `ui/parts/UIPart.as` 的 Rust 移植：界面部件基类与静态绘制辅助。
//!
//! 原版 `UIPart extends Sprite`，提供 `right()/bottom()` 及静态方法
//! `makeLabel`/`drawTopBar`/`drawSelected`/`drawBoxBkgGradientShape`/
//! `getTopBarPath`/`makeMenuButton`/`makeButtonLabel`/`menuArrow`。
//! 无显示树/Graphics 时，绘制调用用 [`UIPartDraw`] 记录几何与样式参数；
//! `makeLabel` 返回文本数据；`makeMenuButton` 返回设置好尺寸/动作的
//! [`IconButton`]（`isMomentary = true`）。文字度量使用
//! `watchers::approx_text_width/height` 近似 Flash `TextField`。

use crate::css::{self, TextFormatSpec};
use crate::uiwidgets::IconButton;
use crate::watchers::{approx_text_height, approx_text_width};

/// 边框圆角半径（`UIPart.cornerRadius = 8`）。
pub const CORNER_RADIUS: i32 = 8;

/// 路径命令（对应 `DrawPath` 接受的数组，如 `["m", 0, 360]`）。
#[derive(Clone, Debug, PartialEq)]
pub struct PathCommand {
    pub op: String,
    pub args: Vec<f64>,
}

impl PathCommand {
    pub fn new(op: &str, args: &[f64]) -> Self {
        Self {
            op: op.to_string(),
            args: args.to_vec(),
        }
    }
}

/// 文本标签数据（`makeLabel` 返回的 `TextField`）。
#[derive(Clone, Debug, PartialEq)]
pub struct UIPartLabel {
    pub text: String,
    pub format: TextFormatSpec,
    pub text_color: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub selectable: bool,
    pub auto_size_left: bool,
    /// 显示对象 `visible` 标志（原版 TextField.visible，供 StagePart 等项目使用）。
    pub visible_flag: bool,
}

/// 绘制命令记录（替代 `Graphics` 立即模式）。
#[derive(Clone, Debug, PartialEq)]
pub struct UIPartDraw {
    pub kind: String,
    pub gradient_angle: f64,
    pub colors: Vec<i32>,
    pub alphas: Vec<f64>,
    pub ratios: Vec<f64>,
    pub gradient_matrix: Option<(f64, f64, f64, f64, f64, f64)>,
    pub path: Vec<PathCommand>,
    pub width: f64,
    pub height: f64,
    pub border_color: i32,
    pub border_line_width: f64,
    pub clear_before: bool,
}

/// 部件矩形包围盒。
#[derive(Clone, Debug, PartialEq)]
pub struct UIPartBounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// `UIPart` 基类实例字段。
#[derive(Clone, Debug, Default)]
pub struct UIPart {
    /// 原版 `app:Scratch`（用标识字符串占位，避免顶层循环依赖）。
    pub app: Option<String>,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
}

impl UIPart {
    pub fn new() -> Self {
        Self::default()
    }

    /// 对应 `right()`。
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    /// 对应 `bottom()`。
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// 对应私有 `curve(graphics, x1,y1,x2,y2,curve=0.42)` 的控制点计算。
    pub fn curve_control_point(
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        curve_factor: f64,
    ) -> (f64, f64) {
        let mx = (x1 + x2) / 2.0;
        let my = (y1 + y2) / 2.0;
        let cx = mx + curve_factor * (y2 - y1);
        let cy = my - curve_factor * (x2 - x1);
        (cx, cy)
    }

    /// 对应静态 `makeLabel(text, format, x=0, y=0)`。
    pub fn make_label(
        text: &str,
        format: &TextFormatSpec,
        x: f64,
        y: f64,
    ) -> UIPartLabel {
        let size = format.size as i32;
        UIPartLabel {
            text: text.to_string(),
            format: format.clone(),
            text_color: format.color,
            x,
            y,
            width: approx_text_width(text, size, format.bold) as f64,
            height: approx_text_height(size) as f64,
            selectable: false,
            auto_size_left: true,
            visible_flag: true,
        }
    }

    /// 对应静态 `drawTopBar(graphics, colors, path, w, h, borderColor=-1)`。
    pub fn draw_top_bar(
        colors: &[i32],
        path: &[PathCommand],
        w: f64,
        h: f64,
        border_color: Option<i32>,
    ) -> UIPartDraw {
        let bc = border_color.unwrap_or(css::BORDER_COLOR);
        let bkg = Self::draw_box_bkg_gradient_shape(
            std::f64::consts::PI / 2.0,
            colors,
            &[0.0, 255.0],
            path,
            w,
            h,
        );
        UIPartDraw {
            kind: "topBar".to_string(),
            gradient_angle: bkg.gradient_angle,
            colors: bkg.colors,
            alphas: vec![100.0, 100.0],
            ratios: bkg.ratios,
            gradient_matrix: bkg.gradient_matrix,
            path: path.to_vec(),
            width: w,
            height: h,
            border_color: bc,
            border_line_width: 0.5,
            clear_before: true,
        }
    }

    /// 对应静态 `drawSelected(graphics, colors, path, w, h)`。
    pub fn draw_selected(
        colors: &[i32],
        path: &[PathCommand],
        w: f64,
        h: f64,
    ) -> UIPartDraw {
        let bkg = Self::draw_box_bkg_gradient_shape(
            std::f64::consts::PI / 2.0,
            colors,
            &[220.0, 255.0],
            path,
            w,
            h,
        );
        UIPartDraw {
            kind: "selected".to_string(),
            gradient_angle: bkg.gradient_angle,
            colors: bkg.colors,
            alphas: vec![100.0, 100.0],
            ratios: bkg.ratios,
            gradient_matrix: bkg.gradient_matrix,
            path: path.to_vec(),
            width: w,
            height: h,
            border_color: css::BORDER_COLOR,
            border_line_width: 0.5,
            clear_before: true,
        }
    }

    /// 对应静态 `drawBoxBkgGradientShape(graphics, angle, colors, ratios, path, w, h)`。
    /// `Matrix.createGradientBox(w, h, angle, 0, 0)` 的六个参数
    /// 以 `(a,b,c,d,tx,ty)` 记录（与 `flash.geom.Matrix` 一致）。
    pub fn draw_box_bkg_gradient_shape(
        angle: f64,
        colors: &[i32],
        ratios: &[f64],
        path: &[PathCommand],
        w: f64,
        h: f64,
    ) -> UIPartDraw {
        let cos = angle.cos();
        let sin = angle.sin();
        let a = cos * (w / 1638.4);
        let b = sin * (w / 1638.4);
        let c = -sin * (h / 1638.4);
        let d = cos * (h / 1638.4);
        let tx = w / 2.0;
        let ty = h / 2.0;
        UIPartDraw {
            kind: "gradientShape".to_string(),
            gradient_angle: angle,
            colors: colors.to_vec(),
            alphas: vec![100.0, 100.0],
            ratios: ratios.to_vec(),
            gradient_matrix: Some((a, b, c, d, tx, ty)),
            path: path.to_vec(),
            width: w,
            height: h,
            border_color: 0,
            border_line_width: 0.0,
            clear_before: false,
        }
    }

    /// 对应静态 `getTopBarPath(w, h)`。
    pub fn get_top_bar_path(w: f64, h: f64) -> Vec<PathCommand> {
        let r = CORNER_RADIUS as f64;
        vec![
            PathCommand::new("m", &[0.0, h]),
            PathCommand::new("v", &[-h + r]),
            PathCommand::new("c", &[0.0, -r, r, -r]),
            PathCommand::new("h", &[w - r * 2.0]),
            PathCommand::new("c", &[r, 0.0, r, r]),
            PathCommand::new("v", &[h - r]),
        ]
    }

    /// 对应静态 `makeMenuButton(label, action, hasMenuArrow=false, color=0xFFFFFF)`。
    /// 原版返回 `IconButton(action, overLabel, normalLabel)` 并置 `isMomentary=true`；
    /// 这里返回携带动作标识/尺寸与 `is_momentary=true` 的 `IconButton`。
    pub fn make_menu_button(
        label: &str,
        action: Option<&str>,
        has_menu_arrow: bool,
        color: i32,
    ) -> IconButton {
        let format = css::top_bar_button_format();
        let label_data = Self::make_label(label, &format, 0.0, 0.0);
        let _over_label = Self::make_button_label(
            label,
            css::BUTTON_LABEL_OVER_COLOR,
            has_menu_arrow,
        );
        let _normal_label = Self::make_button_label(label, color, has_menu_arrow);
        let arrow_w = if has_menu_arrow { 8.0 + 5.0 } else { 0.0 };
        let width = label_data.width + arrow_w;
        let height = label_data.height;
        let mut b = IconButton::new(action.unwrap_or(label), width, height, false);
        b.is_momentary = true;
        b.x = 0.0;
        b.y = 0.0;
        b
    }

    /// 对应静态 `makeButtonLabel(text, color, hasArrow)`：返回标签数据与箭头几何。
    pub fn make_button_label(
        text: &str,
        color: i32,
        has_arrow: bool,
    ) -> ButtonLabelData {
        let format = css::top_bar_button_format();
        let mut label = Self::make_label(text, &format, 0.0, 0.0);
        label.text_color = color;
        label.format.color = color;
        let arrow = if has_arrow {
            Some(Self::menu_arrow(
                label.width + 5.0,
                6.0,
                color,
            ))
        } else {
            None
        };
        let lw = label.width;
        let lh = label.height;
        ButtonLabelData {
            label,
            arrow,
            width: lw,
            height: lh,
        }
    }

    /// 对应私有 `menuArrow(x, y, color)`：8×6 下三角路径。
    pub fn menu_arrow(x: f64, y: f64, color: i32) -> MenuArrowData {
        MenuArrowData {
            x,
            y,
            color,
            points: vec![(0.0, 0.0), (8.0, 0.0), (4.0, 6.0), (0.0, 0.0)],
        }
    }
}

/// `makeButtonLabel` 的返回数据（label Sprite + 可选箭头）。
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonLabelData {
    pub label: UIPartLabel,
    pub arrow: Option<MenuArrowData>,
    pub width: f64,
    pub height: f64,
}

/// `menuArrow` 的几何记录。
#[derive(Clone, Debug, PartialEq)]
pub struct MenuArrowData {
    pub x: f64,
    pub y: f64,
    pub color: i32,
    pub points: Vec<(f64, f64)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_and_top_bar_path_draw_records() {
        let mut p = UIPart::new();
        p.x = 10.0;
        p.y = 20.0;
        p.w = 300.0;
        p.h = 40.0;
        assert_eq!(p.right(), 310.0);
        assert_eq!(p.bottom(), 60.0);

        let path = UIPart::get_top_bar_path(100.0, 360.0);
        assert_eq!(path.len(), 6);
        assert_eq!(path[0], PathCommand::new("m", &[0.0, 360.0]));
        assert_eq!(path[1], PathCommand::new("v", &[-352.0]));
        assert_eq!(path[2], PathCommand::new("c", &[0.0, -8.0, 8.0, -8.0]));
        assert_eq!(path[3], PathCommand::new("h", &[84.0]));
        assert_eq!(path[4], PathCommand::new("c", &[8.0, 0.0, 8.0, 8.0]));
        assert_eq!(path[5], PathCommand::new("v", &[352.0]));

        let colors = [0xFFFFFF, 0xE7E5E4];
        let draw = UIPart::draw_top_bar(&colors, &path, 100.0, 360.0, None);
        assert_eq!(draw.kind, "topBar");
        assert_eq!(draw.border_color, css::BORDER_COLOR);
        assert_eq!(draw.border_line_width, 0.5);
        assert_eq!(draw.alphas, vec![100.0, 100.0]);
        assert_eq!(draw.ratios, vec![0.0, 255.0]);
        assert_eq!(draw.gradient_angle, std::f64::consts::PI / 2.0);
        assert_eq!(draw.path, path);
        assert!(draw.clear_before);
        // 自定义边框色
        let draw2 = UIPart::draw_top_bar(&colors, &path, 100.0, 20.0, Some(123));
        assert_eq!(draw2.border_color, 123);

        let sel = UIPart::draw_selected(&colors, &path, 100.0, 20.0);
        assert_eq!(sel.ratios, vec![220.0, 255.0]);
        assert_eq!(sel.border_color, css::BORDER_COLOR);

        // curve 控制点：p1=(0,0), p2=(10,0), factor .42 -> cx=5, cy=-4.2
        let (cx, cy) = UIPart::curve_control_point(0.0, 0.0, 10.0, 0.0, 0.42);
        assert!((cx - 5.0).abs() < 1e-9);
        assert!((cy - (-4.2)).abs() < 1e-9);
    }

    #[test]
    fn labels_menu_buttons_and_arrows() {
        let fmt = TextFormatSpec::new(css::FONT, 12.0, 0x123456, false);
        let l = UIPart::make_label("Hello", &fmt, 5.0, 7.0);
        assert_eq!(l.text, "Hello");
        assert_eq!(l.x, 5.0);
        assert_eq!(l.y, 7.0);
        assert_eq!(l.text_color, 0x123456);
        assert_eq!(l.width, approx_text_width("Hello", 12, false) as f64);
        assert_eq!(l.height, approx_text_height(12) as f64);
        assert!(!l.selectable);
        assert!(l.auto_size_left);

        let b = UIPart::make_menu_button("Load", Some("loadColors"), false, css::TEXT_COLOR);
        assert_eq!(b.action, "loadColors");
        assert!(b.is_momentary);
        assert_eq!(b.x, 0.0);
        assert_eq!(b.y, 0.0);
        let lw = approx_text_width("Load", 12, true) as f64;
        assert_eq!(b.width, lw);
        assert_eq!(b.height, approx_text_height(12) as f64);

        let b2 = UIPart::make_menu_button("Menu", None, true, 0x123456);
        assert_eq!(b2.action, "Menu");
        assert_eq!(b2.width, approx_text_width("Menu", 12, true) as f64 + 13.0);

        let bl = UIPart::make_button_label("Color", 0xABCDEF, true);
        assert_eq!(bl.label.text, "Color");
        assert_eq!(bl.label.text_color, 0xABCDEF);
        assert_eq!(bl.label.format.color, 0xABCDEF);
        assert_eq!(bl.width, bl.label.width);
        let arrow = bl.arrow.unwrap();
        assert_eq!(arrow.x, bl.label.width + 5.0);
        assert_eq!(arrow.y, 6.0);
        assert_eq!(arrow.color, 0xABCDEF);
        assert_eq!(arrow.points.len(), 4);
        let no_arrow = UIPart::make_button_label("No", 0, false);
        assert!(no_arrow.arrow.is_none());
    }
}
