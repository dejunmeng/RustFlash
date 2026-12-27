use crate::bitmap::BitmapData;
use crate::geom::{fmul, fdiv, ColorTransform, Matrix, SPoint, SRect, STransform, FIXED_1};
use crate::raster::{ClipRef, Raster};
use crate::sound::{SoundEvent, StreamState};
use crate::shapes::{
    build_button, build_character, build_edit_text_object, BuildCtx, EdgeDef, ObjectCache, FILL_EDGE,
    FILL_EVEN_ODD, FILL_WINDING,
};
use crate::swf::{
    Character, EditTextDef, Filter, PlaceTag, Tag, PLACE_CHARACTER, PLACE_CLIP_DEPTH, PLACE_CXFORM,
    PLACE_MATRIX, PLACE_MOVE, PLACE_RATIO,
};
use crate::textedit::{build_layout, string_to_text, EditKey, EditLayout, EditState};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub const SCALE_SHOW_ALL: u8 = 0;
pub const SCALE_NO_BORDER: u8 = 1;
pub const SCALE_EXACT_FIT: u8 = 2;
pub const SCALE_NO_SCALE: u8 = 3;

pub struct SObject {
    pub alive: bool,
    pub parent: Option<usize>,
    pub above: Option<usize>,
    pub bottom_child: Option<usize>,
    pub thread: Option<usize>,
    /// Timeline thread that placed this object (used for EditText variables).
    pub owner_thread: Option<usize>,
    pub dev_bounds: SRect,
    pub visible: bool,
    pub state: u8,
    pub character: Option<Rc<Character>>,
    pub depth: u16,
    pub ratio: u16,
    pub clip_depth: u16,
    pub puppet: bool,
    pub name: Option<String>,
    pub xform: STransform,
    /// Combined world transform from the last prepass.
    pub world: STransform,
    pub cache: Option<ObjectCache>,
    /// SWF blend mode byte (0 = normal; 1 normalized to 0; 2..=14 per Ruffle).
    pub blend_mode: u8,
    /// Display-object filter chain (PlaceObject3 / AVM2 filters).
    pub filters: Vec<Filter>,
    /// Live EditText state (text buffer, selection, scroll).
    pub edit: Option<EditState>,
    /// Bounds of `cache` in hi-res device coordinates of the last build.
    pub needs_redraw: bool,
    /// Unique generation id for this placement/instance (changes whenever
    /// the pool slot is allocated or replaced at a depth).
    pub uid: u64,
}

impl SObject {
    fn empty() -> Self {
        Self {
            alive: false,
            parent: None,
            above: None,
            bottom_child: None,
            thread: None,
            owner_thread: None,
            dev_bounds: SRect::empty(),
            visible: true,
            state: 0,
            character: None,
            depth: 0,
            ratio: 0,
            clip_depth: 0,
            puppet: false,
            name: None,
            xform: STransform::identity(),
            world: STransform::identity(),
            cache: None,
            blend_mode: 0,
            filters: Vec::new(),
            edit: None,
            needs_redraw: true,
            uid: 0,
        }
    }
}

pub struct ScriptThread {
    pub alive: bool,
    pub tags: Rc<Vec<Tag>>,
    pub root_object: Option<usize>,
    pub pos: usize,
    pub cur_frame: i32,
    pub at_end: bool,
    seeking: bool,
    pub current_label: Option<String>,
    pub layer_depth: u16,
    pub num_frames: u16,
    pub playing: bool,
    pub loop_: bool,
    pub id: i32,
    pub next: Option<usize>,
}

#[derive(Clone)]
pub struct PlaceInfo {
    pub flags: u8,
    pub depth: u16,
    pub character: Option<Rc<Character>>,
    pub fx: STransform,
    pub ratio: u16,
    pub name: Option<String>,
    pub clip_depth: u16,
    /// SWF blend mode for the placement (`PLACE2_HAS_BLEND_MODE`).
    pub blend_mode: Option<u8>,
    /// Filter list for the placement (`PLACE2_HAS_FILTER_LIST`).
    pub filters: Option<Vec<Filter>>,
}

impl Default for PlaceInfo {
    fn default() -> Self {
        Self {
            flags: 0,
            depth: 0,
            character: None,
            fx: STransform::identity(),
            ratio: 0,
            name: None,
            clip_depth: 0,
            blend_mode: None,
            filters: None,
        }
    }
}

pub struct DisplayList {
    pub dictionary: HashMap<u16, Rc<Character>>,
    pub jpeg_tables: Vec<u8>,
    pub bitmaps: HashMap<u16, Option<Rc<BitmapData>>>,
    pub objects: Vec<SObject>,
    free_objects: Vec<usize>,
    /// Ordered child index per parent (depth -> object) for O(log n) place/move/remove.
    child_index: HashMap<usize, BTreeMap<u16, usize>>,
    pub threads: Vec<Option<ScriptThread>>,
    free_threads: Vec<usize>,
    pub first_thread: Option<usize>,
    pub root: usize,
    pub camera: STransform,
    pub antialias: bool,
    pub view_w: usize,
    pub view_h: usize,
    pub bg: u32,
    pub frame: SRect,
    pub scale_mode: u8,
    pub pending_actions: Vec<(usize, Rc<Vec<u8>>)>,
    next_thread_id: i32,
    /// Counter for auto-generated `instanceN` names (Ruffle
    /// `instance_counter`, starting at 0).
    instance_counter: i32,
    /// ScriptLimits `max_recursion` (0 = unset, use default 255).
    pub max_recursion: u32,
    /// Monotonic counter for SObject placement generation ids.
    next_uid: u64,
    pub play_count: u64,
    /// Dirty rectangles in hi-res device coordinates (already padded/clipped).
    pub dirty_rects: Vec<SRect>,
    pub force_full: bool,
    pub needs_prepass: bool,
    /// Currently focused EditText object and cursor blink phase.
    pub focus_edit: Option<usize>,
    pub cursor_on: bool,
    /// Queued sound commands (StartSound tags, button sounds, StopAllSounds).
    pub sound_events: Vec<SoundEvent>,
    /// Accumulated streaming-audio state (SoundStreamHead/SoundStreamBlock).
    pub stream: StreamState,
    /// When set, the object with this uid skips its own filter pass (used
    /// while rendering that object's subtree into an offscreen layer).
    pub filter_bypass: Option<u64>,
}

