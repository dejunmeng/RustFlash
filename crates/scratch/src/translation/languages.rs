//! `Languages.as` + `Languages_ar/de/zh_CN.as` 内嵌资源表。
//!
//! 原版类仅作为 `ByteArrayAsset` 占位，实际数据由编译器嵌入；本 crate 采用
//! `include_bytes!` 打包仓库内 `assets/scratch/locale` 的 PO 源文本
//! （无外部运行期文件依赖）。

pub const AR_PO: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/scratch/locale/ar.po"
));
pub const DE_PO: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/scratch/locale/de.po"
));
pub const ZH_CN_PO: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/scratch/locale/zh_CN.po"
));

/// 对应 `Languages[param1]`：返回内嵌语言 PO 数据。
pub fn language_data(lang: &str) -> Option<&'static [u8]> {
    match lang {
        "ar" => Some(AR_PO),
        "de" => Some(DE_PO),
        "zh_CN" => Some(ZH_CN_PO),
        _ => None,
    }
}

/// 当前构建中可切换的静态语言列表（原版 `Languages` 只有这三个常量）。
pub const BUILTIN_LANGUAGES: &[&str] = &["ar", "de", "zh_CN"];
