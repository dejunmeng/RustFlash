// flash.geom.PerspectiveProjection: projection parameters, the stage/root
// default projections, and the live facade objects returned by
// Transform.perspectiveProjection.

#[derive(Clone, Copy, Debug)]
struct PerspState {
    fov: f64,
    focal: f64,
    cx: f64,
    cy: f64,
}

impl Avm2 {
    fn persp_focal_from_fov(fov: f64, half_width: f32) -> f64 {
        let rad = fov.to_radians() * 0.5;
        // Flash performs the reciprocal in single precision before scaling,
        // so reproduce that rounding (the result is an exact f32 value).
        let cot = (1.0 / rad.tan()) as f32;
        f64::from(half_width * cot)
    }

    fn persp_fov_from_focal(focal: f64, half_width: f32) -> f64 {
        2.0 * (f64::from(half_width) / focal).atan() * 180.0 / std::f64::consts::PI
    }

    fn persp_default_state(&self) -> PerspState {
        PerspState {
            fov: 55.0,
            focal: Self::persp_focal_from_fov(55.0, 250.0),
            cx: 250.0,
            cy: 250.0,
        }
    }

    /// Half-width used when deriving focalLength from fieldOfView for a
    /// display object. Flash's Stage keeps its 500px default viewport (250
    /// half-width); root and ordinary display objects follow the loaded SWF.
    fn persp_base_half_width(&self, owner: ObjId) -> f32 {
        if Some(owner) == self.stage_obj {
            250.0
        } else if self.stage_w > 0.0 {
            (self.stage_w * 0.5) as f32
        } else {
            250.0
        }
    }

    fn persp_root_default_state(&self) -> PerspState {
        let w = if self.stage_w > 0.0 { self.stage_w } else { 500.0 };
        let h = if self.stage_h > 0.0 { self.stage_h } else { 500.0 };
        PerspState {
            fov: 55.0,
            focal: Self::persp_focal_from_fov(55.0, (w * 0.5) as f32),
            cx: w * 0.5,
            cy: h * 0.5,
        }
    }

    fn persp_display_state(&self, owner: ObjId) -> Option<PerspState> {
        if let Some(st) = self.persp_display.get(&owner) {
            return Some(*st);
        }
        if Some(owner) == self.stage_obj {
            return Some(self.persp_default_state());
        }
        if Some(owner) == self.root_obj {
            return Some(self.persp_root_default_state());
        }
        None
    }

    fn persp_state_of(&self, id: ObjId) -> Option<PerspState> {
        if let Some(&owner) = self.persp_link.get(&id) {
            return self.persp_display_state(owner);
        }
        self.persp_state.get(&id).copied()
    }

    fn persp_is_projection_object(&self, id: ObjId) -> bool {
        self.persp_link.contains_key(&id) || self.persp_state.contains_key(&id)
    }

    fn persp_update(
        &mut self,
        id: ObjId,
        f: impl FnOnce(&mut PerspState, f32),
    ) {
        let linked = self.persp_link.get(&id).copied();
        let (mut st, base) = if let Some(owner) = linked {
            let base = self.persp_base_half_width(owner);
            let st = self
                .persp_display_state(owner)
                .unwrap_or_else(|| self.persp_default_state());
            (st, base)
        } else {
            let st = self
                .persp_state
                .get(&id)
                .copied()
                .unwrap_or_else(|| self.persp_default_state());
            (st, 250.0)
        };
        f(&mut st, base);
        if let Some(owner) = linked {
            self.persp_display.insert(owner, st);
        } else {
            self.persp_state.insert(id, st);
        }
    }

    fn init_perspective_projection(&mut self, id: ObjId) {
        let st = self.persp_default_state();
        self.persp_state.insert(id, st);
    }

    pub(crate) fn new_persp_wrapper(&mut self, owner: Option<ObjId>) -> ObjId {
        let proto = self.class_proto_obj("PerspectiveProjection");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        if let Some(owner) = owner {
            self.persp_link.insert(id, owner);
        }
        id
    }

    pub(crate) fn perspective_get_property(
        &mut self,
        id: ObjId,
        name: &str,
    ) -> Option<Value> {
        if !self.persp_is_projection_object(id) {
            return None;
        }
        let st = self.persp_state_of(id)?;
        match name {
            "fieldOfView" => Some(Value::Number(st.fov)),
            "focalLength" => Some(Value::Number(st.focal)),
            "projectionCenter" => Some(self.new_point_value(st.cx, st.cy)),
            _ => None,
        }
    }

    pub(crate) fn perspective_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: &Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        if !self.persp_is_projection_object(id) {
            return Ok(false);
        }
        match name {
            "fieldOfView" => {
                let v = self.coerce_to_number_vm(abc, value, offset)?;
                self.persp_update(id, |st, base| {
                    st.fov = v;
                    st.focal = Self::persp_focal_from_fov(v, base);
                });
                Ok(true)
            }
            "focalLength" => {
                let v = self.coerce_to_number_vm(abc, value, offset)?;
                self.persp_update(id, |st, base| {
                    st.focal = v;
                    st.fov = Self::persp_fov_from_focal(v, base);
                });
                Ok(true)
            }
            "projectionCenter" => {
                let pid = match value {
                    Value::Object(pid) if self.heap.get(*pid).is_some() => *pid,
                    _ => {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some(
                                "flash.geom::PerspectiveProjection/set projectionCenter()",
                            ),
                        });
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #2007: Parameter point must be non-null.",
                            2007,
                        );
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                };
                let cx = self
                    .heap
                    .lookup(pid, "x")
                    .map(|v| v.as_number())
                    .unwrap_or(f64::NAN);
                let cy = self
                    .heap
                    .lookup(pid, "y")
                    .map(|v| v.as_number())
                    .unwrap_or(f64::NAN);
                self.persp_update(id, |st, _| {
                    st.cx = cx;
                    st.cy = cy;
                });
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(crate) fn perspective_transform_get(&mut self, owner: ObjId) -> Value {
        if self.persp_display_state(owner).is_some() {
            let w = self.new_persp_wrapper(Some(owner));
            Value::Object(w)
        } else {
            Value::Null
        }
    }

    pub(crate) fn perspective_transform_set(&mut self, owner: ObjId, value: &Value) {
        match value {
            Value::Object(src) => {
                if let Some(st) = self.persp_state_of(*src) {
                    let base = self.persp_base_half_width(owner);
                    let copy = PerspState {
                        fov: st.fov,
                        focal: Self::persp_focal_from_fov(st.fov, base),
                        cx: st.cx,
                        cy: st.cy,
                    };
                    self.persp_display.insert(owner, copy);
                } else {
                    self.persp_display.remove(&owner);
                }
            }
            _ => {
                // null clears ordinary objects and resets Stage/root to their
                // defaults (the default state is synthesized on read).
                self.persp_display.remove(&owner);
            }
        }
    }

    fn perspective_to_matrix3d(&mut self, id: ObjId) -> Value {
        let Some(st) = self.persp_state_of(id) else {
            return Value::Undefined;
        };
        let raw = [
            st.focal, 0.0, 0.0, 0.0, 0.0, st.focal, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0,
            0.0, 0.0,
        ];
        let m = crate::avm2_matrix3d::Matrix3D::with_raw_data(Some(&raw));
        self.new_matrix3d_value(m)
    }
}
