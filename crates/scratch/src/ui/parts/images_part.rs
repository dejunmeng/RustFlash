//! `ui/parts/ImagesPart.as` 的 Rust 移植。
//!
//! 造型/场景页：左侧 `MediaPane` 列表 + 顶部“New costume”菜单按钮（角色）或
//! “New scene:”标题 + 四个场景按钮（舞台），右侧可编辑名称框 `EditableLabel`
//! 与 `SVGEdit` 画布。
//!
//! # 与 AS3 的差异
//! - `app.viewedObj()`/`app.closeCameraDialog`/`app.openCameraDialog`/`Scratch.app`
//!   调用改为 `viewed_obj: Option<ObjRef>` 与请求记录（`save_needed_requests`、
//!   `set_tab_requests`、`camera_dialog_requests` 等）；相机回调逻辑抽为
//!   [`ImagesPart::save_photo_as_costume`] 供宿主调用。
//! - `ScrollFrame` 持有内容拷贝：每次媒体列表变化后调用
//!   [`ImagesPart::sync_list_frame`] 同步（`refresh/step` 已内置调用）。
//! - 场景按钮位图资源缺失，`IconButton` 使用 24×24 占位尺寸；
//!   `showNewCostumeMenu` 的 `localToGlobal` 用按钮 x/y 近似。
//! - 相机的 `BitmapData.draw` 缩放用最近邻采样近似（见 `scale_bitmap`）。

use crate::css::{self, TextFormatSpec};
use crate::flash::BitmapData;
use crate::scratch::costume::ScratchCostume;
use crate::scratch::obj::ObjRef;
use crate::svgeditor::svg_edit::SVGEdit;
use crate::translation::Translator;
use crate::ui::media::media_library::MediaLibrary;
use crate::ui::media::media_pane::MediaPane;
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};
use crate::uiwidgets::{EditableLabel, IconButton, Menu, ScrollFrame};

pub const COLUMN_WIDTH: i32 = 106;

#[derive(Clone, Debug, PartialEq)]
pub struct ImagesPartShape {
    pub tab_rect: Option<(f64, f64, f64, f64)>,
    pub panel_rect: Option<(f64, f64, f64, f64)>,
    pub tab_color: i32,
    pub panel_color: i32,
    pub border_color: i32,
    pub border_line_width: f64,
    pub cleared: u32,
}

pub struct ImagesPart {
    pub app: Option<String>,
    pub viewed_obj: Option<ObjRef>,
    pub shape: ImagesPartShape,
    pub list_frame: ScrollFrame,
    pub media_pane: MediaPane,
    pub name_field: EditableLabel,
    pub editor: SVGEdit,
    pub add_costume_button: IconButton,
    pub new_scene_label: UIPartLabel,
    pub new_scene_label_visible: bool,
    pub library_button: IconButton,
    pub paint_button: IconButton,
    pub import_button: IconButton,
    pub camera_button: IconButton,
    pub parent_attached: bool,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    pub last_menu: Option<Menu>,
    pub last_media_library: Option<MediaLibrary>,
    pub save_needed_requests: u32,
    pub set_tab_requests: Vec<String>,
    pub camera_dialog_requests: u32,
    pub close_camera_dialog_requests: u32,
    pub add_costume_requests: u32,
    pub remove_child_requests: u32,
}

impl ImagesPart {
    /// 对应 `new ImagesPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let mut add_costume_button = IconButton::new("showNewCostumeMenu", 0.0, 0.0, false);
        add_costume_button.set_label(
            &Translator::map("New costume"),
            css::TEXT_COLOR,
            css::BUTTON_LABEL_OVER_COLOR,
            true,
        );
        let label_fmt = TextFormatSpec::new(css::FONT, 12.0, css::TEXT_COLOR, true);
        let new_scene_text = format!("{}:", Translator::map("New scene"));
        let new_scene_label = UIPart::make_label(&new_scene_text, &label_fmt, 0.0, 0.0);

