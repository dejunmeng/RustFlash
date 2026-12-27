#[derive(Clone, Copy, PartialEq, Eq)]
enum FocusReason {
    Programmatic,
    Mouse,
    Key,
}

impl Avm2 {
    fn display_text_editable(&self, id: ObjId) -> bool {
        if !self.object_is_text_field(id) {
            return false;
        }
        let input_type = self
            .text_field_simple_prop(id, "type")
            .map(|v| self.value_to_string(&v))
            .unwrap_or_else(|| "dynamic".to_string());
        let was_static = self
            .heap
            .lookup(id, "was_static")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        input_type == "input"
            && !self
                .heap
                .lookup(id, "read_only")
                .map(|value| value.as_bool())
                .unwrap_or(was_static)
    }

    fn display_tab_enabled_default(&self, id: ObjId) -> bool {
        if self.object_is_text_field(id) {
            self.display_text_editable(id)
        } else if self.object_is_simple_button(id) {
            true
        } else {
            self.heap
                .lookup(id, "buttonMode")
                .map(|v| v.as_bool())
                .unwrap_or(false)
        }
    }

    fn display_error_class_name(&self, id: ObjId) -> String {
        let mut name = self
            .class_idx_for_instance(id)
            .map(|ci| self.class_display_name(ci))
            .unwrap_or_else(|| "Object".to_string());
        if !name.contains("::") && !name.contains('.') {
            name = qualify_builtin_class_name(&name);
        }
        name.replace("::", ".")
    }

    fn display_tab_enabled(&self, id: ObjId) -> bool {
        if self.display_is_root_target(id) || !self.object_is_interactive(id) {
            return false;
        }
        if self.object_is_text_field(id) && !self.display_text_editable(id) {
            return false;
        }
        self.heap.display_object(id)
            .and_then(|d| d.tab_enabled)
            .unwrap_or_else(|| self.display_tab_enabled_default(id))
    }

    fn display_focusable_by_mouse(&self, id: ObjId) -> bool {
        if self.display_is_root_target(id) || !self.object_is_interactive(id) {
            return false;
        }
        // AVM2 text fields can receive pointer focus even when they are not
        // tabbable; other interactive objects follow tabEnabled.
        if self.object_is_text_field(id) {
            return true;
        }
        self.display_tab_enabled(id)
    }

