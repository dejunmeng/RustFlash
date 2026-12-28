//! `uiwidgets/VariableSettings.as` 的 Rust 移植：变量/列表的本地/全局/云端设置。
//!
//! 原版继承 `Sprite`，三个 `IconButton` 分别执行 `setLocal`/`setGlobal`/`setCloud`
//! 闭包；Rust 侧把按钮点击拆成 [`VariableSettings::click_local_button`] 等方法。
//! 标签为 `TextField` 数据模型，文字宽度用
//! `watchers::approx_text_width(…, 12, false)` 近似 `textWidth`。
//!
//! 保留的怪癖/逻辑：
//! - 构造时 `isLocal=false`、`isPersistent=false`，然后立刻 `updateButtons()`；
//! - 非持久分支中 `cloudButton.alpha` 会被设为 `isLocal ? 0.5 : 1`（覆盖
//!   `setDisabled` 设置的 0.2 透明度）；持久分支只把 `localButton` 禁用、
//!   `localLabel.alpha=0.5`，不改 `cloudLabel.alpha`；
//! - 构造函数先 `addButtons`（未登录时禁用 cloudButton），随后调用的
//!   `updateButtons` 在非持久、非本地状态下执行 `cloudButton.setDisabled(false,0.2)`
//!   又把它重新启用（原版顺序怪癖），因此未登录时云端按钮最终仍可点击；
//! - `isStage` 时隐藏本地按钮/标签，并把全局按钮/标签 x 坐标改到云端列，
//!   y 坐标保持全局行的 13/10；
//! - `drawLine` 在 `isStage` 时把线宽加 10。

use crate::css;
use crate::watchers::{approx_text_height, approx_text_width};
use super::icon_button::IconButton;

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsLabel {
    pub text: String,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub visible: bool,
}

impl SettingsLabel {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            width: approx_text_width(text, 12, false) as f64,
            height: approx_text_height(12) as f64,
            x: 0.0,
            y: 0.0,
            alpha: 1.0,
            visible: true,
        }
    }
    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
        self.width = approx_text_width(text, 12, false) as f64;
        self.height = approx_text_height(12) as f64;
    }
}

#[derive(Clone, Debug)]
pub struct VariableSettings {
    pub is_local: bool,
    pub is_persistent: bool,
    pub is_list: bool,
    pub is_stage: bool,
    pub logged_in: bool,
    pub local_button: IconButton,
    pub global_button: IconButton,
    pub cloud_button: IconButton,
    pub local_label: SettingsLabel,
    pub global_label: SettingsLabel,
    pub cloud_label: SettingsLabel,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub line_y: f64,
    pub line_width: f64,
    pub line_colors: [i32; 2],
}

impl VariableSettings {
    /// 对应 `new VariableSettings(isList, isStage, loggedIn)`。
    pub fn new(is_list: bool, is_stage: bool, logged_in: bool) -> Self {
        let mut s = Self {
            is_local: false,
            is_persistent: false,
            is_list,
            is_stage,
            logged_in,
            local_button: IconButton::new("setLocal", 10.0, 10.0, false),
            global_button: IconButton::new("setGlobal", 10.0, 10.0, false),
            cloud_button: IconButton::new("checkbox", 10.0, 10.0, false),
            local_label: SettingsLabel::new("For this sprite only"),
            global_label: SettingsLabel::new("For all sprites"),
            cloud_label: SettingsLabel::new("Cloud variable (stored on server)"),
            width: 0.0,
            height: 0.0,
            x: 0.0,
            y: 0.0,
            line_y: 36.0,
            line_width: 0.0,
            line_colors: [13_684_944, 9_474_192],
        };
        // addLabels
        if s.is_list {
            let text = s.cloud_label.text.replace("variable", "list");
            s.cloud_label.set_text(&text);
        }
        // addButtons
        if !s.logged_in {
            let text = s.cloud_label.text.replace("stored on server", "requires login");
            s.cloud_label.set_text(&text);
            s.cloud_button.set_disabled(true, 0.2);
        }
        s.fix_layout();
        s.draw_line();
        s.update_buttons();
        s
    }

