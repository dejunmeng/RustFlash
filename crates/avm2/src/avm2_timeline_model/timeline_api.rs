use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::rc::Rc;

/// A one-based timeline frame number.
pub type FrameNumber = u32;
/// A SWF depth.
pub type Depth = u16;
/// A SWF character (symbol) identifier.
pub type CharacterId = u16;
/// Stable identity of a movie-clip instance in the model.
pub type ClipId = u64;
/// Stable identity of a display-object child in the model.
pub type ChildId = u64;
/// Identifies a registered frame-script callback.
pub type ScriptId = u64;

/// Bound on definition allocation and nested goto recursion. These keep
/// malformed host input from causing pathological allocations or recursion.
pub const MAX_FRAMES: u32 = 100_000;
pub const MAX_REENTRANCY: usize = 64;

/// Whether a goto leaves the clip playing or stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopOrPlay {
    Stop,
    Play,
}

/// AVM2 frame lifecycle phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramePhase {
    Idle,
    Enter,
    Construct,
    FrameScripts,
    Exit,
}

/// A frame number or label accepted by goto methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameSelector {
    /// A scene-local, 1-based frame number.
    Frame(u32),
    /// A case-sensitive AVM2 frame label.
    Label(String),
}

impl From<u32> for FrameSelector {
    fn from(value: u32) -> Self {
        FrameSelector::Frame(value)
    }
}

impl From<&str> for FrameSelector {
    fn from(value: &str) -> Self {
        FrameSelector::Label(value.to_string())
    }
}

impl From<String> for FrameSelector {
    fn from(value: String) -> Self {
        FrameSelector::Label(value)
    }
}

/// Optional display properties in a PlaceObject operation.
///
/// `None` means "leave the existing property unchanged" for Modify and for
/// merged goto placements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaceProperties {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub alpha: Option<f64>,
    pub visible: Option<bool>,
    pub name: Option<String>,
}

impl PlaceProperties {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn at(mut self, x: f64, y: f64) -> Self {
        self.x = Some(x);
        self.y = Some(y);
        self
    }

    pub fn alpha(mut self, alpha: f64) -> Self {
        self.alpha = Some(alpha);
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Some(visible);
        self
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    fn apply_to(&self, target: &mut ChildProperties) {
        if let Some(value) = self.x {
            target.x = value;
        }
        if let Some(value) = self.y {
            target.y = value;
        }
        if let Some(value) = self.alpha {
            target.alpha = value;
        }
        if let Some(value) = self.visible {
            target.visible = value;
        }
        if let Some(value) = &self.name {
            target.name = Some(value.clone());
        }
    }

    fn merge(&mut self, next: &PlaceProperties) {
        if next.x.is_some() {
            self.x = next.x;
        }
        if next.y.is_some() {
            self.y = next.y;
        }
        if next.alpha.is_some() {
            self.alpha = next.alpha;
        }
        if next.visible.is_some() {
            self.visible = next.visible;
        }
        if next.name.is_some() {
            self.name = next.name.clone();
        }
    }
}

/// Concrete display properties stored on a child instance.
#[derive(Clone, Debug, PartialEq)]
pub struct ChildProperties {
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub visible: bool,
    pub name: Option<String>,
}

impl Default for ChildProperties {
    fn default() -> Self {
        ChildProperties {
            x: 0.0,
            y: 0.0,
            alpha: 1.0,
            visible: true,
            name: None,
        }
    }
}

/// One operation in a timeline layer.
#[derive(Clone, Debug, PartialEq)]
pub enum LayerOperation {
    /// Place only if this depth has never been placed by a PlaceOnce operation.
    PlaceOnce {
        character: CharacterId,
        properties: PlaceProperties,
    },
    /// Place a new child if the depth is vacant; an occupied depth is ignored.
    Place {
        character: CharacterId,
        properties: PlaceProperties,
    },
    /// Replace the symbol/properties at a depth, retaining a compatible
    /// display-object identity where possible.
    Replace {
        character: CharacterId,
        properties: PlaceProperties,
    },
    /// Modify an existing child without changing its identity or place frame.
    Modify { properties: PlaceProperties },
    /// Remove the child at this depth.
    Remove,
}

/// A depth layer and its ordered operations within one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub depth: Depth,
    pub operations: Vec<LayerOperation>,
}

impl Layer {
    pub fn new(depth: Depth) -> Self {
        Layer {
            depth,
            operations: Vec::new(),
        }
    }

    pub fn place_once(mut self, character: CharacterId) -> Self {
        self.operations.push(LayerOperation::PlaceOnce {
            character,
            properties: PlaceProperties::default(),
        });
        self
    }

    pub fn place_once_with(
        mut self,
        character: CharacterId,
        properties: PlaceProperties,
    ) -> Self {
        self.operations.push(LayerOperation::PlaceOnce {
            character,
            properties,
        });
        self
    }

    pub fn place(mut self, character: CharacterId) -> Self {
        self.operations.push(LayerOperation::Place {
            character,
            properties: PlaceProperties::default(),
        });
        self
    }

    pub fn place_with(
        mut self,
        character: CharacterId,
        properties: PlaceProperties,
    ) -> Self {
        self.operations.push(LayerOperation::Place {
            character,
            properties,
        });
        self
    }

