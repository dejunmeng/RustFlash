//! `ui/parts/StagePart.as` 的 Rust 移植。
//!
//! 舞台外框部件：顶部标题栏（项目标题 EditableLabel、项目信息、版本信息、
//! Turbo 指示）、绿旗/停止按钮、全屏按钮、播放覆盖层与 x/y 鼠标读数。
//!
//! # 与 AS3 的差异
//! - 原版持有 `app:Scratch` 并直接读写 `app.stagePane`（`ScratchStage` 的
//!   显示树 x/y/scaleX），并调用 `app.runtime.startGreenFlags/stopAll`、
//!   `app.setPresentationMode`、`app.toggleTurboMode`、`app.jsEditTitle`。
//!   这里把舞台显示状态保存为 `stage_obj` + `stage_x/stage_y/scale_x/scale_y`，
//!   `app.*` 调用记录到 `*_calls` / 请求字段。
//! - 无 Flash `stage.mouseX/mouseY`：`stage_mouse_x/y` 与 `scratch_mouse_x/y`
//!   由宿主喂入，`update_mouse_readout` 保留“屏幕坐标与上次 scratch 整数比较”的怪癖。
//! - 无 `Graphics` / `Sprite` 显示对象：轮廓与播放遮罩记录为数据字段；
//!   位图按钮 `greenflag`/`stop`/`fullscreen` 尺寸用占位 24×24，
//!   `playerStartFlag` 位图尺寸用占位 48×48（居中计算仍可验证）。
//! - 版本信息格式 (9 号, 0x909090)。

use crate::css;
use crate::scratch::ObjRef;
use crate::ui::parts::ui_part::{UIPart, UIPartDraw, UIPartLabel};
use crate::uiwidgets::{EditableLabel, IconButton};
use crate::watchers::{approx_text_height, approx_text_width};

pub const TOP_BAR_HEIGHT_NORMAL: i32 = 39;
pub const TOP_BAR_HEIGHT_EMBED_MODE: i32 = 26;
pub const VERSION_COLOR: i32 = 9_474_192;
pub const BUTTON_PLACEHOLDER_W: f64 = 24.0;
pub const BUTTON_PLACEHOLDER_H: f64 = 24.0;
pub const START_FLAG_PLACEHOLDER_W: f64 = 48.0;
pub const START_FLAG_PLACEHOLDER_H: f64 = 48.0;

#[derive(Clone, Debug)]
pub struct StagePart {
    pub readout_label_format: css::TextFormatSpec,
    pub readout_format: css::TextFormatSpec,
    pub top_bar_height: i32,
    pub outline: Option<UIPartDraw>,
    pub outline_rect: Option<(f64, f64, f64, f64)>,
    pub outline_line_width: f64,
    pub project_title: EditableLabel,
    pub project_info: UIPartLabel,
    pub version_info: UIPartLabel,
    pub version_string: String,
    pub turbo_indicator: UIPartLabel,
    pub run_button: IconButton,
    pub stop_button: IconButton,
    pub fullscreen_button: IconButton,
    pub play_button_visible: bool,
    pub play_button_alpha: f64,
    pub play_button_scale_x: f64,
    pub play_button_scale_y: f64,
    pub play_button_x: f64,
    pub play_button_y: f64,
    pub run_button_on_ticks: i32,
    pub readouts_visible: bool,
    pub x_label: UIPartLabel,
    pub x_readout: UIPartLabel,
    pub y_label: UIPartLabel,
    pub y_readout: UIPartLabel,
    pub last_x: i32,
    pub last_y: i32,
    pub stage_mouse_x: f64,
    pub stage_mouse_y: f64,
    pub scratch_mouse_x: i32,
    pub scratch_mouse_y: i32,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    // 舞台对象与显示状态
    pub stage_obj: Option<ObjRef>,
    pub stage_installed: bool,
    pub stage_x: f64,
    pub stage_y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub stage_is_contracted: bool,
    // 宿主状态（代替 app.*）
    pub embed_mode: bool,
    pub edit_mode: bool,
    pub player_only_mode: bool,
    pub turbo_mode: bool,
    pub thread_count: usize,
    pub project_owner: String,
    pub user_name: String,
    pub project_id: String,
    pub project_is_private: bool,
    // 副作用记录
    pub js_edit_title_calls: u32,
    pub runtime_start_green_flags_calls: u32,
    pub runtime_stop_all_calls: u32,
    pub set_presentation_mode_requests: Vec<bool>,
    pub turbo_toggle_requests: u32,
}

