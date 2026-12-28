//! `ui/parts/TopBarPart.as` 的 Rust 移植。
//!
//! 顶部工具栏：Logo、语言按钮、New/More/Tips/login 菜单按钮、5 个模式工具
//! （copy/cut/grow/shrink/help，切换 `CursorTool`）、撤销/重做、我的作品、
//! 项目页/Remix/Share 按钮与保存状态文本。
//!
//! # 与 AS3 的差异
//! - 原版按钮回调调用 `app.newButtonPressed` / `app.browserTrace` /
//!   `app.jsShowTip` 等；这里记录到 `action_requests`（动作标识）与
//!   `browser_traces` / `js_tip_requests` / `js_redirects`。
//! - 登录/项目状态（`is_logged_in/user_name/project_id/project_owner/project_is_private`）
//!   由宿主设置，`refresh()` 不再读取 `app`。
//! - 位图资源缺失：Logo 占位 60×22、语言按钮 22×22、myStuff 70×22、
//!   projectPageFlip 12×12；其余按钮尺寸由 `UIPart::make_menu_button` 和
//!   `approx_text_*` 计算。`setUserName` 用 `make_button_label` 更新登录按钮宽高。
//! - 绘制（顶栏填充、按钮圆角底）记录在字段中而非 `Graphics`。
//!
//! # 保留的原版怪癖
//! - 工具按钮切换条件是 `tool == CursorTool.lastTool`（上一次工具），而
//!   `CursorTool.setTool` 会执行 `lastTool = tool; tool = new`。因此点击某工具
//!   首次开启后，第二次点击通常不会关闭（`lastTool` 仍是更早的工具），需要到
//!   `lastTool` 等于当前工具时才关闭；关闭后因 `setTool(null)` 令 `lastTool`
//!   等于旧工具，可能还需再点一次才重新开启。

use crate::css::{self, TextFormatSpec};
use crate::ui::parts::ui_part::{ButtonLabelData, UIPart, UIPartLabel};
use crate::uiwidgets::{CursorTool, IconButton};
use crate::watchers::{approx_text_height, approx_text_width};

pub const LOGO_PLACEHOLDER_W: f64 = 60.0;
pub const LOGO_PLACEHOLDER_H: f64 = 22.0;
pub const LANGUAGE_PLACEHOLDER_W: f64 = 22.0;
pub const LANGUAGE_PLACEHOLDER_H: f64 = 22.0;
pub const MY_STUFF_PLACEHOLDER_W: f64 = 70.0;
pub const MY_STUFF_PLACEHOLDER_H: f64 = 22.0;
pub const FLIP_ICON_PLACEHOLDER_W: f64 = 12.0;
pub const FLIP_ICON_PLACEHOLDER_H: f64 = 12.0;

