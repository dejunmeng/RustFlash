//! `ui/SpriteThumbnail.as` 的 Rust 移植。
//!
//! 角色列表中的缩略图卡片（73×73 框 + 68×51 缩略图 + 名称 + 详情按钮）。
//! 支持选中框、高亮框、脚本数信息浮层、拖拽生成 `MediaInfo`、接收积木拖入、
//! 点击切换角色以及菜单/工具动作。
//!
//! # 与 AS3 的差异
//! - `app` 的 `flashSprite/selectSprite/updateSpriteLibrary` 调用改为计数；
//! - `Resources.createBmp("sprhighlighted"/"hatshape")` 缺失：高亮框用占位
//!   透明位图，信息浮层的帽子形状用占位尺寸 24×18；
//! - 缩略图使用 `ScratchCostume::thumbnail`（最近邻缩放近似）；
//! - `menu()` 中 `ScratchSprite.menu()` 的条目展开为同样的动作名回调。

use crate::blocks::block::BlockRef;
use crate::css;
use crate::flash::BitmapData;
use crate::scratch::obj::ObjRef;
use crate::translation::Translator;
use crate::ui::media::media_info::MediaInfo;
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};
use crate::uiwidgets::{IconButton, Menu};
use crate::watchers::{approx_text_height, approx_text_width};

#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailSelectedDraw {
    pub line_width: f64,
    pub line_color: i32,
    pub line_alpha: f64,
    pub fill_color: i32,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub cleared: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailGlowFilter {
    pub color: i32,
    pub strength: f64,
    pub blur_x: f64,
    pub blur_y: f64,
    pub knockout: bool,
}

#[derive(Clone, Debug)]
pub struct InfoSprite {
    pub hat_x: f64,
    pub hat_y: f64,
    pub hat_width: f64,
    pub hat_height: f64,
    pub label: UIPartLabel,
    pub label_x: f64,
    pub label_y: f64,
    pub label_text_width: f64,
}

const PLACEHOLDER_HAT_W: f64 = 24.0;
const PLACEHOLDER_HAT_H: f64 = 18.0;
const HIGHLIGHT_PLACEHOLDER_SIZE: u32 = 73;

pub struct SpriteThumbnail {
    pub frame_w: i32,
    pub frame_h: i32,
    pub thumbnail_w: i32,
    pub thumbnail_h: i32,
    pub target_obj: ObjRef,
    /// 对应 AS3 `targetObj != null`（`new SpriteThumbnail(null, app)` 时为 false）。
    pub attached: bool,
    pub app: Option<String>,
    pub thumbnail: Option<BitmapData>,
    pub thumbnail_x: f64,
    pub thumbnail_y: f64,
    pub label: UIPartLabel,
    pub label_text_width: f64,
    pub selected_frame: ThumbnailSelectedDraw,
    pub selected_frame_visible: bool,
    pub highlight_frame: Option<BitmapData>,
    pub info_sprite: Option<InfoSprite>,
    pub details_button: IconButton,
    pub last_src_img: Option<usize>,
    pub last_name: String,
    pub glow_filter: ThumbnailGlowFilter,
    pub x: f64,
    pub y: f64,
    /// 宿主可设置当前查看对象，用于判断拖入积木是否来自当前角色。
    pub viewed_obj: Option<ObjRef>,
    pub flash_sprite_requests: u32,
    pub select_sprite_requests: u32,
    pub duplicate_sprite_requests: u32,
    pub delete_sprite_requests: u32,
    pub show_details_requests: u32,
    pub block_drop_duplicates: u32,
}

impl SpriteThumbnail {
    /// 对应 `new SpriteThumbnail(null, app)`：未挂接目标对象，直到 `setTarget`。
    pub fn new_unattached(app: Option<&str>) -> Self {
        let dummy = crate::scratch::ScratchObj::new_stage();
        Self::new_inner(Some(dummy), app)
    }

