//! `ui/parts/SpriteInfoPart.as` 的 Rust 移植。
//!
//! 角色详情面板：返回按钮、名称 EditableLabel、80×80 造型缩略图、
//! x/y/方向读数、方向轮盘（`dirWheel`，可拖动设定朝向）、旋转方式
//! （360°/左右翻转/不旋转）单选按钮与可拖动锁定按钮。全尺寸与紧凑
//! （舞台收缩时）两套布局。
//!
//! # 与 AS3 的差异
//! - 原版 `app.viewedObj()` 直接读写 `ScratchSprite`；这里用 `viewed_obj:
//!   Option<ObjRef>` 并在 `SpriteData` 上操作。`stageIsContracted` 由宿主设置。
//! - 无 Flash 显示树：`dirWheel` 的 `Graphics`（透明命中圆、外环、指针）
//!   记录在 [`DirWheelDraw`]；`localToGlobal` 以 `dir_wheel_x/y` 近似。
//! - 关闭按钮回调原版调用 `parent(LibraryPart).showSpriteDetails(false)`；
//!   这里记录 `show_sprite_details_requests`。
//! - 无 `Bitmap`/`BitmapData.bitmapData` 变化事件：缩略图用当前造型指针地址
//!   近似 `img.getChildAt(0)` 身份（与 `SpriteThumbnail` 相同做法），调用
//!   `ScratchCostume::thumbnail(80, 80, is_stage)`。
//! - 位图按钮（backarrow/rotate360/flip/norotation/unlocked）尺寸占位 24×24，
//!   单选按钮 `is_radio_button=true`。

use crate::css;
use crate::flash::BitmapData;
use crate::scratch::ObjRef;
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};
use crate::uiwidgets::{EditableLabel, IconButton};
use crate::watchers::approx_text_width;

pub const READOUT_COLOR: i32 = 10_922_155;
pub const ROTATE_BUTTON_PLACEHOLDER_W: f64 = 24.0;
pub const ROTATE_BUTTON_PLACEHOLDER_H: f64 = 24.0;
pub const DIR_WHEEL_OUTER_RADIUS: f64 = 16.0;
pub const DIR_WHEEL_INNER_RADIUS: f64 = 8.0;
pub const DIR_WHEEL_NEEDLE_LENGTH: f64 = 11.0;
pub const DIR_WHEEL_STROKE_COLOR: i32 = 13_684_944;
pub const DIR_WHEEL_NEEDLE_COLOR: i32 = 24_704;

#[derive(Clone, Debug, PartialEq)]
pub struct DirWheelDraw {
    pub outer_radius: f64,
    pub outer_fill_color: i32,
    pub outer_fill_alpha: f64,
    pub inner_radius: f64,
    pub stroke_color: i32,
    pub stroke_width: f64,
    pub needle_color: i32,
    pub needle_width: f64,
    pub needle_end_x: f64,
    pub needle_end_y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpriteInfoShape {
    pub fill_color: i32,
    pub rect: Option<(f64, f64, f64, f64)>,
    pub cleared: bool,
}

pub struct SpriteInfoPart {
    pub app: Option<String>,
    pub readout_label_format: css::TextFormatSpec,
    pub readout_format: css::TextFormatSpec,
    pub shape: SpriteInfoShape,
    pub close_button: IconButton,
    pub thumbnail: Option<BitmapData>,
    pub thumbnail_width: f64,
    pub thumbnail_height: f64,
    pub thumbnail_x: f64,
    pub thumbnail_y: f64,
    pub sprite_name: EditableLabel,
    pub x_readout_label: UIPartLabel,
    pub y_readout_label: UIPartLabel,
    pub x_readout: UIPartLabel,
    pub y_readout: UIPartLabel,
    pub dir_readout: UIPartLabel,
    pub dir_wheel: Option<DirWheelDraw>,
    pub dir_wheel_x: f64,
    pub dir_wheel_y: f64,
    pub lock_button: IconButton,
    pub rotation_buttons: Vec<IconButton>,
    pub last_x: f64,
    pub last_y: f64,
    pub last_direction: f64,
    pub last_src_img: Option<usize>,
    pub viewed_obj: Option<ObjRef>,
    pub stage_is_contracted: bool,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    /// 显示对象 `visible`（原版 `spriteDetails.visible`）。
    pub visible: bool,
    // 副作用
    pub close_requests: u32,
    pub show_sprite_details_requests: Vec<bool>,
    pub drag_client_requests: u32,
}

impl SpriteInfoPart {
    /// 对应 `new SpriteInfoPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let readout_label_format =
            css::TextFormatSpec::new(css::FONT, 12.0, READOUT_COLOR, true);
        let readout_format = css::TextFormatSpec::new(css::FONT, 12.0, READOUT_COLOR, false);

