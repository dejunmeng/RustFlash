//! Rust MXML 编译器前端：`MXML → IR → rustflash-flex typed_ui` 源码骨架。
//!
//! 这是独立 crate，便于 CLI 离线生成源码（推荐把生成结果提交到仓库）：
//!
//! ```text
//! cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs
//! cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs --layout flow
//! cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs --check
//! ```
//!
//! 设计约束：
//! - 组件映射单一来源：`catalog::CatalogEntry::codegen_kind()`（与 `markup::mxml` 运行时
//!   共用 `rustflash_flex::markup::catalog`）；
//! - `<mx:Rust>`（兼容别名 `<mx:Script>`）中的源码是**裸 Rust**，原样嵌入生成文件；
//!   事件处理器按函数签名自动接入 `Message::Xxx` / `update()`（见 `script` 模块）；
//! - 简单 `{state.x}` / `{x}` / `{model.x}` / `{this.x}` 绑定生成 `format!`/字段访问并补
//!   `State` 字段；复杂绑定只生成骨架；
//! - 布局支持 [`LayoutStrategy::Pixel`] 与 [`LayoutStrategy::Flow`]，优先级见 `codegen` 模块文档；
//! - 生成结果可被 `rustflash-flex` typed_ui 直接编译运行；`tests/parity.rs` 会将同一份 MXML
//!   的运行时 `load_mxml` 渲染结果与生成代码渲染结果做节点属性 + 像素比较，防止语义漂移。

mod script;
pub mod codegen;
pub mod ir;

pub use codegen::{generate_rust, generate_rust_with_warnings, GenerateOptions, LayoutStrategy};
pub use ir::{
    parse_mxml, parse_mxml_component, BindingExpr, BindingIr, DataProviderIr, Dimension, DocumentIr, EventIr,
    EventPayload, Geometry, NodeIr, SourceIr,
};

/// 解析 MXML 并直接生成 Rust 源码。
pub fn generate_from_mxml(src: &str, options: &GenerateOptions) -> Result<String, String> {
    let doc = if options.is_component_mode() {
        parse_mxml_component(src)?
    } else {
        parse_mxml(src)?
    };
    Ok(generate_rust(&doc, options))
}

/// 解析 MXML 并生成 Rust 源码，同时返回 IR 中的警告（供 CLI 打印）。
pub fn generate_with_warnings(
    src: &str,
    options: &GenerateOptions,
) -> Result<(String, Vec<String>), String> {
    let doc = if options.is_component_mode() {
        parse_mxml_component(src)?
    } else {
        parse_mxml(src)?
    };
    let (code, warnings) = generate_rust_with_warnings(&doc, options);
    Ok((code, warnings))
}
