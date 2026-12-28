//! `SoundEditor.as` 的 Rust 移植。
//!
//! 原版是 Flash `Sprite` 容器：包含 `WaveformView`、`SoundLevelMeter`、
//! `Scrollbar`、播放/停止/录音按钮、Edit/Effects 菜单按钮与指示图形。
//! 本 crate 保留布局公式、菜单项、快捷键与按钮状态；位图/菜单弹窗绘制
//! 交给未来渲染层。
//!
//! 资源缺失说明：`playSnd/stopSnd/recordSnd` 位图尺寸来自 SWF，仓库中无
//! 对应 bitmap 数据，构造时使用 24×24 占位尺寸；Edit/Effects 菜单按钮宽度
//! 用 `approx_text_width` 近似。布局公式本身与原版一致。

use crate::scratch::sound::ScratchSound;
use crate::soundedit::sound_level_meter::SoundLevelMeter;
use crate::soundedit::waveform_view::WaveformView;
use crate::uiwidgets::{IconButton, Scrollbar};

pub const WAVE_HEIGHT: i32 = 170;
pub const BORDER_COLOR: i32 = 6316128;
pub const BG_COLOR: i32 = 15790320;
pub const CORNER_RADIUS: i32 = 20;
const ICON_BUTTON_SIZE: f64 = 24.0;

