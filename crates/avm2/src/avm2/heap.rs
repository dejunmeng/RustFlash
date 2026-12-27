// ---------------------------------------------------------------------------
// Heap / objects
// ---------------------------------------------------------------------------

/// Arena index of a [`ScriptObject`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjId(pub u32);

/// Native function: takes call arguments in declaration order and returns a
/// value. Used for built-ins like `trace`.
pub type NativeFn = Rc<dyn Fn(&[Value]) -> Value>;

/// A callable script method: a method info index plus the class that
/// defined it (used for `CallSuper`/`ConstructSuper` resolution).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MethodRef {
    pub method: u32,
    pub class: Option<ObjId>,
    /// Index into [`Avm2::abcs`] of the ABC that owns `method`.
    pub abc_id: u32,
}

/// A script object: fixed named slots, dynamic properties, an optional
/// prototype, an optional native implementation, and an optional reference
/// to a script method this object implements as a callable.
///
/// `slot_names` runs parallel to `slots` and gives slots names so they can
/// take part in name lookup (class instantiation fills these from trait
/// definitions).
/// Built-in global functions implemented inside the interpreter (needing
/// access to the VM, unlike the simple `native` closure).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinFn {
    GetDefinitionByName,
    GetQualifiedClassName,
    GetQualifiedSuperclassName,
    GetTimer,
    IsNaN,
    IsFinite,
    ParseInt,
    ParseFloat,
    Escape,
    Unescape,
    EncodeUri,
    DecodeUri,
    EncodeUriComponent,
    DecodeUriComponent,
    EscapeMultiByte,
    UnescapeMultiByte,
    ApplicationDomainHasDefinition,
    ApplicationDomainGetDefinition,
    ApplicationDomainGetQualifiedDefinitionNames,
    DomainMemoryCasi32,
    DisplayDispatch,
    /// Receiver-aware `TextField` selection methods.
    TextFieldSetSelection,
    /// Receiver-aware `StyleSheet` methods.
    StyleSheetSetStyle,
    StyleSheetGetStyle,
    StyleSheetClear,
    StyleSheetParseCss,
    StyleSheetTransform,
    /// Receiver-aware Flash Text Engine methods.
    FteCreateTextLine,
    FteRecreateTextLine,
    FteReleaseLines,
    FteGetElementAt,
    FteSetElements,
    FteReplaceElements,
    FteSplitTextElement,
    FteGetAtomIndexAtCharIndex,
    /// Receiver-aware `Graphics` drawing methods.
    GraphicsDispatch,
    /// `BitmapData` native methods.
    BitmapDataDispatch,
    /// `toString()` for `Point` / `Rectangle` / `Matrix`.
    GeomToString,
    /// Receiver-aware `Point` / `Rectangle` / `Matrix` methods.
    Geom2dDispatch,
    MovieClipAddFrameScript,
    MovieClipGotoAndStop,
    MovieClipGotoAndPlay,
    MovieClipNextFrame,
    MovieClipPrevFrame,
    EventAddListener,
    EventRemoveListener,
    EventDispatch,
    EventHasListener,
    EventWillTrigger,
    MovieClipNextScene,
    MovieClipPrevScene,
    TimerStart,
    TimerStop,
    TimerReset,
    NetConnectionConnect,
    NetConnectionClose,
    UrlLoaderLoad,
    UrlVariablesDecode,
    UrlVariablesToString,
    UrlStreamLoad,
    UrlStreamReadUTFBytes,
    FileReferenceBrowse,
    FileReferenceLoad,
    FileReferenceSave,
    FileReferenceCancel,
    WorkerStart,
    WorkerTerminate,
    WorkerDomainCreateWorker,
    LocalConnectionConnect,
    LocalConnectionClose,
    LocalConnectionSend,
    Trace,
    // Array
    ArrayPush,
    ArrayPop,
    ArrayShift,
    ArrayUnshift,
    ArrayConcat,
    ArrayJoin,
    ArrayToLocaleString,
    ArrayIndexOf,
    ArrayLastIndexOf,
    ArrayRemoveAt,
    ArraySlice,
    ArrayReverse,
    ArraySplice,
    ArraySort,
    ArraySortOn,
    ArrayMap,
    ArrayFilter,
    ArrayEvery,
    ArraySome,
    ArrayForEach,
    // Object
    ObjectToString,
    ObjectValueOf,
    ObjectHasOwnProperty,
    ProxyHasOwnProperty,
    ObjectIsPrototypeOf,
    ObjectPropertyIsEnumerable,
    ObjectSetPropertyIsEnumerable,
    // Function
    FunctionCall,
    FunctionApply,
    FunctionToString,
    // String
    StringCharAt,
    StringCharCodeAt,
    StringConcat,
    StringIndexOf,
    StringLastIndexOf,
    StringSlice,
    StringSubstr,
    StringSubstring,
    StringToLowerCase,
    StringToUpperCase,
    StringSplit,
    StringFromCharCode,
    StringLocaleCompare,
    // RegExp / String regexp methods
    RegExpExec,
    RegExpTest,
    RegExpToString,
    StringMatch,
    StringReplace,
    StringSearch,
    // ByteArray
    ByteArrayClear,
    ByteArrayToString,
    ByteArrayReadBoolean,
    ByteArrayReadByte,
    ByteArrayReadUnsignedByte,
    ByteArrayReadShort,
    ByteArrayReadUnsignedShort,
    ByteArrayReadInt,
    ByteArrayReadUnsignedInt,
    ByteArrayReadFloat,
    ByteArrayReadDouble,
    ByteArrayReadUTFBytes,
    ByteArrayReadUTF,
    ByteArrayReadMultiByte,
    ByteArrayReadBytes,
    ByteArrayReadObject,
    ByteArrayWriteBoolean,
    ByteArrayWriteByte,
    ByteArrayWriteUnsignedByte,
    ByteArrayWriteShort,
    ByteArrayWriteUnsignedShort,
    ByteArrayWriteInt,
    ByteArrayWriteUnsignedInt,
    ByteArrayWriteFloat,
    ByteArrayWriteDouble,
    ByteArrayWriteUTF,
    ByteArrayWriteUTFBytes,
    ByteArrayWriteMultiByte,
    ByteArrayWriteBytes,
    ByteArrayWriteObject,
    ByteArrayCompress,
    ByteArrayUncompress,
    ByteArrayDeflate,
    ByteArrayInflate,
    // Number
    NumberToString,
    NumberToFixed,
    NumberToExponential,
    NumberToPrecision,
    NumberValueOf,
    BooleanToString,
    // Math
    MathAbs,
    MathCeil,
    MathFloor,
    MathRound,
    MathMax,
    MathMin,
    MathPow,
    MathSqrt,
    MathSin,
    MathCos,
    MathTan,
    MathAsin,
    MathAcos,
    MathAtan,
    MathAtan2,
    MathExp,
    MathLog,
    MathRandom,
    // JSON
    JsonParse,
    JsonStringify,
    // E4X QName / Namespace methods
    QNameToString,
    NamespaceToString,
    NamespaceValueOf,
    // Date (dispatches through ScriptObject::date_op)
    DateDispatch,
    // Vector (dispatches through ScriptObject::vector_op)
    VectorDispatch,
    // flash.geom.Matrix3D / Vector3D (dispatches through ScriptObject::geom_op)
    GeomDispatch,
    // Error / XML / misc
    XmlDispatch,
    XmlSocketDispatch,
    ErrorToString,
    GetErrorMessage,
    ErrorThrowError,
    ErrorGetStackTrace,
    AccessibilityGetRole,
    AccessibilityGetState,
    Noop,
    FSCommand,
    SystemExit,
    SystemSetClipboard,
    ExternalInterfaceUnavailable,
    Avm1MovieCall,
    Avm1MovieAddCallback,
    SharedObjectGetLocal,
    RegisterClassAlias,
    GetClassByAlias,
    SetTimeout,
    SetInterval,
    ClearTimeout,
    DescribeType,
    GenerateRandomBytes,
    GameInputGetDeviceAt,
    ObjectClone,
    EventClone,
    EventUpdateAfterEvent,
    EventToString,
    EventFormatToString,
    EventStopPropagation,
    EventStopImmediatePropagation,
    EventPreventDefault,
    EventIsDefaultPrevented,
    EventSetPropertyIsEnumerable,
    MouseRegisterCursor,
    MouseUnregisterCursor,
    ContextMenuHideBuiltInItems,
    ContextMenuClone,
    ContextMenuItemClone,
    FontEnumerateFonts,
    FontHasGlyphs,
    FontRegisterFont,
}