        let mut close_button = IconButton::new("backarrow", 24.0, 24.0, false);
        close_button.image_name = Some("backarrow".to_string());
        close_button.is_momentary = true;
        let sprite_name = EditableLabel::new(Some("nameChanged"), None);
        let x_readout_label = UIPart::make_label("x:", &readout_label_format, 0.0, 0.0);
        let x_readout = UIPart::make_label("-888", &readout_format, 0.0, 0.0);
        let y_readout_label = UIPart::make_label("y:", &readout_label_format, 0.0, 0.0);
        let y_readout = UIPart::make_label("-888", &readout_format, 0.0, 0.0);
        let dir_readout = UIPart::make_label("-179", &readout_format, 0.0, 0.0);

        let make_rot = |action: &str, image: &str| {
            let mut b = IconButton::new(
                action,
                ROTATE_BUTTON_PLACEHOLDER_W,
                ROTATE_BUTTON_PLACEHOLDER_H,
                true,
            );
            b.image_name = Some(image.to_string());
            b
        };
        let rotation_buttons = vec![
            make_rot("rotate360", "rotate360"),
            make_rot("flip", "flip"),
            make_rot("norotation", "norotation"),
        ];
        let mut lock_button = IconButton::new("toggleLock", 24.0, 24.0, false);
        lock_button.image_name = Some("unlocked".to_string());

        let mut sp = Self {
            app: app.map(|s| s.to_string()),
            readout_label_format,
            readout_format,
            shape: SpriteInfoShape {
                fill_color: css::WHITE,
                rect: None,
                cleared: false,
            },
            close_button,
            thumbnail: None,
            thumbnail_width: 0.0,
            thumbnail_height: 0.0,
            thumbnail_x: 0.0,
            thumbnail_y: 0.0,
            sprite_name,
            x_readout_label,
            y_readout_label,
            x_readout,
            y_readout,
            dir_readout,
            dir_wheel: None,
            dir_wheel_x: 0.0,
            dir_wheel_y: 0.0,
            lock_button,
            rotation_buttons,
            last_x: 0.0,
            last_y: 0.0,
            last_direction: 0.0,
            last_src_img: None,
            viewed_obj: None,
            stage_is_contracted: false,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            visible: true,
            close_requests: 0,
            show_sprite_details_requests: Vec::new(),
            drag_client_requests: 0,
        };
        sp.sprite_name.set_width(200.0);
        sp
    }

    /// 对应 `setWidthHeight(w, h)`：白色背景矩形。
    pub fn set_width_height(&mut self, param1: i32, param2: i32) {
        self.w = param1 as f64;
        self.h = param2 as f64;
        self.shape = SpriteInfoShape {
            fill_color: css::WHITE,
            rect: Some((0.0, 0.0, param1 as f64, param2 as f64)),
            cleared: true,
        };
    }

    /// 对应 `step()`。
    pub fn step(&mut self) {
        self.update_sprite_info();
    }

    /// 对应 `refresh()`。
    pub fn refresh(&mut self) {
        let name = self
            .viewed_obj
            .as_ref()
            .map(|o| o.borrow().obj_name.clone())
            .unwrap_or_default();
        self.sprite_name.set_contents(&name);
        self.update_rotation_style();
        self.update_sprite_info();
        if self.stage_is_contracted {
            self.layout_compact();
        } else {
            self.layout_fullsize();
        }
    }

