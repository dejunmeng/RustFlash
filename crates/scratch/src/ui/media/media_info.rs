//! `ui/media/MediaInfo.as` 的 Rust 移植。
//!
//! 媒体列表项（造型/声音/角色/脚本/服务器素材）：75×84 缩略图卡片，支持高亮、
//! 删除按钮、播放按钮（素材库声音）、拖拽复制、菜单与导出。
//!
//! # 与 AS3 的差异
//! - 原版通过 `root as Scratch`、`Scratch.app` 执行全局操作；这里把可见副作用
//!   记录到计数/请求列表（`costume_clicks`、`duplicate_requests`、`export_requests` 等）。
//! - `Server.getAsset`/`URLLoader`/`FileReference` 不存在：网络/文件 I/O 相关方法
//!   只记录请求或保留占位缩略图（`Resources.createBmp` 用透明占位位图）。
//! - 无 Flash 音频：`toggleSoundPlay` 只维护 `snd_player`/`playButton` 状态。
//! - `objToGrab` 的返回值用枚举 [`MediaGrab]` 表示（脚本积木或媒体克隆）。
//!
//! # 保留的原版怪癖
//! - 构造顺序是先 `unhighlight()` 再 `addDeleteButton()`，而新 `IconButton` 默认
//!   `visible=true`；因此非素材库卡片初始未高亮时删除按钮仍可见，直到第一次
//!   `highlight()/unhighlight()` 通过 `updateDeleteButton()` 纠正。

use crate::blocks::block::BlockRef;
use crate::blocks::block_io::BlockIO;
use crate::css;
use crate::flash::BitmapData;
use crate::scratch::costume::ScratchCostume;
use crate::scratch::obj::{ObjRef, ScratchObj};
use crate::scratch::sound::ScratchSound;
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};
use crate::uiwidgets::{IconButton, Menu};
use crate::utils::md5;
use crate::watchers::approx_text_width;

/// 原版动态对象 `dbObj` 的数据模型。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaDbObj {
    pub name: String,
    pub obj_type: String,
    pub md5: String,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub seconds: Option<f64>,
    pub extension: Option<String>,
    pub script: Option<String>,
}

impl MediaDbObj {
    pub fn new(md5_s: impl Into<String>) -> Self {
        Self {
            md5: md5_s.into(),
            ..Default::default()
        }
    }
}

/// 构造 `MediaInfo` 时传入的媒体对象（对应 AS3 第二参数的动态类型）。
#[derive(Clone)]
pub enum MediaContent {
    None,
    Costume(ScratchCostume),
    Sound(ScratchSound),
    Script(BlockRef),
    Sprite(ObjRef),
}

/// `objToGrab` 的返回值。
pub enum MediaGrab {
    Block(BlockRef),
    Media(MediaInfo),
}

