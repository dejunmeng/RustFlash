//! `mx.core.FlexVersion` 常量与 `ApplicationDomain` 查找结果的模型。
//!
//! 原版 `BitmapAsset` 构造器通过 `ApplicationDomain.currentDomain.hasDefinition`
//! 查找 `mx.core::FlexVersion`，并在 `compatibilityVersion >= VERSION_4_0` 时注册
//! `Event.ADDED` 监听。Rust 侧无 AVM2 域对象，改由宿主传入可选兼容版本号：
//! - `None`：域中不存在 `mx.core::FlexVersion`（或 `compatibilityVersion` 为 null）
//! - `Some(v)`：`FlexVersion.compatibilityVersion` 的值

/// `FlexVersion` 静态常量（Flex SDK 语义）。
pub struct FlexVersion;

impl FlexVersion {
    /// `VERSION_3_0 = 0x03000000`
    pub const VERSION_3_0: u32 = 0x0300_0000;
    /// `VERSION_4_0 = 0x04000000`
    pub const VERSION_4_0: u32 = 0x0400_0000;
    /// `VERSION_4_5 = 0x04050000`
    pub const VERSION_4_5: u32 = 0x0405_0000;
    /// `VERSION_4_6 = 0x04060000`
    pub const VERSION_4_6: u32 = 0x0406_0000;

    /// Scratch2 使用 Flex 4.5.1 SDK（类内 `VERSION = "4.5.1.21489"`），
    /// 运行时 `compatibilityVersion` 取 `VERSION_4_5`，因此默认满足 `>= VERSION_4_0`。
    pub const SCRATCH2_COMPATIBILITY_VERSION: u32 = Self::VERSION_4_5;
}