    pub fn replace(mut self, character: CharacterId) -> Self {
        self.operations.push(LayerOperation::Replace {
            character,
            properties: PlaceProperties::default(),
        });
        self
    }

    pub fn replace_with(
        mut self,
        character: CharacterId,
        properties: PlaceProperties,
    ) -> Self {
        self.operations.push(LayerOperation::Replace {
            character,
            properties,
        });
        self
    }

    pub fn modify(mut self, properties: PlaceProperties) -> Self {
        self.operations.push(LayerOperation::Modify { properties });
        self
    }

    pub fn remove(mut self) -> Self {
        self.operations.push(LayerOperation::Remove);
        self
    }
}

/// The delta operations for one timeline frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub layers: Vec<Layer>,
}

impl Frame {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_layer(mut self, layer: Layer) -> Self {
        self.layers.push(layer);
        self
    }
}

/// A frame label. Definition labels use absolute, 1-based frame numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameLabel {
    pub name: String,
    pub frame: FrameNumber,
}

impl FrameLabel {
    pub fn new(name: impl Into<String>, frame: FrameNumber) -> Self {
        FrameLabel {
            name: name.into(),
            frame,
        }
    }
}

/// A scene. Returned scene snapshots contain scene-local frame labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub name: String,
    /// Absolute, 1-based first frame of the scene.
    pub start: FrameNumber,
    pub length: u32,
    /// Labels in this scene, with frames relative to the scene (first = 1).
    pub labels: Vec<FrameLabel>,
}

impl Scene {
    pub fn new(name: impl Into<String>, start: FrameNumber, length: u32) -> Self {
        Scene {
            name: name.into(),
            start,
            length,
            labels: Vec::new(),
        }
    }
}

/// Shared, immutable timeline definition for one or more clip instances.
#[derive(Clone, Debug)]
pub struct TimelineDefinition {
    pub frames: Vec<Frame>,
    pub frame_labels: Vec<FrameLabel>,
    pub scenes: Vec<Scene>,
    /// The value reported by `totalFrames`, even if loading is incomplete.
    pub header_frames: FrameNumber,
    pub loaded_frames: FrameNumber,
    pub has_end_tag: bool,
    pub swf_version: u32,
    /// Symbols which instantiate nested movie clips rather than plain children.
    pub movie_clips: HashMap<CharacterId, Rc<TimelineDefinition>>,
}

impl TimelineDefinition {
    /// Create a definition with empty frames. Allocation is capped at
    /// `MAX_FRAMES`; `header_frames` still reports the requested value.
    pub fn new(total_frames: FrameNumber) -> Self {
        let allocated = total_frames.min(MAX_FRAMES) as usize;
        TimelineDefinition {
            frames: vec![Frame::default(); allocated],
            frame_labels: Vec::new(),
            scenes: Vec::new(),
            header_frames: total_frames,
            loaded_frames: total_frames.min(MAX_FRAMES),
            has_end_tag: true,
            swf_version: 13,
            movie_clips: HashMap::new(),
        }
    }

    /// Set a frame, ignoring an out-of-range frame instead of panicking.
    pub fn with_frame(mut self, frame: FrameNumber, value: Frame) -> Self {
        if frame > 0 && (frame as usize) <= self.frames.len() {
            self.frames[frame as usize - 1] = value;
        }
        self
    }

    pub fn with_label(mut self, frame: FrameNumber, name: impl Into<String>) -> Self {
        if frame > 0 && frame <= self.header_frames {
            self.frame_labels.push(FrameLabel::new(name, frame));
        }
        self
    }

    pub fn with_scene(mut self, scene: Scene) -> Self {
        if scene.start > 0 && scene.length > 0 && scene.start <= self.header_frames {
            self.scenes.push(scene);
        }
        self
    }

    pub fn with_movie_clip(
        mut self,
        character: CharacterId,
        definition: Rc<TimelineDefinition>,
    ) -> Self {
        self.movie_clips.insert(character, definition);
        self
    }

    pub fn with_loaded_frames(mut self, loaded: FrameNumber) -> Self {
        self.loaded_frames = loaded.min(self.header_frames).min(MAX_FRAMES);
        self
    }

    pub fn with_end_tag(mut self, has_end_tag: bool) -> Self {
        self.has_end_tag = has_end_tag;
        self
    }

    pub fn with_swf_version(mut self, version: u32) -> Self {
        self.swf_version = version;
        self
    }

    pub fn total_frames(&self) -> FrameNumber {
        self.header_frames
    }

    pub fn frame(&self, frame: FrameNumber) -> Option<&Frame> {
        if frame == 0 {
            None
        } else {
            self.frames.get(frame as usize - 1)
        }
    }

    /// First label with this name, matching the AVM2 label map behavior.
    pub fn label_frame(&self, name: &str) -> Option<FrameNumber> {
        self.frame_labels
            .iter()
            .find(|label| label.name == name)
            .map(|label| label.frame)
    }

    pub fn scene_by_name(&self, name: &str) -> Option<Scene> {
        self.scenes.iter().find(|scene| scene.name == name).cloned()
    }

    /// The scene containing `frame`, choosing the greatest start <= frame.
    pub fn scene_at(&self, frame: FrameNumber) -> Option<Scene> {
        let mut best: Option<&Scene> = None;
        for scene in &self.scenes {
            if scene.start <= frame
                && best.is_none_or(|current| scene.start >= current.start)
            {
                best = Some(scene);
            }
        }
        best.cloned()
    }

