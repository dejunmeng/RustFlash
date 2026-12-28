//! `Scratch.as`（1725 行）的 Rust 移植：Scratch 2.0 顶层应用装配。
//!
//! 原版 `Scratch` 继承 `flash.display.Sprite`，负责：
//! - 创建并持有 `ScratchRuntime` / `Interpreter`、各 UI 部件
//!   （TopBarPart、StagePart、LibraryPart、TabsPart、ScriptsPart、
//!   ImagesPart、SoundsPart、BackpackPart）；
//! - 顶层编辑模式/嵌入模式/演示模式切换、布局主控 `fixLayout`；
//! - 项目安装（空项目 / 新建项目 / 本地文件 / JS 传入数据）；
//! - 保存状态与自动保存、登录/项目元数据刷新、JS/ExternalInterface 桥。
//!
//! ## 移植要点与简化
//!
//! - **无 Flash 显示树**：`addChild`/`removeChild` 用 `*_showing` 布尔字段建模；
//!   顶栏/舞台/脚本/图像/声音/背包各部件仍是数据模型，绘制命令记录在部件内。
//! - **无 `ExternalInterface`**：所有 `js*` 调用与 `browserTrace` 都记录到
//!   [`ScratchApp::js_calls`] / [`ScratchApp::browser_traces`] 供宿主（wasm
//!   JS 桥）消费；`setupExternalInterface` 记录原版注册的回调名列表。
//! - **无 `Server`/`ProjectIO` 异步上传下载**：保存/加载/UID 查询/资源抓取
//!   改为记录请求（`upload_project_requests`、`fetch_*_requests`、`server_requests`），
//!   并由 `complete_save`、`complete_fetch_*`、`got_uid_map` 等回调方法注入结果。
//! - **无 `Flash Date` 挂钟**：`clearSaveNeeded` 的 `HH:MM:SS` 由宿主维护的
//!   `clock_ms_of_day` 生成；`saveStartTime`/`lastAutoSaveTime`/`frameRateReadout`
//!   都使用宿主推进的模拟时钟 `now_ms`。
//! - **无 `Transition`/`GestureHandler`**：`flashSprite` 只记录边框闪烁请求，
//!   `step` 中不推进过渡动画；手势事件由宿主直接调用本结构方法。
//! - **`startNewProject` 的异步保存**由 [`SaveDone`] + `complete_save` 模拟。
//! - **保留原版怪癖**：
//!   - `setPresentationMode` 只在 `wasEditing == false` 时调用 `jsSetPresentationMode`；
//!   - `setTab` 在非编辑模式下先隐藏三个面板再直接返回（不刷新 TabsPart）；
//!   - `newButtonPressed` 未登录时调用 `startNewProject("", "")` 后才 `setProjectName("Untitled")`；
//!   - `saveStatusClicked` 在未登录/非所有者时分别走 remix 或 jsLogin("save")；
//!   - `getProjectFromJS` 调用 `prepareToSave` 后序列化舞台对象而非完整项目 ZIP
//!     （真实项目导出请使用 [`ScratchApp::save_to_file`]）。

use crate::blocks::BlockIO;
use crate::css;
use crate::flash::BitmapData;
use crate::interpreter::Interpreter;
use crate::json::Json;
use crate::project_io::{LoadedProject, ProjectIO};
use crate::scratch::{ObjRef, ScratchCostume, ScratchObj, ScratchSound};
use crate::translation::Translator;
use crate::ui::load_progress::LoadProgress;
use crate::ui::media::MediaInfo;
use crate::ui::parts::*;
use crate::uiwidgets::{
    BlockColorEditor, CursorTool, DialogBox, DialogWidget, Menu,
};
use crate::utils::{base64, bitmap_codec};
use crate::webcamui::WebCamPane;
use std::rc::Rc;

/// 一次 JS/ExternalInterface 调用记录（`name` + 字符串化参数）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsCall {
    pub name: String,
    pub args: Vec<String>,
}

/// `saveProject(param1:Function)` 的完成回调语义。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveDone {
    None,
    /// `shareButtonPressed`：分享成功后公开项目、刷新界面并退出编辑模式。
    Share,
    /// `returnToProjectPage`：保存完成后退出编辑模式。
    ReturnToProjectPage,
    /// `myStuffPressed`：保存完成后跳转 `"mystuff"`。
    MyStuff,
    /// `setNewProjectFromJS`：保存完成后延迟 1000ms 跳转到新项目 ID。
    RedirectAfterSave(String),
}

/// Scratch 2.0 顶层应用。
pub struct ScratchApp {
    pub version_string: String,
    /// 原版 `runtime.interp`；本 crate 把 `ScratchRuntime` 方法合并进 `Interpreter`。
    pub interp: Interpreter,
    pub stage_pane: ObjRef,
    pub edit_mode: bool,
    pub embed_mode: bool,
    pub player_only_mode: bool,
    pub stage_is_contracted: bool,
    pub user_name: String,
    pub user_uid: i32,
    pub project_id: String,
    pub project_owner: String,
    pub project_is_private: bool,
    pub autostart: bool,
    /// 原版 `viewedObject`（安装项目后恒为舞台或某角色）。
    pub viewed_object: Option<ObjRef>,
    pub last_sprite_tab: String,
    pub last_stage_tab: String,
    pub was_edited: bool,
    pub was_editing: bool,
    pub remix_requested: bool,
    pub save_needed: bool,
    pub last_auto_save_time: i32,
    pub auto_save_interval: i32,
    pub now_ms: i32,
    /// 挂钟当日毫秒数（`clearSaveNeeded` 的本地时间来源）。
    pub clock_ms_of_day: i64,
    pub stage_width: i32,
    pub stage_height: i32,

    // ---- 部件（对应 addParts 创建顺序）----
    pub top_bar_part: TopBarPart,
    pub stage_part: StagePart,
    pub library_part: LibraryPart,
    pub tabs_part: TabsPart,
    pub scripts_part: ScriptsPart,
    pub images_part: ImagesPart,
    pub sounds_part: SoundsPart,
    pub backpack_part: BackpackPart,

    // ---- 显示列表可见性近似 ----
    pub player_bg_showing: bool,
    pub player_bg_visible: bool,
    pub player_bg_rect: Option<(f64, f64, f64, f64)>,
    pub top_bar_showing: bool,
    pub stage_showing: bool,
    pub library_showing: bool,
    pub tabs_showing: bool,
    pub scripts_showing: bool,
    pub images_showing: bool,
    pub sounds_showing: bool,
    pub backpack_showing: bool,

    // ---- 弹窗/浮动对象 ----
    pub lp: Option<LoadProgress>,
    pub lp_x: i32,
    pub lp_y: i32,
    pub camera_dialog: Option<WebCamPane>,
    pub camera_callback: Option<String>,
    pub camera_dialog_x: f64,
    pub camera_dialog_y: f64,
    pub media_library: Option<crate::ui::media::MediaLibrary>,
    pub frame_rate_readout: Option<crate::ui::parts::ui_part::UIPartLabel>,
    pub frame_rate_readout_x: i32,
    pub frame_rate_readout_y: i32,
    pub first_frame_time: i32,
    pub frame_count: i32,
    pub last_menu: Option<Menu>,
    pub last_login_menu: Option<Menu>,
    pub last_more_menu: Option<Menu>,
    pub last_language_menu: Option<Menu>,
    pub last_dialog: Option<DialogBox>,
    pub block_color_editor: Option<BlockColorEditor>,
    pub show_sensor_blocks: bool,
    pub show_we_do_blocks: bool,

    // ---- 副作用/桥接记录 ----
    pub browser_traces: Vec<String>,
    pub js_calls: Vec<JsCall>,
    pub external_interface_available: bool,
    pub external_interface_callbacks: Vec<String>,
    pub server_requests: Vec<(String, Vec<String>)>,
    pub persistence_connect_requests: Vec<String>,
    pub persistence_remix_requests: Vec<String>,
    pub save_in_progress: bool,
    pub save_start_time: i32,
    pub save_done_action: Option<SaveDone>,
    pub upload_project_requests: Vec<(String, String)>,
    pub thumbnail_requests: Vec<(String, f64, f64)>,
    pub redirect_requests: Vec<(String, i32)>,
    pub fetch_project_requests: Vec<(String, String)>,
    pub fetch_costume_requests: Vec<(String, String)>,
    pub fetch_sound_requests: Vec<(String, String)>,
    pub fetch_sprite_requests: Vec<(String, String)>,
    pub add_url_asset_requests: Vec<(String, i32, i32)>,
    pub local_file_browse_requests: u32,
    pub last_export: Option<(String, Vec<u8>)>,
    pub apply_filters_calls: u32,
    pub flash_sprite_requests: Vec<(f64, f64, f64, f64)>,
    pub loaded_project_count: u32,
    pub redraw_count: u32,
    pub flushed_library_calls: usize,
}

impl Default for ScratchApp {
    fn default() -> Self {
        Self::new()
    }
}

impl ScratchApp {
    /// 以默认 Flash 舞台尺寸 480×360 构造应用。
    pub fn new() -> Self {
        Self::with_stage_size(480, 360)
    }

    /// 以指定舞台尺寸构造（对应 Flash `stage.stageWidth/stageHeight`）。
    pub fn with_stage_size(width: i32, height: i32) -> Self {
        let interp = Interpreter::new();
        let stage = interp.stage.clone();
        let app_id = Some("Scratch");
        let top_bar_part = TopBarPart::new(app_id);
        let stage_part = StagePart::new(app_id);
        let library_part = LibraryPart::new(app_id);
        let tabs_part = TabsPart::new(app_id);
        let scripts_part = ScriptsPart::new(app_id);
        let images_part = ImagesPart::new(app_id);
        let sounds_part = SoundsPart::new(app_id);
        let backpack_part = BackpackPart::new(app_id);

        let mut app = Self {
            version_string: "v169".to_string(),
            interp,
            stage_pane: stage,
            edit_mode: false,
            embed_mode: false,
            player_only_mode: false,
            stage_is_contracted: false,
            user_name: String::new(),
            user_uid: 0,
            project_id: String::new(),
            project_owner: String::new(),
            project_is_private: false,
            autostart: false,
            viewed_object: None,
            last_sprite_tab: "scripts".to_string(),
            last_stage_tab: "images".to_string(),
            was_edited: false,
            was_editing: false,
            remix_requested: false,
            save_needed: false,
            last_auto_save_time: 0,
            auto_save_interval: 10000,
            now_ms: 0,
            clock_ms_of_day: 0,
            stage_width: width,
            stage_height: height,
            top_bar_part,
            stage_part,
            library_part,
            tabs_part,
            scripts_part,
            images_part,
            sounds_part,
            backpack_part,
            player_bg_showing: false,
            player_bg_visible: false,
            player_bg_rect: None,
            // addParts 初始全部加入显示列表；setEditMode(false) 会隐藏非舞台部件。
            top_bar_showing: true,
            stage_showing: true,
            library_showing: true,
            tabs_showing: true,
            scripts_showing: true,
            images_showing: true,
            sounds_showing: true,
            backpack_showing: true,
            lp: None,
            lp_x: 0,
            lp_y: 0,
            camera_dialog: None,
            camera_callback: None,
            camera_dialog_x: 0.0,
            camera_dialog_y: 0.0,
            media_library: None,
            frame_rate_readout: None,
            frame_rate_readout_x: 0,
            frame_rate_readout_y: 0,
            first_frame_time: 0,
            frame_count: 0,
            last_menu: None,
            last_login_menu: None,
            last_more_menu: None,
            last_language_menu: None,
            last_dialog: None,
            block_color_editor: None,
            show_sensor_blocks: false,
            show_we_do_blocks: false,
            browser_traces: Vec::new(),
            js_calls: Vec::new(),
            external_interface_available: false,
            external_interface_callbacks: Vec::new(),
            server_requests: Vec::new(),
            persistence_connect_requests: Vec::new(),
            persistence_remix_requests: Vec::new(),
            save_in_progress: false,
            save_start_time: 0,
            save_done_action: None,
            upload_project_requests: Vec::new(),
            thumbnail_requests: Vec::new(),
            redirect_requests: Vec::new(),
            fetch_project_requests: Vec::new(),
            fetch_costume_requests: Vec::new(),
            fetch_sound_requests: Vec::new(),
            fetch_sprite_requests: Vec::new(),
            add_url_asset_requests: Vec::new(),
            local_file_browse_requests: 0,
            last_export: None,
            apply_filters_calls: 0,
            flash_sprite_requests: Vec::new(),
            loaded_project_count: 0,
            redraw_count: 0,
            flushed_library_calls: 0,
        };

        CursorTool::reset();
        app.add_parts();
        app.set_edit_mode(false);
        app.player_only_mode = false;
        app.embed_mode = app.stage_width < 480;
        app.sync_stage_fields();
        app.sync_backpack_user();
        app.backpack_part.load_backpack();
        app.install_empty_project();
        app.fix_layout();
        app.setup_external_interface();
        app.js_capture_right_click();
        let version = app.version_string.clone();
        app.browser_trace(&version);
        app.handle_startup_parameters();
        app
    }