    fn dispatch_focus_event(
        &mut self,
        ty: &str,
        target: ObjId,
        related: Option<ObjId>,
        key_code: i32,
        cancelable: bool,
    ) -> Result<bool, Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(true);
        };
        let related_value = related.map(Value::Object).unwrap_or(Value::Null);
        let extra = [
            ("relatedObject", related_value),
            ("shiftKey", Value::Bool(self.key_shift)),
            ("keyCode", Value::Number(key_code as f64)),
            ("direction", Value::String(Rc::from("none"))),
        ];
        self.dispatch_bare_event_class(
            &abc,
            target,
            "FocusEvent",
            ty,
            true,
            cancelable,
            &extra,
        )
    }

    fn dispatch_focus_change(
        &mut self,
        ty: &str,
        old: Option<ObjId>,
        new: Option<ObjId>,
        key_code: i32,
    ) -> Result<bool, Avm2Error> {
        // The change event is dispatched on the old focus, or on Stage when
        // there was no old focus. Its relatedObject is the proposed new focus.
        let target = old.or(self.stage_obj);
        let Some(target) = target else { return Ok(true) };
        self.dispatch_focus_event(ty, target, new, key_code, true)
    }

    fn apply_focus_change(
        &mut self,
        old: Option<ObjId>,
        new: Option<ObjId>,
    ) -> Result<(), Avm2Error> {
        if old == new {
            return Ok(());
        }
        // Flash exposes the new focus while focusOut/focusIn handlers run.
        self.focus_target = new;
        if let Some(old) = old {
            self.dispatch_focus_event("focusOut", old, new, 0, false)?;
        }
        if let Some(new) = new {
            self.dispatch_focus_event("focusIn", new, old, 0, false)?;
        }
        Ok(())
    }

    fn set_focus_with_reason(
        &mut self,
        new: Option<ObjId>,
        reason: FocusReason,
        key_code: i32,
    ) -> Result<bool, Avm2Error> {
        let old = self.focus_target;
        if reason == FocusReason::Mouse && old == new {
            return Ok(true);
        }
        if reason != FocusReason::Programmatic {
            let ty = if reason == FocusReason::Mouse {
                "mouseFocusChange"
            } else {
                "keyFocusChange"
            };
            if !self.dispatch_focus_change(ty, old, new, key_code)? {
                return Ok(false);
            }
        }
        let actual_new = if reason == FocusReason::Mouse {
            new.filter(|id| self.display_focusable_by_mouse(*id))
        } else {
            new
        };
        self.apply_focus_change(old, actual_new)?;
        if actual_new.is_none() {
            self.flush_ime_pending()?;
        }
        Ok(true)
    }

    /// Programmatic Stage.focus setter (no key/mouse focus-change event).
    pub fn set_focus(&mut self, new: Option<ObjId>) -> Result<(), Avm2Error> {
        self.set_focus_with_reason(new, FocusReason::Programmatic, 0)?;
        Ok(())
    }

    pub fn set_focus_by_mouse(&mut self, new: Option<ObjId>) -> Result<(), Avm2Error> {
        self.set_focus_with_reason(new, FocusReason::Mouse, 0)?;
        Ok(())
    }

    /// Current AVM2 focus target, if any (Player-level focus bridging
    /// for nested AVM1 movies reads this to keep one global order).
    pub fn focus_target(&self) -> Option<ObjId> {
        self.focus_target
    }

    /// Focus an AVM2 object by key (dispatches keyFocusChange, then
    /// focusOut/focusIn). Used by the Player-level unified Tab order
    /// when the next tabbable object is an AVM2 display object.
    pub fn set_focus_by_key(&mut self, new: Option<ObjId>, key_code: i32) -> Result<(), Avm2Error> {
        self.set_focus_with_reason(new, FocusReason::Key, key_code)?;
        Ok(())
    }

    /// Stage-space tab bounds of an AVM2 display object (for sorting
    /// the Player-level unified tab order).
    pub fn tab_bounds(&self, id: ObjId) -> (f64, f64, f64, f64) {
        self.display_tab_bounds(id)
    }

    fn display_tab_bounds(&self, id: ObjId) -> (f64, f64, f64, f64) {
        self.display_bounds_in(id, self.stage_obj)
    }

    fn collect_tab_order(&self, id: ObjId, out: &mut Vec<ObjId>) {
        let Some(state) = self.heap.display_object(id).cloned() else {
            return;
        };
        let tab_children = self.display_mouse_children(id) && state.tab_children;
        if !tab_children {
            return;
        }
        for &child in &state.children {
            if !self.display_visible_of(child) {
                continue;
            }
            if self.display_tab_enabled(child) {
                out.push(child);
            }
            self.collect_tab_order(child, out);
        }
    }

    pub fn tab_order(&self) -> Vec<ObjId> {
        let Some(stage) = self.stage_obj else { return Vec::new() };
        let mut objects = Vec::new();
        self.collect_tab_order(stage, &mut objects);
        let tab_index_of = |id: ObjId| {
            self.heap.display_object(id)
                .map(|d| d.tab_index)
                .unwrap_or(-1)
        };
        let custom = objects.iter().any(|id| tab_index_of(*id) >= 0);
        if custom {
            objects.retain(|id| tab_index_of(*id) >= 0);
            objects.sort_by_key(|id| tab_index_of(*id));
            return objects;
        }
        let mut keyed: Vec<(i64, ObjId)> = objects
            .into_iter()
            .map(|id| {
                let (x, y, _, _) = self.display_tab_bounds(id);
                (((y * 6.0 + x).round() as i64), id)
            })
            .collect();
        keyed.sort_by_key(|(key, _)| *key);
        keyed.dedup_by_key(|(key, _)| *key);
        keyed.into_iter().map(|(_, id)| id).collect()
    }

    fn cycle_focus(&mut self, reverse: bool) -> Result<(), Avm2Error> {
        let order = self.tab_order();
        if order.is_empty() {
            return Ok(());
        }
        let next = match self.focus_target.and_then(|current| order.iter().position(|id| *id == current)) {
            Some(index) => {
                if reverse {
                    order[(index + order.len() - 1) % order.len()]
                } else {
                    order[(index + 1) % order.len()]
                }
            }
            None => {
                if reverse {
                    order[order.len() - 1]
                } else {
                    order[0]
                }
            }
        };
        self.set_focus_with_reason(Some(next), FocusReason::Key, 9)?;
        Ok(())
    }

    fn tab_order_fill(&self) -> Vec<ObjId> {
        let Some(stage) = self.stage_obj else { return Vec::new() };
        let mut objects = Vec::new();
        self.collect_tab_order(stage, &mut objects);
        let custom = objects.iter().any(|id| {
            self.heap.display_object(*id)
                .map(|d| d.tab_index >= 0)
                .unwrap_or(false)
        });
        if custom {
            objects.retain(|id| {
                self.heap.display_object(*id)
                    .map(|d| d.tab_index >= 0)
                    .unwrap_or(false)
            });
        }
        objects
    }

    fn navigate_focus(&mut self, key_code: i32) -> Result<(), Avm2Error> {
        let Some(current) = self.focus_target else { return Ok(()) };
        let order = self.tab_order_fill();
        if order.is_empty() {
            return Ok(());
        }
        let bounds_twips = |id: ObjId| -> (i64, i64, i64, i64) {
            let (x, y, w, h) = self.display_tab_bounds(id);
            let x0 = (x * 20.0).round() as i64;
            let y0 = (y * 20.0).round() as i64;
            let x1 = ((x + w) * 20.0).round() as i64;
            let y1 = ((y + h) * 20.0).round() as i64;
            if x1 < x0 || y1 < y0 {
                return (x1, y1, x0, y0);
            }
            (x0, y0, x1, y1)
        };
        let (ox0, oy0, ox1, oy1) = bounds_twips(current);
        let distance_x = |x0: i64, x1: i64| (ox1 - x0).max(x1 - ox0);
        let distance_y = |y0: i64, y1: i64| (oy1 - y0).max(y1 - oy0);
        let nav_key = |id: ObjId| -> Option<(i64, i64)> {
            let (x0, y0, x1, y1) = bounds_twips(id);
            match key_code {
                40 => {
                    // Down
                    if y1 <= oy1 {
                        return None;
                    }
                    let behind = x1 >= ox0 && x0 <= ox1;
                    if behind {
                        return Some((0, y0 - oy0));
                    }
                    if y0 <= oy1 {
                        return Some((1, distance_x(x0, x1)));
                    }
                }
                38 => {
                    // Up
                    if y1 >= oy1 {
                        return None;
                    }
                    let behind = x1 >= ox0 && x0 <= ox1;
                    if behind {
                        return Some((0, oy1 - y1));
                    }
                }
                39 => {
                    // Right
                    if x1 <= ox1 {
                        return None;
                    }
                    let behind = y1 >= oy0 && y0 <= oy1;
                    if behind {
                        return Some((0, x0 - ox0));
                    }
                }
                37 => {
                    // Left
                    if x0 >= ox0 {
                        return None;
                    }
                    let behind = y1 >= oy0 && y0 <= oy1;
                    if behind {
                        return Some((0, ox1 - x1));
                    }
                }
                _ => return None,
            }
            let dx = distance_x(x0, x1);
            let dy = distance_y(y0, y1);
            Some((2, dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))))
        };
        // Match Ruffle TabOrder::first: the hierarchy (fill) order is the
        // tie breaker between objects with the same navigation key.
        let next = order
            .into_iter()
            .filter(|id| *id != current)
            .filter_map(|id| nav_key(id).map(|key| (key, id)))
            .min_by_key(|(key, _)| *key)
            .map(|(_, id)| id);
        if let Some(next) = next {
            self.set_focus_with_reason(Some(next), FocusReason::Key, key_code)?;
        }
        Ok(())
    }

    fn mouse_class_object(&self) -> Option<ObjId> {
        self.class_by_name
            .get("Mouse")
            .map(|ci| self.classes[*ci].class_obj)
    }

    /// The value observed by ActionScript through `Mouse.cursor`. In
    /// particular, automatic hover cursors are not reported as `button` or
    /// `hand`; only an explicit `Mouse.cursor` assignment is visible here.
    pub fn mouse_cursor_value(&self) -> String {
        if let Some(name) = self.mouse_current_custom_cursor.as_ref() {
            return name.clone();
        }
        self.mouse_forced_cursor
            .clone()
            .unwrap_or_else(|| "auto".to_string())
    }

    pub fn mouse_ui_cursor_name(&self) -> &str {
        &self.mouse_ui_cursor
    }

    fn mouse_error(&mut self, class: &str, message: &str, id: i32, offset: usize) -> Avm2Error {
        let error = self.new_error_obj(class, message, id);
        Avm2Error::Threw { value: error, offset }
    }

    fn automatic_mouse_cursor(&self) -> String {
        let Some(target) = self.mouse_target.filter(|id| !self.display_is_root_target(*id)) else {
            return "Arrow".to_string();
        };
        if self.object_is_text_field(target) {
            // Link detection is refined by the text layout code; a selectable
            // field still has the standard IBeam pointer outside a link.
            if self
                .heap
                .lookup(target, "selectable")
                .map(|v| v.as_bool())
                .unwrap_or(true)
            {
                return "IBeam".to_string();
            }
            return "Arrow".to_string();
        }
        if self.object_is_simple_button(target) {
            let hand = self
                .heap
                .lookup(target, "useHandCursor")
                .map(|v| v.as_bool())
                .unwrap_or(true)
                && self
                    .heap
                    .lookup(target, "enabled")
                    .map(|v| v.as_bool())
                    .unwrap_or(true);
            return if hand { "Hand" } else { "Arrow" }.to_string();
        }
        // MovieClip/Sprite button mode is inherited by the nearest ancestor
        // with buttonMode enabled, just as in Ruffle's display object pick.
        let mut current = Some(target);
        for _ in 0..128 {
            let Some(id) = current else { break };
            if self
                .heap
                .lookup(id, "buttonMode")
                .map(|v| v.as_bool())
                .unwrap_or(false)
            {
                let hand = self
                    .heap
                    .lookup(id, "useHandCursor")
                    .map(|v| v.as_bool())
                    .unwrap_or(true)
                    && self
                        .heap
                        .lookup(id, "enabled")
                        .map(|v| v.as_bool())
                        .unwrap_or(true);
                return if hand { "Hand" } else { "Arrow" }.to_string();
            }
            current = self.display_parent_of(id);
        }
        "Arrow".to_string()
    }

    /// Recompute the cursor sent to the UI/test bridge. A forced cursor wins;
    /// custom registered cursors affect the AVM2 property but are not native
    /// cursors yet, matching Ruffle's current custom-cursor fallback.
    pub fn refresh_mouse_ui_cursor(&mut self) {
        let cursor = match self.mouse_forced_cursor.as_deref() {
            Some("arrow") => "Arrow",
            Some("button") => "Hand",
            Some("ibeam") => "IBeam",
            Some("hand") => "Grab",
            Some(_) => "Arrow",
            None => {
                let automatic = self.automatic_mouse_cursor();
                // Keep the allocation out of the common forced-cursor path.
                self.mouse_ui_cursor = automatic;
                return;
            }
        };
        self.mouse_ui_cursor = cursor.to_string();
    }

    pub fn mouse_register_cursor(&mut self, args: &[Value], offset: usize) -> Result<(), Avm2Error> {
        let name = args.first().unwrap_or(&Value::Undefined);
        if matches!(name, Value::Null | Value::Undefined) {
            return Err(self.mouse_error(
                "TypeError",
                "Error #2007: Parameter name must be non-null.",
                2007,
                offset,
            ));
        }
        let name = self.value_to_string(name);
        self.mouse_registered_cursors.insert(name);
        Ok(())
    }

    pub fn mouse_unregister_cursor(&mut self, args: &[Value], offset: usize) -> Result<(), Avm2Error> {
        let name = args.first().unwrap_or(&Value::Undefined);
        if matches!(name, Value::Null | Value::Undefined) {
            return Err(self.mouse_error(
                "TypeError",
                "Error #2007: Parameter name must be non-null.",
                2007,
                offset,
            ));
        }
        let name = self.value_to_string(name);
        self.mouse_registered_cursors.remove(&name);
        if self.mouse_current_custom_cursor.as_deref() == Some(name.as_str()) {
            self.mouse_current_custom_cursor = None;
            self.refresh_mouse_ui_cursor();
        }
        Ok(())
    }

    pub fn set_mouse_cursor(&mut self, value: &Value, offset: usize) -> Result<(), Avm2Error> {
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some("flash.ui::Mouse$/set cursor()"),
        });
        let result = (|| {
            if matches!(value, Value::Null | Value::Undefined) {
                return Err(self.mouse_error(
                    "TypeError",
                    "Error #2007: Parameter cursor must be non-null.",
                    2007,
                    offset,
                ));
            }
            let cursor = self.value_to_string(value);
            if cursor == "auto" {
                self.mouse_current_custom_cursor = None;
                self.mouse_forced_cursor = None;
            } else if self.mouse_registered_cursors.contains(&cursor) {
                self.mouse_current_custom_cursor = Some(cursor);
                self.mouse_forced_cursor = None;
            } else if matches!(cursor.as_str(), "arrow" | "button" | "ibeam" | "hand") {
                // Do not clear a custom cursor until the value has passed
                // validation; a failed assignment leaves the old state intact.
                self.mouse_current_custom_cursor = None;
                self.mouse_forced_cursor = Some(cursor);
            } else {
                return Err(self.mouse_error(
                    "ArgumentError",
                    "Error #2008: Parameter cursor must be one of the accepted values.",
                    2008,
                    offset,
                ));
            }
            if let Some(class) = self.mouse_class_object() {
                let current = self.mouse_cursor_value();
                self.heap.set_prop(class, Rc::from("cursor"), Value::String(Rc::from(current)));
            }
            self.refresh_mouse_ui_cursor();
            Ok(())
        })();
        self.frames.pop();
        result
    }

    /// Start dragging `id`. The constraint is `(x, y, width, height)` in the
    /// object's parent coordinate system, matching Sprite.startDrag.
    pub fn start_drag(
        &mut self,
        id: ObjId,
        lock_center: bool,
        constraint: Option<(f64, f64, f64, f64)>,
    ) {
        if !self.object_is_display(id) {
            return;
        }
        self.drag_object = Some(DragState {
            object: id,
            last_mouse_x: self.mouse_x,
            last_mouse_y: self.mouse_y,
            lock_center,
            constraint,
        });
    }

    pub fn stop_drag(&mut self) {
        // stopDrag performs one final position/drop-target update before
        // clearing the drag, even when startDrag and stopDrag happen together.
        self.update_drag();
        self.drag_object = None;
    }

    /// Pick the deepest display object under a point for `dropTarget`.
    /// Unlike ordinary mouse picking, this deliberately returns shapes and
    /// other non-interactive display objects instead of their interactive
    /// ancestors. Children are visited front-to-back, and an invisible parent
    /// hides its complete subtree (including the object being dragged).
    fn display_drop_target_pick(
        &self,
        id: ObjId,
        gx: f64,
        gy: f64,
        depth: u32,
    ) -> Option<ObjId> {
        if depth > 64 {
            return None;
        }
        let Some(state) = self.heap.display_object(id).cloned() else {
            return None;
        };
        if Some(id) != self.stage_obj
            && (self.display_is_mask_object(id) || !self.display_visible_of(id))
        {
            return None;
        }
        if let Some(mask) = state.mask {
            if !self.display_hit_test_shape(mask, gx, gy) {
                return None;
            }
        }
        if !self.display_global_in_scroll_rect(id, &state, gx, gy) {
            return None;
        }
        if self.object_is_simple_button(id) && self.display_simple_button_state(id).is_some() {
            return (self.display_simple_button_hit(id, gx, gy)
                && self.display_mouse_enabled(id)
                && !self.display_is_root_target(id))
            .then_some(id);
        }

        let children = state.children.clone();
        for &child in children.iter().rev() {
            if self.display_is_mask_object(child) || self.display_clip_depth_of(child) > 0 {
                continue;
            }
            let child_depth = self.display_depth_of(child);
            let clipped = children.iter().any(|&clip| {
                let clip_depth = self.display_clip_depth_of(clip);
                let start = self.display_depth_of(clip) + 1;
                start <= child_depth
                    && child_depth <= clip_depth
                    && !self.display_clip_shape_hit(clip, gx, gy, 0)
            });
            if clipped {
                continue;
            }
            if let Some(hit) = self.display_drop_target_pick(child, gx, gy, depth + 1) {
                return Some(hit);
            }
        }
        let own_hit = if self.object_is_simple_button(id) {
            self.display_simple_button_hit(id, gx, gy)
        } else {
            self.display_own_geom_hit(id, &state, gx, gy)
        };
        own_hit.then_some(id)
    }

    fn display_drop_target_at(&self, x: f64, y: f64) -> Option<ObjId> {
        let stage = self.stage_obj?;
        if (self.stage_w > 0.0 && (x < 0.0 || x > self.stage_w))
            || (self.stage_h > 0.0 && (y < 0.0 || y > self.stage_h))
        {
            return None;
        }
        self.display_drop_target_pick(stage, x, y, 0)
    }

    /// Move the active dragged object using the parent-space mouse delta and
    /// recompute its drop target with the dragged object temporarily hidden.
    pub fn update_drag(&mut self) {
        let Some(mut drag) = self.drag_object else { return };
        let object = drag.object;
        let Some(parent) = self.display_parent_of(object) else {
            self.drag_object = None;
            return;
        };
        let parent_matrix = self.display_global_matrix(parent);
        let Some(inverse) = parent_matrix.inverted() else {
            self.drag_object = None;
            return;
        };
        let (old_x, old_y) = self.heap.display_object(object)
            .map(|d| (d.mat_tx as f64 / 20.0, d.mat_ty as f64 / 20.0))
            .unwrap_or((0.0, 0.0));
        let (mut new_x, mut new_y) = if drag.lock_center {
            inverse.apply(self.mouse_x, self.mouse_y)
        } else {
            let delta = inverse.apply_vector(
                self.mouse_x - drag.last_mouse_x,
                self.mouse_y - drag.last_mouse_y,
            );
            (old_x + delta.0, old_y + delta.1)
        };
        if let Some((x, y, width, height)) = drag.constraint {
            let x2 = x + width;
            let y2 = y + height;
            new_x = new_x.clamp(x.min(x2), x.max(x2));
            new_y = new_y.clamp(y.min(y2), y.max(y2));
        }
        if let Some(d) = self.heap.display_object_mut(object) {
            d.mat_tx = rf_twips_from_pixels(new_x);
            d.mat_ty = rf_twips_from_pixels(new_y);
        }
        if !drag.lock_center {
            let actual = parent_matrix.apply_vector(new_x - old_x, new_y - old_y);
            drag.last_mouse_x += actual.0;
            drag.last_mouse_y += actual.1;
            self.drag_object = Some(drag);
        }

        let old_visible = self.heap.lookup(object, "visible");
        self.heap.set_prop(object, Rc::from("visible"), Value::Bool(false));
        let picked = self.display_drop_target_at(self.mouse_x, self.mouse_y);
        let drop_target = picked.filter(|id| {
            *id != object && !self.display_is_root_target(*id)
        });
        if let Some(d) = self.heap.display_object_mut(object) {
            d.drop_target = drop_target;
        }
        self.heap.set_prop(
            object,
            Rc::from("visible"),
            old_visible.unwrap_or(Value::Undefined),
        );
    }

    /// Dispatch one KeyboardEvent and perform the default Tab/arrow focus
    /// actions after the event has had a chance to run user handlers.
    pub fn handle_key_event(
        &mut self,
        down: bool,
        key_code: i32,
        char_code: i32,
        location: u32,
    ) -> Result<bool, Avm2Error> {
        let physical = (key_code, location);
        if down {
            self.keys_down.insert(physical);
        } else if !self.keys_down.remove(&physical) {
            // Ruffle ignores spurious KeyUp events for keys which were not
            // pressed (including IME-related unmatched releases).
            return Ok(false);
        }
        match key_code {
            16 => self.key_shift = down,
            17 => self.key_ctrl = down,
            18 => self.key_alt = down,
            _ => {}
        }
        let target = self.focus_target.or(self.stage_obj);
        let Some(target) = target else { return Ok(true) };
        let Some(abc) = self.abcs.first().cloned() else { return Ok(true) };
        let ty = if down { "keyDown" } else { "keyUp" };
        let extra = [
            ("charCode", Value::Number(char_code as f64)),
            ("keyCode", Value::Number(key_code as f64)),
            ("keyLocation", Value::Number(location as f64)),
            ("ctrlKey", Value::Bool(self.key_ctrl)),
            ("altKey", Value::Bool(self.key_alt)),
            ("shiftKey", Value::Bool(self.key_shift)),
            ("controlKey", Value::Bool(self.key_ctrl)),
            ("commandKey", Value::Bool(false)),
        ];
        let result = self.dispatch_bare_event_class(
            &abc,
            target,
            "KeyboardEvent",
            ty,
            true,
            false,
            &extra,
        )?;
        if down && result {
            match key_code {
                9 => self.cycle_focus(self.key_shift)?,
                37 | 38 | 39 | 40 => self.navigate_focus(key_code)?,
                _ => {}
            }
        }
        self.refresh_mouse_ui_cursor();
        Ok(result)
    }

    /// Dispatch TextEvent.TEXT_INPUT to an editable focused TextField.
    pub fn handle_text_input(&mut self, text: &str) -> Result<bool, Avm2Error> {
        let Some(target) = self.focus_target.filter(|id| self.display_text_editable(*id)) else {
            return Ok(false);
        };
        if text.is_empty() {
            return Ok(false);
        }
        let Some(abc) = self.abcs.first().cloned() else { return Ok(false) };
        let r = self.text_field_text_input(&abc, target, text);
        r
    }

    /// Insert or replace IME composition text without emitting TextEvent;
    /// an empty preedit cancels composition (Ruffle ensure_ime_finished).
    pub fn handle_ime_preedit(&mut self, text: &str) -> Result<bool, Avm2Error> {
        let Some(target) = self.focus_target.filter(|id| self.display_text_editable(*id)) else {
            return Ok(false);
        };
        let remove_previous = |vm: &mut Self| {
            if let Some((prev_target, prev_text)) = vm.ime_pending_text.clone() {
                if prev_target == target && !prev_text.is_empty() {
                    let prev_len = Self::u16_len(&prev_text);
                    let (_, _, caret) = vm.text_field_selection_values(target);
                    let end = caret.min(Self::u16_len(&vm.text_field_text_value(target)));
                    let start = end.saturating_sub(prev_len);
                    if start < end {
                        vm.text_field_replace_range(target, start, end, "");
                    }
                }
            }
        };
        if text.is_empty() {
            remove_previous(self);
            self.ime_pending_text = None;
            return Ok(false);
        }
        remove_previous(self);
        let Some(abc) = self.abcs.first().cloned() else { return Ok(false) };
        let available = self.text_field_available_chars(target);
        if available == 0 {
            return Ok(false);
        }
        let processed = self.text_field_preprocess_input(target, text);
        if processed.is_empty() {
            return Ok(false);
        }
        let event_text = processed.replace('\r', "\n");
        let filtered = self.text_field_restrict(target).filter(&processed);
        let filtered = Self::u16_slice(&filtered, 0, available);
        self.text_field_insert(target, &filtered);
        self.text_field_change_event(&abc, target)?;
        self.ime_pending_text = Some((target, event_text));
        Ok(true)
    }

    /// Commit IME text: insert it and dispatch TextEvent.TEXT_INPUT.
    pub fn handle_ime_commit(&mut self, text: &str) -> Result<bool, Avm2Error> {
        if text.is_empty() {
            return Ok(false);
        }
        let Some(target) = self.focus_target.filter(|id| self.display_text_editable(*id)) else {
            return Ok(false);
        };
        let Some(abc) = self.abcs.first().cloned() else { return Ok(false) };
        self.text_field_text_input(&abc, target, text)
    }

    fn flush_ime_pending(&mut self) -> Result<(), Avm2Error> {
        let Some((target, raw_text)) = self.ime_pending_text.take() else {
            return Ok(());
        };
        if raw_text.is_empty() {
            return Ok(());
        }
        let prev_len = Self::u16_len(&raw_text);
        let (_, _, caret) = self.text_field_selection_values(target);
        let end = caret.min(Self::u16_len(&self.text_field_text_value(target)));
        let start = end.saturating_sub(prev_len);
        if start < end {
            self.text_field_replace_range(target, start, end, "");
        }
        let Some(abc) = self.abcs.first().cloned() else { return Ok(()) };
        self.text_field_text_input(&abc, target, &raw_text)?;
        Ok(())
    }

    pub fn handle_focus_lost(&mut self) -> Result<(), Avm2Error> {
        self.set_focus_with_reason(None, FocusReason::Programmatic, 0)?;
        Ok(())
    }

    pub fn handle_focus_gained(&mut self) -> Result<(), Avm2Error> {
        Ok(())
    }
}
