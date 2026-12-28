//! `ui/parts/SoundsPart.as` 的 Rust 移植。
//!
//! 声音页：左侧 `MediaPane("sounds")` 列表 + 顶部 “New sound” 菜单按钮，右侧
//! 名称框与 `SoundEditor` 波形编辑器。
//!
//! # 与 AS3 的差异
//! - `app.viewedObj()`/`app.addSound`/`app.setTab`/`app.setSaveNeeded` 改为
//!   `viewed_obj: Option<ObjRef>` 与请求记录（`save_needed_requests`、
//!   `set_tab_requests`）。
//! - `Editor` 构造不需要 app；`selectSound` 用 `sound_name` 比较（原版按对象身份）。
//! - 原版构造时监听 `stage.KEY_DOWN -> editor.keyDown`；宿主可在收到按键时调用
//!   `editor.key_down`。
//! - `recordSound` 的空 WAV 用 `encode_wav_pcm16(&[], 22050)` 近似原版
//!   `WAVFile.encode(new ByteArray(), 0, 22050, false)`。
//! - `ScrollFrame.setContents` 拷贝内容：媒体列表变化后通过
//!   [`SoundsPart::sync_list_frame`] 同步。

use crate::css::{self, TextFormatSpec};
use crate::scratch::obj::ObjRef;
use crate::scratch::sound::{encode_wav_pcm16, ScratchSound};
use crate::soundedit::SoundEditor;
use crate::ui::media::media_library::MediaLibrary;
use crate::ui::media::media_pane::MediaPane;
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};
use crate::uiwidgets::{EditableLabel, IconButton, Menu, ScrollFrame};

pub const COLUMN_WIDTH: i32 = 106;

#[derive(Clone, Debug, PartialEq)]
pub struct SoundsPartShape {
    pub tab_rect: Option<(f64, f64, f64, f64)>,
    pub panel_rect: Option<(f64, f64, f64, f64)>,
    pub tab_color: i32,
    pub panel_color: i32,
    pub border_color: i32,
    pub border_line_width: f64,
    pub cleared: u32,
}

pub struct SoundsPart {
    pub app: Option<String>,
    pub viewed_obj: Option<ObjRef>,
    pub current_index: i32,
    pub shape: SoundsPartShape,
    pub new_sound_button: IconButton,
    pub list_frame: ScrollFrame,
    pub media_pane: MediaPane,
    pub name_field: EditableLabel,
    pub name_field_visible: bool,
    pub editor: SoundEditor,
    pub editor_visible: bool,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    pub last_menu: Option<Menu>,
    pub last_media_library: Option<MediaLibrary>,
    pub save_needed_requests: u32,
    pub set_tab_requests: Vec<String>,
    pub add_sound_requests: u32,
    pub select_sound_calls: Vec<String>,
}

