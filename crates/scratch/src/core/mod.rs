//! `mx.core`：Legacy `Legacy/Scratch/Scratch2/mx/core/` 的移植。
//!
//! 接口与类一一对应原 AS3 文件：
//! - `IFlexAsset` / `IFlexDisplayObject` / `ILayoutDirectionElement` /
//!   `IRepeaterClient` / `IAssetLayoutFeatures`
//! - `FlexBitmap` / `BitmapAsset` / `ByteArrayAsset` / `FontAsset`
//! - `FlexVersion`（`BitmapAsset` 构造器依赖的 `ApplicationDomain` 查找模型）
//! - `AdvancedLayoutFeatures`（`IAssetLayoutFeatures` 的 Flex 4 实现，原版在
//!   Flex 框架 SWC 中，`BitmapAsset` 运行时查找）

pub mod advanced_layout_features;
pub mod bitmap_asset;
pub mod byte_array_asset;
pub mod flex_bitmap;
pub mod flex_version;
pub mod font_asset;
pub mod iasset_layout_features;
pub mod iflex_asset;
pub mod iflex_display_object;
pub mod ilayout_direction_element;
pub mod irepeater_client;

pub use advanced_layout_features::AdvancedLayoutFeatures;
pub use bitmap_asset::BitmapAsset;
pub use byte_array_asset::ByteArrayAsset;
pub use flex_bitmap::FlexBitmap;
pub use flex_version::FlexVersion;
pub use font_asset::FontAsset;
pub use iasset_layout_features::IAssetLayoutFeatures;
pub use iflex_asset::{IFlexAsset, ASSET_VERSION};
pub use iflex_display_object::IFlexDisplayObject;
pub use ilayout_direction_element::ILayoutDirectionElement;
pub use irepeater_client::IRepeaterClient;