    /// 对应私有 `updateButtons()`。
    pub fn update_buttons(&mut self) {
        if self.is_persistent {
            self.is_local = false;
            self.cloud_button.set_on(true);
            self.local_button.set_disabled(true, 0.2);
            self.local_label.alpha = 0.5;
        } else {
            self.cloud_button.set_disabled(self.is_local, 0.2);
            let alpha = if self.is_local { 0.5 } else { 1.0 };
            self.cloud_label.alpha = if self.is_local { 0.5 } else { 1.0 };
            self.cloud_button.alpha = alpha;
            self.local_button.set_on(self.is_local);
            self.local_button.set_disabled(false, 0.2);
            self.local_label.alpha = 1.0;
        }
        self.global_button.set_on(!self.is_local);
    }

    /// 对应私有 `fixLayout()`。
    pub fn fix_layout(&mut self) {
        // 全局行
        let mut x = 0.0;
        let mut y = 10.0;
        self.global_button.x = x;
        self.global_button.y = y + 3.0;
        x += 16.0;
        self.global_label.x = x;
        self.global_label.y = y;
        x += self.global_label.width + 20.0;
        self.local_button.x = x;
        self.local_button.y = y + 3.0;
        x += 16.0;
        self.local_label.x = x;
        self.local_label.y = y;
        // 云端行
        x = 15.0;
        y = 45.0;
        self.cloud_button.x = x;
        self.cloud_button.y = y + 3.0;
        x += 16.0;
        self.cloud_label.x = x;
        self.cloud_label.y = y;
        if self.is_stage {
            self.local_button.visible = false;
            self.local_label.visible = false;
            self.global_button.x = self.cloud_button.x;
            self.global_label.x = self.cloud_label.x;
        }
        self.update_bounds();
    }

    fn update_bounds(&mut self) {
        let mut max_x = 0.0f64;
        if self.local_label.visible {
            max_x = max_x.max(self.local_label.x + self.local_label.width);
        }
        if self.global_label.visible {
            max_x = max_x.max(self.global_label.x + self.global_label.width);
        }
        if self.cloud_label.visible {
            max_x = max_x.max(self.cloud_label.x + self.cloud_label.width);
        }
        if self.local_button.visible {
            max_x = max_x.max(self.local_button.x + self.local_button.width);
        }
        if self.global_button.visible {
            max_x = max_x.max(self.global_button.x + self.global_button.width);
        }
        if self.cloud_button.visible {
            max_x = max_x.max(self.cloud_button.x + self.cloud_button.width);
        }
        self.width = max_x;
        self.height = self.cloud_label.y + self.cloud_label.height;
    }

    /// 对应私有 `drawLine()`。
    pub fn draw_line(&mut self) {
        self.line_y = 36.0;
        let mut w = self.width;
        if self.is_stage {
            w += 10.0;
        }
        self.line_width = w;
        self.height = self.height.max(38.0);
    }

    /// `getRect(this)` 近似：返回 `(x, y, width, height)`。
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        (self.x, self.y, self.width, self.height)
    }

    fn run_local_callback(&mut self) {
        self.is_local = true;
        self.update_buttons();
    }
    fn run_global_callback(&mut self) {
        self.is_local = false;
        self.update_buttons();
    }
    fn run_cloud_callback(&mut self) {
        self.is_persistent = !self.is_persistent;
        self.update_buttons();
    }

    /// 模拟点击本地按钮（`IconButton` 点击回调 `setLocal`）；禁用时不触发。
    pub fn click_local_button(&mut self) -> bool {
        let clicked = self.local_button.click(false);
        if clicked {
            self.run_local_callback();
        }
        clicked
    }

    /// 模拟点击全局按钮（`setGlobal`）。
    pub fn click_global_button(&mut self) -> bool {
        let clicked = self.global_button.click(false);
        if clicked {
            self.run_global_callback();
        }
        clicked
    }

    /// 模拟点击云端复选框（`setCloud` 切换 `isPersistent`）；未登录禁用时不触发。
    pub fn click_cloud_button(&mut self) -> bool {
        let clicked = self.cloud_button.click(false);
        if clicked {
            self.run_cloud_callback();
        }
        clicked
    }
}