    pub fn default_scene(&self) -> Scene {
        Scene::new("", 1, self.header_frames)
    }

    /// Sorted scenes with labels converted to scene-local frame numbers.
    pub fn scene_snapshots(&self) -> Vec<Scene> {
        let mut scenes = self.scenes.clone();
        scenes.sort_by_key(|scene| scene.start);
        if scenes.is_empty() {
            scenes.push(self.default_scene());
        }
        scenes.into_iter().map(|scene| self.snapshot_scene(scene)).collect()
    }

    pub fn snapshot_scene(&self, mut scene: Scene) -> Scene {
        scene.labels = self
            .frame_labels
            .iter()
            .filter(|label| {
                label.frame >= scene.start && label.frame < scene.start.saturating_add(scene.length)
            })
            .map(|label| FrameLabel::new(&label.name, label.frame - scene.start + 1))
            .collect();
        scene.labels.sort_by_key(|label| label.frame);
        scene
    }

    pub fn labels_in_range(&self, from: FrameNumber, to: FrameNumber) -> Vec<FrameLabel> {
        let mut labels: Vec<FrameLabel> = self
            .frame_labels
            .iter()
            .filter(|label| label.frame >= from && label.frame < to)
            .cloned()
            .collect();
        labels.sort_by_key(|label| label.frame);
        labels
    }
}

/// A display-object child. `depth == None` denotes a script-owned child.
#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    pub id: ChildId,
    pub symbol: CharacterId,
    pub depth: Option<Depth>,
    /// Frame on which this instance was placed; script children use 0.
    pub place_frame: FrameNumber,
    pub placed_by_script: bool,
    pub properties: ChildProperties,
    /// Nested movie clip, when this symbol is registered as a movie clip.
    pub clip: Option<ClipId>,
}

/// A goto request. Frames are absolute, 1-based timeline frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GotoInfo {
    pub frame: FrameNumber,
    pub stop_or_play: StopOrPlay,
}

/// Runtime state of one movie-clip instance.
#[derive(Clone, Debug)]
pub struct Clip {
    pub id: ClipId,
    pub definition: Rc<TimelineDefinition>,
    pub current_frame: FrameNumber,
    pub playing: bool,
    /// Tracks the Flash `isPlaying` quirk: it remains false until play or
    /// gotoAndPlay has been called programmatically.
    pub programmatically_played: bool,
    pub initialized: bool,
    pub attached: bool,
    pub timeline_children: BTreeMap<Depth, Child>,
    pub script_children: Vec<Child>,
    pub frame_scripts: BTreeMap<FrameNumber, ScriptId>,
    pub queued_goto: Option<GotoInfo>,
    pub queued_script_frame: FrameNumber,
    pub last_queued_script_frame: Option<FrameNumber>,
    pub has_pending_script: bool,
    pub executing_frame_script: bool,
    /// Depths which have already used PlaceOnce, including removed placements.
    pub once_depths: BTreeSet<Depth>,
}

impl Clip {
    pub fn new(id: ClipId, definition: Rc<TimelineDefinition>) -> Self {
        Clip {
            id,
            definition,
            current_frame: 1,
            playing: true,
            programmatically_played: false,
            initialized: false,
            attached: true,
            timeline_children: BTreeMap::new(),
            script_children: Vec::new(),
            frame_scripts: BTreeMap::new(),
            queued_goto: None,
            queued_script_frame: 1,
            last_queued_script_frame: None,
            has_pending_script: false,
            executing_frame_script: false,
            once_depths: BTreeSet::new(),
        }
    }

    pub fn child_at_depth(&self, depth: Depth) -> Option<&Child> {
        self.timeline_children.get(&depth)
    }

    pub fn total_frames(&self) -> FrameNumber {
        self.definition.header_frames
    }

    /// AS3 `currentFrame`: scene-relative when a scene contains this frame.
    pub fn current_frame(&self) -> FrameNumber {
        match self.definition.scene_at(self.current_frame) {
            Some(scene) => self
                .current_frame
                .saturating_sub(scene.start)
                .saturating_add(1),
            None => self.current_frame,
        }
    }

    /// AS3 `isPlaying` is an independent flag. Explicit `stop()` clears it;
    /// stop-style gotos preserve it, while play-style gotos set it.
    pub fn is_playing(&self) -> bool {
        self.programmatically_played
    }
}

/// Event kinds recorded by the model. Lifecycle events are emitted per clip,
/// in the same phase order as the AVM2 frame lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineEventKind {
    EnterFrame,
    FrameConstructed,
    FrameScript,
    ExitFrame,
    Trace,
    Place,
    Replace,
    Remove,
    Goto,
    Loop,
    Play,
    Stop,
    Error,
}

/// One ordered model event.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineEvent {
    pub kind: TimelineEventKind,
    pub clip: ClipId,
    pub frame: FrameNumber,
    pub child: Option<ChildId>,
    pub message: String,
}

/// Errors returned by host-facing operations. The model does not panic on
/// malformed clip ids, frames, labels, or script registrations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineError {
    UnknownClip(ClipId),
    UnknownChild(ChildId),
    InvalidFrame(FrameNumber),
    UnknownScene(String),
    LabelNotFound(String),
    LabelNotInScene { label: String, scene: String },
    InvalidScriptFrame(u32),
    ReentrancyLimit,
}