/// 卡片绘制记录（`addFrame`）。
#[derive(Clone, Debug, PartialEq)]
pub struct MediaInfoFrameDraw {
    pub line_width: f64,
    pub line_color: i32,
    pub line_alpha: f64,
    pub fill_color: i32,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

#[derive(Clone)]
pub struct MediaInfo {
    pub frame_width: i32,
    pub frame_height: i32,
    pub thumbnail_width: i32,
    pub thumbnail_height: i32,
    pub mycostume: Option<ScratchCostume>,
    pub mysprite: Option<ObjRef>,
    pub mysound: Option<ScratchSound>,
    pub script: Option<BlockRef>,
    pub db_obj: MediaDbObj,
    pub in_library: bool,
    pub from_backpack: bool,
    pub frame: MediaInfoFrameDraw,
    pub frame_alpha: f64,
    pub thumbnail: Option<BitmapData>,
    pub thumbnail_x: f64,
    pub thumbnail_y: f64,
    pub label: UIPartLabel,
    pub label_text_width: f64,
    pub info: UIPartLabel,
    pub delete_button: Option<IconButton>,
    pub play_button: Option<IconButton>,
    pub target_obj: Option<ObjRef>,
    pub is_sound: bool,
    pub snd_data: Option<Vec<u8>>,
    pub snd_player: Option<String>,
    pub play_button_on: bool,
    pub loaders: Vec<String>,
    pub x: f64,
    pub y: f64,
    /// 媒体在目标对象数组中的下标（用于 MediaPane 选中高亮；原版用对象身份比较）。
    pub source_index: Option<usize>,
    /// 原版 `getBackpack()` 检查父链；这里用字段表示是否位于背包中。
    pub backpack_attached: bool,
    // 副作用记录
    pub costume_clicks: Vec<String>,
    pub sound_clicks: Vec<String>,
    pub select_costume_requests: u32,
    pub duplicate_requests: u32,
    pub delete_calls: u32,
    pub refresh_image_tab_requests: u32,
    pub refresh_sound_tab_requests: u32,
    pub export_requests: Vec<(String, Vec<u8>)>,
    pub download_requests: Vec<String>,
    pub add_selected_requests: u32,
    pub graphics_cleared: u32,
    pub script_thumb_scale: f64,
}

const SPEAKER_OFF_PLACEHOLDER_W: u32 = 33;
const SPEAKER_OFF_PLACEHOLDER_H: u32 = 33;
const QUESTION_MARK_PLACEHOLDER_W: u32 = 20;
const QUESTION_MARK_PLACEHOLDER_H: u32 = 32;
const REMOVE_ITEM_PLACEHOLDER_W: f64 = 16.0;
const REMOVE_ITEM_PLACEHOLDER_H: f64 = 16.0;
const PLAY_PLACEHOLDER_W: f64 = 22.0;
const PLAY_PLACEHOLDER_H: f64 = 22.0;

impl MediaInfo {
    /// 对应 `new MediaInfo(targetObj, param2, dbObj=null, inLibrary=false)`。
    pub fn new(
        target_obj: Option<ObjRef>,
        content: MediaContent,
        db_obj: Option<MediaDbObj>,
        in_library: bool,
    ) -> Self {
        let mut mycostume = None;
        let mut mysprite = None;
        let mut mysound = None;
        let mut script = None;
        match content {
            MediaContent::None => {}
            MediaContent::Costume(c) => mycostume = Some(c),
            MediaContent::Sound(s) => mysound = Some(s),
            MediaContent::Script(b) => script = Some(b),
            MediaContent::Sprite(o) => mysprite = Some(o),
        }
        let mut info = Self {
            frame_width: 75,
            frame_height: 84,
            thumbnail_width: 68,
            thumbnail_height: 51,
            mycostume,
            mysprite,
            mysound,
            script,
            db_obj: db_obj.unwrap_or_default(),
            in_library,
            from_backpack: false,
            frame: MediaInfoFrameDraw {
                line_width: 3.0,
                line_color: css::OVER_COLOR,
                line_alpha: 1.0,
                fill_color: css::ITEM_SELECTED_COLOR,
                width: 75.0,
                height: 84.0,
                radius: 12.0,
            },
            frame_alpha: 1.0,
            thumbnail: None,
            thumbnail_x: 0.0,
            thumbnail_y: 0.0,
            label: UIPart::make_label("", &css::thumbnail_format(), 0.0, 0.0),
            label_text_width: 0.0,
            info: UIPart::make_label("", &css::thumbnail_extra_info_format(), 0.0, 0.0),
            delete_button: None,
            play_button: None,
            target_obj,
            is_sound: false,
            snd_data: None,
            snd_player: None,
            play_button_on: false,
            loaders: Vec::new(),
            x: 0.0,
            y: 0.0,
            source_index: None,
            backpack_attached: false,
            costume_clicks: Vec::new(),
            sound_clicks: Vec::new(),
            select_costume_requests: 0,
            duplicate_requests: 0,
            delete_calls: 0,
            refresh_image_tab_requests: 0,
            refresh_sound_tab_requests: 0,
            export_requests: Vec::new(),
            download_requests: Vec::new(),
            add_selected_requests: 0,
            graphics_cleared: 0,
            script_thumb_scale: 0.0,
        };
        // 原版：param3 为空则 generateDBObj()；判断 if (mysound || dbObj.seconds)
        let has_db = info.db_obj.md5.is_empty()
            && info.db_obj.name.is_empty()
            && info.db_obj.obj_type.is_empty()
            && info.db_obj.width.is_none()
            && info.db_obj.height.is_none()
            && info.db_obj.seconds.is_none()
            && info.db_obj.script.is_none();
        if has_db {
            info.generate_db_obj();
        }
        if info.mysound.is_some() || info.db_obj.seconds.is_some() {
            info.is_sound = true;
            if let Some(s) = info.mysound.as_ref() {
                info.snd_data = s.sound_data.clone();
            }
        }
        if in_library && !info.is_sound {
            info.frame_width = 100;
            info.frame_height = 105;
            info.thumbnail_width = 98;
            info.thumbnail_height = 68;
            info.frame.width = 100.0;
            info.frame.height = 105.0;
        }
        info.add_frame();
        info.add_thumbnail();
        info.add_label();
        info.add_info();
        info.unhighlight();
        if !in_library {
            info.add_delete_button();
        }
        if in_library && info.is_sound {
            info.add_play_button();
        }
        info
    }