    /// 对应私有 `layoutFullsize()`（不调用 setWidthHeight）。
    pub fn layout_fullsize(&mut self) {
        self.close_button.x = 5.0;
        self.close_button.y = 5.0;
        self.thumbnail_x = 50.0;
        self.thumbnail_y = 8.0;
        let loc1 = 170.0f64;
        self.sprite_name.set_width(228.0);
        self.sprite_name.x = loc1;
        self.sprite_name.y = 5.0;
        let mut loc2 = self.sprite_name.y + self.sprite_name.height + 9.0;
        self.x_readout_label.x = loc1;
        self.x_readout_label.y = loc2;
        self.x_readout.x = self.x_readout_label.x + 18.0;
        self.x_readout.y = loc2;
        self.y_readout_label.x = loc1 + 50.0;
        self.y_readout_label.y = loc2;
        self.y_readout.x = self.y_readout_label.x + 18.0;
        self.y_readout.y = loc2;
        self.lock_button.x = loc1 + 163.0;
        self.lock_button.y = loc2 - 1.0;
        loc2 += 25.0;
        self.rotation_buttons[0].x = loc1;
        self.rotation_buttons[1].x = loc1 + 33.0;
        self.rotation_buttons[2].x = loc1 + 65.0;
        for b in self.rotation_buttons.iter_mut() {
            b.y = loc2;
        }
        self.dir_wheel_x = loc1 + 170.0;
        self.dir_wheel_y = loc2 + 10.0;
        self.dir_readout.x = self.dir_wheel_x + 15.0;
        self.dir_readout.y = loc2;
    }

    /// 对应私有 `layoutCompact()`。
    pub fn layout_compact(&mut self) {
        self.close_button.x = 5.0;
        self.close_button.y = 5.0;
        self.sprite_name.set_width(130.0);
        self.sprite_name.x = 28.0;
        self.sprite_name.y = 5.0;
        let loc1 = 6.0f64;
        self.thumbnail_x = (self.w - self.thumbnail_width) / 2.0 + 3.0;
        self.thumbnail_y = self.sprite_name.y + self.sprite_name.height + 10.0;
        let mut loc2 = 125.0f64;
        self.x_readout_label.x = loc1;
        self.x_readout_label.y = loc2;
        self.x_readout.x = loc1 + 18.0;
        self.x_readout.y = loc2;
        self.y_readout_label.x = loc1 + 49.0;
        self.y_readout_label.y = loc2;
        self.y_readout.x = self.y_readout_label.x + 18.0;
        self.y_readout.y = loc2;
        self.lock_button.x = loc1 + 103.0;
        self.lock_button.y = loc2 - 1.0;
        loc2 += 22.0;
        self.rotation_buttons[0].x = loc1;
        self.rotation_buttons[1].x = loc1 + 33.0;
        self.rotation_buttons[2].x = loc1 + 64.0;
        for b in self.rotation_buttons.iter_mut() {
            b.y = loc2;
        }
        self.dir_wheel_x = loc1 + 109.0;
        self.dir_wheel_y = loc2 + 10.0;
        self.dir_readout.x = self.dir_wheel_x + 15.0;
        self.dir_readout.y = loc2;
    }

    /// 对应私有 `closeSpriteInfo()`。
    pub fn close_sprite_info(&mut self) {
        self.close_requests += 1;
        self.show_sprite_details_requests.push(false);
    }

    /// 对应 `rotate360`：`rotationStyle = "normal"` 并重设方向。
    pub fn rotate360(&mut self) {
        if let Some(o) = &self.viewed_obj {
            let mut ob = o.borrow_mut();
            if let Some(sp) = ob.sprite.as_mut() {
                sp.rotation_style = "normal".to_string();
                let d = sp.direction;
                sp.set_direction(d);
            }
        }
    }

    /// 对应 `rotateFlip`。
    pub fn rotate_flip(&mut self) {
        if let Some(o) = &self.viewed_obj {
            let mut ob = o.borrow_mut();
            if let Some(sp) = ob.sprite.as_mut() {
                sp.rotation_style = "leftRight".to_string();
                let d = sp.direction;
                sp.set_direction(d);
            }
        }
    }

    /// 对应 `rotateNone`。
    pub fn rotate_none(&mut self) {
        if let Some(o) = &self.viewed_obj {
            let mut ob = o.borrow_mut();
            if let Some(sp) = ob.sprite.as_mut() {
                sp.rotation_style = "none".to_string();
                let d = sp.direction;
                sp.set_direction(d);
            }
        }
    }

    /// 对应 `toggleLock(button)`：`isDraggable = button.isOn()`。
    pub fn toggle_lock(&mut self, on: bool) {
        if let Some(o) = &self.viewed_obj {
            if let Some(sp) = o.borrow_mut().sprite.as_mut() {
                sp.is_draggable = on;
            }
        }
    }

