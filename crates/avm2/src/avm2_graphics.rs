//! Clean-room model of AS3 `flash.display.Graphics` and the `IGraphicsData`
//! drawing-data types, for the RustFlash AVM2 runtime.
//!
//! The module is `std`-only and AVM2-free: the host converts AVM2 values into
//! the neutral [`GArg`] argument model, calls the [`Graphics`] recorder
//! methods, and consumes the recorded [`DrawCommand`] list (plus
//! [`Graphics::bounds`] / [`Graphics::flatten`] geometry helpers).
//!
//! # Ground truth
//!
//! Semantics are derived from the Ruffle reference
//! (`tools/ruffle_ref/core/src/avm2/globals/flash/display/Graphics.as`,
//! `graphics.rs`, `GraphicsPath.as`, and the `Graphics*Fill`/`GraphicsStroke`/
//! `GraphicsTrianglePath` classes) and the trace fixtures under
//! `tools/ruffle_ref/tests/tests/swfs/avm2/graphics*`:
//!
//! * `graphics_draw_path` — `drawPath` error behaviour: odd total data length
//!   raises `ArgumentError` #2004 (even when the extra values are superfluous
//!   and even when the commands would never consume them); empty commands
//!   short-circuit without error; unknown command ids silently stop
//!   processing; winding must be exactly `"evenOdd"`/`"nonZero"` (case
//!   sensitive) or #2008 `"Parameter winding must be one of the accepted
//!   values."`.
//! * `graphics_bad_direct_commands` — `drawPath` with non-empty commands but
//!   empty data succeeds (the first `read_point` fails and processing stops);
//!   a `GraphicsPath` with odd data inside `drawGraphicsData` raises #2004.
//! * `graphics_draw_triangles` — the full validation matrix for
//!   `drawTriangles`/`GraphicsTrianglePath` (see [`draw_triangles`]); invalid
//!   or `null` culling raises #2004 from `drawTriangles` but #2008
//!   `"culling"` from the `GraphicsTrianglePath` draw path.
//! * `graphics_path` — `GraphicsPath` constructor/setter winding validation
//!   (#2008).
//! * `graphics_gradients_nulls` — `null` alphas/ratios fall back to 1.0 and
//!   evenly spaced ratios.
//! * `GraphicsStroke.as` — caps/joints/scaleMode setters reject unknown
//!   values with #2008 `"Parameter {name} must be one of the accepted
//!   values."`; note the stroke's caps default is `"none"` (unlike
//!   `lineStyle`, whose invalid/missing caps fall back to round).
//!
//! # Number coercion
//!
//! [`GArg::to_number`], [`GArg::to_u32`], [`GArg::to_bool`] and
//! [`GArg::to_string`] model the AVM2 coercions the reference implementation
//! applies (`coerce_to_number`, `coerce_to_u32`, `coerce_to_boolean`,
//! `coerce_to_string`), including the AS3 string-to-number grammar
//! (whitespace-trimmed, optional sign, decimal/hex, `Infinity`/`NaN`
//! literals; anything else is `NaN`).
//!
//! # Deliberate simplifications
//!
//! * Coordinates are plain `f64` pixels. Ruffle quantizes to Twips (1/20 px,
//!   i16 range); the quantization is not observable in the text corpus and is
//!   left to the host renderer.
//! * The recorder stores a flat command list plus the current fill/stroke
//!   state; Ruffle's per-fill-region bookkeeping (`Drawing::draw_command`
//!   closing pending fills on `MoveTo`) is renderer-side and not modelled.
//! * `flash.geom.Matrix` is reduced to [`Matrix2D`] (identity/default only);
//!   `createGradientBox` and friends are host concerns.
//! * `GraphicsShaderFill` is out of scope (Ruffle warns and treats shader
//!   fills as no-fill).
//! * The gradient default-ratio formula `(i * 255) / (length - 1)` divides by
//!   zero in the reference for a single color; this module guards it to 0.
//! * Miter limits are kept as `f64`; Ruffle quantizes to Fixed8 (1/256 px).
//! * `readGraphicsData` is a stub in Ruffle (always empty) and stays empty.
//! * `lineGradientStyle`/`lineBitmapStyle` set the *stroke's* fill and are
//!   no-ops when no stroke is active (mirroring `Drawing::set_line_fill_style`).

include!("avm2_graphics/graphics_model.rs");
include!("avm2_graphics/graphics_drawing.rs");
include!("avm2_graphics/tests.rs");
