//! Clean-room, std-only CPU model of Flash's display list, usable
//! later by the AVM2 runtime and the renderer.
//!
//! Scope:
//! * `flash.geom.Matrix` 2D affine transforms with Flash semantics:
//!   every mutator (`scale`, `rotate`, `translate`, `concat`)
//!   pre-multiplies (`this = M x this`), exactly as in the
//!   playerglobal `Matrix.as`; `invert()` mirrors AS division by
//!   zero (singular matrices yield inf/NaN entries), while
//!   `inverted()` is the checked variant.
//! * Flash fixed-point scale semantics: scale factors are quantized
//!   through 16.16 fixed point (`Fixed16`, round ties to even) on
//!   write, matching the fixed-point storage of matrix scale
//!   entries in SWF/rendering.
//! * `DisplayObject`: parent/root/stage links, name, visible, alpha
//!   (clamped 0..=1), x/y/scaleX/scaleY/rotation (normalized to
//!   [0, 360) per task spec; `rotation_signed()` exposes Flash's
//!   [-180, 180] form), width/height via local bounds, local matrix
//!   `T x R x S`, `localToGlobal`/`globalToLocal`, `getBounds`/
//!   `getRect`, `hitTestPoint`/`hitTestObject` over simple bounding
//!   boxes.
//! * `DisplayObjectContainer` operations with Flash error ids:
//!   #2024 (add self/ancestor), #2025 (not a child of the caller),
//!   #2006 (index out of bounds). Children are ordered back-to-front
//!   (index 0 = bottom); `addChild` reparents automatically.
//! * Sprite/MovieClip timeline basics: currentFrame/totalFrames/
//!   currentLabel/currentLabels/scenes, gotoAndStop/gotoAndPlay by
//!   frame/label/scene, frame scripts and added/enterFrame event
//!   bookkeeping.
//! * `Stage`: stageWidth/stageHeight/quality/frameRate/focus.
//!
//! Deliberate simplifications (host/renderer concerns): bounds are
//! plain local-axis-aligned boxes (no strokes/filters/geometry),
//! `getRect` equals `getBounds`, hit tests use bounding boxes, and
//! matrix decomposition is exact only for rotation+scale matrices
//! (skew is approximated).

use std::cell::RefCell;
use std::fmt;
use std::rc::{Rc, Weak};

// ---------------------------------------------------------------------------
// Fixed-point 16.16 (Flash matrix scale storage)
// ---------------------------------------------------------------------------

/// Signed 16.16 fixed-point value, as used for matrix scale entries
/// in SWF files and Flash's renderer. Conversion rounds to nearest,
/// ties to even, and clamps to the `i32` range; non-finite inputs
/// become zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed16(pub i32);

impl Fixed16 {
    pub const ONE: f64 = 65536.0;

    pub fn from_f64(value: f64) -> Fixed16 {
        if !value.is_finite() {
            return Fixed16(0);
        }
        let scaled = value * Self::ONE;
        let clamped = if scaled >= 2_147_483_648.0 {
            i32::MAX as f64
        } else if scaled <= -2_147_483_648.0 {
            i32::MIN as f64
        } else {
            scaled.round_ties_even()
        };
        Fixed16(clamped as i32)
    }

    pub fn to_f64(self) -> f64 {
        self.0 as f64 / Self::ONE
    }
}

// ---------------------------------------------------------------------------
// Geometry primitives
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }
}

/// Local-space axis-aligned bounding box of a display object.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Bounds {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    pub fn corners(&self) -> [Point; 4] {
        [
            Point::new(self.x, self.y),
            Point::new(self.x + self.width, self.y),
            Point::new(self.x + self.width, self.y + self.height),
            Point::new(self.x, self.y + self.height),
        ]
    }

    /// Axis-aligned hull of the box transformed by `m`.
    pub fn transformed_hull(&self, m: &Matrix) -> Bounds {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for corner in self.corners() {
            let p = m.transform_point(corner);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        Bounds::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    pub fn contains_point(&self, p: Point) -> bool {
        p.x >= self.x
            && p.x <= self.x + self.width
            && p.y >= self.y
            && p.y <= self.y + self.height
    }

    pub fn intersects(&self, other: &Bounds) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

// ---------------------------------------------------------------------------
// flash.geom.Matrix (2D affine, Flash playerglobal semantics)
// ---------------------------------------------------------------------------

/// 2D affine matrix: `x' = a*x + c*y + tx`, `y' = b*x + d*y + ty`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub const fn new(a: f64, b: f64, c: f64, d: f64, tx: f64, ty: f64) -> Matrix {
        Matrix { a, b, c, d, tx, ty }
    }

    pub fn scale(sx: f64, sy: f64) -> Matrix {
        Matrix {
            a: sx,
            d: sy,
            ..Matrix::IDENTITY
        }
    }

    /// `rotate` with an angle in radians (Flash `Matrix.rotate`).
    pub fn rotate(radians: f64) -> Matrix {
        let (sin, cos) = radians.sin_cos();
        Matrix {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            ..Matrix::IDENTITY
        }
    }

    pub fn translate(dx: f64, dy: f64) -> Matrix {
        Matrix {
            tx: dx,
            ty: dy,
            ..Matrix::IDENTITY
        }
    }

    /// `createBox(scaleX, scaleY, rotation, tx, ty)`: identity, then
    /// rotate (radians from degrees), scale, translate — each
    /// pre-multiplying, so the result is `T x S x R`.
    pub fn create_box(sx: f64, sy: f64, rotation_deg: f64, tx: f64, ty: f64) -> Matrix {
        let mut m = Matrix::IDENTITY;
        m.rotate_in_place(rotation_deg.to_radians());
        m.scale_in_place(sx, sy);
        m.translate_in_place(tx, ty);
        m
    }

    /// `createGradientBox(width, height, rotation, tx, ty)`.
    pub fn create_gradient_box(
        width: f64,
        height: f64,
        rotation_deg: f64,
        tx: f64,
        ty: f64,
    ) -> Matrix {
        Matrix::create_box(
            width / 1638.4,
            height / 1638.4,
            rotation_deg,
            tx + width / 2.0,
            ty + height / 2.0,
        )
    }

    /// Pre-multiply by a rotation (`this = R x this`).
    pub fn rotate_in_place(&mut self, radians: f64) {
        let (sin, cos) = radians.sin_cos();
        let (a, b, c, d, tx, ty) = (self.a, self.b, self.c, self.d, self.tx, self.ty);
        self.a = cos * a + (-sin) * b;
        self.b = sin * a + cos * b;
        self.c = cos * c + (-sin) * d;
        self.d = sin * c + cos * d;
        self.tx = cos * tx + (-sin) * ty;
        self.ty = sin * tx + cos * ty;
    }

    /// Pre-multiply by a scale (`this = S x this`), Flash
    /// `Matrix.scale` semantics: a/c/tx by sx, b/d/ty by sy.
    pub fn scale_in_place(&mut self, sx: f64, sy: f64) {
        self.a *= sx;
        self.b *= sy;
        self.c *= sx;
        self.d *= sy;
        self.tx *= sx;
        self.ty *= sy;
    }

    /// Pre-multiply by a translation (`tx += dx`, `ty += dy`).
    pub fn translate_in_place(&mut self, dx: f64, dy: f64) {
        self.tx += dx;
        self.ty += dy;
    }

    /// Flash `Matrix.concat(m)`: `this = m x this` (the argument is
    /// applied in the parent space, after this matrix).
    pub fn concat(&mut self, m: &Matrix) {
        let (a, b, c, d, tx, ty) = (self.a, self.b, self.c, self.d, self.tx, self.ty);
        self.a = m.a * a + m.c * b;
        self.b = m.b * a + m.d * b;
        self.c = m.a * c + m.c * d;
        self.d = m.b * c + m.d * d;
        self.tx = m.a * tx + m.c * ty + m.tx;
        self.ty = m.b * tx + m.d * ty + m.ty;
    }

    /// `self x m` (apply `m` in local space first, then `self`).
    pub fn multiplied(&self, m: &Matrix) -> Matrix {
        let mut r = *m;
        r.concat(self);
        r
    }

    pub fn determinant(&self) -> f64 {
        self.a * self.d - self.c * self.b
    }

    /// Checked inverse; `None` for singular matrices.
    pub fn inverted(&self) -> Option<Matrix> {
        let det = self.determinant();
        if det == 0.0 {
            return None;
        }
        Some(Matrix {
            a: self.d / det,
            b: self.b / (-det),
            c: self.c / (-det),
            d: self.a / det,
            tx: (self.d * self.tx - self.c * self.ty) / (-det),
            ty: (self.b * self.tx - self.a * self.ty) / det,
        })
    }

    /// Flash `Matrix.invert()`: in place, mirroring AS division by
    /// zero — a singular matrix yields inf/NaN entries rather than
    /// an error.
    pub fn invert(&mut self) {
        let det = self.determinant();
        let (a, b, c, d, tx, ty) = (self.a, self.b, self.c, self.d, self.tx, self.ty);
        self.a = d / det;
        self.b = b / (-det);
        self.c = c / (-det);
        self.d = a / det;
        self.tx = (d * tx - c * ty) / (-det);
        self.ty = (b * tx - a * ty) / det;
    }

    pub fn transform_point(&self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.tx,
            self.b * p.x + self.d * p.y + self.ty,
        )
    }

    /// `deltaTransformPoint`: like `transformPoint` but ignores the
    /// translation.
    pub fn delta_transform_point(&self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y,
            self.b * p.x + self.d * p.y,
        )
    }

    /// Quantize a–d through 16.16 fixed point (Flash fixed-point
    /// scale semantics); translation stays in f64 pixels.
    pub fn quantize_fixed16(&mut self) {
        self.a = Fixed16::from_f64(self.a).to_f64();
        self.b = Fixed16::from_f64(self.b).to_f64();
        self.c = Fixed16::from_f64(self.c).to_f64();
        self.d = Fixed16::from_f64(self.d).to_f64();
    }

    /// Decompose into `(scale_x, scale_y, rotation_deg, tx, ty)`.
    /// Exact for rotation+scale matrices; skew is approximated
    /// (scaleY absorbs the determinant).
    pub fn decompose(&self) -> (f64, f64, f64, f64, f64) {
        let det = self.determinant();
        let sx = (self.a * self.a + self.b * self.b).sqrt();
        if sx == 0.0 {
            let sy = (self.c * self.c + self.d * self.d).sqrt();
            return (0.0, sy, 0.0, self.tx, self.ty);
        }
        let rotation = normalize_rotation(self.b.atan2(self.a).to_degrees());
        (sx, det / sx, rotation, self.tx, self.ty)
    }
}

