//! `CSS.as`：界面配色与文字样式常量。
//!
//! 原版 `font` 通过 `Resources.chooseFont(["Arial", "Verdana", "DejaVu Sans"])`
//! 选择系统字体；无字体/资源层时固定为 `"Arial"`，所有 `TextFormat`
//! 以 [`TextFormatSpec`] 数据记录（字体度量见 `watchers::approx_text_width`）。

/// `CSS.white`。
pub const WHITE: i32 = 16_777_215;
/// `CSS.topBarColor`。
pub const TOP_BAR_COLOR: i32 = 10_264_226;
/// `CSS.tabColor`。
pub const TAB_COLOR: i32 = 15_132_904;
/// `CSS.panelColor`。
pub const PANEL_COLOR: i32 = 15_921_906;
/// `CSS.itemSelectedColor`。
pub const ITEM_SELECTED_COLOR: i32 = 13_684_944;
/// `CSS.borderColor`。
pub const BORDER_COLOR: i32 = 13_685_202;
/// `CSS.textColor`。
pub const TEXT_COLOR: i32 = 6_053_215;
/// `CSS.buttonLabelColor`。
pub const BUTTON_LABEL_COLOR: i32 = 6_053_215;
/// `CSS.buttonLabelOverColor`。
pub const BUTTON_LABEL_OVER_COLOR: i32 = 16_492_857;
/// `CSS.offColor`。
pub const OFF_COLOR: i32 = 9_408_915;
/// `CSS.onColor`。
pub const ON_COLOR: i32 = 6_053_215;
/// `CSS.overColor`。
pub const OVER_COLOR: i32 = 1_548_247;
/// `CSS.font`（`Resources.chooseFont` 的固定回退值）。
pub const FONT: &str = "Arial";
/// `CSS.menuFontSize`。
pub const MENU_FONT_SIZE: i32 = 12;
/// `CSS.titleBarColors`。
pub const TITLE_BAR_COLORS: [i32; 2] = [WHITE, TAB_COLOR];
/// `CSS.titleBarH`。
pub const TITLE_BAR_H: i32 = 30;

/// `flash.text.TextFormat` 的最小数据模型。
#[derive(Clone, Debug, PartialEq)]
pub struct TextFormatSpec {
    pub font: String,
    pub size: f64,
    pub color: i32,
    pub bold: bool,
}

impl TextFormatSpec {
    pub fn new(font: impl Into<String>, size: f64, color: i32, bold: bool) -> Self {
        Self {
            font: font.into(),
            size,
            color,
            bold,
        }
    }
}

impl Default for TextFormatSpec {
    fn default() -> Self {
        Self::new(FONT, MENU_FONT_SIZE as f64, TEXT_COLOR, false)
    }
}

/// `CSS.normalTextFormat`。
pub fn normal_text_format() -> TextFormatSpec {
    TextFormatSpec::default()
}
/// `CSS.topBarButtonFormat`。
pub fn top_bar_button_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 12.0, WHITE, true)
}
/// `CSS.titleFormat`。
pub fn title_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 14.0, TEXT_COLOR, false)
}
/// `CSS.paletteFormat`。
pub fn palette_format() -> TextFormatSpec {
    normal_text_format()
}
/// `CSS.paletteSectionFormat`。
pub fn palette_section_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 11.0, TEXT_COLOR, false)
}
/// `CSS.thumbnailFormat`。
pub fn thumbnail_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 11.0, TEXT_COLOR, false)
}
/// `CSS.thumbnailExtraInfoFormat`。
pub fn thumbnail_extra_info_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 9.0, TEXT_COLOR, false)
}
/// `CSS.projectTitleFormat`。
pub fn project_title_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 13.0, TEXT_COLOR, false)
}
/// `CSS.projectInfoFormat`。
pub fn project_info_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 12.0, TEXT_COLOR, false)
}
/// `CSS.progressInfoFormat`。
pub fn progress_info_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 11.0, TEXT_COLOR, false)
}
/// `CSS.paintWidthHeightFormat`。
pub fn paint_width_height_format() -> TextFormatSpec {
    TextFormatSpec::new(FONT, 11.0, TEXT_COLOR, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_and_formats() {
        assert_eq!(TITLE_BAR_COLORS, [16_777_215, 15_132_904]);
        assert_eq!(TITLE_BAR_H, 30);
        assert_eq!(normal_text_format().size, 12.0);
        assert!(top_bar_button_format().bold);
        assert_eq!(palette_section_format().size, 11.0);
        assert_eq!(thumbnail_extra_info_format().size, 9.0);
    }
}