impl SoundsPart {
    /// 对应 `new SoundsPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let mut new_sound_button = IconButton::new("showNewSoundMenu", 0.0, 0.0, false);
        new_sound_button.set_label(
            "New sound",
            css::TEXT_COLOR,
            css::BUTTON_LABEL_OVER_COLOR,
            true,
        );
        let mut sp = Self {
            app: app.map(|s| s.to_string()),
            viewed_obj: None,
            current_index: 0,
            shape: SoundsPartShape {
                tab_rect: None,
                panel_rect: None,
                tab_color: css::TAB_COLOR,
                panel_color: css::PANEL_COLOR,
                border_color: css::BORDER_COLOR,
                border_line_width: 0.5,
                cleared: 0,
            },
            new_sound_button,
            list_frame: ScrollFrame::new(false),
            media_pane: MediaPane::new(app, "sounds"),
            name_field: EditableLabel::new(Some("nameChanged"), None),
            name_field_visible: true,
            editor: SoundEditor::new(),
            editor_visible: true,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            last_menu: None,
            last_media_library: None,
            save_needed_requests: 0,
            set_tab_requests: Vec::new(),
            add_sound_requests: 0,
            select_sound_calls: Vec::new(),
        };
        sp.add_list_frame();
        sp
    }

    pub fn set_viewed_obj(&mut self, obj: Option<ObjRef>) {
        self.viewed_obj = obj;
    }

    /// 对应 `selectSound(sound)`。
    pub fn select_sound(&mut self, sound: &ScratchSound) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let name = sound.sound_name.clone();
        let len = obj.borrow().sounds.len();
        if len == 0 {
            return;
        }
        self.current_index = 0;
        for i in 0..len {
            if obj.borrow().sounds[i].sound_name == name {
                self.current_index = i as i32;
            }
        }
        self.media_pane.sound_current_index = self.current_index.max(0) as usize;
        self.media_pane.update_selection();
        self.select_sound_calls.push(name);
        self.refresh();
    }

    pub fn select_sound_at(&mut self, index: i32) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let sound = obj.borrow().sounds.get(index.max(0) as usize).cloned();
        if let Some(s) = sound {
            self.select_sound(&s);
        }
    }

    /// 对应 `refresh()`。
    pub fn refresh(&mut self) {
        if let Some(obj) = self.viewed_obj.clone() {
            self.media_pane.viewed_obj = Some(obj);
        }
        self.media_pane.sound_current_index = self.current_index.max(0) as usize;
        self.media_pane.refresh();
        self.sync_list_frame();
        self.name_field.set_contents("");
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        if obj.borrow().sounds.is_empty() {
            self.name_field_visible = false;
            self.editor_visible = false;
            return;
        }
        self.name_field_visible = true;
        self.editor_visible = true;
        self.editor.waveform.stop_all();
        let s_opt = {
            let ob = obj.borrow();
            if self.current_index >= 0 && (self.current_index as usize) < ob.sounds.len() {
                Some(ob.sounds[self.current_index as usize].clone())
            } else {
                None
            }
        };
        if let Some(s) = s_opt {
            self.name_field.set_contents(&s.sound_name);
            let mut editor_sound = s;
            self.editor.waveform.edit_sound(&mut editor_sound);
        }
    }

    /// 对应 `setWidthHeight(param1, param2)`。
    pub fn set_width_height(&mut self, param1: i32, param2: i32) {
        self.w = param1 as f64;
        self.h = param2 as f64;
        self.shape.cleared += 1;
        self.shape.tab_rect = Some((0.0, 0.0, param1 as f64, param2 as f64));
        self.shape.panel_rect = Some((
            (COLUMN_WIDTH + 1) as f64,
            5.0,
            (param1 - COLUMN_WIDTH - 6) as f64,
            (param2 - 10) as f64,
        ));
        self.fix_layout();
    }

    /// 对应私有 `fixlayout()`（保留先按旧 `list_frame.y` 计算高度再置 y=24 的顺序）。
    pub fn fix_layout(&mut self) {
        self.new_sound_button.x = 7.0;
        self.new_sound_button.y = 7.0;
        let h = self.h;
        let old_y = self.list_frame.y;
        self.list_frame.set_width_height(COLUMN_WIDTH as f64, h - old_y);
        self.list_frame.x = 1.0;
        self.list_frame.y = 24.0;
        let loc1 = (COLUMN_WIDTH + 13) as f64;
        let loc2 = self.w - loc1 - 15.0;
        self.name_field.set_width(loc2);
        self.name_field.x = loc1;
        self.name_field.y = 15.0;
        self.editor.set_width_height(loc2 as i32, 200);
        self.editor.x = loc1;
        self.editor.y = 43.0;
        self.sync_list_frame();
    }

    fn add_list_frame(&mut self) {
        let mut lf = ScrollFrame::new(false);
        self.media_pane = MediaPane::new(self.app.as_deref(), "sounds");
        let mut c = self.media_pane.contents.clone();
        c.color = css::TAB_COLOR;
        lf.set_contents(c);
        lf.contents.color = css::TAB_COLOR;
        lf.allow_horizontal_scrollbar = false;
        self.list_frame = lf;
        self.sync_list_frame();
    }

    /// 同步媒体列表内容到 `list_frame`。
    pub fn sync_list_frame(&mut self) {
        let mw = self.list_frame.mask_width;
        let mh = self.list_frame.mask_height;
        let x = self.list_frame.x;
        let y = self.list_frame.y;
        let allow_h = self.list_frame.allow_horizontal_scrollbar;
        let mut c = self.media_pane.contents.clone();
        c.color = css::TAB_COLOR;
        c.parent_is_frame = true;
        c.parent_visible_w = mw;
        c.parent_visible_h = mh;
        self.list_frame.contents = c;
        self.list_frame.has_contents = true;
        self.list_frame.x = x;
        self.list_frame.y = y;
        self.list_frame.mask_width = mw;
        self.list_frame.mask_height = mh;
        self.list_frame.allow_horizontal_scrollbar = allow_h;
    }

    /// 对应私有 `nameChanged()`。
    pub fn name_changed(&mut self) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let len = obj.borrow().sounds.len();
        if len == 0 {
            self.current_index = -1;
            return;
        }
        self.current_index = self.current_index.min((len - 1) as i32);
        let new_name = self.name_field.contents().to_string();
        if let Some(s) = obj.borrow_mut().sounds.get_mut(self.current_index as usize) {
            s.sound_name = new_name;
        }
        self.media_pane.refresh();
        self.sync_list_frame();
    }

    /// 对应 `showNewSoundMenu(button)`。
    pub fn show_new_sound_menu(&mut self, button: &IconButton) -> Menu {
        let mut m = Menu::new(None, 11_579_568, 28.0);
        m.min_width = 90.0;
        m.add_callback_item("Library", "soundFromLibrary", true);
        m.add_callback_item("Record", "recordSound", true);
        m.add_callback_item("Import", "soundFromComputer", true);
        m.show_on_stage(
            480.0,
            360.0,
            0.0,
            0.0,
            button.x - 1.0,
            button.y + button.height - 2.0,
        );
        self.last_menu = Some(m.clone());
        m
    }

    /// 分派菜单/按钮动作。
    pub fn perform_action(&mut self, action: &str) -> bool {
        match action {
            "soundFromLibrary" => self.sound_from_library(),
            "soundFromComputer" => self.sound_from_computer(),
            "recordSound" => self.record_sound(),
            _ => return false,
        }
        true
    }

    pub fn sound_from_library(&mut self) {
        let mut lib = MediaLibrary::new(self.app.as_deref(), "sound", Some("addSound"));
        lib.open();
        self.last_media_library = Some(lib);
    }

    pub fn sound_from_computer(&mut self) {
        let mut lib = MediaLibrary::new(self.app.as_deref(), "sound", Some("addSound"));
        lib.import_from_disk();
        self.last_media_library = Some(lib);
    }

    /// 对应 `recordSound()`：创建空 WAV（22050Hz）并经 `app.addSound` 添加。
    pub fn record_sound(&mut self) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let name = obj.borrow().unused_sound_name("recording1");
        let data = encode_wav_pcm16(&[], 22050);
        let snd = ScratchSound::new(&name, Some(data));
        self.app_add_sound(snd);
    }

    /// 对应 `Scratch.addSound(sound)`：命名去重 → 加入当前对象 → setSaveNeeded →
    /// selectSound(sound) → setTab("sounds")。
    pub fn app_add_sound(&mut self, mut sound: ScratchSound) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        sound.sound_name = obj.borrow().unused_sound_name(&sound.sound_name);
        let name = sound.sound_name.clone();
        obj.borrow_mut().sounds.push(sound.clone());
        self.add_sound_requests += 1;
        self.save_needed_requests += 1;
        // 原版 selectSound 会刷新列表/编辑器并记录；此处直接按名称查找。
        let len = obj.borrow().sounds.len();
        self.current_index = 0;
        for i in 0..len {
            if obj.borrow().sounds[i].sound_name == name {
                self.current_index = i as i32;
            }
        }
        self.media_pane.sound_current_index = self.current_index.max(0) as usize;
        self.media_pane.update_selection();
        self.select_sound_calls.push(name);
        self.set_tab_requests.push("sounds".to_string());
        self.refresh();
    }

    /// 原版静态 `strings()`。
    pub fn strings() -> [&'static str; 2] {
        ["New sound", "recording1"]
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
    use crate::scratch::obj::ScratchObj;

    #[test]
    fn constructor_layout_and_refresh_empty_vs_sounds() {
        let mut sp = SoundsPart::new(None);
        assert_eq!(sp.new_sound_button.label.as_ref().unwrap().text, "New sound");
        assert!(sp.new_sound_button.is_momentary);
        assert!(!sp.list_frame.allow_horizontal_scrollbar);
        sp.set_width_height(480, 360);
        assert_eq!(sp.shape.panel_rect.unwrap().0, 107.0);
        assert_eq!(sp.new_sound_button.x, 7.0);
        assert_eq!(sp.new_sound_button.y, 7.0);
        // 首次 fixlayout 保留旧 y=0 的怪癖：mask height = 360-0
        assert_eq!(sp.list_frame.x, 1.0);
        assert_eq!(sp.list_frame.y, 24.0);
        assert_eq!(sp.list_frame.mask_width, 106.0);
        assert_eq!(sp.list_frame.mask_height, 360.0);
        assert_eq!(sp.name_field.x, 119.0);
        assert_eq!(sp.name_field.y, 15.0);
        assert_eq!(sp.editor.x, 119.0);
        assert_eq!(sp.editor.y, 43.0);
        assert_eq!(sp.editor.width, (480 - 119 - 15) as i32);
        assert_eq!(sp.editor.height, 200);

        let obj = ScratchObj::new_sprite("Sprite1");
        {
            let mut ob = obj.borrow_mut();
            ob.sounds = vec![ScratchSound::new("s1", None), ScratchSound::new("s2", None)];
        }
        sp.set_viewed_obj(Some(obj.clone()));
        sp.refresh();
        assert_eq!(sp.media_pane.items.len(), 2);
        assert!(sp.name_field_visible);
        assert!(sp.editor_visible);
        assert_eq!(sp.name_field.contents(), "s1");
        assert_eq!(sp.current_index, 0);

        // 选择第二个声音
        let s2 = obj.borrow().sounds[1].clone();
        sp.select_sound(&s2);
        assert_eq!(sp.current_index, 1);
        assert_eq!(sp.name_field.contents(), "s2");
        assert!(sp.media_pane.items[1].is_highlighted());
        assert_eq!(sp.select_sound_calls, vec!["s2".to_string()]);

        // 改名为 s2b（同步到列表）
        sp.name_field.set_contents("s2b");
        sp.name_changed();
        assert_eq!(obj.borrow().sounds[1].sound_name, "s2b");
        assert_eq!(sp.media_pane.items[1].label.text, "s2b");

        // 空声音对象：隐藏名称框/编辑器
        let empty = ScratchObj::new_sprite("Empty");
        empty.borrow_mut().sounds.clear();
        sp.set_viewed_obj(Some(empty));
        sp.refresh();
        assert!(!sp.name_field_visible);
        assert!(!sp.editor_visible);
    }

    #[test]
    fn menu_record_library_computer_and_strings() {
        let mut sp = SoundsPart::new(None);
        sp.set_width_height(480, 360);
        let obj = ScratchObj::new_sprite("Sprite1");
        obj.borrow_mut().sounds.clear();
        sp.set_viewed_obj(Some(obj.clone()));
        sp.refresh();
        let btn = sp.new_sound_button.clone();
        let m = sp.show_new_sound_menu(&btn);
        assert_eq!(m.all_items.len(), 3);
        assert_eq!(m.all_items[0].label, "Library");
        assert_eq!(m.all_items[1].label, "Record");
        assert_eq!(m.all_items[2].label, "Import");

        // Record 添加 recording1 声音、切到 sounds 标签并选中
        assert!(sp.perform_action("recordSound"));
        assert_eq!(obj.borrow().sounds.len(), 1);
        assert_eq!(obj.borrow().sounds[0].sound_name, "recording1");
        assert!(obj.borrow().sounds[0].sound_data.is_some());
        assert_eq!(sp.add_sound_requests, 1);
        assert_eq!(sp.save_needed_requests, 1);
        assert_eq!(sp.set_tab_requests, vec!["sounds".to_string()]);
        assert!(sp.name_field_visible);
        assert_eq!(sp.name_field.contents(), "recording1");

        assert!(sp.perform_action("soundFromLibrary"));
        let lib = sp.last_media_library.as_ref().unwrap();
        assert_eq!(lib.asset_type, "sound");
        assert_eq!(lib.open_calls, 1);
        assert!(sp.perform_action("soundFromComputer"));
        let lib2 = sp.last_media_library.as_ref().unwrap();
        assert_eq!(lib2.import_from_disk_calls, 1);
        assert_eq!(
            SoundsPart::strings(),
            ["New sound", "recording1"]
        );
    }
}