    // ---------- 基础访问 ----------

    /// 对应 `viewedObj()`；安装项目后总有值。
    pub fn viewed_obj(&self) -> Option<ObjRef> {
        self.viewed_object.clone()
    }

    /// 对应 `stageObj()`。
    pub fn stage_obj(&self) -> ObjRef {
        self.stage_pane.clone()
    }

    /// 对应 `stagePart.projectName()`。
    pub fn project_name(&self) -> String {
        self.stage_part.project_name()
    }

    /// 对应 `isLoggedIn()`。
    pub fn is_logged_in(&self) -> bool {
        !self.user_name.is_empty()
    }

    /// 对应 `ScratchObj.isStage` 判断（无 viewedObject 时为 false）。
    pub fn viewed_is_stage(&self) -> bool {
        self.viewed_object
            .as_ref()
            .map(|o| o.borrow().is_stage)
            .unwrap_or(false)
    }

    fn non_clone_sprites(&self) -> Vec<ObjRef> {
        self.interp
            .obj_list
            .iter()
            .filter(|o| !o.borrow().is_clone)
            .cloned()
            .collect()
    }

    fn all_objects(&self) -> Vec<ObjRef> {
        let mut v = self.non_clone_sprites();
        v.push(self.stage_pane.clone());
        v
    }

    // ---------- 部件装配与同步 ----------

    /// 对应 `addParts()`：创建各部件（构造时已创建，此处只同步显示列表状态）。
    fn add_parts(&mut self) {
        self.top_bar_showing = true;
        self.stage_showing = true;
        self.library_showing = true;
        self.tabs_showing = true;
        self.scripts_showing = true;
        self.images_showing = true;
        self.sounds_showing = true;
        self.backpack_showing = true;
    }

    fn sync_stage_fields(&mut self) {
        let sp = &mut self.stage_part;
        sp.stage_is_contracted = self.stage_is_contracted;
        sp.embed_mode = self.embed_mode;
        sp.edit_mode = self.edit_mode;
        sp.player_only_mode = self.player_only_mode;
        sp.turbo_mode = self.interp.turbo_mode;
        sp.thread_count = self.interp.thread_count();
        sp.project_owner = self.project_owner.clone();
        sp.user_name = self.user_name.clone();
        sp.project_id = self.project_id.clone();
        sp.project_is_private = self.project_is_private;
    }

    fn sync_stage_runtime_fields(&mut self) {
        self.stage_part.turbo_mode = self.interp.turbo_mode;
        self.stage_part.thread_count = self.interp.thread_count();
    }

    fn sync_top_bar_fields(&mut self) {
        let logged = self.is_logged_in();
        let tb = &mut self.top_bar_part;
        tb.is_logged_in = logged;
        tb.user_name = self.user_name.clone();
        tb.project_id = self.project_id.clone();
        tb.project_owner = self.project_owner.clone();
        tb.project_is_private = self.project_is_private;
    }

    fn sync_library_fields(&mut self) {
        let viewed = self.viewed_object.clone();
        let sprites = self.non_clone_sprites();
        let lib = &mut self.library_part;
        lib.viewed_obj = viewed;
        lib.stage_obj = Some(self.stage_pane.clone());
        lib.sprite_objs = sprites;
        lib.stage_is_contracted = self.stage_is_contracted;
        lib.now_ms = self.now_ms as u32;
    }

    fn sync_viewed_media_parts(&mut self) {
        let viewed = self.viewed_object.clone();
        self.images_part.set_viewed_obj(viewed.clone());
        self.sounds_part.set_viewed_obj(viewed.clone());
        self.sounds_part.current_index = 0;
        let is_stage = self.viewed_is_stage();
        self.tabs_part.viewed_is_stage = is_stage;
        self.library_part.stage_is_contracted = self.stage_is_contracted;
        self.library_part.viewed_obj = viewed;
        self.library_part.sprite_objs = self.non_clone_sprites();
        self.library_part.stage_obj = Some(self.stage_pane.clone());
    }

    fn sync_backpack_user(&mut self) {
        self.backpack_part.user_name = self.user_name.clone();
    }

    fn sync_scripts_pane_view(&mut self, obj: &ObjRef) {
        // 原版 ScriptsPane.viewScriptsFor(obj) 会先保存当前对象的脚本。
        self.scripts_part.scripts_pane.view_scripts_for(obj);
    }

    // ---------- 顶层方法（按 Scratch.as 顺序）----------

    /// 对应 `setProjectName`：去掉 `.sb` / `.sb2` 后缀后交给 StagePart。
    pub fn set_project_name(&mut self, mut name: String) {
        if name.ends_with(".sb") {
            name.truncate(name.len() - 3);
        }
        if name.ends_with(".sb2") {
            name.truncate(name.len() - 4);
        }
        self.stage_part.set_project_name(&name);
    }

    /// 对应 `setSaveStatus(text, alert=false)`。
    pub fn set_save_status(&mut self, text: &str, alert: bool) {
        self.top_bar_part.set_save_status(text, alert);
    }

    /// 对应 `setPresentationMode(fullscreen)`。
    pub fn set_presentation_mode(&mut self, param1: bool) {
        if param1 {
            self.was_editing = self.edit_mode;
            if self.was_editing {
                self.set_edit_mode(false);
            }
        } else if self.was_editing {
            self.set_edit_mode(true);
        }
        if !self.was_editing {
            self.js_set_presentation_mode(param1);
        }
        // 原版遍历 stagePane.allObjects() 调用 applyFilters()；本 crate 无滤镜
        // 渲染层，只记录调用次数，滤镜设置仍保存在 ScratchObj.filters。
        let objects = self.all_objects();
        for _ in objects {
            self.apply_filters_calls += 1;
        }
    }

    /// 对应私有 `setSmallStageMode(contracted)`。
    pub fn set_small_stage_mode(&mut self, param1: bool) {
        self.stage_is_contracted = param1;
        self.sync_stage_fields();
        self.stage_part.refresh();
        self.fix_layout();
        self.library_part.stage_is_contracted = param1;
        self.library_part.refresh();
        self.tabs_part.refresh();
        // stagePane.applyFilters() 近似记录
        self.apply_filters_calls += 1;
    }

    /// 对应 `projectLoaded()`。
    pub fn project_loaded(&mut self) {
        self.remove_load_progress_box();
        self.persistence_connect_requests.push(self.project_id.clone());
        if self.autostart {
            self.interp.start_green_flags();
        }
        self.refresh_user_and_project();
        self.save_needed = false;
        self.set_save_status("", false);
    }

    /// 对应 `step(event:Event)`：推进模拟时钟、运行线程、刷新各部件并自动保存。
    pub fn step(&mut self, delta_ms: f64) {
        self.now_ms = self.now_ms.wrapping_add(delta_ms as i32);
        self.interp.advance_time_ms(delta_ms);
        self.interp.step_runtime();
        self.sync_stage_runtime_fields();
        self.stage_part.step();
        self.library_part.now_ms = self.now_ms as u32;
        self.library_part.step();
        self.images_part.step();
        self.auto_save();
    }

    /// 对应 `updateSpriteLibrary(param1=false)`。
    pub fn update_sprite_library(&mut self, _param1: bool) {
        self.sync_library_fields();
        self.library_part.refresh();
    }

    /// 对应 `threadStarted()`。
    pub fn thread_started(&mut self) {
        self.stage_part.thread_started();
    }

    /// 对应 `selectSprite(obj)`。
    pub fn select_sprite(&mut self, obj: ObjRef) {
        self.viewed_object = Some(obj.clone());
        self.sync_library_fields();
        self.library_part.refresh();
        self.sync_viewed_media_parts();
        self.tabs_part.refresh();
        let tab = if obj.borrow().is_stage {
            self.last_stage_tab.clone()
        } else {
            self.last_sprite_tab.clone()
        };
        self.set_tab(&tab);
        if self.images_showing {
            self.images_part.set_viewed_obj(Some(obj.clone()));
            self.images_part.refresh(false);
        }
        if self.sounds_showing {
            self.sounds_part.set_viewed_obj(Some(obj.clone()));
            self.sounds_part.current_index = 0;
            self.sounds_part.refresh();
        }
        if self.scripts_showing {
            self.scripts_part.update_palette();
            self.sync_scripts_pane_view(&obj);
        }
    }

    /// 对应 `setTab(tab)`（`tab` 可为空串表示关闭所有标签页）。
    pub fn set_tab(&mut self, mut tab: &str) {
        self.scripts_showing = false;
        self.images_showing = false;
        self.sounds_showing = false;
        if !self.edit_mode {
            return;
        }
        if tab == "images" {
            self.images_part.viewed_obj = self.viewed_object.clone();
            self.images_part.refresh(false);
            self.images_showing = true;
        } else if tab == "sounds" {
            self.sounds_part.viewed_obj = self.viewed_object.clone();
            self.sounds_part.refresh();
            self.sounds_showing = true;
        } else if !tab.is_empty() {
            tab = "scripts";
            self.scripts_part.update_palette();
            if let Some(obj) = self.viewed_object.clone() {
                self.sync_scripts_pane_view(&obj);
            }
            self.scripts_showing = true;
        }
        self.tabs_showing = true;
        self.tabs_part.select_tab(tab);
        if self.viewed_is_stage() {
            self.last_stage_tab = tab.to_string();
        } else {
            self.last_sprite_tab = tab.to_string();
        }
    }

    /// 对应 `installStage(stage)`。
    pub fn install_stage(&mut self, stage: ObjRef) {
        // StagePart.installStage 在原版内部把 app.stagePane 设为传入舞台；
        // 本 crate 的 StagePart 是纯数据部件，这里在顶层同步。
        self.stage_pane = stage.clone();
        self.interp.stage = stage.clone();
        self.sync_stage_fields();
        let show_play = !(self.autostart || self.edit_mode);
        self.stage_part.install_stage(stage.clone(), show_play);
        self.last_sprite_tab = "scripts".to_string();
        self.last_stage_tab = "images".to_string();
        self.select_sprite(stage);
        self.sync_library_fields();
        self.library_part.refresh();
        self.scripts_part.reset_category();
        self.was_edited = false;
    }

    /// 对应 `setEditMode(edit)`。
    pub fn set_edit_mode(&mut self, edit: bool) {
        // 原版 Menu.removeMenusFrom(stage)
        Menu::remove_menus_from();
        self.edit_mode = edit;
        self.sync_stage_fields();
        self.js_set_flash_drag_drop(edit);
        if edit {
            self.player_bg_showing = false;
            self.top_bar_showing = true;
            self.library_showing = true;
            self.tabs_showing = true;
            self.backpack_showing = true;
            if self.viewed_object.is_some() {
                let tab = if self.viewed_is_stage() {
                    self.last_stage_tab.clone()
                } else {
                    self.last_sprite_tab.clone()
                };
                self.set_tab(&tab);
            }
            self.stage_part.hide_play_button();
        } else {
            // 原版 addChildAt(playerBG, 0); playerBG.visible = false;
            self.player_bg_showing = true;
            self.player_bg_visible = false;
            self.top_bar_showing = false;
            self.library_showing = false;
            self.tabs_showing = false;
            self.backpack_showing = false;
            self.set_tab("");
        }
        self.sync_stage_fields();
        self.stage_part.refresh();
        self.fix_layout();
    }

