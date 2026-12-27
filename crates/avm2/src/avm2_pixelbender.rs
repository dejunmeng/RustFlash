//! Pixel Bender bytecode support: a clean-room `.pbj` parser and CPU
//! shader interpreter (ported from Ruffle's `render/pixel_bender` +
//! `render/naga-pixelbender` semantics). Pure Rust, no dependencies —
//! also buildable standalone with `rustc --edition 2021 --lib src/avm2_pixelbender.rs`.

pub mod pbj_parser;
pub mod pbj_vm;
