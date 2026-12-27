//! Clean-room, std-only CPU model of Flash Stage3D for future
//! AVM2 integration and unit tests.
//!
//! Scope:
//! * `Context3D` state machine: back buffer, culling, depth
//!   test/write, blending, scissor, viewport, clear values,
//!   colour masks, vertex buffers / index buffer / program /
//!   textures, `configureBackBuffer`, `present`, `dispose`.
//! * `VertexBuffer3D`, `IndexBuffer3D`, `Program3D` (minimal
//!   AGAL interpreter), `Texture`, `CubeTexture`,
//!   `RectangleTexture`, `VideoTexture` with byte-array uploads
//!   and reference semantics (uploads copy data in; buffers are
//!   shared by handle).
//! * `drawTriangles`: CPU software rasterizer into a BGRA
//!   back buffer with perspective-correct attribute
//!   interpolation, texture sampling, depth testing, blending,
//!   scissor and colour masks.
//! * `setRenderToTexture` / `copyToBitmapData`.
//! * Constants mirroring the `flash.display3D.Context3D*`
//!   classes; errors follow the Ruffle #2004/#2005/#2006
//!   convention.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_stage3d.rs`.

include!("avm2_stage3d/stage3d_cpu.rs");
include!("avm2_stage3d/tests.rs");