    fn hide_scripts_parts(&mut self) {
        self.scripts_showing = false;
        self.images_showing = false;
        self.sounds_showing = false;
    }

    #[allow(dead_code)]
    fn hide_all_tabs(&mut self) {
        self.hide_scripts_parts();
    }

    /// 对应 `fixLayout(event:Event)`：主界面各部件绝对布局。
    pub fn fix_layout(&mut self) {
        // 同步顶层状态到 StagePart/LibraryPart（原版直接读取 app 字段）。
        self.sync_stage_fields();
        self.library_part.stage_is_contracted = self.stage_is_contracted;
        self.library_part.stage_obj = Some(self.stage_pane.clone());
        let loc2 = self.stage_width as f64;
        let loc3 = self.stage_height as f64 - 1.0;
        if self.is_logged_in() {
            self.backpack_part.open_amount = self
                .backpack_part
                .open_amount
                .max(self.backpack_part.closed_height);
        } else {
            self.backpack_part.open_amount = 0;
        }

        self.top_bar_part.x = 0.0;
        self.top_bar_part.y = 0.0;
        self.top_bar_part
            .set_width_height(loc2 as i32, 28);

        let loc4 = 2.0f64;
        let loc5 = self.stage_part.compute_top_bar_height() as f64 + 1.0;
        if self.edit_mode {
            if self.stage_is_contracted {
                self.stage_part
                    .set_width_height(240 + loc4 as i32, 180 + loc5 as i32, 0.5);
            } else {
                self.stage_part
                    .set_width_height(480 + loc4 as i32, 360 + loc5 as i32, 1.0);
            }
            self.stage_part.x = 5.0;
            self.stage_part.y = self.top_bar_part.bottom() + 5.0;
        } else {
            self.draw_bg();
            let loc11 = if loc2 > 550.0 { 16.0 } else { 0.0 };
            let loc12 = ((loc2 - loc4 - loc11) / 480.0)
                .min((loc3 - loc5 - loc11) / 360.0)
                .max(0.01);
            let loc13 = (loc12 * 480.0 / 4.0).floor() * 4.0;
            let loc12 = loc13 / 480.0;
            let loc14 = loc12 * 480.0 + loc4;
            let loc15 = loc12 * 360.0 + loc5;
            self.stage_part
                .set_width_height(loc14 as i32, loc15 as i32, loc12);
            self.stage_part.x = ((loc2 - loc14) / 2.0) as i32 as f64;
            self.stage_part.y = ((loc3 - loc15) / 2.0) as i32 as f64;
            return;
        }

        let stage_x = self.stage_part.x;
        let stage_bottom = self.stage_part.bottom();
        let stage_right = self.stage_part.right();
        let stage_w = self.stage_part.w;
        self.library_part.x = stage_x;
        self.library_part.y = stage_bottom + 18.0;
        self.library_part
            .set_width_height(stage_w as i32, (loc3 - self.library_part.y) as i32);

        self.tabs_part.x = stage_right + 5.0;
        self.tabs_part.y = self.top_bar_part.bottom() + 5.0;
        self.tabs_part.fix_layout();

        let loc6 = self.backpack_part.closed_height as f64;
        let loc7 = self.tabs_part.x;
        let loc8 = self.tabs_part.y + 27.0;
        let loc9 = loc2 - loc7 - 6.0 - loc6;
        let open_amount = self.backpack_part.open_amount as f64;
        let loc10 = loc3 - loc8 - open_amount - 5.0;

        self.scripts_part.x = loc7;
        self.scripts_part.y = loc8;
        self.sounds_part.x = loc7;
        self.sounds_part.y = loc8;
        self.images_part.x = loc7;
        self.images_part.y = loc8;
        self.images_part
            .set_width_height(loc9 as i32, loc10 as i32);
        self.sounds_part
            .set_width_height(loc9 as i32, loc10 as i32);
        self.scripts_part.set_width_height(loc9, loc10);

        self.backpack_part.x = loc7;
        self.backpack_part.y = loc3 - open_amount - 1.0;
        self.backpack_part
            .set_width_height(loc9 as i32, self.backpack_part.full_height);

        if let Some(ml) = self.media_library.as_mut() {
            ml.set_width_height(loc2 as i32, loc3 as i32);
        }
    }

    /// 对应私有 `drawBG()`：记录全屏黑色背景矩形。
    fn draw_bg(&mut self) {
        self.player_bg_rect = Some((
            0.0,
            0.0,
            self.stage_width as f64,
            self.stage_height as f64,
        ));
        self.redraw_count += 1;
    }

    /// 对应 `showLoginMenu()`。
    pub fn show_login_menu(&mut self) {
        let mut m = Menu::new(None, css::TOP_BAR_COLOR, 28.0);
        m.add_callback_item("Profile", "profile", true);
        m.add_callback_item("My Stuff", "mystuff", true);
        m.add_callback_item("Account settings", "settings", true);
        m.add_line();
        m.add_callback_item("Sign out", "logout", true);
        m.show_on_stage(
            self.stage_width as f64,
            self.stage_height as f64,
            0.0,
            0.0,
            0.0,
            self.top_bar_part.bottom() - 1.0,
        );
        self.last_menu = Some(m.clone());
        self.last_login_menu = Some(m);
    }

    /// 对应 `moreButtonPressed(button)`（`shift` 为 `button.lastEvent.shiftKey`）。
    pub fn more_button_pressed(&mut self, shift: bool) {
        let mut m = Menu::new(None, css::TOP_BAR_COLOR, 28.0);
        if self.is_logged_in() && self.user_name == self.project_owner {
            m.add_callback_item("Make a copy", "jsCopyProject", true);
        }
        m.add_callback_item("Open from local file", "installProjectFromLocalFile", true);
        m.add_callback_item("Export to local file", "saveToFile", true);
        m.add_line();
        let compact = if self.stage_is_contracted { " off" } else { " on" };
        m.add_callback_item(
            &format!("Turn compact stage{}", compact),
            "toggleCompactStage",
            true,
        );
        m.add_line();
        let sensor_label = if self.show_sensor_blocks { "Hide" } else { "Show" };
        m.add_callback_item(
            &format!("{} Sensor Board Blocks", sensor_label),
            "toggleSensorBlocks",
            true,
        );
        let wedo_label = if self.show_we_do_blocks { "Hide" } else { "Show" };
        m.add_callback_item(
            &format!("{} LEGO WeDo Blocks", wedo_label),
            "toggleWeDoBlocks",
            true,
        );
        m.add_line();
        let turbo = if self.interp.turbo_mode { " off" } else { " on" };
        m.add_callback_item(
            &format!("Turn turbo mode{}", turbo),
            "toggleTurboMode",
            true,
        );
        if shift {
            m.add_line();
            m.add_line();
            m.add_callback_item("Edit Block Colors", "editBlockColors", true);
        }
        let x = self.top_bar_part.more_button.x;
        m.show_on_stage(
            self.stage_width as f64,
            self.stage_height as f64,
            0.0,
            0.0,
            x,
            self.top_bar_part.bottom() - 1.0,
        );
        self.last_menu = Some(m.clone());
        self.last_more_menu = Some(m);
    }

    /// 对应私有 `showAboutDialog()`。
    pub fn show_about_dialog(&mut self) {
        let title = format!("Scratch 2.0 Preview of {}", self.version_string);
        let mut d = DialogBox::notify(
            &title,
            "\n\nCopyright © 2012 MIT Media Laboratory\nAll rights reserved.\n\nPlease do not distribute!",
            None,
        );
        d.show_on_stage(
            self.stage_width as f64,
            self.stage_height as f64,
            0.0,
            0.0,
            true,
        );
        self.last_dialog = Some(d);
    }

    /// 对应私有 `saveToFile()`：保存脚本后把项目编码为 `.sb2` ZIP。
    pub fn save_to_file(&mut self) {
        self.scripts_part.scripts_pane.save_scripts(false);
        let default_name = if !self.project_name().is_empty() {
            format!("{}.sb2", self.project_name())
        } else {
            "project.sb2".to_string()
        };
        let data = ProjectIO::new().encode_project(&mut self.interp);
        self.set_project_name(default_name.clone());
        self.last_export = Some((default_name, data));
    }

    /// 对应 `toggleCompactStage()`。
    pub fn toggle_compact_stage(&mut self) {
        self.set_small_stage_mode(!self.stage_is_contracted);
    }

    /// 对应 `toggleSensorBlocks()`。
    pub fn toggle_sensor_blocks(&mut self) {
        self.show_sensor_blocks = !self.show_sensor_blocks;
        self.update_palette(true);
    }

    /// 对应 `toggleWeDoBlocks()`。
    pub fn toggle_we_do_blocks(&mut self) {
        self.show_we_do_blocks = !self.show_we_do_blocks;
        self.update_palette(true);
    }

    /// 对应 `toggleTurboMode()`。
    pub fn toggle_turbo_mode(&mut self) {
        self.interp.turbo_mode = !self.interp.turbo_mode;
        self.sync_stage_fields();
        self.stage_part.refresh();
    }

    /// 对应 `editBlockColors()`。
    pub fn edit_block_colors(&mut self) {
        let mut d = DialogBox::new(None);
        d.add_title("Edit Block Colors");
        d.add_widget(DialogWidget::new("BlockColorEditor", 300.0, 200.0));
        d.add_button("Close", Some("cancel"));
        d.show_on_stage(
            self.stage_width as f64,
            self.stage_height as f64,
            0.0,
            0.0,
            true,
        );
        self.block_color_editor = Some(BlockColorEditor::new());
        self.last_dialog = Some(d);
    }

    /// 对应 `newButtonPressed(param1)`。
    pub fn new_button_pressed(&mut self, _button: Option<&str>) {
        if self.is_logged_in() {
            self.js_create_project();
        } else {
            self.start_new_project("", "");
            self.set_project_name("Untitled".to_string());
        }
    }

    /// 对应 `remixButtonPressed(param1)`。
    pub fn remix_button_pressed(&mut self, _button: Option<&str>) {
        if !self.is_logged_in() {
            self.browser_trace("remixing when not logged in; calling jsLogin(\"remix\")");
            self.js_login("remix");
            return;
        }
        self.js_remix_project();
    }

    /// 对应 `setLanguagePressed(param1)`。
    pub fn set_language_pressed(&mut self, _button: Option<&str>) {
        let mut m = Menu::new(Some("setLanguage"), css::TOP_BAR_COLOR, 28.0);
        m.add_item("العربية", Some("ar"), true);
        m.add_item("简体中文", Some("zh_CN"), true);
        m.add_item("English", Some("en"), true);
        m.add_item("English - Large Print", Some("en-large"), true);
        m.add_item("Deutsch", Some("de"), true);
        m.show_on_stage(
            self.stage_width as f64,
            self.stage_height as f64,
            0.0,
            0.0,
            self.top_bar_part.language_button.x,
            self.top_bar_part.bottom() - 1.0,
        );
        self.last_menu = Some(m.clone());
        self.last_language_menu = Some(m);
    }

    /// 应用语言菜单选择（对应菜单回调 `Translator.setLanguage`）。
    pub fn set_language_selected(&mut self, lang: &str) -> bool {
        let ok = Translator::set_language(lang);
        if ok {
            self.scripts_part.update_palette();
        }
        ok
    }

    /// 对应 `shareButtonPressed(param1)`。
    pub fn share_button_pressed(&mut self, _button: Option<&str>) {
        self.save_project_with_done(Some(SaveDone::Share));
    }

    /// 对应 `returnToProjectPage(param1)`。
    pub fn return_to_project_page(&mut self, _button: Option<&str>) {
        if self.should_save() && self.edit_mode {
            self.save_project_with_done(Some(SaveDone::ReturnToProjectPage));
        } else {
            self.js_set_edit_mode(false);
        }
    }