    /// 对应 `updateSpriteInfo()`：非角色（Stage）直接返回。
    pub fn update_sprite_info(&mut self) {
        let Some(o) = self.viewed_obj.clone() else {
            return;
        };
        let (sx, sy, dir) = {
            let ob = o.borrow();
            match &ob.sprite {
                Some(sp) => (sp.scratch_x, sp.scratch_y, sp.direction),
                None => return,
            }
        };
        self.update_thumbnail();
        if sx != self.last_x {
            self.x_readout.text = format!("{}", as3_round(sx));
            self.x_readout.width =
                approx_text_width(&self.x_readout.text, 12, false) as f64;
            self.last_x = sx;
        }
        if sy != self.last_y {
            self.y_readout.text = format!("{}", as3_round(sy));
            self.y_readout.width =
                approx_text_width(&self.y_readout.text, 12, false) as f64;
            self.last_y = sy;
        }
        if dir != self.last_direction {
            self.dir_readout.text = format!("{}°", as3_round(dir));
            self.dir_readout.width =
                approx_text_width(&self.dir_readout.text, 12, false) as f64;
            self.draw_dir_wheel(dir);
            self.last_direction = dir;
        }
    }

    /// 对应 `drawDirWheel(direction)`。
    pub fn draw_dir_wheel(&mut self, param1: f64) {
        let loc2 = 2.0 * std::f64::consts::PI / 360.0;
        let loc3 = DIR_WHEEL_NEEDLE_LENGTH;
        let loc5 = loc3 * (loc2 * (180.0 - param1)).sin();
        let loc6 = loc3 * (loc2 * (180.0 - param1)).cos();
        self.dir_wheel = Some(DirWheelDraw {
            outer_radius: loc3 + 5.0,
            outer_fill_color: 255,
            outer_fill_alpha: 0.0,
            inner_radius: loc3 - 3.0,
            stroke_color: DIR_WHEEL_STROKE_COLOR,
            stroke_width: 2.0,
            needle_color: DIR_WHEEL_NEEDLE_COLOR,
            needle_width: 3.0,
            needle_end_x: loc5,
            needle_end_y: loc6,
        });
    }

    /// 对应 `nameChanged()`：把 EditableLabel 内容写回 `objName`。
    pub fn name_changed(&mut self) {
        let name = self.sprite_name.contents().to_string();
        if let Some(o) = &self.viewed_obj {
            o.borrow_mut().obj_name = name;
        }
    }

    /// 对应 `updateThumbnail()`。
    pub fn update_thumbnail(&mut self) {
        let Some(o) = self.viewed_obj.clone() else {
            return;
        };
        let (ptr, bm) = {
            let ob = o.borrow();
            if ob.costumes.is_empty() {
                return;
            }
            let ptr = match ob.current_costume() {
                Some(c) => c as *const _ as usize,
                None => return,
            };
            if Some(ptr) == self.last_src_img {
                return;
            }
            let bm = ob
                .current_costume()
                .map(|c| c.thumbnail(80, 80, ob.is_stage));
            (ptr, bm)
        };
        if let Some(bm) = bm {
            self.thumbnail_width = bm.width as f64;
            self.thumbnail_height = bm.height as f64;
            self.thumbnail = Some(bm);
            self.last_src_img = Some(ptr);
        }
    }

    /// 对应 `updateRotationStyle()`：同步三个单选按钮。
    pub fn update_rotation_style(&mut self) {
        let style = {
            let Some(o) = &self.viewed_obj else {
                return;
            };
            let ob = o.borrow();
            match &ob.sprite {
                Some(sp) => sp.rotation_style.clone(),
                None => return,
            }
        };
        self.rotation_buttons[0].set_on(style == "normal");
        self.rotation_buttons[1].set_on(style == "leftRight");
        self.rotation_buttons[2].set_on(style == "none");
    }

    /// 对应 `dirMouseDown(event)`：`app.gh.setDragClient(this, event)`。
    pub fn dir_mouse_down(&mut self) {
        self.drag_client_requests += 1;
    }

    /// 对应 `dragBegin(event)`。
    pub fn drag_begin(&mut self, stage_x: f64, stage_y: f64) {
        self.drag_move(stage_x, stage_y);
    }

    /// 对应 `dragEnd(event)`。
    pub fn drag_end(&mut self, stage_x: f64, stage_y: f64) {
        self.drag_move(stage_x, stage_y);
    }

