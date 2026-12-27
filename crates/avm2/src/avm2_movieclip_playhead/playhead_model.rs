use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::rc::Rc;

pub const MAX_FRAMES: u32 = 100_000;
pub const MAX_REENTRANCY: usize = 64;

pub type FrameNumber = u32;
pub type Depth = i32;
pub type SymbolId = u32;
pub type ChildId = u64;
pub type ScriptId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopOrPlay {
    Stop,
    Play,
}

/// Numeric frames are signed here so negative host input can be clamped to 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameSelector {
    Frame(i64),
    Label(String),
}

impl From<u32> for FrameSelector {
    fn from(value: u32) -> Self {
        FrameSelector::Frame(value as i64)
    }
}

impl From<i32> for FrameSelector {
    fn from(value: i32) -> Self {
        FrameSelector::Frame(value as i64)
    }
}

impl From<f64> for FrameSelector {
    fn from(value: f64) -> Self {
        FrameSelector::Frame(value as i64)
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameLabel {
    pub name: String,
    /// Absolute, 1-based frame in the definition.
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

/// A scene definition or snapshot. Snapshot labels use scene-local frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub name: String,
    pub start: FrameNumber,
    pub length: u32,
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

/// A symbol placement at a timeline depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolSpec {
    pub symbol: SymbolId,
    pub depth: Depth,
    pub name: Option<String>,
}

impl SymbolSpec {
    pub fn new(symbol: SymbolId, depth: Depth, name: Option<&str>) -> Self {
        SymbolSpec {
            symbol,
            depth,
            name: name.map(str::to_string),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameOperation {
    Place(SymbolSpec),
    Remove { depth: Depth },
}

impl FrameOperation {
    pub fn depth(&self) -> Depth {
        match self {
            FrameOperation::Place(spec) => spec.depth,
            FrameOperation::Remove { depth } => *depth,
        }
    }
}

/// Delta operations for one frame. Operations are executed in stable depth
/// order; operations at the same depth retain their declaration order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameSpec {
    pub operations: Vec<FrameOperation>,
}

impl FrameSpec {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn place(mut self, symbol: SymbolId, depth: Depth, name: Option<&str>) -> Self {
        self.operations
            .push(FrameOperation::Place(SymbolSpec::new(symbol, depth, name)));
        self
    }

    pub fn remove(mut self, depth: Depth) -> Self {
        self.operations.push(FrameOperation::Remove { depth });
        self
    }

    pub fn with_operation(mut self, operation: FrameOperation) -> Self {
        self.operations.push(operation);
        self
    }

    fn sorted_operations(&self) -> Vec<FrameOperation> {
        let mut operations = self.operations.clone();
        operations.sort_by_key(FrameOperation::depth);
        operations
    }
}

/// Shared timeline definition. `header_frames` is `totalFrames`; playback and
/// goto clamping use `loaded_frames`.
#[derive(Clone, Debug)]
pub struct TimelineDefinition {
    pub frames: Vec<FrameSpec>,
    pub labels: Vec<FrameLabel>,
    pub scenes: Vec<Scene>,
    pub header_frames: FrameNumber,
    pub loaded_frames: FrameNumber,
    pub has_end_tag: bool,
}

impl TimelineDefinition {
    pub fn new(total_frames: FrameNumber) -> Self {
        let allocated = total_frames.min(MAX_FRAMES) as usize;
        TimelineDefinition {
            frames: vec![FrameSpec::default(); allocated],
            labels: Vec::new(),
            scenes: Vec::new(),
            header_frames: total_frames,
            loaded_frames: total_frames.min(MAX_FRAMES),
            has_end_tag: true,
        }
    }

    pub fn with_frame(mut self, frame: FrameNumber, spec: FrameSpec) -> Self {
        if frame > 0 && (frame as usize) <= self.frames.len() {
            self.frames[frame as usize - 1] = spec;
        }
        self
    }

    pub fn with_label(mut self, frame: FrameNumber, name: impl Into<String>) -> Self {
        if frame > 0 && frame <= self.header_frames {
            self.labels.push(FrameLabel::new(name, frame));
        }
        self
    }

    pub fn with_scene(mut self, scene: Scene) -> Self {
        if scene.start > 0 && scene.length > 0 && scene.start <= self.header_frames {
            self.scenes.push(scene);
        }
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

    pub fn total_frames(&self) -> FrameNumber {
        self.header_frames
    }

    pub fn frame(&self, frame: FrameNumber) -> Option<&FrameSpec> {
        if frame == 0 {
            None
        } else {
            self.frames.get(frame as usize - 1)
        }
    }

    pub fn label_frame(&self, name: &str) -> Option<FrameNumber> {
        self.labels
            .iter()
            .find(|label| label.name == name)
            .map(|label| label.frame)
    }

    pub fn scene_by_name(&self, name: &str) -> Option<Scene> {
        self.scenes.iter().find(|scene| scene.name == name).cloned()
    }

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

    pub fn scene_snapshots(&self) -> Vec<Scene> {
        let mut scenes = self.scenes.clone();
        scenes.sort_by_key(|scene| scene.start);
        if scenes.is_empty() {
            scenes.push(self.default_scene());
        }
        scenes
            .into_iter()
            .map(|scene| self.snapshot_scene(scene))
            .collect()
    }

    pub fn snapshot_scene(&self, mut scene: Scene) -> Scene {
        scene.labels = self
            .labels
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
            .labels
            .iter()
            .filter(|label| label.frame >= from && label.frame < to)
            .cloned()
            .collect();
        labels.sort_by_key(|label| label.frame);
        labels
    }
}

/// A placed child instance with stable identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildInstance {
    pub id: ChildId,
    pub symbol: SymbolId,
    pub depth: Depth,
    pub name: Option<String>,
    pub place_frame: FrameNumber,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GotoInfo {
    pub frame: FrameNumber,
    pub stop_or_play: StopOrPlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayheadEventKind {
    FrameAdded,
    EnterFrame,
    FrameScript,
    ChildPlaced,
    ChildRemoved,
    Goto,
    Loop,
    Play,
    Stop,
    Trace,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayheadEvent {
    pub kind: PlayheadEventKind,
    pub frame: FrameNumber,
    pub child: Option<ChildId>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayheadError {
    LabelNotFound(String),
    LabelNotInScene { label: String, scene: String },
    UnknownScene(String),
    InvalidFrame(i64),
    InvalidScriptFrame(u32),
    ReentrancyLimit,
}

impl fmt::Display for PlayheadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlayheadError::LabelNotFound(label) => write!(f, "frame label not found: {label}"),
            PlayheadError::LabelNotInScene { label, scene } => {
                write!(f, "frame label {label} is not in scene {scene}")
            }
            PlayheadError::UnknownScene(scene) => write!(f, "unknown scene: {scene}"),
            PlayheadError::InvalidFrame(frame) => write!(f, "invalid frame: {frame}"),
            PlayheadError::InvalidScriptFrame(frame) => {
                write!(f, "invalid 0-based frame script index: {frame}")
            }
            PlayheadError::ReentrancyLimit => write!(f, "playhead reentrancy limit reached"),
        }
    }
}

impl std::error::Error for PlayheadError {}

pub type FrameScriptCallback = Rc<dyn Fn(&mut FrameScriptContext)>;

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

/// Callback-facing playhead state and commands. `play`/`stop` take effect
/// immediately; goto/navigation requests made by a frame script are queued
/// until that script returns.
pub struct FrameScriptContext {
    raw_frame: FrameNumber,
    current_frame: FrameNumber,
    playing: bool,
    is_playing: bool,
    total_frames: FrameNumber,
    executing_frame_script: bool,
    actions: Vec<ScriptAction>,
}

impl FrameScriptContext {
    fn new(
        raw_frame: FrameNumber,
        current_frame: FrameNumber,
        playing: bool,
        is_playing: bool,
        total_frames: FrameNumber,
        executing_frame_script: bool,
    ) -> Self {
        FrameScriptContext {
            raw_frame,
            current_frame,
            playing,
            is_playing,
            total_frames,
            executing_frame_script,
            actions: Vec::new(),
        }
    }

    pub fn raw_current_frame(&self) -> FrameNumber {
        self.raw_frame
    }

    pub fn current_frame(&self) -> FrameNumber {
        self.current_frame
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing
    }

    pub fn play(&mut self) {
        self.playing = true;
        if self.total_frames > 1 {
            self.is_playing = true;
        }
        self.actions.push(ScriptAction::Command(ScriptCommand::Play));
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.is_playing = false;
        self.actions.push(ScriptAction::Command(ScriptCommand::Stop));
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
        if !self.executing_frame_script && self.total_frames > 1 {
            self.is_playing = true;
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

/// Owns one MovieClip playhead and its timeline child instances.
pub struct MovieClipPlayhead {
    definition: Rc<TimelineDefinition>,
    current_frame: FrameNumber,
    playing: bool,
    is_playing_flag: bool,
    initialized: bool,
    children: BTreeMap<Depth, ChildInstance>,
    name_slots: BTreeMap<String, ChildId>,
    next_child_id: ChildId,
    frame_scripts: BTreeMap<FrameNumber, ScriptId>,
    scripts: HashMap<ScriptId, FrameScriptCallback>,
    next_script_id: ScriptId,
    last_script_frame: Option<FrameNumber>,
    queued_script_frame: FrameNumber,
    pending_script: bool,
    executing_frame_script: bool,
    cleanup_pending: bool,
    queued_goto: Option<GotoInfo>,
    events: Vec<PlayheadEvent>,
    reentrancy: usize,
    script_depth: usize,
}

impl MovieClipPlayhead {
    pub fn new(definition: Rc<TimelineDefinition>) -> Self {
        MovieClipPlayhead {
            definition,
            current_frame: 1,
            playing: true,
            is_playing_flag: false,
            initialized: false,
            children: BTreeMap::new(),
            name_slots: BTreeMap::new(),
            next_child_id: 1,
            frame_scripts: BTreeMap::new(),
            scripts: HashMap::new(),
            next_script_id: 1,
            last_script_frame: None,
            queued_script_frame: 1,
            pending_script: false,
            executing_frame_script: false,
            cleanup_pending: false,
            queued_goto: None,
            events: Vec::new(),
            reentrancy: 0,
            script_depth: 0,
        }
    }

    pub fn definition(&self) -> &TimelineDefinition {
        &self.definition
    }

    /// Raw absolute frame, before scene-relative conversion.
    pub fn raw_current_frame(&self) -> FrameNumber {
        self.current_frame
    }

    /// AS3 `currentFrame`, relative to the current scene when scenes exist.
    pub fn current_frame(&self) -> FrameNumber {
        match self.definition.scene_at(self.current_frame) {
            Some(scene) => self
                .current_frame
                .saturating_sub(scene.start)
                .saturating_add(1),
            None => self.current_frame,
        }
    }

    pub fn total_frames(&self) -> FrameNumber {
        self.definition.header_frames
    }

    pub fn frames_loaded(&self) -> FrameNumber {
        self.definition.loaded_frames
    }

    /// Raw timeline advancement state.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Independent Flash `isPlaying` flag. It starts false, is set by play and
    /// play-style gotos, and is cleared by an explicit stop.
    pub fn is_playing(&self) -> bool {
        self.is_playing_flag
    }

    pub fn current_label(&self) -> Option<FrameLabel> {
        let mut best: Option<FrameLabel> = None;
        for label in &self.definition.labels {
            if label.frame > self.current_frame {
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

    /// Non-null only when a label starts on the exact current frame.
    pub fn current_frame_label(&self) -> Option<String> {
        self.current_label()
            .filter(|label| label.frame == self.current_frame)
            .map(|label| label.name)
    }

    /// Labels in the current scene, with scene-local frame numbers.
    pub fn current_labels(&self) -> Vec<FrameLabel> {
        self.current_scene().labels
    }

    pub fn current_scene(&self) -> Scene {
        let scene = self
            .definition
            .scene_at(self.current_frame)
            .unwrap_or_else(|| self.definition.default_scene());
        self.definition.snapshot_scene(scene)
    }

    pub fn scenes(&self) -> Vec<Scene> {
        self.definition.scene_snapshots()
    }

    pub fn children(&self) -> Vec<&ChildInstance> {
        self.children.values().collect()
    }

    pub fn child_at_depth(&self, depth: Depth) -> Option<&ChildInstance> {
        self.children.get(&depth)
    }

    pub fn child_by_name(&self, name: &str) -> Option<&ChildInstance> {
        let id = self.name_slots.get(name)?;
        self.children.values().find(|child| child.id == *id)
    }

    /// Active instance-name slot. Reused timeline children retain their slot;
    /// removing the named child clears it. Duplicate names resolve to the
    /// greatest depth.
    pub fn name_slot(&self, name: &str) -> Option<ChildId> {
        self.name_slots.get(name).copied()
    }

    pub fn events(&self) -> &[PlayheadEvent] {
        &self.events
    }

    pub fn drain_events(&mut self) -> Vec<PlayheadEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn play(&mut self) {
        if self.total_frames() > 1 {
            self.is_playing_flag = true;
        }
        if !self.playing {
            self.playing = true;
            self.emit(PlayheadEventKind::Play, self.current_frame, None, "play");
        }
    }

    pub fn stop(&mut self) {
        let changed = self.playing || self.is_playing_flag;
        self.playing = false;
        self.is_playing_flag = false;
        if changed {
            self.emit(PlayheadEventKind::Stop, self.current_frame, None, "stop");
        }
    }

    fn natural_stop(&mut self) {
        let changed = self.playing || self.is_playing_flag;
        self.playing = false;
        self.is_playing_flag = false;
        if changed {
            self.emit(PlayheadEventKind::Stop, self.current_frame, None, "end");
        }
    }

    fn set_goto_playing(&mut self, play: bool) {
        let old_playing = self.playing;
        let old_flag = self.is_playing_flag;
        self.playing = play;
        if play && self.total_frames() > 1 {
            self.is_playing_flag = true;
        }
        // Stop-style gotos preserve isPlaying; only explicit stop/natural end
        // clears the independent flag.
        if old_playing != self.playing || old_flag != self.is_playing_flag {
            let kind = if play {
                PlayheadEventKind::Play
            } else {
                PlayheadEventKind::Stop
            };
            self.emit(kind, self.current_frame, None, "goto");
        }
    }

    // ------------------------------------------------------------------
    // Frame scripts
    // ------------------------------------------------------------------

    /// Register a callback using Flash's 0-based frame index. Re-registering
    /// a frame replaces its callback.
    pub fn add_frame_script(
        &mut self,
        zero_based_frame: u32,
        callback: FrameScriptCallback,
    ) -> Result<ScriptId, PlayheadError> {
        let frame = zero_based_frame
            .checked_add(1)
            .ok_or(PlayheadError::InvalidScriptFrame(zero_based_frame))?;
        if frame > MAX_FRAMES {
            return Err(PlayheadError::InvalidScriptFrame(zero_based_frame));
        }
        let id = self.next_script_id();
        self.scripts.insert(id, callback);
        if let Some(old) = self.frame_scripts.insert(frame, id) {
            self.scripts.remove(&old);
        }
        if self.current_frame == frame {
            if self.executing_frame_script {
                self.cleanup_pending = true;
            } else {
                self.last_script_frame = None;
                self.pending_script = true;
            }
        }
        Ok(id)
    }

    fn next_script_id(&mut self) -> ScriptId {
        let id = self.next_script_id;
        self.next_script_id = self.next_script_id.wrapping_add(1);
        id
    }

    pub fn add_frame_script_fn<F>(
        &mut self,
        zero_based_frame: u32,
        callback: F,
    ) -> Result<ScriptId, PlayheadError>
    where
        F: Fn(&mut FrameScriptContext) + 'static,
    {
        self.add_frame_script(zero_based_frame, Rc::new(callback))
    }

    pub fn remove_frame_script(
        &mut self,
        zero_based_frame: u32,
    ) -> Result<bool, PlayheadError> {
        let frame = zero_based_frame
            .checked_add(1)
            .ok_or(PlayheadError::InvalidScriptFrame(zero_based_frame))?;
        let removed = self.frame_scripts.remove(&frame).is_some();
        if removed && self.current_frame == frame {
            self.pending_script = false;
        }
        Ok(removed)
    }

    // ------------------------------------------------------------------
    // Goto and navigation
    // ------------------------------------------------------------------

    pub fn goto_and_stop<S: Into<FrameSelector>>(
        &mut self,
        selector: S,
        scene: Option<&str>,
    ) -> Result<(), PlayheadError> {
        self.goto(selector.into(), scene, StopOrPlay::Stop, false)
    }

    pub fn goto_and_play<S: Into<FrameSelector>>(
        &mut self,
        selector: S,
        scene: Option<&str>,
    ) -> Result<(), PlayheadError> {
        self.goto(selector.into(), scene, StopOrPlay::Play, true)
    }

    fn goto(
        &mut self,
        selector: FrameSelector,
        scene: Option<&str>,
        stop_or_play: StopOrPlay,
        programmatic: bool,
    ) -> Result<(), PlayheadError> {
        let mut info = self.resolve_goto(&selector, scene)?;
        info.stop_or_play = stop_or_play;
        if programmatic && !self.executing_frame_script && self.total_frames() > 1 {
            self.is_playing_flag = true;
        }
        self.request_goto(info);
        Ok(())
    }

    pub fn next_frame(&mut self) -> Result<(), PlayheadError> {
        if let Some(info) = self.next_frame_info() {
            self.request_goto(info);
        }
        Ok(())
    }

    pub fn prev_frame(&mut self) -> Result<(), PlayheadError> {
        if let Some(info) = self.prev_frame_info() {
            self.request_goto(info);
        }
        Ok(())
    }

    pub fn next_scene(&mut self) -> Result<(), PlayheadError> {
        if let Some(info) = self.next_scene_info() {
            self.request_goto(info);
        }
        Ok(())
    }

    pub fn prev_scene(&mut self) -> Result<(), PlayheadError> {
        if let Some(info) = self.prev_scene_info() {
            self.request_goto(info);
        }
        Ok(())
    }

    fn resolve_goto(
        &self,
        selector: &FrameSelector,
        scene_name: Option<&str>,
    ) -> Result<GotoInfo, PlayheadError> {
        let scene = match scene_name {
            Some(name) => Some(
                self.definition
                    .scene_by_name(name)
                    .ok_or_else(|| PlayheadError::UnknownScene(name.to_string()))?,
            ),
            None => None,
        };
        let active_scene = scene
            .clone()
            .or_else(|| self.definition.scene_at(self.current_frame))
            .unwrap_or_else(|| self.definition.default_scene());
        let offset = active_scene.start.saturating_sub(1) as i64;
        match selector {
            FrameSelector::Frame(frame) => {
                Ok(self.make_goto((*frame).saturating_add(offset), StopOrPlay::Stop))
            }
            FrameSelector::Label(text) => {
                if let Some(number) = coerce_numeric_string(text) {
                    let frame = if number.is_nan() {
                        0
                    } else if number >= i64::MAX as f64 {
                        i64::MAX
                    } else if number <= i64::MIN as f64 {
                        i64::MIN
                    } else {
                        number as i64
                    };
                    return Ok(self.make_goto(frame.saturating_add(offset), StopOrPlay::Stop));
                }
                if scene.is_some() {
                    let end = active_scene.start.saturating_add(active_scene.length);
                    let found = self.definition.labels.iter().find(|label| {
                        label.name == *text
                            && label.frame >= active_scene.start
                            && label.frame < end
                    });
                    return found
                        .map(|label| GotoInfo {
                            frame: self.clamp_frame(label.frame),
                            stop_or_play: StopOrPlay::Stop,
                        })
                        .ok_or_else(|| PlayheadError::LabelNotInScene {
                            label: text.clone(),
                            scene: active_scene.name,
                        });
                }
                let frame = self
                    .definition
                    .label_frame(text)
                    .ok_or_else(|| PlayheadError::LabelNotFound(text.clone()))?;
                Ok(GotoInfo {
                    frame: self.clamp_frame(frame),
                    stop_or_play: StopOrPlay::Stop,
                })
            }
        }
    }

    fn make_goto(&self, frame: i64, _stop: StopOrPlay) -> GotoInfo {
        GotoInfo {
            frame: self.clamp_signed(frame),
            stop_or_play: StopOrPlay::Stop,
        }
    }

    fn clamp_signed(&self, frame: i64) -> FrameNumber {
        let loaded = self.definition.loaded_frames.max(1) as i64;
        frame.max(1).min(loaded) as FrameNumber
    }

    fn clamp_frame(&self, frame: FrameNumber) -> FrameNumber {
        let loaded = self.definition.loaded_frames.max(1);
        frame.max(1).min(loaded)
    }

    fn next_frame_info(&self) -> Option<GotoInfo> {
        if self.current_frame < self.total_frames() {
            Some(GotoInfo {
                frame: self.current_frame + 1,
                stop_or_play: StopOrPlay::Stop,
            })
        } else {
            None
        }
    }

    fn prev_frame_info(&self) -> Option<GotoInfo> {
        if self.current_frame > 1 {
            Some(GotoInfo {
                frame: self.current_frame - 1,
                stop_or_play: StopOrPlay::Stop,
            })
        } else {
            None
        }
    }

    fn next_scene_info(&self) -> Option<GotoInfo> {
        if self.definition.scenes.is_empty() {
            return None;
        }
        let current = self.definition.scene_at(self.current_frame);
        self.definition
            .scenes
            .iter()
            .filter(|scene| scene.start > self.current_frame)
            .min_by_key(|scene| scene.start)
            .cloned()
            .or(current)
            .map(|scene| GotoInfo {
                frame: scene.start,
                stop_or_play: StopOrPlay::Play,
            })
    }

    fn prev_scene_info(&self) -> Option<GotoInfo> {
        if self.definition.scenes.is_empty() {
            return None;
        }
        let current = self.definition.scene_at(self.current_frame);
        let current_start = current
            .as_ref()
            .map(|scene| scene.start)
            .unwrap_or(self.current_frame);
        self.definition
            .scenes
            .iter()
            .filter(|scene| scene.start < current_start)
            .max_by_key(|scene| scene.start)
            .cloned()
            .or(current)
            .map(|scene| GotoInfo {
                frame: scene.start,
                stop_or_play: StopOrPlay::Play,
            })
    }

    fn request_goto(&mut self, info: GotoInfo) {
        if self.executing_frame_script {
            self.queued_goto = Some(info);
            self.emit(PlayheadEventKind::Goto, info.frame, None, "queued");
            return;
        }
        self.emit(PlayheadEventKind::Goto, info.frame, None, "immediate");
        self.goto_now(info);
    }

    fn goto_now(&mut self, info: GotoInfo) {
        let target = self.clamp_frame(info.frame);
        self.set_goto_playing(info.stop_or_play == StopOrPlay::Play);
        if target != self.current_frame || !self.initialized {
            self.current_frame = target;
            self.initialized = true;
            self.emit(PlayheadEventKind::FrameAdded, target, None, "goto");
            self.rebuild_children(target);
            self.queue_arrival(target);
            self.run_frame_script();
        } else {
            // A no-op goto still announces the arrival and runs lifecycle
            // bookkeeping, but does not rerun an already-completed script.
            self.initialized = true;
            self.emit(PlayheadEventKind::FrameAdded, target, None, "goto");
            self.queue_arrival(target);
            self.run_frame_script();
        }
    }
}

use std::collections::HashSet;

impl MovieClipPlayhead {
    fn emit(
        &mut self,
        kind: PlayheadEventKind,
        frame: FrameNumber,
        child: Option<ChildId>,
        message: &str,
    ) {
        self.events.push(PlayheadEvent {
            kind,
            frame,
            child,
            message: message.to_string(),
        });
    }

    fn allocate_child(&mut self) -> ChildId {
        let id = self.next_child_id;
        self.next_child_id = self.next_child_id.wrapping_add(1);
        id
    }

    fn new_child(&mut self, spec: &SymbolSpec, frame: FrameNumber) -> ChildInstance {
        ChildInstance {
            id: self.allocate_child(),
            symbol: spec.symbol,
            depth: spec.depth,
            name: spec.name.clone(),
            place_frame: frame,
        }
    }

    fn rebuild_name_slots(&mut self) {
        self.name_slots.clear();
        for child in self.children.values() {
            if let Some(name) = &child.name {
                self.name_slots.insert(name.clone(), child.id);
            }
        }
    }

    /// Apply one frame's deltas in stable depth order.
    fn apply_frame(&mut self, frame: FrameNumber) {
        let Some(spec) = self.definition.frame(frame).cloned() else {
            return;
        };
        for operation in spec.sorted_operations() {
            match operation {
                FrameOperation::Remove { depth } => {
                    if let Some(child) = self.children.remove(&depth) {
                        self.emit(
                            PlayheadEventKind::ChildRemoved,
                            frame,
                            Some(child.id),
                            "remove",
                        );
                    }
                }
                FrameOperation::Place(spec) => {
                    let existing = self.children.get(&spec.depth).cloned();
                    let child = if let Some(old) = existing
                        .as_ref()
                        .filter(|old| old.symbol == spec.symbol)
                        .cloned()
                    {
                        let mut child = old;
                        child.name = spec.name.clone();
                        child.place_frame = frame;
                        child
                    } else {
                        if let Some(old) = existing {
                            self.emit(
                                PlayheadEventKind::ChildRemoved,
                                frame,
                                Some(old.id),
                                "replace",
                            );
                        }
                        self.new_child(&spec, frame)
                    };
                    let id = child.id;
                    self.children.insert(spec.depth, child);
                    self.emit(PlayheadEventKind::ChildPlaced, frame, Some(id), "place");
                }
            }
        }
        self.rebuild_name_slots();
    }

    /// Recompute final depth placements through `target` for a goto. Compatible
    /// existing children retain identity; script/name slots are rebuilt from
    /// the resulting depth-sorted children.
    fn rebuild_children(&mut self, target: FrameNumber) {
        let mut final_specs: BTreeMap<Depth, (SymbolSpec, FrameNumber)> = BTreeMap::new();
        let fold_target = target.min(self.definition.frames.len() as u32);
        for frame in 1..=fold_target {
            let Some(spec) = self.definition.frame(frame).cloned() else {
                continue;
            };
            for operation in spec.sorted_operations() {
                match operation {
                    FrameOperation::Remove { depth } => {
                        final_specs.remove(&depth);
                    }
                    FrameOperation::Place(spec) => {
                        final_specs.insert(spec.depth, (spec, frame));
                    }
                }
            }
        }

        let old_children = self.children.clone();
        let mut new_children = BTreeMap::new();
        let mut reused = HashSet::new();
        for (depth, (spec, place_frame)) in final_specs {
            let old = old_children.get(&depth).filter(|child| {
                child.symbol == spec.symbol && child.place_frame <= target
            });
            let (child, was_reused) = if let Some(old) = old {
                let mut child = old.clone();
                child.name = spec.name.clone();
                child.place_frame = place_frame;
                reused.insert(child.id);
                (child, true)
            } else {
                (self.new_child(&spec, place_frame), false)
            };
            new_children.insert(depth, child);
            let _ = was_reused;
        }

        for (_, old) in &old_children {
            if !reused.contains(&old.id) {
                self.emit(
                    PlayheadEventKind::ChildRemoved,
                    target,
                    Some(old.id),
                    "goto remove",
                );
            }
        }
        for (_, child) in &new_children {
            if !reused.contains(&child.id) {
                self.emit(
                    PlayheadEventKind::ChildPlaced,
                    target,
                    Some(child.id),
                    "goto place",
                );
            }
        }
        self.children = new_children;
        self.rebuild_name_slots();
    }

    fn queue_arrival(&mut self, frame: FrameNumber) {
        self.queued_script_frame = frame;
        if self.last_script_frame != Some(frame) {
            self.last_script_frame = None;
        }
        self.pending_script = self.frame_scripts.contains_key(&frame);
    }

    fn initialize(&mut self) {
        self.current_frame = 1;
        self.initialized = true;
        self.emit(PlayheadEventKind::FrameAdded, 1, None, "initial");
        self.rebuild_children(1);
        self.queue_arrival(1);
    }

    fn advance(&mut self) {
        let loaded = self.definition.loaded_frames;
        if loaded == 0 {
            self.natural_stop();
            return;
        }
        if self.current_frame < loaded {
            self.current_frame += 1;
            let frame = self.current_frame;
            self.emit(PlayheadEventKind::FrameAdded, frame, None, "advance");
            self.apply_frame(frame);
            self.queue_arrival(frame);
        } else if loaded <= 1 || !self.definition.has_end_tag {
            self.natural_stop();
        } else {
            self.current_frame = 1;
            self.emit(PlayheadEventKind::Loop, 1, None, "loop");
            self.emit(PlayheadEventKind::FrameAdded, 1, None, "loop");
            self.rebuild_children(1);
            self.queue_arrival(1);
        }
    }

    /// Advance and run one enterFrame tick. The first tick initializes frame 1
    /// without advancing it; subsequent playing ticks advance, loop, or stop.
    pub fn enter_frame(&mut self) {
        if self.reentrancy >= MAX_REENTRANCY {
            return;
        }
        self.reentrancy += 1;
        if !self.initialized {
            self.initialize();
        } else if self.playing {
            self.advance();
        }
        let frame = self.current_frame;
        self.emit(PlayheadEventKind::EnterFrame, frame, None, "enterFrame");
        self.run_frame_script();
        self.reentrancy -= 1;
    }

    /// Alias for hosts that call the tick operation `tick`.
    pub fn tick(&mut self) {
        self.enter_frame();
    }

    fn run_frame_script(&mut self) {
        if self.executing_frame_script || self.script_depth >= MAX_REENTRANCY {
            return;
        }
        self.script_depth += 1;
        let queued_frame = self.queued_script_frame;
        let pending = self.pending_script;
        let last = self.last_script_frame;
        let script_id = self.frame_scripts.get(&queued_frame).copied();
        if pending && last != Some(queued_frame) {
            if let Some(script_id) = script_id {
                self.last_script_frame = Some(queued_frame);
                self.pending_script = false;
                self.executing_frame_script = true;
                self.emit(
                    PlayheadEventKind::FrameScript,
                    queued_frame,
                    None,
                    "frame script",
                );
                if let Some(callback) = self.scripts.get(&script_id).cloned() {
                    let mut context = FrameScriptContext::new(
                        self.current_frame,
                        self.current_frame(),
                        self.playing,
                        self.is_playing_flag,
                        self.total_frames(),
                        true,
                    );
                    callback(&mut context);
                    // Gotos are queued while this flag is true; play/stop are
                    // applied immediately in action order.
                    self.apply_script_actions(context.actions);
                }
                self.executing_frame_script = false;
            } else {
                self.pending_script = false;
            }
        }

        if let Some(info) = self.queued_goto.take() {
            self.goto_now(info);
        }
        if self.cleanup_pending {
            self.cleanup_pending = false;
            self.last_script_frame = None;
            self.pending_script = self.frame_scripts.contains_key(&self.current_frame);
            self.run_frame_script();
        }
        self.script_depth -= 1;
    }

    fn apply_script_actions(&mut self, actions: Vec<ScriptAction>) {
        for action in actions {
            match action {
                ScriptAction::Trace(message) => {
                    self.emit(PlayheadEventKind::Trace, self.current_frame, None, &message);
                }
                ScriptAction::Command(ScriptCommand::Play) => self.play(),
                ScriptAction::Command(ScriptCommand::Stop) => self.stop(),
                ScriptAction::Command(ScriptCommand::Goto {
                    selector,
                    scene,
                    stop_or_play,
                    programmatic,
                }) => {
                    if programmatic && !self.executing_frame_script && self.total_frames() > 1 {
                        self.is_playing_flag = true;
                    }
                    match self.resolve_goto(&selector, scene.as_deref()) {
                        Ok(mut info) => {
                            info.stop_or_play = stop_or_play;
                            self.request_goto(info);
                        }
                        Err(error) => {
                            self.emit(PlayheadEventKind::Error, self.current_frame, None, &error.to_string());
                        }
                    }
                }
                ScriptAction::Command(ScriptCommand::NextFrame) => {
                    if let Some(info) = self.next_frame_info() {
                        self.request_goto(info);
                    }
                }
                ScriptAction::Command(ScriptCommand::PrevFrame) => {
                    if let Some(info) = self.prev_frame_info() {
                        self.request_goto(info);
                    }
                }
                ScriptAction::Command(ScriptCommand::NextScene) => {
                    if let Some(info) = self.next_scene_info() {
                        self.request_goto(info);
                    }
                }
                ScriptAction::Command(ScriptCommand::PrevScene) => {
                    if let Some(info) = self.prev_scene_info() {
                        self.request_goto(info);
                    }
                }
            }
        }
    }
}

/// Coerce a string to a number using Flash-like numeric-prefix behavior.
/// Numeric strings take precedence over labels during goto resolution.
fn coerce_numeric_string(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    match lower.as_str() {
        "inf" | "+inf" | "infinity" | "+infinity" => return Some(f64::INFINITY),
        "-inf" | "-infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    let (sign, unsigned) = if let Some(rest) = text.strip_prefix('-') {
        (-1.0, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (1.0, rest)
    } else {
        (1.0, text)
    };
    if let Some(hex) = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
    {
        let digits: String = hex.chars().take_while(|ch| ch.is_ascii_hexdigit()).collect();
        if digits.is_empty() {
            return None;
        }
        let value = u128::from_str_radix(&digits, 16).ok()? as f64;
        return Some(sign * value);
    }
    let bytes = unsigned.as_bytes();
    let mut index = 0;
    let mut digits = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits += 1;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if index < bytes.len() && (bytes[index] == b'e' || bytes[index] == b'E') {
        let exponent_start = index;
        index += 1;
        if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
            index += 1;
        }
        let exponent_digits = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == exponent_digits {
            index = exponent_start;
        }
    }
    let value = unsigned[..index].parse::<f64>().ok()?;
    if value.is_nan() {
        None
    } else {
        Some(sign * value)
    }
}

#[cfg(test)]
mod tests_definitions {
    use super::*;

    fn player(frames: u32) -> MovieClipPlayhead {
        MovieClipPlayhead::new(Rc::new(TimelineDefinition::new(frames)))
    }

    fn traces(playhead: &MovieClipPlayhead) -> Vec<String> {
        playhead
            .events()
            .iter()
            .filter(|event| event.kind == PlayheadEventKind::Trace)
            .map(|event| event.message.clone())
            .collect()
    }

    #[test]
    fn total_frames_and_default_scene() {
        let playhead = player(4);
        assert_eq!(playhead.total_frames(), 4);
        assert_eq!(playhead.frames_loaded(), 4);
        assert_eq!(playhead.raw_current_frame(), 1);
        assert_eq!(playhead.current_frame(), 1);
        assert!(playhead.playing());
        assert!(!playhead.is_playing());
        let scenes = playhead.scenes();
        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].name, "");
        assert_eq!(scenes[0].start, 1);
        assert_eq!(scenes[0].length, 4);
        assert_eq!(playhead.current_scene(), scenes[0]);
    }

    #[test]
    fn current_label_and_exact_frame_label() {
        let definition = TimelineDefinition::new(4)
            .with_label(1, "intro")
            .with_label(2, "middle");
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.goto_and_stop(3, None).unwrap();
        assert_eq!(playhead.current_label().unwrap().name, "middle");
        assert_eq!(playhead.current_frame_label(), None);
        playhead.goto_and_stop(2, None).unwrap();
        assert_eq!(playhead.current_label().unwrap().name, "middle");
        assert_eq!(playhead.current_frame_label().as_deref(), Some("middle"));
    }

    #[test]
    fn duplicate_labels_current_latest_but_goto_first() {
        let definition = TimelineDefinition::new(3)
            .with_label(2, "first")
            .with_label(2, "second");
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.goto_and_stop(2, None).unwrap();
        assert_eq!(playhead.current_label().unwrap().name, "second");
        playhead.goto_and_stop("first", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
    }

    #[test]
    fn current_labels_are_scene_local() {
        let definition = TimelineDefinition::new(6)
            .with_scene(Scene::new("S1", 1, 3))
            .with_scene(Scene::new("S2", 4, 3))
            .with_label(1, "a")
            .with_label(4, "b")
            .with_label(5, "c");
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.goto_and_stop(2, Some("S2")).unwrap();
        let labels = playhead.current_labels();
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].name, "b");
        assert_eq!(labels[0].frame, 1);
        assert_eq!(labels[1].name, "c");
        assert_eq!(labels[1].frame, 2);
    }

    #[test]
    fn scenes_are_sorted_and_lookup_by_name() {
        let definition = TimelineDefinition::new(6)
            .with_scene(Scene::new("S2", 4, 2))
            .with_scene(Scene::new("S1", 1, 3));
        let playhead = MovieClipPlayhead::new(Rc::new(definition));
        let scenes = playhead.scenes();
        assert_eq!(scenes[0].name, "S1");
        assert_eq!(scenes[1].name, "S2");
        assert_eq!(playhead.definition().scene_by_name("S2").unwrap().start, 4);
        assert!(playhead.definition().scene_by_name("missing").is_none());
    }

    #[test]
    fn scene_offsets_make_current_frame_scene_relative() {
        let definition = TimelineDefinition::new(6)
            .with_scene(Scene::new("S1", 1, 3))
            .with_scene(Scene::new("S2", 4, 3));
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.goto_and_stop(1, Some("S2")).unwrap();
        assert_eq!(playhead.raw_current_frame(), 4);
        assert_eq!(playhead.current_frame(), 1);
        playhead.goto_and_stop(2, Some("S2")).unwrap();
        assert_eq!(playhead.raw_current_frame(), 5);
        assert_eq!(playhead.current_frame(), 2);
        assert_eq!(playhead.current_scene().name, "S2");
    }

    #[test]
    fn numeric_goto_clamps_to_loaded_frames() {
        let mut playhead = player(5);
        playhead.goto_and_stop(-10, None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
        playhead.goto_and_stop(999, None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 5);
        playhead.goto_and_stop(0, None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
    }

    #[test]
    fn numeric_string_goto_coerces_and_clamps() {
        let mut playhead = player(5);
        playhead.goto_and_stop(" 2 ", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
        playhead.goto_and_stop("3.9", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 3);
        playhead.goto_and_stop("999", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 5);
        playhead.goto_and_stop("-4", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
    }

    #[test]
    fn numeric_string_prefix_and_hex_are_supported() {
        let mut playhead = player(20);
        playhead.goto_and_stop("2frames", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
        playhead.goto_and_stop("0x10", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 16);
        playhead.goto_and_stop("1e1", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 10);
    }

    #[test]
    fn label_goto_and_invalid_label_throws() {
        let definition = TimelineDefinition::new(4).with_label(3, "target");
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.goto_and_stop("target", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 3);
        let error = playhead.goto_and_stop("missing", None).unwrap_err();
        assert!(matches!(error, PlayheadError::LabelNotFound(_)));
        assert_eq!(playhead.raw_current_frame(), 3);
    }

    #[test]
    fn numeric_looking_label_is_treated_as_number() {
        let definition = TimelineDefinition::new(4)
            .with_label(2, "2")
            .with_label(3, "three");
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.goto_and_stop("2", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
        playhead.goto_and_stop("three", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 3);
    }

    #[test]
    fn label_must_belong_to_requested_scene() {
        let definition = TimelineDefinition::new(5)
            .with_scene(Scene::new("S1", 1, 2))
            .with_scene(Scene::new("S2", 3, 3))
            .with_label(1, "a")
            .with_label(4, "b");
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.goto_and_stop("b", None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 4);
        assert!(matches!(
            playhead.goto_and_stop("b", Some("S1")),
            Err(PlayheadError::LabelNotInScene { .. })
        ));
        assert_eq!(playhead.raw_current_frame(), 4);
    }

    #[test]
    fn unknown_scene_is_an_error() {
        let definition = TimelineDefinition::new(3).with_scene(Scene::new("S1", 1, 3));
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        assert!(matches!(
            playhead.goto_and_stop(1, Some("missing")),
            Err(PlayheadError::UnknownScene(_))
        ));
    }

    #[test]
    fn next_and_prev_frame_respect_bounds() {
        let mut playhead = player(3);
        playhead.prev_frame().unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
        playhead.next_frame().unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
        playhead.next_frame().unwrap();
        assert_eq!(playhead.raw_current_frame(), 3);
        playhead.next_frame().unwrap();
        assert_eq!(playhead.raw_current_frame(), 3);
        playhead.prev_frame().unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
    }

    #[test]
    fn stop_style_navigation_preserves_is_playing_flag() {
        let mut playhead = player(4);
        playhead.play();
        assert!(playhead.is_playing());
        playhead.next_frame().unwrap();
        assert!(!playhead.playing());
        assert!(playhead.is_playing());
        playhead.prev_frame().unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
        assert!(playhead.is_playing());
    }

    #[test]
    fn play_stop_and_goto_interaction() {
        let mut playhead = player(4);
        assert!(!playhead.is_playing());
        playhead.play();
        assert!(playhead.is_playing());
        playhead.stop();
        assert!(!playhead.is_playing());
        playhead.play();
        playhead.goto_and_stop(2, None).unwrap();
        assert!(!playhead.playing());
        assert!(playhead.is_playing());
        playhead.stop();
        assert!(!playhead.is_playing());
    }

    #[test]
    fn goto_and_play_sets_flag_and_plays() {
        let mut playhead = player(4);
        playhead.goto_and_play(2, None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
        assert!(playhead.playing());
        assert!(playhead.is_playing());
    }

    #[test]
    fn single_frame_play_does_not_set_is_playing() {
        let mut playhead = player(1);
        playhead.play();
        assert!(!playhead.is_playing());
        playhead.stop();
        assert!(!playhead.is_playing());
    }

    #[test]
    fn next_and_prev_scene_wrap_to_current_scene() {
        let definition = TimelineDefinition::new(6)
            .with_scene(Scene::new("S1", 1, 2))
            .with_scene(Scene::new("S2", 3, 2))
            .with_scene(Scene::new("S3", 5, 2));
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.next_scene().unwrap();
        assert_eq!(playhead.raw_current_frame(), 3);
        playhead.next_scene().unwrap();
        assert_eq!(playhead.raw_current_frame(), 5);
        playhead.next_scene().unwrap();
        assert_eq!(playhead.raw_current_frame(), 5);
        playhead.prev_scene().unwrap();
        assert_eq!(playhead.raw_current_frame(), 3);
        playhead.prev_scene().unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
        playhead.prev_scene().unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
    }

    #[test]
    fn header_total_frames_differs_from_loaded_clamp() {
        let definition = TimelineDefinition::new(5).with_loaded_frames(2);
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        assert_eq!(playhead.total_frames(), 5);
        assert_eq!(playhead.frames_loaded(), 2);
        playhead.goto_and_stop(5, None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
        assert_eq!(playhead.total_frames(), 5);
    }

    #[test]
    fn default_scene_contains_all_labels() {
        let definition = TimelineDefinition::new(3)
            .with_label(1, "a")
            .with_label(3, "c");
        let playhead = MovieClipPlayhead::new(Rc::new(definition));
        let labels = playhead.current_labels();
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].frame, 1);
        assert_eq!(labels[1].frame, 3);
    }

    #[test]
    fn traces_helper_is_available_for_script_tests() {
        let mut playhead = player(1);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("ok"))
            .unwrap();
        playhead.enter_frame();
        assert_eq!(traces(&playhead), vec!["ok"]);
    }
}