#[derive(Clone, Debug, PartialEq)]
pub struct TopBarShape {
    pub fill_color: i32,
    pub rect: Option<(f64, f64, f64, f64)>,
    pub cleared: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TopBarButtonImage {
    pub text: String,
    pub width: f64,
    pub height: f64,
    pub fill_color: i32,
    pub radius: f64,
    pub label: UIPartLabel,
    pub label_x: f64,
    pub label_y: f64,
}

pub struct TopBarPart {
    pub app: Option<String>,
    pub save_status_format: TextFormatSpec,
    pub save_status_alert_format: TextFormatSpec,
    pub shape: TopBarShape,
    pub logo_x: f64,
    pub logo_y: f64,
    pub logo_width: f64,
    pub logo_height: f64,
    pub language_button: IconButton,
    pub new_button: IconButton,
    pub more_button: IconButton,
    pub tips_button: IconButton,
    pub copy_tool: IconButton,
    pub cut_tool: IconButton,
    pub grow_tool: IconButton,
    pub shrink_tool: IconButton,
    pub help_tool: IconButton,
    pub redo_button: IconButton,
    pub undo_button: IconButton,
    pub my_stuff_button: IconButton,
    pub login_button: IconButton,
    pub remix_button: IconButton,
    pub project_page_button: IconButton,
    pub share_button: IconButton,
    pub save_status: UIPartLabel,
    pub save_status_alpha: f64,
    pub save_status_alert: bool,
    pub login_label_over: Option<ButtonLabelData>,
    pub login_label_normal: Option<ButtonLabelData>,
    pub remix_image: Option<TopBarButtonImage>,
    pub share_image: Option<TopBarButtonImage>,
    pub project_page_image: Option<TopBarButtonImage>,
    pub mode_button_images: Vec<(String, bool, (f64, f64, f64, f64), i32, f64)>,
    pub w: f64,
    pub h: f64,
    pub x: f64,
    pub y: f64,
    // 宿主状态
    pub is_logged_in: bool,
    pub user_name: String,
    pub project_id: String,
    pub project_owner: String,
    pub project_is_private: bool,
    // 副作用
    pub action_requests: Vec<String>,
    pub browser_traces: Vec<String>,
    pub js_tip_requests: Vec<String>,
    pub js_redirects: Vec<String>,
    pub open_help_requests: u32,
    pub save_status_clicks: u32,
}

impl TopBarPart {
    /// 对应 `new TopBarPart(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let save_status_format = TextFormatSpec::new(css::FONT, 11.0, css::WHITE, false);
        let save_status_alert_format = TextFormatSpec::new(css::FONT, 11.0, css::WHITE, true);
        let mut language_button =
            IconButton::new("setLanguagePressed", LANGUAGE_PLACEHOLDER_W, LANGUAGE_PLACEHOLDER_H, false);
        language_button.image_name = Some("languageButton".to_string());
        language_button.is_momentary = true;

        let new_button =
            UIPart::make_menu_button("New", Some("newButtonPressed"), false, css::WHITE);
        let more_button =
            UIPart::make_menu_button("More", Some("moreButtonPressed"), true, css::WHITE);
        let tips_button =
            UIPart::make_menu_button("Tips", Some("showTipsWindow"), false, css::WHITE);
        let login_button =
            UIPart::make_menu_button("login", Some("loginPressed"), true, css::WHITE);

        let make_mode = |name: &str| {
            let mut b = IconButton::new(name, 23.0, 24.0, false);
            b.act_on_mouse_up = true;
            b.image_name = Some(name.to_string());
            b
        };
        let copy_tool = make_mode("copyTool");
        let cut_tool = make_mode("cutTool");
        let grow_tool = make_mode("growTool");
        let shrink_tool = make_mode("shrinkTool");
        let help_tool = make_mode("helpTool");

        let mut redo_button = IconButton::new("redo", 24.0, 24.0, false);
        redo_button.is_momentary = true;
        redo_button.set_disabled(true, 0.35);
        redo_button.image_name = Some("redo".to_string());
        let mut undo_button = IconButton::new("undo", 24.0, 24.0, false);
        undo_button.is_momentary = true;
        undo_button.set_disabled(true, 0.35);
        undo_button.image_name = Some("undo".to_string());

        let mut my_stuff_button = IconButton::new(
            "myStuffPressed",
            MY_STUFF_PLACEHOLDER_W,
            MY_STUFF_PLACEHOLDER_H,
            false,
        );
        my_stuff_button.is_momentary = true;
        my_stuff_button.image_name = Some("myStuff".to_string());

        let mode_button_images = vec![
            ("copyTool".to_string(), false, (0.0, 0.0, 23.0, 24.0), css::OVER_COLOR, 1.0),
            ("cutTool".to_string(), false, (0.0, 0.0, 23.0, 24.0), css::OVER_COLOR, 1.0),
            ("growTool".to_string(), false, (0.0, 0.0, 23.0, 24.0), css::OVER_COLOR, 1.0),
            ("shrinkTool".to_string(), false, (0.0, 0.0, 23.0, 24.0), css::OVER_COLOR, 1.0),
            ("helpTool".to_string(), false, (0.0, 0.0, 23.0, 24.0), css::OVER_COLOR, 1.0),
        ];

