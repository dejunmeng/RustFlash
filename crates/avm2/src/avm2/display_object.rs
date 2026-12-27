// The unified AVM2 display-object model.
//
// Every object in the AVM2 display tree (Stage, Sprite/MovieClip, Loader,
// TextField, SimpleButton, Shape, Bitmap, ...) owns one `DisplayObject`.
// The AVM2-only runtime treats this struct as the single source of truth
// for parent/child links, transforms, bounds, vector graphics, timeline
// metadata and focus-related state; AVM1 movies and AVM1 bridge proxies are
// intentionally not part of this model.
//
// `Heap::display_object` / `Heap::display_object_mut` are the canonical
// accessors for the display tree. Methods that need class information
// (interactive/text-field checks, event dispatch) live on `Avm2` and are
// implemented in the display modules.

/// Per-instance display-object state for AVM2 DisplayObject/DisplayObjectContainer
/// instances (transform, parent/child links, timeline metadata).
#[derive(Debug, Clone)]
pub struct DisplayObject {
    pub parent: Option<ObjId>,
    pub children: Vec<ObjId>,
    /// Size of the timeline placement currently syncing into this container:
    /// the render list already counts those children (Flash places them
    /// before their AVM2 side exists) and `getChildAt` returns `null` for the
    /// not-yet-constructed ones.
    pub pending_placements: u32,
    /// Instance name; `None` is Flash `null` (unnamed).
    pub name: Option<Rc<str>>,
    /// True for the SWF root timeline object (its `root` is itself).
    pub root_self: bool,
    /// Explicit Stage object for a root timeline.
    pub stage: Option<ObjId>,
    pub mask: Option<ObjId>,
    /// Last drop target computed while this object was being dragged.
    pub drop_target: Option<ObjId>,
    /// SWF timeline placement depth and clip-depth boundary. These are kept
    /// separately from the public `mask` property: clip layers also restrict
    /// hit testing even when they are not exposed through `DisplayObject.mask`.
    pub depth: i32,
    pub clip_depth: i32,
    pub meta_data: Option<Value>,
    pub opaque_background: Option<Value>,
    /// Rounded scroll rectangle `(x, y, width, height)`.
    pub scroll_rect: Option<(f64, f64, f64, f64)>,
    /// Scroll rectangle currently applied to transforms (promoted from
    /// `scroll_rect` on render ticks, matching Flash's deferred application).
    pub scroll_rect_active: Option<(f64, f64, f64, f64)>,
    /// Display filters (quantized `StoredFilter` chain), from the
    /// `DisplayObject.filters` setter or mirrored from a PlaceObject3 list.
    pub filters: Vec<StoredFilter>,
    /// Whether script code assigned `filters` explicitly (once true, the
    /// Player stops mirroring timeline placement filters into this object).
    pub filters_assigned: bool,
    /// Own color transform: [rMul,gMul,bMul,aMul,rOff,gOff,bOff,aOff].
    pub color_xform: [f64; 8],
    /// Local transform matrix linear entries (f32, matching Flash/Ruffle).
    pub mat_a: f32,
    pub mat_b: f32,
    pub mat_c: f32,
    pub mat_d: f32,
    /// Local translation in twips.
    pub mat_tx: i32,
    pub mat_ty: i32,
    /// Cached transform decomposition (invalidate when matrix is set raw).
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotation: f64,
    /// Skew in radians between the transformed x and y axes.
    pub skew: f64,
    pub transform_cached: bool,
    /// Cached `flash.geom.Transform` facade object for this display object.
    pub transform_obj: Option<ObjId>,
    pub z: f64,
    /// Local geometry bounds `(x, y, width, height)` including strokes (updated by Graphics).
    pub bounds: (f64, f64, f64, f64),
    /// Autosize relayout result waiting for Flash's lazy bounds application.
    pub autosize_lazy_bounds: Option<(f64, f64, f64, f64)>,
    pub bounds_valid: bool,
    /// Local geometry bounds without strokes.
    pub rect_bounds: (f64, f64, f64, f64),
    pub rect_bounds_valid: bool,
    /// Whether a TextField's glyphs have reached a renderer. Flash's
    /// `Transform.pixelBounds` is empty before the first text rasterization,
    /// even though the script bounds already describe the field rectangle.
    pub text_pixels_rendered: std::cell::Cell<bool>,
    /// Whether the AVM2 constructor for this display object has completed.
    /// Timeline render-list entries can exist before this point; getChildAt
    /// returns null for those entries even though parent instance fields may
    /// already expose the object.
    pub avm2_constructed: bool,
    /// Per-instance `Graphics` object and drawing pen state.
    pub graphics_obj: Option<ObjId>,
    pub gfx_pen_x: f64,
    pub gfx_pen_y: f64,
    pub gfx_line_width: f64,
    /// Fill geometry accumulated by the `Graphics` API (for shapeFlag hit tests).
    pub gfx_edges: Vec<GfxEdge>,
    /// True while inside a beginFill/endFill block.
    pub gfx_fill_active: bool,
    /// Recorded drawing commands for the host renderer.
    pub gfx_draws: Vec<GfxDraw>,
    /// Edges of the fill block currently being recorded.
    pub gfx_path: Vec<GfxEdge>,
    pub gfx_path_start: Option<(f64, f64)>,
    pub gfx_path_last: Option<(f64, f64)>,
    pub gfx_fill_color: u32,
    pub gfx_fill_alpha: f64,
    pub gfx_line_color: u32,
    pub gfx_line_alpha: f64,
    /// Fill geometry for a timeline-placed SWF Shape/Morph symbol.
    pub shape_edges: Rc<Vec<GfxEdge>>,
    /// Set once ActionScript adds/moves this timeline object via
    /// addChild/addChildAt; it then survives timeline removal as a
    /// script-owned display list child.
    pub script_owned: bool,
    /// True while an AVM2 removeChild/removeChildAt/removeChildren is
    /// dispatching events for this child (re-entrant removals throw #2094).
    pub being_removed: bool,
    /// True when this display object came from the timeline (or the SWF root
    /// document); its `name` is immutable and setting it throws #2078.
    pub instantiated_by_timeline: bool,
    /// True once a 3D transform is in use (z/rotationX/etc. set, or
    /// `transform.matrix = null`): `transform.matrix` reads null and
    /// `transform.matrix3D` materializes a Matrix3D.
    pub has_matrix3d: bool,
    /// Explicit `InteractiveObject.tabEnabled` assignment (`None` = class default).
    pub tab_enabled: Option<bool>,
    /// `InteractiveObject.tabIndex` (`-1` = unset).
    pub tab_index: i32,
    /// `DisplayObjectContainer.tabChildren`.
    pub tab_children: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Avm2MousePick {
    Hit(ObjId),
    PropagateToParent,
    Miss,
}

impl Default for DisplayObject {
    fn default() -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            pending_placements: 0,
            name: None,
            root_self: false,
            stage: None,
            mask: None,
            drop_target: None,
            depth: 0,
            clip_depth: 0,
            meta_data: None,
            opaque_background: None,
            scroll_rect: None,
            scroll_rect_active: None,
            filters: Vec::new(),
            filters_assigned: false,
            color_xform: [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            mat_a: 1.0,
            mat_b: 0.0,
            mat_c: 0.0,
            mat_d: 1.0,
            mat_tx: 0,
            mat_ty: 0,
            scale_x: 100.0,
            scale_y: 100.0,
            rotation: 0.0,
            skew: 0.0,
            transform_cached: true,
            transform_obj: None,
            z: 0.0,
            bounds: (0.0, 0.0, 0.0, 0.0),
            autosize_lazy_bounds: None,
            bounds_valid: false,
            rect_bounds: (0.0, 0.0, 0.0, 0.0),
            rect_bounds_valid: false,
            text_pixels_rendered: std::cell::Cell::new(false),
            avm2_constructed: true,
            graphics_obj: None,
            gfx_pen_x: 0.0,
            gfx_pen_y: 0.0,
            gfx_line_width: 0.0,
            gfx_edges: Vec::new(),
            gfx_fill_active: false,
            gfx_draws: Vec::new(),
            gfx_path: Vec::new(),
            gfx_path_start: None,
            gfx_path_last: None,
            gfx_fill_color: 0,
            gfx_fill_alpha: 1.0,
            gfx_line_color: 0,
            gfx_line_alpha: 1.0,
            shape_edges: Rc::new(Vec::new()),
            script_owned: false,
            being_removed: false,
            instantiated_by_timeline: false,
            has_matrix3d: false,
            tab_enabled: None,
            tab_index: -1,
            tab_children: true,
        }
    }
}

