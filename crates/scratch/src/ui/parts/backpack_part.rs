//! `ui/parts/BackpackPart.as` 的 Rust 移植。
//!
//! 底部背包面板：标题栏（Backpack + 上下箭头，点击展开/收起）、可滚动内容
//! 区；支持拖入积木/造型/声音/角色条目、去重、本地 SharedObject 或服务器
//! 保存/读取、角色上传与 3 秒节流的缩略图刷新。
//!
//! # 与 AS3 的差异
//! - 无 `Server`/`SharedObject`/`ProjectIO.uploadSprite`/`Transition`：
//!   - 服务器请求记录到 `server_get_backpack_requests` /
//!     `server_set_backpack_requests` / `upload_sprite_requests`；
//!     回调由宿主通过 `got_initial_contents` / `got_new_items` /
//!     `complete_sprite_upload` 注入。
//!   - 本地存储用内存字段 `local_storage_backpack: Option<String>` 模拟
//!     `SharedObject.getLocal("Scratch").data.backpack`。
//!   - `Transition.cubic` 用 `step(delta_seconds)` 驱动 0.1 秒动画；更新期间
//!     每次 tick 对应一次 `app.fixLayout(null)`（记录到 `fix_layout_requests`），
//!     完成后设置 `open_backpack_claimed` 与 `thumbnail_updates_active`。
//! - `ScrollFrameContents` 只能存 `FrameChild` 矩形，背包条目实际保存在
//!   `items: Vec<MediaInfo>`；`sync_contents_frame()` 把条目布局同步到
//!   `contents` / `contentsFrame`（后者持有值拷贝）。
//! - 无显示树绘制：顶栏、箭头与边框记录在 `shape_*` / `arrow_*` 字段。
//! - `handleDrop` 接受 MediaInfo/Block/ScratchSprite；Rust 用 `MediaGrab`
//!   处理前两者，角色用 `handle_drop_sprite`（因为 `MediaGrab` 无 Sprite 变体）。
//! - 保留 `saveToServer` 构造 `elements` 时未初始化（AS3 无 `new Array()` 伪影，
//!   这里初始化为空数组以保证可运行）与 `insertItem` 的全等去重等行为。

use crate::blocks::{BlockIO, BlockRef};
use crate::css;
use crate::json::Json;
use crate::scratch::ObjRef;
use crate::ui::media::{MediaContent, MediaDbObj, MediaGrab, MediaInfo};
use crate::ui::parts::ui_part::{UIPart, UIPartDraw, UIPartLabel};
use crate::uiwidgets::{FrameChild, ScrollFrame, ScrollFrameContents};