/// `CSS.normalTextFormat` 引用保持（说明标签使用 12 号普通文本）。
#[allow(dead_code)]
fn _normal_font_size() -> f64 {
    css::normal_text_format().size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_login_list_and_cloud_text() {
        let s = VariableSettings::new(false, false, false);
        assert_eq!(s.local_label.text, "For this sprite only");
        assert_eq!(s.global_label.text, "For all sprites");
        // 非列表 + 未登录：stored on server -> requires login
        assert_eq!(s.cloud_label.text, "Cloud variable (requires login)");
        // addButtons 曾 setDisabled(true,0.2)，但构造末尾 updateButtons 的
        // 非持久分支 setDisabled(false,0.2) 又把它启用，alpha 被覆盖为 1。
        assert!(!s.cloud_button.is_disabled());
        assert_eq!(s.cloud_button.alpha, 1.0);
        assert!(s.global_button.is_on());
        assert!(!s.local_button.is_on());

        let s2 = VariableSettings::new(true, false, true);
        assert_eq!(s2.cloud_label.text, "Cloud list (stored on server)");
        assert!(!s2.cloud_button.is_disabled());

        // 未登录时云端按钮被 updateButtons 重新启用（原版顺序怪癖），
        // 点击仍会切换 isPersistent。
        let mut s3 = VariableSettings::new(false, false, false);
        assert!(s3.click_cloud_button());
        assert!(s3.is_persistent);
    }

    #[test]
    fn layout_buttons_stage_and_clicks() {
        let mut s = VariableSettings::new(false, false, true);
        // 全局行 x: 0 -> 16 -> 16+w_global+20 -> local button -> +16 label
        assert_eq!(s.global_button.x, 0.0);
        assert_eq!(s.global_button.y, 13.0);
        let w_global = approx_text_width("For all sprites", 12, false) as f64;
        assert_eq!(s.global_label.x, 16.0);
        assert_eq!(s.global_label.y, 10.0);
        assert_eq!(s.local_button.x, 16.0 + w_global + 20.0);
        assert_eq!(s.local_button.y, 13.0);
        assert_eq!(s.local_label.x, s.local_button.x + 16.0);
        assert_eq!(s.local_label.y, 10.0);
        // 云端行
        assert_eq!(s.cloud_button.x, 15.0);
        assert_eq!(s.cloud_button.y, 48.0);
        assert_eq!(s.cloud_label.x, 31.0);
        assert_eq!(s.cloud_label.y, 45.0);
        assert_eq!(s.line_y, 36.0);
        assert_eq!(s.line_colors, [13_684_944, 9_474_192]);
        assert_eq!(s.line_width, s.width);

        // 点击 local: isLocal=true，更新按钮禁用/透明度
        assert!(s.click_local_button());
        assert!(s.is_local);
        assert!(s.local_button.is_on());
        assert!(!s.global_button.is_on());
        // 非持久分支 cloudButton 被 setDisabled(true,0.2)，随后 alpha 被覆盖为 0.5
        assert!(s.cloud_button.is_disabled());
        assert_eq!(s.cloud_button.alpha, 0.5);
        assert_eq!(s.cloud_label.alpha, 0.5);
        assert_eq!(s.local_label.alpha, 1.0);
        // 点击 global
        assert!(s.click_global_button());
        assert!(!s.is_local);
        assert!(s.global_button.is_on());
        assert!(!s.cloud_button.is_disabled());
        assert_eq!(s.cloud_button.alpha, 1.0);
        assert_eq!(s.cloud_label.alpha, 1.0);
        // 点击 cloud -> persistent
        assert!(s.click_cloud_button());
        assert!(s.is_persistent);
        assert!(!s.is_local);
        assert!(s.cloud_button.is_on());
        assert!(s.local_button.is_disabled());
        assert_eq!(s.local_label.alpha, 0.5);
        // 持久分支不修改 cloudLabel.alpha（保留前一值 1.0）
        assert_eq!(s.cloud_label.alpha, 1.0);
        // 再点击 cloud -> 非持久（isLocal 已被清为 false）
        assert!(s.click_cloud_button());
        assert!(!s.is_persistent);
        assert!(!s.is_local);

        // isStage 布局
        let st = VariableSettings::new(false, true, true);
        assert!(!st.local_button.visible);
        assert!(!st.local_label.visible);
        assert_eq!(st.global_button.x, st.cloud_button.x);
        assert_eq!(st.global_label.x, st.cloud_label.x);
        assert_eq!(st.global_button.y, 13.0); // y 保持全局行
        assert_eq!(st.global_label.y, 10.0);
        assert_eq!(st.line_width, st.width + 10.0);
    }
}
