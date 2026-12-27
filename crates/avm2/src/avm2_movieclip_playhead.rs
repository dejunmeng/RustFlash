//! Standalone Flash/Ruffle-style MovieClip playhead model for AVM2.
//!
//! Pure Rust and dependency-free. Frame numbers are 1-based everywhere except
//! `add_frame_script`, which uses Flash's 0-based frame index. The model owns
//! timeline definitions, playhead state, frame scripts, and depth-sorted child
//! placement/removal events; it does not depend on the AVM2 interpreter.

include!("avm2_movieclip_playhead/playhead_model.rs");
include!("avm2_movieclip_playhead/tests.rs");