impl fmt::Display for TimelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimelineError::UnknownClip(id) => write!(f, "unknown movie clip {id}"),
            TimelineError::UnknownChild(id) => write!(f, "unknown child {id}"),
            TimelineError::InvalidFrame(frame) => write!(f, "invalid frame {frame}"),
            TimelineError::UnknownScene(scene) => write!(f, "unknown scene {scene}"),
            TimelineError::LabelNotFound(label) => write!(f, "frame label not found: {label}"),
            TimelineError::LabelNotInScene { label, scene } => {
                write!(f, "frame label {label} is not in scene {scene}")
            }
            TimelineError::InvalidScriptFrame(frame) => {
                write!(f, "invalid zero-based frame script index {frame}")
            }
            TimelineError::ReentrancyLimit => write!(f, "timeline reentrancy limit reached"),
        }
    }
}

impl std::error::Error for TimelineError {}

/// A host frame-script or lifecycle callback. Commands issued through the
/// context are applied in order by the player after the callback returns.
pub type TimelineCallback = Rc<dyn Fn(&mut ScriptContext)>;

#[derive(Clone, Debug)]
enum ScriptCommand {
    Play,
    Stop,
    Goto {
        selector: FrameSelector,
        scene: Option<String>,
        stop_or_play: StopOrPlay,
        programmatic: bool,
    },
    NextFrame,
    PrevFrame,
    NextScene,
    PrevScene,
}

#[derive(Clone, Debug)]
enum ScriptAction {
    Trace(String),
    Command(ScriptCommand),
}

/// Callback-facing view of a clip. `play` and `stop` take effect immediately;
/// goto/next/previous requests are queued while a frame script is executing.
pub struct ScriptContext {
    clip: ClipId,
    raw_frame: FrameNumber,
    current_frame: FrameNumber,
    playing: bool,
    programmatically_played: bool,
    total_frames: FrameNumber,
    executing_frame_script: bool,
    actions: Vec<ScriptAction>,
}

impl ScriptContext {
    fn new(clip: &Clip) -> Self {
        ScriptContext {
            clip: clip.id,
            raw_frame: clip.current_frame,
            current_frame: clip.current_frame(),
            playing: clip.playing,
            programmatically_played: clip.programmatically_played,
            total_frames: clip.total_frames(),
            executing_frame_script: clip.executing_frame_script,
            actions: Vec::new(),
        }
    }

    pub fn clip(&self) -> ClipId {
        self.clip
    }

    /// Raw, absolute timeline frame.
    pub fn raw_current_frame(&self) -> FrameNumber {
        self.raw_frame
    }

    /// AS3 scene-relative `currentFrame` snapshot.
    pub fn current_frame(&self) -> FrameNumber {
        self.current_frame
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn is_playing(&self) -> bool {
        self.programmatically_played
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.programmatically_played = false;
        self.actions.push(ScriptAction::Command(ScriptCommand::Stop));
    }

    pub fn play(&mut self) {
        self.playing = true;
        if self.total_frames > 1 {
            self.programmatically_played = true;
        }
        self.actions.push(ScriptAction::Command(ScriptCommand::Play));
    }

    pub fn goto_and_stop<S: Into<FrameSelector>>(
        &mut self,
        selector: S,
        scene: Option<&str>,
    ) {
        self.actions.push(ScriptAction::Command(ScriptCommand::Goto {
            selector: selector.into(),
            scene: scene.map(str::to_string),
            stop_or_play: StopOrPlay::Stop,
            programmatic: false,
        }));
    }

    pub fn goto_and_play<S: Into<FrameSelector>>(
        &mut self,
        selector: S,
        scene: Option<&str>,
    ) {
        // A goto issued by a frame script is deferred as a whole, including
        // its isPlaying flag change. Outside a frame script it is immediate.
        if !self.executing_frame_script && self.total_frames > 1 {
            self.programmatically_played = true;
        }
        self.actions.push(ScriptAction::Command(ScriptCommand::Goto {
            selector: selector.into(),
            scene: scene.map(str::to_string),
            stop_or_play: StopOrPlay::Play,
            programmatic: true,
        }));
    }

    pub fn next_frame(&mut self) {
        self.actions.push(ScriptAction::Command(ScriptCommand::NextFrame));
    }

    pub fn prev_frame(&mut self) {
        self.actions.push(ScriptAction::Command(ScriptCommand::PrevFrame));
    }

    pub fn next_scene(&mut self) {
        self.actions.push(ScriptAction::Command(ScriptCommand::NextScene));
    }

    pub fn prev_scene(&mut self) {
        self.actions.push(ScriptAction::Command(ScriptCommand::PrevScene));
    }

    pub fn trace(&mut self, message: impl Into<String>) {
        self.actions.push(ScriptAction::Trace(message.into()));
    }
}

/// Owns clip instances and drives their timeline/frame lifecycle.
pub struct TimelinePlayer {
    clips: HashMap<ClipId, Clip>,
    root: ClipId,
    next_clip_id: ClipId,
    next_child_id: ChildId,
    next_script_id: ScriptId,
    scripts: HashMap<ScriptId, TimelineCallback>,
    events: Vec<TimelineEvent>,
    lifecycle_handler: Option<TimelineCallback>,
    phase: FramePhase,
    cleanup_queue: VecDeque<ClipId>,
    reentrancy: usize,
}

impl TimelinePlayer {
    /// Create a player with one root clip. The root starts at frame 1 and is
    /// initialized by the first enter/construct phase.
    pub fn new(definition: Rc<TimelineDefinition>) -> Self {
        let root = Clip::new(1, definition);
        let mut clips = HashMap::new();
        clips.insert(root.id, root);
        TimelinePlayer {
            clips,
            root: 1,
            next_clip_id: 2,
            next_child_id: 1,
            next_script_id: 1,
            scripts: HashMap::new(),
            events: Vec::new(),
            lifecycle_handler: None,
            phase: FramePhase::Idle,
            cleanup_queue: VecDeque::new(),
            reentrancy: 0,
        }
    }

