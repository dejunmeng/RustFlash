//! Clean-room SWF shape geometry utilities for AVM2 display and hit testing.
//!
//! This standalone module uses `std` only. Shape records and twip rectangles
//! use integer SWF twips; geometric calculations and affine matrices use f64
//! pixel coordinates. A twip is 1/20 pixel (`TWIPS_PER_PIXEL`).
//!
//! The module deliberately keeps renderer concerns (tessellation, shaders,
//! gradient rasterization, and display-list ownership) out of the geometry
//! model. It provides the geometry needed by a later AVM2 integration.

include!("avm2_shape_geometry/geometry.rs");
include!("avm2_shape_geometry/tests.rs");