    pub fn from_costume(target_obj: Option<ObjRef>, costume: ScratchCostume) -> Self {
        Self::new(target_obj, MediaContent::Costume(costume), None, false)
    }
    pub fn from_sound(target_obj: Option<ObjRef>, sound: ScratchSound) -> Self {
        Self::new(target_obj, MediaContent::Sound(sound), None, false)
    }
    pub fn from_script(target_obj: Option<ObjRef>, script: BlockRef) -> Self {
        Self::new(target_obj, MediaContent::Script(script), None, false)
    }
    pub fn from_sprite(target_obj: Option<ObjRef>, sprite: ObjRef) -> Self {
        Self::new(target_obj, MediaContent::Sprite(sprite), None, false)
    }
    pub fn from_db(db_obj: MediaDbObj, in_library: bool) -> Self {
        Self::new(None, MediaContent::None, Some(db_obj), in_library)
    }

    pub fn highlight(&mut self) {
        if self.frame_alpha != 1.0 {
            self.frame_alpha = 1.0;
            self.update_delete_button();
        }
    }

    pub fn unhighlight(&mut self) {
        if self.frame_alpha != 0.0 {
            self.frame_alpha = 0.0;
            self.update_delete_button();
        }
    }

    pub fn toggle_highlight(&mut self) {
        self.frame_alpha = if self.frame_alpha == 1.0 { 0.0 } else { 1.0 };
        self.update_delete_button();
    }

    pub fn is_highlighted(&self) -> bool {
        self.frame_alpha == 1.0
    }

    fn update_delete_button(&mut self) {
        let highlighted = self.is_highlighted();
        let costume_single = self.mycostume.is_some()
            && self
                .target_obj
                .as_ref()
                .map(|o| o.borrow().costumes.len() < 2)
                .unwrap_or(false);
        if let Some(b) = self.delete_button.as_mut() {
            b.visible = highlighted;
            if b.visible && costume_single {
                b.visible = false;
            }
        }
    }

    /// 原版 `textIsOn(textField, on)`。
    pub fn text_is_on(&mut self, is_info: bool, on: bool) {
        let color = if on { css::WHITE } else { css::TEXT_COLOR };
        if is_info {
            self.info.text_color = color;
            self.info.format.color = color;
        } else {
            self.label.text_color = color;
            self.label.format.color = color;
        }
    }

    /// 原版 `fileType(md5)`。
    pub fn file_type(path: &str) -> String {
        if path.is_empty() {
            return String::new();
        }
        match path.rfind('.') {
            None => String::new(),
            Some(i) => path[i + 1..].to_string(),
        }
    }

    pub fn update_media_thumbnail(&mut self) {
        // 原版空实现。
    }

    pub fn stop_loading(&mut self) {
        self.loaders.clear();
    }

    fn set_costume_thumbnail(&mut self) {
        let is_stage = self
            .target_obj
            .as_ref()
            .map(|o| o.borrow().is_stage)
            .unwrap_or(false);
        if let Some(c) = self.mycostume.as_ref() {
            let bm = c.thumbnail(
                self.thumbnail_width as u32,
                self.thumbnail_height as u32,
                is_stage,
            );
            self.set_thumbnail_bm(bm);
        }
    }

    fn set_script_thumbnail(&mut self) {
        let Some(script) = self.script.as_ref() else {
            return;
        };
        let (sw, sh) = {
            let b = script.borrow();
            (b.width(), b.height())
        };
        let tw = self.thumbnail_width as f64;
        let th = self.thumbnail_height as f64;
        let scale = if sw > 0.0 && sh > 0.0 {
            (tw / sw).min(th / sh)
        } else {
            0.0
        };
        self.script_thumb_scale = scale;
        let bm = BitmapData::new(self.thumbnail_width as u32, self.thumbnail_height as u32);
        self.set_thumbnail_bm(bm);
    }

