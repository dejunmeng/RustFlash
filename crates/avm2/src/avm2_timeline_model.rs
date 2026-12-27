//! Clean-room, std-only AVM2/MovieClip timeline playback model.
//!
//! This module is a standalone vertical slice for the `RustFlash` runtime. It
//! models timeline definitions, depth-based display-object lifetimes, scene and
//! label lookup, playback/goto operations, frame scripts, and the AVM2 frame
//! lifecycle. It deliberately does not depend on the AVM2 interpreter or on
//! Ruffle: host code supplies frame-script and lifecycle callbacks and receives
//! an ordered event log.
//!
//! Frame numbers in the public API are 1-based. `add_frame_script` is the
//! exception: its frame argument is the Flash API's 0-based frame index.

include!("avm2_timeline_model/timeline_api.rs");
include!("avm2_timeline_model/timeline_playback.rs");
