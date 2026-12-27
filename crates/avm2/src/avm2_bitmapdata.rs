//! Clean-room, std-only CPU model of AS3 `flash.display.
//! BitmapData` (premultiplied ARGB `u32` storage) plus the
//! `BitmapDataChannel`, `Bitmap`, `BitmapEncoding` and
//! `PixelSnapping` parameter semantics exercised by the Ruffle
//! `bitmap*` / `bitmapdata_*` corpus tests.
//!
//! Behaviour follows Ruffle's `flash/display/bitmap_data.rs`
//! and `bitmap/operations.rs` where the corpus pins it down:
//! * Sizes are coerced with ToUint32 and must be valid
//!   (`0..=8192`), otherwise Error #2015; disposed access also
//!   raises #2015.
//! * `getPixel` returns 24-bit straight RGB; `getPixel32` returns
//!   straight ARGB; out-of-bounds reads return `0`.
//! * `setPixel` preserves the existing alpha; `setPixel32`
//!   stores the full value (alpha forced to `0xFF` when the
//!   bitmap is opaque).
//! * `getPixels`/`setPixels` use big-endian ARGB byte order.
//! * `noise` uses Ruffle's seeded Lehmer PRNG; `perlinNoise` uses a
//!   deterministic seeded lattice hash so tests can pin behaviour.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_bitmapdata.rs`.

include!("avm2_bitmapdata/primitives.rs");
include!("avm2_bitmapdata/pixel_ops.rs");
include!("avm2_bitmapdata/tests.rs");