impl DisplayObject {
    pub fn new() -> Self {
        Self::default()
    }

    /// The parent display object, if this object is currently parented.
    pub fn parent(&self) -> Option<ObjId> {
        self.parent
    }

    /// Direct children in back-to-front render order.
    pub fn children(&self) -> &[ObjId] {
        &self.children
    }

    /// Whether this object is a timeline/document root (its own `root`).
    pub fn is_root(&self) -> bool {
        self.root_self
    }

    /// The object's local affine matrix in Flash's twip/float form.
    pub fn local_matrix(&self) -> DispMat {
        DispMat {
            a: self.mat_a,
            b: self.mat_b,
            c: self.mat_c,
            d: self.mat_d,
            tx: self.mat_tx,
            ty: self.mat_ty,
        }
    }

    /// Replace the local affine matrix and invalidate derived scale/rotation.
    pub fn set_local_matrix(&mut self, matrix: DispMat) {
        self.mat_a = matrix.a;
        self.mat_b = matrix.b;
        self.mat_c = matrix.c;
        self.mat_d = matrix.d;
        self.mat_tx = matrix.tx;
        self.mat_ty = matrix.ty;
        self.transform_cached = false;
    }

    /// Append `child` to the child list unless it is already present.
    pub fn link_child(&mut self, child: ObjId) {
        if !self.children.contains(&child) {
            self.children.push(child);
        }
    }

