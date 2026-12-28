//! `blocks/` 的 Rust 移植：积木模型（Block / BlockArg / BlockIO / BlockShape 运行时部分）。
//!
//! UI 绘制细节（BlockShape 的矢量轮廓、TextField 布局）留给后续 UI 子系统；
//! 这里保留积木树、参数、子栈以及 `BlockIO` 的 JSON 互转（Scratch 2.0 `.sb2` 格式）。

pub mod block;
pub mod block_shape;
pub mod block_arg;
pub mod block_io;

pub use block::{block_ref, walk_blocks, Arg, Block, BlockRef};
pub use block_io::make_block;
pub use block_arg::BlockArg;
pub use block_io::BlockIO;