    pub fn root(&self) -> ClipId {
        self.root
    }

    pub fn clip(&self, id: ClipId) -> Option<&Clip> {
        self.clips.get(&id)
    }

    pub fn clip_mut(&mut self, id: ClipId) -> Option<&mut Clip> {
        self.clips.get_mut(&id)
    }

    /// Add another root-like clip instance, primarily for host-created clips.
    pub fn add_clip(&mut self, definition: Rc<TimelineDefinition>) -> ClipId {
        self.create_clip(definition)
    }

    pub fn phase(&self) -> FramePhase {
        self.phase
    }

    pub fn events(&self) -> &[TimelineEvent] {
        &self.events
    }

    pub fn drain_events(&mut self) -> Vec<TimelineEvent> {
        std::mem::take(&mut self.events)
    }

    /// Install a lifecycle callback for enterFrame/frameConstructed/exitFrame.
    /// FrameScript events are driven by `add_frame_script` callbacks instead.
    pub fn set_lifecycle_handler<F>(&mut self, handler: Option<F>)
    where
        F: Fn(&mut ScriptContext) + 'static,
    {
        self.lifecycle_handler = handler
            .map(|callback| Rc::new(callback) as TimelineCallback);
    }

    pub fn clear_lifecycle_handler(&mut self) {
        self.lifecycle_handler = None;
    }

    fn create_clip(&mut self, definition: Rc<TimelineDefinition>) -> ClipId {
        let id = self.next_clip_id;
        self.next_clip_id += 1;
        self.clips.insert(id, Clip::new(id, definition));
        id
    }

    fn allocate_child_id(&mut self) -> ChildId {
        let id = self.next_child_id;
        self.next_child_id += 1;
        id
    }

    // ------------------------------------------------------------------
    // Frame scripts
    // ------------------------------------------------------------------

    /// Register a frame script using Flash's 0-based frame index. Registering
    /// the same frame again replaces the previous callback.
    pub fn add_frame_script(
        &mut self,
        clip_id: ClipId,
        zero_based_frame: u32,
        callback: TimelineCallback,
    ) -> Result<ScriptId, TimelineError> {
        let frame = zero_based_frame
            .checked_add(1)
            .ok_or(TimelineError::InvalidScriptFrame(zero_based_frame))?;
        if frame > MAX_FRAMES {
            return Err(TimelineError::InvalidScriptFrame(zero_based_frame));
        }
        let script_id = self.next_script_id;
        self.next_script_id += 1;
        self.scripts.insert(script_id, callback);
        let current_frame = {
            let clip = self
                .clips
                .get_mut(&clip_id)
                .ok_or(TimelineError::UnknownClip(clip_id))?;
            if let Some(old) = clip.frame_scripts.insert(frame, script_id) {
                self.scripts.remove(&old);
            }
            clip.current_frame
        };
        if current_frame == frame {
            if self.phase == FramePhase::FrameScripts {
                self.cleanup_queue.push_back(clip_id);
            } else if let Some(clip) = self.clips.get_mut(&clip_id) {
                clip.last_queued_script_frame = None;
                clip.has_pending_script = true;
            }
        }
        Ok(script_id)
    }

    /// Generic convenience wrapper for `add_frame_script`.
    pub fn add_frame_script_fn<F>(
        &mut self,
        clip_id: ClipId,
        zero_based_frame: u32,
        callback: F,
    ) -> Result<ScriptId, TimelineError>
    where
        F: Fn(&mut ScriptContext) + 'static,
    {
        self.add_frame_script(clip_id, zero_based_frame, Rc::new(callback))
    }

    /// Remove a frame script using the same 0-based index as registration.
    pub fn remove_frame_script(
        &mut self,
        clip_id: ClipId,
        zero_based_frame: u32,
    ) -> Result<bool, TimelineError> {
        let frame = zero_based_frame
            .checked_add(1)
            .ok_or(TimelineError::InvalidScriptFrame(zero_based_frame))?;
        let clip = self
            .clips
            .get_mut(&clip_id)
            .ok_or(TimelineError::UnknownClip(clip_id))?;
        let removed = clip.frame_scripts.remove(&frame).is_some();
        if removed && clip.current_frame == frame {
            clip.has_pending_script = false;
        }
        Ok(removed)
    }

    // ------------------------------------------------------------------
    // Display children
    // ------------------------------------------------------------------