impl StagePart {
    /// 对应 `new StagePart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let _ = app;
        let readout_label_format = css::TextFormatSpec::new(css::FONT, 12.0, css::TEXT_COLOR, true);
        let readout_format = css::TextFormatSpec::new(css::FONT, 10.0, css::TEXT_COLOR, false);
        let project_title = EditableLabel::new(Some("jsEditTitle"), Some(css::project_title_format()));
        let project_info = UIPart::make_label("", &css::project_info_format(), 0.0, 0.0);
        let version_format = css::TextFormatSpec::new(css::FONT, 9.0, VERSION_COLOR, false);
        let version_info = UIPart::make_label("", &version_format, 0.0, 0.0);

        let mut turbo_indicator = UIPart::make_label(
            "Turbo Mode",
            &css::TextFormatSpec::new("Arial", 11.0, css::BUTTON_LABEL_OVER_COLOR, true),
            0.0,
            0.0,
        );
        turbo_indicator.selectable = false;
        turbo_indicator.visible_flag = false;

        let mut run_button = IconButton::new("greenflag", BUTTON_PLACEHOLDER_W, BUTTON_PLACEHOLDER_H, false);
        run_button.image_name = Some("greenflag".to_string());
        run_button.act_on_mouse_up();
        let mut stop_button = IconButton::new("stop", BUTTON_PLACEHOLDER_W, BUTTON_PLACEHOLDER_H, false);
        stop_button.image_name = Some("stop".to_string());
        let mut fullscreen_button =
            IconButton::new("fullscreen", BUTTON_PLACEHOLDER_W, BUTTON_PLACEHOLDER_H, false);
        fullscreen_button.image_name = Some("fullscreen".to_string());
        fullscreen_button.disable_mouseover();

        let x_label = UIPart::make_label("x:", &readout_label_format, 0.0, 0.0);
        let x_readout = UIPart::make_label("-888", &readout_format, 0.0, 0.0);
        let y_label = UIPart::make_label("y:", &readout_label_format, 0.0, 0.0);
        let y_readout = UIPart::make_label("-888", &readout_format, 0.0, 0.0);