        let mut t = Self {
            app: app.map(|s| s.to_string()),
            save_status_format,
            save_status_alert_format,
            shape: TopBarShape {
                fill_color: css::TOP_BAR_COLOR,
                rect: None,
                cleared: false,
            },
            logo_x: 0.0,
            logo_y: 2.0,
            logo_width: LOGO_PLACEHOLDER_W,
            logo_height: LOGO_PLACEHOLDER_H,
            language_button,
            new_button,
            more_button,
            tips_button,
            copy_tool,
            cut_tool,
            grow_tool,
            shrink_tool,
            help_tool,
            redo_button,
            undo_button,
            my_stuff_button,
            login_button,
            remix_button: IconButton::new("remixButtonPressed", 0.0, 0.0, false),
            project_page_button: IconButton::new("returnToProjectPage", 0.0, 0.0, false),
            share_button: IconButton::new("shareButtonPressed", 0.0, 0.0, false),
            save_status: UIPart::make_label(
                "",
                &TextFormatSpec::new(css::FONT, 11.0, css::WHITE, false),
                0.0,
                0.0,
            ),
            save_status_alpha: 1.0,
            save_status_alert: false,
            login_label_over: None,
            login_label_normal: None,
            remix_image: None,
            share_image: None,
            project_page_image: None,
            mode_button_images,
            w: 0.0,
            h: 0.0,
            x: 0.0,
            y: 0.0,
            is_logged_in: false,
            user_name: String::new(),
            project_id: String::new(),
            project_owner: String::new(),
            project_is_private: false,
            action_requests: Vec::new(),
            browser_traces: Vec::new(),
            js_tip_requests: Vec::new(),
            js_redirects: Vec::new(),
            open_help_requests: 0,
            save_status_clicks: 0,
        };
        t.add_my_stuff_button();
        t.add_project_button();
        t.add_remix_button();
        t.add_share_button();
        t.add_save_status();
        t
    }

    /// 对应 `setWidthHeight(param1, param2)`。
    pub fn set_width_height(&mut self, param1: i32, param2: i32) {
        self.w = param1 as f64;
        self.h = param2 as f64;
        self.shape = TopBarShape {
            fill_color: css::TOP_BAR_COLOR,
            rect: Some((0.0, 0.0, param1 as f64, param2 as f64)),
            cleared: true,
        };
        self.fix_layout();
    }

    /// 对应私有 `fixLayout()`。
    pub fn fix_layout(&mut self) {
        let loc1 = 5.0f64;
        self.logo_x = 0.0;
        self.logo_y = 2.0;
        self.language_button.x = self.logo_x + self.logo_width + 9.0;
        self.language_button.y = loc1 - 1.0;
        let loc2 = 12.0f64;
        let mut loc3 = self.language_button.x + self.language_button.width + 13.0;
        self.new_button.x = loc3;
        self.new_button.y = loc1;
        loc3 += self.new_button.width + loc2;
        self.more_button.x = loc3;
        self.more_button.y = loc1;
        loc3 += self.more_button.width + loc2;
        self.tips_button.x = loc3;
        self.tips_button.y = loc1;

        self.login_button.x = self.w - self.login_button.width - 8.0;
        self.login_button.y = loc1;
        let loc4 = 3.0f64;
        self.copy_tool.x = 374.0;
        self.cut_tool.x = self.copy_tool.right() + loc4;
        self.grow_tool.x = self.cut_tool.right() + loc4;
        self.shrink_tool.x = self.grow_tool.right() + loc4;
        self.help_tool.x = self.shrink_tool.right() + loc4;
        let y_tools = loc1 - 3.0;
        self.help_tool.y = y_tools;
        self.grow_tool.y = y_tools;
        self.shrink_tool.y = y_tools;
        self.cut_tool.y = y_tools;
        self.copy_tool.y = y_tools;

        self.undo_button.x = self.help_tool.right() + 38.0;
        self.redo_button.x = self.undo_button.right() + 12.0;
        self.redo_button.y = loc1 + 1.0;
        self.undo_button.y = loc1 + 1.0;

        self.my_stuff_button.x = self.login_button.x - self.my_stuff_button.width - 8.0;
        self.my_stuff_button.y = loc1;
        self.project_page_button.x = self.w - self.project_page_button.width - 5.0;
        self.project_page_button.y = self.h + 5.0;
        self.remix_button.x =
            self.project_page_button.x - self.remix_button.width - 5.0;
        self.remix_button.y = self.project_page_button.y;
        self.share_button.x =
            self.project_page_button.x - self.share_button.width - 5.0;
        self.share_button.y = self.project_page_button.y;
        self.fix_status_layout();
    }