    /// 对应 `saveButtonPressed(param1)`。
    pub fn save_button_pressed(&mut self, _button: Option<&str>) {
        if !self.is_logged_in() || self.project_id.is_empty() {
            self.browser_trace("not logged in; calling jsLogin(\"save\")");
            self.js_login("save");
            return;
        }
        if self.project_owner != self.user_name {
            self.browser_trace("Project not owned by logged in user; use \"Remix\"");
        } else {
            self.save_project_with_done(None);
        }
    }

    /// 对应 `myStuffPressed(param1)`。
    pub fn my_stuff_pressed(&mut self, _button: Option<&str>) {
        if self.should_save() {
            self.save_project_with_done(Some(SaveDone::MyStuff));
        } else {
            self.js_redirect_to("mystuff");
        }
    }

    /// 对应 `isLoggedIn` 之后的 `loginPressed(param1)`。
    pub fn login_pressed(&mut self, _button: Option<&str>) {
        if self.is_logged_in() {
            self.show_login_menu();
        } else {
            self.js_login("save");
        }
    }

    /// 对应 `updateUID()`：先置 0，已登录且有 projectID 时请求服务器 UID 映射。
    pub fn update_uid(&mut self) {
        self.user_uid = 0;
        if self.is_logged_in() && !self.project_id.is_empty() {
            self.server_requests.push((
                "getUidMap".to_string(),
                vec![self.project_id.clone()],
            ));
        }
    }

    /// 服务器 `gotMap(param1:String)` 回调。
    pub fn got_uid_map(&mut self, json_text: &str) {
        let parsed = match Json::parse(json_text) {
            Ok(j) => j,
            Err(_) => return,
        };
        let key = crate::utils::md5::hash_string(&format!("{}{}", self.project_id, self.user_name));
        match parsed.get(&key) {
            None | Some(Json::Null) => {
                self.server_requests.push((
                    "setUidMap".to_string(),
                    vec![
                        self.user_name.clone(),
                        self.project_id.clone(),
                    ],
                ));
            }
            Some(v) => {
                if let Some(n) = v.as_f64() {
                    self.user_uid = n as i32;
                } else if let Some(s) = v.as_str() {
                    self.user_uid = s.parse::<i32>().unwrap_or(0);
                }
            }
        }
    }

    /// 服务器 `gotUID(param1:String)` 回调。
    pub fn got_uid(&mut self, response: &str) {
        if response.is_empty() {
            return;
        }
        if let Ok(j) = Json::parse(response) {
            if let Some(n) = j.as_f64() {
                self.user_uid = n as i32;
            } else if let Some(s) = j.as_str() {
                self.user_uid = s.parse::<i32>().unwrap_or(0);
            }
        }
    }

    /// 对应 `startNewProject(owner, id)`。
    pub fn start_new_project(&mut self, owner: &str, id: &str) {
        self.install_new_project();
        self.project_owner = owner.to_string();
        self.project_id = id.to_string();
        self.project_is_private = true;
    }

    /// 对应私有 `saveProject(param1=null)`：记录上传请求并保存完成回调语义。
    fn save_project_with_done(&mut self, when_done: Option<SaveDone>) {
        self.browser_trace(&format!(
            "saving project id: {} owner: {} title: {}",
            self.project_id,
            self.user_name,
            self.project_name()
        ));
        self.save_start_time = self.now_ms;
        let title = self.project_name();
        self.upload_project_requests
            .push((self.project_id.clone(), title));
        self.thumbnail_requests
            .push((self.project_id.clone(), 144.0, 108.0));
        self.save_in_progress = true;
        self.save_done_action = when_done;
    }

    /// 对应私有 `saveProject(param1=null)`（无完成回调）。
    pub fn save_project(&mut self) {
        self.save_project_with_done(None);
    }

    /// 宿主注入上传成功结果：对应 `uploadSucceeded` 闭包。
    pub fn complete_save(&mut self) {
        if !self.save_in_progress {
            return;
        }
        self.save_in_progress = false;
        let elapsed = self.now_ms.wrapping_sub(self.save_start_time);
        self.browser_trace(&format!(" saved! ({} msecs)", elapsed));
        if self.project_owner != self.user_name {
            self.project_owner = self.user_name.clone();
            self.refresh_user_and_project();
        }
        if self.remix_requested {
            self.persistence_remix_requests.push(self.project_id.clone());
        }
        self.clear_save_needed();
        if let Some(done) = self.save_done_action.take() {
            match done {
                SaveDone::None => {}
                SaveDone::Share => {
                    self.js_share_project();
                    self.project_is_private = false;
                    self.sync_stage_fields();
                    self.stage_part.refresh();
                    self.sync_top_bar_fields();
                    self.top_bar_part.refresh();
                    self.js_set_edit_mode(false);
                }
                SaveDone::ReturnToProjectPage => {
                    self.js_set_edit_mode(false);
                }
                SaveDone::MyStuff => {
                    self.js_redirect_to("mystuff");
                }
                SaveDone::RedirectAfterSave(id) => {
                    self.browser_trace(&format!("redirecting to: {}", id));
                    self.redirect_requests.push((id, 1000));
                }
            }
        }
    }

    /// 对应 `setSaveNeeded()`。
    pub fn set_save_needed(&mut self) {
        self.save_needed = true;
        if self.can_save() {
            self.set_save_status("Save needed", false);
        } else if self.is_logged_in() && self.project_owner != self.user_name {
            self.set_save_status("Want to save? Click remix.", true);
        } else if !self.is_logged_in() {
            self.set_save_status("Log in to save", true);
        } else if self.project_id.is_empty() {
            self.set_save_status("Not saved: no project ID", true);
        }
    }

    /// 对应 `clearSaveNeeded()`：状态 `"Saved at HH:MM:SS"`（时间来自 `clock_ms_of_day`）。
    pub fn clear_save_needed(&mut self) {
        let two = |n: i64| -> String {
            if n < 10 {
                format!("0{}", n)
            } else {
                format!("{}", n)
            }
        };
        self.save_needed = false;
        self.was_edited = true;
        let ms = self.clock_ms_of_day.rem_euclid(86_400_000);
        let total_secs = ms / 1000;
        let h = total_secs / 3600;
        let m = (total_secs / 60) % 60;
        let s = total_secs % 60;
        let time = format!("{}:{}:{}", two(h), two(m), two(s));
        self.set_save_status(&format!("Saved at {}", time), false);
    }

    /// 对应 `saveStatusClicked(param1)`。
    pub fn save_status_clicked(&mut self, _param: Option<&str>) {
        if !self.save_needed {
            return;
        }
        if !self.project_owner.is_empty() && self.project_owner != self.user_name {
            self.remix_button_pressed(None);
        } else if !self.is_logged_in() {
            self.js_login("save");
        } else if self.should_save() {
            self.save_project();
        }
    }

    /// 对应私有 `autoSave()`。
    fn auto_save(&mut self) {
        if !self.edit_mode || !self.interp.threads.is_empty() {
            return;
        }
        if self.now_ms.wrapping_sub(self.last_auto_save_time) < self.auto_save_interval {
            return;
        }
        self.last_auto_save_time = self.now_ms;
        if self.should_save() {
            self.save_project();
        }
    }

    /// 对应私有 `shouldSave()`。
    pub fn should_save(&self) -> bool {
        self.can_save() && self.save_needed
    }

    /// 对应私有 `canSave()`。
    pub fn can_save(&self) -> bool {
        self.is_logged_in()
            && self.project_owner == self.user_name
            && !self.project_id.is_empty()
    }

    /// 对应 `dropMediaInfo(item)`：从背包拖入媒体/脚本。
    pub fn drop_media_info(&mut self, item: &MediaInfo) {
        if !item.from_backpack {
            return;
        }
        let db_type = item.db_obj.obj_type.clone();
        if db_type == "image" || db_type == "sound" {
            let mut md5_and_ext = item.db_obj.md5.clone();
            if !md5_and_ext.contains('.') {
                if let Some(ext) = item.db_obj.extension.as_ref() {
                    md5_and_ext = format!("{}.{}", md5_and_ext, ext);
                }
            }
            if db_type == "image" {
                self.fetch_and_add_costume(&md5_and_ext, &item.db_obj.name);
            }
            if db_type == "sound" {
                self.fetch_and_add_sound(&md5_and_ext, &item.db_obj.name);
            }
        }
        if let Some(c) = item.mycostume.clone() {
            self.add_costume(c.duplicate());
            return;
        }
        if let Some(s) = item.mysprite.clone() {
            self.add_sprite_costumes(&s);
            return;
        }
        if db_type == "sprite" {
            self.fetch_sprite_requests
                .push((item.db_obj.md5.clone(), item.db_obj.name.clone()));
            return;
        }
        if db_type == "script" {
            let json = if let Some(s) = item.db_obj.script.clone() {
                if !s.is_empty() {
                    Some(s)
                } else {
                    None
                }
            } else {
                None
            };
            let json = match json {
                Some(s) => Some(s),
                None => {
                    if item.db_obj.md5.is_empty() {
                        None
                    } else {
                        Some(item.db_obj.md5.clone())
                    }
                }
            };
            let Some(json) = json else {
                return;
            };
            let script = match BlockIO::string_to_stack(&json) {
                Ok(Some(b)) => b,
                _ => return,
            };
            if self.scripts_showing {
                // 近似 hitTestPoint + globalToLocal：原版以 scriptsPane 全局坐标判断。
                let gx0 = self.scripts_part.x + self.scripts_part.scripts_frame.x
                    + self.scripts_part.scripts_pane.contents.x;
                let gy0 = self.scripts_part.y + self.scripts_part.scripts_frame.y
                    + self.scripts_part.scripts_pane.contents.y;
                let vw = self.scripts_part.scripts_frame.visible_w();
                let vh = self.scripts_part.scripts_frame.visible_h();
                let lx = item.x - gx0;
                let ly = item.y - gy0;
                if lx < 0.0 || ly < 0.0 || lx > vw || ly > vh {
                    return;
                }
                script.borrow_mut().x = lx;
                script.borrow_mut().y = ly;
            } else {
                script.borrow_mut().x = 5.0;
                script.borrow_mut().y = 5.0;
            }
            self.scripts_part.scripts_pane.stacks.push(script);
            self.scripts_part.scripts_pane.update_size();
            self.scripts_part.scripts_pane.save_scripts(true);
            self.set_tab("scripts");
        }
    }

    /// 对应 `fetchAndAddCostume(md5AndExt, name)`：无网络层，记录抓取请求。
    pub fn fetch_and_add_costume(&mut self, md5_and_ext: &str, name: &str) {
        self.fetch_costume_requests
            .push((md5_and_ext.to_string(), name.to_string()));
    }

    /// 宿主拉取造型资源后注入：等价于 `ProjectIO.fetchImage` 回调 `addCostume`。
    pub fn complete_fetch_costume(&mut self, costume: ScratchCostume) {
        self.add_costume(costume);
    }

    /// 对应 `addCostume(costume)`。
    pub fn add_costume(&mut self, mut costume: ScratchCostume) {
        let Some(obj) = self.viewed_object.clone() else {
            return;
        };
        costume.costume_name = obj.borrow().unused_costume_name(&costume.costume_name);
        let name = costume.costume_name.clone();
        {
            let mut ob = obj.borrow_mut();
            ob.costumes.push(costume);
            ob.show_costume_named(&name);
        }
        self.set_save_needed();
        self.set_tab("images");
    }

    /// 对应 `fetchAndAddSound(md5AndExt, name)`：无网络层，记录抓取请求。
    pub fn fetch_and_add_sound(&mut self, md5_and_ext: &str, name: &str) {
        self.fetch_sound_requests
            .push((md5_and_ext.to_string(), name.to_string()));
    }

    /// 宿主拉取声音资源后注入：等价于 `ProjectIO.fetchSound` 回调 `addSound`。
    pub fn complete_fetch_sound(&mut self, sound: ScratchSound) {
        self.add_sound(sound);
    }