    /// 对应 `dragMove(event)`：按方向轮盘中心计算角度并 `setDirection`。
    pub fn drag_move(&mut self, stage_x: f64, stage_y: f64) {
        let Some(o) = self.viewed_obj.clone() else {
            return;
        };
        let mut ob = o.borrow_mut();
        let Some(sp) = ob.sprite.as_mut() else {
            return;
        };
        // dirWheel.localToGlobal(new Point(0, 0))
        let loc3_x = self.dir_wheel_x;
        let loc3_y = self.dir_wheel_y;
        let loc4 = stage_x - loc3_x;
        let loc5 = stage_y - loc3_y;
        if loc4 == 0.0 && loc5 == 0.0 {
            return;
        }
        let loc6 = 90.0 + 180.0 / std::f64::consts::PI * loc5.atan2(loc4);
        sp.set_direction(loc6);
    }
}

/// AS3 `Math.round`：`floor(x + 0.5)`（负数 -0.5 → 0）。
fn as3_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::ScratchObj;

    fn setup() -> (SpriteInfoPart, ObjRef) {
        let o = ScratchObj::new_sprite("Sprite1");
        {
            let mut ob = o.borrow_mut();
            let sp = ob.sprite.as_mut().unwrap();
            sp.scratch_x = 12.6;
            sp.scratch_y = -4.4;
            sp.direction = 90.0;
        }
        let mut p = SpriteInfoPart::new(None);
        p.viewed_obj = Some(o.clone());
        (p, o)
    }

    #[test]
    fn layouts_and_controls() {
        let (mut p, o) = setup();
        p.set_width_height(300, 200);
        assert_eq!(p.shape.rect, Some((0.0, 0.0, 300.0, 200.0)));
        assert_eq!(p.shape.fill_color, css::WHITE);
        assert_eq!(p.close_button.action, "backarrow");
        assert!(p.close_button.is_momentary);
        assert_eq!(p.rotation_buttons.len(), 3);
        assert!(p.rotation_buttons[0].is_radio_button);

        p.refresh();
        assert_eq!(p.sprite_name.contents(), "Sprite1");
        assert_eq!(p.sprite_name.width, 228.0);
        assert_eq!(p.close_button.x, 5.0);
        assert_eq!(p.thumbnail_x, 50.0);
        assert_eq!(p.thumbnail_y, 8.0);
        let loc2 = 5.0 + p.sprite_name.height + 9.0;
        assert_eq!(p.x_readout_label.x, 170.0);
        assert_eq!(p.x_readout_label.y, loc2);
        assert_eq!(p.x_readout.x, 188.0);
        assert_eq!(p.y_readout_label.x, 220.0);
        assert_eq!(p.y_readout.x, 238.0);
        assert_eq!(p.lock_button.x, 333.0);
        assert_eq!(p.lock_button.y, loc2 - 1.0);
        assert_eq!(p.rotation_buttons[0].x, 170.0);
        assert_eq!(p.rotation_buttons[1].x, 203.0);
        assert_eq!(p.rotation_buttons[2].x, 235.0);
        assert_eq!(p.dir_wheel_x, 340.0);
        assert_eq!(p.dir_wheel_y, loc2 + 25.0 + 10.0);
        assert_eq!(p.dir_readout.x, 355.0);
        assert_eq!(p.dir_readout.y, loc2 + 25.0);
        assert_eq!(p.thumbnail_width, 80.0);
        assert_eq!(p.thumbnail_height, 80.0);
        assert!(p.rotation_buttons[0].is_on());
        assert!(!p.rotation_buttons[1].is_on());

        p.stage_is_contracted = true;
        p.refresh();
        assert_eq!(p.sprite_name.width, 130.0);
        assert_eq!(p.sprite_name.x, 28.0);
        assert_eq!(p.thumbnail_x, (300.0 - 80.0) / 2.0 + 3.0);
        assert_eq!(p.rotation_buttons[2].x, 70.0);
        assert_eq!(p.dir_wheel_x, 115.0);
        assert_eq!(p.lock_button.x, 109.0);
        let _ = o;
    }

    #[test]
    fn readouts_rotation_lock_drag_and_names() {
        let (mut p, o) = setup();
        p.step();
        assert_eq!(p.x_readout.text, "13"); // floor(12.6+0.5)=13
        assert_eq!(p.y_readout.text, "-4"); // floor(-4.4+0.5)=-4
        assert_eq!(p.dir_readout.text, "90°");
        assert_eq!(p.last_x, 12.6);
        assert_eq!(p.last_y, -4.4);
        assert_eq!(p.last_direction, 90.0);
        let wheel = p.dir_wheel.as_ref().unwrap();
        assert_eq!(wheel.outer_radius, 16.0);
        assert_eq!(wheel.inner_radius, 8.0);
        assert_eq!(wheel.stroke_color, 13_684_944);
        assert_eq!(wheel.needle_color, 24_704);
        // dir=90 -> 180-90=90°: sin=1,cos=0 -> needle=(11,0)
        assert!((wheel.needle_end_x - 11.0).abs() < 1e-9);
        assert!(wheel.needle_end_y.abs() < 1e-9);

        // 只在实际变化时更新
        p.step();
        assert_eq!(p.x_readout.text, "13");
        {
            let mut ob = o.borrow_mut();
            let sp = ob.sprite.as_mut().unwrap();
            sp.set_scratch_xy(-12.5, 3.2);
            sp.set_direction(180.0);
        }
        p.step();
        assert_eq!(p.x_readout.text, "-12");
        assert_eq!(p.y_readout.text, "3");
        assert_eq!(p.dir_readout.text, "180°");
        // 转向 180 -> 180-180=0: needle=(0,11)
        let wheel = p.dir_wheel.as_ref().unwrap();
        assert!(wheel.needle_end_x.abs() < 1e-9);
        assert!((wheel.needle_end_y - 11.0).abs() < 1e-9);

        // 旋转模式
        p.rotate_flip();
        {
            let ob = o.borrow();
            assert_eq!(ob.sprite.as_ref().unwrap().rotation_style, "leftRight");
        }
        p.update_rotation_style();
        assert!(!p.rotation_buttons[0].is_on());
        assert!(p.rotation_buttons[1].is_on());
        p.rotate_none();
        assert_eq!(
            o.borrow().sprite.as_ref().unwrap().rotation_style,
            "none"
        );
        p.rotate360();
        assert_eq!(
            o.borrow().sprite.as_ref().unwrap().rotation_style,
            "normal"
        );
        p.update_rotation_style();
        assert!(p.rotation_buttons[0].is_on());

        // 锁定
        p.toggle_lock(true);
        assert!(o.borrow().sprite.as_ref().unwrap().is_draggable);
        p.toggle_lock(false);
        assert!(!o.borrow().sprite.as_ref().unwrap().is_draggable);

        // 改名
        p.sprite_name.set_contents("Renamed");
        p.name_changed();
        assert_eq!(o.borrow().obj_name, "Renamed");

        // 拖拽方向轮盘：中心在 (dir_wheel_x, dir_wheel_y)
        p.dir_wheel_x = 100.0;
        p.dir_wheel_y = 50.0;
        p.dir_mouse_down();
        assert_eq!(p.drag_client_requests, 1);
        p.drag_move(100.0, 50.0); // 原点不动
        assert_eq!(p.last_direction, 180.0);
        // 右侧 (dx>0, dy=0): atan2(0,dx)=0 -> 90+0=90
        p.drag_begin(200.0, 50.0);
        let d = o.borrow().sprite.as_ref().unwrap().direction;
        assert!((d - 90.0).abs() < 1e-6);
        // 下方 (dx=0,dy>0): atan2=pi/2 -> 180
        p.drag_end(100.0, 100.0);
        let d = o.borrow().sprite.as_ref().unwrap().direction;
        assert!((d - 180.0).abs() < 1e-6);

        // Stage 不更新
        let stage = ScratchObj::new_stage();
        p.viewed_obj = Some(stage);
        p.update_sprite_info();
        p.update_rotation_style();
        p.rotate360(); // no panic
        p.toggle_lock(true);
        p.dir_mouse_down();
        p.drag_move(0.0, 0.0);
        p.name_changed();
        // 非角色反向不写 Stage 名字? nameChanged 无 sprite 也会写 objName（原版直接 app.viewedObj().objName）
        assert_eq!(p.dir_wheel_x, 100.0);
        p.close_sprite_info();
        assert_eq!(p.close_requests, 1);
        assert_eq!(p.show_sprite_details_requests, vec![false]);
    }
}