/// Native operation attached to an XML/XMLList prototype method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XmlOp {
    ToString,
    ToXmlString,
    NodeKind,
    Name,
    LocalName,
    Namespace,
    Prefix,
    Attributes,
    Attribute,
    Children,
    Child,
    Elements,
    Descendants,
    Text,
    Length,
    HasSimpleContent,
    HasComplexContent,
    Parent,
    ChildIndex,
    Normalize,
    Copy,
    Contains,
    Concat,
    IndexOf,
    NamespaceDeclarations,
    InScopeNamespaces,
    SetName,
    SetLocalName,
    AddNamespace,
    RemoveNamespace,
    AppendChild,
    PrependChild,
    InsertChildBefore,
    InsertChildAfter,
    RemoveChild,
    Replace,
    Split,
    Notification,
    SetNotification,
    Settings,
    SetSettings,
    DefaultSettings,
}

/// Native operation attached to a legacy flash.xml XMLNode/XMLDocument
/// prototype method. Kept separate from E4X `XmlOp` so the two APIs do not
/// share property-dispatch rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyXmlOp {
    ToString,
    ToXmlString,
    HasChildNodes,
    CloneNode,
    RemoveNode,
    InsertBefore,
    AppendChild,
    ReplaceChild,
    GetNamespaceForPrefix,
    GetPrefixForNamespace,
    CreateElement,
    CreateTextNode,
    CreateCDATASection,
    CreateComment,
    ParseXml,
    GetAttribute,
    SetAttribute,
    RemoveAttribute,
    HasAttribute,
    SetNotification,
}