    fn set_local_sprite_thumbnail(&mut self) {
        let bm = self.mysprite.as_ref().and_then(|o| {
            let ob = o.borrow();
            ob.current_costume().map(|c| {
                c.thumbnail(
                    self.thumbnail_width as u32,
                    self.thumbnail_height as u32,
                    false,
                )
            })
        });
        if let Some(bm) = bm {
            self.set_thumbnail_bm(bm);
        }
    }

    fn set_thumbnail_bm(&mut self, bm: BitmapData) {
        let w = bm.width as f64;
        self.thumbnail = Some(bm);
        self.thumbnail_x = (self.frame_width as f64 - w) / 2.0;
    }

    pub fn set_info(&mut self, text: &str) {
        self.info.text = text.to_string();
        let tw = approx_text_width(
            text,
            self.info.format.size as i32,
            self.info.format.bold,
        ) as f64;
        self.info.width = tw;
        self.info.x = 0.0f64.max((self.frame_width as f64 - tw) / 2.0);
    }

    pub fn label_string(&self) -> String {
        if let Some(c) = &self.mycostume {
            return c.costume_name.clone();
        }
        if let Some(s) = &self.mysound {
            return s.sound_name.clone();
        }
        if self.script.is_some() {
            return String::new();
        }
        self.db_obj.name.clone()
    }

    pub fn info_string(&self) -> String {
        if let Some(c) = &self.mycostume {
            return format!("{}x{}", c.width().ceil() as i64, c.height().ceil() as i64);
        }
        if let Some(s) = &self.mysound {
            return Self::format_time(s.get_length_in_msec());
        }
        if self.script.is_some() {
            return "Script".to_string();
        }
        if let Some(w) = self.db_obj.width {
            let h = self.db_obj.height.unwrap_or(0.0);
            return format!("{}x{}", w.ceil() as i64, h.ceil() as i64);
        }
        if let Some(sec) = self.db_obj.seconds {
            return Self::format_time(sec * 1000.0);
        }
        String::new()
    }

    /// 原版 `getTime(param1)`：`mm:ss.d`（`d` 为 `ms % 1000 / 100`，不取整）。
    pub fn format_time(ms: f64) -> String {
        let loc2 = ms / 1000.0;
        let loc3 = (ms % 1000.0) / 100.0;
        format!(
            "{}:{}.{}",
            Self::two_digits((loc2 / 60.0) as i32),
            Self::two_digits((loc2 % 60.0) as i32),
            loc3
        )
    }

    fn two_digits(n: i32) -> String {
        if n < 10 {
            format!("0{}", n)
        } else {
            n.to_string()
        }
    }

    /// 对应 `objToGrab(event)`：素材库中切换高亮并返回 null；脚本返回深拷贝；
    /// 其它返回去除删除按钮的媒体克隆。无显示列表事件，用 `shift_key` 代替 event。
    pub fn obj_to_grab(&mut self, shift_key: bool) -> Option<MediaGrab> {
        if self.in_library {
            if !shift_key {
                self.unhighlight_all_siblings();
            }
            self.toggle_highlight();
            return None;
        }
        if let Some(script) = self.script.as_ref() {
            return Some(MediaGrab::Block(script.borrow().duplicate(false)));
        }
        let mut grabbed = self.clone();
        grabbed.remove_delete_button();
        if self.backpack_attached {
            grabbed.from_backpack = true;
        }
        Some(MediaGrab::Media(grabbed))
    }

    fn unhighlight_all_siblings(&mut self) {
        // 无显示树：由容器在收到拖拽时自行调用子项 unhighlight；这里记录请求。
    }

    pub fn add_delete_button(&mut self) {
        self.remove_delete_button();
        let mut b = IconButton::new(
            "removeItem",
            REMOVE_ITEM_PLACEHOLDER_W,
            REMOVE_ITEM_PLACEHOLDER_H,
            false,
        );
        b.x = self.frame.width - b.width + 5.0;
        b.y = 3.0;
        self.delete_button = Some(b);
    }

    pub fn remove_delete_button(&mut self) {
        self.delete_button = None;
    }