        let mut ip = Self {
            app: app.map(|s| s.to_string()),
            viewed_obj: None,
            shape: ImagesPartShape {
                tab_rect: None,
                panel_rect: None,
                tab_color: css::TAB_COLOR,
                panel_color: css::PANEL_COLOR,
                border_color: css::BORDER_COLOR,
                border_line_width: 0.5,
                cleared: 0,
            },
            list_frame: ScrollFrame::new(false),
            media_pane: MediaPane::new(app, "costumes"),
            name_field: EditableLabel::new(Some("nameChanged"), None),
            editor: SVGEdit::new(),
            add_costume_button,
            new_scene_label,
            new_scene_label_visible: true,
            library_button: IconButton::new("costumeFromLibrary", 24.0, 24.0, false),
            paint_button: IconButton::new("paintCostume", 24.0, 24.0, false),
            import_button: IconButton::new("costumeFromComputer", 24.0, 24.0, false),
            camera_button: IconButton::new("costumeFromCamera", 24.0, 24.0, false),
            parent_attached: false,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            last_menu: None,
            last_media_library: None,
            save_needed_requests: 0,
            set_tab_requests: Vec::new(),
            camera_dialog_requests: 0,
            close_camera_dialog_requests: 0,
            add_costume_requests: 0,
            remove_child_requests: 0,
        };
        ip.add_new_scene_buttons();
        ip.add_list_frame();
        ip
    }

    /// 绑定当前查看对象（代替 `app.viewedObj()`）。
    pub fn set_viewed_obj(&mut self, obj: Option<ObjRef>) {
        self.viewed_obj = obj;
    }

    /// 对应 `refresh(param1=false)`：切换舞台/角色按钮可见性、列表高度并刷新媒体列表；
    /// `param1` 为 true 时跳过 `selectCostume()`。
    pub fn refresh(&mut self, param1: bool) {
        let is_stage = self
            .viewed_obj
            .as_ref()
            .map(|o| o.borrow().is_stage)
            .unwrap_or(false);
        self.add_costume_button.visible = !is_stage;
        self.new_scene_label_visible = is_stage;
        self.paint_button.visible = is_stage;
        self.library_button.visible = is_stage;
        self.camera_button.visible = is_stage;
        self.import_button.visible = is_stage;
        if is_stage {
            self.list_frame.y = 58.0;
            let h = self.h - self.list_frame.y;
            self.list_frame.set_width_height(COLUMN_WIDTH as f64, h);
        } else {
            self.list_frame.y = 24.0;
            let h = self.h - self.list_frame.y;
            self.list_frame.set_width_height(COLUMN_WIDTH as f64, h);
        }
        if let Some(obj) = self.viewed_obj.clone() {
            self.media_pane.viewed_obj = Some(obj);
        }
        self.media_pane.refresh();
        self.sync_list_frame();
        if !param1 {
            self.select_costume();
        }
    }

    /// 对应 `step()`：更新列表选中并刷新滚动条。
    pub fn step(&mut self) {
        self.media_pane.update_selection();
        self.sync_list_frame();
        self.list_frame.update_scrollbars();
    }

    /// 对应 `setWidthHeight(param1, param2)`：绘制背景/面板并布局。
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

    /// 对应私有 `fixlayout()`。
    pub fn fix_layout(&mut self) {
        self.add_costume_button.x = 7.0;
        self.add_costume_button.y = 7.0;
        self.new_scene_label.x = 7.0;
        self.new_scene_label.y = 7.0;
        let h = self.h;
        self.list_frame.set_width_height(COLUMN_WIDTH as f64, h - self.list_frame.y);
        self.list_frame.x = 1.0;
        self.list_frame.y = 24.0;
        let loc1 = (COLUMN_WIDTH + 13) as f64;
        let loc2 = self.w - loc1 - 15.0;
        self.name_field.set_width(loc2);
        self.name_field.x = loc1;
        self.name_field.y = 15.0;
        self.editor.set_width_height(loc2 as i32, (self.h - 57.0) as i32);
        self.editor.x = loc1;
        self.editor.y = 43.0;
        if self.parent_attached {
            self.refresh(false);
        }
    }

    /// 对应 `selectCostume()`。
    pub fn select_costume(&mut self) {
        self.media_pane.update_selection();
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let (costume, is_stage) = {
            let ob = obj.borrow();
            (ob.current_costume().cloned(), ob.is_stage)
        };
        if let Some(c) = costume {
            self.name_field.set_contents(&c.costume_name);
            self.editor.edit_costume(&c, is_stage);
        }
    }

    fn add_list_frame(&mut self) {
        let mut lf = ScrollFrame::new(false);
        self.media_pane = MediaPane::new(self.app.as_deref(), "costumes");
        let mut contents = self.media_pane.contents.clone();
        contents.color = css::TAB_COLOR;
        lf.set_contents(contents);
        lf.contents.color = css::TAB_COLOR;
        lf.allow_horizontal_scrollbar = false;
        self.list_frame = lf;
        self.sync_list_frame();
    }

    /// 把 `media_pane.contents` 同步到 `list_frame`（保持滚动区几何）。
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
        let new_name = self.name_field.contents().to_string();
        if let Some(c) = obj.borrow_mut().current_costume_mut() {
            c.costume_name = new_name;
        }
        self.media_pane.refresh();
        self.sync_list_frame();
    }

    fn add_new_scene_buttons(&mut self) {
        let loc1 = 8i32;
        let loc2 = 32i32;
        self.library_button = self.make_button("costumeFromLibrary", "landscape", loc1, loc2 + 1);
        self.paint_button = self.make_button("paintCostume", "paintbrush", loc1 + 23, loc2 - 1);
        self.import_button =
            self.make_button("costumeFromComputer", "import", loc1 + 44, loc2 - 2);
        self.camera_button = self.make_button("costumeFromCamera", "camera", loc1 + 72, loc2);
    }

    fn make_button(&self, action: &str, image: &str, x: i32, y: i32) -> IconButton {
        let mut b = IconButton::new(action, 24.0, 24.0, false);
        b.image_name = Some(image.to_string());
        b.is_momentary = true;
        b.x = x as f64;
        b.y = y as f64;
        b
    }

    /// 对应 `showNewCostumeMenu(button)`。
    pub fn show_new_costume_menu(&mut self, button: &IconButton) -> Menu {
        let mut m = Menu::new(None, 11_579_568, 28.0);
        m.min_width = 90.0;
        m.add_callback_item("Library", "costumeFromLibrary", true);
        m.add_callback_item("Paint", "paintCostume", true);
        m.add_callback_item("Import", "costumeFromComputer", true);
        m.add_callback_item("Camera", "costumeFromCamera", true);
        m.add_line();
        m.add_callback_item("Duplicate", "duplicateCostume", true);
        // localToGlobal(new Point(0, 0)) 近似按钮 x/y
        let loc3x = button.x;
        let loc3y = button.y;
        m.show_on_stage(
            480.0,
            360.0,
            0.0,
            0.0,
            loc3x - 1.0,
            loc3y + button.height - 2.0,
        );
        self.last_menu = Some(m.clone());
        m
    }

    /// 对应按钮/菜单动作分派（动作名见 `make_button` / `show_new_costume_menu`）。
    pub fn perform_action(&mut self, action: &str) -> bool {
        match action {
            "costumeFromLibrary" => self.costume_from_library(),
            "paintCostume" => self.paint_costume(),
            "costumeFromComputer" => self.costume_from_computer(),
            "costumeFromCamera" => self.costume_from_camera(),
            "duplicateCostume" => self.duplicate_costume(),
            _ => return false,
        }
        true
    }

    /// 对应私有 `paintCostume()`。
    pub fn paint_costume(&mut self) {
        let data = ScratchCostume::empty_svg();
        let c = ScratchCostume::new_svg("", &data, 0.0, 0.0);
        self.add_and_select_costume(c);
    }

    pub fn costume_from_computer(&mut self) {
        self.import_costume(true);
    }

    pub fn costume_from_library(&mut self) {
        self.import_costume(false);
    }

    /// 对应私有 `importCostume(fromComputer)`：创建/打开 MediaLibrary 并记录。
    fn import_costume(&mut self, from_computer: bool) {
        let is_stage = self
            .viewed_obj
            .as_ref()
            .map(|o| o.borrow().is_stage)
            .unwrap_or(false);
        let asset_type = if is_stage { "background" } else { "costume" };
        let mut lib = MediaLibrary::new(self.app.as_deref(), asset_type, None);
        if from_computer {
            lib.import_from_disk();
        } else {
            lib.open();
        }
        self.last_media_library = Some(lib);
    }

    /// 对应 `costumeFromCamera()` 的相机回调：把照片作为新造型加入当前对象。
    /// 舞台照片按 `480 / width` 等比缩放绘制到 480×360 位图（最近邻近似）。
    pub fn costume_from_camera(&mut self) {
        self.camera_dialog_requests += 1;
    }

    /// 相机对话框关闭后的照片保存回调（原版 `savePhotoAsCostume` 闭包）。
    pub fn save_photo_as_costume(&mut self, photo: BitmapData) {
        self.close_camera_dialog_requests += 1;
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let mut bmp = photo.clone();
        let is_stage = obj.borrow().is_stage;
        if is_stage {
            let scale = 480.0 / photo.width as f64;
            let mw = 480usize;
            let mh = 360usize;
            let mut out = BitmapData::new(mw as u32, mh as u32);
            for y in 0..mh {
                for x in 0..mw {
                    let sx = (x as f64 / scale).floor() as i64;
                    let sy = (y as f64 / scale).floor() as i64;
                    if sx >= 0
                        && sy >= 0
                        && (sx as u32) < photo.width
                        && (sy as u32) < photo.height
                    {
                        out.pixels[y * mw + x] = photo.pixels
                            [(sy as u32 * photo.width + sx as u32) as usize];
                    }
                }
            }
            bmp = out;
        }
        let bh = bmp.height as f64;
        let bw = bmp.width as f64;
        let c = ScratchCostume::new_bitmap("photo1", bmp, bw / 2.0, bh / 2.0);
        self.add_and_select_costume(c);
    }

    /// 对应私有 `duplicateCostume()`：经 `Scratch.app.addCostume` 添加副本
    /// （命名去重 → 加入 viewedObj.costumes → showCostumeNamed → setSaveNeeded →
    /// setTab("images")）。
    pub fn duplicate_costume(&mut self) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let Some(cur) = obj.borrow().current_costume().cloned() else {
            return;
        };
        let mut dup = cur.duplicate();
        dup.costume_name = obj.borrow().unused_costume_name(&dup.costume_name);
        let name = dup.costume_name.clone();
        {
            let mut ob = obj.borrow_mut();
            ob.costumes.push(dup);
            ob.show_costume_named(&name);
        }
        self.add_costume_requests += 1;
        self.save_needed_requests += 1;
        self.set_tab_requests.push("images".to_string());
        self.refresh(false);
    }

    /// 对应私有 `addAndSelectCostume(costume)`。
    pub fn add_and_select_costume(&mut self, mut costume: ScratchCostume) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        costume.costume_name = obj.borrow().unused_costume_name(&costume.costume_name);
        let idx = {
            let mut ob = obj.borrow_mut();
            ob.costumes.push(costume);
            (ob.costumes.len() - 1) as f64
        };
        let _ = idx;
        obj.borrow_mut().show_costume(idx);
        self.add_costume_requests += 1;
        self.save_needed_requests += 1;
        self.refresh(false);
    }

    /// 原版静态 `strings()`。
    pub fn strings() -> [&'static str; 3] {
        ["New scene", "New costume", "photo1"]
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
    fn constructor_buttons_visibility_layout_and_refresh() {
        let ip = ImagesPart::new(None);
        assert_eq!(ip.add_costume_button.label.as_ref().unwrap().text, "New costume");
        assert!(ip.add_costume_button.is_momentary);
        assert!(ip.add_costume_button.label.as_ref().unwrap().has_arrow);
        assert_eq!(ip.new_scene_label.text, "New scene:");
        assert!(ip.new_scene_label.format.bold);
        assert_eq!(ip.new_scene_label.format.size, 12.0);
        // 四个场景按钮位置固定
        assert_eq!((ip.library_button.x, ip.library_button.y), (8.0, 33.0));
        assert_eq!((ip.paint_button.x, ip.paint_button.y), (31.0, 31.0));
        assert_eq!((ip.import_button.x, ip.import_button.y), (52.0, 30.0));
        assert_eq!((ip.camera_button.x, ip.camera_button.y), (80.0, 32.0));
        assert!(ip.list_frame.allow_horizontal_scrollbar == false);
    }

    #[test]
    fn refresh_for_stage_and_sprite_select_name_editor() {
        let mut ip = ImagesPart::new(None);
        ip.set_width_height(480, 360);
        let obj = ScratchObj::new_sprite("Sprite1");
        {
            let mut ob = obj.borrow_mut();
            let c = &mut ob.costumes[0];
            c.costume_name = "costumeA".to_string();
        }
        ip.set_viewed_obj(Some(obj.clone()));
        ip.parent_attached = true;
        ip.refresh(false);
        // 角色视图：显示 New costume，隐藏 New scene 和四个场景按钮
        assert!(ip.add_costume_button.visible);
        assert!(!ip.new_scene_label_visible);
        assert!(!ip.library_button.visible);
        assert!(!ip.paint_button.visible);
        assert!(!ip.import_button.visible);
        assert!(!ip.camera_button.visible);
        assert_eq!(ip.list_frame.y, 24.0);
        assert_eq!(ip.name_field.contents(), "costumeA");
        assert_eq!(ip.name_field.x, 119.0);
        assert_eq!(ip.name_field.y, 15.0);
        assert_eq!(ip.editor.x, 119.0);
        assert_eq!(ip.editor.y, 43.0);
        assert_eq!(ip.media_pane.items.len(), 1);
        assert!(ip.media_pane.items[0].is_highlighted());

        // 改名
        ip.name_field.set_contents("costumeB");
        ip.name_changed();
        assert_eq!(obj.borrow().costumes[0].costume_name, "costumeB");
        assert_eq!(ip.media_pane.items[0].label.text, "costumeB");

        // 舞台视图：显示 New scene + 四按钮，隐藏 New costume，列表 y=58
        let stage = ScratchObj::new_stage();
        ip.set_viewed_obj(Some(stage.clone()));
        ip.refresh(false);
        assert!(!ip.add_costume_button.visible);
        assert!(ip.new_scene_label_visible);
        assert!(ip.library_button.visible);
        assert!(ip.paint_button.visible);
        assert!(ip.import_button.visible);
        assert!(ip.camera_button.visible);
        assert_eq!(ip.list_frame.y, 58.0);
        assert_eq!(ip.media_pane.items.len(), 1);
        assert_eq!(ip.name_field.contents(), "scene1");
        // refresh(true) 跳过 selectCostume
        ip.name_field.set_contents("changed");
        ip.refresh(true);
        assert_eq!(ip.name_field.contents(), "changed");
        ip.step();
    }

    #[test]
    fn menu_paint_duplicate_import_camera_and_strings() {
        let mut ip = ImagesPart::new(None);
        ip.set_width_height(480, 360);
        let obj = ScratchObj::new_sprite("Sprite1");
        ip.set_viewed_obj(Some(obj.clone()));
        ip.refresh(false);
        let btn = ip.add_costume_button.clone();
        let m = ip.show_new_costume_menu(&btn);
        // 5 项 + 1 分隔线 = 6
        assert_eq!(m.all_items.len(), 6);
        assert_eq!(m.min_width, 90.0);
        assert_eq!(m.color, 11_579_568);
        assert_eq!(m.x, (btn.x - 1.0).max(0.0));
        assert!(m.y > 0.0);

        // Paint 添加空 SVG 造型并选中
        assert!(ip.perform_action("paintCostume"));
        assert_eq!(obj.borrow().costumes.len(), 2);
        assert_eq!(obj.borrow().current_costume_index, 1.0);

        // Duplicate 复制当前造型，走 app.addCostume 路径
        let cur_name = obj.borrow().current_costume().unwrap().costume_name.clone();
        assert!(ip.perform_action("duplicateCostume"));
        assert_eq!(obj.borrow().costumes.len(), 3);
        assert!(!obj.borrow().costumes[2].costume_name.is_empty());
        assert_ne!(obj.borrow().costumes[2].costume_name, cur_name);
        assert_eq!(ip.save_needed_requests, 2); // paint + duplicate
        assert!(ip.set_tab_requests.contains(&"images".to_string()));

        // Library 导入打开 MediaLibrary
        assert!(ip.perform_action("costumeFromLibrary"));
        let lib = ip.last_media_library.as_ref().unwrap();
        assert_eq!(lib.asset_type, "costume");
        // Computer 导入：assetType sprite? 当前是 sprite viewedObj -> costume
        assert!(ip.perform_action("costumeFromComputer"));
        let lib2 = ip.last_media_library.as_ref().unwrap();
        assert_eq!(lib2.import_from_disk_calls, 1);
        // Camera 记录请求并用回调照片添加造型
        assert!(ip.perform_action("costumeFromCamera"));
        assert_eq!(ip.camera_dialog_requests, 1);
        let photo = BitmapData::new(12, 8);
        ip.save_photo_as_costume(photo);
        assert_eq!(ip.close_camera_dialog_requests, 1);
        assert!(obj
            .borrow()
            .costumes
            .iter()
            .any(|c| c.costume_name.starts_with("photo1")));

        // Stage 照片缩放为 480x360
        let stage = ScratchObj::new_stage();
        ip.set_viewed_obj(Some(stage.clone()));
        ip.refresh(false);
        let mut photo = BitmapData::new(120, 90);
        for (i, p) in photo.pixels.iter_mut().enumerate() {
            *p = i as u32;
        }
        ip.save_photo_as_costume(photo);
        let added = stage.borrow().costumes.last().cloned().unwrap();
        assert_eq!(added.bitmap.as_ref().unwrap().width, 480);
        assert_eq!(added.bitmap.as_ref().unwrap().height, 360);

        assert_eq!(
            ImagesPart::strings(),
            ["New scene", "New costume", "photo1"]
        );
    }
}
