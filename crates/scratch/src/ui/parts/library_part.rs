//! `ui/parts/LibraryPart.as` 的 Rust 移植。
//!
//! 角色素材区（舞台下方）：白色背景 + 标题栏、左侧舞台缩略图列（宽 77）、
//! 右侧角色缩略图滚动区（`ScrollFrameContents` + `ScrollFrame`）、
//! “New sprite:” 及 Library/Paintbrush/Import/Camera 四个按钮、角色详情面板
//! `SpriteInfoPart`，以及拖放排序 / 从素材库导入 / 相机拍照添加角色。
//!
//! # 与 AS3 的差异
//! - 原版通过 `app.viewedObj()/stageObj()/addNewSprite/openCameraDialog/
//!   closeCameraDialog/runtime/toggleTurboMode` 等直接操作 Scratch；这里用
//!   `viewed_obj` / `stage_obj` / `sprite_objs` 注入，`app.addNewSprite`、
//!   相机对话框与 `ProjectIO.fetchSprite` 记录为请求列表（`add_new_sprite_calls`、
//!   `open_camera_dialog_requests`、`close_camera_dialog_requests`、
//!   `fetch_sprite_requests`），宿主可读取 `last_added_sprite` / `added_sprites`。
//! - 无显示树：`Graphics` 绘制记录在 `shape_*` 字段；`spritesPane` 的子对象同步为
//!   `sprites` 向量 + `sprites_pane.children` 矩形；由于 Rust 的 `ScrollFrame`
//!   持有 `contents` 值拷贝，`sync_sprites_frame()` 在每次 `update_size()` 后同步。
//! - 原版 `getTimer()` 用宿主时间 `now_ms` 近似；复位时可直接设置 `last_update`。
//! - 位图按钮（library/paintbrush/import/camera）尺寸占位 24×24。
//! - 保留 `changeThumbnailOrder` 的 `_loc_5` 恒为 1 的怪癖（所有角色最终
//!   `indexInLibrary = 2`）。

use crate::css;
use crate::flash::BitmapData;
use crate::scratch::{ObjRef, ScratchCostume, ScratchObj};
use crate::ui::media::{MediaContent, MediaDbObj, MediaGrab, MediaInfo, MediaLibrary};
use crate::ui::parts::sprite_info_part::SpriteInfoPart;
use crate::ui::parts::ui_part::{UIPart, UIPartDraw, UIPartLabel};
use crate::ui::sprite_thumbnail::SpriteThumbnail;
use crate::uiwidgets::{FrameChild, IconButton, ScrollFrame, ScrollFrameContents};

pub const BG_COLOR: i32 = 16_777_215;
pub const STAGE_AREA_WIDTH: i32 = 77;
pub const UPDATE_INTERVAL: u32 = 200;
pub const THUMB_PLACEHOLDER_W: f64 = 24.0;
pub const THUMB_PLACEHOLDER_H: f64 = 24.0;

#[derive(Clone, Debug, PartialEq)]
pub struct LibraryShape {
    pub top_bar: Option<UIPartDraw>,
    pub border_color: i32,
    pub border_line_width: f64,
    pub border_rect: Option<(f64, f64, f64, f64)>,
    pub divider_line: Option<(f64, f64, f64, f64)>,
    pub divider_line_width: f64,
    pub stage_area_color: i32,
    pub stage_area_rect: Option<(f64, f64, f64, f64)>,
}