    /// Add a script-owned child. It is kept separate from timeline depths and
    /// is never reused as a timeline placement during a goto.
    pub fn add_script_child(
        &mut self,
        parent: ClipId,
        symbol: CharacterId,
        properties: PlaceProperties,
    ) -> Result<ChildId, TimelineError> {
        let child = self.make_child(parent, symbol, None, 0, true, properties);
        let id = child.id;
        let frame = {
            let clip = self
                .clips
                .get_mut(&parent)
                .ok_or(TimelineError::UnknownClip(parent))?;
            let frame = clip.current_frame;
            clip.script_children.push(child);
            frame
        };
        self.emit(TimelineEventKind::Place, parent, frame, Some(id), "script child");
        Ok(id)
    }

    pub fn remove_script_child(
        &mut self,
        parent: ClipId,
        child_id: ChildId,
    ) -> Result<bool, TimelineError> {
        let (child, frame) = {
            let clip = self
                .clips
                .get_mut(&parent)
                .ok_or(TimelineError::UnknownClip(parent))?;
            let Some(index) = clip
                .script_children
                .iter()
                .position(|child| child.id == child_id)
            else {
                return Ok(false);
            };
            let child = clip.script_children.remove(index);
            (child, clip.current_frame)
        };
        self.detach_child_clip(&child);
        self.emit(
            TimelineEventKind::Remove,
            parent,
            frame,
            Some(child_id),
            "script child",
        );
        Ok(true)
    }

    pub fn child_at_depth(&self, clip: ClipId, depth: Depth) -> Option<&Child> {
        self.clips.get(&clip).and_then(|c| c.child_at_depth(depth))
    }

    pub fn child(&self, clip: ClipId, child_id: ChildId) -> Option<&Child> {
        let clip = self.clips.get(&clip)?;
        clip.timeline_children
            .values()
            .chain(clip.script_children.iter())
            .find(|child| child.id == child_id)
    }

    pub fn script_children(&self, clip: ClipId) -> Option<&[Child]> {
        self.clips.get(&clip).map(|c| c.script_children.as_slice())
    }

    pub fn timeline_children(&self, clip: ClipId) -> Option<&BTreeMap<Depth, Child>> {
        self.clips.get(&clip).map(|c| &c.timeline_children)
    }

    // ------------------------------------------------------------------
    // Playback properties and labels
    // ------------------------------------------------------------------

    pub fn raw_current_frame(&self, clip: ClipId) -> Option<FrameNumber> {
        self.clips.get(&clip).map(|c| c.current_frame)
    }

    pub fn current_frame(&self, clip: ClipId) -> Option<FrameNumber> {
        self.clips.get(&clip).map(|c| c.current_frame())
    }

    pub fn total_frames(&self, clip: ClipId) -> Option<FrameNumber> {
        self.clips.get(&clip).map(|c| c.total_frames())
    }

    pub fn frames_loaded(&self, clip: ClipId) -> Option<FrameNumber> {
        self.clips
            .get(&clip)
            .map(|c| c.definition.loaded_frames)
    }

    pub fn playing(&self, clip: ClipId) -> Option<bool> {
        self.clips.get(&clip).map(|c| c.playing)
    }

    pub fn is_playing(&self, clip: ClipId) -> Option<bool> {
        self.clips.get(&clip).map(|c| c.is_playing())
    }

    pub fn current_label(&self, clip: ClipId) -> Option<FrameLabel> {
        let clip = self.clips.get(&clip)?;
        let mut best: Option<FrameLabel> = None;
        for label in &clip.definition.frame_labels {
            if label.frame > clip.current_frame {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|current| label.frame >= current.frame)
            {
                best = Some(label.clone());
            }
        }
        best
    }

    /// `currentFrameLabel` is non-null only when a label starts on the exact
    /// current frame; `currentLabel` may refer to an earlier frame.
    pub fn current_frame_label(&self, clip: ClipId) -> Option<String> {
        let clip_ref = self.clips.get(&clip)?;
        self.current_label(clip)
            .filter(|label| label.frame == clip_ref.current_frame)
            .map(|label| label.name)
    }

    pub fn current_scene(&self, clip: ClipId) -> Option<Scene> {
        let clip = self.clips.get(&clip)?;
        let scene = clip
            .definition
            .scene_at(clip.current_frame)
            .unwrap_or_else(|| clip.definition.default_scene());
        Some(clip.definition.snapshot_scene(scene))
    }

    pub fn scenes(&self, clip: ClipId) -> Option<Vec<Scene>> {
        self.clips
            .get(&clip)
            .map(|c| c.definition.scene_snapshots())
    }

    /// Play the root clip. Use `play_on` for a nested or host-created clip.
    pub fn play(&mut self) -> Result<(), TimelineError> {
        self.play_on(self.root)
    }

    pub fn play_on(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        if !self.clips.contains_key(&clip) {
            return Err(TimelineError::UnknownClip(clip));
        }
        self.play_clip(clip);
        Ok(())
    }

    /// Stop the root clip. Use `stop_on` for a nested or host-created clip.
    pub fn stop(&mut self) -> Result<(), TimelineError> {
        self.stop_on(self.root)
    }

    pub fn stop_on(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        if !self.clips.contains_key(&clip) {
            return Err(TimelineError::UnknownClip(clip));
        }
        self.stop_clip(clip);
        Ok(())
    }

    /// Recursively stop the root clip and all currently attached descendants.
    pub fn stop_all_movie_clips(&mut self) -> Result<(), TimelineError> {
        self.stop_all_movie_clips_on(self.root)
    }