/// Minimal XMLSocket state used by the corpus' deterministic event flow.
#[derive(Clone, Debug)]
pub struct XmlSocketState {
    pub timeout: u32,
    pub connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XmlSocketOp {
    Close,
    Connect,
    Send,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFieldOp {
    AppendText,
    InsertText,
    ReplaceSelectedText,
    ReplaceText,
    GetTextFormat,
    SetTextFormat,
    GetLineMetrics,
    GetCharIndexAtPoint,
    GetCharBoundaries,
    GetLineLength,
    GetLineText,
    GetLineOffset,
    GetLineIndexAtPoint,
    GetLineIndexOfChar,
    GetFirstCharInParagraph,
    GetParagraphLength,
    GetTextRuns,
}

/// Independent legacy DOM link fields. `None` means no override;
/// `Some(None)` is an explicit null assignment.
#[derive(Clone, Debug, Default)]
pub struct LegacyLinkOverrides {
    pub parent_node: Option<Option<avm2_e4x::NodeRef>>,
    pub first_child: Option<Option<avm2_e4x::NodeRef>>,
    pub last_child: Option<Option<avm2_e4x::NodeRef>>,
    pub previous_sibling: Option<Option<avm2_e4x::NodeRef>>,
    pub next_sibling: Option<Option<avm2_e4x::NodeRef>>,
}

/// Shared E4X value and the settings captured by an XML wrapper object.
/// Legacy flash.xml wrappers additionally carry their DOM-specific scalar
/// fields; the underlying node remains the shared E4X node tree.
#[derive(Clone)]
pub struct XmlObjectState {
    pub value: avm2_e4x::XmlValue,
    pub settings: avm2_e4x::XmlSettings,
    pub legacy: bool,
    pub document: bool,
    pub node_type: u32,
    pub node_name: Option<String>,
    pub node_value: Option<String>,
    pub ignore_white: bool,
    pub xml_decl: Option<String>,
    pub doc_type_decl: Option<String>,
}

/// Runtime payload of a `RegExp` instance.
#[derive(Clone)]
pub struct RegExpObj {
    /// `None` when the pattern was rejected by the engine (matches nothing).
    pub regex: Option<Rc<crate::avm2_regexp::Regex>>,
    pub source: Rc<str>,
    pub flags: Rc<str>,
    pub last_index: usize,
}

/// One asynchronous `Loader.load(URLRequest)` request recorded by the VM and
/// completed by the host (Player) on the next tick.
#[derive(Debug, Clone)]
pub struct LocalConnectionEvent {
    pub sender: ObjId,
    pub channel: String,
    pub method: String,
    pub args: Vec<Value>,
    /// Whether a receiver existed when send() was called. If none existed,
    /// a later connect() in the same frame must not revive the message.
    pub deliver: bool,
}

#[derive(Debug, Clone)]
pub struct LoaderRequest {
    pub loader: ObjId,
    pub info: ObjId,
    /// ApplicationDomain that owns the loaded ABC and its resources.
    pub domain: ObjId,
    /// URL of the SWF that created this Loader.
    pub loader_url: String,
    pub url: String,
    /// Whether this request came from Loader.loadBytes rather than load(URLRequest).
    pub from_bytes: bool,
    /// Bytes supplied directly to Loader.loadBytes. URL-based requests leave
    /// this empty and are read by the host player.
    pub bytes: Option<Vec<u8>>,
    /// SWF loadBytes publishes `init`; image and URL loads publish `complete`.
    pub init_event: bool,
    /// Compressed/source byte count reported by progress and bytesTotal.
    pub bytes_total: usize,
    /// True after open/progress has been emitted and the request is ready for
    /// content instantiation on a later host update.
    pub started: bool,
    /// Stage-attached SWF loads finish on the following host update.
    pub defer_completion: bool,
    /// Instantiated content awaiting LoaderInfo publication for loadBytes.
    /// URL loads keep this empty and finish in one host update.
    pub content: Option<ObjId>,
}

/// One deferred `flash.net.URLLoader.load(URLRequest)` request.
#[derive(Debug, Clone)]
pub struct UrlLoadRequest {
    pub loader: ObjId,
    pub url: String,
}

/// Runtime state of a `flash.utils.Timer` instance.
#[derive(Debug, Clone)]
pub struct TimerState {
    pub delay_ms: f64,
    pub repeat_count: i32,
    pub current_count: i32,
    pub running: bool,
    /// Virtual clock time (ms) at which this timer fires next.
    pub next_due_ms: f64,
    /// Global creation sequence, shared with setTimeout/setInterval. Timers
    /// due at the same check fire in creation order, like Flash.
    pub seq: u64,
}

/// A pending `flash.utils.setTimeout` / `setInterval` callback.
#[derive(Debug, Clone)]
pub struct TimeoutEntry {
    /// Id returned to ActionScript (`clearTimeout`/`clearInterval` key).
    /// Flash never hands out id 0.
    pub id: u32,
    /// Global creation sequence (see `TimerState::seq`).
    pub seq: u64,
    /// Virtual clock time (ms) at which this callback fires next.
    pub deadline_ms: f64,
    /// None for setTimeout (fires once), Some(interval) for setInterval.
    pub interval_ms: Option<f64>,
    pub callback: Value,
    pub args: Vec<Value>,
}

/// Native DisplayObject / DisplayObjectContainer methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayOp {
    LocalToGlobal,
    GlobalToLocal,
    GetBounds,
    GetRect,
    HitTestObject,
    HitTestPoint,
    GetObjectsUnderPoint,
    AddChild,
    AddChildAt,
    RemoveChild,
    RemoveChildAt,
    RemoveChildren,
    GetChildAt,
    GetChildByName,
    GetChildIndex,
    SetChildIndex,
    SwapChildren,
    SwapChildrenAt,
    Contains,
    StopAllMovieClips,
    StartDrag,
    StopDrag,
    Stop,
    Play,
    LoaderLoad,
    LoaderLoadBytes,
    LoaderUnload,
    StageInvalidate,
}

impl DisplayOp {
    /// Synthetic stack frame name shown in `Error.getStackTrace` while this
    /// native display method executes (matches Flash's native frame format).
    fn trace_frame(self) -> &'static str {
        match self {
            DisplayOp::LocalToGlobal => "flash.display::DisplayObject/localToGlobal()",
            DisplayOp::GlobalToLocal => "flash.display::DisplayObject/globalToLocal()",
            DisplayOp::GetBounds => "flash.display::DisplayObject/getBounds()",
            DisplayOp::GetRect => "flash.display::DisplayObject/getRect()",
            DisplayOp::HitTestObject => "flash.display::DisplayObject/hitTestObject()",
            DisplayOp::HitTestPoint => "flash.display::DisplayObject/hitTestPoint()",
            DisplayOp::GetObjectsUnderPoint => {
                "flash.display::DisplayObjectContainer/getObjectsUnderPoint()"
            }
            DisplayOp::AddChild => "flash.display::DisplayObjectContainer/addChild()",
            DisplayOp::AddChildAt => "flash.display::DisplayObjectContainer/addChildAt()",
            DisplayOp::RemoveChild => "flash.display::DisplayObjectContainer/removeChild()",
            DisplayOp::RemoveChildAt => "flash.display::DisplayObjectContainer/removeChildAt()",
            DisplayOp::RemoveChildren => "flash.display::DisplayObjectContainer/removeChildren()",
            DisplayOp::GetChildAt => "flash.display::DisplayObjectContainer/getChildAt()",
            DisplayOp::GetChildByName => "flash.display::DisplayObjectContainer/getChildByName()",
            DisplayOp::GetChildIndex => "flash.display::DisplayObjectContainer/getChildIndex()",
            DisplayOp::SetChildIndex => "flash.display::DisplayObjectContainer/setChildIndex()",
            DisplayOp::SwapChildren => "flash.display::DisplayObjectContainer/swapChildren()",
            DisplayOp::SwapChildrenAt => "flash.display::DisplayObjectContainer/swapChildrenAt()",
            DisplayOp::Contains => "flash.display::DisplayObjectContainer/contains()",
            DisplayOp::StopAllMovieClips => "flash.display::DisplayObjectContainer/stopAllMovieClips()",
            DisplayOp::StartDrag => "flash.display::Sprite/startDrag()",
            DisplayOp::StopDrag => "flash.display::Sprite/stopDrag()",
            DisplayOp::Stop => "flash.display::MovieClip/stop()",
            DisplayOp::Play => "flash.display::MovieClip/play()",
            DisplayOp::LoaderLoad => "flash.display::Loader/load()",
            DisplayOp::LoaderLoadBytes => "flash.display::Loader/loadBytes()",
            DisplayOp::LoaderUnload => "flash.display::Loader/unload()",
            DisplayOp::StageInvalidate => "flash.display::Stage/invalidate()",
        }
    }
}