pub struct LibraryPart {
    pub bg_color: i32,
    pub stage_area_width: i32,
    pub update_interval: u32,
    pub last_update: u32,
    pub shape: LibraryShape,
    pub stage_thumbnail: SpriteThumbnail,
    pub sprites_frame: ScrollFrame,
    pub sprites_pane: ScrollFrameContents,
    pub sprites: Vec<SpriteThumbnail>,
    pub sprite_details: SpriteInfoPart,
    pub sprites_title: UIPartLabel,
    pub new_sprite_label: UIPartLabel,
    pub paint_button: IconButton,
    pub library_button: IconButton,
    pub import_button: IconButton,
    pub photo_button: IconButton,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    // 宿主状态
    pub app: Option<String>,
    pub viewed_obj: Option<ObjRef>,
    pub stage_obj: Option<ObjRef>,
    pub sprite_objs: Vec<ObjRef>,
    pub stage_is_contracted: bool,
    pub now_ms: u32,
    // 副作用
    pub add_new_sprite_calls: Vec<(ObjRef, bool)>,
    pub last_added_sprite: Option<ObjRef>,
    pub open_camera_dialog_requests: u32,
    pub close_camera_dialog_requests: u32,
    pub fetch_sprite_requests: Vec<String>,
    pub last_media_library: Option<MediaLibrary>,
    pub add_sprite_requests: u32,
}

impl LibraryPart {
    /// 对应 `new LibraryPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let sprites_title =
            UIPart::make_label("Sprites", &css::title_format(), STAGE_AREA_WIDTH as f64 + 10.0, 5.0);
        let new_sprite_label = UIPart::make_label("New sprite:", &css::title_format(), 10.0, 5.0);

        let make_button = |action: &str, image: &str| {
            let mut b = IconButton::new(
                action,
                THUMB_PLACEHOLDER_W,
                THUMB_PLACEHOLDER_H,
                false,
            );
            b.image_name = Some(image.to_string());
            b.is_momentary = true;
            b
        };
        let library_button = make_button("spriteFromLibrary", "library");
        let paint_button = make_button("paintSprite", "paintbrush");
        let import_button = make_button("spriteFromComputer", "import");
        let photo_button = make_button("spriteFromCamera", "camera");

        let stage_thumbnail = SpriteThumbnail::new_unattached(app);

        let mut sprites_pane = ScrollFrameContents::new();
        sprites_pane.color = BG_COLOR;
        sprites_pane.v_extra = 0.0;
        sprites_pane.h_extra = 0.0;
        let mut sprites_frame = ScrollFrame::new(false);
        sprites_frame.set_contents(sprites_pane.clone());

        let mut sprite_details = SpriteInfoPart::new(app);
        sprite_details.visible = false;