    pub fn stop_all_movie_clips_on(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        if !self.clips.contains_key(&clip) {
            return Err(TimelineError::UnknownClip(clip));
        }
        for id in self.construct_order(clip) {
            self.stop_clip(id);
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Goto and frame navigation
    // ------------------------------------------------------------------

    /// Goto the root clip. Use `goto_and_stop_on` for another clip.
    pub fn goto_and_stop<S: Into<FrameSelector>>(
        &mut self,
        selector: S,
        scene: Option<&str>,
    ) -> Result<(), TimelineError> {
        self.goto_and_stop_on(self.root, selector, scene)
    }

    pub fn goto_and_stop_on<S: Into<FrameSelector>>(
        &mut self,
        clip: ClipId,
        selector: S,
        scene: Option<&str>,
    ) -> Result<(), TimelineError> {
        self.goto(clip, selector.into(), scene, StopOrPlay::Stop, false)
    }

    /// Play-goto the root clip. Use `goto_and_play_on` for another clip.
    pub fn goto_and_play<S: Into<FrameSelector>>(
        &mut self,
        selector: S,
        scene: Option<&str>,
    ) -> Result<(), TimelineError> {
        self.goto_and_play_on(self.root, selector, scene)
    }

    pub fn goto_and_play_on<S: Into<FrameSelector>>(
        &mut self,
        clip: ClipId,
        selector: S,
        scene: Option<&str>,
    ) -> Result<(), TimelineError> {
        self.goto(clip, selector.into(), scene, StopOrPlay::Play, true)
    }

    fn goto(
        &mut self,
        clip: ClipId,
        selector: FrameSelector,
        scene: Option<&str>,
        stop_or_play: StopOrPlay,
        programmatic: bool,
    ) -> Result<(), TimelineError> {
        if !self.clips.contains_key(&clip) {
            return Err(TimelineError::UnknownClip(clip));
        }
        let target = self.resolve_goto(clip, &selector, scene)?;
        let executing = self.clips[&clip].executing_frame_script;
        if target == 0 && executing {
            return Ok(());
        }
        if programmatic && !executing {
            let clip_ref = self.clips.get_mut(&clip).unwrap();
            if clip_ref.total_frames() > 1 {
                clip_ref.programmatically_played = true;
            }
        }
        let info = GotoInfo {
            frame: target.max(1),
            stop_or_play,
        };
        self.request_goto(clip, info);
        Ok(())
    }

    pub fn next_frame(&mut self) -> Result<(), TimelineError> {
        self.next_frame_on(self.root)
    }

    pub fn next_frame_on(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        let info = self.next_frame_info(clip)?;
        if let Some(info) = info {
            self.request_goto(clip, info);
        }
        Ok(())
    }

    pub fn prev_frame(&mut self) -> Result<(), TimelineError> {
        self.prev_frame_on(self.root)
    }

    pub fn prev_frame_on(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        let info = self.prev_frame_info(clip)?;
        if let Some(info) = info {
            self.request_goto(clip, info);
        }
        Ok(())
    }

    pub fn next_scene(&mut self) -> Result<(), TimelineError> {
        self.next_scene_on(self.root)
    }

    pub fn next_scene_on(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        let info = self.next_scene_info(clip)?;
        if let Some(info) = info {
            self.request_goto(clip, info);
        }
        Ok(())
    }

    pub fn prev_scene(&mut self) -> Result<(), TimelineError> {
        self.prev_scene_on(self.root)
    }

    pub fn prev_scene_on(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        let info = self.prev_scene_info(clip)?;
        if let Some(info) = info {
            self.request_goto(clip, info);
        }
        Ok(())
    }

    fn resolve_goto(
        &self,
        clip_id: ClipId,
        selector: &FrameSelector,
        scene_name: Option<&str>,
    ) -> Result<FrameNumber, TimelineError> {
        let clip = self
            .clips
            .get(&clip_id)
            .ok_or(TimelineError::UnknownClip(clip_id))?;
        let definition = &clip.definition;
        let scene = match scene_name {
            Some(name) => Some(
                definition
                    .scene_by_name(name)
                    .ok_or_else(|| TimelineError::UnknownScene(name.to_string()))?,
            ),
            None => None,
        };
        let active_scene = scene
            .clone()
            .or_else(|| definition.scene_at(clip.current_frame))
            .unwrap_or_else(|| definition.default_scene());
        let scene_offset = active_scene.start.saturating_sub(1);
        match selector {
            FrameSelector::Frame(frame) => {
                let target = (*frame as i64) + (scene_offset as i64);
                if target == 0 && clip.executing_frame_script {
                    return Ok(0);
                }
                Ok(target.max(1).min(u32::MAX as i64) as u32)
            }
            FrameSelector::Label(label) => {
                if scene.is_some() {
                    let end = active_scene.start.saturating_add(active_scene.length);
                    let found = definition.frame_labels.iter().find(|candidate| {
                        candidate.name == *label
                            && candidate.frame >= active_scene.start
                            && candidate.frame < end
                    });
                    return found
                        .map(|candidate| candidate.frame)
                        .ok_or_else(|| TimelineError::LabelNotInScene {
                            label: label.clone(),
                            scene: active_scene.name,
                        });
                }
                match definition.label_frame(label) {
                    Some(frame) => Ok(frame),
                    None if definition.swf_version >= 11 => {
                        Err(TimelineError::LabelNotFound(label.clone()))
                    }
                    // SWF 10 and earlier silently goto frame 1 for bad labels.
                    None => Ok(1),
                }
            }
        }
    }

    fn next_frame_info(&self, clip_id: ClipId) -> Result<Option<GotoInfo>, TimelineError> {
        let clip = self
            .clips
            .get(&clip_id)
            .ok_or(TimelineError::UnknownClip(clip_id))?;
        if clip.current_frame < clip.total_frames() {
            Ok(Some(GotoInfo {
                frame: clip.current_frame + 1,
                stop_or_play: StopOrPlay::Stop,
            }))
        } else {
            Ok(None)
        }
    }

    fn prev_frame_info(&self, clip_id: ClipId) -> Result<Option<GotoInfo>, TimelineError> {
        let clip = self
            .clips
            .get(&clip_id)
            .ok_or(TimelineError::UnknownClip(clip_id))?;
        if clip.current_frame > 1 {
            Ok(Some(GotoInfo {
                frame: clip.current_frame - 1,
                stop_or_play: StopOrPlay::Stop,
            }))
        } else {
            Ok(None)
        }
    }

    fn next_scene_info(&self, clip_id: ClipId) -> Result<Option<GotoInfo>, TimelineError> {
        let clip = self
            .clips
            .get(&clip_id)
            .ok_or(TimelineError::UnknownClip(clip_id))?;
        if clip.definition.scenes.is_empty() {
            return Ok(None);
        }
        let current = clip.definition.scene_at(clip.current_frame);
        let next = clip
            .definition
            .scenes
            .iter()
            .filter(|scene| scene.start > clip.current_frame)
            .min_by_key(|scene| scene.start)
            .cloned()
            .or(current);
        Ok(next.map(|scene| GotoInfo {
            frame: scene.start,
            stop_or_play: StopOrPlay::Play,
        }))
    }

    fn prev_scene_info(&self, clip_id: ClipId) -> Result<Option<GotoInfo>, TimelineError> {
        let clip = self
            .clips
            .get(&clip_id)
            .ok_or(TimelineError::UnknownClip(clip_id))?;
        if clip.definition.scenes.is_empty() {
            return Ok(None);
        }
        let current = clip.definition.scene_at(clip.current_frame);
        let current_start = current
            .as_ref()
            .map(|scene| scene.start)
            .unwrap_or(clip.current_frame);
        let previous = clip
            .definition
            .scenes
            .iter()
            .filter(|scene| scene.start < current_start)
            .max_by_key(|scene| scene.start)
            .cloned()
            .or(current);
        Ok(previous.map(|scene| GotoInfo {
            frame: scene.start,
            stop_or_play: StopOrPlay::Play,
        }))
    }

    fn request_goto(&mut self, clip_id: ClipId, info: GotoInfo) {
        let executing = self.clips.get(&clip_id).is_some_and(|c| c.executing_frame_script);
        if executing {
            if let Some(clip) = self.clips.get_mut(&clip_id) {
                clip.queued_goto = Some(info);
            }
            self.emit(
                TimelineEventKind::Goto,
                clip_id,
                info.frame,
                None,
                "queued",
            );
        } else {
            self.emit(
                TimelineEventKind::Goto,
                clip_id,
                info.frame,
                None,
                "immediate",
            );
            self.goto_now(clip_id, info);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlacementKind {
    PlaceOnce,
    Place,
    Replace,
}

#[derive(Clone, Debug)]
struct FinalPlacement {
    character: CharacterId,
    properties: PlaceProperties,
    frame: FrameNumber,
    kind: PlacementKind,
}

/// Fold a frame delta into a symbolic final placement map. This is used for
/// gotos so intermediate objects are not unnecessarily constructed/destroyed.
fn fold_operation(
    placements: &mut BTreeMap<Depth, FinalPlacement>,
    once_depths: &mut BTreeSet<Depth>,
    depth: Depth,
    frame: FrameNumber,
    operation: &LayerOperation,
) {
    match operation {
        LayerOperation::PlaceOnce {
            character,
            properties,
        } => {
            if once_depths.contains(&depth) || placements.contains_key(&depth) {
                return;
            }
            once_depths.insert(depth);
            placements.insert(
                depth,
                FinalPlacement {
                    character: *character,
                    properties: properties.clone(),
                    frame,
                    kind: PlacementKind::PlaceOnce,
                },
            );
        }
        LayerOperation::Place {
            character,
            properties,
        } => {
            if placements.contains_key(&depth) {
                return;
            }
            placements.insert(
                depth,
                FinalPlacement {
                    character: *character,
                    properties: properties.clone(),
                    frame,
                    kind: PlacementKind::Place,
                },
            );
        }
        LayerOperation::Replace {
            character,
            properties,
        } => {
            let mut merged = placements
                .get(&depth)
                .map(|placement| placement.properties.clone())
                .unwrap_or_default();
            merged.merge(properties);
            placements.insert(
                depth,
                FinalPlacement {
                    character: *character,
                    properties: merged,
                    frame,
                    kind: PlacementKind::Replace,
                },
            );
        }
        LayerOperation::Modify { properties } => {
            if let Some(placement) = placements.get_mut(&depth) {
                placement.properties.merge(properties);
            }
        }
        LayerOperation::Remove => {
            placements.remove(&depth);
        }
    }
}