/// Timeline control requests emitted by MovieClip methods for the Player's
/// DisplayList to apply after the current script phase.
#[derive(Debug, Clone)]
pub enum TimelineCmd {
    SetPlaying(ObjId, bool),
    StopAll(ObjId),
    /// gotoAndStop/gotoAndPlay on a DisplayList-driven timeline: the raw
    /// frame argument (number or label) and optional scene name are
    /// resolved by the Player, which owns the timeline threads and tags.
    Goto(ObjId, Value, Option<Value>, bool),
    /// nextFrame()/prevFrame(): an absolute 0-based target frame already
    /// resolved by the VM.
    GotoAbs(ObjId, i32, bool),
    /// Rendering-side seek only: the AVM2 nested frame already ran in the VM
    /// (goto_timeline_now); the Player just repositions the tag stream.
    Seek(ObjId, i32, bool),
}

/// Native `flash.display.Graphics` drawing methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsOp {
    BeginFill,
    BeginGradientFill,
    BeginBitmapFill,
    DrawRect,
    DrawRoundRect,
    DrawRoundRectComplex,
    DrawCircle,
    DrawEllipse,
    DrawPath,
    DrawGraphicsData,
    DrawTriangles,
    LineStyle,
    LineGradientStyle,
    LineBitmapStyle,
    MoveTo,
    LineTo,
    CurveTo,
    CubicCurveTo,
    EndFill,
    Clear,
}

/// Native `flash.display.BitmapData` methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitmapDataOp {
    GetPixel,
    GetPixel32,
    SetPixel,
    SetPixel32,
    FillRect,
    Scroll,
    Clone,
    Dispose,
    Lock,
    Unlock,
    GetPixels,
    SetPixels,
    GetVector,
    SetVector,
    CopyPixels,
    CopyChannel,
    ColorTransform,
    Compare,
    HitTest,
    FloodFill,
    Threshold,
    Merge,
    PaletteMap,
    Noise,
    PerlinNoise,
    Draw,
    DrawWithQuality,
    ApplyFilter,
    GenerateFilterRect,
    Histogram,
    CopyPixelsToByteArray,
    GetColorBoundsRect,
    Encode,
    PixelDissolve,
}

/// Flash display-object matrix: linear entries are `f32`, translation is in
/// twips (1/20 pixel), matching Ruffle's `render::matrix::Matrix`.
#[derive(Debug, Clone, Copy)]
struct DispMat {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    tx: i32,
    ty: i32,
}

fn rf_twips_from_pixels(pixels: f64) -> i32 {
    (pixels * 20.0) as i32
}

fn rf_round_to_i32(f: f32) -> i32 {
    if f.is_finite() {
        if f < 2_147_483_648.0_f32 {
            f.round_ties_even() as i32
        } else {
            i32::MIN
        }
    } else {
        0
    }
}

impl DispMat {
    const IDENTITY: DispMat = DispMat {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0,
        ty: 0,
    };

    /// Apply to a point given in pixels, returning pixels (through twips).
    fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let px = rf_twips_from_pixels(x);
        let py = rf_twips_from_pixels(y);
        let (ox, oy) = self.apply_twips(px, py);
        (ox as f64 / 20.0, oy as f64 / 20.0)
    }

    /// Apply only the linear part of the matrix to a pixel-space vector.
    fn apply_vector(&self, x: f64, y: f64) -> (f64, f64) {
        (
            f64::from(self.a) * x + f64::from(self.c) * y,
            f64::from(self.b) * x + f64::from(self.d) * y,
        )
    }

    fn apply_twips(&self, px: i32, py: i32) -> (i32, i32) {
        let x = px as f32;
        let y = py as f32;
        let ox = rf_round_to_i32(self.a * x + self.c * y).wrapping_add(self.tx);
        let oy = rf_round_to_i32(self.b * x + self.d * y).wrapping_add(self.ty);
        (ox, oy)
    }

    fn mul(&self, o: &DispMat) -> DispMat {
        // Multiplying by an identity parent must leave a child matrix
        // bit-exact: `NaN * 0` in the off-diagonal terms would otherwise
        // poison pure-scale matrices with NaN/Inf entries (Flash skips
        // the no-op concatenation).
        if self.a == 1.0 && self.b == 0.0 && self.c == 0.0 && self.d == 1.0 && self.tx == 0 && self.ty == 0 {
            return *o;
        }
        if o.a == 1.0 && o.b == 0.0 && o.c == 0.0 && o.d == 1.0 && o.tx == 0 && o.ty == 0 {
            return *self;
        }
        let rtx = o.tx as f32;
        let rty = o.ty as f32;
        DispMat {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            tx: rf_round_to_i32(self.a * rtx + self.c * rty).wrapping_add(self.tx),
            ty: rf_round_to_i32(self.b * rtx + self.d * rty).wrapping_add(self.ty),
        }
    }

    fn inverted(&self) -> Option<DispMat> {
        let (tx, ty) = (self.tx as f32, self.ty as f32);
        let (a, b, c, d) = if self.b == 0.0 && self.c == 0.0 {
            if self.a.abs() < f32::MIN_POSITIVE || self.d.abs() < f32::MIN_POSITIVE {
                return None;
            }
            (1.0 / self.a, 0.0, 0.0, 1.0 / self.d)
        } else {
            let det = self.a * self.d - self.b * self.c;
            if det == 0.0 {
                return None;
            }
            (self.d / det, self.b / -det, self.c / -det, self.a / det)
        };
        Some(DispMat {
            a,
            b,
            c,
            d,
            tx: rf_round_to_i32(-(a * tx + c * ty)),
            ty: rf_round_to_i32(-(b * tx + d * ty)),
        })
    }
}