    /// 对应 `addSound(sound)`。
    pub fn add_sound(&mut self, mut sound: ScratchSound) {
        let Some(obj) = self.viewed_object.clone() else {
            return;
        };
        sound.sound_name = obj.borrow().unused_sound_name(&sound.sound_name);
        let name = sound.sound_name.clone();
        obj.borrow_mut().sounds.push(sound.clone());
        self.set_save_needed();
        self.sounds_part.set_viewed_obj(Some(obj.clone()));
        self.sounds_part.select_sound(&sound);
        let _ = name;
        self.set_tab("sounds");
    }

    /// 对应 `addNewSprite(sprite, selectImages=false, atMouse=false)`。
    pub fn add_new_sprite(
        &mut self,
        sprite: ObjRef,
        select_images: bool,
        at_mouse: bool,
    ) {
        let base_name = sprite.borrow().obj_name.clone();
        let name = self.unused_sprite_name(&base_name);
        sprite.borrow_mut().obj_name = name;
        if at_mouse {
            let x = self.stage_part.scratch_mouse_x as f64;
            let y = self.stage_part.scratch_mouse_y as f64;
            if let Some(sd) = sprite.borrow_mut().sprite.as_mut() {
                sd.set_scratch_xy(x, y);
            }
        } else {
            let rx = self.interp.next_random();
            let ry = self.interp.next_random();
            let x = (200.0 * rx - 100.0) as i32 as f64;
            let y = (100.0 * ry - 50.0) as i32 as f64;
            if let Some(sd) = sprite.borrow_mut().sprite.as_mut() {
                sd.set_scratch_xy(x, y);
            }
        }
        self.interp.obj_list.push(sprite.clone());
        self.select_sprite(sprite);
        self.set_tab(if select_images { "images" } else { "scripts" });
        self.set_save_needed();
        self.update_sprite_library(false);
    }

    fn unused_sprite_name(&self, candidate: &str) -> String {
        let names: Vec<String> = self
            .non_clone_sprites()
            .iter()
            .map(|o| o.borrow().obj_name.to_lowercase())
            .collect();
        let lower = candidate.to_lowercase();
        if !names.contains(&lower) {
            return candidate.to_string();
        }
        // ScratchStage.unusedSpriteName: withoutTrailingDigits(lower)，重名时返回小写名
        let mut base = lower.as_str();
        while let Some(last) = base.chars().last() {
            if last.is_ascii_digit() {
                base = &base[..base.len() - last.len_utf8()];
            } else {
                break;
            }
        }
        let mut i = 2;
        loop {
            let candidate_i = format!("{}{}", base, i);
            if !names.contains(&candidate_i) {
                return candidate_i;
            }
            i += 1;
        }
    }

    /// 对应 `flashSprite(sprite)`：记录目标包围盒边框（过渡动画省略）。
    pub fn flash_sprite(&mut self, sprite: &ObjRef) {
        let bounds = sprite.borrow().sprite_bounds();
        self.flash_sprite_requests.push((
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
        ));
    }

    /// 对应 `addLoadProgressBox()`。
    pub fn add_load_progress_box(&mut self) {
        self.remove_load_progress_box();
        let lp = self.lp.get_or_insert_with(LoadProgress::new);
        let scale = self.stage_part.scale_x;
        lp.x = (self.stage_part.stage_x + (480.0 - lp.width) / 2.0) as i32 as f64;
        lp.y = (self.stage_part.stage_y + (360.0 - lp.height) / 2.0) as i32 as f64;
        self.lp_x = lp.x as i32;
        self.lp_y = lp.y as i32;
        // StagePart.stage_x/stage_y 已含 top bar；缩放由调用方读取 stage_part.scale_x。
        let _ = scale;
    }

    /// 对应 `removeLoadProgressBox()`。
    pub fn remove_load_progress_box(&mut self) {
        self.lp = None;
    }

    /// 对应 `addFrameRateReadout(x, y, color=0)`。
    pub fn add_frame_rate_readout(&mut self, param1: i32, param2: i32, color: i32) {
        let fmt = css::TextFormatSpec::new(css::FONT, 12.0, color, false);
        let label = crate::ui::parts::ui_part::UIPart::make_label(
            "",
            &fmt,
            param1 as f64,
            param2 as f64,
        );
        self.frame_rate_readout = Some(label);
        self.frame_rate_readout_x = param1;
        self.frame_rate_readout_y = param2;
        self.first_frame_time = self.now_ms;
        self.frame_count = 0;
    }

    /// 对应私有 `updateFrameRate(event)`。
    pub fn update_frame_rate(&mut self) {
        self.frame_count += 1;
        if self.frame_rate_readout.is_none() {
            return;
        }
        let loc2 = self.now_ms;
        let loc3 = loc2.wrapping_sub(self.first_frame_time);
        if loc3 > 500 {
            let fps = as3_round(1000.0 * self.frame_count as f64 / loc3 as f64) as i32;
            let msecs = as3_round(loc3 as f64 / self.frame_count as f64) as i32;
            let text = format!("{} fps ({} msecs)", fps, msecs);
            if let Some(label) = self.frame_rate_readout.as_mut() {
                label.text = text;
                let w = crate::watchers::approx_text_width(&label.text, 12, false) as f64;
                label.width = w;
            }
            self.first_frame_time = loc2;
            self.frame_count = 0;
        }
    }

    /// 对应 `openCameraDialog(saveFunc)`；`callback` 记录保存后动作
    /// （`"sprite"` 新建角色 / `"costume"` 添加造型）。
    pub fn open_camera_dialog(&mut self, callback: Option<&str>) {
        self.close_camera_dialog();
        let mut d = WebCamPane::new(Some("savePhoto".to_string()));
        d.fix_layout();
        self.camera_dialog_x = (self.stage_width as f64 - d.width()) / 2.0;
        self.camera_dialog_y = (self.stage_height as f64 - d.height()) / 2.0;
        self.camera_callback = callback.map(|s| s.to_string());
        self.camera_dialog = Some(d);
    }

    /// 由 LibraryPart 相机按钮触发：`app.openCameraDialog(savePhoto)`。
    pub fn open_camera_dialog_for_sprite(&mut self) {
        self.library_part.sprite_from_camera();
        self.open_camera_dialog(Some("sprite"));
    }

    /// 由 ImagesPart 相机按钮触发：`app.openCameraDialog(savePhotoAsCostume)`。
    pub fn open_camera_dialog_for_costume(&mut self) {
        self.images_part.costume_from_camera();
        self.open_camera_dialog(Some("costume"));
    }

    /// 完成相机拍照并分派回调（等价于 WebCamPane Save 后的闭包调用）。
    pub fn complete_camera_photo(&mut self, photo: BitmapData) {
        match self.camera_callback.as_deref() {
            Some("sprite") => {
                let before = self.library_part.add_new_sprite_calls.len();
                self.library_part.save_photo_from_camera(photo.clone());
                if self.library_part.add_new_sprite_calls.len() > before {
                    if let Some(spr) = self.library_part.last_added_sprite.clone() {
                        self.add_new_sprite(spr, false, false);
                    }
                }
            }
            Some("costume") => {
                self.images_part.save_photo_as_costume(photo);
                self.set_save_needed();
                self.set_tab("images");
            }
            _ => {}
        }
        self.close_camera_dialog();
    }

    /// 对应 `closeCameraDialog()`。
    pub fn close_camera_dialog(&mut self) {
        if let Some(d) = self.camera_dialog.as_mut() {
            d.close_dialog();
        }
        self.camera_dialog = None;
        self.camera_callback = None;
    }

    /// 对应 `browserTrace(param1)`。
    pub fn browser_trace(&mut self, msg: &str) {
        self.browser_traces.push(msg.to_string());
        self.interp.trace_log.push(msg.to_string());
        if self.external_interface_available {
            self.js_calls.push(JsCall {
                name: "console.log".to_string(),
                args: vec![msg.to_string()],
            });
        }
    }

    fn record_js(&mut self, name: &str, args: Vec<String>) {
        self.js_calls.push(JsCall {
            name: name.to_string(),
            args,
        });
    }

    fn js_capture_right_click(&mut self) {
        if self.external_interface_available {
            self.record_js("JScaptureRightClick", vec!["true".to_string()]);
        }
    }

    fn js_create_project(&mut self) {
        self.browser_trace("SWF called JScreateProject()");
        if self.external_interface_available {
            self.record_js("JScreateProject", Vec::new());
        }
    }

    fn js_copy_project(&mut self) {
        self.browser_trace("SWF called JScopyProject()");
        if self.external_interface_available {
            self.record_js("JScopyProject", Vec::new());
        }
    }

    fn js_editor_ready(&mut self) {
        if self.external_interface_available {
            self.record_js("JSeditorReady", Vec::new());
        }
    }

    /// 对应 `jsEditTitle()`。
    pub fn js_edit_title(&mut self) {
        self.browser_trace(&format!(
            "SWF called jsEditTitle({})",
            self.project_name()
        ));
        if self.external_interface_available {
            self.record_js("JSeditTitle", vec![self.project_name()]);
        }
    }

    fn js_set_edit_mode(&mut self, edit: bool) {
        if self.external_interface_available {
            self.record_js("JSsetEditMode", vec![edit.to_string()]);
        }
    }

    #[allow(dead_code)]
    fn js_is_unique_title(&mut self, title: &str) {
        if self.external_interface_available {
            self.record_js("JSisUniqueTitle", vec![title.to_string()]);
        }
    }

    /// 对应 `jsOpenMediaLibrary(param1)`。
    pub fn js_open_media_library(&mut self, param: &str) {
        if self.external_interface_available {
            self.record_js("JSopenMediaLibrary", vec![param.to_string()]);
        }
    }

    fn js_login(&mut self, param: &str) {
        self.browser_trace(&format!("SWF called JSlogin({})", param));
        if self.external_interface_available {
            self.record_js("JSlogin", vec![param.to_string()]);
        }
    }

    fn js_share_project(&mut self) {
        self.browser_trace("SWF called JSshareProject()");
        if self.external_interface_available {
            self.record_js("JSshareProject", Vec::new());
        }
    }

    /// 对应 `jsRedirectTo(param1)`。
    pub fn js_redirect_to(&mut self, param: &str) {
        self.browser_trace(&format!("SWF called JSredirectTo({})", param));
        if self.external_interface_available {
            self.record_js("JSredirectTo", vec![param.to_string()]);
        }
    }

    fn js_remix_project(&mut self) {
        self.browser_trace("SWF called JSremixProject()");
        self.remix_requested = true;
        if self.external_interface_available {
            self.record_js("JSremixProject", Vec::new());
        }
    }

    fn js_set_flash_drag_drop(&mut self, enabled: bool) {
        if self.external_interface_available {
            self.record_js("JSsetFlashDragDrop", vec![enabled.to_string()]);
        }
    }

    /// 对应 `jsSetPresentationMode(param1)`。
    pub fn js_set_presentation_mode(&mut self, param: bool) {
        self.browser_trace(&format!(
            "SWF called JSsetPresentationMode({})",
            param
        ));
        if self.external_interface_available {
            self.record_js("JSsetPresentationMode", vec![param.to_string()]);
        }
    }

    /// 对应 `jsShowTip(param1)`。
    pub fn js_show_tip(&mut self, param: &str) {
        self.browser_trace(&format!("show tip: {}", param));
        if self.external_interface_available {
            self.record_js("tip_bar_api.open", vec![param.to_string()]);
        }
    }

    /// 对应 `setupExternalInterface()`：记录注册的 JS 回调名。
    pub fn setup_external_interface(&mut self) {
        self.external_interface_callbacks.clear();
        if self.player_only_mode {
            self.external_interface_callbacks.push("ASloadProject".to_string());
            self.external_interface_callbacks.push("ASversion".to_string());
        } else {
            for name in [
                "ASdropFile",
                "ASdropURL",
                "ASgetProject",
                "ASimportDialog",
                "ASimportMedia",
                "ASisEditMode",
                "ASisEmpty",
                "ASisUnchanged",
                "ASloadProject",
                "ASrightMouseDown",
                "ASshouldSave",
                "ASsetEditMode",
                "ASsetLoginUser",
                "ASsetNewProject",
                "ASsetShared",
                "ASsetTitle",
                "ASversion",
                "ASwasEdited",
            ] {
                self.external_interface_callbacks.push(name.to_string());
            }
        }
    }

