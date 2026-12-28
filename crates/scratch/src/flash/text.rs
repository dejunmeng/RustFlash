//! `flash.text.*` 最小垫片：`Font`（`FontAsset` 的基类）。

/// `flash.text.Font` 最小模型（字体定义本身由渲染层持有，这里只保留运行时属性）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Font {
    /// `fontName`。默认 `"Times New Roman"`（Flash 设备字体默认值）。
    pub font_name: String,
    /// 是否已注册（`Font.registerFont` 后的运行时状态）。
    pub registered: bool,
}

impl Font {
    pub fn new() -> Self {
        Self {
            font_name: "Times New Roman".to_string(),
            registered: false,
        }
    }
    pub fn with_name(name: impl Into<String>) -> Self {
        Self {
            font_name: name.into(),
            registered: false,
        }
    }
    pub fn font_name(&self) -> &str {
        &self.font_name
    }
    pub fn set_font_name(&mut self, name: impl Into<String>) {
        self.font_name = name.into();
    }
    pub fn registered(&self) -> bool {
        self.registered
    }
    pub fn set_registered(&mut self, v: bool) {
        self.registered = v;
    }
}
