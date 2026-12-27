//! flexlib.mdi.effects.effectClasses：窗口组效果项（MDIGroupEffectItem）。

use crate::flexlib::containers::MDIWindow;

/// 单个窗口在组效果（tile / cascade）中的起止位置与尺寸。
#[derive(Clone, Debug)]
pub struct MDIGroupEffectItem {
    pub window: MDIWindow,
    pub move_to: (f32, f32),
    pub width_from: f32,
    pub width_to: f32,
    pub height_from: f32,
    pub height_to: f32,
}

impl PartialEq for MDIGroupEffectItem {
    fn eq(&self, other: &Self) -> bool {
        self.window.title == other.window.title
            && self.window.rect() == other.window.rect()
            && self.move_to == other.move_to
            && self.width_from == other.width_from
            && self.width_to == other.width_to
            && self.height_from == other.height_from
            && self.height_to == other.height_to
    }
}

impl MDIGroupEffectItem {
    pub fn new(window: MDIWindow) -> Self {
        let width = window.width;
        let height = window.height;
        Self {
            window,
            move_to: (0.0, 0.0),
            width_from: width,
            width_to: width,
            height_from: height,
            height_to: height,
        }
    }

    pub fn set_window_size(&mut self) {
        self.window.width = self.width_to;
        self.window.height = self.height_to;
    }

    pub fn is_correct_size(&self) -> bool {
        self.window.width == self.width_to && self.window.height == self.height_to
    }

    pub fn is_correct_position(&self) -> bool {
        self.window.x == self.move_to.0 && self.window.y == self.move_to.1
    }

    pub fn is_in_place(&self) -> bool {
        self.is_correct_size() && self.is_correct_position()
    }

    /// 把目标位置与尺寸应用到窗口。
    pub fn apply(&mut self) {
        self.window.x = self.move_to.0;
        self.window.y = self.move_to.1;
        self.set_window_size();
    }
}