    /// 对应 `handleStartupParameters()`（无 `loaderInfo` 参数时调用 `jsEditorReady`）。
    pub fn handle_startup_parameters(&mut self) {
        self.js_editor_ready();
    }

    /// 携带启动参数时的等价入口：`project` 非空走 `fetchOldProjectURL`。
    pub fn handle_startup_parameters_with(
        &mut self,
        project_url: Option<&str>,
        autostart_param: Option<&str>,
    ) {
        if let Some(url) = project_url {
            self.autostart = true;
            if let Some(a) = autostart_param {
                self.autostart = a.eq_ignore_ascii_case("true");
            }
            self.browser_trace(&format!("loading project: {}", url));
            self.fetch_project_requests
                .push((url.to_string(), "old".to_string()));
        } else {
            self.js_editor_ready();
        }
    }

    /// 对应私有 `addFileFromJS(fileName, contents, x, y)`。
    pub fn add_file_from_js(&mut self, file_name: &str, contents: &str, _x: i32, _y: i32) {
        let encoded = match contents.find(',') {
            Some(i) => &contents[i + 1..],
            None => contents,
        };
        let data = match base64::decode(encoded) {
            Some(d) if !d.is_empty() => d,
            _ => return,
        };
        let mut asset_name = file_name.to_string();
        if let Some(dot) = asset_name.rfind('.') {
            if dot == asset_name.len().saturating_sub(4) {
                asset_name.truncate(dot);
            }
        }
        if ScratchSound::is_wav(&data) {
            let sound = ScratchSound::new(&asset_name, Some(data.clone()));
            if let Some(obj) = self.viewed_object.clone() {
                obj.borrow_mut().sounds.push(sound);
                self.set_tab("sounds");
            }
        } else if bitmap_codec::is_svg_data(&data) {
            let c = ScratchCostume::new_svg(&asset_name, &data, 99999.0, 99999.0);
            self.add_costume(c);
        } else {
            // 原版经 flash.display.Loader 异步解码位图；这里同步使用本地解码器近似。
            match bitmap_codec::decode_image(&data) {
                Ok(bitmap_codec::DecodedImage::Bitmap(bmp)) => {
                    let scaled = bitmap_codec::scale_for_scratch(&bmp);
                    let c = ScratchCostume::new_bitmap(&asset_name, scaled, 99999.0, 99999.0);
                    self.add_costume(c);
                }
                Ok(bitmap_codec::DecodedImage::Svg(_)) => {
                    let c = ScratchCostume::new_svg(&asset_name, &data, 99999.0, 99999.0);
                    self.add_costume(c);
                }
                Err(_) => return,
            }
        }
        self.set_save_needed();
    }

    /// 对应私有 `addURLFromJS(url, x, y)`：记录 `Server.saveImageAssetFromURL` 请求。
    pub fn add_url_from_js(&mut self, url: &str, x: i32, y: i32) {
        if !url.starts_with("http://") {
            return;
        }
        self.add_url_asset_requests
            .push((url.to_string(), x, y));
    }

    /// `Server.saveImageAssetFromURL` 回调：根据 URL 扩展名分流抓取造型/声音。
    pub fn complete_add_url_asset(&mut self, url: &str, saved_url: Option<&str>) {
        let Some(saved) = saved_url else {
            return;
        };
        if saved.is_empty() {
            return;
        }
        let mut base = url.to_string();
        let mut ext = String::new();
        if let Some(dot) = url.rfind('.') {
            ext = url[dot..].to_lowercase();
            base = url[..dot].to_string();
        }
        if let Some(slash) = base.rfind('/') {
            base = base[slash + 1..].to_string();
        }
        if ext == ".wav" || ext == ".mp3" {
            self.fetch_and_add_sound(saved, &base);
        } else {
            self.fetch_and_add_costume(saved, &base);
        }
    }

    /// 对应私有 `getProjectFromJS()`：先 `prepareToSave` 全部造型/声音，再序列化。
    pub fn get_project_from_js(&mut self) -> String {
        for obj in self.all_objects() {
            let mut ob = obj.borrow_mut();
            for c in ob.costumes.iter_mut() {
                c.prepare_to_save();
            }
            for s in ob.sounds.iter_mut() {
                s.prepare_to_save();
            }
        }
        self.stage_pane.borrow().write_json().stringify()
    }

    /// 对应私有 `importDialogFromJS()`。
    pub fn import_dialog_from_js(&mut self) {
        if let Some(ml) = self.media_library.as_mut() {
            ml.import_from_disk();
        }
    }

    /// 对应私有 `importMediaFromJS(param1:Array)`。
    pub fn import_media_from_js(&mut self, entries: &[(String, String)]) {
        if let Some(ml) = self.media_library.as_mut() {
            ml.import_media_list(entries);
        }
    }

    /// 对应私有 `isEditModeFromJS()`。
    pub fn is_edit_mode_from_js(&self) -> bool {
        self.edit_mode
    }

    /// 对应私有 `isEmptyFromJS()`。
    pub fn is_empty_from_js(&self) -> bool {
        self.stage_is_empty()
    }

    /// 对应 `ScratchStage.isEmpty()`。
    pub fn stage_is_empty(&self) -> bool {
        if self.non_clone_sprites().len() > 1 {
            return false;
        }
        let defaults = [
            "510da64cf172d53750dffd23fbf73563.png",
            "b82f959ab7fa28a70b06c8162b7fef83.svg",
            "df0e59dcdea889efae55eb77902edc1c.svg",
            "83a9787d4cb6f3b7632b4ddfebf74367.wav",
        ];
        let default_names = [
            "scene1",
            "costume1",
            "ScratchCat1",
            "ScratchCat2",
            "pop",
            "pop.wav",
        ];
        for obj in self.all_objects() {
            let mut ob = obj.borrow_mut();
            if !ob.variables.is_empty()
                || !ob.lists.is_empty()
                || !ob.scripts.is_empty()
            {
                return false;
            }
            for c in ob.costumes.iter_mut() {
                c.prepare_to_save();
                let md5_ok = c
                    .base_layer_md5
                    .as_ref()
                    .map(|m| defaults.contains(&m.as_str()))
                    .unwrap_or(false);
                let name_ok = default_names.contains(&c.costume_name.as_str());
                if !md5_ok && !name_ok {
                    return false;
                }
            }
            for s in ob.sounds.iter_mut() {
                s.prepare_to_save();
                let md5_ok = s
                    .md5
                    .as_ref()
                    .map(|m| defaults.contains(&m.as_str()))
                    .unwrap_or(false);
                let name_ok = default_names.contains(&s.sound_name.as_str());
                if !md5_ok && !name_ok {
                    return false;
                }
            }
        }
        true
    }

    /// 对应私有 `isUnchangedFromJS()`。
    pub fn is_unchanged_from_js(&self) -> bool {
        !self.save_needed
    }

    /// 对应私有 `loadProjectFromJS(owner, id, title, isPrivate, autostart=true)`。
    pub fn load_project_from_js(
        &mut self,
        owner: &str,
        id: &str,
        title: &str,
        is_private: bool,
        autostart: bool,
    ) {
        self.browser_trace(&format!(
            "SWF load project id: {} owner: {} title: {} isPrivate: {} autostart: {}",
            id, owner, title, is_private, autostart
        ));
        let owner = owner.to_string();
        let id = id.to_string();
        let title = title.to_string();
        self.stop_all();
        self.save_needed = false;
        self.project_id = id.clone();
        self.project_owner = owner.clone();
        self.project_is_private = is_private;
        self.autostart = autostart;
        self.set_project_name(title);
        if id.is_empty() {
            self.start_new_project(&owner, &id);
        } else {
            self.fetch_project_requests.push((owner, id));
        }
    }

    /// 宿主注入服务器项目数据：等价于 `ProjectIO.fetchProject` 回调安装。
    pub fn complete_fetch_project(&mut self, data: &[u8]) -> bool {
        self.install_project_from_data(data)
    }

    /// 对应私有 `setLoginUserFromJS(user, param2="")`。
    pub fn set_login_user_from_js(&mut self, user: &str, param2: &str) {
        self.user_name = user.to_string();
        self.update_uid();
        self.sync_backpack_user();
        self.backpack_part.load_backpack();
        self.refresh_user_and_project();
        if self.is_logged_in() {
            if param2 == "save" {
                if self.project_id.is_empty() {
                    self.js_copy_project();
                } else if self.user_name == self.project_owner {
                    self.save_project();
                }
                if self.save_needed {
                    self.set_save_needed();
                }
            }
            if param2 == "remix" {
                self.js_remix_project();
            }
        }
    }

    /// 对应私有 `setNewProjectFromJS(newProjectID, newTitle)`。
    pub fn set_new_project_from_js(&mut self, new_project_id: &str, new_title: &str) {
        self.project_id = new_project_id.to_string();
        self.project_owner = self.user_name.clone();
        self.project_is_private = true;
        self.set_project_name(new_title.to_string());
        self.save_project_with_done(Some(SaveDone::RedirectAfterSave(
            new_project_id.to_string(),
        )));
    }

    /// 对应私有 `setSharedFromJS(shared)`。
    pub fn set_shared_from_js(&mut self, shared: bool) {
        self.project_is_private = !shared;
        self.refresh_user_and_project();
    }

    /// 对应私有 `refreshUserAndProject()`。
    pub fn refresh_user_and_project(&mut self) {
        self.sync_top_bar_fields();
        self.top_bar_part.refresh();
        self.sync_stage_fields();
        self.stage_part.refresh();
        self.browser_trace(&format!(
            "SWF user: {} owner: {} id: {} isPrivate: {}",
            self.user_name, self.project_owner, self.project_id, self.project_is_private
        ));
    }

    // ---------- 项目安装 ----------

    fn install_loaded_project(&mut self, loaded: LoadedProject) {
        self.interp.install_loaded_project(loaded);
        self.stage_pane = self.interp.stage.clone();
        // 原版 installProject 在替换舞台前清空 scriptsPane 视图。
        self.scripts_part.scripts_pane.clear_view();

        // 显示当前造型 & 同步精灵方向
        let stage = self.stage_pane.clone();
        {
            let mut st = stage.borrow_mut();
            let idx = st.current_costume_index;
            st.show_costume(idx);
        }
        for spr in self.interp.sprites() {
            let mut ob = spr.borrow_mut();
            let idx = ob.current_costume_index;
            ob.show_costume(idx);
            let dir = ob
                .sprite
                .as_ref()
                .map(|s| s.direction)
                .unwrap_or(90.0);
            if let Some(sd) = ob.sprite.as_mut() {
                sd.set_direction(dir);
            }
        }

        self.install_stage(stage);
        self.update_sprite_library(true);
        let mut sprites = self.interp.sprites();
        sprites.sort_by_key(|o| {
            o.borrow()
                .sprite
                .as_ref()
                .map(|s| s.index_in_library)
                .unwrap_or(0)
        });
        if let Some(first) = sprites.first() {
            self.select_sprite(first.clone());
        } else {
            self.select_sprite(self.stage_pane.clone());
        }
        self.loaded_project_count += 1;
        self.project_loaded();
    }

    /// 对应 `runtime.installEmptyProject()`。
    pub fn install_empty_project(&mut self) {
        let stage = ScratchObj::new_stage();
        self.install_loaded_project(LoadedProject {
            stage,
            sprites: Vec::new(),
            watchers: Vec::new(),
        });
    }