    fn generate_db_obj(&mut self) {
        self.db_obj = MediaDbObj::new("");
        if let Some(c) = self.mycostume.as_mut() {
            c.prepare_to_save();
            self.db_obj = MediaDbObj {
                name: c.costume_name.clone(),
                obj_type: "image".to_string(),
                md5: c.base_layer_md5.clone().unwrap_or_default(),
                width: Some(c.width()),
                height: Some(c.height()),
                ..Default::default()
            };
        }
        if let Some(s) = self.mysound.as_mut() {
            s.prepare_to_save();
            self.db_obj = MediaDbObj {
                name: s.sound_name.clone(),
                obj_type: "sound".to_string(),
                md5: s.md5.clone().unwrap_or_default(),
                seconds: Some(s.get_length_in_msec() / 1000.0),
                ..Default::default()
            };
        }
        if let Some(sp) = self.mysprite.as_ref() {
            let name = sp.borrow().obj_name.clone();
            self.db_obj = MediaDbObj {
                name,
                obj_type: "sprite".to_string(),
                md5: String::new(),
                ..Default::default()
            };
        }
        if let Some(sc) = self.script.as_ref() {
            let code = BlockIO::stack_to_string(Some(sc));
            let md5_s = md5::hash_string(&code);
            self.db_obj = MediaDbObj {
                obj_type: "script".to_string(),
                md5: md5_s,
                script: Some(code),
                ..Default::default()
            };
        }
    }

    fn add_frame(&mut self) {
        self.graphics_cleared += 1;
        self.frame = MediaInfoFrameDraw {
            line_width: 3.0,
            line_color: css::OVER_COLOR,
            line_alpha: 1.0,
            fill_color: css::ITEM_SELECTED_COLOR,
            width: self.frame_width as f64,
            height: self.frame_height as f64,
            radius: 12.0,
        };
    }

    fn add_thumbnail(&mut self) {
        if self.is_sound {
            // Resources.createBmp("speakerOff") 缺资源：占位尺寸
            let bm = BitmapData::new(SPEAKER_OFF_PLACEHOLDER_W, SPEAKER_OFF_PLACEHOLDER_H);
            self.thumbnail = Some(bm);
            self.thumbnail_x = 10.0;
            self.thumbnail_y = 20.0;
        } else {
            // 先放 questionMark 占位
            let mut bm = BitmapData::new(
                QUESTION_MARK_PLACEHOLDER_W,
                QUESTION_MARK_PLACEHOLDER_H,
            );
            self.thumbnail = Some(bm.clone());
            self.thumbnail_x =
                (self.frame_width as f64 - bm.width as f64) / 2.0;
            self.thumbnail_y = (self.thumbnail_height as f64 - bm.height as f64) / 2.0 + 3.0;
            let ft = Self::file_type(&self.db_obj.md5);
            if self.mycostume.is_some() {
                self.set_costume_thumbnail();
            } else if self.mysprite.is_some() {
                self.set_local_sprite_thumbnail();
            } else if self.script.is_some() {
                self.set_script_thumbnail();
            } else if ["gif", "png", "jpg", "svg"].contains(&ft.as_str()) {
                // 原版通过 Server.getThumbnail 异步加载；无网络层保持占位
                self.loaders.push(format!("thumb:{}", self.db_obj.md5));
            } else if ft == "json" {
                self.loaders.push(format!("asset:{}", self.db_obj.md5));
            }
            let _ = &mut bm;
        }
    }

    fn add_info(&mut self) {
        let text = self.info_string();
        self.info = UIPart::make_label(
            &text,
            &css::thumbnail_extra_info_format(),
            0.0,
            (self.frame_height - 14) as f64,
        );
        let tw = approx_text_width(&text, self.info.format.size as i32, self.info.format.bold)
            as f64;
        self.info.width = tw;
        self.info.x = 0.0f64.max((self.frame_width as f64 - tw) / 2.0);
    }

    fn set_label_text(&mut self, text: &str) {
        let max_w = self.frame.width - 6.0;
        let mut s = text.to_string();
        let mut tw = approx_text_width(
            &s,
            self.label.format.size as i32,
            self.label.format.bold,
        ) as f64;
        self.label.text = s.clone();
        while tw > max_w && !s.is_empty() {
            s.pop();
            self.label.text = format!("{}…", s);
            tw = approx_text_width(
                &self.label.text,
                self.label.format.size as i32,
                self.label.format.bold,
            ) as f64;
        }
        self.label_text_width = tw;
        self.label.width = tw;
    }

    fn add_label(&mut self) {
        self.label = UIPart::make_label("", &css::thumbnail_format(), 0.0, 0.0);
        let name = self.label_string();
        self.set_label_text(&name);
        self.label.x = (self.frame_width as f64 - self.label_text_width) / 2.0 - 2.0;
        self.label.y = (self.frame_height - 28) as f64;
    }