/// Flattened fill geometry edge used for shapeFlag hit testing (local pixel
/// coordinates). Curves are already flattened into line segments.
#[derive(Debug, Clone, Copy)]
pub enum GfxEdge {
    Line { x0: f64, y0: f64, x1: f64, y1: f64 },
}

/// Recorded vector drawing command for host rendering. Coordinates are local
/// pixels; colors are 0xRRGGBB and alpha is 0..=1.
#[derive(Debug, Clone)]
pub enum GfxDraw {
    Fill { color: u32, alpha: f64, edges: Vec<GfxEdge> },
    Stroke { color: u32, alpha: f64, width: f64, edges: Vec<GfxEdge> },
}

/// Append a flattened quadratic Bezier (flattening tolerance in pixels).
pub fn gfx_push_quad(
    out: &mut Vec<GfxEdge>,
    x0: f64,
    y0: f64,
    cx: f64,
    cy: f64,
    x1: f64,
    y1: f64,
    tol: f64,
) {
    fn rec(
        out: &mut Vec<GfxEdge>,
        p0: (f64, f64),
        p1: (f64, f64),
        p2: (f64, f64),
        tol: f64,
        depth: u32,
    ) {
        let chord_x = p2.0 - p0.0;
        let chord_y = p2.1 - p0.1;
        let len2 = chord_x * chord_x + chord_y * chord_y;
        let flat = if len2 <= 1.0e-12 {
            ((p1.0 - p0.0).powi(2) + (p1.1 - p0.1).powi(2)).sqrt()
        } else {
            let t = (((p1.0 - p0.0) * chord_x + (p1.1 - p0.1) * chord_y) / len2).clamp(0.0, 1.0);
            let qx = p0.0 + chord_x * t;
            let qy = p0.1 + chord_y * t;
            ((p1.0 - qx).powi(2) + (p1.1 - qy).powi(2)).sqrt()
        };
        if depth >= 12 || flat <= tol {
            out.push(GfxEdge::Line { x0: p0.0, y0: p0.1, x1: p2.0, y1: p2.1 });
            return;
        }
        let p01 = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
        let p12 = ((p1.0 + p2.0) * 0.5, (p1.1 + p2.1) * 0.5);
        let p012 = ((p01.0 + p12.0) * 0.5, (p01.1 + p12.1) * 0.5);
        rec(out, p0, p01, p012, tol, depth + 1);
        rec(out, p012, p12, p2, tol, depth + 1);
    }
    rec(out, (x0, y0), (cx, cy), (x1, y1), tol, 0);
}

/// Append a closed, flattened ellipse for shapeFlag hit testing.
fn gfx_push_ellipse(out: &mut Vec<GfxEdge>, cx: f64, cy: f64, rx: f64, ry: f64) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    const SEGMENTS: usize = 128;
    let mut previous = (cx + rx, cy);
    for i in 1..=SEGMENTS {
        let angle = (i as f64) * (2.0 * std::f64::consts::PI) / (SEGMENTS as f64);
        let next = (cx + rx * angle.cos(), cy + ry * angle.sin());
        out.push(GfxEdge::Line {
            x0: previous.0,
            y0: previous.1,
            x1: next.0,
            y1: next.1,
        });
        previous = next;
    }
}