    /// 对应 `runtime.installNewProject()`。
    pub fn install_new_project(&mut self) {
        let stage = ScratchObj::new_stage();
        let sprite = ScratchObj::new_sprite("Sprite1");
        sprite.borrow_mut().set_cat_costumes();
        self.install_loaded_project(LoadedProject {
            stage,
            sprites: vec![sprite],
            watchers: Vec::new(),
        });
    }

    /// 对应 `runtime.installProjectFromData(data)`。
    pub fn install_project_from_data(&mut self, data: &[u8]) -> bool {
        self.stop_all();
        match ProjectIO::new().decode_project_from_data(data) {
            Some(loaded) => {
                self.install_loaded_project(loaded);
                true
            }
            None => {
                self.install_empty_project();
                false
            }
        }
    }

    /// 对应 `runtime.installProjectFromLocalFile()`：无 FileReference，记录浏览请求。
    pub fn install_project_from_local_file(&mut self) {
        self.stop_all();
        self.local_file_browse_requests += 1;
    }

    /// 宿主选择本地文件路径后加载（原版 fileSelected + fileLoadHandler 的近似）。
    pub fn load_project_from_local_file(
        &mut self,
        file_name: &str,
        data: &[u8],
    ) -> bool {
        self.set_project_name(file_name.to_string());
        self.install_project_from_data(data)
    }

    // ---------- 运行时委托 ----------

    /// 对应 `runtime.stopAll()`。
    pub fn stop_all(&mut self) {
        self.interp.stop_all();
    }

    /// 对应 `runtime.startGreenFlags()`。
    pub fn start_green_flags(&mut self) {
        self.interp.start_green_flags();
    }

    /// 对应 `runtime.keyDown(charCode, keyCode)`。
    pub fn key_down(&mut self, char_code: i32, key_code: i32) {
        self.interp.key_down(char_code, key_code);
    }

    /// 对应 `runtime.keyUp(charCode, keyCode)`。
    pub fn key_up(&mut self, char_code: i32, key_code: i32) {
        self.interp.key_up(char_code, key_code);
    }

    /// 对应 `viewedObj()` 可变更新的辅助（宿主手势/菜单使用）。
    pub fn set_viewed_object(&mut self, obj: ObjRef) {
        self.select_sprite(obj);
    }

    /// 设置舞台鼠标位置（由 GestureHandler.mouseMove 转换到 Scratch 坐标）。
    pub fn set_stage_mouse_position(&mut self, stage_x: f64, stage_y: f64) {
        self.stage_part.stage_mouse_x = stage_x;
        self.stage_part.stage_mouse_y = stage_y;
        self.stage_part.scratch_mouse_x = (stage_x - 240.0) as i32;
        self.stage_part.scratch_mouse_y = (180.0 - stage_y) as i32;
        self.interp.mouse_x = stage_x - 240.0;
        self.interp.mouse_y = 180.0 - stage_y;
    }

    /// 对应 `highlightSprites(targets)`。
    pub fn highlight_sprites(&mut self, targets: &[ObjRef]) {
        self.library_part.highlight(targets);
    }

    /// 对应 `refreshImageTab(param)`。
    pub fn refresh_image_tab(&mut self, param: bool) {
        self.images_part.refresh(param);
    }

    /// 对应 `refreshSoundTab()`。
    pub fn refresh_sound_tab(&mut self) {
        self.sounds_part.refresh();
    }

    /// 对应 `selectCostume()`。
    pub fn select_costume(&mut self) {
        self.images_part.select_costume();
    }

    /// 对应 `selectSound(sound)`。
    pub fn select_sound(&mut self, sound: &ScratchSound) {
        self.sounds_part.select_sound(sound);
    }

    /// 对应 `clearTool()`。
    pub fn clear_tool(&mut self) {
        CursorTool::set_tool(None);
        self.top_bar_part.clear_tool_buttons();
    }

    /// 对应 `updatePalette(clearCaches=true)`。
    pub fn update_palette(&mut self, clear_caches: bool) {
        if self.scripts_showing {
            self.scripts_part.update_palette();
        }
        if clear_caches {
            self.interp.clear_all_caches();
        }
    }

    /// 给拖放操作添加造型（对应 `dropMediaInfo` 中 `addSpriteCostumes` 闭包）。
    fn add_sprite_costumes(&mut self, sprite: &ObjRef) {
        let costumes: Vec<ScratchCostume> = {
            let ob = sprite.borrow();
            ob.costumes.iter().map(|c| c.duplicate()).collect()
        };
        for c in costumes {
            self.add_costume(c);
        }
    }

    /// 宿主注入从服务器抓取的角色（对应 `ProjectIO.fetchSprite` 回调 `addSpriteCostumes`）。
    pub fn complete_fetch_sprite(&mut self, sprite: &ObjRef) {
        self.add_sprite_costumes(sprite);
    }

    /// 对应 LibraryPart 的 `paintSprite` 回调：记录并实际创建角色。
    pub fn paint_sprite_from_library(&mut self) {
        let before = self.library_part.add_new_sprite_calls.len();
        self.library_part.paint_sprite();
        if self.library_part.add_new_sprite_calls.len() > before {
            if let Some(spr) = self.library_part.last_added_sprite.clone() {
                self.add_new_sprite(spr, true, false);
            }
        }
    }

    /// 对应 LibraryPart 的 `spriteFromCamera` 保存分支的顶层分派。
    pub fn save_photo_from_camera(&mut self, photo: BitmapData) {
        self.complete_camera_photo(photo);
    }

    /// 对应 `ScratchStage.allObjects()`。
    pub fn all_objects_snapshot(&self) -> Vec<ObjRef> {
        self.all_objects()
    }

    /// 供宿主查询脚本面板是否在显示。
    pub fn scripts_part_showing(&self) -> bool {
        self.scripts_showing
    }

    /// 供宿主查询图像面板是否在显示。
    pub fn images_part_showing(&self) -> bool {
        self.images_showing
    }

    /// 供宿主查询声音面板是否在显示。
    pub fn sounds_part_showing(&self) -> bool {
        self.sounds_showing
    }

    /// 供宿主查询背包是否在显示。
    pub fn backpack_part_showing(&self) -> bool {
        self.backpack_showing
    }

    /// 供宿主查询顶栏是否在显示。
    pub fn top_bar_part_showing(&self) -> bool {
        self.top_bar_showing
    }

    /// 供宿主查询舞台区是否在显示。
    pub fn stage_part_showing(&self) -> bool {
        self.stage_showing
    }

    /// 供宿主查询 Tabs 是否在显示。
    pub fn tabs_part_showing(&self) -> bool {
        self.tabs_showing
    }

    /// 供宿主查询 Library 是否在显示。
    pub fn library_part_showing(&self) -> bool {
        self.library_showing
    }

    /// 供宿主查询 `playerBG` 是否加入显示列表。
    pub fn player_bg_showing(&self) -> bool {
        self.player_bg_showing
    }

    /// 对应私有 `isShowing(part)`：按部件名查询是否在显示列表中。
    pub fn is_showing_part(&self, part: &str) -> bool {
        match part {
            "topBarPart" | "top_bar" => self.top_bar_showing,
            "stagePart" | "stage_part" => self.stage_showing,
            "libraryPart" | "library" => self.library_showing,
            "tabsPart" | "tabs" => self.tabs_showing,
            "scriptsPart" | "scripts" => self.scripts_showing,
            "imagesPart" | "images" => self.images_showing,
            "soundsPart" | "sounds" => self.sounds_showing,
            "backpackPart" | "backpack" => self.backpack_showing,
            "playerBG" | "player_bg" => self.player_bg_showing,
            _ => false,
        }
    }

    /// 让 `LibraryPart` 中记录的“添加角色”请求落到应用层（供宿主循环调用）。
    pub fn flush_library_requests(&mut self) -> usize {
        let mut added = 0usize;
        loop {
            let pending = self
                .library_part
                .add_new_sprite_calls
                .iter()
                .skip(self.flushed_library_calls)
                .cloned()
                .collect::<Vec<_>>();
            if pending.is_empty() {
                break;
            }
            for (spr, tab_images) in pending {
                self.flushed_library_calls += 1;
                if !self
                    .interp
                    .obj_list
                    .iter()
                    .any(|o| Rc::ptr_eq(o, &spr))
                {
                    self.add_new_sprite(spr, tab_images, false);
                    added += 1;
                }
            }
        }
        added
    }
}

