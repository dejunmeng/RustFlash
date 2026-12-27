impl Avm2 {
    fn display_simple_button_state(&self, id: ObjId) -> Option<ObjId> {
        for name in ["hitTestState", "downState", "overState", "upState"] {
            if let Some(Value::Object(state)) = self.heap.lookup(id, name) {
                if self.object_is_display(state) {
                    return Some(state);
                }
            }
        }
        None
    }

    fn display_simple_button_hit(&self, id: ObjId, gx: f64, gy: f64) -> bool {
        let Some(shape) = self.display_simple_button_state(id) else {
            return false;
        };
        let Some(shape_state) = self.heap.display_object(shape).cloned() else {
            return false;
        };
        let matrix = match self.display_parent_of(shape) {
            Some(parent) if parent == id => self.display_global_matrix(shape),
            None => self.display_global_matrix(id).mul(&self.display_global_matrix(shape)),
            _ => self.display_global_matrix(shape),
        };
        let Some(inv) = matrix.inverted() else {
            return false;
        };
        let (lx, ly) = inv.apply(gx, gy);
        self.display_own_geom_hit_local(shape, &shape_state, lx, ly)
    }

    fn display_clip_depth_of(&self, id: ObjId) -> i32 {
        self.heap.display_object(id)
            .map(|d| d.clip_depth)
            .unwrap_or(0)
    }

    fn display_depth_of(&self, id: ObjId) -> i32 {
        self.heap.display_object(id)
            .map(|d| d.depth)
            .unwrap_or(0)
    }

    /// Hit test a SWF clip layer. Clip layers use shape semantics rather than
    /// interactive-object semantics: invisible objects and property masks are
    /// skipped, while nested clip-depth ranges are honored.
    fn display_clip_shape_hit(&self, id: ObjId, gx: f64, gy: f64, depth: u32) -> bool {
        if depth > 64 {
            return false;
        }
        let Some(state) = self.heap.display_object(id).cloned() else {
            return false;
        };
        if !self.display_visible_of(id) || self.display_is_mask_object(id) {
            return false;
        }
        if let Some(mask) = state.mask {
            if !self.display_hit_test_shape_depth(mask, gx, gy, depth + 1) {
                return false;
            }
        }
        let children = state.children.clone();
        let mut active_clip_depth = 0;
        for &child in &children {
            let child_clip_depth = self.display_clip_depth_of(child);
            if child_clip_depth > 0 {
                if self.display_clip_shape_hit(child, gx, gy, depth + 1) {
                    active_clip_depth = 0;
                } else {
                    active_clip_depth = child_clip_depth;
                }
            } else if self.display_depth_of(child) >= active_clip_depth
                && self.display_clip_shape_hit(child, gx, gy, depth + 1)
            {
                return true;
            }
        }
        self.display_own_geom_hit(id, &state, gx, gy)
    }

    /// Ruffle's AVM2 mouse pick: interactive children are considered before
    /// non-interactive children, with depth reversed within each group.
    fn display_mouse_pick(
        &self,
        id: ObjId,
        gx: f64,
        gy: f64,
        depth: u32,
    ) -> Avm2MousePick {
        if depth > 64 {
            return Avm2MousePick::Miss;
        }
        let Some(state) = self.heap.display_object(id).cloned() else {
            return Avm2MousePick::Miss;
        };
        if Some(id) != self.stage_obj
            && (self.display_is_mask_object(id) || !self.display_visible_of(id))
        {
            return Avm2MousePick::Miss;
        }
        if let Some(mask) = state.mask {
            if !self.display_hit_test_shape(mask, gx, gy) {
                return Avm2MousePick::Miss;
            }
        }
        if !self.display_global_in_scroll_rect(id, &state, gx, gy) {
            return Avm2MousePick::Miss;
        }
        if self.object_is_simple_button(id) && self.display_simple_button_state(id).is_some() {
            return if self.display_mouse_enabled(id)
                && !self.display_is_root_target(id)
                && self.display_simple_button_hit(id, gx, gy)
            {
                Avm2MousePick::Hit(id)
            } else {
                Avm2MousePick::Miss
            };
        }
        let children = state.children.clone();
        // PlaceObject clip-depth ranges use the placement depth, not merely
        // the child's position in the render list. Keep the layers in
        // front-to-back order, as Ruffle does.
        let mut clip_layers: Vec<(ObjId, i32, i32)> = children
            .iter()
            .rev()
            .filter_map(|&child| {
                let clip_depth = self.display_clip_depth_of(child);
                (clip_depth > 0).then(|| {
                    (child, self.display_depth_of(child) + 1, clip_depth)
                })
            })
            .collect();
        let mut clip_layer_index = 0usize;
        let mut propagate = None;
        for interactive_pass in [true, false] {
            for &child in children.iter().rev() {
                if self.object_is_interactive(child) != interactive_pass
                    || self.display_is_mask_object(child)
                    || self.display_clip_depth_of(child) > 0
                {
                    continue;
                }
                let mut result = if interactive_pass {
                    self.display_mouse_pick(child, gx, gy, depth + 1)
                } else if self.display_mouse_shape_hit(child, gx, gy, depth + 1) {
                    if self.object_is_text_like(child) {
                        // Ruffle EditText::mouse_pick_avm2: a hit text takes
                        // the click when it is mouse-enabled and either
                        // selectable, linked, or not static; otherwise the
                        // pick propagates to the parent (mouse_pick_text).
                        let accepts = self.display_mouse_enabled(child)
                            && (self
                                .heap
                                .lookup(child, "selectable")
                                .map(|v| v.as_bool())
                                .unwrap_or(true)
                                || self
                                    .heap
                                    .lookup(child, "is_link")
                                    .map(|v| v.as_bool())
                                    .unwrap_or(false)
                                || !self
                                    .heap
                                    .lookup(child, "was_static")
                                    .map(|v| v.as_bool())
                                    .unwrap_or(false));
                        if accepts {
                            Avm2MousePick::Hit(child)
                        } else {
                            Avm2MousePick::PropagateToParent
                        }
                    } else if self.display_mouse_enabled(id) {
                        Avm2MousePick::Hit(id)
                    } else {
                        Avm2MousePick::PropagateToParent
                    }
                } else {
                    Avm2MousePick::Miss
                };

                let child_depth = self.display_depth_of(child);
                while clip_layer_index < clip_layers.len() {
                    let (clip, start, end) = clip_layers[clip_layer_index];
                    if start > child_depth {
                        clip_layer_index += 1;
                        continue;
                    }
                    if (start..=end).contains(&child_depth)
                        && !self.display_clip_shape_hit(clip, gx, gy, 0)
                    {
                        result = Avm2MousePick::Miss;
                    }
                    break;
                }

                if !interactive_pass && !matches!(result, Avm2MousePick::Miss) {
                    return if self.display_is_root_target(id) {
                        // A loaded root is not itself a mouse target, but its
                        // non-interactive shapes must still propagate the hit
                        // to the Loader (or the next enabled ancestor).
                        Avm2MousePick::PropagateToParent
                    } else if matches!(result, Avm2MousePick::PropagateToParent) {
                        // A text that declines the click propagates it to this
                        // container (Ruffle EditText::mouse_pick_avm2).
                        self.combine_mouse_pick(id, result)
                    } else {
                        result
                    };
                }
                match result {
                    Avm2MousePick::Hit(_) => {
                        return self.combine_mouse_pick(id, result);
                    }
                    Avm2MousePick::PropagateToParent => propagate = Some(result),
                    Avm2MousePick::Miss => {}
                }
            }
        }
        if let Some(result) = propagate {
            return self.combine_mouse_pick(id, result);
        }
        if self.object_is_interactive(id) && self.display_own_geom_hit(id, &state, gx, gy) {
            let accepts_mouse = if self.object_is_text_field(id) {
                self.display_text_accepts_mouse_pick(id)
            } else {
                self.display_mouse_enabled(id)
            };
            return if accepts_mouse && !self.display_is_root_target(id) {
                Avm2MousePick::Hit(id)
            } else {
                Avm2MousePick::PropagateToParent
            };
        }
        Avm2MousePick::Miss
    }

    fn mouse_target_at(&self, x: f64, y: f64) -> Option<ObjId> {
        let stage = self.stage_obj?;
        if (self.stage_w > 0.0 && (x < 0.0 || x > self.stage_w))
            || (self.stage_h > 0.0 && (y < 0.0 || y > self.stage_h))
        {
            return None;
        }
        let target = match self.display_mouse_pick(stage, x, y, 0) {
            Avm2MousePick::Hit(id) => Some(id),
            _ => Some(stage),
        };
        if std::env::var("RUSTFLASH_DEBUG_AVM2").is_ok() {
            for id in self.heap.ids() {
                if let Some(state) = self.heap.display_object(id).cloned() {
                    let own = self.display_own_geom_hit(id, &state, x, y);
                    let hit = self.display_hit_test_shape(id, x, y);
                    eprintln!(
                        "obj {} parent={:?} mask={:?} visible={} gfx={} shape={} own={} hit={}",
                        id.0,
                        state.parent.map(|p| p.0),
                        state.mask.map(|m| m.0),
                        self.display_visible_of(id),
                        state.gfx_edges.len(),
                        state.shape_edges.len(),
                        own,
                        hit
                    );
                }
            }
            let mut hits = Vec::new();
            self.display_objects_under_point(stage, x, y, &mut hits);
            let describe = |id: ObjId| {
                let name = self.heap.display_object(id)
                    .and_then(|d| d.name.as_deref())
                    .unwrap_or("?");
                let class = self
                    .class_idx_for_instance(id)
                    .map(|ci| self.classes[ci].name.to_string())
                    .unwrap_or_else(|| "?".to_string());
                format!("{class}:{name}@{}", id.0)
            };
            eprintln!(
                "mouse ({x},{y}) target={:?} hits={:?}",
                target.map(describe),
                hits.into_iter().map(describe).collect::<Vec<_>>()
            );
        }
        target
    }

    pub fn display_global_matrix(&self, id: ObjId) -> DispMat {
        self.display_global_matrix_ex(id, true)
    }

    fn display_global_matrix_ex(&self, id: ObjId, include_own_scroll: bool) -> DispMat {
        let mut acc = DispMat::IDENTITY;
        let mut first = true;
        let mut cur = Some(id);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(oid) = cur else { break };
            if !self.object_is_display(oid) {
                break;
            }
            let scroll_t = if first && !include_own_scroll {
                None
            } else {
                self.heap.display_object(oid)
                    .and_then(|d| d.scroll_rect_active)
                    .map(|(x, y, _, _)| DispMat {
                        a: 1.0,
                        b: 0.0,
                        c: 0.0,
                        d: 1.0,
                        tx: -rf_round_to_i32(x as f32 * 20.0),
                        ty: -rf_round_to_i32(y as f32 * 20.0),
                    })
            };
            if first {
                acc = self.display_local_matrix(oid);
                if let Some(t) = scroll_t {
                    acc = acc.mul(&t);
                }
            } else {
                if let Some(t) = scroll_t {
                    acc = t.mul(&acc);
                }
                acc = self.display_local_matrix(oid).mul(&acc);
            }
            first = false;
            cur = self.display_parent_of(oid);
        }
        acc
    }

    fn display_is_descendant_of_stage(&self, id: ObjId) -> bool {
        let mut cur = self.display_parent_of(id);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if Some(c) == self.stage_obj {
                return true;
            }
            cur = self.display_parent_of(c);
        }
        false
    }

    fn stage_quality_scale(&self) -> f32 {
        match self.stage_quality.as_str() {
            "low" => 20.0,
            "medium" => 10.0,
            "16x16" | "16x16linear" => 1.25,
            "8x8" | "8x8linear" => 2.5,
            _ => 5.0,
        }
    }

    /// Promote pending `scrollRect` values into the active transform on render.
    pub fn apply_pending_scroll_rects(&mut self) {
        for i in 0..self.heap.len() {
            let id = ObjId(i as u32);
            if let Some(d) = self.heap.display_object_mut(id) {
                if d.scroll_rect_active != d.scroll_rect {
                    d.scroll_rect_active = d.scroll_rect;
                }
            }
        }
    }

    fn new_point_value(&mut self, x: f64, y: f64) -> Value {
        let proto = self.class_proto_obj("Point");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        self.heap.set_prop(id, Rc::from("x"), Value::Number(x));
        self.heap.set_prop(id, Rc::from("y"), Value::Number(y));
        Value::Object(id)
    }

    fn point_xy(&self, v: &Value) -> Option<(f64, f64)> {
        let Value::Object(id) = v else { return None };
        let x = self.heap.lookup(*id, "x")?.as_number();
        let y = self.heap.lookup(*id, "y")?.as_number();
        Some((x, y))
    }

    fn new_rect_value(&mut self, x: f64, y: f64, w: f64, h: f64) -> Value {
        let proto = self.class_proto_obj("Rectangle");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        self.heap.set_prop(id, Rc::from("x"), Value::Number(x));
        self.heap.set_prop(id, Rc::from("y"), Value::Number(y));
        self.heap.set_prop(id, Rc::from("width"), Value::Number(w));
        self.heap.set_prop(id, Rc::from("height"), Value::Number(h));
        Value::Object(id)
    }

    fn display_own_bounds(&self, id: ObjId) -> (f64, f64, f64, f64) {
        self.display_own_bounds_mode(id, true)
    }

    fn display_text_field_bounds(&self, id: ObjId) -> (f64, f64, f64, f64) {
        self.heap.display_object(id)
            .map(|d| {
                if d.bounds_valid {
                    d.bounds
                } else {
                    (0.0, 0.0, 100.0, 100.0)
                }
            })
            .unwrap_or((0.0, 0.0, 100.0, 100.0))
    }

    /// Local `(x, y, w, h)` bounds of a Bitmap display object's pixel data.
    fn bitmap_local_bounds(&self, id: ObjId) -> Option<(f64, f64, f64, f64)> {
        self.heap
            .get(id)
            .and_then(|o| o.bitmap.as_ref())
            .and_then(|b| b.bitmap_data.map(|_| (b.width as f64, b.height as f64)))
            .map(|(w, h)| (0.0, 0.0, w, h))
    }

    /// Width/height of a BitmapData object, or 0x0 when disposed.
    fn bitmap_data_dims(&self, did: ObjId) -> (u32, u32) {
        self.heap
            .get(did)
            .and_then(|o| o.bitmap_data.as_ref())
            .map(|bd| (bd.width().unwrap_or(0), bd.height().unwrap_or(0)))
            .unwrap_or((0, 0))
    }

    fn display_own_bounds_mode(&self, id: ObjId, with_strokes: bool) -> (f64, f64, f64, f64) {
        match self.display_bounds_recursive_local(id, with_strokes, 0) {
            Some((x0, y0, x1, y1)) => (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)),
            None => (0.0, 0.0, 0.0, 0.0),
        }
    }

    /// Local bounding box of `id` including descendants, as `(x0, y0, x1, y1)`.
    fn display_bounds_recursive_local(
        &self,
        id: ObjId,
        with_strokes: bool,
        depth: usize,
    ) -> Option<(f64, f64, f64, f64)> {
        if depth > 64 {
            return None;
        }
        if Some(id) == self.stage_obj {
            if let Some(root) = self.root_obj {
                if root != id {
                    return self.display_bounds_recursive_local(root, with_strokes, depth + 1);
                }
            }
        }
        let state = self.heap.display_object(id)?;
        let mut acc: Option<(f64, f64, f64, f64)> = None;
        let own = self.bitmap_local_bounds(id).or(match (with_strokes, state.bounds_valid, state.rect_bounds_valid) {
            (true, true, _) => Some(state.bounds),
            (false, _, true) => Some(state.rect_bounds),
            _ => None,
        });
        if let Some((x, y, w, h)) = own {
            acc = Some((x, y, x + w, y + h));
        }
        let children = state.children.clone();
        for child in children {
            let Some((cx0, cy0, cx1, cy1)) =
                self.display_bounds_recursive_local(child, with_strokes, depth + 1)
            else {
                continue;
            };
            let m = self.display_local_matrix(child);
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            let identity = m.a == 1.0
                && m.b == 0.0
                && m.c == 0.0
                && m.d == 1.0
                && m.tx == 0
                && m.ty == 0;
            if identity {
                min_x = cx0;
                min_y = cy0;
                max_x = cx1;
                max_y = cy1;
            } else {
                for (px, py) in [(cx0, cy0), (cx1, cy0), (cx0, cy1), (cx1, cy1)] {
                    let (tx, ty) = m.apply(px, py);
                    min_x = min_x.min(tx);
                    min_y = min_y.min(ty);
                    max_x = max_x.max(tx);
                    max_y = max_y.max(ty);
                }
            }
            if !min_x.is_finite() {
                continue;
            }
            acc = Some(match acc {
                Some((ax0, ay0, ax1, ay1)) => (
                    ax0.min(min_x),
                    ay0.min(min_y),
                    ax1.max(max_x),
                    ay1.max(max_y),
                ),
                None => (min_x, min_y, max_x, max_y),
            });
        }
        acc
    }

    /// Stage-space bounding box of `id` and its descendants (mirrors Ruffle
    /// `DisplayObject::world_bounds`). Each node's local bounds (or active
    /// scrollRect viewport) are transformed by the cumulative matrix and
    /// unioned into an axis-aligned box.
    fn display_world_bounds_mode(&self, id: ObjId, with_strokes: bool) -> (f64, f64, f64, f64) {
        let m = self.display_global_matrix_ex(id, false);
        match self.display_world_bounds_recursive(id, &m, with_strokes, 0) {
            Some((x0, y0, x1, y1)) => (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)),
            None => (0.0, 0.0, 0.0, 0.0),
        }
    }

    fn display_world_bounds_recursive(
        &self,
        id: ObjId,
        matrix: &DispMat,
        with_strokes: bool,
        depth: usize,
    ) -> Option<(f64, f64, f64, f64)> {
        if depth > 64 {
            return None;
        }
        let state = self.heap.display_object(id)?;
        let transform_rect = |x: f64, y: f64, w: f64, h: f64| -> Option<(f64, f64, f64, f64)> {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for (px, py) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                let (tx, ty) = matrix.apply(px, py);
                min_x = min_x.min(tx);
                min_y = min_y.min(ty);
                max_x = max_x.max(tx);
                max_y = max_y.max(ty);
            }
            if min_x.is_finite() && min_y.is_finite() && max_x.is_finite() && max_y.is_finite() {
                Some((min_x, min_y, max_x, max_y))
            } else {
                None
            }
        };
        // A scrollRect completely overrides an object's bounds and can even
        // grow the box beyond the actual content (Ruffle bounds_with_transform).
        if let Some((_, _, rw, rh)) = state.scroll_rect_active {
            return transform_rect(0.0, 0.0, rw, rh);
        }
        let mut acc: Option<(f64, f64, f64, f64)> = None;
        let own = self.bitmap_local_bounds(id).or(match (
            with_strokes,
            state.bounds_valid,
            state.rect_bounds_valid,
        ) {
            (true, true, _) => Some(state.bounds),
            (false, _, true) => Some(state.rect_bounds),
            _ => None,
        });
        if let Some((x, y, w, h)) = own {
            if let Some(r) = transform_rect(x, y, w, h) {
                acc = Some(r);
            }
        }
        let children = state.children.clone();
        for child in children {
            let child_matrix = matrix.mul(&self.display_local_matrix(child));
            if let Some(c) = self.display_world_bounds_recursive(
                child,
                &child_matrix,
                with_strokes,
                depth + 1,
            ) {
                acc = Some(match acc {
                    Some((ax0, ay0, ax1, ay1)) => (
                        ax0.min(c.0),
                        ay0.min(c.1),
                        ax1.max(c.2),
                        ay1.max(c.3),
                    ),
                    None => c,
                });
            }
        }
        acc
    }

    fn display_graphics_obj(&mut self, id: ObjId) -> ObjId {
        if let Some(existing) = self.heap.display_object(id)
            .and_then(|d| d.graphics_obj)
        {
            return existing;
        }
        let proto = self.class_proto_obj("Graphics");
        let gobj = self.heap.allocate(ScriptObject {
            prototype: proto,
            graphics_of: Some(id),
            ..Default::default()
        });
        if let Some(o) = self.heap.get_mut(id) {
            if let Some(d) = o.display.as_mut() {
                d.graphics_obj = Some(gobj);
            }
        }
        gobj
    }

    fn graphics_extend_rect(
        &mut self,
        owner: ObjId,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
    ) {
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            return;
        }
        let (min_x, max_x, min_y, max_y) = if x0 <= x1 {
            (x0, x1, y0.min(y1), y0.max(y1))
        } else {
            (x1, x0, y0.min(y1), y0.max(y1))
        };
        let (min_y, max_y) = (min_y, max_y);
        let Some(state) = self.heap.display_object_mut(owner) else {
            return;
        };
        let union = |old: (f64, f64, f64, f64), valid: bool, r: (f64, f64, f64, f64)| {
            if !valid {
                r
            } else {
                let a_x0 = old.0;
                let a_y0 = old.1;
                let a_x1 = old.0 + old.2;
                let a_y1 = old.1 + old.3;
                let nx0 = a_x0.min(r.0);
                let ny0 = a_y0.min(r.1);
                let nx1 = a_x1.max(r.0 + r.2);
                let ny1 = a_y1.max(r.1 + r.3);
                (nx0, ny0, (nx1 - nx0).max(0.0), (ny1 - ny0).max(0.0))
            }
        };
        let raw = (min_x, min_y, max_x - min_x, max_y - min_y);
        state.rect_bounds = union(state.rect_bounds, state.rect_bounds_valid, raw);
        state.rect_bounds_valid = true;
        let half = state.gfx_line_width.max(0.0) / 2.0;
        let stroked = (
            min_x - half,
            min_y - half,
            (max_x - min_x) + half * 2.0,
            (max_y - min_y) + half * 2.0,
        );
        state.bounds = union(state.bounds, state.bounds_valid, stroked);
        state.bounds_valid = true;
    }

    fn new_bytearray_value(&mut self, bytes: Vec<u8>) -> Value {
        let proto = self.class_proto_obj("ByteArray");
        let enc = self
            .class_by_name
            .get("ByteArray")
            .copied()
            .and_then(|ci| self.heap.lookup(self.classes[ci].class_obj, "defaultObjectEncoding"))
            .map(|v| v.as_uint32())
            .unwrap_or(3);
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            bytearray: Some(crate::avm2_bytearray::ByteArrayData {
                position: bytes.len(),
                bytes,
                endian: crate::avm2_bytearray::Endian::BigEndian,
                object_encoding: enc,
            }),
            ..Default::default()
        });
        Value::Object(id)
    }

    fn bitmapdata_err(&mut self, e: crate::avm2_bitmapdata::BitmapDataError, offset: usize) -> Avm2Error {
        use crate::avm2_bitmapdata::BitmapDataError as E;
        let (kind, msg, code) = match &e {
            E::InvalidBitmapData => ("ArgumentError", "Error #2015: Invalid BitmapData.".to_string(), 2015),
            E::InvalidChannel(v) => (
                "ArgumentError",
                format!("Error #2004: Invalid channel mask {v}."),
                2004,
            ),
            E::InvalidThresholdOperation(_) => (
                "ArgumentError",
                "Error #2005: Parameter 0 is of the incorrect type. Should be type Operation."
                    .to_string(),
                2005,
            ),
            E::IndexOutOfBounds => (
                "RangeError",
                "Error #2006: The supplied index is out of bounds.".to_string(),
                2006,
            ),
            E::InvalidBlendMode(v) => (
                "ArgumentError",
                format!("Error #2004: Invalid blend mode \"{v}\"."),
                2004,
            ),
            E::InvalidPixelSnapping(v) => (
                "ArgumentError",
                format!("Error #2004: Invalid pixel snapping \"{v}\"."),
                2004,
            ),
        };
        let err = self.new_error_obj(kind, &msg, code);
        Avm2Error::Threw { value: err, offset }
    }

    fn bd_rect_arg(&self, args: &[Value], i: usize) -> crate::avm2_bitmapdata::Rect {
        if let Some(Value::Object(id)) = args.get(i) {
            let n = |k: &str| {
                self.heap
                    .lookup(*id, k)
                    .map(|v| v.as_number())
                    .unwrap_or(0.0)
            };
            crate::avm2_bitmapdata::Rect::new(n("x"), n("y"), n("width"), n("height"))
        } else {
            crate::avm2_bitmapdata::Rect::new(0.0, 0.0, 0.0, 0.0)
        }
    }

    fn bd_point_arg(&self, args: &[Value], i: usize) -> crate::avm2_bitmapdata::Point {
        if let Some(Value::Object(id)) = args.get(i) {
            let n = |k: &str| {
                self.heap
                    .lookup(*id, k)
                    .map(|v| v.as_number())
                    .unwrap_or(0.0)
            };
            crate::avm2_bitmapdata::Point::new(n("x"), n("y"))
        } else {
            crate::avm2_bitmapdata::Point::new(0.0, 0.0)
        }
    }

    fn bd_matrix_arg(&self, args: &[Value], i: usize) -> crate::avm2_bitmapdata::AffineMatrix {
        if let Some(Value::Object(id)) = args.get(i) {
            let n = |k: &str, d: f64| {
                self.heap
                    .lookup(*id, k)
                    .map(|v| v.as_number())
                    .unwrap_or(d)
            };
            crate::avm2_bitmapdata::AffineMatrix::new(
                n("a", 1.0),
                n("b", 0.0),
                n("c", 0.0),
                n("d", 1.0),
                n("tx", 0.0),
                n("ty", 0.0),
            )
        } else {
            crate::avm2_bitmapdata::AffineMatrix::default()
        }
    }

    fn bd_ct_arg(
        &self,
        args: &[Value],
        i: usize,
    ) -> Option<crate::avm2_bitmapdata::ColorTransformParams> {
        let Some(Value::Object(id)) = args.get(i) else {
            return None;
        };
        let g = |k: &str, d: f64| {
            self.heap
                .lookup(*id, k)
                .map(|v| v.as_number())
                .unwrap_or(d)
        };
        Some(crate::avm2_bitmapdata::ColorTransformParams::new(
            g("redMultiplier", 1.0),
            g("greenMultiplier", 1.0),
            g("blueMultiplier", 1.0),
            g("alphaMultiplier", 1.0),
            g("redOffset", 0.0),
            g("greenOffset", 0.0),
            g("blueOffset", 0.0),
            g("alphaOffset", 0.0),
        ))
    }

    /// Concrete bitmap filter class name for an AVM2 filter object.
    fn filter_kind_name(&self, obj: ObjId) -> Option<&'static str> {
        let ci = self.class_idx_for_instance(obj)?;
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let c = cur?;
            let kind = match &*self.classes[c].name {
                "BevelFilter" => Some("BevelFilter"),
                "BlurFilter" => Some("BlurFilter"),
                "ColorMatrixFilter" => Some("ColorMatrixFilter"),
                "ConvolutionFilter" => Some("ConvolutionFilter"),
                "DisplacementMapFilter" => Some("DisplacementMapFilter"),
                "DropShadowFilter" => Some("DropShadowFilter"),
                "GlowFilter" => Some("GlowFilter"),
                "GradientBevelFilter" => Some("GradientBevelFilter"),
                "GradientGlowFilter" => Some("GradientGlowFilter"),
                "ShaderFilter" => Some("ShaderFilter"),
                _ => None,
            };
            if kind.is_some() {
                return kind;
            }
            cur = self.classes[c].super_idx;
        }
        None
    }

    fn premul_for_storage(px: u32, transparent: bool) -> u32 {
        let a = if transparent { (px >> 24) & 0xFF } else { 0xFF };
        let f = |c: u32| (c * a + 127) / 255;
        (a << 24) | (f((px >> 16) & 0xFF) << 16) | (f((px >> 8) & 0xFF) << 8) | f(px & 0xFF)
    }

    fn bd_of_arg(&self, args: &[Value], i: usize) -> Option<crate::avm2_bitmapdata::BitmapData> {
        match args.get(i) {
            Some(Value::Object(id)) => self.heap.get(*id).and_then(|o| o.bitmap_data.clone()),
            _ => None,
        }
    }

    fn bd_arg_obj(&mut self, args: &[Value], i: usize, name: &str, offset: usize) -> Result<ObjId, Avm2Error> {
        match args.get(i) {
            Some(Value::Object(id)) => Ok(*id),
            _ => {
                let msg = format!("Error #2007: Parameter {name} must be non-null.");
                let err = self.new_error_obj("TypeError", &msg, 2007);
                Err(Avm2Error::Threw { value: err, offset })
            }
        }
    }

    fn bd_alive(&mut self, bd: &crate::avm2_bitmapdata::BitmapData, offset: usize) -> Result<(), Avm2Error> {
        if let Err(e) = bd.width() {
            return Err(self.bitmapdata_err(e, offset));
        }
        Ok(())
    }

    fn bitmapdata_draw_common(
        &mut self,
        id: ObjId,
        bd: crate::avm2_bitmapdata::BitmapData,
        args: &[Value],
        offset: usize,
        with_quality: bool,
    ) -> Result<Value, Avm2Error> {
        use crate::avm2_bitmapdata::BlendMode;
        let matrix = self.bd_matrix_arg(args, 1);
        let color_transform = self.bd_ct_arg(args, 2);
        let mut blend = BlendMode::Normal;
        if let Some(v) = args.get(3) {
            if !matches!(v, Value::Undefined | Value::Null) {
                let s = self.value_to_string(v);
                let canonical = matches!(
                    s.as_str(),
                    "normal"
                        | "layer"
                        | "multiply"
                        | "screen"
                        | "lighten"
                        | "darken"
                        | "difference"
                        | "add"
                        | "subtract"
                        | "invert"
                        | "alpha"
                        | "erase"
                        | "overlay"
                        | "hardlight"
                );
                if !canonical {
                    let err = self.new_error_obj(
                        "ArgumentError",
                        "Error #2008: Parameter blendMode must be one of the accepted values.",
                        2008,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                blend = BlendMode::parse(&s).unwrap_or(BlendMode::Normal);
            }
        }
        let clip_rect = match args.get(4) {
            Some(Value::Object(_)) => Some(self.bd_rect_arg(args, 4)),
            _ => None,
        };
        let source_id = self.bd_arg_obj(args, 0, "source", offset)?;
        let bitmap_field = self
            .heap
            .get(source_id)
            .and_then(|o| o.bitmap.as_ref().map(|b| b.bitmap_data));
        let (is_display, src_data) = if let Some(inner) = bitmap_field {
            let d = inner.and_then(|did| {
                self.heap
                    .get(did)
                    .and_then(|o| o.bitmap_data.clone())
            });
            (true, d)
        } else {
            let d = self
                .heap
                .get(source_id)
                .and_then(|o| o.bitmap_data.clone());
            (false, d)
        };
        if with_quality {
            if let Some(v) = args.get(6) {
                if !matches!(v, Value::Undefined | Value::Null) {
                    let q = self.value_to_string(v);
                    if !matches!(
                        q.as_str(),
                        "low" | "medium" | "high" | "best" | "8x8" | "8x8linear" | "16x16" | "16x16linear"
                    ) {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2004: One of the parameters is invalid.",
                            2004,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
            }
        } else {
            self.bd_alive(&bd, offset)?;
        }
        let Some(src) = src_data else {
            return Ok(Value::Undefined);
        };
        let mut nb = bd;
        let res = if is_display {
            nb.draw_bitmap_display(
                &src,
                &matrix,
                color_transform.as_ref(),
                blend,
                clip_rect.as_ref(),
            )
        } else {
            nb.draw(
                &src,
                &matrix,
                color_transform.as_ref(),
                blend,
                clip_rect.as_ref(),
            )
        };
        if let Err(e) = res {
            return Err(self.bitmapdata_err(e, offset));
        }
        if let Some(o) = self.heap.get_mut(id) {
            o.bitmap_data = Some(nb);
        }
        Ok(Value::Undefined)
    }

}