/// Winding contribution of a line segment for a +x ray from `(px, py)`,
/// matching Ruffle's `winding_number_line` half-open/perpendicular-dot test
/// (points exactly on the boundary yield zero net winding).
pub fn gfx_winding_line(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> i32 {
    let dx = x1 - x0;
    let dy = y1 - y0;
    if y0 <= py && py < y1 && dx * (py - y0) >= dy * (px - x0) {
        return 1;
    }
    if y1 <= py && py < y0 && dx * (py - y0) <= dy * (px - x0) {
        return -1;
    }
    0
}

/// Non-zero winding fill hit test over flattened line edges (boundaries excluded).
/// Overlapping same-orientation fills (Flex skins that repaint their box)
/// must still count as inside, while opposite-oriented holes cancel out.
pub fn gfx_hit_edges(edges: &[GfxEdge], px: f64, py: f64) -> bool {
    let mut winding = 0i32;
    for e in edges {
        let GfxEdge::Line { x0, y0, x1, y1 } = *e;
        winding += gfx_winding_line(px, py, x0, y0, x1, y1);
    }
    winding != 0
}

/// Connection handle state. `uri == None` is the local connection; a
/// Flash-remoting connection remains pending until a response arrives.
#[derive(Clone)]
pub struct NetConnectionState {
    pub uri: Option<Rc<str>>,
    pub connected: bool,
}

#[derive(Clone)]
pub struct ScriptObject {
    pub prototype: Option<ObjId>,
    pub slot_names: Vec<Rc<str>>,
    pub slots: Vec<Value>,
    pub props: Vec<(Rc<str>, Value)>,
    /// Trait getters/setters (name -> callable method entry).
    pub getters: Vec<(Rc<str>, Value)>,
    pub setters: Vec<(Rc<str>, Value)>,
    pub native: Option<NativeFn>,
    pub builtin: Option<BuiltinFn>,
    /// Set on method-entry objects: which script method this callable runs.
    pub script_method: Option<MethodRef>,
    /// True for Array instances: enumeration walks numeric element keys and
    /// never reports the synthetic `length` property.
    pub is_array: bool,
    /// True for callable Function objects (script closures, native/builtin
    /// functions); their `prototype` property lives in `es3_prototype`.
    pub is_function_obj: bool,
    /// ES3 `Function.prototype` value: `None` when never set or assigned a
    /// non-object (Flash then constructs instances with Object.prototype).
    pub es3_prototype: Option<ObjId>,
    /// True for an activation's `arguments` array: its non-enumerable
    /// `callee` property is hidden from enumeration.
    pub is_arguments: bool,
    /// True for a method activation object created by `newactivation` (its
    /// slots are private locals). Lexical class-name lookups must not be
    /// shadowed by a same-named private local (`List.makeRowsAndColumns`).
    pub is_activation: bool,
    /// Pre-rendered `Error.getStackTrace` tail (`\n\tat ...` frames)
    /// captured when an Error object was allocated.
    pub captured_stack: Option<Rc<str>>,
    /// Static class recorded when a class-typed `Coerce` passes this object:
    /// avmplus's scope optimizer resolves `GetLex` against that declared
    /// type, skipping traits only present on the runtime class (test
    /// `avm2/scope_optimizations`).
    pub scope_static_class: Option<ObjId>,
    /// Sealed-object display name (catch-scope objects): missing-property
    /// lookups throw ReferenceError #1069 naming it (AS3 sealed-object
    /// semantics; catch objects have no prototype).
    pub sealed_name: Option<Rc<str>>,
    /// MovieClip frame scripts registered through `addFrameScript`
    /// (0-based frame index -> callable value).
    pub frame_scripts: Vec<(i32, Value)>,
    /// EventDispatcher listener list: event type -> registered callbacks.
    pub event_listeners: Vec<(Rc<str>, Vec<EventListenerEntry>)>,
    /// Event propagation state (used while dispatching an Event object).
    pub event_stopped: bool,
    pub event_stopped_immediate: bool,
    pub event_cancelled: bool,
    /// Local or Flash-remoting connection state for flash.net.NetConnection.
    pub net_connection: Option<NetConnectionState>,
    /// RegExp payload (Some for RegExp instances).
    pub regexp: Option<RegExpObj>,
    /// Shared XML/XMLList payload. Node references are reference-counted so
    /// wrappers obtained through different queries retain node identity.
    pub xml: Option<XmlObjectState>,
    /// Whether an XMLList has a live target object for named [[Put]]
    /// operations. Constructor-created lists do not; query-created lists do.
    pub xml_list_target: bool,
    /// Native XML prototype method attached to a function object.
    pub xml_op: Option<XmlOp>,
    /// Native legacy flash.xml prototype method attached to a function object.
    pub legacy_op: Option<LegacyXmlOp>,
    /// Native TextField prototype method attached to a function object.
    pub textfield_op: Option<TextFieldOp>,
    /// TextField formatting spans and default format.
    pub text_field: Option<TextFieldData>,
    /// Optional XMLSocket payload and method operation.
    pub xml_socket: Option<XmlSocketState>,
    pub xml_socket_op: Option<XmlSocketOp>,
    /// ByteArray payload (Some for flash.utils.ByteArray instances).
    pub bytearray: Option<crate::avm2_bytearray::ByteArrayData>,
    /// BitmapData payload (Some for flash.display.BitmapData instances).
    pub bitmap_data: Option<crate::avm2_bitmapdata::BitmapData>,
    /// Bitmap display payload (Some for flash.display.Bitmap instances).
    pub bitmap: Option<BitmapObjState>,
    /// Frame scripts already invoked, so each frame runs at most once for the
    /// engine's current single-frame advance model.
    pub ran_frames: Vec<i32>,
    /// Scope chain captured by a closure at `NewFunction` time (outer chain
    /// followed by the creating activation's local scope frame).
    pub closure_scopes: Option<Vec<ObjId>>,
    /// Dynamic/slot property names explicitly marked non-enumerable through
    /// `Object.prototype.setPropertyIsEnumerable(name, false)`.
    pub non_enumerable: Vec<Rc<str>>,
    /// Method/Function trait names installed on this object (class objects
    /// and prototypes). They live alongside dynamic props but are never
    /// enumerable in AVM2 and cannot be made enumerable via
    /// `setPropertyIsEnumerable`.
    pub trait_names: Vec<Rc<str>>,
    /// Date payload: `Some(ms)` for Date instances (`NaN` for invalid dates).
    pub date_ms: Option<f64>,
    /// Native Date method/accessor implementation attached to this function
    /// object (works with `builtin: Some(BuiltinFn::DateDispatch)` so the
    /// normal callable predicates recognize it).
    pub date_op: Option<DateOp>,
    /// Vector payload (Some for `Vector.<T>` instances).
    pub vector: Option<VectorObj>,
    /// Native Vector method attached to this function object.
    pub vector_op: Option<VectorOp>,
    /// Native Matrix3D/Vector3D method attached to this function object.
    pub geom_op: Option<GeomOp>,
    /// `Matrix3D` payload.
    pub matrix3d: Option<crate::avm2_matrix3d::Matrix3D>,
    /// `Vector3D` payload: `[x, y, z, w]`.
    pub vector3d: Option<[f64; 4]>,
    /// True for `flash.utils.Dictionary` (or subclass) instances: dynamic
    /// string properties live in `props`, object keys live in `dict_objects`.
    pub is_dictionary: bool,
    /// Dictionary `weakKeys` constructor flag (stored for AMF round-tripping).
    pub dict_weak_keys: bool,
    /// Dictionary object-key space: `(key object id, value)` in insertion order.
    pub dict_objects: Vec<(ObjId, Value)>,
    /// `QName` payload: `(namespace uri, local name)`. `None` URI is the
    /// any-namespace `*` (as produced by `new QName(null, "x")` and
    /// `new QName("*")`); `Some("")` is the public namespace.
    pub qname: Option<(Option<Rc<str>>, Rc<str>)>,
    /// True when this QName came from an XML attribute node. Used by
    /// `xml[qname]` to retain the attribute query form.
    pub qname_attribute: bool,
    /// `Namespace` payload: namespace URI.
    pub namespace_uri: Option<Rc<str>>,
    /// `Namespace` prefix (`None` = `undefined`, `Some("")` = empty prefix).
    pub namespace_prefix: Option<Rc<str>>,
    /// Stable snapshot for `for..in` / `for each..in` iteration so deletions
    /// during enumeration don't cut the iteration short.
    pub enum_snapshot: Option<Vec<(Value, Value)>>,
    /// Display-object payload for DisplayObject (and subclass) instances.
    pub display: Option<DisplayObject>,
    /// Native DisplayObject/DisplayObjectContainer method attached to this
    /// function object (with `builtin: Some(BuiltinFn::DisplayDispatch)`).
    pub display_op: Option<DisplayOp>,
    /// Owner display object for a `flash.geom.Transform` facade object.
    pub transform_of: Option<ObjId>,
    /// Owner display object for a per-instance `flash.display.Graphics` object.
    pub graphics_of: Option<ObjId>,
    /// Native Graphics method attached to this function object.
    pub graphics_op: Option<GraphicsOp>,
    /// Native BitmapData method attached to this function object.
    pub bitmapdata_op: Option<BitmapDataOp>,
    /// Native `flash.geom.Matrix` / `Point` / `Rectangle` method attached
    /// to this function object.
    pub geom2d_op: Option<Geom2dOp>,
    /// Receiver captured by a bound method closure (`obj.method`); overrides
    /// any receiver supplied by the call site.
    pub bound_this: Option<Value>,
    /// Original function object for a bound method. This lets event listener
    /// registration/removal recognize two separately bound references to the
    /// same method and receiver.
    pub bound_source: Option<ObjId>,
}

/// One registered EventDispatcher listener.
#[derive(Clone)]
pub struct EventListenerEntry {
    pub callback: Value,
    pub capture: bool,
    pub priority: i32,
}

/// State of a `flash.display.Bitmap` display object.
#[derive(Clone, Debug)]
pub struct BitmapObjState {
    pub bitmap_data: Option<ObjId>,
    /// Width/height cached when `bitmapData` is assigned. Flash keeps the
    /// cached dimensions even after the source BitmapData is disposed; a
    /// disposed BitmapData assigned afterwards caches 0x0.
    pub width: u32,
    pub height: u32,
    pub pixel_snapping: Rc<str>,
    pub smoothing: bool,
}

impl Default for BitmapObjState {
    fn default() -> Self {
        Self {
            bitmap_data: None,
            width: 0,
            height: 0,
            pixel_snapping: Rc::from("auto"),
            smoothing: false,
        }
    }
}

impl Default for ScriptObject {
    fn default() -> Self {
        Self {
            prototype: None,
            slot_names: Vec::new(),
            slots: Vec::new(),
            props: Vec::new(),
            getters: Vec::new(),
            setters: Vec::new(),
            native: None,
            builtin: None,
            script_method: None,
            is_array: false,
            is_function_obj: false,
            es3_prototype: None,
            is_arguments: false,
            is_activation: false,
            captured_stack: None,
            scope_static_class: None,
            sealed_name: None,
            frame_scripts: Vec::new(),
            event_listeners: Vec::new(),
            event_stopped: false,
            event_stopped_immediate: false,
            event_cancelled: false,
            net_connection: None,
            regexp: None,
            xml: None,
            xml_list_target: false,
            xml_op: None,
            legacy_op: None,
            textfield_op: None,
            text_field: None,
            xml_socket: None,
            xml_socket_op: None,
            bytearray: None,
            bitmap_data: None,
            bitmap: None,
            ran_frames: Vec::new(),
            closure_scopes: None,
            non_enumerable: Vec::new(),
            trait_names: Vec::new(),
            date_ms: None,
            date_op: None,
            vector: None,
            vector_op: None,
            geom_op: None,
            matrix3d: None,
            vector3d: None,
            is_dictionary: false,
            dict_weak_keys: false,
            dict_objects: Vec::new(),
            qname: None,
            qname_attribute: false,
            namespace_uri: None,
            namespace_prefix: None,
            enum_snapshot: None,
            display: None,
            display_op: None,
            transform_of: None,
            graphics_of: None,
            graphics_op: None,
            bitmapdata_op: None,
            geom2d_op: None,
            bound_this: None,
            bound_source: None,
        }
    }
}

impl fmt::Debug for ScriptObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScriptObject")
            .field("prototype", &self.prototype)
            .field("slots", &self.slots)
            .field("props", &self.props)
            .field("native", &self.native.as_ref().map(|_| "<native>"))
            .field("script_method", &self.script_method)
            .finish()
    }
}