/// Normalize a rotation in degrees into [0, 360) (task spec).
/// Non-finite input normalizes to 0.
pub fn normalize_rotation(degrees: f64) -> f64 {
    if !degrees.is_finite() {
        return 0.0;
    }
    let mut r = degrees % 360.0;
    if r < 0.0 {
        r += 360.0;
    }
    r
}

// ---------------------------------------------------------------------------
// Errors (Flash error ids)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplayError {
    /// #2024: an object cannot be added as a child of itself (or of
    /// its own descendant, which would create a cycle).
    SelfChild,
    /// #2025: the supplied DisplayObject must be a child of the caller.
    NotAChild,
    /// #2006 (RangeError): the supplied index is out of bounds.
    IndexOutOfBounds,
    /// Host-specific: the object is not a DisplayObjectContainer.
    NotAContainer,
    /// Host-specific: the object has no timeline (not a
    /// Sprite/MovieClip).
    NoTimeline,
}

impl DisplayError {
    pub fn error_id(&self) -> u32 {
        match self {
            DisplayError::SelfChild => 2024,
            DisplayError::NotAChild => 2025,
            DisplayError::IndexOutOfBounds => 2006,
            DisplayError::NotAContainer | DisplayError::NoTimeline => 0,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            DisplayError::SelfChild => "An object cannot be added as a child of itself.",
            DisplayError::NotAChild => "The supplied DisplayObject must be a child of the caller.",
            DisplayError::IndexOutOfBounds => "The supplied index is out of bounds.",
            DisplayError::NotAContainer => "The supplied DisplayObject is not a container.",
            DisplayError::NoTimeline => "The supplied DisplayObject has no timeline.",
        }
    }
}

impl fmt::Display for DisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let id = self.error_id();
        if id == 0 {
            write!(f, "{}", self.message())
        } else {
            write!(f, "Error #{}: {}", id, self.message())
        }
    }
}

impl std::error::Error for DisplayError {}

// ---------------------------------------------------------------------------
// Timeline (Sprite / MovieClip)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    /// 1-based first frame of the scene.
    pub frame_start: u32,
    /// 1-based last frame of the scene (inclusive).
    pub frame_end: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameLabel {
    pub name: String,
    /// 1-based frame number.
    pub frame: u32,
}

/// Bookkeeping events recorded on a timeline.
#[derive(Clone, Debug, PartialEq)]
pub enum TimelineEvent {
    Added,
    Removed,
    EnterFrame { frame: u32 },
    GotoAndStop { frame: u32 },
    GotoAndPlay { frame: u32 },
    FrameScript { frame: u32 },
}