#[derive(Clone, Debug, Default)]
pub struct SoundIndicator {
    pub x: f64,
    pub y: f64,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEditAction {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    DeleteSelection,
    SelectAll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEffectAction {
    FadeIn,
    FadeOut,
    Louder,
    Softer,
    Silence,
    Reverse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundMenuEntry {
    pub label: &'static str,
    /// `None` 表示菜单分隔线。
    pub action: Option<SoundMenuAction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundMenuAction {
    Edit(SoundEditAction),
    Effect(SoundEffectAction),
}

#[derive(Clone, Debug)]
pub struct SoundEditor {
    pub waveform: WaveformView,
    pub level_meter: SoundLevelMeter,
    pub scrollbar: Scrollbar,
    pub play_button: IconButton,
    pub stop_button: IconButton,
    pub record_button: IconButton,
    pub edit_button: IconButton,
    pub effects_button: IconButton,
    pub record_indicator: SoundIndicator,
    pub play_indicator: SoundIndicator,
    pub width: i32,
    pub height: i32,
    /// 模拟原版 `stage.focus` 守卫：为 true 时 `key_down` 直接返回。
    pub focused: bool,
    /// DisplayObject 坐标（供 SoundsPart 等布局使用）。
    pub x: f64,
    pub y: f64,
}

impl Default for SoundEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundEditor {
    /// 对应 `new SoundEditor(app)`；`app` 仅用于素材/UI 回调，本 crate 省略。
    pub fn new() -> Self {
        let play_button = IconButton::new(
            "playSnd",
            ICON_BUTTON_SIZE,
            ICON_BUTTON_SIZE,
            true,
        );
        let stop_button = IconButton::new(
            "stopSnd",
            ICON_BUTTON_SIZE,
            ICON_BUTTON_SIZE,
            true,
        );
        let record_button = IconButton::new(
            "recordSnd",
            ICON_BUTTON_SIZE,
            ICON_BUTTON_SIZE,
            true,
        );
        let edit_width = crate::watchers::approx_text_width("Edit", 12, false) as f64 + 16.0;
        let effects_width =
            crate::watchers::approx_text_width("Effects", 12, false) as f64 + 16.0;
        let mut edit_button = IconButton::new("Edit", edit_width, 18.0, false);
        edit_button.is_momentary = true;
        let mut effects_button = IconButton::new("Effects", effects_width, 18.0, false);
        effects_button.is_momentary = true;
        let mut play_button = play_button;
        play_button.is_momentary = true;
        let mut stop_button = stop_button;
        stop_button.is_momentary = true;
        let mut record_button = record_button;
        record_button.is_momentary = true;
        let mut editor = Self {
            waveform: WaveformView::new(),
            level_meter: SoundLevelMeter::new(12, WAVE_HEIGHT),
            scrollbar: Scrollbar::new(10.0, 10.0),
            play_button,
            stop_button,
            record_button,
            edit_button,
            effects_button,
            record_indicator: SoundIndicator::default(),
            play_indicator: SoundIndicator::default(),
            width: 0,
            height: 0,
            focused: false,
            x: 0.0,
            y: 0.0,
        };
        editor.update_indicators();
        editor
    }

    pub fn set_width_height(&mut self, width: i32, height: i32) {
        self.width = width;
        self.height = height;
        self.level_meter.x = 0.0;
        self.level_meter.y = 0.0;
        self.waveform.x = 23.0;
        self.waveform.y = 0.0;
        self.scrollbar.x = 25.0;
        self.scrollbar.y = WAVE_HEIGHT as f64 + 5.0;
        let w = width - self.waveform.x as i32;
        self.waveform.set_width_height(w, WAVE_HEIGHT);
        self.scrollbar.set_width_height(w as f64, 10.0);
        let mut x = self.waveform.x - 2.0;
        let y = self.waveform.y + WAVE_HEIGHT as f64 + 25.0;
        // 原版按钮顺序：play、stop、record
        self.play_button.x = x;
        self.play_button.y = y;
        x += self.play_button.width + 8.0;
        self.stop_button.x = x;
        self.stop_button.y = y;
        x += self.stop_button.width + 8.0;
        self.record_button.x = x;
        self.record_button.y = y;
        x += self.record_button.width + 8.0;
        self.edit_button.x = x + 20.0;
        self.edit_button.y = y;
        self.effects_button.x = self.edit_button.x + self.edit_button.width + 15.0;
        self.effects_button.y = self.edit_button.y;
        self.record_indicator.x = self.record_button.x + 9.0;
        self.record_indicator.y = self.record_button.y + 8.0;
        self.play_indicator.x = self.play_button.x + 12.0;
        self.play_indicator.y = self.play_button.y + 7.0;
    }

    pub fn update_indicators(&mut self) {
        self.record_indicator.visible = self.waveform.is_recording();
        self.play_indicator.visible = self.waveform.is_playing();
    }

    pub fn sync_scrollbar(&mut self) {
        self.scrollbar
            .update(self.waveform.scroll_value, self.waveform.scroll_fraction);
    }

    fn sync_ui(&mut self) {
        self.update_indicators();
        self.sync_scrollbar();
    }

    // ----- 供按钮/快捷键调用的包装（自动同步指示器与滚动条） -----

    pub fn edit_sound(&mut self, sound: &mut ScratchSound) {
        self.waveform.edit_sound(sound);
        self.sync_ui();
    }

    pub fn start_playing(&mut self) {
        self.waveform.start_playing();
        self.sync_ui();
    }

    pub fn stop_all(&mut self) {
        self.waveform.stop_all();
        self.sync_ui();
    }

    pub fn toggle_playing(&mut self) {
        self.waveform.toggle_playing();
        self.sync_ui();
    }

    pub fn toggle_recording(&mut self) {
        self.waveform.toggle_recording();
        self.sync_ui();
    }

    pub fn record_float_samples(&mut self, floats: &[f32]) {
        if !self.waveform.is_recording() {
            return;
        }
        self.waveform.record_float_samples(floats);
        let level = self.waveform.last_mic_level;
        self.level_meter.set_level(level);
    }

    pub fn select_all(&mut self) {
        self.waveform.select_all();
        self.sync_ui();
    }

    pub fn copy(&mut self) {
        self.waveform.copy();
    }

    pub fn cut(&mut self) {
        self.waveform.cut();
        self.sync_ui();
    }

    pub fn paste(&mut self) {
        self.waveform.paste();
        self.sync_ui();
    }

    pub fn delete_selection(&mut self, shift_key: bool) {
        self.waveform.delete_selection(shift_key);
        self.sync_ui();
    }

    pub fn undo(&mut self) {
        self.waveform.undo();
        self.sync_ui();
    }

    pub fn redo(&mut self) {
        self.waveform.redo();
        self.sync_ui();
    }

    pub fn zoom_in(&mut self) {
        self.waveform.zoom_in();
        self.sync_ui();
    }

    pub fn zoom_out(&mut self) {
        self.waveform.zoom_out();
        self.sync_ui();
    }

    pub fn apply_effect(&mut self, effect: &str, shift_key: bool) {
        self.waveform.apply_effect(effect, shift_key);
        self.sync_ui();
    }

    /// 对应 `editMenu` 构造的菜单项（分隔线 `action = None`）。
    pub fn edit_menu_items(&self) -> Vec<SoundMenuEntry> {
        vec![
            SoundMenuEntry {
                label: "undo (Z)",
                action: Some(SoundMenuAction::Edit(SoundEditAction::Undo)),
            },
            SoundMenuEntry {
                label: "redo (Y)",
                action: Some(SoundMenuAction::Edit(SoundEditAction::Redo)),
            },
            SoundMenuEntry {
                label: "",
                action: None,
            },
            SoundMenuEntry {
                label: "cut (X)",
                action: Some(SoundMenuAction::Edit(SoundEditAction::Cut)),
            },
            SoundMenuEntry {
                label: "copy (C)",
                action: Some(SoundMenuAction::Edit(SoundEditAction::Copy)),
            },
            SoundMenuEntry {
                label: "paste (V)",
                action: Some(SoundMenuAction::Edit(SoundEditAction::Paste)),
            },
            SoundMenuEntry {
                label: "",
                action: None,
            },
            SoundMenuEntry {
                label: "delete",
                action: Some(SoundMenuAction::Edit(SoundEditAction::DeleteSelection)),
            },
            SoundMenuEntry {
                label: "select all (A)",
                action: Some(SoundMenuAction::Edit(SoundEditAction::SelectAll)),
            },
        ]
    }

    /// 对应 `effectsMenu` 构造的菜单项。
    pub fn effects_menu_items(&self) -> Vec<SoundMenuEntry> {
        vec![
            SoundMenuEntry {
                label: "fade in",
                action: Some(SoundMenuAction::Effect(SoundEffectAction::FadeIn)),
            },
            SoundMenuEntry {
                label: "fade out",
                action: Some(SoundMenuAction::Effect(SoundEffectAction::FadeOut)),
            },
            SoundMenuEntry {
                label: "",
                action: None,
            },
            SoundMenuEntry {
                label: "louder",
                action: Some(SoundMenuAction::Effect(SoundEffectAction::Louder)),
            },
            SoundMenuEntry {
                label: "softer",
                action: Some(SoundMenuAction::Effect(SoundEffectAction::Softer)),
            },
            SoundMenuEntry {
                label: "silence",
                action: Some(SoundMenuAction::Effect(SoundEffectAction::Silence)),
            },
            SoundMenuEntry {
                label: "",
                action: None,
            },
            SoundMenuEntry {
                label: "reverse",
                action: Some(SoundMenuAction::Effect(SoundEffectAction::Reverse)),
            },
        ]
    }

    pub fn do_edit_menu_action(&mut self, action: SoundEditAction) {
        match action {
            SoundEditAction::Undo => self.waveform.undo(),
            SoundEditAction::Redo => self.waveform.redo(),
            SoundEditAction::Cut => self.waveform.cut(),
            SoundEditAction::Copy => self.waveform.copy(),
            SoundEditAction::Paste => self.waveform.paste(),
            SoundEditAction::DeleteSelection => self.waveform.delete_selection(false),
            SoundEditAction::SelectAll => self.waveform.select_all(),
        }
        self.sync_ui();
    }

    pub fn do_effect_menu_action(&mut self, action: SoundEffectAction, shift_key: bool) {
        let name = match action {
            SoundEffectAction::FadeIn => "fade in",
            SoundEffectAction::FadeOut => "fade out",
            SoundEffectAction::Louder => "louder",
            SoundEffectAction::Softer => "softer",
            SoundEffectAction::Silence => "silence",
            SoundEffectAction::Reverse => "reverse",
        };
        self.waveform.apply_effect(name, shift_key);
        self.sync_ui();
    }

    /// 对应 `keyDown(event)`：`key_code`/`char_code` 为 Flash KeyboardEvent 数值。
    pub fn key_down(
        &mut self,
        key_code: u32,
        char_code: u32,
        ctrl_key: bool,
        shift_key: bool,
    ) {
        if self.focused {
            return;
        }
        if key_code == 8 || key_code == 127 {
            self.waveform.delete_selection(shift_key);
        }
        if key_code == 37 {
            self.waveform.left_arrow();
        }
        if key_code == 39 {
            self.waveform.right_arrow();
        }
        if ctrl_key || shift_key {
            if let Some(ch) = char::from_u32(key_code) {
                match ch {
                    'A' => self.waveform.select_all(),
                    'C' => self.waveform.copy(),
                    'V' => self.waveform.paste(),
                    'X' => self.waveform.cut(),
                    'Y' => self.waveform.redo(),
                    'Z' => self.waveform.undo(),
                    _ => {}
                }
            }
        }
        if !ctrl_key {
            if let Some(ch) = char::from_u32(char_code) {
                match ch {
                    ' ' => self.waveform.toggle_playing(),
                    '+' => self.waveform.zoom_in(),
                    '-' => self.waveform.zoom_out(),
                    _ => {}
                }
            }
        }
        self.sync_ui();
    }

    /// 对应 `SoundEditor.strings()`：返回界面标题字符串。
    pub fn strings() -> Vec<&'static str> {
        vec!["Edit", "Effects"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::sound::ScratchSound;

    fn pcm_sound(samples: &[i16], rate: i32) -> ScratchSound {
        let mut s = ScratchSound::new("sound", None);
        s.rate = rate;
        s.save_edits(samples, rate);
        s
    }

    #[test]
    fn layout_positions_follow_original_formulas() {
        let mut ed = SoundEditor::new();
        assert_eq!(
            ed.edit_menu_items().iter().map(|e| e.label).collect::<Vec<_>>(),
            vec![
                "undo (Z)",
                "redo (Y)",
                "",
                "cut (X)",
                "copy (C)",
                "paste (V)",
                "",
                "delete",
                "select all (A)"
            ]
        );
        assert_eq!(ed.effects_menu_items().len(), 8);
        assert_eq!(SoundEditor::strings(), vec!["Edit", "Effects"]);
        ed.set_width_height(300, 400);
        assert_eq!((ed.level_meter.x, ed.level_meter.y), (0.0, 0.0));
        assert_eq!((ed.waveform.x, ed.waveform.y), (23.0, 0.0));
        assert_eq!((ed.scrollbar.x, ed.scrollbar.y), (25.0, 175.0));
        assert_eq!((ed.waveform.width, ed.waveform.height), (277.0, 170.0));
        assert_eq!((ed.scrollbar.w, ed.scrollbar.h), (277.0, 10.0));
        // 按钮从 waveform.x - 2 = 21 开始，间距 width + 8
        assert_eq!((ed.play_button.x, ed.play_button.y), (21.0, 195.0));
        assert_eq!(ed.stop_button.x, 21.0 + 24.0 + 8.0);
        assert_eq!(ed.record_button.x, 21.0 + 32.0 + 32.0);
        let after_buttons = ed.record_button.x + ed.record_button.width + 8.0;
        assert_eq!((ed.edit_button.x, ed.edit_button.y), (after_buttons + 20.0, 195.0));
        assert_eq!(
            ed.effects_button.x,
            ed.edit_button.x + ed.edit_button.width + 15.0
        );
        assert_eq!(ed.record_indicator.x, ed.record_button.x + 9.0);
        assert_eq!(ed.record_indicator.y, ed.record_button.y + 8.0);
        assert_eq!(ed.play_indicator.x, ed.play_button.x + 12.0);
        assert_eq!(ed.play_indicator.y, ed.play_button.y + 7.0);
    }

    #[test]
    fn keyboard_shortcuts_edit_and_play_indicators() {
        let samples: Vec<i16> = (0..192).map(|i| (i % 1000) as i16).collect();
        let mut sound = pcm_sound(&samples, 22050);
        let mut ed = SoundEditor::new();
        ed.set_width_height(300, 300);
        ed.edit_sound(&mut sound);
        // select all (ctrl+A)
        ed.key_down(65, 0, true, false);
        assert_eq!(ed.waveform.selection_start, 0);
        assert_eq!(
            ed.waveform.selection_end,
            ed.waveform.condensed_samples.len() as i32 - 1
        );
        // undo/redo via ctrl+Z/Y
        ed.key_down(67, 0, true, false); // copy
        assert!(!WaveformView::paste_buffer_snapshot().is_empty());
        ed.key_down(127, 0, false, false); // delete
        assert!(ed.waveform.samples.len() < 192);
        ed.key_down(90, 0, true, false); // undo
        assert_eq!(ed.waveform.samples.len(), 192);
        ed.key_down(89, 0, true, false); // redo
        assert!(ed.waveform.samples.len() < 192);
        // redo 把全选内容删空；撤销回到原始样本以继续测试缩放/播放
        ed.key_down(90, 0, true, false); // undo
        assert_eq!(ed.waveform.samples.len(), 192);
        // zoom in/out via +/-
        let sps = ed.waveform.samples_per_condensed_sample;
        ed.key_down(0, '-' as u32, false, false);
        assert_eq!(ed.waveform.samples_per_condensed_sample, (sps * 2).min(512));
        ed.key_down(0, '+' as u32, false, false);
        assert_eq!(ed.waveform.samples_per_condensed_sample, sps);
        // space toggles playing and updates indicator
        ed.key_down(0, ' ' as u32, false, false);
        assert!(ed.waveform.is_playing());
        assert!(ed.play_indicator.visible);
        ed.key_down(0, ' ' as u32, false, false);
        assert!(!ed.waveform.is_playing());
        assert!(!ed.play_indicator.visible);
        // focused guard
        ed.focused = true;
        ed.key_down(0, ' ' as u32, false, false);
        assert!(!ed.waveform.is_playing());
    }

    #[test]
    fn recording_updates_level_meter_and_indicators() {
        let mut sound = pcm_sound(&[100; 64], 22050);
        let mut ed = SoundEditor::new();
        ed.set_width_height(300, 300);
        ed.edit_sound(&mut sound);
        assert!(!ed.record_indicator.visible);
        ed.toggle_recording();
        assert!(ed.waveform.is_recording());
        assert!(ed.record_indicator.visible);
        ed.record_float_samples(&[0.25, -0.5]);
        assert!((ed.level_meter.recent_max - 50.0).abs() < 1e-6);
        assert!(ed.waveform.record_samples.as_ref().unwrap().len() == 2);
        ed.toggle_recording();
        assert!(!ed.waveform.is_recording());
        assert!(!ed.record_indicator.visible);
        assert_eq!(ed.waveform.samples.len(), 66);
    }
}