/// AS3 `Math.round`：`(x + 0.5).floor()`（负数 `-0.5 -> 0`）。
fn as3_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// 原版类名为 `Scratch`；此处提供别名便于对照 AS3。
pub type Scratch = ScratchApp;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::ScratchObj;
    use crate::ui::media::MediaContent;

    #[test]
    fn constructor_installs_empty_project_and_layout() {
        let app = ScratchApp::with_stage_size(800, 600);
        assert_eq!(app.version_string, "v169");
        assert!(!app.edit_mode);
        assert!(!app.embed_mode);
        assert!(!app.player_only_mode);
        assert!(!app.stage_is_contracted);
        assert_eq!(app.viewed_obj().unwrap().borrow().obj_name, "Stage");
        assert!(app.scripts_part_showing() == false);
        assert!(app.images_part_showing() == false);
        assert!(app.sounds_part_showing() == false);
        assert!(app.player_bg_showing());
        assert!(!app.top_bar_part_showing());
        assert!(app.is_empty_from_js());
        assert_eq!(app.loaded_project_count, 1);
        assert_eq!(app.stage_pane.borrow().obj_name, "Stage");
        // 非编辑模式 fixLayout 计算缩放后的舞台区域
        assert!(app.stage_part.scale_x > 0.0);
        let loc2 = 800.0f64;
        let loc3 = 599.0f64;
        let loc4 = 2.0f64;
        let loc5 = 40.0f64;
        let loc12 = ((loc2 - loc4 - 16.0) / 480.0)
            .min((loc3 - loc5 - 16.0) / 360.0)
            .max(0.01);
        let loc13 = (loc12 * 480.0 / 4.0).floor() * 4.0;
        let scale = loc13 / 480.0;
        let loc14 = scale * 480.0 + loc4;
        assert_eq!(app.stage_part.x, ((loc2 - loc14) / 2.0) as i32 as f64);
        // startup 无参数：jsEditorReady 记录（ExternalInterface 不可用时不入 js_calls）
        assert!(app.external_interface_callbacks.contains(&"ASloadProject".to_string()));
        assert!(app.browser_traces.iter().any(|t| t == "v169"));
        assert_eq!(app.persistence_connect_requests, vec!["".to_string()]);
    }

    #[test]
    fn edit_mode_tabs_and_small_stage_layout() {
        let mut app = ScratchApp::with_stage_size(800, 600);
        app.set_edit_mode(true);
        assert!(app.edit_mode);
        assert!(app.top_bar_part_showing());
        assert!(app.images_part_showing());
        assert_eq!(app.last_stage_tab, "images");
        assert_eq!(app.tabs_part.last_selected_tab.as_deref(), Some("images"));
        assert!(app.images_part_showing());
        // 切换 tab
        app.set_tab("sounds");
        assert!(app.sounds_part_showing());
        assert!(!app.images_part_showing());
        assert!(!app.scripts_part_showing());
        assert_eq!(app.last_stage_tab, "sounds");
        app.set_tab("scripts");
        assert_eq!(app.last_stage_tab, "scripts");
        assert!(app.scripts_part_showing());
        // 小舞台模式
        app.toggle_compact_stage();
        assert!(app.stage_is_contracted);
        app.fix_layout();
        assert_eq!(app.stage_part.w, 242.0);
        assert_eq!(app.stage_part.h, 180.0 + 39.0 + 1.0);
        assert_eq!(app.stage_part.scale_x, 0.5);
        assert_eq!(app.library_part.stage_is_contracted, true);
        // 退出编辑模式
        app.set_edit_mode(false);
        assert!(!app.scripts_part_showing());
        assert!(!app.images_part_showing());
        assert!(!app.sounds_part_showing());
        // 再次进入编辑模式恢复最后舞台 tab
        app.set_edit_mode(true);
        assert_eq!(app.last_stage_tab, "scripts");
        assert!(app.scripts_part_showing());
    }

    #[test]
    fn project_name_save_status_and_save_flow() {
        let mut app = ScratchApp::with_stage_size(800, 600);
        app.set_project_name("demo.sb2".to_string());
        assert_eq!(app.project_name(), "demo");
        assert_eq!(
            app.stage_part.project_title.contents(),
            "demo"
        );
        app.set_project_name("x.sb".to_string());
        assert_eq!(app.project_name(), "x");
        // 设置保存状态（未登录）
        app.set_save_needed();
        assert!(app.save_needed);
        assert_eq!(app.top_bar_part.save_status.text, "Log in to save");
        assert!(app.top_bar_part.save_status_alert);
        // 登录后设置所有者/项目 id
        app.user_name = "alice".to_string();
        app.project_owner = "alice".to_string();
        app.project_id = "123".to_string();
        assert!(app.can_save());
        app.set_save_needed();
        assert_eq!(app.top_bar_part.save_status.text, "Save needed");
        assert!(!app.top_bar_part.save_status_alert);
        // 保存请求与完成
        app.share_button_pressed(None);
        assert_eq!(app.upload_project_requests.len(), 1);
        assert_eq!(app.upload_project_requests[0].0, "123");
        assert_eq!(app.thumbnail_requests[0], ("123".to_string(), 144.0, 108.0));
        assert_eq!(app.save_done_action, Some(SaveDone::Share));
        app.now_ms = 50;
        app.clock_ms_of_day = 3_723_000; // 01:02:03
        app.complete_save();
        assert!(!app.save_needed);
        assert_eq!(app.top_bar_part.save_status.text, "Saved at 01:02:03");
        assert!(!app.project_is_private);
        assert!(!app.save_in_progress);
        assert!(app
            .browser_traces
            .iter()
            .any(|t| t.contains(" saved! (50 msecs)")));
        // 重定向保存
        app.user_name = "alice".to_string();
        app.set_new_project_from_js("999", "New Title");
        assert_eq!(app.project_name(), "New Title");
        app.complete_save();
        assert_eq!(app.redirect_requests, vec![("999".to_string(), 1000)]);
    }

    #[test]
    fn add_sprite_costume_sound_and_select() {
        let mut app = ScratchApp::with_stage_size(800, 600);
        app.set_edit_mode(true);
        // add costume to stage
        let c = ScratchCostume::empty("costume1");
        app.viewed_object = Some(app.stage_pane.clone());
        app.add_costume(c);
        assert_eq!(app.stage_pane.borrow().costumes.len(), 2);
        assert_eq!(app.stage_pane.borrow().costumes[1].costume_name, "costume1");
        assert!(app.images_part_showing());
        // add sprite
        let spr = ScratchObj::new_sprite("Sprite1");
        app.add_new_sprite(spr.clone(), false, false);
        assert_eq!(app.interp.sprites().len(), 1);
        assert!(Rc::ptr_eq(&app.viewed_object.clone().unwrap(), &spr));
        assert_eq!(app.last_sprite_tab, "scripts");
        // duplicate name handling
        let spr2 = ScratchObj::new_sprite("Sprite1");
        app.add_new_sprite(spr2.clone(), false, false);
        let names: Vec<String> = app
            .interp
            .sprites()
            .iter()
            .map(|o| o.borrow().obj_name.clone())
            .collect();
        // ScratchStage.unusedSpriteName 对重名会先转小写并去掉尾部数字：Sprite1 -> sprite2
        assert_eq!(names, vec!["Sprite1".to_string(), "sprite2".to_string()]);
        // add sound
        let snd = ScratchSound::new("pop", None);
        app.add_sound(snd);
        assert_eq!(app.viewed_object.as_ref().unwrap().borrow().sounds.len(), 2);
        assert!(app.sounds_part_showing());
        // highlight
        app.highlight_sprites(&[spr2]);
    }

    #[test]
    fn drop_backpack_media_script_costume_and_sprite() {
        let mut app = ScratchApp::with_stage_size(800, 600);
        app.set_edit_mode(true);
        app.viewed_object = Some(app.stage_pane.clone());
        let mut item = MediaInfo::new(
            None,
            MediaContent::None,
            Some(crate::ui::media::MediaDbObj {
                name: "mine".to_string(),
                obj_type: "script".to_string(),
                md5: "".to_string(),
                script: Some("[[\"whenGreenFlag\"]]".to_string()),
                ..Default::default()
            }),
            false,
        );
        item.from_backpack = true;
        app.set_tab("scripts");
        assert!(app.scripts_showing);
        let gx0 = app.scripts_part.x + app.scripts_part.scripts_frame.x
            + app.scripts_part.scripts_pane.contents.x;
        let gy0 = app.scripts_part.y + app.scripts_part.scripts_frame.y
            + app.scripts_part.scripts_pane.contents.y;
        item.x = gx0 + 10.0;
        item.y = gy0 + 10.0;
        app.drop_media_info(&item);
        assert_eq!(app.scripts_part.scripts_pane.stacks.len(), 1);
        assert_eq!(app.scripts_part.scripts_pane.stacks[0].borrow().x, 10.0);
        // costume from backpack
        let mut item2 = MediaInfo::new(
            None,
            MediaContent::Costume(ScratchCostume::empty("costume1")),
            Some(crate::ui::media::MediaDbObj {
                name: "cost".to_string(),
                obj_type: "costume".to_string(),
                ..Default::default()
            }),
            false,
        );
        item2.from_backpack = true;
        app.drop_media_info(&item2);
        assert_eq!(app.stage_pane.borrow().costumes.len(), 2);
        // image fetch request
        let mut item3 = MediaInfo::new(
            None,
            MediaContent::None,
            Some(crate::ui::media::MediaDbObj {
                name: "cat".to_string(),
                obj_type: "image".to_string(),
                md5: "abc".to_string(),
                extension: Some("png".to_string()),
                ..Default::default()
            }),
            false,
        );
        item3.from_backpack = true;
        app.drop_media_info(&item3);
        assert_eq!(
            app.fetch_costume_requests,
            vec![("abc.png".to_string(), "cat".to_string())]
        );
        // sprite fetch
        let mut item4 = MediaInfo::new(
            None,
            MediaContent::None,
            Some(crate::ui::media::MediaDbObj {
                name: "hero".to_string(),
                obj_type: "sprite".to_string(),
                md5: "def.sprite2".to_string(),
                ..Default::default()
            }),
            false,
        );
        item4.from_backpack = true;
        app.drop_media_info(&item4);
        assert_eq!(app.fetch_sprite_requests.len(), 1);
    }

    #[test]
    fn js_bridge_menus_and_camera() {
        let mut app = ScratchApp::with_stage_size(800, 600);
        app.external_interface_available = true;
        app.set_edit_mode(true);
        app.more_button_pressed(false);
        assert!(app.last_more_menu.is_some());
        assert_eq!(app.last_more_menu.as_ref().unwrap().all_items.len(), 9);
        app.more_button_pressed(true);
        assert_eq!(app.last_more_menu.as_ref().unwrap().all_items.len(), 12);
        app.show_login_menu();
        assert_eq!(app.last_login_menu.as_ref().unwrap().all_items.len(), 5);
        app.set_language_pressed(None);
        assert_eq!(app.last_language_menu.as_ref().unwrap().all_items.len(), 5);
        assert!(!app.set_language_selected("zh_CN"));
        assert!(app.set_language_selected("ar"));
        assert!(crate::translation::Translator::right_to_left());
        // JS login flow
        app.user_name.clear();
        app.login_pressed(None);
        assert!(app
            .js_calls
            .iter()
            .any(|c| c.name == "JSlogin" && c.args == vec!["save".to_string()]));
        // add file from JS (SVG)
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        let data = base64::encode(svg.as_bytes());
        let contents = format!("data:image/svg+xml;base64,{}", data);
        app.viewed_object = Some(app.stage_pane.clone());
        app.add_file_from_js("art.svg", &contents, 0, 0);
        assert!(app
            .stage_pane
            .borrow()
            .costumes
            .iter()
            .any(|c| c.costume_name == "art"));
        // camera callback for sprite
        app.open_camera_dialog_for_sprite();
        assert!(app.camera_dialog.is_some());
        assert_eq!(app.library_part.open_camera_dialog_requests, 1);
        let photo = BitmapData::new(4, 4);
        let before = app.interp.sprites().len();
        app.complete_camera_photo(photo);
        assert_eq!(app.interp.sprites().len(), before + 1);
        assert!(app.camera_dialog.is_none());
        assert_eq!(app.library_part.close_camera_dialog_requests, 1);
    }

    #[test]
    fn load_js_login_uid_and_project_data() {
        let mut app = ScratchApp::with_stage_size(800, 600);
        app.external_interface_available = true;
        app.load_project_from_js("bob", "77", "My Proj", true, false);
        assert_eq!(app.project_owner, "bob");
        assert_eq!(app.project_id, "77");
        assert!(app.project_is_private);
        assert!(!app.autostart);
        assert_eq!(app.fetch_project_requests, vec![("bob".to_string(), "77".to_string())]);
        // UID map
        app.user_name = "bob".to_string();
        app.update_uid();
        assert_eq!(app.user_uid, 0);
        let key = crate::utils::md5::hash_string("77bob");
        app.got_uid_map(&format!("{{\"{}\":42}}", key));
        assert_eq!(app.user_uid, 42);
        app.user_name = "alice".to_string();
        app.got_uid_map(&format!("{{\"{}\":42}}", key));
        assert!(app
            .server_requests
            .iter()
            .any(|(name, args)| name == "setUidMap" && args[0] == "alice"));
        // setLoginUserFromJS save flow
        app.project_id.clear();
        app.user_name.clear();
        app.set_login_user_from_js("alice", "save");
        assert_eq!(app.user_name, "alice");
        assert!(app
            .js_calls
            .iter()
            .any(|c| c.name == "JScopyProject"));
        // setNewProjectFromJS + setSharedFromJS
        app.set_new_project_from_js("88", "T");
        assert_eq!(app.project_id, "88");
        app.complete_save();
        app.set_shared_from_js(true);
        assert!(!app.project_is_private);
        assert_eq!(
            app.stage_part.project_id, "88"
        );
        // load new project data via `.sb2` roundtrip
        app.set_edit_mode(true);
        app.install_new_project();
        assert!(app.interp.sprites().len() == 1);
        // 原版 isEmpty 判定默认场景/猫造型/pop 资源为“空项目”
        assert!(app.is_empty_from_js());
        let data = ProjectIO::new().encode_project(&mut app.interp);
        // need app-level install: reset and load
        let mut app2 = ScratchApp::with_stage_size(800, 600);
        assert!(app2.install_project_from_data(&data));
        assert_eq!(app2.interp.sprites().len(), 1);
        assert_eq!(app2.interp.sprites()[0].borrow().obj_name, "Sprite1");
    }

    #[test]
    fn step_runs_runtime_updates_and_auto_save() {
        let mut app = ScratchApp::with_stage_size(800, 600);
        app.set_edit_mode(true);
        app.user_name = "u".to_string();
        app.project_owner = "u".to_string();
        app.project_id = "p".to_string();
        app.set_save_needed();
        app.now_ms = 1000;
        app.last_auto_save_time = 1000;
        app.step(100.0);
        // 未到 10000ms 不自动保存
        assert!(!app.save_in_progress);
        app.now_ms = 12000;
        app.step(0.0);
        assert!(app.save_in_progress);
        assert_eq!(app.upload_project_requests.len(), 1);
        // frame rate readout
        app.add_frame_rate_readout(10, 20, 0);
        app.now_ms = 0;
        app.first_frame_time = 0;
        app.frame_count = 0;
        app.now_ms = 600;
        app.update_frame_rate();
        let text = app.frame_rate_readout.as_ref().unwrap().text.clone();
        assert!(text.contains("fps"));
        // stage mouse position
        app.set_stage_mouse_position(300.0, 100.0);
        assert_eq!(app.stage_part.scratch_mouse_x, 60);
        assert_eq!(app.stage_part.scratch_mouse_y, 80);
    }
}