    /// 对应 `new SpriteThumbnail(targetObj, app)`。
    pub fn new(target_obj: ObjRef, app: Option<&str>) -> Self {
        Self::new_inner(Some(target_obj), app)
    }

    fn new_inner(target_obj: Option<ObjRef>, app: Option<&str>) -> Self {
        let attached = target_obj.is_some();
        let target_obj = target_obj.unwrap_or_else(|| crate::scratch::ScratchObj::new_stage());
        let label_fmt = css::thumbnail_format();
        let mut label = UIPart::make_label("", &label_fmt, 0.0, 0.0);
        label.width = 73.0;
        let mut details = IconButton::new("spriteInfo", 24.0, 24.0, false);
        details.x = -2.0;
        details.y = -2.0;
        details.is_momentary = true;
        details.visible = false;
        let mut st = Self {
            frame_w: 73,
            frame_h: 73,
            thumbnail_w: 68,
            thumbnail_h: 51,
            target_obj,
            attached,
            app: app.map(|s| s.to_string()),
            thumbnail: None,
            thumbnail_x: 3.0,
            thumbnail_y: 3.0,
            label,
            label_text_width: 0.0,
            selected_frame: ThumbnailSelectedDraw {
                line_width: 3.0,
                line_color: css::OVER_COLOR,
                line_alpha: 1.0,
                fill_color: css::ITEM_SELECTED_COLOR,
                width: 73.0,
                height: 73.0,
                radius: 12.0,
                cleared: true,
            },
            selected_frame_visible: false,
            highlight_frame: None,
            info_sprite: None,
            details_button: details,
            last_src_img: None,
            last_name: String::new(),
            glow_filter: ThumbnailGlowFilter {
                color: css::ON_COLOR,
                strength: 1.0,
                blur_x: 2.0,
                blur_y: 2.0,
                knockout: false,
            },
            x: 0.0,
            y: 0.0,
            viewed_obj: None,
            flash_sprite_requests: 0,
            select_sprite_requests: 0,
            duplicate_sprite_requests: 0,
            delete_sprite_requests: 0,
            show_details_requests: 0,
            block_drop_duplicates: 0,
        };
        st.add_selected_frame();
        st.add_details_button();
        if attached {
            st.update_thumbnail();
        }
        st
    }

    fn add_details_button(&mut self) {
        // 已在构造函数初始化；保留方法语义（按钮创建于 addSelectedFrame 之后）。
        self.details_button.visible = false;
        self.details_button.x = -2.0;
        self.details_button.y = -2.0;
        self.details_button.is_momentary = true;
    }

    fn add_selected_frame(&mut self) {
        self.selected_frame = ThumbnailSelectedDraw {
            line_width: 3.0,
            line_color: css::OVER_COLOR,
            line_alpha: 1.0,
            fill_color: css::ITEM_SELECTED_COLOR,
            width: self.frame_w as f64,
            height: self.frame_h as f64,
            radius: 12.0,
            cleared: true,
        };
        self.selected_frame_visible = false;
    }

    pub fn set_target(&mut self, target_obj: ObjRef) {
        self.target_obj = target_obj;
        self.attached = true;
        self.update_thumbnail();
    }

    /// 对应 `select(param1)`：选中框与详情按钮联动（Stage 不显示详情按钮）。
    pub fn select(&mut self, selected: bool) {
        if self.selected_frame_visible == selected {
            return;
        }
        self.selected_frame_visible = selected;
        let is_stage = self.target_obj.borrow().is_stage;
        self.details_button.visible = selected && !is_stage;
    }

    pub fn show_highlight(&mut self, show: bool) {
        if self.highlight_frame.is_some() {
            self.highlight_frame = None;
        }
        if show {
            // Resources.createBmp("sprhighlighted") 缺资源：73×73 透明占位
            self.highlight_frame = Some(BitmapData::new(
                HIGHLIGHT_PLACEHOLDER_SIZE,
                HIGHLIGHT_PLACEHOLDER_SIZE,
            ));
        }
    }

