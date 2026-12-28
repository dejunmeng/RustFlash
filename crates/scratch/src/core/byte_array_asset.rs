//! `mx.core.ByteArrayAsset`：`flash.utils.ByteArray` 的 Flex 嵌入字节数组资产。
//!
//! 原版为空构造 + 静态 `VERSION`，无额外成员；实现 `IFlexAsset`。
//! Rust 侧包装 [`ByteArray`] 并通过 `Deref/DerefMut` 暴露其读写接口。

use super::iflex_asset::{IFlexAsset, ASSET_VERSION};
use crate::flash::ByteArray;
use std::ops::{Deref, DerefMut};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ByteArrayAsset {
    bytes: ByteArray,
}

impl IFlexAsset for ByteArrayAsset {}

impl ByteArrayAsset {
    pub const VERSION: &'static str = ASSET_VERSION;

    /// AS3 `ByteArrayAsset()`：空字节数组，position = 0。
    pub fn new() -> Self {
        Self {
            bytes: ByteArray::new(),
        }
    }

    pub fn from_slice(data: &[u8]) -> Self {
        Self {
            bytes: ByteArray::from_slice(data),
        }
    }

    pub fn inner(&self) -> &ByteArray {
        &self.bytes
    }
    pub fn inner_mut(&mut self) -> &mut ByteArray {
        &mut self.bytes
    }
}

impl Deref for ByteArrayAsset {
    type Target = ByteArray;
    fn deref(&self) -> &ByteArray {
        &self.bytes
    }
}

impl DerefMut for ByteArrayAsset {
    fn deref_mut(&mut self) -> &mut ByteArray {
        &mut self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_constructor_and_marker() {
        let asset = ByteArrayAsset::new();
        assert_eq!(asset.length(), 0);
        assert_eq!(asset.position(), 0);
        assert_eq!(ByteArrayAsset::VERSION, "4.5.1.21489");
        fn assert_flex_asset<T: IFlexAsset>() {}
        assert_flex_asset::<ByteArrayAsset>();
        let dyn_asset: &dyn IFlexAsset = &asset;
        let _ = dyn_asset;
    }

    #[test]
    fn deref_exposes_byte_array_methods() {
        let mut asset = ByteArrayAsset::new();
        asset.write_byte(0x12);
        asset.write_unsigned_int(0x0403_0201);
        assert_eq!(asset.length(), 5);
        assert_eq!(asset.position(), 5);
        asset.set_position(0);
        assert_eq!(asset.read_byte(), Some(0x12));
        assert_eq!(asset.read_unsigned_int(), Some(0x0403_0201));
        assert_eq!(asset.read_byte(), None);
        assert_eq!(asset.bytes_available(), 0);
    }

    #[test]
    fn from_slice_and_length_ops() {
        let mut asset = ByteArrayAsset::from_slice(&[1, 2, 3]);
        assert_eq!(asset.as_slice(), &[1, 2, 3]);
        asset.set_length(5);
        assert_eq!(asset.as_slice(), &[1, 2, 3, 0, 0]);
        asset.set_position(1);
        asset.set_length(2);
        assert_eq!(asset.length(), 2);
        // 截断到比 position 更短时，position 夹到新长度。
        assert_eq!(asset.position(), 1);
        asset.clear();
        assert_eq!(asset.length(), 0);
        assert_eq!(asset.position(), 0);
        assert_eq!(asset.inner().length(), 0);
        asset.inner_mut().write_byte(9);
        assert_eq!(asset.as_slice(), &[9]);
        asset.write_bytes(&[7, 8]);
        assert_eq!(asset.as_slice(), &[9, 7, 8]);
    }
}