/// A frame reference for `gotoAndStop`/`gotoAndPlay`.
#[derive(Clone, Copy, Debug)]
pub enum FrameRef<'a> {
    /// 1-based frame number (clamped into 1..=totalFrames).
    Frame(u32),
    Label(&'a str),
    Scene(&'a str),
}

#[derive(Clone, Debug)]
pub struct Timeline {
    pub total_frames: u32,
    /// 1-based current frame; 0 means before the first frame.
    pub current_frame: u32,
    pub playing: bool,
    pub scenes: Vec<Scene>,
    pub labels: Vec<FrameLabel>,
    /// `(frame, script_id)` frame-script bookkeeping.
    pub frame_scripts: Vec<(u32, u32)>,
    pub events: Vec<TimelineEvent>,
}

impl Timeline {
    pub fn new(total_frames: u32) -> Timeline {
        Timeline {
            total_frames: total_frames.max(1),
            current_frame: 1,
            playing: false,
            scenes: Vec::new(),
            labels: Vec::new(),
            frame_scripts: Vec::new(),
            events: Vec::new(),
        }
    }

    /// `currentLabel`: the label on the current frame, or the latest
    /// label at or before it; `None` when there is none.
    pub fn current_label(&self) -> Option<String> {
        let mut best: Option<&FrameLabel> = None;
        for label in &self.labels {
            if label.frame <= self.current_frame {
                if best.map(|b| label.frame >= b.frame).unwrap_or(true) {
                    best = Some(label);
                }
            }
        }
        best.map(|label| label.name.clone())
    }

    /// `currentLabels`: all frame labels ordered by frame.
    pub fn current_labels(&self) -> Vec<FrameLabel> {
        let mut labels = self.labels.clone();
        labels.sort_by_key(|label| label.frame);
        labels
    }

    pub fn current_scene(&self) -> Option<&Scene> {
        self.scenes
            .iter()
            .find(|scene| {
                scene.frame_start <= self.current_frame && self.current_frame <= scene.frame_end
            })
    }

    /// Resolve a frame reference. Unknown labels/scenes yield `None`
    /// (Flash leaves the playhead where it is); frame numbers are
    /// clamped into 1..=totalFrames.
    pub fn resolve_frame(&self, frame: &FrameRef) -> Option<u32> {
        match frame {
            FrameRef::Frame(number) => Some((*number).clamp(1, self.total_frames)),
            FrameRef::Label(name) => self
                .labels
                .iter()
                .find(|label| label.name == *name)
                .map(|label| label.frame),
            FrameRef::Scene(name) => self
                .scenes
                .iter()
                .find(|scene| scene.name == *name)
                .map(|scene| scene.frame_start),
        }
    }

    /// `gotoAndStop`: returns false when the reference is unknown.
    pub fn goto_and_stop(&mut self, frame: &FrameRef) -> bool {
        let Some(target) = self.resolve_frame(frame) else {
            return false;
        };
        self.current_frame = target;
        self.playing = false;
        self.events
            .push(TimelineEvent::GotoAndStop { frame: target });
        true
    }

    /// `gotoAndPlay`.
    pub fn goto_and_play(&mut self, frame: &FrameRef) -> bool {
        let Some(target) = self.resolve_frame(frame) else {
            return false;
        };
        self.current_frame = target;
        self.playing = true;
        self.events
            .push(TimelineEvent::GotoAndPlay { frame: target });
        true
    }

    pub fn add_frame_script(&mut self, frame: u32, script_id: u32) {
        self.frame_scripts.push((frame, script_id));
    }

    pub fn has_frame_script(&self, frame: u32) -> bool {
        self.frame_scripts.iter().any(|(f, _)| *f == frame)
    }

    /// Advance one frame of timeline bookkeeping: records
    /// `EnterFrame` for the current frame; when playing, advances
    /// (wrapping to frame 1 after the last frame) and records
    /// `FrameScript` when a script is registered on the new frame.
    pub fn tick(&mut self) {
        self.events
            .push(TimelineEvent::EnterFrame {
                frame: self.current_frame,
            });
        if self.playing {
            let next = if self.current_frame >= self.total_frames {
                1
            } else {
                self.current_frame + 1
            };
            self.current_frame = next;
            if self.has_frame_script(next) {
                self.events.push(TimelineEvent::FrameScript { frame: next });
            }
        }
    }

    pub fn take_events(&mut self) -> Vec<TimelineEvent> {
        std::mem::take(&mut self.events)
    }
}

// ---------------------------------------------------------------------------
// DisplayObject
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayObjectKind {
    Shape,
    Sprite,
    MovieClip,
    Container,
    Stage,
}

impl DisplayObjectKind {
    pub fn is_container(self) -> bool {
        matches!(
            self,
            DisplayObjectKind::Container
                | DisplayObjectKind::Sprite
                | DisplayObjectKind::MovieClip
                | DisplayObjectKind::Stage
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageQuality {
    Low,
    Medium,
    High,
    Best,
}

impl StageQuality {
    pub fn as_str(self) -> &'static str {
        match self {
            StageQuality::Low => "LOW",
            StageQuality::Medium => "MEDIUM",
            StageQuality::High => "HIGH",
            StageQuality::Best => "BEST",
        }
    }
}

impl Default for StageQuality {
    fn default() -> Self {
        StageQuality::High
    }
}

pub type DisplayObjectRef = Rc<RefCell<DisplayObject>>;

/// A display object node. Containers (Container/Sprite/MovieClip/
/// Stage) hold `children` in back-to-front order (index 0 = bottom).
pub struct DisplayObject {
    pub kind: DisplayObjectKind,
    pub name: String,
    pub visible: bool,
    pub alpha: f64,
    x: f64,
    y: f64,
    scale_x: f64,
    scale_y: f64,
    /// Degrees, normalized into [0, 360).
    rotation_deg: f64,
    /// Local-space bounding box (simple bounding shape).
    pub bounds: Bounds,
    parent: Option<Weak<RefCell<DisplayObject>>>,
    children: Vec<DisplayObjectRef>,
    /// Timeline for Sprite/MovieClip; `None` otherwise.
    pub timeline: Option<Timeline>,
    // Stage properties (meaningful when kind == Stage).
    pub stage_width: f64,
    pub stage_height: f64,
    pub quality: StageQuality,
    pub frame_rate: f64,
    pub focus: Option<DisplayObjectRef>,
}

impl DisplayObject {
    pub fn new(kind: DisplayObjectKind) -> DisplayObjectRef {
        let timeline = match kind {
            DisplayObjectKind::Sprite | DisplayObjectKind::MovieClip => {
                Some(Timeline::new(1))
            }
            _ => None,
        };
        Rc::new(RefCell::new(DisplayObject {
            kind,
            name: String::new(),
            visible: true,
            alpha: 1.0,
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
            bounds: Bounds::default(),
            parent: None,
            children: Vec::new(),
            timeline,
            stage_width: 0.0,
            stage_height: 0.0,
            quality: StageQuality::default(),
            frame_rate: 24.0,
            focus: None,
        }))
    }

    pub fn shape() -> DisplayObjectRef {
        DisplayObject::new(DisplayObjectKind::Shape)
    }

    pub fn container() -> DisplayObjectRef {
        DisplayObject::new(DisplayObjectKind::Container)
    }

    pub fn sprite(total_frames: u32) -> DisplayObjectRef {
        let obj = DisplayObject::new(DisplayObjectKind::Sprite);
        obj.borrow_mut().timeline = Some(Timeline::new(total_frames));
        obj
    }

    pub fn movie_clip(total_frames: u32) -> DisplayObjectRef {
        let obj = DisplayObject::new(DisplayObjectKind::MovieClip);
        obj.borrow_mut().timeline = Some(Timeline::new(total_frames));
        obj
    }

    pub fn stage(width: f64, height: f64) -> DisplayObjectRef {
        let obj = DisplayObject::new(DisplayObjectKind::Stage);
        {
            let mut borrowed = obj.borrow_mut();
            borrowed.stage_width = width;
            borrowed.stage_height = height;
        }
        obj
    }

    pub fn with_bounds(mut self, bounds: Bounds) -> DisplayObject {
        self.bounds = bounds;
        self
    }

    // -- transform accessors -------------------------------------------------

    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn set_x(&mut self, value: f64) {
        self.x = value;
    }

    pub fn y(&self) -> f64 {
        self.y
    }

    pub fn set_y(&mut self, value: f64) {
        self.y = value;
    }

    /// `scaleX`, quantized to 16.16 fixed point on write (Flash
    /// fixed-point scale semantics).
    pub fn scale_x(&self) -> f64 {
        self.scale_x
    }

    pub fn set_scale_x(&mut self, value: f64) {
        self.scale_x = Fixed16::from_f64(value).to_f64();
    }

    pub fn scale_y(&self) -> f64 {
        self.scale_y
    }

    pub fn set_scale_y(&mut self, value: f64) {
        self.scale_y = Fixed16::from_f64(value).to_f64();
    }

    /// `rotation` in degrees, normalized into [0, 360).
    pub fn rotation(&self) -> f64 {
        self.rotation_deg
    }

    /// Flash's signed rotation form in [-180, 180].
    pub fn rotation_signed(&self) -> f64 {
        let r = self.rotation_deg;
        if r > 180.0 {
            r - 360.0
        } else {
            r
        }
    }

    pub fn set_rotation(&mut self, degrees: f64) {
        self.rotation_deg = normalize_rotation(degrees);
    }

    /// `alpha`, clamped into [0, 1] (NaN becomes 1).
    pub fn set_alpha(&mut self, value: f64) {
        self.alpha = if value.is_nan() {
            1.0
        } else {
            value.clamp(0.0, 1.0)
        };
    }

    /// The local transform matrix `T(x,y) x R(rotation) x S(scaleX,
    /// scaleY)` — scale in local space, then rotation, then
    /// translation, matching Flash display-object composition.
    pub fn local_matrix(&self) -> Matrix {
        let mut m = Matrix::scale(self.scale_x, self.scale_y);
        m.concat(&Matrix::rotate(self.rotation_deg.to_radians()));
        m.concat(&Matrix::translate(self.x, self.y));
        m
    }

    /// `transform.matrix` setter: decompose into x/y/scale/rotation
    /// (exact for rotation+scale matrices; scales are quantized to
    /// fixed point).
    pub fn set_matrix(&mut self, m: Matrix) {
        let (sx, sy, rotation, tx, ty) = m.decompose();
        self.x = tx;
        self.y = ty;
        self.scale_x = Fixed16::from_f64(sx).to_f64();
        self.scale_y = Fixed16::from_f64(sy).to_f64();
        self.rotation_deg = rotation;
    }

    // -- bounds / size --------------------------------------------------------

    /// `width`: local bounds width scaled by |scaleX|.
    pub fn width(&self) -> f64 {
        self.bounds.width * self.scale_x.abs()
    }

    pub fn height(&self) -> f64 {
        self.bounds.height * self.scale_y.abs()
    }

    pub fn set_width(&mut self, value: f64) {
        if self.bounds.width != 0.0 {
            self.set_scale_x(value / self.bounds.width);
        }
    }

    pub fn set_height(&mut self, value: f64) {
        if self.bounds.height != 0.0 {
            self.set_scale_y(value / self.bounds.height);
        }
    }

    // -- timeline wrappers -----------------------------------------------------

    pub fn current_frame(&self) -> u32 {
        self.timeline.as_ref().map(|t| t.current_frame).unwrap_or(0)
    }

    pub fn total_frames(&self) -> u32 {
        self.timeline.as_ref().map(|t| t.total_frames).unwrap_or(0)
    }

    pub fn current_label(&self) -> Option<String> {
        self.timeline.as_ref().and_then(|t| t.current_label())
    }

    pub fn current_labels(&self) -> Vec<FrameLabel> {
        self.timeline
            .as_ref()
            .map(|t| t.current_labels())
            .unwrap_or_default()
    }

    pub fn current_scene(&self) -> Option<Scene> {
        self.timeline.as_ref().and_then(|t| t.current_scene().cloned())
    }

    pub fn scenes(&self) -> Vec<Scene> {
        self.timeline
            .as_ref()
            .map(|t| t.scenes.clone())
            .unwrap_or_default()
    }

    /// Returns false when the frame reference is unknown or the
    /// object has no timeline.
    pub fn goto_and_stop(&mut self, frame: FrameRef) -> Result<bool, DisplayError> {
        let timeline = self.timeline.as_mut().ok_or(DisplayError::NoTimeline)?;
        Ok(timeline.goto_and_stop(&frame))
    }

    pub fn goto_and_play(&mut self, frame: FrameRef) -> Result<bool, DisplayError> {
        let timeline = self.timeline.as_mut().ok_or(DisplayError::NoTimeline)?;
        Ok(timeline.goto_and_play(&frame))
    }

    pub fn add_frame_script(&mut self, frame: u32, script_id: u32) -> Result<(), DisplayError> {
        let timeline = self.timeline.as_mut().ok_or(DisplayError::NoTimeline)?;
        timeline.add_frame_script(frame, script_id);
        Ok(())
    }

    pub fn tick(&mut self) -> Result<(), DisplayError> {
        let timeline = self.timeline.as_mut().ok_or(DisplayError::NoTimeline)?;
        timeline.tick();
        Ok(())
    }

    pub fn take_events(&mut self) -> Vec<TimelineEvent> {
        self.timeline
            .as_mut()
            .map(|t| t.take_events())
            .unwrap_or_default()
    }

    /// `Stage.focus` setter.
    pub fn set_focus(&mut self, focus: Option<DisplayObjectRef>) {
        self.focus = focus;
    }
}

// ---------------------------------------------------------------------------
// Display-list graph operations (free functions: they need the Rc)
// ---------------------------------------------------------------------------

pub fn ptr_eq(a: &DisplayObjectRef, b: &DisplayObjectRef) -> bool {
    Rc::ptr_eq(a, b)
}

pub fn parent_of(obj: &DisplayObjectRef) -> Option<DisplayObjectRef> {
    obj.borrow()
        .parent
        .as_ref()
        .and_then(|weak| weak.upgrade())
}

/// The topmost ancestor (the SWF root), or the object itself.
pub fn root_of(obj: &DisplayObjectRef) -> DisplayObjectRef {
    let mut current = obj.clone();
    while let Some(parent) = parent_of(&current) {
        current = parent;
    }
    current
}

/// The nearest ancestor (including the object itself) of kind
/// `Stage`.
pub fn stage_of(obj: &DisplayObjectRef) -> Option<DisplayObjectRef> {
    let mut current = Some(obj.clone());
    while let Some(node) = current {
        if node.borrow().kind == DisplayObjectKind::Stage {
            return Some(node);
        }
        current = parent_of(&node);
    }
    None
}

/// The object's matrix in stage (global) space: the product of all
/// ancestor local matrices, outermost first.
pub fn global_matrix(obj: &DisplayObjectRef) -> Matrix {
    let mut chain: Vec<Matrix> = Vec::new();
    let mut current = Some(obj.clone());
    while let Some(node) = current {
        chain.push(node.borrow().local_matrix());
        current = parent_of(&node);
    }
    let mut m = Matrix::IDENTITY;
    for local in chain.iter().rev() {
        let mut r = *local;
        r.concat(&m);
        m = r;
    }
    m
}

pub fn local_to_global(obj: &DisplayObjectRef, p: Point) -> Point {
    global_matrix(obj).transform_point(p)
}

pub fn global_to_local(obj: &DisplayObjectRef, p: Point) -> Point {
    let g = global_matrix(obj);
    match g.inverted() {
        Some(inv) => inv.transform_point(p),
        None => p,
    }
}

/// `getBounds()` in global (stage) space.
pub fn get_bounds(obj: &DisplayObjectRef) -> Bounds {
    get_bounds_in_space(obj, None)
}

/// `getBounds(space)`: bounds in the coordinate space of `space`
/// (`None` = global space). `getRect()` is identical for the simple
/// bounding shapes modelled here.
pub fn get_bounds_in_space(obj: &DisplayObjectRef, space: Option<&DisplayObjectRef>) -> Bounds {
    let local = obj.borrow().bounds;
    let to_space = match space {
        Some(space) => {
            let space_global = global_matrix(space);
            let obj_global = global_matrix(obj);
            let mut m = obj_global;
            m.concat(&space_global.inverted().unwrap_or(Matrix::IDENTITY));
            m
        }
        None => global_matrix(obj),
    };
    local.transformed_hull(&to_space)
}

pub fn get_rect(obj: &DisplayObjectRef) -> Bounds {
    get_bounds(obj)
}

/// `hitTestPoint(x, y, shapeFlag)` over the local bounding box.
/// `shapeFlag` is accepted but does not change the simple-shape
/// result.
pub fn hit_test_point(obj: &DisplayObjectRef, x: f64, y: f64, _shape_flag: bool) -> bool {
    let local = global_to_local(obj, Point::new(x, y));
    obj.borrow().bounds.contains_point(local)
}

/// `hitTestObject`: overlap of the two global bounding boxes.
pub fn hit_test_object(a: &DisplayObjectRef, b: &DisplayObjectRef) -> bool {
    get_bounds(a).intersects(&get_bounds(b))
}

// -- container operations -----------------------------------------------------

fn require_container(obj: &DisplayObjectRef) -> Result<(), DisplayError> {
    if obj.borrow().kind.is_container() {
        Ok(())
    } else {
        Err(DisplayError::NotAContainer)
    }
}

/// Reject adding the parent itself or one of its ancestors as a
/// child (Flash #2024).
fn validate_add(parent: &DisplayObjectRef, child: &DisplayObjectRef) -> Result<(), DisplayError> {
    if Rc::ptr_eq(parent, child) {
        return Err(DisplayError::SelfChild);
    }
    let mut current = parent_of(parent);
    while let Some(node) = current {
        if Rc::ptr_eq(&node, child) {
            return Err(DisplayError::SelfChild);
        }
        current = parent_of(&node);
    }
    Ok(())
}

fn detach_from_parent(child: &DisplayObjectRef) {
    if let Some(parent) = parent_of(child) {
        parent
            .borrow_mut()
            .children
            .retain(|c| !Rc::ptr_eq(c, child));
    }
    child.borrow_mut().parent = None;
}

fn record_event(obj: &DisplayObjectRef, event: TimelineEvent) {
    if let Some(timeline) = &mut obj.borrow_mut().timeline {
        timeline.events.push(event);
    }
}

pub fn num_children(parent: &DisplayObjectRef) -> usize {
    parent.borrow().children.len()
}

/// Children in back-to-front order (index 0 = bottom).
pub fn children(parent: &DisplayObjectRef) -> Vec<DisplayObjectRef> {
    parent.borrow().children.clone()
}

/// `addChild`: appends at the top of the child list, reparing the
/// child from any previous parent.
pub fn add_child(parent: &DisplayObjectRef, child: &DisplayObjectRef) -> Result<(), DisplayError> {
    require_container(parent)?;
    validate_add(parent, child)?;
    detach_from_parent(child);
    child.borrow_mut().parent = Some(Rc::downgrade(parent));
    parent.borrow_mut().children.push(child.clone());
    record_event(child, TimelineEvent::Added);
    Ok(())
}

/// `addChildAt`: inserts at `index`; an index past the end is a
/// #2006 RangeError.
pub fn add_child_at(
    parent: &DisplayObjectRef,
    child: &DisplayObjectRef,
    index: usize,
) -> Result<(), DisplayError> {
    require_container(parent)?;
    if index > num_children(parent) {
        return Err(DisplayError::IndexOutOfBounds);
    }
    validate_add(parent, child)?;
    detach_from_parent(child);
    let index = index.min(num_children(parent));
    child.borrow_mut().parent = Some(Rc::downgrade(parent));
    parent
        .borrow_mut()
        .children
        .insert(index, child.clone());
    record_event(child, TimelineEvent::Added);
    Ok(())
}

/// `removeChild`: the child must be a direct child (#2025
/// otherwise). Returns the removed node.
pub fn remove_child(
    parent: &DisplayObjectRef,
    child: &DisplayObjectRef,
) -> Result<DisplayObjectRef, DisplayError> {
    require_container(parent)?;
    let index = parent
        .borrow()
        .children
        .iter()
        .position(|c| Rc::ptr_eq(c, child))
        .ok_or(DisplayError::NotAChild)?;
    let removed = parent.borrow_mut().children.remove(index);
    removed.borrow_mut().parent = None;
    record_event(&removed, TimelineEvent::Removed);
    Ok(removed)
}

/// `removeChildAt`: #2006 when the index is out of bounds.
pub fn remove_child_at(
    parent: &DisplayObjectRef,
    index: usize,
) -> Result<DisplayObjectRef, DisplayError> {
    require_container(parent)?;
    if index >= num_children(parent) {
        return Err(DisplayError::IndexOutOfBounds);
    }
    let removed = parent.borrow_mut().children.remove(index);
    removed.borrow_mut().parent = None;
    record_event(&removed, TimelineEvent::Removed);
    Ok(removed)
}

/// `removeChildren(beginIndex, endIndex)`: inclusive range, #2006
/// when out of bounds.
pub fn remove_children_range(
    parent: &DisplayObjectRef,
    from: i64,
    to: i64,
) -> Result<(), DisplayError> {
    require_container(parent)?;
    let len = num_children(parent) as i64;
    if from < 0 || from >= len || to < from || to >= len {
        return Err(DisplayError::IndexOutOfBounds);
    }
    for index in (from..=to).rev() {
        let removed = parent.borrow_mut().children.remove(index as usize);
        removed.borrow_mut().parent = None;
        record_event(&removed, TimelineEvent::Removed);
    }
    Ok(())
}

pub fn remove_all_children(parent: &DisplayObjectRef) -> Result<(), DisplayError> {
    require_container(parent)?;
    let len = num_children(parent);
    if len == 0 {
        return Ok(());
    }
    remove_children_range(parent, 0, len as i64 - 1)
}

/// `setChildIndex`: move a child to `index` (#2025 when the child
/// is not a child, #2006 when the index is out of bounds).
pub fn set_child_index(
    parent: &DisplayObjectRef,
    child: &DisplayObjectRef,
    index: usize,
) -> Result<(), DisplayError> {
    require_container(parent)?;
    let from = parent
        .borrow()
        .children
        .iter()
        .position(|c| Rc::ptr_eq(c, child))
        .ok_or(DisplayError::NotAChild)?;
    if index >= num_children(parent) {
        return Err(DisplayError::IndexOutOfBounds);
    }
    let moved = parent.borrow_mut().children.remove(from);
    parent.borrow_mut().children.insert(index, moved);
    Ok(())
}

pub fn get_child_at(
    parent: &DisplayObjectRef,
    index: usize,
) -> Result<DisplayObjectRef, DisplayError> {
    require_container(parent)?;
    parent
        .borrow()
        .children
        .get(index)
        .cloned()
        .ok_or(DisplayError::IndexOutOfBounds)
}

pub fn get_child_by_name(
    parent: &DisplayObjectRef,
    name: &str,
) -> Option<DisplayObjectRef> {
    parent
        .borrow()
        .children
        .iter()
        .find(|c| c.borrow().name == name)
        .cloned()
}

/// `getChildIndex`: #2025 when the child is not a direct child.
pub fn get_child_index(
    parent: &DisplayObjectRef,
    child: &DisplayObjectRef,
) -> Result<usize, DisplayError> {
    require_container(parent)?;
    parent
        .borrow()
        .children
        .iter()
        .position(|c| Rc::ptr_eq(c, child))
        .ok_or(DisplayError::NotAChild)
}

/// `contains`: true when `child` is a transitive descendant of
/// `parent`.
pub fn contains(parent: &DisplayObjectRef, child: &DisplayObjectRef) -> bool {
    fn walk(node: &DisplayObjectRef, target: &DisplayObjectRef) -> bool {
        node.borrow()
            .children
            .iter()
            .any(|c| Rc::ptr_eq(c, target) || walk(c, target))
    }
    walk(parent, child)
}

/// `swapChildren`: swap the z-order positions of two children
/// (#2025 when either is not a child).
pub fn swap_children(
    parent: &DisplayObjectRef,
    child1: &DisplayObjectRef,
    child2: &DisplayObjectRef,
) -> Result<(), DisplayError> {
    require_container(parent)?;
    let index1 = parent
        .borrow()
        .children
        .iter()
        .position(|c| Rc::ptr_eq(c, child1))
        .ok_or(DisplayError::NotAChild)?;
    let index2 = parent
        .borrow()
        .children
        .iter()
        .position(|c| Rc::ptr_eq(c, child2))
        .ok_or(DisplayError::NotAChild)?;
    parent.borrow_mut().children.swap(index1, index2);
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn assert_point(p: Point, x: f64, y: f64) {
        assert!(
            approx(p.x, x) && approx(p.y, y),
            "expected ({x}, {y}), got ({}, {})",
            p.x,
            p.y
        );
    }

    fn assert_matrix_approx(m: &Matrix, expected: &Matrix) {
        let pairs = [
            (m.a, expected.a),
            (m.b, expected.b),
            (m.c, expected.c),
            (m.d, expected.d),
            (m.tx, expected.tx),
            (m.ty, expected.ty),
        ];
        for (got, want) in pairs {
            assert!(approx(got, want), "expected {expected:?}, got {m:?}");
        }
    }

    fn shaped(bounds: Bounds) -> DisplayObjectRef {
        let obj = DisplayObject::shape();
        obj.borrow_mut().bounds = bounds;
        obj
    }

    // -- Fixed16 ---------------------------------------------------------------

    #[test]
    fn fixed16_quantization() {
        assert_eq!(Fixed16::from_f64(1.0).to_f64(), 1.0);
        assert_eq!(Fixed16::from_f64(-2.5).to_f64(), -2.5);
        assert_eq!(Fixed16::from_f64(0.1).to_f64(), 6554.0 / 65536.0);
        assert_eq!(Fixed16::from_f64(f64::NAN).to_f64(), 0.0);
        assert_eq!(Fixed16::from_f64(f64::INFINITY).to_f64(), 0.0);
    }

    // -- Matrix -----------------------------------------------------------------

    #[test]
    fn matrix_identity_transform() {
        assert_point(Matrix::IDENTITY.transform_point(Point::new(3.0, 4.0)), 3.0, 4.0);
        assert_point(
            Matrix::IDENTITY.delta_transform_point(Point::new(3.0, 4.0)),
            3.0,
            4.0,
        );
    }

    #[test]
    fn matrix_translate_scale_and_delta() {
        let t = Matrix::translate(10.0, 20.0);
        assert_point(t.transform_point(Point::new(1.0, 2.0)), 11.0, 22.0);
        // deltaTransformPoint ignores the translation.
        assert_point(t.delta_transform_point(Point::new(1.0, 2.0)), 1.0, 2.0);
        let s = Matrix::scale(2.0, 3.0);
        assert_point(s.transform_point(Point::new(1.0, 2.0)), 2.0, 6.0);
    }

    #[test]
    fn matrix_concat_premultiplies() {
        // Flash Matrix.concat(m): this = m x this.
        let mut m = Matrix::translate(10.0, 0.0);
        m.concat(&Matrix::scale(2.0, 2.0));
        assert_point(m.transform_point(Point::new(1.0, 0.0)), 22.0, 0.0);
        // multiplied(): self x m (argument applied in local space).
        let t = Matrix::translate(10.0, 0.0);
        let product = t.multiplied(&Matrix::scale(2.0, 2.0));
        assert_point(product.transform_point(Point::new(1.0, 0.0)), 12.0, 0.0);
    }

    #[test]
    fn matrix_rotate_90() {
        let r = Matrix::rotate(std::f64::consts::FRAC_PI_2);
        assert_point(r.transform_point(Point::new(1.0, 0.0)), 0.0, 1.0);
        assert_point(r.transform_point(Point::new(0.0, 1.0)), -1.0, 0.0);
    }

    #[test]
    fn matrix_invert_roundtrip() {
        let m = Matrix::create_box(2.0, 3.0, 30.0, 10.0, 20.0);
        let inv = m.inverted().expect("invertible");
        let product = m.multiplied(&inv);
        assert_matrix_approx(&product, &Matrix::IDENTITY);
    }

    #[test]
    fn matrix_invert_singular() {
        let singular = Matrix::scale(0.0, 1.0);
        assert!(singular.inverted().is_none());
        // AS invert() mirrors division by zero: inf/NaN entries.
        let mut m = singular;
        m.invert();
        assert!(m.a.is_infinite() || m.a.is_nan());
    }

    #[test]
    fn matrix_create_box_and_gradient_box() {
        let m = Matrix::create_box(2.0, 3.0, 0.0, 10.0, 20.0);
        assert_matrix_approx(
            &m,
            &Matrix::new(2.0, 0.0, 0.0, 3.0, 10.0, 20.0),
        );
        // createBox with 90 degree rotation: T x S x R.
        let m = Matrix::create_box(2.0, 2.0, 90.0, 0.0, 0.0);
        assert_point(m.transform_point(Point::new(1.0, 0.0)), 0.0, 2.0);
        // createGradientBox: scale = size / 1638.4, centered.
        let g = Matrix::create_gradient_box(1638.4, 1638.4, 0.0, 0.0, 0.0);
        assert_matrix_approx(
            &g,
            &Matrix::new(1.0, 0.0, 0.0, 1.0, 819.2, 819.2),
        );
    }

    #[test]
    fn matrix_quantize_fixed16() {
        let mut m = Matrix::new(0.1, 0.0, 0.0, 1.0, 5.0, 0.0);
        m.quantize_fixed16();
        assert_eq!(m.a, 6554.0 / 65536.0);
        assert_eq!(m.tx, 5.0); // translation is not quantized
    }

    #[test]
    fn matrix_decompose_roundtrip() {
        let mut m = Matrix::scale(2.0, 3.0);
        m.concat(&Matrix::rotate(30f64.to_radians()));
        m.concat(&Matrix::translate(5.0, 7.0));
        let (sx, sy, rotation, tx, ty) = m.decompose();
        assert!(approx(sx, 2.0));
        assert!(approx(sy, 3.0));
        assert!(approx(rotation, 30.0));
        assert!(approx(tx, 5.0));
        assert!(approx(ty, 7.0));
    }

    // -- rotation normalization ---------------------------------------------------

    #[test]
    fn rotation_normalization() {
        assert_eq!(normalize_rotation(370.0), 10.0);
        assert_eq!(normalize_rotation(-90.0), 270.0);
        assert_eq!(normalize_rotation(360.0), 0.0);
        assert_eq!(normalize_rotation(-360.0), 0.0);
        assert_eq!(normalize_rotation(f64::NAN), 0.0);
    }

    // -- DisplayObject transform ---------------------------------------------------

    #[test]
    fn displayobject_local_matrix_composition() {
        let obj = DisplayObject::shape();
        {
            let mut o = obj.borrow_mut();
            o.set_x(5.0);
            o.set_y(7.0);
            o.set_scale_x(2.0);
            o.set_scale_y(3.0);
            o.set_rotation(90.0);
        }
        // T x R x S: (1,0) -> S (2,0) -> R (0,2) -> T (5,9).
        assert_point(obj.borrow().local_matrix().transform_point(Point::new(1.0, 0.0)), 5.0, 9.0);
        assert_eq!(obj.borrow().rotation(), 90.0);
    }

    #[test]
    fn displayobject_scale_fixed_point() {
        let obj = DisplayObject::shape();
        obj.borrow_mut().set_scale_x(0.1);
        assert_eq!(obj.borrow().scale_x(), 6554.0 / 65536.0);
        obj.borrow_mut().set_scale_y(2.0);
        assert_eq!(obj.borrow().scale_y(), 2.0);
    }

    #[test]
    fn displayobject_rotation_normalized_on_set() {
        let obj = DisplayObject::shape();
        obj.borrow_mut().set_rotation(370.0);
        assert_eq!(obj.borrow().rotation(), 10.0);
        obj.borrow_mut().set_rotation(-90.0);
        assert_eq!(obj.borrow().rotation(), 270.0);
        assert_eq!(obj.borrow().rotation_signed(), -90.0);
    }

    #[test]
    fn displayobject_alpha_clamped() {
        let obj = DisplayObject::shape();
        obj.borrow_mut().set_alpha(1.5);
        assert_eq!(obj.borrow().alpha, 1.0);
        obj.borrow_mut().set_alpha(-0.5);
        assert_eq!(obj.borrow().alpha, 0.0);
        obj.borrow_mut().set_alpha(0.5);
        assert_eq!(obj.borrow().alpha, 0.5);
    }

    #[test]
    fn displayobject_set_matrix_roundtrip() {
        let obj = DisplayObject::shape();
        let mut m = Matrix::scale(2.0, 3.0);
        m.concat(&Matrix::rotate(30f64.to_radians()));
        m.concat(&Matrix::translate(5.0, 7.0));
        obj.borrow_mut().set_matrix(m);
        {
            let o = obj.borrow();
            assert!(approx(o.x(), 5.0));
            assert!(approx(o.y(), 7.0));
            assert!(approx(o.scale_x(), 2.0));
            assert!(approx(o.scale_y(), 3.0));
            assert!(approx(o.rotation(), 30.0));
            assert_matrix_approx(&o.local_matrix(), &m);
        }
    }

    #[test]
    fn displayobject_width_height() {
        let obj = shaped(Bounds::new(0.0, 0.0, 10.0, 20.0));
        obj.borrow_mut().set_scale_x(2.0);
        obj.borrow_mut().set_scale_y(3.0);
        assert_eq!(obj.borrow().width(), 20.0);
        assert_eq!(obj.borrow().height(), 60.0);
        obj.borrow_mut().set_width(40.0);
        assert_eq!(obj.borrow().width(), 40.0);
    }

    // -- links and global transforms ------------------------------------------------

    #[test]
    fn parent_root_stage_links() {
        let stage = DisplayObject::stage(800.0, 600.0);
        let container = DisplayObject::container();
        let child = DisplayObject::shape();
        add_child(&stage, &container).unwrap();
        add_child(&container, &child).unwrap();
        assert!(ptr_eq(&parent_of(&child).unwrap(), &container));
        assert!(ptr_eq(&root_of(&child), &stage));
        assert!(ptr_eq(&stage_of(&child).unwrap(), &stage));
        assert!(ptr_eq(&stage_of(&stage).unwrap(), &stage));
        assert!(parent_of(&stage).is_none());
    }

    #[test]
    fn local_to_global_chain() {
        let container = DisplayObject::container();
        container.borrow_mut().set_x(100.0);
        let child = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        child.borrow_mut().set_x(50.0);
        add_child(&container, &child).unwrap();
        assert_point(local_to_global(&child, Point::new(0.0, 0.0)), 150.0, 0.0);
        assert_point(global_to_local(&child, Point::new(150.0, 0.0)), 0.0, 0.0);
    }

    #[test]
    fn global_matrix_with_rotation() {
        let container = DisplayObject::container();
        container.borrow_mut().set_x(100.0);
        let child = DisplayObject::shape();
        child.borrow_mut().set_rotation(90.0);
        add_child(&container, &child).unwrap();
        // global = T(100,0) x R(90): (1,0) -> (0,1) -> (100,1).
        assert_point(local_to_global(&child, Point::new(1.0, 0.0)), 100.0, 1.0);
    }

    #[test]
    fn get_bounds_rotated_hull() {
        let obj = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        obj.borrow_mut().set_rotation(45.0);
        let bounds = get_bounds(&obj);
        let s = std::f64::consts::SQRT_2 / 2.0;
        assert!(approx(bounds.x, -10.0 * s));
        assert!(approx(bounds.y, 0.0));
        assert!(approx(bounds.width, 10.0 * std::f64::consts::SQRT_2));
        assert!(approx(bounds.height, 10.0 * std::f64::consts::SQRT_2));
    }

    #[test]
    fn get_bounds_in_given_space() {
        let parent = DisplayObject::container();
        parent.borrow_mut().set_x(100.0);
        let child = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        child.borrow_mut().set_x(50.0);
        add_child(&parent, &child).unwrap();
        let in_parent = get_bounds_in_space(&child, Some(&parent));
        assert!(approx(in_parent.x, 50.0));
        assert!(approx(in_parent.y, 0.0));
        assert!(approx(in_parent.width, 10.0));
        let global = get_bounds(&child);
        assert!(approx(global.x, 150.0));
        assert_eq!(get_rect(&child), global);
    }

    #[test]
    fn hit_test_point_and_object() {
        let obj = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        obj.borrow_mut().set_x(100.0);
        obj.borrow_mut().set_y(100.0);
        assert!(hit_test_point(&obj, 105.0, 105.0, true));
        assert!(!hit_test_point(&obj, 95.0, 105.0, true));
        // With a translated parent the point is mapped through the
        // full global matrix.
        let parent = DisplayObject::container();
        parent.borrow_mut().set_x(100.0);
        let child = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        child.borrow_mut().set_x(50.0);
        add_child(&parent, &child).unwrap();
        assert!(hit_test_point(&child, 155.0, 5.0, false));
        assert!(!hit_test_point(&child, 145.0, 5.0, false));
        // hitTestObject: AABB overlap.
        let a = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        let b = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        b.borrow_mut().set_x(5.0);
        b.borrow_mut().set_y(5.0);
        assert!(hit_test_object(&a, &b));
        let far = shaped(Bounds::new(0.0, 0.0, 10.0, 10.0));
        far.borrow_mut().set_x(20.0);
        assert!(!hit_test_object(&a, &far));
    }

    // -- container operations --------------------------------------------------------

    #[test]
    fn add_child_z_order() {
        let parent = DisplayObject::container();
        let c1 = DisplayObject::shape();
        let c2 = DisplayObject::shape();
        let c3 = DisplayObject::shape();
        add_child(&parent, &c1).unwrap();
        add_child(&parent, &c2).unwrap();
        add_child(&parent, &c3).unwrap();
        assert_eq!(num_children(&parent), 3);
        // Back-to-front: index 0 is the bottom.
        assert!(ptr_eq(&get_child_at(&parent, 0).unwrap(), &c1));
        assert!(ptr_eq(&get_child_at(&parent, 2).unwrap(), &c3));
    }

    #[test]
    fn add_child_reparents() {
        let p1 = DisplayObject::container();
        let p2 = DisplayObject::container();
        let c = DisplayObject::shape();
        add_child(&p1, &c).unwrap();
        add_child(&p2, &c).unwrap();
        assert_eq!(num_children(&p1), 0);
        assert_eq!(num_children(&p2), 1);
        assert!(ptr_eq(&parent_of(&c).unwrap(), &p2));
    }

    #[test]
    fn add_child_at_insert_and_bounds() {
        let parent = DisplayObject::container();
        let c1 = DisplayObject::shape();
        let c2 = DisplayObject::shape();
        let c3 = DisplayObject::shape();
        add_child(&parent, &c1).unwrap();
        add_child(&parent, &c2).unwrap();
        add_child_at(&parent, &c3, 1).unwrap();
        assert!(ptr_eq(&get_child_at(&parent, 1).unwrap(), &c3));
        let err = add_child_at(&parent, &DisplayObject::shape(), 99).unwrap_err();
        assert_eq!(err, DisplayError::IndexOutOfBounds);
        assert_eq!(err.error_id(), 2006);
        assert_eq!(err.message(), "The supplied index is out of bounds.");
    }

    #[test]
    fn add_self_and_ancestor_errors() {
        let parent = DisplayObject::container();
        let err = add_child(&parent, &parent).unwrap_err();
        assert_eq!(err, DisplayError::SelfChild);
        assert_eq!(err.error_id(), 2024);
        assert_eq!(err.to_string(), "Error #2024: An object cannot be added as a child of itself.");
        // Adding an ancestor creates a cycle: also #2024.
        let child = DisplayObject::container();
        add_child(&parent, &child).unwrap();
        let err = add_child(&child, &parent).unwrap_err();
        assert_eq!(err, DisplayError::SelfChild);
    }

    #[test]
    fn remove_child_errors_and_detach() {
        let parent = DisplayObject::container();
        let c = DisplayObject::shape();
        let outsider = DisplayObject::shape();
        add_child(&parent, &c).unwrap();
        let err = remove_child(&parent, &outsider).err().unwrap();
        assert_eq!(err, DisplayError::NotAChild);
        assert_eq!(err.error_id(), 2025);
        assert_eq!(
            err.message(),
            "The supplied DisplayObject must be a child of the caller."
        );
        let removed = remove_child(&parent, &c).unwrap();
        assert!(ptr_eq(&removed, &c));
        assert!(parent_of(&c).is_none());
        assert_eq!(num_children(&parent), 0);
        let err = remove_child_at(&parent, 9).err().unwrap();
        assert_eq!(err, DisplayError::IndexOutOfBounds);
    }

    #[test]
    fn set_child_index_moves_and_validates() {
        let parent = DisplayObject::container();
        let c1 = DisplayObject::shape();
        let c2 = DisplayObject::shape();
        let c3 = DisplayObject::shape();
        for c in [&c1, &c2, &c3] {
            add_child(&parent, c).unwrap();
        }
        set_child_index(&parent, &c1, 2).unwrap();
        assert!(ptr_eq(&get_child_at(&parent, 0).unwrap(), &c2));
        assert!(ptr_eq(&get_child_at(&parent, 2).unwrap(), &c1));
        assert_eq!(get_child_index(&parent, &c2).unwrap(), 0);
        let err = set_child_index(&parent, &c1, 5).unwrap_err();
        assert_eq!(err, DisplayError::IndexOutOfBounds);
        let err = set_child_index(&parent, &DisplayObject::shape(), 0).unwrap_err();
        assert_eq!(err, DisplayError::NotAChild);
        let err = get_child_index(&parent, &DisplayObject::shape()).err().unwrap();
        assert_eq!(err, DisplayError::NotAChild);
    }

    #[test]
    fn get_child_by_name_and_contains() {
        let parent = DisplayObject::container();
        let middle = DisplayObject::container();
        let a = DisplayObject::shape();
        a.borrow_mut().name = "a".to_string();
        let b = DisplayObject::shape();
        b.borrow_mut().name = "b".to_string();
        add_child(&parent, &middle).unwrap();
        add_child(&middle, &a).unwrap();
        add_child(&parent, &b).unwrap();
        assert!(ptr_eq(&get_child_by_name(&parent, "b").unwrap(), &b));
        assert!(get_child_by_name(&parent, "zzz").is_none());
        // contains is transitive.
        assert!(contains(&parent, &a));
        assert!(contains(&parent, &middle));
        assert!(!contains(&parent, &parent));
        assert!(!contains(&middle, &parent));
    }

    #[test]
    fn swap_children_and_remove_range() {
        let parent = DisplayObject::container();
        let c1 = DisplayObject::shape();
        let c2 = DisplayObject::shape();
        let c3 = DisplayObject::shape();
        let c4 = DisplayObject::shape();
        for c in [&c1, &c2, &c3, &c4] {
            add_child(&parent, c).unwrap();
        }
        swap_children(&parent, &c1, &c3).unwrap();
        assert!(ptr_eq(&get_child_at(&parent, 0).unwrap(), &c3));
        assert!(ptr_eq(&get_child_at(&parent, 2).unwrap(), &c1));
        let err = swap_children(&parent, &c1, &DisplayObject::shape()).unwrap_err();
        assert_eq!(err, DisplayError::NotAChild);
        remove_children_range(&parent, 1, 2).unwrap();
        assert_eq!(num_children(&parent), 2);
        let err = remove_children_range(&parent, 0, 9).unwrap_err();
        assert_eq!(err, DisplayError::IndexOutOfBounds);
        remove_all_children(&parent).unwrap();
        assert_eq!(num_children(&parent), 0);
    }

    #[test]
    fn not_a_container_error() {
        let shape = DisplayObject::shape();
        let err = add_child(&shape, &DisplayObject::shape()).unwrap_err();
        assert_eq!(err, DisplayError::NotAContainer);
        assert_eq!(err.error_id(), 0);
    }

    // -- timeline ---------------------------------------------------------------------

    #[test]
    fn timeline_goto_by_frame_clamps() {
        let mc = DisplayObject::movie_clip(10);
        assert!(mc.borrow_mut().goto_and_stop(FrameRef::Frame(5)).unwrap());
        assert_eq!(mc.borrow().current_frame(), 5);
        assert!(!mc.borrow().timeline.as_ref().unwrap().playing);
        // Out-of-range frame numbers clamp into 1..=totalFrames.
        mc.borrow_mut().goto_and_stop(FrameRef::Frame(99)).unwrap();
        assert_eq!(mc.borrow().current_frame(), 10);
        mc.borrow_mut().goto_and_stop(FrameRef::Frame(0)).unwrap();
        assert_eq!(mc.borrow().current_frame(), 1);
        let events = mc.borrow_mut().take_events();
        assert!(events.contains(&TimelineEvent::GotoAndStop { frame: 5 }));
    }

    #[test]
    fn timeline_goto_by_label_and_scene() {
        let mc = DisplayObject::movie_clip(10);
        {
            let mut o = mc.borrow_mut();
            let t = o.timeline.as_mut().unwrap();
            t.labels.push(FrameLabel { name: "intro".to_string(), frame: 1 });
            t.labels.push(FrameLabel { name: "loop".to_string(), frame: 5 });
            t.scenes.push(Scene { name: "Scene 1".to_string(), frame_start: 1, frame_end: 4 });
            t.scenes.push(Scene { name: "Scene 2".to_string(), frame_start: 5, frame_end: 10 });
        }
        assert!(mc.borrow_mut().goto_and_stop(FrameRef::Label("loop")).unwrap());
        assert_eq!(mc.borrow().current_frame(), 5);
        assert!(mc.borrow_mut().goto_and_play(FrameRef::Scene("Scene 2")).unwrap());
        assert_eq!(mc.borrow().current_frame(), 5);
        assert!(mc.borrow().timeline.as_ref().unwrap().playing);
        let events = mc.borrow_mut().take_events();
        assert!(events.contains(&TimelineEvent::GotoAndPlay { frame: 5 }));
        // Unknown label: no-op, playhead unchanged.
        assert!(!mc.borrow_mut().goto_and_stop(FrameRef::Label("missing")).unwrap());
        assert_eq!(mc.borrow().current_frame(), 5);
    }

    #[test]
    fn timeline_current_label_labels_scene() {
        let mc = DisplayObject::movie_clip(10);
        {
            let mut o = mc.borrow_mut();
            let t = o.timeline.as_mut().unwrap();
            t.labels.push(FrameLabel { name: "intro".to_string(), frame: 1 });
            t.labels.push(FrameLabel { name: "loop".to_string(), frame: 5 });
            t.scenes.push(Scene { name: "Scene 1".to_string(), frame_start: 1, frame_end: 4 });
            t.scenes.push(Scene { name: "Scene 2".to_string(), frame_start: 5, frame_end: 10 });
        }
        assert_eq!(mc.borrow().current_label().as_deref(), Some("intro"));
        mc.borrow_mut().goto_and_stop(FrameRef::Frame(3)).unwrap();
        assert_eq!(mc.borrow().current_label().as_deref(), Some("intro"));
        mc.borrow_mut().goto_and_stop(FrameRef::Frame(5)).unwrap();
        assert_eq!(mc.borrow().current_label().as_deref(), Some("loop"));
        assert_eq!(mc.borrow().current_labels().len(), 2);
        mc.borrow_mut().goto_and_stop(FrameRef::Frame(3)).unwrap();
        assert_eq!(mc.borrow().current_scene().unwrap().name, "Scene 1");
        mc.borrow_mut().goto_and_stop(FrameRef::Frame(7)).unwrap();
        assert_eq!(mc.borrow().current_scene().unwrap().name, "Scene 2");
        assert_eq!(mc.borrow().scenes().len(), 2);
        assert_eq!(mc.borrow().total_frames(), 10);
    }

    #[test]
    fn timeline_tick_enterframe_advance_wrap() {
        let mc = DisplayObject::movie_clip(3);
        mc.borrow_mut().goto_and_play(FrameRef::Frame(1)).unwrap();
        mc.borrow_mut().take_events();
        mc.borrow_mut().tick().unwrap();
        assert_eq!(mc.borrow().current_frame(), 2);
        assert_eq!(
            mc.borrow_mut().take_events(),
            vec![TimelineEvent::EnterFrame { frame: 1 }]
        );
        mc.borrow_mut().tick().unwrap();
        assert_eq!(mc.borrow().current_frame(), 3);
        assert_eq!(
            mc.borrow_mut().take_events(),
            vec![TimelineEvent::EnterFrame { frame: 2 }]
        );
        mc.borrow_mut().tick().unwrap();
        // Wraps to frame 1 after the last frame.
        assert_eq!(mc.borrow().current_frame(), 1);
        assert_eq!(
            mc.borrow_mut().take_events(),
            vec![TimelineEvent::EnterFrame { frame: 3 }]
        );
    }

    #[test]
    fn timeline_tick_frame_script_and_stopped() {
        let mc = DisplayObject::movie_clip(3);
        mc.borrow_mut().add_frame_script(2, 42).unwrap();
        assert!(mc.borrow().timeline.as_ref().unwrap().has_frame_script(2));
        mc.borrow_mut().goto_and_play(FrameRef::Frame(1)).unwrap();
        mc.borrow_mut().take_events();
        mc.borrow_mut().tick().unwrap();
        let events = mc.borrow_mut().take_events();
        assert!(events.contains(&TimelineEvent::EnterFrame { frame: 1 }));
        assert!(events.contains(&TimelineEvent::FrameScript { frame: 2 }));
        assert_eq!(mc.borrow().current_frame(), 2);
        // Stopped timelines record EnterFrame but do not advance.
        let mc2 = DisplayObject::movie_clip(3);
        mc2.borrow_mut().goto_and_stop(FrameRef::Frame(2)).unwrap();
        mc2.borrow_mut().take_events();
        mc2.borrow_mut().tick().unwrap();
        assert_eq!(mc2.borrow().current_frame(), 2);
        assert_eq!(
            mc2.borrow_mut().take_events(),
            vec![TimelineEvent::EnterFrame { frame: 2 }]
        );
    }

    #[test]
    fn timeline_added_removed_events() {
        let mc = DisplayObject::movie_clip(5);
        let container = DisplayObject::container();
        add_child(&container, &mc).unwrap();
        assert!(mc
            .borrow()
            .timeline
            .as_ref()
            .unwrap()
            .events
            .contains(&TimelineEvent::Added));
        remove_child(&container, &mc).unwrap();
        assert!(mc
            .borrow()
            .timeline
            .as_ref()
            .unwrap()
            .events
            .contains(&TimelineEvent::Removed));
    }

    #[test]
    fn no_timeline_errors() {
        let shape = DisplayObject::shape();
        let err = shape.borrow_mut().goto_and_stop(FrameRef::Frame(1)).unwrap_err();
        assert_eq!(err, DisplayError::NoTimeline);
        let err = shape.borrow_mut().tick().unwrap_err();
        assert_eq!(err, DisplayError::NoTimeline);
        assert_eq!(shape.borrow().current_frame(), 0);
        assert_eq!(shape.borrow().total_frames(), 0);
    }

    // -- stage --------------------------------------------------------------------------

    #[test]
    fn stage_properties() {
        let stage = DisplayObject::stage(800.0, 600.0);
        {
            let s = stage.borrow();
            assert_eq!(s.stage_width, 800.0);
            assert_eq!(s.stage_height, 600.0);
            assert_eq!(s.quality, StageQuality::High);
            assert_eq!(s.quality.as_str(), "HIGH");
            assert_eq!(s.frame_rate, 24.0);
            assert!(s.focus.is_none());
        }
        stage.borrow_mut().quality = StageQuality::Best;
        assert_eq!(stage.borrow().quality.as_str(), "BEST");
        let child = DisplayObject::shape();
        stage.borrow_mut().set_focus(Some(child.clone()));
        assert!(ptr_eq(stage.borrow().focus.as_ref().unwrap(), &child));
        stage.borrow_mut().set_focus(None);
        assert!(stage.borrow().focus.is_none());
    }
}