    /// 对应 `refresh()`：按宿主状态刷新项目页/登录/Remix/Share 按钮可见性。
    pub fn refresh(&mut self) {
        self.project_page_button.visible = !self.project_id.is_empty();
        let user = if self.is_logged_in {
            self.user_name.clone()
        } else {
            "login".to_string()
        };
        self.set_user_name(&user);
        if self.is_logged_in {
            self.my_stuff_button.visible = true;
            self.remix_button.visible = self.project_owner != self.user_name;
            self.share_button.visible =
                !self.remix_button.visible && self.project_is_private;
        } else {
            self.my_stuff_button.visible = false;
            self.remix_button.visible = !self.project_id.is_empty();
            self.share_button.visible = false;
        }
        self.fix_layout();
    }

    /// 对应 `clearToolButtons()`：关闭全部 5 个模式按钮。
    pub fn clear_tool_buttons(&mut self) {
        self.copy_tool.turn_off();
        self.cut_tool.turn_off();
        self.grow_tool.turn_off();
        self.shrink_tool.turn_off();
        self.help_tool.turn_off();
    }

    /// 对应 `addLogo` 点击：`app.jsRedirectTo("home")`。
    pub fn logo_clicked(&mut self) {
        self.js_redirects.push("home".to_string());
        self.action_requests.push("jsRedirectTo".to_string());
    }

    /// 对应 `addMenuButtons` 中 Tips 的 `showTipsWindow`：
    /// 记录打开帮助页并 `app.jsShowTip("")`。
    pub fn show_tips_window(&mut self) {
        self.open_help_requests += 1;
        self.js_tip_requests.push(String::new());
        self.action_requests.push("jsShowTip".to_string());
    }

    /// 对应模式按钮的 `selectTool(button)`；`tool` 为
    /// `"copy"|"cut"|"grow"|"shrink"|"help"`。
    pub fn select_tool(&mut self, tool: &str) -> bool {
        let valid = matches!(tool, "copy" | "cut" | "grow" | "shrink" | "help");
        if !valid {
            return false;
        }
        if CursorTool::last_tool().as_deref() == Some(tool) {
            self.clear_tool_buttons();
            CursorTool::set_tool(None);
            self.action_requests.push(format!("setTool:null"));
        } else {
            // clearButtonsExcept([...], button)
            let mut all = [
                &mut self.copy_tool,
                &mut self.cut_tool,
                &mut self.grow_tool,
                &mut self.shrink_tool,
                &mut self.help_tool,
            ];
            for b in all.iter_mut() {
                if b.action != format!("{}Tool", tool) {
                    b.turn_off();
                }
            }
            if let Some(b) = match tool {
                "copy" => Some(&mut self.copy_tool),
                "cut" => Some(&mut self.cut_tool),
                "grow" => Some(&mut self.grow_tool),
                "shrink" => Some(&mut self.shrink_tool),
                "help" => Some(&mut self.help_tool),
                _ => None,
            } {
                b.turn_on();
            }
            CursorTool::set_tool(Some(tool));
            self.action_requests.push(format!("setTool:{}", tool));
        }
        true
    }

    /// 对应 `addUndoButtons` 的 redo/undo 回调：`app.browserTrace("... not yet implemented")`。
    pub fn undo_clicked(&mut self) {
        self.browser_traces
            .push("undo not yet implemented".to_string());
        self.action_requests.push("undo".to_string());
    }

    pub fn redo_clicked(&mut self) {
        self.browser_traces
            .push("redo not yet implemented".to_string());
        self.action_requests.push("redo".to_string());
    }

    /// 对应 `setUserName(param1)`：重建 over/normal 标签并更新登录按钮尺寸。
    pub fn set_user_name(&mut self, name: &str) {
        let over = UIPart::make_button_label(name, css::BUTTON_LABEL_OVER_COLOR, true);
        let normal = UIPart::make_button_label(name, css::WHITE, true);
        let w = over.width + if over.arrow.is_some() { 13.0 } else { 0.0 };
        let h = over.height.max(if over.arrow.is_some() { 12.0 } else { 0.0 });
        self.login_button.width = w.max(10.0);
        self.login_button.height = h.max(10.0);
        self.login_label_over = Some(over);
        self.login_label_normal = Some(normal);
    }