    /// Remove `child` from the child list, returning whether it was present.
    pub fn unlink_child(&mut self, child: ObjId) -> bool {
        if let Some(index) = self.children.iter().position(|c| *c == child) {
            self.children.remove(index);
            true
        } else {
            false
        }
    }

    /// Whether this object directly contains `child`.
    pub fn has_child(&self, child: ObjId) -> bool {
        self.children.contains(&child)
    }

    /// Drawing commands visible to renderers.  Flash keeps a fill active
    /// across drawing primitives until endFill/beginFill; a shape added to the
    /// stage without an explicit endFill still renders.  Include the pending
    /// fill subpath so CPU and GPU renderers see it before it is committed.
    pub fn renderer_draws(&self) -> Vec<GfxDraw> {
        if !self.gfx_fill_active || self.gfx_path.is_empty() {
            return self.gfx_draws.clone();
        }
        let mut edges = self.gfx_path.clone();
        if let (Some(start), Some(last)) = (self.gfx_path_start, self.gfx_path_last) {
            if (last.0 - start.0).abs() > 1e-6 || (last.1 - start.1).abs() > 1e-6 {
                edges.push(GfxEdge::Line {
                    x0: last.0,
                    y0: last.1,
                    x1: start.0,
                    y1: start.1,
                });
            }
        }
        let mut draws = self.gfx_draws.clone();
        draws.push(GfxDraw::Fill {
            color: self.gfx_fill_color,
            alpha: self.gfx_fill_alpha,
            edges,
        });
        draws
    }
}

impl Heap {
    /// Canonical read accessor for an AVM2 display object's unified base.
    pub fn display_object(&self, id: ObjId) -> Option<&DisplayObject> {
        self.get(id).and_then(|object| object.display.as_ref())
    }

    /// Canonical mutable accessor for an AVM2 display object's unified base.
    pub fn display_object_mut(&mut self, id: ObjId) -> Option<&mut DisplayObject> {
        self.get_mut(id).and_then(|object| object.display.as_mut())
    }
}
