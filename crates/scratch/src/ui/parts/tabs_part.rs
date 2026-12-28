//! `ui/parts/TabsPart.as` 的 Rust 移植。
//!
//! 左上角 Scripts / Images(或 Stage 的 Scenes) / Sounds 三个标签页按钮。
//! 原版用 `IconButton(selectFunc, onImage, offImage, true)`；无位图资源时用
//! [`TabImage`] 记录标签文本与样式，并生成对应尺寸的 `IconButton`。
//! 点击回调原本调用 `app.setTab(...)`；这里将动作名写在按钮 `action` 上
//! （`"tab:scripts"` 等），由宿主根据点击读取并执行。

use crate::css::{self, TextFormatSpec};
use crate::ui::parts::ui_part::{PathCommand, UIPart, UIPartDraw, UIPartLabel};
use crate::uiwidgets::IconButton;
use crate::watchers::{approx_text_height, approx_text_width};

/// 一个标签页图像（选中/未选中两种样式）。
#[derive(Clone, Debug, PartialEq)]
pub struct TabImage {
    pub text: String,
    pub is_on_style: bool,
    pub label: UIPartLabel,
    pub width: f64,
    pub height: f64,
    pub draw: UIPartDraw,
}

#[derive(Clone, Debug)]
pub struct TabsPart {
    pub app: Option<String>,
    pub scripts_tab: IconButton,
    pub images_tab: IconButton,
    pub sounds_tab: IconButton,
    pub scripts_tab_on: TabImage,
    pub scripts_tab_off: TabImage,
    pub images_tab_on: TabImage,
    pub images_tab_off: TabImage,
    pub sounds_tab_on: TabImage,
    pub sounds_tab_off: TabImage,
    pub viewed_is_stage: bool,
    pub last_selected_tab: Option<String>,
    pub tab_change_requests: Vec<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl TabsPart {
    /// 对应 `new TabsPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let scripts_tab_on = Self::make_tab_img("Scripts", true);
        let scripts_tab_off = Self::make_tab_img("Scripts", false);
        let images_tab_on = Self::make_tab_img("Costumes", true);
        let images_tab_off = Self::make_tab_img("Costumes", false);
        let sounds_tab_on = Self::make_tab_img("Sounds", true);
        let sounds_tab_off = Self::make_tab_img("Sounds", false);
        let scripts_tab = Self::make_tab(&scripts_tab_on);
        let images_tab = Self::make_tab(&images_tab_on);
        let sounds_tab = Self::make_tab(&sounds_tab_on);
        let mut t = Self {
            app: app.map(|s| s.to_string()),
            scripts_tab,
            images_tab,
            sounds_tab,
            scripts_tab_on,
            scripts_tab_off,
            images_tab_on,
            images_tab_off,
            sounds_tab_on,
            sounds_tab_off,
            viewed_is_stage: false,
            last_selected_tab: None,
            tab_change_requests: Vec::new(),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
        t.scripts_tab.turn_on();
        t.fix_layout();
        t
    }

    fn make_tab(img: &TabImage) -> IconButton {
        let mut b = IconButton::new(
            format!("tab:{}", img.text.to_lowercase()),
            img.width,
            img.height,
            true,
        );
        b.width = img.width;
        b.height = img.height;
        b
    }

    /// 对应私有 `makeTabImg(text, onStyle)`：label 12 号、x=10/y=4，
    /// 宽 textWidth+5 高 textHeight+5；标签宽 = label.width+20，高 28；
    /// 选中样式用 `drawTopBar(CSS.titleBarColors, ...)`，未选中用
    /// `drawSelected([15921906, 13750995], ...)`。
    pub fn make_tab_img(text: &str, on_style: bool) -> TabImage {
        let tw = approx_text_width(text, 12, false) as f64;
        let th = approx_text_height(12) as f64;
        let label_w = tw + 5.0;
        let label_h = th + 5.0;
        let color = if on_style {
            css::ON_COLOR
        } else {
            css::OFF_COLOR
        };
        let format = TextFormatSpec::new(css::FONT, 12.0, color, false);
        let mut label = UIPart::make_label(text, &format, 10.0, 4.0);
        label.width = label_w;
        label.height = label_h;
        let w = label_w + 20.0;
        let h = 28.0f64;
        let path: Vec<PathCommand> = UIPart::get_top_bar_path(w, h);
        let draw = if on_style {
            UIPart::draw_top_bar(&css::TITLE_BAR_COLORS, &path, w, h, None)
        } else {
            UIPart::draw_selected(&[15_921_906, 13_750_995], &path, w, h)
        };
        TabImage {
            text: text.to_string(),
            is_on_style: on_style,
            label,
            width: w,
            height: h,
            draw,
        }
    }

    /// 对应 `refresh()`：原版读取 `app.viewedObj().isStage` 决定 Images 标签为
    /// "Scenes" 还是 "Costumes"；这里用字段 `viewed_is_stage`（可用
    /// [`Self::set_viewed_is_stage`] 或 [`Self::refresh_for`] 更新）。
    pub fn refresh(&mut self) {
        let label = if self.viewed_is_stage {
            "Scenes"
        } else {
            "Costumes"
        };
        self.images_tab_on = Self::make_tab_img(label, true);
        self.images_tab_off = Self::make_tab_img(label, false);
        // 原版 setImage 会用新图像尺寸更新按钮宽高
        self.images_tab.width = self.images_tab_on.width;
        self.images_tab.height = self.images_tab_on.height;
        self.fix_layout();
    }

    pub fn refresh_for(&mut self, is_stage: bool) {
        self.viewed_is_stage = is_stage;
        self.refresh();
    }

    pub fn set_viewed_is_stage(&mut self, is_stage: bool) {
        self.viewed_is_stage = is_stage;
    }

    /// 对应 `selectTab(tab)`：三按钮全部 turnOff 后只开启匹配项。
    /// 同时记录 `tab_change_requests` 以便宿主同步界面。
    pub fn select_tab(&mut self, tab: &str) {
        self.scripts_tab.turn_off();
        self.images_tab.turn_off();
        self.sounds_tab.turn_off();
        if tab == "scripts" {
            self.scripts_tab.turn_on();
        }
        if tab == "images" {
            self.images_tab.turn_on();
        }
        if tab == "sounds" {
            self.sounds_tab.turn_on();
        }
        self.last_selected_tab = Some(tab.to_string());
        self.tab_change_requests.push(tab.to_string());
    }

    /// 点击指定标签（`"scripts"`/`"images"`/`"sounds"`），模拟原版按钮的
    /// `app.setTab(tab)` 回调。非有效标签返回 false。
    pub fn click_tab(&mut self, tab: &str) -> bool {
        if !matches!(tab, "scripts" | "images" | "sounds") {
            return false;
        }
        self.select_tab(tab);
        true
    }

    /// 对应 `fixLayout()`：三个标签横向排列，间距 1。
    pub fn fix_layout(&mut self) {
        self.scripts_tab.x = 0.0;
        self.scripts_tab.y = 0.0;
        self.images_tab.x = self.scripts_tab.x + self.scripts_tab.width + 1.0;
        self.images_tab.y = 0.0;
        self.sounds_tab.x = self.images_tab.x + self.images_tab.width + 1.0;
        self.sounds_tab.y = 0.0;
        self.w = self.sounds_tab.x + self.sounds_tab.width;
        self.h = self.scripts_tab.height;
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_layout_select_refresh_and_click() {
        let mut t = TabsPart::new(None);
        assert!(t.scripts_tab.is_on());
        assert_eq!(t.scripts_tab.x, 0.0);
        assert_eq!(t.images_tab.x, t.scripts_tab.width + 1.0);
        assert_eq!(t.sounds_tab.x, t.images_tab.x + t.images_tab.width + 1.0);
        assert_eq!(t.w, t.sounds_tab.x + t.sounds_tab.width);
        assert_eq!(t.h, 28.0);
        assert_eq!(t.scripts_tab_on.label.text, "Scripts");
        assert_eq!(t.scripts_tab_on.label.x, 10.0);
        assert_eq!(t.scripts_tab_on.label.y, 4.0);
        assert_eq!(t.scripts_tab_off.draw.kind, "selected");
        assert_eq!(t.scripts_tab_on.draw.kind, "topBar");

        assert!(t.click_tab("images"));
        assert!(!t.scripts_tab.is_on());
        assert!(t.images_tab.is_on());
        assert_eq!(t.last_selected_tab.as_deref(), Some("images"));
        assert!(t.click_tab("sounds"));
        assert!(t.sounds_tab.is_on());
        assert!(!t.click_tab("bogus"));

        t.refresh_for(true);
        assert_eq!(t.images_tab_on.text, "Scenes");
        assert_eq!(t.images_tab_off.text, "Scenes");
        t.refresh();
        assert_eq!(t.images_tab_on.text, "Scenes");
        t.set_viewed_is_stage(false);
        t.refresh();
        assert_eq!(t.images_tab_on.text, "Costumes");
    }
}