    fn add_play_button(&mut self) {
        let mut b = IconButton::new("play", PLAY_PLACEHOLDER_W, PLAY_PLACEHOLDER_H, false);
        b.x = 53.0;
        b.y = 23.0;
        self.play_button = Some(b);
    }

    /// 原版 `setText(field, text)`：注意原版循环体里写的是 `this.label.text`
    /// （即使 field 是 info 也会改 label），这里按原版行为记录到 label。
    pub fn set_text(&mut self, is_info: bool, text: &str) {
        let max_w = self.frame.width - 6.0;
        let mut s = text.to_string();
        self.label.text = s.clone();
        let mut tw = approx_text_width(
            &s,
            if is_info { self.label.format.size as i32 } else { self.label.format.size as i32 },
            self.label.format.bold,
        ) as f64;
        while tw > max_w && !s.is_empty() {
            s.pop();
            self.label.text = format!("{}…", s);
            tw = approx_text_width(
                &self.label.text,
                self.label.format.size as i32,
                self.label.format.bold,
            ) as f64;
        }
        self.label_text_width = tw;
    }

    /// 对应 `click(event)`：选中/点击媒体；素材库中切换高亮（无 Shift 先清除同组高亮，
    /// 无显示树由容器处理）。返回 true 表示有效点击。
    pub fn click(&mut self, shift_key: bool) -> bool {
        if let Some(c) = &self.mycostume {
            self.costume_clicks.push(c.costume_name.clone());
            self.select_costume_requests += 1;
        }
        if let Some(s) = &self.mysound {
            self.sound_clicks.push(s.sound_name.clone());
        }
        if self.in_library {
            if !shift_key {
                // unhighlightAll 由父容器负责；此处无同组列表
            }
            self.toggle_highlight();
        }
        true
    }

    /// 对应 `doubleClick(event)`：素材库中高亮并通知父 `MediaLibrary.addSelected()`。
    pub fn double_click(&mut self) -> bool {
        if self.in_library {
            self.highlight();
            self.add_selected_requests += 1;
            return true;
        }
        false
    }

    pub fn handle_tool(&mut self, tool: &str) {
        if tool == "copy" {
            self.duplicate_me();
        }
        if tool == "cut" {
            self.delete_me();
        }
    }

    /// 对应 `menu()`：duplicate / delete / line / export（造型/声音）。
    pub fn menu(&mut self) -> Menu {
        let mut m = Menu::with_defaults(None);
        m.add_callback_item("duplicate", "duplicate", true);
        m.add_callback_item("delete", "delete", true);
        m.add_line();
        if self.mycostume.is_some() {
            m.add_callback_item("export to local file", "exportCostume", true);
        }
        if self.mysound.is_some() {
            m.add_callback_item("export to local file", "exportSound", true);
        }
        m
    }

    pub fn duplicate_me(&mut self) {
        if self.backpack_attached {
            return;
        }
        if let Some(target) = self.target_obj.clone() {
            if let Some(c) = self.mycostume.as_ref() {
                let dup = c.duplicate();
                target.borrow_mut().costumes.push(dup);
                self.duplicate_requests += 1;
            }
            if let Some(s) = self.mysound.as_ref() {
                let dup = s.duplicate();
                target.borrow_mut().sounds.push(dup);
                self.duplicate_requests += 1;
            }
        }
    }

    pub fn delete_me(&mut self) {
        self.delete_calls += 1;
        if let Some(target) = self.target_obj.clone() {
            let mut ob = target.borrow_mut();
            if let Some(c) = self.mycostume.as_ref() {
                if let Some(idx) = ob
                    .costumes
                    .iter()
                    .position(|x| x.costume_name == c.costume_name)
                {
                    ob.costumes.remove(idx);
                }
                drop(ob);
                self.refresh_image_tab_requests += 1;
            } else if let Some(s) = self.mysound.as_ref() {
                if let Some(idx) =
                    ob.sounds.iter().position(|x| x.sound_name == s.sound_name)
                {
                    ob.sounds.remove(idx);
                }
                drop(ob);
                self.refresh_sound_tab_requests += 1;
            }
        }
        if self.backpack_attached {
            // 原版 getBackpack().deleteItem(this)
            self.delete_calls += 1;
        }
    }

