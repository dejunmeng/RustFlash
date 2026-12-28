//! `translation/` 的 Rust 移植：PO 翻译表与积木文案本地化。
//!
//! 原版内嵌 `Languages_ar/de/zh_CN`（`ByteArrayAsset`）；本 crate 直接从
//! `Legacy/Scratch/scratch-1.4.0.7.src/locale/*.po` 读取同样的 PO 文本。
//! 未加载语言时字典为空，`map` 原样返回输入（等价于英文界面）。

pub mod languages;
pub mod translatable_strings;
pub mod translator;

pub use translatable_strings::TranslatableStrings;
pub use translator::Translator;
