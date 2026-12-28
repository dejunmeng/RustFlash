//! `rustflash-scratch`：Legacy `Legacy/Scratch/Scratch2/mx/` 的 Rust 移植（Scratch2 的 mx 子集）。
//!
//! 原目录是 Scratch2 编译产物附带的最小 Flex `mx.*` 包，包含 10 个 AS3 文件：
//!
//! | AS3 文件 | Rust 位置 |
//! |---|---|
//! | `mx/core/IFlexAsset.as` | [`core::IFlexAsset`] |
//! | `mx/core/IFlexDisplayObject.as` | [`core::IFlexDisplayObject`] |
//! | `mx/core/ILayoutDirectionElement.as` | [`core::ILayoutDirectionElement`] |
//! | `mx/core/IRepeaterClient.as` | [`core::IRepeaterClient`] |
//! | `mx/core/IAssetLayoutFeatures.as` | [`core::IAssetLayoutFeatures`] |
//! | `mx/core/BitmapAsset.as` | [`core::BitmapAsset`] |
//! | `mx/core/FlexBitmap.as` | [`core::FlexBitmap`] |
//! | `mx/core/ByteArrayAsset.as` | [`core::ByteArrayAsset`] |
//! | `mx/core/FontAsset.as` | [`core::FontAsset`] |
//! | `mx/utils/NameUtil.as` | [`utils::NameUtil`] |
//!
//! 运行时依赖但原目录未包含的类以最小垫片提供：
//! - [`flash`]：`BitmapData`、`DisplayObjectBase`（`flash.display.Bitmap/DisplayObject`）、
//!   `Matrix`/`Matrix3D`/`Transform`/`Point`/`Rectangle`、`Font`、`ByteArray`
//! - [`core::AdvancedLayoutFeatures`]：`mx.core.AdvancedLayoutFeatures`（Flex 4 实现）
//! - [`core::FlexVersion`]：`mx.core.FlexVersion` 常量模型
//! - [`utils::MatrixUtil`]：`mx.utils.MatrixUtil.transformSize`
//!
//! 本 crate 不依赖 AVM2/渲染器：显示对象父子关系/舞台/布局方向通过宿主维护的
//! [`flash::DisplayObjectSnapshot`] 祖先链快照表达（`DisplayObjectBase::set_ancestors`）。
//! 各模块文档记录了原版保留的怪癖与移植约定。

pub mod app;
pub mod blocks;
pub mod core;
pub mod css;
pub mod editor;
pub mod filters;
mod font5x7;
pub mod flash;
pub mod interpreter;
pub mod json;
pub mod obj_reader;
pub mod old_project_reader;
pub mod primitives;
pub mod project_io;
pub mod render;
pub mod scratch;
pub mod sound;
pub mod soundedit;
pub mod specs;
pub mod specs_data;
pub mod svgeditor;
pub mod svgutils;
pub mod translation;
pub mod ui;
pub mod uiwidgets;
pub mod utils;
pub mod value;
pub mod watchers;
pub mod webcamui;

/// wasm C-ABI 导出（`web/scratch.html` 使用）。
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use crate::core::{
    AdvancedLayoutFeatures, BitmapAsset, ByteArrayAsset, FlexBitmap, FlexVersion, FontAsset,
    IAssetLayoutFeatures, IFlexAsset, IFlexDisplayObject, ILayoutDirectionElement, IRepeaterClient,
    ASSET_VERSION,
};
pub use crate::flash::{
    BitmapData, ByteArray, DisplayObjectBase, DisplayObjectSnapshot, Font, Matrix, Matrix3D, Point,
    Rectangle, Transform, Vector3D,
};
pub use crate::utils::{MatrixUtil, NameUtil};

pub use app::{JsCall, SaveDone, Scratch, ScratchApp};
