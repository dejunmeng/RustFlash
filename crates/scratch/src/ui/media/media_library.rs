//! `ui/media/MediaLibrary.as` 的 Rust 移植。
//!
//! 素材库模态对话框：半透明遮罩 + 外层圆角框 + 滚动结果区 + 三个按钮
//! （Import from disk / OK / Cancel）。原版从 `Server.getMediaLibrary()` 异步
//! 载入库列表、用 `ProjectIO.fetch*` 下载选中素材、用 `FileReference` 从磁盘
//! 导入；这些 I/O 在无宿主环境下降级为记录请求，可调用
//! [`MediaLibrary::load_media_library_json`] / [`MediaLibrary::append_db_objs`]
//! 注入库条目，以及 [`MediaLibrary::import_media_list`] 模拟批量导入。
//!
//! `stripComments` 保留原版怪癖：丢弃空行与以 `<` 开头的行（XML 注释块残留）。

use crate::css;
use crate::json::Json;
use crate::ui::media::media_info::{MediaDbObj, MediaInfo};
use crate::uiwidgets::{Button, ScrollFrame, ScrollFrameContents};

pub const OVERLAY_COLOR: i32 = 5_789_526;
pub const OVERLAY_ALPHA: f64 = 0.82;
pub const OVERLAY_DROP_SHADOW_COLOR: i32 = 3_355_443;

/// 素材库条目（`viewLibrary` 解析后的 `dbObj`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaLibraryEntry {
    pub asset_type: String,
    pub category: String,
    pub name: String,
    pub size: f64,
    pub md5: String,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub seconds: Option<f64>,
}

impl MediaLibraryEntry {
    pub fn to_db_obj(&self) -> MediaDbObj {
        MediaDbObj {
            name: self.name.clone(),
            obj_type: self.asset_type.clone(),
            md5: self.md5.clone(),
            width: self.width,
            height: self.height,
            seconds: self.seconds,
            extension: MediaInfo::file_type(&self.md5).into_nonempty(),
            script: None,
        }
    }
}

trait IntoNonEmpty {
    fn into_nonempty(self) -> Option<String>;
}
impl IntoNonEmpty for String {
    fn into_nonempty(self) -> Option<String> {
        if self.is_empty() {
            None
        } else {
            Some(self)
        }
    }
}