    pub fn export_costume(&mut self) {
        let Some(c) = self.mycostume.as_mut() else {
            return;
        };
        c.prepare_to_save();
        let ext = if c.svg_root.is_some() { ".svg" } else { ".png" };
        let name = format!("{}{}", c.costume_name, ext);
        let data = c.base_layer_data.clone().unwrap_or_default();
        self.export_requests.push((name, data));
    }

    pub fn export_sound(&mut self) {
        let Some(s) = self.mysound.as_mut() else {
            return;
        };
        s.prepare_to_save();
        let name = format!("{}.wav", s.sound_name);
        let data = s.sound_data.clone().unwrap_or_default();
        self.export_requests.push((name, data));
    }

    /// 原版 `getBackpack()`：检查父链是否 BackpackPart；这里用 `backpack_attached`。
    pub fn get_backpack(&self) -> bool {
        self.backpack_attached
    }

    pub fn toggle_sound_play(&mut self) {
        if self.snd_player.is_some() {
            self.stop_playing_sound();
        } else {
            self.start_playing_sound();
        }
    }

    pub fn stop_playing_sound(&mut self) {
        self.snd_player = None;
        self.play_button_on = false;
        if let Some(b) = self.play_button.as_mut() {
            b.turn_off();
        }
    }

    pub fn start_playing_sound(&mut self) {
        if let Some(s) = &self.mysound {
            // ScratchSound.sndplayer()：无实际音频通道，记录播放器类型
            let is_wav = s
                .sound_data
                .as_ref()
                .map(|d| ScratchSound::is_wav(d))
                .unwrap_or(false);
            self.snd_player = Some(if is_wav { "wav" } else { "mp3" }.to_string());
        } else if let Some(data) = &self.snd_data {
            let is_wav = ScratchSound::is_wav(data);
            self.snd_player = Some(if is_wav { "wav" } else { "mp3" }.to_string());
        }
        if self.snd_player.is_some() {
            self.play_button_on = true;
            if let Some(b) = self.play_button.as_mut() {
                b.turn_on();
            }
        } else {
            self.download_and_play();
        }
    }

    fn download_and_play(&mut self) {
        // Server.getAsset(dbObj.md5, gotSoundData)
        if !self.db_obj.md5.is_empty() {
            self.download_requests
                .push(format!("sound:{}", self.db_obj.md5));
        }
    }