    pub fn show_info(&mut self, show: bool) {
        if self.info_sprite.is_some() {
            self.info_sprite = None;
        }
        if show {
            self.info_sprite = Some(self.make_info_sprite());
        }
    }

    /// 对应 `makeInfoSprite()`：帽子形状（居中 x、y=20）上叠加脚本数量标签。
    pub fn make_info_sprite(&self) -> InfoSprite {
        let hat_x = (self.frame_w as f64 - PLACEHOLDER_HAT_W) / 2.0;
        let hat_y = 20.0;
        let scripts_len = self.target_obj.borrow().scripts.len();
        let fmt = css::normal_text_format();
        let text = scripts_len.to_string();
        let tw = approx_text_width(&text, fmt.size as i32, fmt.bold) as f64;
        let th = approx_text_height(fmt.size as i32) as f64;
        let mut label = UIPart::make_label(&text, &fmt, 0.0, 0.0);
        let label_x = hat_x + 20.0 - tw / 2.0;
        let label_y = hat_y + 4.0;
        label.x = label_x;
        label.y = label_y;
        label.width = tw;
        label.height = th;
        InfoSprite {
            hat_x,
            hat_y,
            hat_width: PLACEHOLDER_HAT_W,
            hat_height: PLACEHOLDER_HAT_H,
            label,
            label_x,
            label_y,
            label_text_width: tw,
        }
    }

    /// 对应 `updateThumbnail()`：更新名称；若造型对象未变化则跳过缩略图重绘。
    pub fn update_thumbnail(&mut self) {
        if !self.attached {
            return;
        }
        self.update_name();
        let ptr_opt = {
            let ob = self.target_obj.borrow();
            if ob.costumes.is_empty() {
                None
            } else {
                // 用当前造型的地址作为原版 img.getChildAt(0) 身份近似
                ob.current_costume().map(|c| c as *const _ as usize)
            }
        };
        let Some(ptr) = ptr_opt else {
            return;
        };
        if self.last_src_img == Some(ptr) {
            return;
        }
        let bm = {
            let ob = self.target_obj.borrow();
            ob.current_costume().map(|c| {
                c.thumbnail(
                    self.thumbnail_w as u32,
                    self.thumbnail_h as u32,
                    ob.is_stage,
                )
            })
        };
        if let Some(bm) = bm {
            self.thumbnail = Some(bm);
        }
        self.last_src_img = Some(ptr);
    }

    fn update_name(&mut self) {
        let (is_stage, obj_name) = {
            let ob = self.target_obj.borrow();
            (ob.is_stage, ob.obj_name.clone())
        };
        let mut s = if is_stage {
            Translator::map("Stage")
        } else {
            obj_name
        };
        if s == self.last_name {
            return;
        }
        self.last_name = s.clone();
        let fmt_size = self.label.format.size as i32;
        let bold = self.label.format.bold;
        self.label.text = s.clone();
        let mut tw = approx_text_width(&s, fmt_size, bold) as f64;
        while tw > 60.0 && !s.is_empty() {
            s.pop();
            self.label.text = format!("{}…", s);
            tw = approx_text_width(&self.label.text, fmt_size, bold) as f64;
        }
        self.label_text_width = tw;
        self.label.x = (self.frame_w as f64 - tw) / 2.0;
        self.label.y = 57.0;
    }

    /// 对应 `objToGrab(event)`：Stage 返回 null；否则返回移除删除按钮的 `MediaInfo`。
    pub fn obj_to_grab(&self) -> Option<MediaInfo> {
        if self.target_obj.borrow().is_stage {
            return None;
        }
        let mut mi = MediaInfo::from_sprite(None, self.target_obj.clone());
        mi.remove_delete_button();
        Some(mi)
    }