/// 下拉阴影滤镜参数记录（`addFilters`，`DropShadowFilter` 默认 alpha=1）。
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryShadowFilter {
    pub blur_x: f64,
    pub blur_y: f64,
    pub distance: f64,
    pub color: i32,
    pub alpha: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LibraryRectDraw {
    pub color: i32,
    pub alpha: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub cleared: bool,
}

pub struct MediaLibrary {
    pub app: Option<String>,
    pub asset_type: String,
    pub when_done: Option<String>,
    pub outer_frame: LibraryRectDraw,
    pub outer_frame_filters: Vec<LibraryShadowFilter>,
    pub outer_frame_x: f64,
    pub outer_frame_y: f64,
    pub inner_frame: LibraryRectDraw,
    pub inner_frame_x: f64,
    pub inner_frame_y: f64,
    pub background: LibraryRectDraw,
    pub results_view: ScrollFrame,
    pub results_pane: ScrollFrameContents,
    pub items: Vec<MediaInfo>,
    pub import_button: Button,
    pub add_button: Button,
    pub close_button: Button,
    pub next_y: f64,
    pub stage_width: f64,
    pub stage_height: f64,
    pub width: f64,
    pub height: f64,
    pub http_mode: bool,
    pub attached: bool,
    pub open_calls: u32,
    pub close_calls: u32,
    pub view_library_calls: u32,
    pub stop_loading_calls: u32,
    pub js_open_media_library_requests: Vec<String>,
    pub import_from_disk_calls: u32,
    pub import_image_from_disk_calls: u32,
    pub import_sound_from_disk_calls: u32,
    /// ProjectIO fetch 请求记录 `(kind, path/md5, name)`。
    pub fetch_requests: Vec<(String, String, String)>,
}

impl MediaLibrary {
    /// 对应 `new MediaLibrary(app, assetType, whenDone)`。
    pub fn new(app: Option<&str>, asset_type: &str, when_done: Option<&str>) -> Self {
        let outer_frame = LibraryRectDraw {
            color: css::TAB_COLOR,
            alpha: 1.0,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            radius: 8.0,
            cleared: true,
        };
        let inner_frame = LibraryRectDraw {
            color: css::WHITE,
            alpha: 1.0,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            radius: 12.0,
            cleared: true,
        };
        let mut lib = Self {
            app: app.map(|s| s.to_string()),
            asset_type: asset_type.to_string(),
            when_done: when_done.map(|s| s.to_string()),
            outer_frame,
            outer_frame_filters: vec![LibraryShadowFilter {
                blur_x: 5.0,
                blur_y: 5.0,
                distance: 3.0,
                color: OVERLAY_DROP_SHADOW_COLOR,
                alpha: 1.0,
            }],
            outer_frame_x: 0.0,
            outer_frame_y: 0.0,
            inner_frame,
            inner_frame_x: 0.0,
            inner_frame_y: 0.0,
            background: LibraryRectDraw {
                color: OVERLAY_COLOR,
                alpha: OVERLAY_ALPHA,
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                radius: 0.0,
                cleared: true,
            },
            results_view: ScrollFrame::new(false),
            results_pane: ScrollFrameContents::new(),
            items: Vec::new(),
            import_button: Button::new("Import from disk", Some("importFromDisk")),
            add_button: Button::new("OK", Some("addSelected")),
            close_button: Button::new("Cancel", Some("close")),
            next_y: 2.0,
            stage_width: 480.0,
            stage_height: 360.0,
            width: 0.0,
            height: 0.0,
            http_mode: false,
            attached: false,
            open_calls: 0,
            close_calls: 0,
            view_library_calls: 0,
            stop_loading_calls: 0,
            js_open_media_library_requests: Vec::new(),
            import_from_disk_calls: 0,
            import_image_from_disk_calls: 0,
            import_sound_from_disk_calls: 0,
            fetch_requests: Vec::new(),
        };
        lib.add_results_view();
        lib
    }

    fn add_results_view(&mut self) {
        self.results_pane = ScrollFrameContents::new();
        self.results_pane.color = css::WHITE;
        self.results_pane.h_extra = 0.0;
        self.results_pane.v_extra = 5.0;
        let mut rv = ScrollFrame::new(false);
        rv.set_contents(self.results_pane.clone());
        self.results_view = rv;
    }

    /// 对应 `open()`：HTTP 环境下请求 js 打开；否则设置尺寸、挂载并进入本地库。
    pub fn open(&mut self) {
        self.open_calls += 1;
        if self.http_mode {
            self.js_open_media_library_requests
                .push(self.asset_type.clone());
        } else {
            let sw = self.stage_width;
            let sh = self.stage_height;
            self.set_width_height(sw as i32, sh as i32);
            self.attached = true;
            if self.asset_type == "sprite" {
                self.asset_type = "costume".to_string();
            }
            self.view_library();
        }
    }

    /// 对应 `importFromDisk()`：若已挂载先 close，然后记录导入请求。
    pub fn import_from_disk(&mut self) {
        if self.attached {
            self.close();
        }
        self.import_from_disk_calls += 1;
        if self.asset_type == "sound" {
            self.import_sound_from_disk();
        } else {
            self.import_image_from_disk();
        }
    }

    fn import_image_from_disk(&mut self) {
        // FileReferenceList/FileReference 缺失：只记录请求；宿主可读取文件后
        // 构造 ScratchCostume 并调用 whenDone。
        self.import_image_from_disk_calls += 1;
    }

    fn import_sound_from_disk(&mut self) {
        self.import_sound_from_disk_calls += 1;
    }

    /// 对应 `importMediaList(param1)`：元素为 `(loc4, loc5)`，`loc5` 以 `.json`
    /// 结尾时作为 sprite 抓取，否则按当前素材类型抓取图片/声音。
    pub fn import_media_list(&mut self, entries: &[(String, String)]) {
        for (name, path) in entries {
            if path.ends_with(".json") {
                self.fetch_requests
                    .push(("sprite".to_string(), path.clone(), String::new()));
            } else if self.asset_type == "sound" {
                self.fetch_requests.push((
                    "sound".to_string(),
                    path.clone(),
                    name.clone(),
                ));
            } else {
                self.fetch_requests.push((
                    "image".to_string(),
                    path.clone(),
                    name.clone(),
                ));
            }
        }
    }

    /// 对应私有 `close()`。
    pub fn close(&mut self) {
        self.stop_loading_thumbnails();
        self.attached = false;
        self.close_calls += 1;
    }

    fn stop_loading_thumbnails(&mut self) {
        self.stop_loading_calls += 1;
        for item in self.items.iter_mut() {
            item.stop_loading();
        }
    }

    /// 对应 `setWidthHeight(param1, param2)`。
    pub fn set_width_height(&mut self, param1: i32, param2: i32) {
        let loc3 = 40i32;
        self.width = param1 as f64;
        self.height = param2 as f64;
        self.draw_background(param1, param2);
        self.draw_outer_frame(param1 - 2 * loc3, param2 - 2 * loc3);
        self.draw_inner_frame(
            self.outer_frame.width - 10.0,
            self.outer_frame.height - 50.0,
        );
        self.outer_frame_x = loc3 as f64;
        self.outer_frame_y = loc3 as f64;
        self.outer_frame.x = loc3 as f64;
        self.outer_frame.y = loc3 as f64;
        self.inner_frame_x = loc3 as f64 + 5.0;
        self.inner_frame_y = loc3 as f64 + 45.0;
        self.inner_frame.x = self.inner_frame_x;
        self.inner_frame.y = self.inner_frame_y;
        self.results_view.set_width_height(
            self.inner_frame.width - 10.0,
            self.inner_frame.height - 10.0,
        );
        self.results_view.x = self.inner_frame_x + 5.0;
        self.results_view.y = self.inner_frame_y + 5.0;
        self.import_button.x = loc3 as f64 + 10.0;
        self.import_button.y = loc3 as f64 + 10.0;
        self.close_button.x =
            param1 as f64 - loc3 as f64 - self.close_button.width - 10.0;
        self.close_button.y = loc3 as f64 + 10.0;
        self.add_button.x =
            self.close_button.x - self.add_button.width - 10.0;
        self.add_button.y = self.close_button.y;
    }

    fn draw_background(&mut self, param1: i32, param2: i32) {
        self.background = LibraryRectDraw {
            color: OVERLAY_COLOR,
            alpha: OVERLAY_ALPHA,
            x: 0.0,
            y: 0.0,
            width: param1 as f64,
            height: param2 as f64,
            radius: 0.0,
            cleared: true,
        };
    }

    fn draw_outer_frame(&mut self, param1: i32, param2: i32) {
        self.outer_frame = LibraryRectDraw {
            color: css::TAB_COLOR,
            alpha: 1.0,
            x: 0.0,
            y: 0.0,
            width: param1 as f64,
            height: param2 as f64,
            radius: 8.0,
            cleared: true,
        };
    }

    fn draw_inner_frame(&mut self, param1: f64, param2: f64) {
        self.inner_frame = LibraryRectDraw {
            color: css::WHITE,
            alpha: 1.0,
            x: 0.0,
            y: 0.0,
            width: param1,
            height: param2,
            radius: 12.0,
            cleared: true,
        };
    }

    fn view_library(&mut self) {
        // Server.getMediaLibrary(gotNewLibraryData)：不可用，仅记录请求
        self.view_library_calls += 1;
    }

    /// 对应 `stripComments(text)`：丢弃空行与以 `<` 开头的行，保留行尾 `\n`。
    pub fn strip_comments(text: &str) -> String {
        let mut out = String::new();
        for line in text.split('\n') {
            if !line.is_empty() && !line.starts_with('<') {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }

    /// 模拟 `Server.getMediaLibrary` 回调：解析库 JSON 并过滤出当前 `asset_type`
    /// 的条目，然后布局追加。
    pub fn load_media_library_json(&mut self, json_text: &str) -> Result<usize, String> {
        let cleaned = Self::strip_comments(json_text);
        let parsed = Json::parse(&cleaned)?;
        let arr = parsed
            .as_array()
            .ok_or_else(|| "media library JSON is not an array".to_string())?;
        let mut entries = Vec::new();
        for row in arr {
            let Some(fields) = row.as_array() else {
                continue;
            };
            if fields.len() < 5 {
                continue;
            }
            if fields[0].as_str().unwrap_or("") != self.asset_type {
                continue;
            }
            let mut e = MediaLibraryEntry {
                asset_type: fields[0].as_str().unwrap_or("").to_string(),
                category: fields[1].as_str().unwrap_or("").to_string(),
                name: fields[2].as_str().unwrap_or("").to_string(),
                size: fields[3].as_f64().unwrap_or(0.0),
                md5: fields[4].as_str().unwrap_or("").to_string(),
                width: None,
                height: None,
                seconds: None,
            };
            if fields.len() > 5 {
                if let Some(extra) = fields[5].as_array() {
                    if self.asset_type == "background" || self.asset_type == "costume" {
                        e.width = extra.first().and_then(|v| v.as_f64());
                        e.height = extra.get(1).and_then(|v| v.as_f64());
                    }
                    if self.asset_type == "sound" {
                        e.seconds = extra.first().and_then(|v| v.as_f64());
                    }
                }
            }
            entries.push(e);
        }
        let count = entries.len();
        let objs: Vec<MediaDbObj> = entries.iter().map(|e| e.to_db_obj()).collect();
        self.append_db_objs(&objs);
        Ok(count)
    }

    /// 对应私有 `appendItems(param1)`：把库条目包装为 `MediaInfo(inLibrary=true)`
    /// 并流式排布。
    pub fn append_db_objs(&mut self, entries: &[MediaDbObj]) {
        let mut loc2 = 2.0f64;
        let mut last_h = 0.0f64;
        let rv_w = self.results_view.visible_w();
        for e in entries {
            let mut mi = MediaInfo::from_db(e.clone(), true);
            mi.x = loc2;
            mi.y = self.next_y;
            let fw = mi.frame_width as f64;
            let fh = mi.frame_height as f64;
            let is_sound = mi.is_sound;
            loc2 += fw + if is_sound { 12.0 } else { 6.0 };
            if loc2 + fw + 8.0 > rv_w {
                loc2 = 2.0;
                self.next_y += fh + 20.0;
            }
            last_h = fh;
            self.items.push(mi);
        }
        if loc2 > 5.0 {
            self.next_y += last_h + 20.0;
        }
        self.sync_pane();
        self.results_pane.update_size();
    }

    fn sync_pane(&mut self) {
        self.results_pane.children.clear();
        for (i, item) in self.items.iter().enumerate() {
            self.results_pane.children.push(
                crate::uiwidgets::scroll_frame_contents::FrameChild {
                    name: format!("media{}", i),
                    x: item.x,
                    y: item.y,
                    width: item.frame_width as f64,
                    height: item.frame_height as f64,
                    visible: true,
                },
            );
        }
        self.results_view.set_contents(self.results_pane.clone());
    }

    /// 对应 `addSelected()`：关闭对话框并抓取所有高亮项的 md5/扩展名。
    pub fn add_selected(&mut self) {
        self.close();
        for item in &self.items {
            if !item.is_highlighted() {
                continue;
            }
            let mut md5_s = item.db_obj.md5.clone();
            if !md5_s.contains('.') {
                if let Some(ext) = &item.db_obj.extension {
                    md5_s = format!("{}.{}", md5_s, ext);
                }
            }
            if md5_s.ends_with(".json") {
                self.fetch_requests
                    .push(("sprite".to_string(), md5_s, String::new()));
            } else if self.asset_type == "sound" {
                self.fetch_requests.push((
                    "sound".to_string(),
                    md5_s,
                    item.db_obj.name.clone(),
                ));
            } else {
                self.fetch_requests.push((
                    "image".to_string(),
                    md5_s,
                    item.db_obj.name.clone(),
                ));
            }
        }
    }

    /// 对应私有 `svgNeedsGroup(xml)`：顶层非 `defs` 元素数 > 1。
    /// 仅做简单统计（不构建 XML 树）。
    pub fn svg_needs_group(xml: &str) -> bool {
        let mut count = 0;
        let mut depth = 0i32;
        let bytes = xml.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'<' {
                let rest = &xml[i..];
                if rest.starts_with("<?") || rest.starts_with("<!--") {
                    if let Some(end) = rest.find("?>") {
                        i += end + 2;
                        continue;
                    }
                }
                let closing = rest.starts_with("</");
                if !closing {
                    if depth == 1 {
                        let tag_part = rest[1..].split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
                        let local = tag_part.rsplit(':').next().unwrap_or(tag_part);
                        if local != "defs" {
                            count += 1;
                        }
                    }
                    if let Some(gt) = rest.find('>') {
                        let self_close = gt > 0 && bytes[i + gt - 1] == b'/';
                        if !self_close {
                            depth += 1;
                        }
                        i += gt + 1;
                        continue;
                    }
                } else {
                    depth -= 1;
                }
            }
            i += 1;
        }
        count > 1
    }

    /// 对应 `handleTool`（无直接方法；菜单/按钮动作通过动作标识分派）。
    pub fn perform_action(&mut self, action: &str) -> bool {
        match action {
            "importFromDisk" => self.import_from_disk(),
            "addSelected" => self.add_selected(),
            "close" => self.close(),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_filters_layout_buttons_and_close() {
        let mut lib = MediaLibrary::new(None, "costume", None);
        assert_eq!(lib.read_outer_filter(), 5.0);
        assert_eq!(lib.outer_frame_filters[0].color, OVERLAY_DROP_SHADOW_COLOR);
        assert_eq!(lib.results_pane.h_extra, 0.0);
        assert_eq!(lib.results_pane.v_extra, 5.0);
        assert_eq!(lib.import_button.label(), Some("Import from disk"));
        assert_eq!(lib.add_button.label(), Some("OK"));
        assert_eq!(lib.close_button.label(), Some("Cancel"));

        lib.set_width_height(800, 600);
        assert_eq!(lib.background.width, 800.0);
        assert_eq!(lib.background.alpha, OVERLAY_ALPHA);
        assert_eq!(lib.outer_frame.width, 800.0 - 80.0);
        assert_eq!(lib.outer_frame.height, 600.0 - 80.0);
        assert_eq!(lib.outer_frame_x, 40.0);
        assert_eq!(lib.inner_frame.width, 720.0 - 10.0);
        assert_eq!(lib.inner_frame.height, 520.0 - 50.0);
        assert_eq!(lib.inner_frame_x, 45.0);
        assert_eq!(lib.inner_frame_y, 85.0);
        assert_eq!(lib.results_view.x, 50.0);
        assert_eq!(lib.results_view.y, 90.0);
        assert_eq!(lib.results_view.mask_width, 710.0 - 10.0);
        assert_eq!(lib.results_view.mask_height, 470.0 - 10.0);
        assert_eq!(lib.import_button.x, 50.0);
        assert_eq!(lib.import_button.y, 50.0);
        assert_eq!(
            lib.close_button.x,
            800.0 - 40.0 - lib.close_button.width - 10.0
        );
        assert_eq!(
            lib.add_button.x,
            lib.close_button.x - lib.add_button.width - 10.0
        );

        lib.open();
        assert!(lib.attached);
        assert_eq!(lib.open_calls, 1);
        assert_eq!(lib.view_library_calls, 1);
        assert_eq!(lib.asset_type, "costume");
        lib.close();
        assert!(!lib.attached);
        assert_eq!(lib.close_calls, 1);
        assert_eq!(lib.stop_loading_calls, 1);
    }

    #[test]
    fn sprite_type_switch_http_and_import_media_list() {
        let mut lib = MediaLibrary::new(None, "sprite", Some("whenDone"));
        lib.http_mode = true;
        lib.open();
        assert_eq!(lib.js_open_media_library_requests, vec!["sprite"]);
        assert!(!lib.attached);
        assert_eq!(lib.asset_type, "sprite");

        lib.http_mode = false;
        lib.open();
        assert_eq!(lib.asset_type, "costume"); // 仅本地分支把 sprite 改为 costume
        lib.import_from_disk();
        assert!(!lib.attached);
        assert_eq!(lib.import_from_disk_calls, 1);
        assert_eq!(lib.import_image_from_disk_calls, 1);

        let mut slib = MediaLibrary::new(None, "sound", None);
        slib.import_media_list(&[
            ("Meow".to_string(), "meow.wav".to_string()),
            ("Cat".to_string(), "cat.json".to_string()),
        ]);
        assert_eq!(
            slib.fetch_requests,
            vec![
                ("sound".to_string(), "meow.wav".to_string(), "Meow".to_string()),
                ("sprite".to_string(), "cat.json".to_string(), String::new())
            ]
        );
    }

    #[test]
    fn json_parse_layout_orientation_and_add_selected() {
        let mut lib = MediaLibrary::new(None, "costume", None);
        lib.set_width_height(800, 600);
        let raw = "<comment line\n[[\"costume\",\"Cat\",\"Costume 1\",100,\"a.png\",[68,51]],\n[\"costume\",\"Dog\",\"Costume 2\",200,\"b.png\",[68,51]],\n[\"sound\",\"Cat\",\"Meow\",3,\"s.wav\",[1.2]]]\n";
        let kept = MediaLibrary::strip_comments(raw);
        assert!(!kept.contains("<comment"));
        let n = lib.load_media_library_json(raw).unwrap();
        assert_eq!(n, 2);
        assert_eq!(lib.items.len(), 2);
        assert_eq!(lib.items[0].x, 2.0);
        assert_eq!(lib.items[0].y, 2.0);
        // 第一项非声音宽度 100，loc2=2+106=108；108+100+8=216 <= resultsView width
        assert_eq!(lib.items[1].x, 108.0);
        assert_eq!(lib.items[1].y, 2.0);
        assert_eq!(lib.items[0].frame_width, 100);
        assert_eq!(lib.items[0].frame_height, 105);
        // 两行后 loc2 > 5 时 nextY + last frameHeight +20
        assert_eq!(lib.next_y, 2.0 + 105.0 + 20.0);
        // 高亮第一项并 addSelected 关闭并抓取 fetch
        lib.items[0].highlight();
        lib.add_selected();
        assert_eq!(lib.close_calls, 1);
        assert_eq!(
            lib.fetch_requests,
            vec![(
                "image".to_string(),
                "a.png".to_string(),
                "Costume 1".to_string()
            )]
        );
        // 含 extension 的 md5 补全
        lib.items[0].db_obj.md5 = "deadbeef".to_string();
        lib.items[0].db_obj.extension = Some("svg".to_string());
        lib.items[0].highlight();
        lib.fetch_requests.clear();
        lib.add_selected();
        assert_eq!(lib.fetch_requests[0].1, "deadbeef.svg");
    }
}

impl MediaLibrary {
    fn read_outer_filter(&self) -> f64 {
        self.outer_frame_filters[0].blur_x
    }
}

