//! `ui/parts/ScriptsPart.as` 的 Rust 移植。
//!
//! 脚本页整体部件：左侧调色板分类选择器 + 调色板滚动区，右侧脚本滚动区。
//! 原版构造时把 `BlockPalette` 与 `ScriptsPane` 赋给 `app.palette` /
//! `app.scriptsPane`；当前顶层未移植，这里同时公开 `palette` 与 `scripts_pane`，
//! 并让两个 `ScrollFrame` 持有内容快照（修改后可调用 [`Self::sync_frames`] 同步）。
//!
//! 无 Flash Graphics：`redraw()` 记录填充矩形与分隔线/边框参数。

use crate::css;
use crate::specs;
use crate::ui::block_palette::BlockPalette;
use crate::ui::palette_selector::PaletteSelector;
use crate::uiwidgets::{ScrollFrame, ScriptsPane};

/// 绘制记录（对应 `graphics.lineStyle/beginFill/drawRect/moveTo/lineTo`）。
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptsPartDraw {
    pub line_width: f64,
    pub line_color: i32,
    pub line_alpha: f64,
    pub fill_color: Option<i32>,
    pub rect: Option<(f64, f64, f64, f64)>,
    pub lines: Vec<(f64, f64, f64, f64)>,
}

pub struct ScriptsPart {
    pub app: Option<String>,
    pub shape: ScriptsPartDraw,
    pub shape_fill: Option<(i32, f64, f64, f64, f64)>,
    pub selector: PaletteSelector,
    pub palette: BlockPalette,
    pub scripts_pane: ScriptsPane,
    pub palette_frame: ScrollFrame,
    pub scripts_frame: ScrollFrame,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
}

impl ScriptsPart {
    /// 对应 `new ScriptsPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let selector = PaletteSelector::new(app);
        let mut palette = BlockPalette::new();
        palette.color = css::TAB_COLOR;
        palette.app = app.map(|s| s.to_string());
        let mut scripts_pane = ScriptsPane::new();
        scripts_pane.app = app.map(|s| s.to_string());

        let mut palette_frame = ScrollFrame::new(false);
        palette_frame.allow_horizontal_scrollbar = false;
        palette_frame.set_contents(palette.contents.clone());

        let mut scripts_frame = ScrollFrame::new(false);
        scripts_frame.set_contents(scripts_pane.contents.clone());