    /// 对应 `handleDrop(param1)`：非当前角色时把积木深拷贝加入目标角色脚本；
    /// 原版恒返回 false（无论成功/忽略）。
    pub fn handle_drop(&mut self, dropped: Option<BlockRef>) -> bool {
        let Some(block) = dropped else {
            return false;
        };
        if let Some(viewed) = &self.viewed_obj {
            if std::rc::Rc::ptr_eq(viewed, &self.target_obj) {
                return false;
            }
        }
        block.borrow_mut().restore_original_position();
        let dup = block.borrow().duplicate(false);
        self.target_obj.borrow_mut().scripts.push(dup);
        self.block_drop_duplicates += 1;
        false
    }

    /// 对应 `click(event)`：非 Stage 请求切换舞台角色；然后请求选中该角色。
    pub fn click(&mut self) {
        let is_stage = self.target_obj.borrow().is_stage;
        if !is_stage {
            self.flash_sprite_requests += 1;
        }
        self.select_sprite_requests += 1;
    }

    /// 对应 `menu()`：Stage 返回 None；否则角色菜单 + hide/show。
    pub fn menu(&mut self) -> Option<Menu> {
        if self.target_obj.borrow().is_stage {
            return None;
        }
        let visible = self.target_obj.borrow().visible;
        let mut m = Menu::with_defaults(None);
        m.add_callback_item("duplicate", "duplicate", true);
        m.add_callback_item("delete", "delete", true);
        m.add_line();
        m.add_callback_item("save to server", "saveToServer", true);
        m.add_callback_item("save to local file", "saveToLocalFile", true);
        m.add_line();
        if visible {
            m.add_callback_item("hide", "hide", true);
        } else {
            m.add_callback_item("show", "show", true);
        }
        Some(m)
    }

    /// 执行 `menu()` 中的隐藏/显示项（对应闭包 `targetObj.visible = false/true`）。
    pub fn perform_menu_action(&mut self, action: &str) -> bool {
        match action {
            "hide" => {
                self.target_obj.borrow_mut().visible = false;
                true
            }
            "show" => {
                self.target_obj.borrow_mut().visible = true;
                true
            }
            "duplicate" => {
                self.duplicate_sprite_requests += 1;
                true
            }
            "delete" => {
                self.delete_sprite_requests += 1;
                true
            }
            _ => false,
        }
    }

    /// 对应 `handleTool(tool)`：copy → 复制角色；cut → 删除角色。
    pub fn handle_tool(&mut self, tool: &str) {
        if self.target_obj.borrow().is_stage {
            return;
        }
        if tool == "copy" {
            self.duplicate_sprite_requests += 1;
        }
        if tool == "cut" {
            self.delete_sprite_requests += 1;
        }
    }

    /// 对应私有 `showSpriteDetails`：通知父 `LibraryPart` 打开角色详情。
    pub fn show_sprite_details(&mut self) {
        self.show_details_requests += 1;
    }