    /// 对应 `setSaveStatus(text, alert)`：更新文本、格式与透明度并重排。
    pub fn set_save_status(&mut self, text: &str, alert: bool) {
        let fmt = if alert {
            self.save_status_alert_format.clone()
        } else {
            self.save_status_format.clone()
        };
        let w = approx_text_width(text, fmt.size as i32, fmt.bold) as f64;
        let h = approx_text_height(fmt.size as i32) as f64;
        self.save_status.text = text.to_string();
        self.save_status.format = fmt.clone();
        self.save_status.text_color = fmt.color;
        self.save_status.width = w;
        self.save_status.height = h;
        self.save_status_alert = alert;
        self.save_status_alpha = if alert { 0.8 } else { 0.6 };
        self.fix_status_layout();
    }

    fn fix_status_layout(&mut self) {
        let fmt = self.save_status.format.clone();
        let tw = approx_text_width(
            &self.save_status.text,
            fmt.size as i32,
            fmt.bold,
        ) as f64;
        self.save_status.width = tw;
        self.save_status.x = self.my_stuff_button.x - tw - 15.0;
        self.save_status.y = 6.0;
    }

    fn add_save_status(&mut self) {
        let fmt = self.save_status_format.clone();
        let label = UIPart::make_label("", &fmt, 0.0, 0.0);
        self.save_status = label;
    }

    pub fn save_status_clicked(&mut self) {
        self.save_status_clicks += 1;
        self.action_requests.push("saveStatusClicked".to_string());
    }

    fn add_my_stuff_button(&mut self) {
        // 已在构造函数创建；保留方法名对应原版。
        self.my_stuff_button.is_momentary = true;
    }

    fn add_project_button(&mut self) {
        let fmt = css::top_bar_button_format();
        let text = "See project page";
        let label = UIPart::make_label(text, &fmt, 2.0, 2.0);
        let tw = approx_text_width(text, fmt.size as i32, fmt.bold) as f64;
        let w = tw + 44.0;
        let h = 22.0;
        // label 先设 x=2，再被设为 icon.x + icon.width + 1
        let label_x = 5.0 + FLIP_ICON_PLACEHOLDER_W + 1.0;
        let mut lbl = label;
        lbl.x = label_x;
        lbl.text_color = css::WHITE;
        lbl.format.color = css::WHITE;
        lbl.width = tw;
        let mut b = IconButton::new("returnToProjectPage", w, h, false);
        b.is_momentary = true;
        self.project_page_button = b;
        self.project_page_image = Some(TopBarButtonImage {
            text: text.to_string(),
            width: w,
            height: h,
            fill_color: css::OVER_COLOR,
            radius: 8.0,
            label: lbl,
            label_x,
            label_y: 2.0,
        });
    }

    fn make_button_img(&mut self, text: &str, color: i32) -> (IconButton, TopBarButtonImage) {
        let fmt = css::top_bar_button_format();
        let mut label = UIPart::make_label(text, &fmt, 2.0, 2.0);
        label.text_color = css::WHITE;
        label.format.color = css::WHITE;
        label.x = 6.0;
        let tw = approx_text_width(text, fmt.size as i32, fmt.bold) as f64;
        let w = tw + 16.0;
        let h = 22.0;
        label.width = tw;
        let button = IconButton::new("", w, h, false);
        let img = TopBarButtonImage {
            text: text.to_string(),
            width: w,
            height: h,
            fill_color: color,
            radius: 8.0,
            label,
            label_x: 6.0,
            label_y: 2.0,
        };
        (button, img)
    }

    fn add_remix_button(&mut self) {
        let color = css::BUTTON_LABEL_OVER_COLOR;
        let (mut b, img) = self.make_button_img("Remix", color);
        b.action = "remixButtonPressed".to_string();
        b.is_momentary = true;
        self.remix_button = b;
        self.remix_image = Some(img);
    }