pub const FULL_HEIGHT: i32 = 130;
pub const CLOSED_HEIGHT: i32 = 17;
pub const ARROW_COLOR: i32 = 10_922_156;
pub const BACKPACK_BAR_H: i32 = 20;
pub const CHECK_INTERVAL: u32 = 3000;
pub const ANIMATION_DURATION: f64 = 0.1;
pub const ARROW_WIDTH: f64 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct BackpackShape {
    pub top_bar: Option<UIPartDraw>,
    pub border_color: i32,
    pub border_line_width: f64,
    pub border_rect: Option<(f64, f64, f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BackpackArrow {
    pub color: i32,
    pub points: Vec<(f64, f64)>,
    pub x: f64,
    pub y: f64,
}

pub struct BackpackPart {
    pub full_height: i32,
    pub closed_height: i32,
    pub arrow_color: i32,
    pub backpack_bar_h: i32,
    pub check_interval: u32,
    pub open_amount: i32,
    pub shape: BackpackShape,
    pub title: UIPartLabel,
    pub arrow: Option<BackpackArrow>,
    pub arrow_x: f64,
    pub arrow_y: f64,
    pub contents_frame: ScrollFrame,
    pub contents: ScrollFrameContents,
    pub items: Vec<MediaInfo>,
    pub animation_running: bool,
    pub animation_target: i32,
    pub animation_start_amount: i32,
    pub animation_elapsed: f64,
    pub last_thumbnail_check_time: u32,
    pub now_ms: u32,
    pub thumbnail_updates_active: bool,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    // 宿主状态/副作用
    pub app: Option<String>,
    pub user_name: String,
    pub local_storage_backpack: Option<String>,
    pub local_storage_reads: u32,
    pub local_storage_writes: u32,
    pub server_get_backpack_requests: Vec<String>,
    pub server_set_backpack_requests: Vec<(String, String)>,
    pub upload_sprite_requests: Vec<(usize, String)>,
    pub browser_traces: Vec<String>,
    pub fix_layout_requests: u32,
    pub open_backpack_claimed: bool,
    pub when_done_requests: Vec<String>,
    pub thumbnail_update_requests: u32,
}

impl BackpackPart {
    /// 对应 `new BackpackPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let mut title = UIPart::make_label("Backpack", &css::title_format(), 0.0, 0.0);
        title.x = 16.0;
        title.y = -1.0;
        let mut contents = ScrollFrameContents::new();
        contents.color = css::PANEL_COLOR;
        let mut contents_frame = ScrollFrame::new(false);
        contents_frame.set_contents(contents.clone());
        Self {
            full_height: FULL_HEIGHT,
            closed_height: CLOSED_HEIGHT,
            arrow_color: ARROW_COLOR,
            backpack_bar_h: BACKPACK_BAR_H,
            check_interval: CHECK_INTERVAL,
            open_amount: CLOSED_HEIGHT,
            shape: BackpackShape {
                top_bar: None,
                border_color: css::BORDER_COLOR,
                border_line_width: 1.0,
                border_rect: None,
            },
            title,
            arrow: None,
            arrow_x: 0.0,
            arrow_y: 5.0,
            contents_frame,
            contents,
            items: Vec::new(),
            animation_running: false,
            animation_target: CLOSED_HEIGHT,
            animation_start_amount: CLOSED_HEIGHT,
            animation_elapsed: 0.0,
            last_thumbnail_check_time: 0,
            now_ms: 0,
            thumbnail_updates_active: false,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            app: app.map(|s| s.to_string()),
            user_name: String::new(),
            local_storage_backpack: None,
            local_storage_reads: 0,
            local_storage_writes: 0,
            server_get_backpack_requests: Vec::new(),
            server_set_backpack_requests: Vec::new(),
            upload_sprite_requests: Vec::new(),
            browser_traces: Vec::new(),
            fix_layout_requests: 0,
            open_backpack_claimed: false,
            when_done_requests: Vec::new(),
            thumbnail_update_requests: 0,
        }
    }

    /// 对应 `loadBackpack()`：`fetchInitialContents(app.userName)`。
    pub fn load_backpack(&mut self) {
        let u = self.user_name.clone();
        self.fetch_initial_contents(&u);
    }

    /// 对应 `setWidthHeight(w, h)`。
    pub fn set_width_height(&mut self, param1: i32, param2: i32) {
        self.w = param1 as f64;
        self.h = param2 as f64;
        let top_bar = UIPart::draw_top_bar(
            &css::TITLE_BAR_COLORS,
            &UIPart::get_top_bar_path(param1 as f64, self.backpack_bar_h as f64),
            param1 as f64,
            self.backpack_bar_h as f64,
            None,
        );
        let tb_h = self.backpack_bar_h as f64;
        self.shape = BackpackShape {
            top_bar: Some(top_bar),
            border_color: css::BORDER_COLOR,
            border_line_width: 1.0,
            border_rect: Some((0.0, tb_h, param1 as f64, param2 as f64 - tb_h)),
        };
        if self.open_amount > self.closed_height {
            self.draw_arrow_down();
        } else {
            self.draw_arrow_up();
        }
        self.fix_layout();
    }

    /// 对应私有 `fixLayout()`。
    pub fn fix_layout(&mut self) {
        self.title.x = 16.0;
        self.title.y = -1.0;
        self.arrow_x = (self.w - ARROW_WIDTH) / 2.0;
        self.arrow_y = 5.0;
        if let Some(a) = self.arrow.as_mut() {
            a.x = self.arrow_x;
            a.y = self.arrow_y;
        }
        self.contents_frame.x = 1.0;
        self.contents_frame.y = self.backpack_bar_h as f64 + 1.0;
        let fw = self.w - 1.0;
        let fh = self.h - self.contents_frame.y;
        self.contents_frame.set_width_height(fw, fh);
        self.sync_contents_frame();
    }

    /// 把 `contents` 同步到 `contents_frame`（保持滚动区几何）。
    pub fn sync_contents_frame(&mut self) {
        let mw = self.contents_frame.mask_width;
        let mh = self.contents_frame.mask_height;
        let x = self.contents_frame.x;
        let y = self.contents_frame.y;
        let allow_h = self.contents_frame.allow_horizontal_scrollbar;
        let mut c = self.contents.clone();
        c.color = css::PANEL_COLOR;
        c.parent_is_frame = true;
        c.parent_visible_w = mw;
        c.parent_visible_h = mh;
        self.contents_frame.contents = c;
        self.contents_frame.has_contents = true;
        self.contents_frame.x = x;
        self.contents_frame.y = y;
        self.contents_frame.mask_width = mw;
        self.contents_frame.mask_height = mh;
        self.contents_frame.allow_horizontal_scrollbar = allow_h;
    }

    /// 对应 `drawArrowUp()`。
    pub fn draw_arrow_up(&mut self) {
        self.arrow = Some(BackpackArrow {
            color: self.arrow_color,
            points: vec![(0.0, 8.0), (10.0, 8.0), (5.0, 0.0)],
            x: self.arrow_x,
            y: self.arrow_y,
        });
    }

    /// 对应 `drawArrowDown()`。
    pub fn draw_arrow_down(&mut self) {
        self.arrow = Some(BackpackArrow {
            color: self.arrow_color,
            points: vec![(0.0, 2.0), (10.0, 2.0), (5.0, 10.0)],
            x: self.arrow_x,
            y: self.arrow_y,
        });
    }

    /// 对应 `handleDrop`：接受 `MediaGrab::Media`（返回 true）或
    /// `MediaGrab::Block`（复制积木放入并返回 false）。
    pub fn handle_drop(&mut self, grab: MediaGrab) -> bool {
        match grab {
            MediaGrab::Media(media) => {
                self.insert_and_save(media);
                true
            }
            MediaGrab::Block(block) => {
                let dup = block.borrow().duplicate(false);
                let bx = block.borrow().x;
                let mut media = MediaInfo::new(None, MediaContent::Script(dup), None, false);
                media.x = bx;
                self.insert_and_save(media);
                false
            }
        }
    }

    /// 对应 `handleDrop(ScratchSprite)`：复制角色（若舞台收缩则按
    /// `scaleX / stageScaleX` 缩放副本）并放入背包；恒返回 false。
    pub fn handle_drop_sprite(&mut self, sprite: ObjRef, stage_scale_x: f64) -> bool {
        let dup = sprite.borrow().duplicate_sprite(false);
        if stage_scale_x != 1.0 {
            if let Some(sp) = dup.borrow_mut().sprite.as_mut() {
                let loc5 = sp.scale_x / stage_scale_x;
                sp.scale_y = sp.scale_x / stage_scale_x;
                sp.scale_x = loc5;
            }
        }
        let media = MediaInfo::new(None, MediaContent::Sprite(dup), None, false);
        self.insert_and_save(media);
        false
    }

    /// 对应私有 `insertAndSave(media)`。
    pub fn insert_and_save(&mut self, media: MediaInfo) {
        let is_sprite = media.mysprite.is_some();
        let idx = self.insert_item(media);
        if is_sprite {
            self.save_sprite_to_server(idx);
        }
        self.save_to_server();
        if self.open_amount < self.full_height {
            self.toggle_open_close();
        }
    }

    /// 对应 `saveSpriteToServer(media)`：记录上传请求。
    pub fn save_sprite_to_server(&mut self, index: usize) {
        let name = self
            .items
            .get(index)
            .and_then(|m| m.mysprite.as_ref())
            .map(|s| s.borrow().obj_name.clone())
            .unwrap_or_default();
        self.upload_sprite_requests.push((index, name));
    }

    /// 模拟上传完成回调 `uploadDone(md5)`：设置 `dbObj.md5`，记录 browserTrace
    /// 并触发 `saveToServer()`。
    pub fn complete_sprite_upload(&mut self, index: usize, response: &str) {
        if let Some(item) = self.items.get_mut(index) {
            item.db_obj.md5 = response.to_string();
        }
        self.browser_traces
            .push(format!("sprite uploaded: {}", response));
        self.save_to_server();
    }

    /// 对应私有 `fetchInitialContents(userName)`。
    pub fn fetch_initial_contents(&mut self, user_name: &str) {
        if !user_name.is_empty() {
            self.server_get_backpack_requests
                .push(user_name.to_string());
        } else {
            self.read_from_local_storage();
        }
    }

    /// 模拟 `Server.getBackpack(user, gotBackpack)` 回调（首次加载）。
    pub fn got_initial_contents(&mut self, json_text: &str) {
        self.remove_all_items();
        if json_text.is_empty() {
            return;
        }
        let parsed = match Json::parse(json_text) {
            Ok(j) => j,
            Err(_) => return,
        };
        let Some(arr) = parsed.as_array() else {
            return;
        };
        self.add_all_items(arr);
        self.fix_item_layout();
    }

    /// 对应私有 `fetchNewItemsFromServer(whenDone)`。
    pub fn fetch_new_items_from_server(&mut self, when_done: Option<&str>) {
        self.server_get_backpack_requests.push(self.user_name.clone());
        if let Some(d) = when_done {
            self.when_done_requests.push(d.to_string());
        }
    }

    /// 模拟 `fetchNewItemsFromServer` 的服务器回调。
    pub fn got_new_items(&mut self, json_text: &str, when_done: Option<&str>) {
        if !json_text.is_empty() {
            if let Ok(parsed) = Json::parse(json_text) {
                if let Some(arr) = parsed.as_array() {
                    if !arr.is_empty() {
                        let existing: Vec<String> =
                            self.items.iter().map(|m| m.db_obj.md5.clone()).collect();
                        let new_items: Vec<Json> = arr
                            .iter()
                            .filter(|o| {
                                let md5 = o.get_str("md5").unwrap_or_default();
                                !existing.iter().any(|x| x == &md5)
                            })
                            .cloned()
                            .collect();
                        self.add_all_items(&new_items);
                    }
                }
            }
        }
        if let Some(d) = when_done {
            self.when_done_requests.push(d.to_string());
        }
    }

    /// 对应私有 `saveToServer()`。
    pub fn save_to_server(&mut self) {
        self.remove_duplicates();
        let mut elements = Json::array();
        for item in &self.items {
            if !item.db_obj.md5.is_empty() {
                elements.push(Self::copy_item_for_save(&item.db_obj));
            }
        }
        let text = elements.stringify();
        if self.user_name.is_empty() {
            self.save_to_local_storage(&elements);
        } else {
            self.server_set_backpack_requests
                .push((self.user_name.clone(), text));
        }
    }

    /// 对应私有 `copyItemForSave(dbObj)`。
    pub fn copy_item_for_save(db: &MediaDbObj) -> Json {
        let mut o = Json::object();
        o.set("type", Json::String(db.obj_type.clone()));
        o.set("name", Json::String(db.name.clone()));
        o.set("md5", Json::String(db.md5.clone()));
        if let Some(w) = db.width {
            o.set("width", Json::Number(w));
        }
        if let Some(h) = db.height {
            o.set("height", Json::Number(h));
        }
        if let Some(s) = db.seconds {
            o.set("seconds", Json::Number(s));
        }
        if let Some(e) = &db.extension {
            o.set("extension", Json::String(e.clone()));
        }
        if let Some(sc) = &db.script {
            o.set("script", Json::String(sc.clone()));
        }
        o
    }

    /// 对应私有 `saveToLocalStorage(elements)`。
    pub fn save_to_local_storage(&mut self, elements: &Json) {
        self.local_storage_backpack = Some(elements.stringify());
        self.local_storage_writes += 1;
    }

    /// 对应私有 `readFromLocalStorage()`。
    pub fn read_from_local_storage(&mut self) {
        self.remove_all_items();
        self.local_storage_reads += 1;
        if let Some(text) = self.local_storage_backpack.clone() {
            if let Ok(parsed) = Json::parse(&text) {
                if let Some(arr) = parsed.as_array() {
                    self.add_all_items(arr);
                }
            }
        }
    }

    /// 对应私有 `addAllItems(array)`。
    pub fn add_all_items(&mut self, items: &[Json]) {
        if items.is_empty() {
            return;
        }
        for obj in items {
            let typ = obj.get_str("type").unwrap_or_default();
            let mut md5 = obj.get_str("md5");
            let mut script = obj.get_str("script");
            if typ == "script" {
                let has_md5 = md5.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
                let has_script = script.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
                if has_md5 && !has_script {
                    script = md5.clone();
                    md5 = None;
                }
            }
            let mut block: Option<BlockRef> = None;
            if typ == "script" {
                if let Some(sc) = &script {
                    if !sc.is_empty() {
                        if let Ok(b) = BlockIO::string_to_stack(sc) {
                            block = b;
                        }
                    }
                }
            }
            if matches!(typ.as_str(), "image" | "script" | "sound" | "sprite") {
                let db = MediaDbObj {
                    name: obj.get_str("name").unwrap_or_default(),
                    obj_type: typ.clone(),
                    md5: md5.unwrap_or_default(),
                    width: obj.get_f64("width"),
                    height: obj.get_f64("height"),
                    seconds: obj.get_f64("seconds"),
                    extension: obj.get_str("extension"),
                    script: script.clone(),
                };
                let content = match block {
                    Some(b) => MediaContent::Script(b),
                    None => MediaContent::None,
                };
                let media = MediaInfo::new(None, content, Some(db), false);
                self.items.push(media);
            }
        }
        self.fix_item_layout();
    }

    /// 对应私有 `removeDuplicates()`。
    pub fn remove_duplicates(&mut self) {
        let mut seen: Vec<String> = Vec::new();
        let mut keep = Vec::new();
        let old = std::mem::take(&mut self.items);
        for item in old {
            if !seen.contains(&item.db_obj.md5) {
                seen.push(item.db_obj.md5.clone());
                keep.push(item);
            }
        }
        self.items = keep;
        self.fix_item_layout();
    }

    /// 对应 `deleteItem(media)`：移除并保存、重排。
    pub fn delete_item(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
        self.save_to_server();
        self.fix_item_layout();
    }

    /// 对应私有 `insertItem(media)`。
    pub fn insert_item(&mut self, mut item: MediaInfo) -> usize {
        let md5 = item.db_obj.md5.clone();
        self.items.retain(|m| m.db_obj.md5 != md5);
        // contents.globalToLocal(item.localToGlobal(new Point(0, 0))).x
        let contents_global_x = self.x + self.contents_frame.x + self.contents.x;
        let loc4 = item.x - contents_global_x;
        let mut loc2 = 0usize;
        while loc2 < self.items.len() {
            if self.items[loc2].x > loc4 {
                break;
            }
            loc2 += 1;
        }
        item.add_delete_button();
        item.from_backpack = true;
        self.items.insert(loc2, item);
        self.fix_item_layout();
        loc2
    }

    /// 对应私有 `allItems()`。
    pub fn all_items(&self) -> &[MediaInfo] {
        &self.items
    }

    /// 对应私有 `removeAllItems()`。
    pub fn remove_all_items(&mut self) {
        self.items.clear();
        self.contents.children.clear();
        self.sync_contents_frame();
    }

    /// 对应私有 `fixItemLayout()`：从 x=10 开始横向排列，间距 10。
    pub fn fix_item_layout(&mut self) {
        let mut loc1 = 10.0f64;
        for item in self.items.iter_mut() {
            item.x = loc1;
            item.y = 10.0;
            loc1 += item.frame_width as f64 + 10.0;
        }
        self.contents.children.clear();
        for item in &self.items {
            self.contents.children.push(FrameChild::new(
                item.label.text.clone(),
                item.x,
                item.y,
                item.frame_width as f64,
                item.frame_height as f64,
            ));
        }
        self.sync_contents_frame();
    }

    /// 对应 `mouseDown(event)`：点击顶栏区域切换展开/收起，返回是否拦截事件。
    pub fn mouse_down(&mut self, stage_x: f64, stage_y: f64) -> bool {
        let local_y = stage_y - self.y;
        let _ = stage_x;
        if local_y > 0.0 && local_y < self.backpack_bar_h as f64 {
            self.toggle_open_close();
            return true;
        }
        false
    }

    /// 对应私有 `toggleOpenClose()`：启动 0.1 秒 cubic 过渡。
    pub fn toggle_open_close(&mut self) {
        if self.animation_running {
            return;
        }
        let target = if self.open_amount < self.full_height {
            self.full_height
        } else {
            self.closed_height
        };
        self.animation_running = true;
        self.animation_start_amount = self.open_amount;
        self.animation_target = target;
        self.animation_elapsed = 0.0;
    }

    /// 驱动过渡动画（对应 `Transition.cubic` 每次 ENTER_FRAME）。
    pub fn step(&mut self, delta_seconds: f64) {
        if !self.animation_running {
            return;
        }
        self.animation_elapsed += delta_seconds;
        let t = (self.animation_elapsed / ANIMATION_DURATION).clamp(0.0, 1.0);
        // cubic ease-in-out 近似
        let e = if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        };
        let v = self.animation_start_amount as f64
            + (self.animation_target - self.animation_start_amount) as f64 * e;
        self.open_amount = v.trunc() as i32;
        if self.open_amount > 0 {
            if self.open_amount > self.closed_height {
                self.draw_arrow_down();
            } else {
                self.draw_arrow_up();
            }
        }
        self.fix_layout_requests += 1;
        if t >= 1.0 {
            self.open_amount = self.animation_target;
            self.animation_running = false;
            if self.open_amount == self.full_height {
                self.open_backpack_claimed = true;
                self.thumbnail_updates_active = true;
            } else {
                self.open_backpack_claimed = false;
                self.thumbnail_updates_active = false;
            }
        }
    }

    /// 对应 `updateThumbnails(event)`：按 `checkInterval` 节流刷新所有条目。
    pub fn update_thumbnails(&mut self) {
        if !self.thumbnail_updates_active {
            return;
        }
        if self.now_ms.wrapping_sub(self.last_thumbnail_check_time) > self.check_interval {
            for it in self.items.iter_mut() {
                it.update_media_thumbnail();
            }
            self.thumbnail_update_requests += 1;
            self.last_thumbnail_check_time = self.now_ms;
        }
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
    use crate::blocks::Block;
    use crate::scratch::ScratchObj;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn layout_arrow_animation_and_local_storage() {
        let mut bp = BackpackPart::new(None);
        assert_eq!(bp.open_amount, 17);
        assert_eq!(bp.full_height, 130);
        assert_eq!(bp.closed_height, 17);
        bp.set_width_height(500, 130);
        assert_eq!(bp.title.x, 16.0);
        assert_eq!(bp.title.y, -1.0);
        assert_eq!(bp.shape.top_bar.as_ref().unwrap().kind, "topBar");
        assert_eq!(bp.shape.border_color, css::BORDER_COLOR);
        assert_eq!(bp.shape.border_rect, Some((0.0, 20.0, 500.0, 110.0)));
        assert_eq!(bp.arrow_x, (500.0 - 10.0) / 2.0);
        assert_eq!(bp.arrow_y, 5.0);
        // openAmount=17 不大于 closedHeight -> 上箭头
        let a = bp.arrow.as_ref().unwrap();
        assert_eq!(a.points, vec![(0.0, 8.0), (10.0, 8.0), (5.0, 0.0)]);
        assert_eq!(a.x, 245.0);
        assert_eq!(a.y, 5.0);
        assert_eq!(bp.contents_frame.x, 1.0);
        assert_eq!(bp.contents_frame.y, 21.0);
        assert_eq!(bp.contents_frame.mask_width, 499.0);
        assert_eq!(bp.contents_frame.mask_height, 109.0);

        // 点击顶栏切换展开
        assert!(bp.mouse_down(100.0, 10.0));
        assert!(bp.animation_running);
        assert_eq!(bp.animation_target, 130);
        bp.step(0.05);
        assert!(bp.animation_running);
        assert!(bp.open_amount > 17);
        // 未到时间
        let before = bp.fix_layout_requests;
        bp.step(0.05);
        assert!(!bp.animation_running);
        assert_eq!(bp.open_amount, 130);
        assert_eq!(bp.fix_layout_requests, before + 1);
        assert!(bp.open_backpack_claimed);
        assert!(bp.thumbnail_updates_active);
        assert_eq!(
            bp.arrow.as_ref().unwrap().points,
            vec![(0.0, 2.0), (10.0, 2.0), (5.0, 10.0)]
        );
        // 重复点击运行中不重启
        let mut bp2 = BackpackPart::new(None);
        bp2.set_width_height(500, 130);
        bp2.toggle_open_close();
        bp2.toggle_open_close();
        assert_eq!(bp2.animation_target, 130);
        assert!(!bp2.mouse_down(0.0, 0.0));
        assert!(!bp2.mouse_down(0.0, 20.0));

        // 本地存储读取
        let mut bp3 = BackpackPart::new(None);
        bp3.set_width_height(500, 130);
        bp3.read_from_local_storage();
        assert_eq!(bp3.local_storage_reads, 1);
        assert!(bp3.items.is_empty());
        // 无用户名保存 -> 本地存储
        bp3.user_name = String::new();
        bp3.add_all_items(
            Json::parse(r#"[{"type":"image","md5":"a","name":"c1"}]"#)
                .unwrap()
                .as_array()
                .unwrap(),
        );
        assert_eq!(bp3.items.len(), 1);
        bp3.save_to_server();
        assert_eq!(bp3.local_storage_writes, 1);
        let stored = bp3.local_storage_backpack.as_ref().unwrap();
        assert!(stored.contains("\"md5\":\"a\""));
        assert!(stored.contains("\"type\":\"image\""));
        assert!(stored.contains("\"name\":\"c1\""));
        // 重新从本地读取
        let mut bp4 = BackpackPart::new(None);
        bp4.local_storage_backpack = bp3.local_storage_backpack.clone();
        bp4.read_from_local_storage();
        assert_eq!(bp4.items.len(), 1);
        assert_eq!(bp4.items[0].db_obj.md5, "a");

        // 服务器用户名路径
        let mut bp5 = BackpackPart::new(None);
        bp5.user_name = "alice".to_string();
        bp5.load_backpack();
        assert_eq!(bp5.server_get_backpack_requests, vec!["alice"]);
        bp5.got_initial_contents(
            r#"[{"type":"image","md5":"b","name":"c2"},{"type":"script","md5":"[[\"whenGreenFlag\"]]"}]"#,
        );
        assert_eq!(bp5.items.len(), 2);
        assert_eq!(bp5.items[1].db_obj.obj_type, "script");
        assert!(bp5.items[1].script.is_some());
        // db md5 被移到 script（被删后为空）
        assert!(bp5.items[1].db_obj.md5.is_empty());
    }

    #[test]
    fn insert_drop_duplicates_upload_and_thumbnails() {
        let mut bp = BackpackPart::new(None);
        bp.set_width_height(500, 130);
        // 构造带数据的条目
        let mut db = MediaDbObj::new("md5a");
        db.obj_type = "image".to_string();
        db.name = "costume1".to_string();
        let mi = MediaInfo::from_db(db, false);
        assert!(bp.handle_drop(MediaGrab::Media(mi)));
        assert_eq!(bp.items.len(), 1);
        assert_eq!(bp.items[0].x, 10.0);
        assert_eq!(bp.items[0].y, 10.0);
        assert!(bp.items[0].from_backpack);
        assert!(bp.items[0].delete_button.is_some());
        assert_eq!(bp.contents.children.len(), 1);
        assert_eq!(bp.contents.children[0].x, 10.0);
        // 展开动画被触发
        assert!(bp.animation_running);
        bp.step(0.2);
        assert_eq!(bp.open_amount, 130);
        assert!(bp.thumbnail_updates_active);

        // 放入积木 -> MediaContent::Script，返回 false
        let block = Rc::new(RefCell::new(Block::new(
            "whenGreenFlag",
            "h",
            0,
            "whenGreenFlag",
        )));
        block.borrow_mut().x = 33.0;
        assert!(!bp.handle_drop(MediaGrab::Block(block.clone())));
        assert_eq!(bp.items.len(), 2);
        assert!(bp.items[1].script.is_some());
        // 第二个条目 x=10+75+10=95
        assert_eq!(bp.items[1].x, 95.0);
        assert_eq!(bp.contents.children[1].x, 95.0);

        // insertItem 同 md5 替换
        let mut db2 = MediaDbObj::new("md5a");
        db2.obj_type = "image".to_string();
        db2.name = "replaced".to_string();
        let mi = MediaInfo::from_db(db2, false);
        bp.insert_item(mi);
        assert_eq!(bp.items.len(), 2);
        assert_eq!(bp.items[0].db_obj.name, "replaced");

        // 放入角色：copy + 无缩放
        let spr = ScratchObj::new_sprite("Cat");
        spr.borrow_mut().sprite.as_mut().unwrap().scale_x = 0.5;
        spr.borrow_mut().sprite.as_mut().unwrap().scale_y = 0.5;
        assert!(!bp.handle_drop_sprite(spr.clone(), 1.0));
        let sprite_item = bp
            .items
            .iter()
            .find(|m| m.mysprite.is_some())
            .unwrap();
        assert_eq!(sprite_item.mysprite.as_ref().unwrap().borrow().obj_name, "Cat");
        assert_eq!(
            sprite_item
                .mysprite
                .as_ref()
                .unwrap()
                .borrow()
                .sprite
                .as_ref()
                .unwrap()
                .scale_x,
            0.5
        );
        // upload 请求只有 sprite 条目
        assert_eq!(bp.upload_sprite_requests.len(), 1);
        // 第二个角色按舞台缩放 0.5 -> 0.5/0.5=1
        assert!(!bp.handle_drop_sprite(spr.clone(), 0.5));
        let last = bp.items.iter().rev().find(|m| m.mysprite.is_some()).unwrap();
        assert_eq!(
            last.mysprite
                .as_ref()
                .unwrap()
                .borrow()
                .sprite
                .as_ref()
                .unwrap()
                .scale_x,
            1.0
        );
        assert_eq!(
            last.mysprite
                .as_ref()
                .unwrap()
                .borrow()
                .sprite
                .as_ref()
                .unwrap()
                .scale_y,
            1.0
        );
        bp.user_name = "bob".to_string();
        // 上传完成回调（索引取实际 sprite 条目位置）
        let idx = bp
            .items
            .iter()
            .position(|m| m.mysprite.is_some() && m.db_obj.md5.is_empty())
            .unwrap();
        bp.complete_sprite_upload(idx, "newmd5");
        assert_eq!(bp.items[idx].db_obj.md5, "newmd5");
        assert!(bp
            .browser_traces
            .contains(&"sprite uploaded: newmd5".to_string()));
        assert!(bp
            .server_set_backpack_requests
            .iter()
            .any(|(_, j)| j.contains("newmd5")));
        // 服务器带用户名：非空元素发往服务器
        assert!(!bp.server_set_backpack_requests.is_empty());

        // 重复 md5 去重（保留第一个）
        let mut db3 = MediaDbObj::new("newmd5");
        db3.obj_type = "sprite".to_string();
        let dup = MediaInfo::from_db(db3, false);
        bp.items.push(dup);
        bp.remove_duplicates();
        let count = bp
            .items
            .iter()
            .filter(|m| m.db_obj.md5 == "newmd5")
            .count();
        assert_eq!(count, 1);

        // 删除
        let before_len = bp.items.len();
        bp.delete_item(0);
        assert_eq!(bp.items.len(), before_len - 1);

        // fetchNewItemsFromServer：过滤已有 md5
        let existing_md5 = bp.items[0].db_obj.md5.clone();
        let json = format!(
            r#"[{{"type":"image","md5":"{}","name":"old"}},{{"type":"image","md5":"brandnew","name":"new"}}]"#,
            existing_md5
        );
        bp.fetch_new_items_from_server(Some("doneCb"));
        assert_eq!(bp.server_get_backpack_requests.last().unwrap(), "bob");
        let before = bp.items.len();
        bp.got_new_items(&json, Some("doneCb"));
        assert_eq!(bp.items.len(), before + 1);
        assert_eq!(bp.when_done_requests, vec!["doneCb", "doneCb"]);

        // 缩略图节流
        bp.thumbnail_updates_active = true;
        bp.now_ms = 3001;
        bp.last_thumbnail_check_time = 0;
        bp.update_thumbnails();
        assert_eq!(bp.thumbnail_update_requests, 1);
        bp.now_ms = 4000;
        bp.update_thumbnails();
        assert_eq!(bp.thumbnail_update_requests, 1);
        bp.now_ms = 7000;
        bp.update_thumbnails();
        assert_eq!(bp.thumbnail_update_requests, 2);

        // removeAllItems
        bp.remove_all_items();
        assert!(bp.items.is_empty());
        assert!(bp.contents.children.is_empty());
    }
}
