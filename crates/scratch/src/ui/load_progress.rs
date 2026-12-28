//! `ui/LoadProgress.as` 的 Rust 移植。
//!
//! 项目加载/保存进度对话框：圆角白底 + 阴影、标题状态文本、错误文本、凹槽和
//! 进度条。无 Flash Shape/TextField/滤镜，绘制与文字度量以数据记录近似
//! （文字尺寸使用 `watchers::approx_*`）。

use crate::css::{self, TextFormatSpec};
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};

pub const GROOVE_COLOR: i32 = 12_172_221;
pub const BKG_WIDTH: i32 = 312;
pub const BKG_HEIGHT: i32 = 109;

/// `DropShadowFilter` 参数记录。
#[derive(Clone, Debug, PartialEq)]
pub struct LoadProgressFilter {
    pub blur_x: f64,
    pub blur_y: f64,
    pub distance: f64,
    pub alpha: f64,
    pub color: i32,
}

/// 简单圆角矩形绘制记录。
#[derive(Clone, Debug, PartialEq)]
pub struct RoundedRectDraw {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub fill_color: i32,
    pub line_width: f64,
    pub line_color: i32,
    pub line_alpha: f64,
    pub line_pixel_hinting: bool,
    pub x: f64,
    pub y: f64,
    pub cleared: bool,
}

pub struct LoadProgress {
    pub bkg: RoundedRectDraw,
    pub bkg_filters: Vec<LoadProgressFilter>,
    pub status_field: UIPartLabel,
    pub error_field: UIPartLabel,
    pub error_word_wrap: bool,
    pub groove: RoundedRectDraw,
    pub groove_x: f64,
    pub groove_y: f64,
    pub progress_bar: RoundedRectDraw,
    pub progress_bar_x: f64,
    pub progress_bar_y: f64,
    pub groove_color: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl LoadProgress {
    pub fn new() -> Self {
        let bkg = Self::draw_background(312, 109);
        let status_format: TextFormatSpec = css::title_format();
        let status_field = UIPart::make_label("", &status_format, 20.0, bkg.height - 60.0);
        let error_format = css::progress_info_format();
        let error_field = UIPart::make_label("", &error_format, 20.0, bkg.height - 40.0);
        let groove = Self::draw_line_record(GROOVE_COLOR, 257, 22);
        let progress_bar = Self::draw_line_record(0, 0, 22);
        Self {
            bkg,
            bkg_filters: vec![LoadProgressFilter {
                blur_x: 8.0,
                blur_y: 8.0,
                distance: 5.0,
                alpha: 0.75,
                color: 3_355_443,
            }],
            status_field,
            error_field,
            error_word_wrap: true,
            groove,
            groove_x: 30.0,
            groove_y: 20.0,
            progress_bar,
            progress_bar_x: 30.0,
            progress_bar_y: 20.0,
            groove_color: GROOVE_COLOR,
            x: 0.0,
            y: 0.0,
            width: 312.0,
            height: 109.0,
        }
    }

    /// 对应 `drawBackground(graphics, 312, 109)`。
    fn draw_background(w: i32, h: i32) -> RoundedRectDraw {
        RoundedRectDraw {
            width: w as f64,
            height: h as f64,
            radius: 24.0,
            fill_color: css::WHITE,
            line_width: 0.5,
            line_color: css::BORDER_COLOR,
            line_alpha: 1.0,
            line_pixel_hinting: true,
            x: 0.0,
            y: 0.0,
            cleared: true,
        }
    }

    /// 对应 `drawLine(graphics, color, w, h)`：填充圆角矩形（半径 h/2）。
    fn draw_line_record(color: i32, w: i32, h: i32) -> RoundedRectDraw {
        RoundedRectDraw {
            width: w as f64,
            height: h as f64,
            radius: h as f64 / 2.0,
            fill_color: color,
            line_width: 0.0,
            line_color: 0,
            line_alpha: 1.0,
            line_pixel_hinting: false,
            x: 0.0,
            y: 0.0,
            cleared: true,
        }
    }

    /// 对应 `updateProgress(param1)`：<0.1 直接忽略，否则重绘进度条
    /// （宽度 `floor(groove.width * param)`，高度 groove.height）。
    pub fn update_progress(&mut self, p: f64) {
        if p < 0.1 {
            return;
        }
        let w = (self.groove.width * p).floor();
        let h = self.groove.height;
        self.progress_bar = Self::draw_line_record(css::OVER_COLOR, 0, 0);
        self.progress_bar.width = w;
        self.progress_bar.height = h;
        self.progress_bar.radius = h / 2.0;
        self.progress_bar_x = self.groove_x;
        self.progress_bar_y = self.groove_y;
    }

    /// 对应 `updateStatus(text)`：设置文本并把 x 居中到 `(312 - textWidth)/2`。
    pub fn update_status(&mut self, text: &str) {
        self.status_field.text = text.to_string();
        let size = self.status_field.format.size as i32;
        let bold = self.status_field.format.bold;
        let tw = crate::watchers::approx_text_width(text, size, bold) as f64;
        self.status_field.width = tw;
        self.status_field.x = (self.bkg.width - tw) / 2.0;
    }

    /// 对应 `errorStatus(text)`。
    pub fn error_status(&mut self, text: &str) {
        self.error_field.text = text.to_string();
    }
}

impl Default for LoadProgress {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_progress_and_status() {
        let mut lp = LoadProgress::new();
        assert_eq!(lp.bkg_filters.len(), 1);
        assert_eq!(lp.bkg_filters[0].blur_x, 8.0);
        assert_eq!(lp.bkg_filters[0].color, 3_355_443);
        assert_eq!(lp.bkg.width, 312.0);
        assert_eq!(lp.bkg.height, 109.0);
        assert_eq!(lp.status_field.y, 49.0);
        assert_eq!(lp.error_field.y, 69.0);
        assert!(lp.error_word_wrap);
        assert_eq!(lp.groove.radius, 11.0);
        assert_eq!((lp.groove_x, lp.groove_y), (30.0, 20.0));

        lp.update_progress(0.05);
        assert_eq!(lp.progress_bar.width, 0.0);
        lp.update_progress(0.5);
        assert_eq!(lp.progress_bar.width, 128.0);
        assert_eq!(lp.progress_bar.height, 22.0);
        assert_eq!(lp.progress_bar.fill_color, css::OVER_COLOR);

        lp.update_status("Loading");
        let tw = crate::watchers::approx_text_width("Loading", 14, false) as f64;
        assert_eq!(lp.status_field.width, tw);
        assert_eq!(lp.status_field.x, (312.0 - tw) / 2.0);
        lp.error_status("bad");
        assert_eq!(lp.error_field.text, "bad");
    }
}