    pub fn right(&self) -> f64 {
        self.x + self.frame_w as f64
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.frame_h as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block::Block;
    use crate::scratch::obj::ScratchObj;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn constructor_name_truncation_select_highlight_and_info() {
        let obj = ScratchObj::new_sprite("A very very very long sprite name");
        let mut st = SpriteThumbnail::new(obj.clone(), None);
        assert_eq!(st.thumbnail.as_ref().unwrap().width, 68);
        assert_eq!(st.thumbnail.as_ref().unwrap().height, 51);
        assert!(st.label.text.starts_with("A very"));
        assert!(st.label.text.ends_with('…'));
        assert!(st.label_text_width <= 60.0);
        assert_eq!(st.label.y, 57.0);
        assert_eq!(st.glow_filter.color, css::ON_COLOR);
        assert_eq!(st.glow_filter.blur_x, 2.0);
        assert!(!st.selected_frame_visible);
        assert!(!st.details_button.visible);
        st.select(true);
        assert!(st.selected_frame_visible);
        assert!(st.details_button.visible);
        st.select(true); // 已相同直接返回
        assert!(st.details_button.visible);
        st.select(false);
        assert!(!st.details_button.visible);

        st.show_highlight(true);
        assert!(st.highlight_frame.is_some());
        st.show_highlight(false);
        assert!(st.highlight_frame.is_none());

        {
            let mut ob = obj.borrow_mut();
            let mut b = Block::new("move %n", " ", 0x4A6CD4, "forward:");
            b.set_base_size(70, 22);
            ob.scripts = vec![Rc::new(RefCell::new(b))];
        }
        st.show_info(true);
        let info = st.info_sprite.as_ref().unwrap();
        assert_eq!(info.label.text, "1");
        assert_eq!(info.hat_y, 20.0);
        assert_eq!(info.label_y, 24.0);
        assert_eq!(info.label_x, info.hat_x + 20.0 - info.label_text_width / 2.0);
        st.show_info(false);
        assert!(st.info_sprite.is_none());

        // stage
        let stage = ScratchObj::new_stage();
        let st_stage = SpriteThumbnail::new(stage.clone(), None);
        assert_eq!(st_stage.label.text, "Stage");
        assert!(st_stage.obj_to_grab().is_none());
        assert!(!st_stage.details_button.visible);
    }

    #[test]
    fn grab_drop_click_menu_tool_and_stage() {
        let obj = ScratchObj::new_sprite("Sprite1");
        let mut st = SpriteThumbnail::new(obj.clone(), None);
        let grab = st.obj_to_grab().unwrap();
        assert_eq!(grab.label.text, "Sprite1");
        assert!(grab.delete_button.is_none());

        // 从其它角色拖入积木 -> 复制加入目标脚本且返回 false
        let mut b = Block::new("say %s", " ", 0x4A6CD4, "say:");
        b.set_base_size(70, 22);
        let b = Rc::new(RefCell::new(b));
        st.viewed_obj = Some(ScratchObj::new_sprite("Other"));
        assert!(!st.handle_drop(Some(b.clone())));
        assert_eq!(obj.borrow().scripts.len(), 1);
        assert_eq!(st.block_drop_duplicates, 1);
        // 拖入同一积木但来自当前角色 -> 忽略
        st.viewed_obj = Some(obj.clone());
        assert!(!st.handle_drop(Some(b.clone())));
        assert_eq!(obj.borrow().scripts.len(), 1);
        assert!(!st.handle_drop(None));

        st.click();
        assert_eq!(st.flash_sprite_requests, 1);
        assert_eq!(st.select_sprite_requests, 1);

        let m = st.menu().unwrap();
        // 4 个角色条目 + 2 条分隔线 + hide = 7 项
        assert_eq!(m.all_items.len(), 7);
        assert_eq!(m.all_items[6].label, "hide");
        assert!(st.perform_menu_action("hide"));
        assert!(!obj.borrow().visible);
        let m2 = st.menu().unwrap();
        assert_eq!(m2.all_items[6].label, "show");
        assert!(st.perform_menu_action("show"));
        assert!(obj.borrow().visible);

        st.handle_tool("copy");
        st.handle_tool("cut");
        assert_eq!(st.duplicate_sprite_requests, 1);
        assert_eq!(st.delete_sprite_requests, 1);
        st.show_sprite_details();
        assert_eq!(st.show_details_requests, 1);

        // Stage: 无菜单、点击不请求 flash
        let stage = ScratchObj::new_stage();
        let mut sst = SpriteThumbnail::new(stage.clone(), None);
        assert!(sst.menu().is_none());
        sst.click();
        assert_eq!(sst.flash_sprite_requests, 0);
        assert_eq!(sst.select_sprite_requests, 1);
        sst.handle_tool("copy");
        assert_eq!(sst.duplicate_sprite_requests, 0);
    }
}