/// Prototype-chain walk limit (guards against cyclic prototypes).
const MAX_PROTO_DEPTH: usize = 64;

#[derive(Debug, Clone, Default)]
pub struct Heap {
    objects: Vec<ScriptObject>,
}

impl Heap {
    pub fn allocate(&mut self, obj: ScriptObject) -> ObjId {
        let id = ObjId(self.objects.len() as u32);
        self.objects.push(obj);
        id
    }

    pub fn get(&self, id: ObjId) -> Option<&ScriptObject> {
        self.objects.get(id.0 as usize)
    }

    pub fn get_mut(&mut self, id: ObjId) -> Option<&mut ScriptObject> {
        self.objects.get_mut(id.0 as usize)
    }

    pub fn ids(&self) -> impl Iterator<Item = ObjId> + '_ {
        (0..self.objects.len()).map(|i| ObjId(i as u32))
    }

    pub fn len(&self) -> usize {
        self.objects.len()
    }

    pub fn get_slot(&self, id: ObjId, name: &str) -> Option<&Value> {
        self.objects.get(id.0 as usize).and_then(|o| {
            o.slot_names
                .iter()
                .rposition(|n| &**n == name)
                .and_then(|i| o.slots.get(i))
        })
    }

    /// Set (or create) a named slot. `slots` and `slot_names` stay parallel.
    pub fn set_slot(&mut self, id: ObjId, name: &str, value: Value) {
        if let Some(obj) = self.objects.get_mut(id.0 as usize) {
            if let Some(i) = obj.slot_names.iter().position(|n| &**n == name) {
                if let Some(slot) = obj.slots.get_mut(i) {
                    *slot = value;
                    return;
                }
            }
            obj.slot_names.push(Rc::from(name));
            obj.slots.push(value);
        }
    }

    /// Place a named slot at an absolute index. A non-zero `slot_id` is the
    /// ABC 1-based slot id (Ruffle `vtable.rs` subtracts 1 to get the
    /// 0-based absolute slot index); the parallel `slot_names`/`slots`
    /// tables are resized with gaps so the slot lands at exactly that index
    /// (matching the bytecode's `getslot`/`setslot` operand). `slot_id == 0`
    /// is not explicit and appends (auto-assign). Duplicate names are
    /// allowed: each trait owns its own slot, and name lookup prefers the
    /// last (most derived) slot with a given name.
    pub fn place_slot(&mut self, id: ObjId, slot_id: u32, name: &str, value: Value) {
        if let Some(obj) = self.objects.get_mut(id.0 as usize) {
            if slot_id != 0 {
                let i = slot_id.saturating_sub(1) as usize;
                if obj.slot_names.len() <= i {
                    obj.slot_names.resize(i + 1, Rc::from(""));
                    obj.slots.resize(i + 1, Value::Undefined);
                }
                obj.slot_names[i] = Rc::from(name);
                obj.slots[i] = value;
            } else {
                obj.slot_names.push(Rc::from(name));
                obj.slots.push(value);
            }
        }
    }

    /// Set a property: existing named slots take precedence (AS3 fields and
    /// script traits are slots), otherwise update or create a dynamic property.
    pub fn set_prop(&mut self, id: ObjId, key: Rc<str>, value: Value) {
        if let Some(obj) = self.objects.get_mut(id.0 as usize) {
            if let Some(i) = obj.slot_names.iter().rposition(|n| **n == *key) {
                if let Some(slot) = obj.slots.get_mut(i) {
                    *slot = value;
                    return;
                }
            }
            if let Some(slot) = obj.props.iter_mut().find(|(k, _)| **k == *key) {
                slot.1 = value;
                return;
            }
            obj.props.push((key, value));
        }
    }

    /// Remove a dynamic property; returns true if it existed.
    pub fn delete_prop(&mut self, id: ObjId, name: &str) -> bool {
        if let Some(obj) = self.objects.get_mut(id.0 as usize) {
            if let Some(pos) = obj.props.iter().position(|(k, _)| &**k == name) {
                obj.props.remove(pos);
                obj.non_enumerable.retain(|k| &**k != name);
                return true;
            }
        }
        false
    }

    /// Dictionary object-key space lookup.
    pub fn dict_object_get(&self, id: ObjId, key: ObjId) -> Option<Value> {
        self.objects
            .get(id.0 as usize)
            .and_then(|o| o.dict_objects.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone()))
    }

    /// Dictionary object-key space insert/update.
    pub fn dict_object_set(&mut self, id: ObjId, key: ObjId, value: Value) {
        if let Some(obj) = self.objects.get_mut(id.0 as usize) {
            if let Some(slot) = obj.dict_objects.iter_mut().find(|(k, _)| *k == key) {
                slot.1 = value;
            } else {
                obj.dict_objects.push((key, value));
            }
        }
    }

    /// Dictionary object-key space delete; returns true when a key was removed.
    pub fn dict_object_delete(&mut self, id: ObjId, key: ObjId) -> bool {
        if let Some(obj) = self.objects.get_mut(id.0 as usize) {
            if let Some(pos) = obj.dict_objects.iter().position(|(k, _)| *k == key) {
                obj.dict_objects.remove(pos);
                return true;
            }
        }
        false
    }

    /// True when `id` directly owns `name` as a named slot or dynamic
    /// property (not via the prototype chain).
    pub fn owns_name(&self, id: ObjId, name: &str) -> bool {
        let obj = match self.objects.get(id.0 as usize) {
            Some(o) => o,
            None => return false,
        };
        obj.slot_names.iter().any(|n| &**n == name)
            || obj.props.iter().any(|(k, _)| &**k == name)
    }

    /// Name lookup: own named slots first, then own dynamic properties,
    /// then the prototype chain (bounded to guard against cycles).
    pub fn lookup(&self, id: ObjId, name: &str) -> Option<Value> {
        let mut cur = Some(id);
        for _ in 0..MAX_PROTO_DEPTH {
            let obj = self.objects.get(cur?.0 as usize)?;
            if let Some(i) = obj.slot_names.iter().rposition(|n| &**n == name) {
                if let Some(v) = obj.slots.get(i) {
                    return Some(v.clone());
                }
            }
            if let Some((_, v)) = obj.props.iter().find(|(k, _)| &**k == name) {
                return Some(v.clone());
            }
            cur = obj.prototype;
        }
        None
    }
}