        Self {
            bg_color: BG_COLOR,
            stage_area_width: STAGE_AREA_WIDTH,
            update_interval: UPDATE_INTERVAL,
            last_update: 0,
            shape: LibraryShape {
                top_bar: None,
                border_color: css::BORDER_COLOR,
                border_line_width: 1.0,
                border_rect: None,
                divider_line: None,
                divider_line_width: 1.0,
                stage_area_color: css::TAB_COLOR,
                stage_area_rect: None,
            },
            stage_thumbnail,
            sprites_frame,
            sprites_pane,
            sprites: Vec::new(),
            sprite_details,
            sprites_title,
            new_sprite_label,
            paint_button,
            library_button,
            import_button,
            photo_button,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            app: app.map(|s| s.to_string()),
            viewed_obj: None,
            stage_obj: None,
            sprite_objs: Vec::new(),
            stage_is_contracted: false,
            now_ms: 0,
            add_new_sprite_calls: Vec::new(),
            last_added_sprite: None,
            open_camera_dialog_requests: 0,
            close_camera_dialog_requests: 0,
            fetch_sprite_requests: Vec::new(),
            last_media_library: None,
            add_sprite_requests: 0,
        }
    }

    /// 对应 `setWidthHeight(w, h)`。
    pub fn set_width_height(&mut self, param1: i32, param2: i32) {
        self.w = param1 as f64;
        self.h = param2 as f64;
        let tb_h = css::TITLE_BAR_H as f64;
        let top_bar = UIPart::draw_top_bar(
            &css::TITLE_BAR_COLORS,
            &UIPart::get_top_bar_path(param1 as f64, tb_h),
            param1 as f64,
            tb_h,
            None,
        );
        self.shape = LibraryShape {
            top_bar: Some(top_bar),
            border_color: css::BORDER_COLOR,
            border_line_width: 1.0,
            border_rect: Some((0.0, tb_h, param1 as f64, param2 as f64 - tb_h)),
            divider_line: Some((
                self.stage_area_width as f64,
                0.0,
                self.stage_area_width as f64,
                param2 as f64,
            )),
            divider_line_width: 1.0,
            stage_area_color: css::TAB_COLOR,
            stage_area_rect: Some((
                1.0,
                tb_h + 1.0,
                (self.stage_area_width - 1) as f64,
                param2 as f64 - tb_h - 1.0,
            )),
        };
        self.fix_layout();
        if self.viewed_obj.is_some() {
            self.refresh();
        }
    }

    /// 对应私有 `fixLayout()`。
    pub fn fix_layout(&mut self) {
        self.new_sprite_label.x = 299.0;
        self.new_sprite_label.y = 6.0;
        let loc1 = 4.0f64;
        self.library_button.x =
            self.new_sprite_label.x + self.new_sprite_label.width + 6.0;
        if self.stage_is_contracted {
            self.library_button.x = 138.0;
        }
        self.library_button.y = loc1;
        self.paint_button.x =
            self.library_button.x + self.library_button.width + 3.0;
        self.paint_button.y = loc1 + 1.0;
        self.import_button.x =
            self.paint_button.x + self.paint_button.width + 4.0;
        self.import_button.y = loc1;
        self.photo_button.x =
            self.import_button.x + self.import_button.width + 8.0;
        self.photo_button.y = loc1 + 2.0;
        self.stage_thumbnail.x = 2.0;
        self.stage_thumbnail.y = css::TITLE_BAR_H as f64 + 2.0;
        self.sprites_frame.x = self.stage_area_width as f64 + 1.0;
        self.sprites_frame.y = css::TITLE_BAR_H as f64 + 1.0;
        self.sprites_frame.allow_horizontal_scrollbar = false;
        let fw = self.w - self.sprites_frame.x;
        let fh = self.h - self.sprites_frame.y;
        self.sprites_frame.set_width_height(fw, fh);
        self.sprite_details.x = self.sprites_frame.x;
        self.sprite_details.y = self.sprites_frame.y;
        self.sprite_details.set_width_height(fw as i32, fh as i32);
        self.sync_sprites_frame();
    }

    /// 把 `sprites_pane` 同步到 `sprites_frame`（保持滚动区几何）。
    pub fn sync_sprites_frame(&mut self) {
        let mw = self.sprites_frame.mask_width;
        let mh = self.sprites_frame.mask_height;
        let x = self.sprites_frame.x;
        let y = self.sprites_frame.y;
        let allow_h = self.sprites_frame.allow_horizontal_scrollbar;
        let mut c = self.sprites_pane.clone();
        c.color = self.bg_color;
        c.parent_is_frame = true;
        c.parent_visible_w = mw;
        c.parent_visible_h = mh;
        self.sprites_frame.contents = c;
        self.sprites_frame.has_contents = true;
        self.sprites_frame.x = x;
        self.sprites_frame.y = y;
        self.sprites_frame.mask_width = mw;
        self.sprites_frame.mask_height = mh;
        self.sprites_frame.allow_horizontal_scrollbar = allow_h;
    }

    /// 对应 `highlight(targets)`：比较目标对象身份。
    pub fn highlight(&mut self, targets: &[ObjRef]) {
        let contains = |o: &ObjRef| targets.iter().any(|t| std::rc::Rc::ptr_eq(t, o));
        let show_stage = contains(&self.stage_thumbnail.target_obj);
        self.stage_thumbnail.show_highlight(show_stage);
        for tn in self.sprites.iter_mut() {
            let show = contains(&tn.target_obj);
            tn.show_highlight(show);
        }
    }

    /// 对应 `refresh()`：重建舞台/角色缩略图并流式排布。
    pub fn refresh(&mut self) {
        self.new_sprite_label.visible_flag = !self.stage_is_contracted;
        self.sprites_title.visible_flag = !self.stage_is_contracted;
        let viewed_is_stage = self
            .viewed_obj
            .as_ref()
            .map(|o| o.borrow().is_stage)
            .unwrap_or(false);
        if viewed_is_stage {
            self.show_sprite_details(false);
        }
        if self.sprite_details.visible {
            self.sprite_details.viewed_obj = self.viewed_obj.clone();
            self.sprite_details.stage_is_contracted = self.stage_is_contracted;
            self.sprite_details.refresh();
        }
        if let Some(stage) = self.stage_obj.clone() {
            self.stage_thumbnail.set_target(stage);
        }
        self.sprites_pane.clear();
        self.sprites.clear();
        let mut sorted = self.sprite_objs.clone();
        sorted.sort_by_key(|o| o.borrow().sprite.as_ref().map(|s| s.index_in_library).unwrap_or(0));
        let inset = 0.0f64;
        let right_edge = self.w - self.sprites_frame.x;
        let mut next_x = inset;
        let mut next_y = inset;
        for spr in sorted {
            let mut tn = SpriteThumbnail::new(spr.clone(), self.app.as_deref());
            tn.x = next_x;
            tn.y = next_y;
            tn.viewed_obj = self.viewed_obj.clone();
            self.sprites_pane.add_child(FrameChild::new(
                spr.borrow().obj_name.clone(),
                next_x,
                next_y,
                tn.frame_w as f64,
                tn.frame_h as f64,
            ));
            next_x += tn.frame_w as f64;
            if next_x + tn.frame_w as f64 > right_edge {
                next_x = inset;
                next_y += tn.frame_h as f64;
            }
            self.sprites.push(tn);
        }
        self.sprites_pane.update_size();
        self.sync_sprites_frame();
        self.step();
    }

    /// 对应 `showSpriteDetails(visible)`。
    pub fn show_sprite_details(&mut self, param1: bool) {
        self.sprite_details.visible = param1;
        if self.sprite_details.visible {
            self.sprite_details.viewed_obj = self.viewed_obj.clone();
            self.sprite_details.stage_is_contracted = self.stage_is_contracted;
            self.sprite_details.refresh();
        }
    }

    /// 对应 `step()`。
    pub fn step(&mut self) {
        let viewed = self.viewed_obj.clone();
        let due = self.now_ms.wrapping_sub(self.last_update) > self.update_interval;
        let upd = |tn: &mut SpriteThumbnail, viewed: &Option<ObjRef>| {
            if due {
                tn.update_thumbnail();
            }
            let selected = match viewed {
                Some(v) => std::rc::Rc::ptr_eq(v, &tn.target_obj),
                None => false,
            };
            tn.select(selected);
        };
        upd(&mut self.stage_thumbnail, &viewed);
        for tn in self.sprites.iter_mut() {
            upd(tn, &viewed);
        }
        if due {
            self.last_update = self.now_ms;
        }
        if self.sprite_details.visible {
            self.sprite_details.viewed_obj = self.viewed_obj.clone();
            self.sprite_details.stage_is_contracted = self.stage_is_contracted;
            self.sprite_details.step();
        }
    }

    /// 对应 `paintSprite()`：新建带空 SVG 造型 `costume1` 的角色并以
    /// `addNewSprite(sprite, true)` 添加（切到造型页）。
    pub fn paint_sprite(&mut self) {
        let data = ScratchCostume::empty_svg();
        let c = ScratchCostume::new_svg("costume1", &data, 0.0, 0.0);
        let spr = ScratchObj::new_sprite("Sprite1");
        {
            let mut ob = spr.borrow_mut();
            ob.costumes = vec![c];
            ob.current_costume_index = 0.0;
        }
        self.record_add_new_sprite(spr, true);
    }

    /// 对应 `spriteFromCamera()` 点击：`app.openCameraDialog(savePhoto)`。
    pub fn sprite_from_camera(&mut self) {
        self.open_camera_dialog_requests += 1;
    }

    /// 相机对话框照片回调（原版 `savePhoto` 闭包）：
    /// 新建角色 + `photo1` 位图造型 → `app.addNewSprite(sprite)` → 关闭相机对话框。
    pub fn save_photo_from_camera(&mut self, photo: BitmapData) {
        let (pw, ph) = (photo.width as f64, photo.height as f64);
        let c = ScratchCostume::new_bitmap("photo1", photo, pw / 2.0, ph / 2.0);
        let spr = ScratchObj::new_sprite("Sprite1");
        {
            let mut ob = spr.borrow_mut();
            ob.costumes = vec![c];
            ob.current_costume_index = 0.0;
        }
        self.record_add_new_sprite(spr, false);
        self.close_camera_dialog_requests += 1;
    }

    /// 对应 `spriteFromComputer()`。
    pub fn sprite_from_computer(&mut self) {
        self.import_sprite(true);
    }

    /// 对应 `spriteFromLibrary()`。
    pub fn sprite_from_library(&mut self) {
        self.import_sprite(false);
    }

    /// 对应 `importSprite(fromComputer)`。
    pub fn import_sprite(&mut self, from_computer: bool) {
        let mut lib = MediaLibrary::new(self.app.as_deref(), "sprite", Some("addSprite"));
        if from_computer {
            lib.import_from_disk();
        } else {
            lib.open();
        }
        self.last_media_library = Some(lib);
    }

    /// 对应媒体库回调 `addSprite(result)`：结果为造型则新建同名角色，为角色则直接添加。
    pub fn add_sprite_from_media(&mut self, costume: Option<ScratchCostume>, sprite: Option<ObjRef>) {
        self.add_sprite_requests += 1;
        if let Some(c) = costume {
            let name = c.costume_name.clone();
            let spr = ScratchObj::new_sprite(&name);
            {
                let mut ob = spr.borrow_mut();
                ob.costumes = vec![c];
                ob.current_costume_index = 0.0;
            }
            self.record_add_new_sprite(spr, false);
        }
        if let Some(s) = sprite {
            self.record_add_new_sprite(s, false);
        }
    }

    fn record_add_new_sprite(&mut self, spr: ObjRef, tab_images: bool) {
        self.last_added_sprite = Some(spr.clone());
        self.add_new_sprite_calls.push((spr, tab_images));
    }

    /// 对应 `handleDrop(obj)`：只接受 `MediaInfo`。
    pub fn handle_drop(&mut self, grab: &MediaGrab) -> bool {
        let media = match grab {
            MediaGrab::Media(m) => m,
            MediaGrab::Block(_) => return false,
        };
        // spritesPane.globalToLocal(new Point(media.x, media.y))
        let local_x = (media.x - (self.sprites_frame.x + self.sprites_pane.x)) as i32;
        let local_y = (media.y - (self.sprites_frame.y + self.sprites_pane.y)) as i32;
        if let Some(sprite) = media.mysprite.clone() {
            if media.from_backpack {
                self.record_add_new_sprite(sprite, false);
            } else {
                self.change_thumbnail_order(sprite, local_x, local_y);
            }
            return true;
        }
        if media.db_obj.obj_type == "sprite" {
            self.fetch_sprite_requests.push(media.db_obj.md5.clone());
            return true;
        }
        false
    }

    /// 对应私有 `changeThumbnailOrder(sprite, localX, localY)`。
    pub fn change_thumbnail_order(&mut self, sprite: ObjRef, param2: i32, param3: i32) {
        if let Some(sp) = sprite.borrow_mut().sprite.as_mut() {
            sp.index_in_library = -1;
        }
        let mut loc4 = false;
        let loc5: i32 = 1; // 原版此变量从不递增（怪癖），最终 index 恒为 2
        for tn in self.sprites.iter() {
            let t_y = tn.y;
            let t_h = tn.frame_h as f64;
            let t_x = tn.x;
            if !loc4 {
                if (param3 as f64) < t_y - t_h / 2.0 {
                    if let Some(sp) = sprite.borrow_mut().sprite.as_mut() {
                        sp.index_in_library = loc5 + 1;
                    }
                    loc4 = true;
                } else if (param3 as f64) < t_y + t_h / 2.0 {
                    if (param2 as f64) < t_x {
                        if let Some(sp) = sprite.borrow_mut().sprite.as_mut() {
                            sp.index_in_library = loc5 + 1;
                        }
                        loc4 = true;
                    }
                }
            }
            if !std::rc::Rc::ptr_eq(&tn.target_obj, &sprite) {
                if let Some(other) = tn.target_obj.borrow_mut().sprite.as_mut() {
                    other.index_in_library = loc5 + 1;
                }
            }
        }
        let need_fallback = sprite
            .borrow()
            .sprite
            .as_ref()
            .map(|s| s.index_in_library < 0)
            .unwrap_or(false);
        if need_fallback {
            if let Some(sp) = sprite.borrow_mut().sprite.as_mut() {
                sp.index_in_library = loc5 + 1;
            }
        }
        self.refresh();
    }

    /// 对应私有 `allThumbnails()` 的目标列表。
    pub fn all_thumbnail_targets(&self) -> Vec<ObjRef> {
        let mut v = vec![self.stage_thumbnail.target_obj.clone()];
        for tn in &self.sprites {
            v.push(tn.target_obj.clone());
        }
        v
    }

    /// 原版静态 `strings()`。
    pub fn strings() -> [&'static str; 5] {
        ["Stage", "Sprites", "New sprite:", "costume1", "photo1"]
    }

    /// 辅助：构造一个用于测试/宿主的默认角色列表。
    pub fn new_sprite_obj(name: &str) -> ObjRef {
        ScratchObj::new_sprite(name)
    }

    /// 辅助：按原版 `mediaInfo` 构造一个只含精灵引用的 `MediaGrab`。
    pub fn grab_sprite(spr: ObjRef, from_backpack: bool) -> MediaGrab {
        let mut m = MediaInfo::new(
            None,
            MediaContent::Sprite(spr),
            Some(MediaDbObj::default()),
            false,
        );
        m.from_backpack = from_backpack;
        MediaGrab::Media(m)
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

    fn make_library() -> (LibraryPart, ObjRef, Vec<ObjRef>) {
        let stage = ScratchObj::new_stage();
        let s1 = ScratchObj::new_sprite("A");
        let s2 = ScratchObj::new_sprite("B");
        {
            let mut a = s1.borrow_mut();
            a.sprite.as_mut().unwrap().index_in_library = 1;
        }
        {
            let mut b = s2.borrow_mut();
            b.sprite.as_mut().unwrap().index_in_library = 2;
        }
        let mut lib = LibraryPart::new(None);
        lib.stage_obj = Some(stage.clone());
        lib.viewed_obj = Some(stage.clone());
        lib.sprite_objs = vec![s2.clone(), s1.clone()];
        (lib, stage, vec![s1, s2])
    }

    #[test]
    fn layout_refresh_grid_and_highlight() {
        let (mut lib, stage, sprites) = make_library();
        lib.set_width_height(700, 400);
        assert_eq!(lib.shape.border_color, css::BORDER_COLOR);
        assert_eq!(lib.shape.border_rect, Some((0.0, 30.0, 700.0, 370.0)));
        assert_eq!(lib.shape.divider_line, Some((77.0, 0.0, 77.0, 400.0)));
        assert_eq!(lib.shape.stage_area_rect, Some((1.0, 31.0, 76.0, 369.0)));
        assert_eq!(lib.shape.stage_area_color, css::TAB_COLOR);
        assert_eq!(lib.shape.top_bar.as_ref().unwrap().kind, "topBar");
        // 布局
        assert_eq!(lib.new_sprite_label.x, 299.0);
        assert_eq!(lib.new_sprite_label.y, 6.0);
        assert_eq!(
            lib.library_button.x,
            299.0 + lib.new_sprite_label.width + 6.0
        );
        assert_eq!(lib.library_button.y, 4.0);
        assert_eq!(lib.paint_button.x, lib.library_button.right() + 3.0);
        assert_eq!(lib.paint_button.y, 5.0);
        assert_eq!(lib.import_button.x, lib.paint_button.right() + 4.0);
        assert_eq!(lib.photo_button.x, lib.import_button.right() + 8.0);
        assert_eq!(lib.stage_thumbnail.x, 2.0);
        assert_eq!(lib.stage_thumbnail.y, 32.0);
        assert_eq!(lib.sprites_frame.x, 78.0);
        assert_eq!(lib.sprites_frame.y, 31.0);
        assert!(!lib.sprites_frame.allow_horizontal_scrollbar);
        assert_eq!(lib.sprites_frame.mask_width, 622.0);
        assert_eq!(lib.sprites_frame.mask_height, 369.0);
        assert_eq!(lib.sprite_details.x, 78.0);
        assert_eq!(lib.sprite_details.y, 31.0);
        assert_eq!(lib.sprite_details.w, 622.0);
        assert_eq!(lib.sprite_details.h, 369.0);
        assert!(!lib.sprite_details.visible);
        // 舞台（指针身份）在 refresh 后成为 stageThumbnail 目标
        assert!(std::rc::Rc::ptr_eq(&lib.stage_thumbnail.target_obj, &stage));
        assert_eq!(lib.sprites.len(), 2);
        // 排序：s1(index1) 在前，x=0；s2 x=73
        assert!(std::rc::Rc::ptr_eq(&lib.sprites[0].target_obj, &sprites[0]));
        assert_eq!((lib.sprites[0].x, lib.sprites[0].y), (0.0, 0.0));
        assert_eq!((lib.sprites[1].x, lib.sprites[1].y), (73.0, 0.0));
        assert_eq!(lib.sprites_pane.children.len(), 2);
        // 内容矩形与滚动区同步
        assert_eq!(lib.sprites_frame.contents.children.len(), 2);
        assert_eq!(lib.sprites_frame.contents.children[1].x, 73.0);
        // 舞台缩略图选中（viewed_obj 为 stage）
        assert!(lib.stage_thumbnail.selected_frame_visible);
        assert!(!lib.stage_thumbnail.details_button.visible);
        assert!(!lib.sprites[0].selected_frame_visible);
        // highlight
        lib.highlight(&[sprites[0].clone()]);
        assert!(lib.sprites[0].highlight_frame.is_some());
        assert!(lib.sprites[1].highlight_frame.is_none());
        assert!(lib.stage_thumbnail.highlight_frame.is_none());
        lib.highlight(&[]);
        assert!(lib.sprites[0].highlight_frame.is_none());

        // 收缩模式隐藏标题/标签并移动 libraryButton
        lib.stage_is_contracted = true;
        lib.refresh();
        assert!(!lib.new_sprite_label.visible_flag);
        assert!(!lib.sprites_title.visible_flag);
        lib.fix_layout();
        assert_eq!(lib.library_button.x, 138.0);
        assert_eq!(lib.paint_button.x, 138.0 + 24.0 + 3.0);
        assert_eq!(LibraryPart::strings(), ["Stage", "Sprites", "New sprite:", "costume1", "photo1"]);
    }

    #[test]
    fn step_details_buttons_and_drop_media() {
        let (mut lib, stage, sprites) = make_library();
        lib.set_width_height(700, 400);
        // 选中角色并显示详情
        lib.viewed_obj = Some(sprites[0].clone());
        lib.now_ms = 300;
        lib.last_update = 0;
        lib.refresh();
        assert!(lib.sprites[0].selected_frame_visible);
        assert!(lib.sprites[0].details_button.visible);
        assert!(!lib.stage_thumbnail.selected_frame_visible);
        assert_eq!(lib.last_update, 300);
        lib.show_sprite_details(true);
        assert!(lib.sprite_details.visible);
        assert_eq!(lib.sprite_details.sprite_name.contents(), "A");
        // stage viewed 时 refresh 自动隐藏详情
        lib.viewed_obj = Some(stage.clone());
        lib.refresh();
        assert!(!lib.sprite_details.visible);

        // 新建按钮：paint / camera / library
        lib.paint_sprite();
        assert_eq!(lib.add_new_sprite_calls.len(), 1);
        assert!(lib.add_new_sprite_calls[0].1);
        {
            let ob = lib.add_new_sprite_calls[0].0.borrow();
            assert_eq!(ob.obj_name, "Sprite1");
            assert_eq!(ob.costumes.len(), 1);
            assert_eq!(ob.costumes[0].costume_name, "costume1");
        }
        assert!(lib.last_added_sprite.is_some());

        lib.sprite_from_camera();
        assert_eq!(lib.open_camera_dialog_requests, 1);
        let photo = BitmapData::new(10, 8);
        lib.save_photo_from_camera(photo);
        assert_eq!(lib.add_new_sprite_calls.len(), 2);
        assert_eq!(lib.close_camera_dialog_requests, 1);
        assert_eq!(lib.last_added_sprite.as_ref().unwrap().borrow().costumes[0].costume_name, "photo1");

        lib.sprite_from_computer();
        let m = lib.last_media_library.as_ref().unwrap();
        assert_eq!(m.asset_type, "sprite");
        assert_eq!(m.import_from_disk_calls, 1);
        lib.sprite_from_library();
        let m = lib.last_media_library.as_ref().unwrap();
        // MediaLibrary::open 会把 "sprite" 改写为 "costume"（原版行为）
        assert_eq!(m.asset_type, "costume");
        assert_eq!(m.open_calls, 1);

        // 素材库回调 addSprite
        let c = ScratchCostume::new_bitmap("fromlib", BitmapData::new(2, 2), 1.0, 1.0);
        lib.add_sprite_from_media(Some(c), None);
        assert_eq!(lib.add_sprite_requests, 1);
        assert_eq!(lib.add_new_sprite_calls.len(), 3);
        assert_eq!(lib.last_added_sprite.as_ref().unwrap().borrow().obj_name, "fromlib");
        let other = ScratchObj::new_sprite("other");
        let other_ptr = other.clone();
        lib.add_sprite_from_media(None, Some(other));
        assert_eq!(lib.add_new_sprite_calls.len(), 4);
        assert!(std::rc::Rc::ptr_eq(
            &lib.add_new_sprite_calls[3].0,
            &other_ptr
        ));
    }

    #[test]
    fn handle_drop_media_and_order_quirk() {
        let (mut lib, _stage, sprites) = make_library();
        lib.set_width_height(700, 400);
        // 背包中的精灵 -> addNewSprite
        let grab = LibraryPart::grab_sprite(sprites[0].clone(), true);
        assert!(lib.handle_drop(&grab));
        assert_eq!(lib.add_new_sprite_calls.len(), 1);
        // 非背包 -> changeThumbnailOrder，所有精灵 indexInLibrary 都变 2
        let grab = LibraryPart::grab_sprite(sprites[1].clone(), false);
        assert!(lib.handle_drop(&grab));
        assert_eq!(sprites[0].borrow().sprite.as_ref().unwrap().index_in_library, 2);
        assert_eq!(sprites[1].borrow().sprite.as_ref().unwrap().index_in_library, 2);
        // dbObj.type == "sprite" -> fetchSprite 请求
        let mut db = MediaDbObj::new("deadbeef");
        db.obj_type = "sprite".to_string();
        let m = MediaInfo::new(None, MediaContent::None, Some(db), true);
        assert!(lib.handle_drop(&MediaGrab::Media(m)));
        assert_eq!(lib.fetch_sprite_requests, vec!["deadbeef"]);
        // 其它类型 -> false
        let mut db = MediaDbObj::new("x");
        db.obj_type = "sound".to_string();
        let m = MediaInfo::new(None, MediaContent::None, Some(db), true);
        assert!(!lib.handle_drop(&MediaGrab::Media(m)));
        // Block -> false
        let block = std::rc::Rc::new(std::cell::RefCell::new(
            crate::blocks::Block::new("animate", "h", 0, "whenGreenFlag"),
        ));
        assert!(!lib.handle_drop(&MediaGrab::Block(block)));
    }
}
