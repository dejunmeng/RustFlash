//! `mx.core.FontAsset`：`flash.text.Font` 的 Flex 嵌入字体资产。
//!
//! 原版为空构造 + 静态 `VERSION`，无额外成员；实现 `IFlexAsset`。
//! Rust 侧包装 [`Font`] 并通过 `Deref/DerefMut` 暴露字体属性。

use super::iflex_asset::{IFlexAsset, ASSET_VERSION};
use crate::flash::Font;
use std::ops::{Deref, DerefMut};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontAsset {
    font: Font,
}

impl IFlexAsset for FontAsset {}

impl FontAsset {
    pub const VERSION: &'static str = ASSET_VERSION;

    /// AS3 `FontAsset()`（`Font` 构造器默认 `fontName = "Times New Roman"`）。
    pub fn new() -> Self {
        Self { font: Font::new() }
    }

    pub fn with_name(name: impl Into<String>) -> Self {
        Self {
            font: Font::with_name(name),
        }
    }

    pub fn inner(&self) -> &Font {
        &self.font
    }
    pub fn inner_mut(&mut self) -> &mut Font {
        &mut self.font
    }
}

impl Deref for FontAsset {
    type Target = Font;
    fn deref(&self) -> &Font {
        &self.font
    }
}

impl DerefMut for FontAsset {
    fn deref_mut(&mut self) -> &mut Font {
        &mut self.font
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_deref() {
        let mut asset = FontAsset::new();
        assert_eq!(asset.font_name(), "Times New Roman");
        assert!(!asset.registered());
        assert_eq!(FontAsset::VERSION, "4.5.1.21489");
        fn assert_flex_asset<T: IFlexAsset>() {}
        assert_flex_asset::<FontAsset>();
        let dyn_asset: &dyn IFlexAsset = &asset;
        let _ = dyn_asset;

        asset.set_font_name("Arial");
        assert_eq!(asset.font_name(), "Arial");
        asset.set_registered(true);
        assert!(asset.registered());
        assert_eq!(asset.inner().font_name, "Arial");

        let named = FontAsset::with_name("SimSun");
        assert_eq!(named.font_name(), "SimSun");
        assert!(!named.registered());
    }
}