    fn add_share_button(&mut self) {
        let color = css::TOP_BAR_COLOR;
        let (mut b, img) = self.make_button_img("Share", color);
        b.action = "shareButtonPressed".to_string();
        b.is_momentary = true;
        self.share_button = b;
        self.share_image = Some(img);
    }

    /// 对应菜单按钮/其他按钮点击的统一动作记录（`action` 如 `newButtonPressed`）。
    pub fn perform_action(&mut self, action: &str) -> bool {
        match action {
            "newButtonPressed" | "moreButtonPressed" | "loginPressed"
            | "setLanguagePressed" | "myStuffPressed" | "returnToProjectPage"
            | "remixButtonPressed" | "shareButtonPressed" => {
                self.action_requests.push(action.to_string());
            }
            "showTipsWindow" => {
                self.show_tips_window();
            }
            "jsRedirectToHome" => {
                self.logo_clicked();
            }
            _ => return false,
        }
        true
    }

    /// 原版静态 `strings()`。
    pub fn strings() -> [&'static str; 6] {
        ["New", "More", "Tips", "login", "See project page", "Remix"]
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

    #[test]
    fn constructor_layout_and_status() {
        let mut t = TopBarPart::new(None);
        assert_eq!(t.shape.fill_color, css::TOP_BAR_COLOR);
        assert!(t.language_button.is_momentary);
        assert_eq!(t.language_button.width, 22.0);
        assert!(t.new_button.is_momentary);
        assert!(t.more_button.is_momentary);
        assert!(t.tips_button.is_momentary);
        assert!(t.login_button.is_momentary);
        assert_eq!(t.new_button.label.as_ref(), None);
        assert_eq!(t.new_button.width, UIPart::make_label("New", &css::top_bar_button_format(), 0.0, 0.0).width);
        assert!(t.more_button.action == "moreButtonPressed");
        // 工具按钮
        assert_eq!(t.copy_tool.width, 23.0);
        assert_eq!(t.copy_tool.height, 24.0);
        assert!(t.copy_tool.act_on_mouse_up);
        // 撤销/重做初始禁用 0.35
        assert!(t.undo_button.is_disabled());
        assert!(t.redo_button.is_disabled());
        assert_eq!(t.undo_button.alpha, 0.35);

        // remix/share/project 图像
        let rem = t.remix_image.as_ref().unwrap();
        let fmt = css::top_bar_button_format();
        assert_eq!(
            rem.width,
            approx_text_width("Remix", fmt.size as i32, fmt.bold) as f64 + 16.0
        );
        assert_eq!(rem.height, 22.0);
        assert_eq!(t.remix_button.width, rem.width);
        let pp = t.project_page_image.as_ref().unwrap();
        assert_eq!(
            pp.width,
            approx_text_width("See project page", fmt.size as i32, fmt.bold) as f64 + 44.0
        );
        assert_eq!(pp.label_x, 18.0);
        assert_eq!(pp.height, 22.0);
        t.set_width_height(800, 40);
        assert_eq!(t.shape.rect, Some((0.0, 0.0, 800.0, 40.0)));
        assert_eq!((t.logo_x, t.logo_y), (0.0, 2.0));
        assert_eq!(t.language_button.x, 60.0 + 9.0);
        assert_eq!(t.language_button.y, 4.0);
        let loc3 = t.language_button.x + t.language_button.width + 13.0;
        assert_eq!(t.new_button.x, loc3);
        assert_eq!(t.more_button.x, loc3 + t.new_button.width + 12.0);
        assert_eq!(
            t.tips_button.x,
            t.more_button.x + t.more_button.width + 12.0
        );
        assert_eq!(t.login_button.x, 800.0 - t.login_button.width - 8.0);
        assert_eq!(t.copy_tool.x, 374.0);
        assert_eq!(t.cut_tool.x, 374.0 + 23.0 + 3.0);
        assert_eq!(t.grow_tool.x, t.cut_tool.right() + 3.0);
        assert_eq!(t.help_tool.y, 2.0);
        assert_eq!(t.undo_button.x, t.help_tool.right() + 38.0);
        assert_eq!(t.redo_button.x, t.undo_button.right() + 12.0);
        assert_eq!(t.project_page_button.y, 45.0);

        t.set_save_status("Saved", false);
        assert_eq!(t.save_status.text, "Saved");
        assert_eq!(t.save_status_alpha, 0.6);
        assert!(!t.save_status_alert);
        assert_eq!(t.save_status.y, 6.0);
        let tw = approx_text_width("Saved", 11, false) as f64;
        assert_eq!(t.save_status.x, t.my_stuff_button.x - tw - 15.0);
        t.set_save_status("Unsaved", true);
        assert_eq!(t.save_status_alpha, 0.8);
        assert!(t.save_status_alert);
        assert!(t.save_status.format.bold);
    }

    #[test]
    fn refresh_state_buttons_user_name_and_tools() {
        CursorTool::reset();
        let mut t = TopBarPart::new(None);
        t.set_width_height(800, 40);
        // 未登录且无 projectID
        t.refresh();
        assert!(!t.project_page_button.visible);
        assert!(!t.my_stuff_button.visible);
        assert!(!t.remix_button.visible);
        assert!(!t.share_button.visible);
        assert_eq!(t.login_label_normal.as_ref().unwrap().label.text, "login");

        // 登录且是他人项目
        t.is_logged_in = true;
        t.user_name = "user1".to_string();
        t.project_id = "123".to_string();
        t.project_owner = "other".to_string();
        t.project_is_private = true;
        t.refresh();
        assert!(t.project_page_button.visible);
        assert!(t.my_stuff_button.visible);
        assert!(t.remix_button.visible);
        assert!(!t.share_button.visible);
        assert_eq!(
            t.login_label_normal.as_ref().unwrap().label.text,
            "user1"
        );
        assert!(t.login_button.width > 0.0);

        // 自己项目且私有：显示 Share，隐藏 Remix
        t.project_owner = "user1".to_string();
        t.refresh();
        assert!(!t.remix_button.visible);
        assert!(t.share_button.visible);

        // 未登录但有 projectID：显示 Remix（即使无 owner 比较）
        t.is_logged_in = false;
        t.refresh();
        assert!(!t.my_stuff_button.visible);
        assert!(t.remix_button.visible);
        assert!(!t.share_button.visible);

        // 工具切换（保留 lastTool 怪癖）：
        // copy -> last=None,tool=copy；grow -> last=copy,tool=grow；
        // 再点 grow：grow != last(copy) 仍开启 -> last=grow,tool=grow；
        // 再点 grow：匹配 last -> 关闭；关闭后 last 仍=grow，再点一次仍关闭；
        // 再点 grow：last 变成 null 后才重新开启。
        assert!(t.select_tool("copy"));
        assert!(t.copy_tool.is_on());
        assert_eq!(CursorTool::tool().as_deref(), Some("copy"));
        assert!(t.select_tool("grow"));
        assert!(!t.copy_tool.is_on());
        assert!(t.grow_tool.is_on());
        assert_eq!(CursorTool::tool().as_deref(), Some("grow"));
        assert!(t.select_tool("grow"));
        assert!(t.grow_tool.is_on());
        assert!(t.select_tool("grow"));
        assert!(!t.grow_tool.is_on());
        assert_eq!(CursorTool::tool(), None);
        assert!(t.select_tool("grow"));
        assert!(!t.grow_tool.is_on());
        assert!(t.select_tool("grow"));
        assert!(t.grow_tool.is_on());
        t.clear_tool_buttons();
        assert!(!t.grow_tool.is_on());
        // 非工具名返回 false
        assert!(!t.select_tool("bogus"));

        t.logo_clicked();
        assert_eq!(t.js_redirects, vec!["home"]);
        t.show_tips_window();
        assert_eq!(t.open_help_requests, 1);
        assert_eq!(t.js_tip_requests, vec![String::new()]);
        t.undo_clicked();
        t.redo_clicked();
        assert_eq!(
            t.browser_traces,
            vec![
                "undo not yet implemented".to_string(),
                "redo not yet implemented".to_string()
            ]
        );
        assert!(t.perform_action("newButtonPressed"));
        assert!(!t.perform_action("unknown"));
        t.save_status_clicked();
        assert_eq!(t.save_status_clicks, 1);
        assert_eq!(
            TopBarPart::strings(),
            ["New", "More", "Tips", "login", "See project page", "Remix"]
        );
    }
}