        let mut sp = Self {
            readout_label_format,
            readout_format,
            top_bar_height: TOP_BAR_HEIGHT_NORMAL,
            outline: None,
            outline_rect: None,
            outline_line_width: 1.0,
            project_title,
            project_info,
            version_info,
            version_string: String::new(),
            turbo_indicator,
            run_button,
            stop_button,
            fullscreen_button,
            play_button_visible: false,
            play_button_alpha: 1.0,
            play_button_scale_x: 1.0,
            play_button_scale_y: 1.0,
            play_button_x: 0.0,
            play_button_y: 0.0,
            run_button_on_ticks: 0,
            readouts_visible: true,
            x_label,
            x_readout,
            y_label,
            y_readout,
            last_x: 0,
            last_y: 0,
            stage_mouse_x: 0.0,
            stage_mouse_y: 0.0,
            scratch_mouse_x: 0,
            scratch_mouse_y: 0,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            stage_obj: None,
            stage_installed: false,
            stage_x: 0.0,
            stage_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            stage_is_contracted: false,
            embed_mode: false,
            edit_mode: false,
            player_only_mode: false,
            turbo_mode: false,
            thread_count: 0,
            project_owner: String::new(),
            user_name: String::new(),
            project_id: String::new(),
            project_is_private: false,
            js_edit_title_calls: 0,
            runtime_start_green_flags_calls: 0,
            runtime_stop_all_calls: 0,
            set_presentation_mode_requests: Vec::new(),
            turbo_toggle_requests: 0,
        };
        sp.fix_layout();
        sp
    }

    /// 对应 `setWidthHeight(w, h, stageScale)`。
    pub fn set_width_height(&mut self, param1: i32, param2: i32, param3: f64) {
        self.w = param1 as f64;
        self.h = param2 as f64;
        if self.stage_obj.is_some() {
            self.scale_y = param3;
            self.scale_x = param3;
        }
        self.top_bar_height = self.compute_top_bar_height();
        self.draw_outline();
        self.fix_layout();
    }

    /// 对应 `computeTopBarHeight()`。
    pub fn compute_top_bar_height(&self) -> i32 {
        if self.embed_mode {
            TOP_BAR_HEIGHT_EMBED_MODE
        } else {
            TOP_BAR_HEIGHT_NORMAL
        }
    }

    /// 对应 `installStage(stage, showPlayButton)`。
    pub fn install_stage(&mut self, stage: ObjRef, show_play_button: bool) {
        let mut loc3 = if self.stage_is_contracted { 0.5 } else { 1.0 };
        if self.stage_obj.is_some() && self.stage_installed {
            loc3 = self.scale_x;
        }
        self.top_bar_height = self.compute_top_bar_height();
        self.stage_x = 1.0;
        self.stage_y = self.top_bar_height as f64;
        self.scale_y = loc3;
        self.scale_x = loc3;
        self.stage_obj = Some(stage);
        self.stage_installed = true;
        if show_play_button {
            self.show_play_button();
        } else {
            self.hide_play_button();
        }
    }

    pub fn project_name(&self) -> String {
        self.project_title.contents().to_string()
    }

    pub fn set_project_name(&mut self, param1: &str) {
        self.project_title.set_contents(param1);
    }

    /// 对应 `refresh()`。
    pub fn refresh(&mut self) {
        // 原版：readouts.visible/projectTitle.visible/projectInfo.visible = app.editMode
        self.readouts_visible = self.edit_mode;
        self.project_title.visible = self.edit_mode;
        self.project_info.visible_flag = self.edit_mode;
        self.turbo_indicator.visible_flag = self.turbo_mode;
        self.fullscreen_button.visible = !self.embed_mode;
        if self.edit_mode {
            self.fullscreen_button.set_on(false);
        }
        self.update_project_info();
    }

    /// 对应私有 `drawOutline()`。
    pub fn draw_outline(&mut self) {
        let colors = if self.embed_mode {
            vec![css::TAB_COLOR, css::TAB_COLOR]
        } else {
            css::TITLE_BAR_COLORS.to_vec()
        };
        let path = UIPart::get_top_bar_path(self.w - 1.0, self.top_bar_height as f64);
        let mut d = UIPart::draw_top_bar(
            &colors,
            &path,
            self.w,
            self.top_bar_height as f64,
            Some(css::BORDER_COLOR),
        );
        // drawTopBar 使用传入的 borderColor 覆盖默认
        d.border_color = css::BORDER_COLOR;
        self.outline = Some(d);
        self.outline_rect = Some((
            0.0,
            self.top_bar_height as f64,
            self.w - 1.0,
            self.h - self.top_bar_height as f64 - 1.0,
        ));
        self.outline_line_width = 1.0;
        self.version_info.visible_flag =
            self.player_only_mode && !self.fullscreen_button.is_on();
    }

    /// 对应私有 `fixLayout()`。
    pub fn fix_layout(&mut self) {
        if self.stage_obj.is_some() {
            self.stage_y = self.top_bar_height as f64;
        }
        self.project_title.x = 50.0;
        self.project_title.y = 2.0;
        self.project_info.x = self.project_title.x + 3.0;
        self.project_info.y = self.project_title.y + 20.0;
        self.run_button.x = self.w - 60.0;
        self.run_button.y =
            ((self.top_bar_height as f64 - self.run_button.height) / 2.0).trunc();
        self.stop_button.x = self.run_button.x + 32.0;
        self.stop_button.y = self.run_button.y + 1.0;
        self.turbo_indicator.x = self.w - 139.0;
        self.turbo_indicator.y = if self.embed_mode {
            5.0
        } else if self.edit_mode {
            22.0
        } else {
            12.0
        };
        self.fullscreen_button.x = 11.0;
        self.fullscreen_button.y = self.stop_button.y;
        self.version_info.x = self.fullscreen_button.x - 2.0;
        self.version_info.y = 28.0;
        let pw = self.run_button.x - self.project_title.x - 15.0;
        self.project_title.set_width(pw);
        let loc1 = self.w - 95.0;
        self.x_label.x = loc1;
        self.x_readout.x = loc1 + 16.0;
        self.y_label.x = loc1 + 50.0;
        self.y_readout.x = loc1 + 66.0;
        let loc2 = self.h + 1.0;
        self.y_readout.y = loc2;
        self.x_readout.y = loc2;
        self.y_label.y = loc2 - 2.0;
        self.x_label.y = loc2 - 2.0;
        if self.play_button_visible {
            self.play_button_scale_y = self.scale_x;
            self.play_button_scale_x = self.scale_x;
        }
    }

    /// 对应 `addTitleAndInfo()` 的标题回调：`app.jsEditTitle()`。
    pub fn title_changed(&mut self) {
        self.js_edit_title_calls += 1;
    }

    /// 对应 `updateProjectInfo()`。
    pub fn update_project_info(&mut self) {
        self.project_title.set_editable(false);
        if self.project_owner.is_empty() {
            self.set_project_info_text("");
            if self.project_id.is_empty() {
                self.project_title.set_editable(true);
            }
        } else if self.user_name == self.project_owner {
            let text = format!(
                "by {}{}",
                self.project_owner,
                if self.project_is_private {
                    " (unshared)"
                } else {
                    " (shared)"
                }
            );
            self.set_project_info_text(&text);
            self.project_title.set_editable(true);
        } else {
            let text = format!("by {}", self.project_owner);
            self.set_project_info_text(&text);
        }
    }

    fn set_project_info_text(&mut self, text: &str) {
        self.project_info.text = text.to_string();
        self.project_info.width =
            approx_text_width(text, 12, false) as f64;
        self.project_info.height = approx_text_height(12) as f64;
    }

    /// 对应 `step()`。
    pub fn step(&mut self) {
        self.update_run_stop_buttons();
        if self.edit_mode {
            self.update_mouse_readout();
        }
    }

    /// 对应 `updateRunStopButtons()`。
    pub fn update_run_stop_buttons(&mut self) {
        if self.thread_count > 0 {
            self.thread_started();
        } else if self.run_button_on_ticks > 2 {
            self.run_button.turn_off();
            self.stop_button.turn_on();
        }
        self.run_button_on_ticks += 1;
    }

    /// 对应 `updateMouseReadout()`（保留 `stage.mouseX != lastX` 的怪癖）。
    pub fn update_mouse_readout(&mut self) {
        if self.stage_mouse_x != self.last_x as f64 {
            self.last_x = self.scratch_mouse_x;
            self.x_readout.text = self.last_x.to_string();
            let w = approx_text_width(&self.x_readout.text, 10, false) as f64;
            self.x_readout.width = w;
        }
        if self.stage_mouse_y != self.last_y as f64 {
            self.last_y = self.scratch_mouse_y;
            self.y_readout.text = self.last_y.to_string();
            let w = approx_text_width(&self.y_readout.text, 10, false) as f64;
            self.y_readout.width = w;
        }
    }

    /// 对应 `threadStarted()`。
    pub fn thread_started(&mut self) {
        self.run_button_on_ticks = 0;
        self.run_button.turn_on();
        self.stop_button.turn_off();
    }

    /// 绿旗按钮点击：`startAll -> playButtonPressed(lastEvent)`。
    pub fn click_run(&mut self, shift_key: bool) {
        self.play_button_pressed(shift_key);
    }

    /// 停止按钮点击：`app.runtime.stopAll()`。
    pub fn click_stop(&mut self) {
        self.runtime_stop_all_calls += 1;
    }

    /// 全屏按钮点击：切换状态并 `app.setPresentationMode(button.isOn())`。
    pub fn click_fullscreen(&mut self) -> bool {
        if !self.fullscreen_button.click(false) {
            return false;
        }
        let on = self.fullscreen_button.is_on();
        self.set_presentation_mode_requests.push(on);
        self.draw_outline();
        true
    }

    /// 对应私有 `showPlayButton()`。
    pub fn show_play_button(&mut self) {
        self.play_button_alpha = 0.9;
        self.play_button_scale_y = self.scale_x;
        self.play_button_scale_x = self.scale_x;
        self.play_button_x = self.stage_x;
        self.play_button_y = self.stage_y;
        self.play_button_visible = true;
    }

    /// 对应 `playButtonPressed(event)`。
    pub fn play_button_pressed(&mut self, shift_key: bool) {
        if shift_key {
            self.turbo_mode = !self.turbo_mode;
            self.turbo_toggle_requests += 1;
            return;
        }
        self.hide_play_button();
        self.runtime_start_green_flags_calls += 1;
    }

    /// 对应 `hidePlayButton()`。
    pub fn hide_play_button(&mut self) {
        self.play_button_visible = false;
    }

    /// 右边界：`x + w`（供 `Scratch.fixLayout` 排布右侧面板）。
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    /// 下边界：`y + h`。
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// 播放遮罩下的开始旗位图位置：`((480 - w)/2, (360 - h)/2)`。
    pub fn play_button_flag_pos() -> (f64, f64) {
        (
            (480.0 - START_FLAG_PLACEHOLDER_W) / 2.0,
            (360.0 - START_FLAG_PLACEHOLDER_H) / 2.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::ScratchObj;

    #[test]
    fn layout_controls_and_refresh() {
        let mut p = StagePart::new(None);
        assert_eq!(p.top_bar_height, 39);
        assert_eq!(p.project_info.text, "");
        assert_eq!(p.turbo_indicator.text, "Turbo Mode");
        assert!(!p.turbo_indicator.visible_flag);
        assert_eq!(p.x_readout.text, "-888");
        assert_eq!(p.run_button.action, "greenflag");
        assert!(p.run_button.act_on_mouse_up);
        assert_eq!(p.stop_button.action, "stop");
        assert!(p.fullscreen_button.mouseover_disabled);
        p.set_width_height(480, 400, 1.0);
        assert_eq!(p.outline.as_ref().unwrap().border_color, css::BORDER_COLOR);
        assert_eq!(p.outline_rect, Some((0.0, 39.0, 479.0, 360.0)));
        assert_eq!(p.run_button.x, 420.0);
        assert_eq!(p.run_button.y, 7.0); // trunc((39-24)/2)=7
        assert_eq!(p.stop_button.x, 452.0);
        assert_eq!(p.stop_button.y, 8.0);
        assert_eq!(p.fullscreen_button.x, 11.0);
        assert_eq!(p.version_info.x, 9.0);
        assert_eq!(p.version_info.y, 28.0);
        assert_eq!(p.x_label.x, 385.0);
        assert_eq!(p.x_readout.x, 401.0);
        assert_eq!(p.y_label.x, 435.0);
        assert_eq!(p.y_readout.x, 451.0);
        assert_eq!(p.x_label.y, 399.0);
        assert_eq!(p.y_label.y, 399.0);
        assert_eq!(p.x_readout.y, 401.0);
        assert_eq!(p.y_readout.y, 401.0);
        assert_eq!(p.project_title.width, 420.0 - 50.0 - 15.0);

        // 舞台安装
        let stage = ScratchObj::new_stage();
        p.install_stage(stage.clone(), true);
        assert!(p.stage_installed);
        assert_eq!((p.stage_x, p.stage_y), (1.0, 39.0));
        assert_eq!((p.scale_x, p.scale_y), (1.0, 1.0));
        assert!(p.play_button_visible);
        assert_eq!(p.play_button_x, 1.0);
        assert_eq!(p.play_button_y, 39.0);
        assert_eq!(p.play_button_alpha, 0.9);
        let _ = stage;
        // embed 高度
        p.embed_mode = true;
        assert_eq!(p.compute_top_bar_height(), 26);
        p.set_width_height(480, 380, 0.5);
        assert_eq!(p.top_bar_height, 26);
        assert_eq!((p.scale_x, p.scale_y), (0.5, 0.5));
        assert_eq!(p.play_button_scale_x, 0.5);
        // fixLayout 只更新 playButton 缩放，不改其 x/y（仍为 installStage 时值）
        assert_eq!(p.play_button_y, 39.0);
        // play mask
        assert_eq!(StagePart::play_button_flag_pos(), (216.0, 156.0));
        // refresh
        p.edit_mode = true;
        p.turbo_mode = true;
        p.project_owner = "bob".to_string();
        p.user_name = "bob".to_string();
        p.project_is_private = false;
        p.refresh();
        assert!(p.readouts_visible);
        assert!(p.project_title.visible);
        assert_eq!(p.project_info.text, "by bob (shared)");
        assert!(p.project_title.tf.is_input);
        assert!(p.turbo_indicator.visible_flag);
        assert!(!p.fullscreen_button.visible);
        p.embed_mode = false;
        p.edit_mode = false;
        p.player_only_mode = true;
        p.refresh();
        assert!(!p.readouts_visible);
        assert!(p.fullscreen_button.visible);
        assert_eq!(p.project_info.text, "by bob (shared)");
    }

    #[test]
    fn runtime_callbacks_and_mouse_readout() {
        let mut p = StagePart::new(None);
        p.set_width_height(480, 400, 1.0);
        p.thread_count = 1;
        p.step();
        assert!(p.run_button.is_on());
        assert!(!p.stop_button.is_on());
        // threadStarted 置 0 后 updateRunStopButtons 末尾仍自增 -> 1
        assert_eq!(p.run_button_on_ticks, 1);
        p.thread_count = 0;
        p.step();
        assert_eq!(p.run_button_on_ticks, 2);
        p.step();
        assert_eq!(p.run_button_on_ticks, 3);
        p.step();
        assert_eq!(p.run_button_on_ticks, 4);
        assert!(!p.run_button.is_on());
        assert!(p.stop_button.is_on());

        p.click_stop();
        assert_eq!(p.runtime_stop_all_calls, 1);
        p.thread_count = 2;
        p.thread_started();
        assert!(p.run_button.is_on());
        assert!(!p.stop_button.is_on());
        assert_eq!(p.run_button_on_ticks, 0);

        // play button pressed：shift 切换 turbo，否则隐藏并启动绿旗
        p.play_button_visible = true;
        p.click_run(true);
        assert_eq!(p.turbo_toggle_requests, 1);
        assert!(p.turbo_mode);
        assert!(p.play_button_visible);
        p.click_run(false);
        assert_eq!(p.runtime_start_green_flags_calls, 1);
        assert!(!p.play_button_visible);
        p.show_play_button();
        assert!(p.play_button_visible);

        // fullscreen toggle
        assert!(p.click_fullscreen());
        assert_eq!(p.set_presentation_mode_requests, vec![true]);
        assert!(p.fullscreen_button.is_on());
        p.player_only_mode = true;
        p.draw_outline();
        assert!(!p.version_info.visible_flag);
        assert!(p.click_fullscreen());
        assert_eq!(p.set_presentation_mode_requests, vec![true, false]);
        p.draw_outline();
        assert!(p.version_info.visible_flag);

        p.title_changed();
        assert_eq!(p.js_edit_title_calls, 1);

        // 鼠标读数怪癖：screen 坐标与上次 scratch 整数比较
        p.edit_mode = true;
        p.stage_mouse_x = 10.0;
        p.stage_mouse_y = 20.0;
        p.scratch_mouse_x = 240;
        p.scratch_mouse_y = -80;
        p.step();
        assert_eq!(p.last_x, 240);
        assert_eq!(p.last_y, -80);
        assert_eq!(p.x_readout.text, "240");
        assert_eq!(p.y_readout.text, "-80");
        // 原版比较的是屏幕坐标与上次 scratch 整数：除非二者相等否则每帧刷新
        p.stage_mouse_x = 240.0;
        p.stage_mouse_y = -80.0;
        p.scratch_mouse_x = 123;
        p.step();
        assert_eq!(p.x_readout.text, "240");
        p.stage_mouse_x = 11.0;
        p.step();
        assert_eq!(p.x_readout.text, "123");

        p.project_owner = String::new();
        p.project_id = String::new();
        p.update_project_info();
        assert_eq!(p.project_info.text, "");
        assert!(p.project_title.tf.is_input);
        p.project_id = "x".to_string();
        p.update_project_info();
        assert!(!p.project_title.tf.is_input);
    }
}
