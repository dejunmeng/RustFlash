//! `myas3.controls.IconButton` + `IconButtonSkin`：带图标的 Spark Button 模型。
//!
//! AS3 中 `IconButton` 继承 `spark.components.Button` 并以 `IconButtonSkin`
//! 为皮肤（状态 `up/over/down/disabled`、图标部件 `iconElement` 与
//! `labelDisplay`、圆角 2）。本移植保留部件绑定语义：`icon` 设置后若
//! `iconElement` 已创建则立即同步，部件后加入时同样同步。

pub struct IconButton {
    label: String,
    icon: Option<String>,
    skin_class: &'static str,
    icon_element_source: Option<String>,
    icon_element_created: bool,
}

impl IconButton {
    pub const SKIN_CLASS: &'static str = "IconButtonSkin";

    pub fn new() -> Self {
        Self {
            label: String::new(),
            icon: None,
            skin_class: Self::SKIN_CLASS,
            icon_element_source: None,
            icon_element_created: false,
        }
    }

    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = label.into();
    }
    pub fn icon(&self) -> Option<&str> {
        self.icon.as_deref()
    }
    pub fn set_icon(&mut self, icon: Option<String>) {
        self.icon = icon.clone();
        if self.icon_element_created {
            self.icon_element_source = icon;
        }
    }
    pub fn skin_class(&self) -> &'static str {
        self.skin_class
    }
    pub fn icon_element_source(&self) -> Option<&str> {
        self.icon_element_source.as_deref()
    }

    /// 对应 AS3 `partAdded`：皮肤部件加入时把 `icon` 同步到 `iconElement`。
    pub fn part_added(&mut self, part_name: &str) {
        if part_name == "iconElement" {
            self.icon_element_created = true;
            if let Some(icon) = self.icon.clone() {
                self.icon_element_source = Some(icon);
            }
        }
    }
}

impl Default for IconButton {
    fn default() -> Self {
        Self::new()
    }
}

/// `IconButtonSkin.mxml` 的静态描述（布局/渐变细节由皮肤渲染层负责）。
#[derive(Clone, Debug, PartialEq)]
pub struct IconButtonSkin {
    pub min_width: f32,
    pub min_height: f32,
    pub corner_radius: f32,
    pub states: Vec<&'static str>,
    pub parts: Vec<&'static str>,
}

impl Default for IconButtonSkin {
    fn default() -> Self {
        Self {
            min_width: 21.0,
            min_height: 21.0,
            corner_radius: 2.0,
            states: vec!["up", "over", "down", "disabled"],
            parts: vec!["iconElement", "labelDisplay"],
        }
    }
}