    /// 原版 `updateDeleteButton` 的可见性供测试/容器查询。
    pub fn delete_button_visible(&self) -> bool {
        self.delete_button
            .as_ref()
            .map(|b| b.visible)
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block::Block;
    use crate::value::Value;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn make_sound(name: &str) -> ScratchSound {
        ScratchSound::new(name, None)
    }

    #[test]
    fn frame_highlight_delete_visibility_and_label_info() {
        let obj = ScratchObj::new_sprite("Sprite1");
        // 添加第二个造型让删除按钮可显示
        {
            let mut ob = obj.borrow_mut();
            let bmp = BitmapData::new(10, 20);
            let mut c2 = ScratchCostume::new_bitmap("c2", bmp, 5.0, 10.0);
            c2.costume_name = "Costume2".to_string();
            ob.costumes.push(c2);
        }
        let mut c1 = obj.borrow().costumes[0].clone();
        c1.costume_name = "Costume1".to_string();
        let mut mi = MediaInfo::from_costume(Some(obj.clone()), c1);
        assert_eq!(mi.frame_width, 75);
        assert_eq!(mi.frame_height, 84);
        assert_eq!(mi.frame.radius, 12.0);
        assert_eq!(mi.frame.line_width, 3.0);
        assert_eq!(mi.frame.line_color, css::OVER_COLOR);
        assert!(!mi.is_sound);
        assert!(!mi.is_highlighted());
        // 原版怪癖：构造顺序 unhighlight 在 addDeleteButton 之前，删除按钮初始仍可见
        assert!(mi.delete_button_visible());
        mi.highlight();
        assert!(mi.is_highlighted());
        assert!(mi.delete_button_visible());
        assert_eq!(mi.info.text, "4x4");
        assert_eq!(mi.label.text, "Costume1");
        assert_eq!(mi.label.y, 84.0 - 28.0);
        assert_eq!(mi.thumbnail.as_ref().unwrap().width, 68);
        assert_eq!(mi.thumbnail.as_ref().unwrap().height, 51);
        mi.unhighlight();
        assert!(!mi.delete_button_visible());

        // 只有 1 个造型时即使高亮也隐藏删除按钮
        obj.borrow_mut().costumes.truncate(1);
        mi.highlight();
        assert!(!mi.delete_button_visible());
        mi.toggle_highlight();
        assert!(!mi.is_highlighted());
        mi.toggle_highlight();
        assert!(mi.is_highlighted());
    }

    #[test]
    fn sound_time_format_menu_play_and_library() {
        let s = make_sound("recording1");
        let mi = MediaInfo::from_sound(None, s);
        assert!(mi.is_sound);
        assert!(mi.thumbnail.is_some());
        assert_eq!(mi.label.text, "recording1");
        assert_eq!(MediaInfo::format_time(1500.0), "00:01.5");
        assert_eq!(MediaInfo::format_time(61500.0), "01:01.5");
        assert_eq!(MediaInfo::format_time(0.0), "00:00.0");

        // 库中的声音卡片：100x105 尺寸 + 播放按钮
        let db = MediaDbObj {
            name: "Meow".to_string(),
            obj_type: "sound".to_string(),
            md5: "abc.wav".to_string(),
            seconds: Some(2.5),
            ..Default::default()
        };
        let mut lib = MediaInfo::from_db(db, true);
        assert!(lib.is_sound);
        assert_eq!((lib.frame_width, lib.frame_height), (75, 84));
        assert_eq!(lib.info.text, "00:02.5");
        assert!(lib.play_button.is_some());
        assert!(lib.delete_button.is_none());
        // 无 sndData 时走 downloadAndPlay 记录请求，不直接开始播放
        lib.toggle_sound_play();
        assert!(lib.snd_player.is_none());
        assert_eq!(lib.download_requests.len(), 1);
        assert_eq!(lib.download_requests[0], "sound:abc.wav");
        // 注入 WAV 数据后可直接播放
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&[0u8; 4]);
        wav.extend_from_slice(b"WAVE");
        lib.snd_data = Some(wav);
        lib.toggle_sound_play();
        assert_eq!(lib.snd_player.as_deref(), Some("wav"));
        assert!(lib.play_button_on);
        lib.toggle_sound_play();
        assert!(lib.snd_player.is_none());
        assert!(!lib.play_button_on);
        // 素材库项点击切换高亮并返回 None 抓取
        assert!(lib.obj_to_grab(false).is_none());
        assert!(lib.is_highlighted());
        // 双击触发 addSelected 请求
        assert!(lib.double_click());
        assert_eq!(lib.add_selected_requests, 1);
        let m = lib.menu();
        assert!(m.all_items.len() >= 3);
    }

    #[test]
    fn library_image_frame_size_grab_duplicate_delete_export() {
        let obj = ScratchObj::new_stage();
        let mut c = obj.borrow().costumes[0].clone();
        c.costume_name = "backdrop1".to_string();
        c.base_layer_data = Some(vec![1, 2, 3]);
        let mut mi = MediaInfo::from_costume(Some(obj.clone()), c);
        mi.export_costume();
        assert_eq!(mi.export_requests.len(), 1);
        assert!(mi.export_requests[0].0.starts_with("backdrop1."));
        assert_eq!(mi.export_requests[0].1, vec![1, 2, 3]);

        let before = obj.borrow().costumes.len();
        mi.duplicate_me();
        assert_eq!(obj.borrow().costumes.len(), before + 1);
        let grab = mi.obj_to_grab(false);
        assert!(matches!(grab, Some(MediaGrab::Media(_))));
        let grabbed = match grab {
            Some(MediaGrab::Media(m)) => m,
            _ => panic!(),
        };
        assert!(grabbed.delete_button.is_none());
        assert!(grabbed.thumbnail.is_some());
        mi.delete_me();
        assert_eq!(obj.borrow().costumes.len(), before);
        assert_eq!(mi.refresh_image_tab_requests, 1);

        // 脚本抓取返回 duplicate
        let mut b = Block::new("say %s", " ", 0x4A6CD4, "say:");
        b.set_arg_value(0, Value::from("hi"));
        b.set_base_size(70, 22);
        let br = Rc::new(RefCell::new(b));
        let mut sm = MediaInfo::from_script(None, br);
        assert_eq!(sm.info.text, "Script");
        assert_eq!(sm.label.text, "");
        match sm.obj_to_grab(false) {
            Some(MediaGrab::Block(dup)) => {
                assert_eq!(dup.borrow().op, "say:");
                assert!(!Rc::ptr_eq(&dup, &sm.script.clone().unwrap()));
            }
            _ => panic!(),
        }
    }
}