        let mut sp = Self {
            app: app.map(|s| s.to_string()),
            shape: ScriptsPartDraw {
                line_width: 1.0,
                line_color: css::BORDER_COLOR,
                line_alpha: 1.0,
                fill_color: Some(css::TAB_COLOR),
                rect: None,
                lines: Vec::new(),
            },
            shape_fill: None,
            selector,
            palette,
            scripts_pane,
            palette_frame,
            scripts_frame,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
        };
        sp.set_width_height(480.0, 360.0);
        sp
    }

    /// 把 `palette`/`scripts_pane` 的内容复制回各自的 `ScrollFrame`（原版二者是
    /// 同一显示对象引用；Rust 侧 `ScrollFrame` 持有值，修改后需显式同步）。
    pub fn sync_frames(&mut self) {
        let pw = self.palette_frame.mask_width;
        let ph = self.palette_frame.mask_height;
        let p_has = self.palette_frame.has_contents;
        let px = self.palette_frame.x;
        let py = self.palette_frame.y;
        let p_drag = self.palette_frame.drag_scrolling;
        let p_allow_h = self.palette_frame.allow_horizontal_scrollbar;
        self.palette_frame.contents = self.palette.contents.clone();
        self.palette_frame.has_contents = p_has || true;
        self.palette_frame.drag_scrolling = p_drag;
        self.palette_frame.allow_horizontal_scrollbar = p_allow_h;
        self.palette_frame.x = px;
        self.palette_frame.y = py;
        self.palette_frame.mask_width = pw;
        self.palette_frame.mask_height = ph;
        self.palette_frame.contents.parent_is_frame = true;
        self.palette_frame.contents.parent_visible_w = pw;
        self.palette_frame.contents.parent_visible_h = ph;
        self.palette_frame.contents.update_size();

        let sw = self.scripts_frame.mask_width;
        let sh = self.scripts_frame.mask_height;
        let sx = self.scripts_frame.x;
        let sy = self.scripts_frame.y;
        self.scripts_frame.contents = self.scripts_pane.contents.clone();
        self.scripts_frame.has_contents = true;
        self.scripts_frame.x = sx;
        self.scripts_frame.y = sy;
        self.scripts_frame.mask_width = sw;
        self.scripts_frame.mask_height = sh;
        self.scripts_frame.contents.parent_is_frame = true;
        self.scripts_frame.contents.parent_visible_w = sw;
        self.scripts_frame.contents.parent_visible_h = sh;
        self.scripts_frame.contents.update_size();
    }

    /// 对应 `resetCategory()`：选择 Motion 分类。
    pub fn reset_category(&mut self) {
        self.selector.select(specs::MOTION_CATEGORY);
    }

    /// 对应 `updatePalette()`：刷新翻译并重新选择当前分类。
    pub fn update_palette(&mut self) {
        self.selector.update_translation();
        let cat = self.selector.selected_category;
        self.selector.select(cat);
    }

    /// 对应 `setWidthHeight(param1, param2)`。
    pub fn set_width_height(&mut self, w: f64, h: f64) {
        self.w = w;
        self.h = h;
        self.fix_layout();
        self.redraw();
    }

    /// 对应私有 `fixlayout()`。
    pub fn fix_layout(&mut self) {
        self.selector.x = 1.0;
        self.selector.y = 5.0;
        self.palette_frame.x = self.selector.x;
        self.palette_frame.y = self.selector.y + self.selector.height + 2.0;
        let pal_w = self.selector.width + 1.0;
        let pal_h = self.h - self.palette_frame.y - 2.0;
        self.palette_frame.set_width_height(pal_w, pal_h);
        self.scripts_frame.x = self.selector.x + self.selector.width + 2.0;
        self.scripts_frame.y = self.selector.y + 1.0;
        let scr_w = self.w - self.scripts_frame.x - 5.0;
        let scr_h = self.h - self.scripts_frame.y - 5.0;
        self.scripts_frame.set_width_height(scr_w, scr_h);
    }

    /// 对应私有 `redraw()`：记录背景、分隔线、脚本区边框绘制。
    pub fn redraw(&mut self) {
        let pal_vis_w = self.palette_frame.visible_w();
        let pal_vis_h = self.palette_frame.visible_h();
        let scr_vis_w = self.scripts_frame.visible_w();
        let scr_vis_h = self.scripts_frame.visible_h();
        let _ = pal_vis_h;
        self.shape = ScriptsPartDraw {
            line_width: 1.0,
            line_color: css::BORDER_COLOR,
            line_alpha: 1.0,
            fill_color: Some(css::TAB_COLOR),
            rect: Some((0.0, 0.0, self.w, self.h)),
            lines: Vec::new(),
        };
        self.shape_fill = Some((css::TAB_COLOR, 0.0, 0.0, self.w, self.h));
        let y_sep = self.selector.y + self.selector.height;
        let line_color = css::BORDER_COLOR - 1_315_860; // 0xBCBDBE
        let light = 15_921_906;
        let x0 = self.palette_frame.x + 8.0;
        let len = pal_vis_w - 20.0;
        self.shape.lines.push((x0, y_sep, x0 + len, y_sep));
        self.shape.lines.push((x0, y_sep + 1.0, x0 + len, y_sep + 1.0));
        self.shape.line_color = line_color;
        let rect = (
            self.scripts_frame.x - 1.0,
            self.scripts_frame.y - 1.0,
            scr_vis_w + 1.0,
            scr_vis_h + 1.0,
        );
        self.shape.rect = Some(rect);
        let _ = light;
    }

    /// 原版私有 `hLine`（记录到 `shape.lines`，便于测试/宿主渲染）。
    pub fn h_line(&mut self, x: f64, y: f64, len: f64) {
        self.shape.lines.push((x, y, x + len, y));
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
    fn constructor_layout_reset_and_redraw() {
        let mut sp = ScriptsPart::new(None);
        assert_eq!(sp.selector.x, 1.0);
        assert_eq!(sp.selector.y, 5.0);
        assert_eq!(sp.palette.color, css::TAB_COLOR);
        assert!(!sp.palette_frame.allow_horizontal_scrollbar);
        assert_eq!(sp.palette_frame.x, 1.0);
        assert_eq!(sp.palette_frame.y, 5.0 + sp.selector.height + 2.0);
        assert_eq!(sp.palette_frame.mask_width, sp.selector.width + 1.0);
        assert_eq!(sp.scripts_frame.x, 1.0 + sp.selector.width + 2.0);
        assert_eq!(sp.scripts_frame.y, 6.0);
        assert_eq!(sp.scripts_frame.mask_width, 480.0 - sp.scripts_frame.x - 5.0);
        assert_eq!(sp.scripts_frame.mask_height, 360.0 - 6.0 - 5.0);

        sp.reset_category();
        assert_eq!(sp.selector.selected_category, 1);
        assert_eq!(sp.selector.show_blocks_calls, vec![1]);

        let before = sp.selector.show_blocks_calls.len();
        sp.selector.select(3);
        sp.update_palette();
        assert_eq!(sp.selector.show_blocks_calls.len(), before + 2);
        assert_eq!(sp.selector.selected_category, 3);

        sp.set_width_height(500.0, 400.0);
        assert_eq!(sp.shape_fill, Some((css::TAB_COLOR, 0.0, 0.0, 500.0, 400.0)));
        assert_eq!(
            sp.shape.rect,
            Some((
                sp.scripts_frame.x - 1.0,
                sp.scripts_frame.y - 1.0,
                sp.scripts_frame.visible_w() + 1.0,
                sp.scripts_frame.visible_h() + 1.0
            ))
        );
        assert_eq!(sp.shape.lines.len(), 2);
        assert_eq!(sp.shape.line_color, 0xBCBDBE);
        assert_eq!(sp.scripts_frame.mask_width, 500.0 - sp.scripts_frame.x - 5.0);
        sp.sync_frames();
        assert_eq!(sp.palette_frame.contents.color, sp.palette.contents.color);
    }
}
