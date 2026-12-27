impl Avm2 {
    fn register_geom_builtins(&mut self) {
        use GeomOp::*;
        for (name, op) in [
            ("identity", MIdentity),
            ("clone", MClone),
            ("append", MAppend),
            ("prepend", MPrepend),
            ("appendTranslation", MAppendTranslation),
            ("prependTranslation", MPrependTranslation),
            ("appendScale", MAppendScale),
            ("prependScale", MPrependScale),
            ("appendRotation", MAppendRotation),
            ("prependRotation", MPrependRotation),
            ("deltaTransformVector", MDeltaTransformVector),
            ("transformVector", MTransformVector),
            ("transformVectors", MTransformVectors),
            ("transpose", MTranspose),
            ("invert", MInvert),
            ("recompose", MRecompose),
            ("decompose", MDecompose),
            ("copyColumnTo", MCopyColumnTo),
            ("copyColumnFrom", MCopyColumnFrom),
            ("copyRowTo", MCopyRowTo),
            ("copyRowFrom", MCopyRowFrom),
            ("copyFrom", MCopyFrom),
            ("copyToMatrix3D", MCopyToMatrix3D),
            ("copyRawDataFrom", MCopyRawDataFrom),
            ("copyRawDataTo", MCopyRawDataTo),
            ("interpolateTo", MInterpolateTo),
        ] {
            self.add_geom_method("Matrix3D", name, op);
        }
        self.add_geom_static("Matrix3D", "interpolate", MInterpolate);
        for (name, op) in [
            ("toString", VToString),
            ("clone", VClone),
            ("copyFrom", VCopyFrom),
            ("setTo", VSetTo),
            ("add", VAdd),
            ("subtract", VSubtract),
            ("incrementBy", VIncrementBy),
            ("decrementBy", VDecrementBy),
            ("scaleBy", VScaleBy),
            ("negate", VNegate),
            ("project", VProject),
            ("normalize", VNormalize),
            ("dotProduct", VDotProduct),
            ("crossProduct", VCrossProduct),
            ("equals", VEquals),
            ("nearEquals", VNearEquals),
        ] {
            self.add_geom_method("Vector3D", name, op);
        }
        self.add_geom_static("Vector3D", "angleBetween", VAngleBetween);
        self.add_geom_static("Vector3D", "distance", VDistance);
        self.add_geom_static("Utils3D", "projectVector", UProjectVector);
        self.add_geom_static("Utils3D", "projectVectors", UProjectVectors);
        for (name, val) in [
            ("EULER_ANGLES", "eulerAngles"),
            ("AXIS_ANGLE", "axisAngle"),
            ("QUATERNION", "quaternion"),
        ] {
            self.add_builtin_static_prop(
                "Orientation3D",
                name,
                Value::String(Rc::from(val)),
            );
        }
        let x_axis = self.new_vector3d_value([1.0, 0.0, 0.0, 0.0]);
        let y_axis = self.new_vector3d_value([0.0, 1.0, 0.0, 0.0]);
        let z_axis = self.new_vector3d_value([0.0, 0.0, 1.0, 0.0]);
        self.add_builtin_static_prop("Vector3D", "X_AXIS", x_axis);
        self.add_builtin_static_prop("Vector3D", "Y_AXIS", y_axis);
        self.add_builtin_static_prop("Vector3D", "Z_AXIS", z_axis);
    }

    fn new_matrix3d_value(&mut self, m: crate::avm2_matrix3d::Matrix3D) -> Value {
        let proto = self.class_proto_obj("Matrix3D");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            matrix3d: Some(m),
            ..Default::default()
        });
        Value::Object(id)
    }

    fn construct_matrix3d(
        &mut self,
        _abc: &abc::AbcFile,
        args: &[Value],
        _offset: usize,
    ) -> Result<Value, Avm2Error> {
        let mut m = crate::avm2_matrix3d::Matrix3D::new();
        if let Some(Value::Object(id)) = args.first() {
            let vals = self.heap.get(*id).and_then(|o| o.vector.as_ref()).map(|v| {
                v.items
                    .iter()
                    .map(|x| x.as_number())
                    .collect::<Vec<f64>>()
            });
            if let Some(vals) = vals {
                if vals.len() == 16 {
                    m = crate::avm2_matrix3d::Matrix3D::with_raw_data(Some(&vals));
                }
            }
        }
        Ok(self.new_matrix3d_value(m))
    }

    fn construct_vector3d(
        &mut self,
        abc: &abc::AbcFile,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let mut vals = [0.0f64; 4];
        for (i, slot) in vals.iter_mut().enumerate() {
            if let Some(v) = args.get(i) {
                *slot = match v {
                    Value::Undefined => f64::NAN,
                    _ => self.coerce_to_number_vm(abc, v, offset)?,
                };
            }
        }
        Ok(self.new_vector3d_value(vals))
    }

    fn geom_arg_num(
        &mut self,
        abc: &abc::AbcFile,
        args: &[Value],
        i: usize,
        default: f64,
        offset: usize,
    ) -> Result<f64, Avm2Error> {
        match args.get(i) {
            None | Some(Value::Undefined) => Ok(default),
            Some(v) => self.coerce_to_number_vm(abc, v, offset),
        }
    }

    fn geom_arg_matrix(
        &self,
        args: &[Value],
        i: usize,
    ) -> Option<crate::avm2_matrix3d::Matrix3D> {
        if let Some(Value::Object(id)) = args.get(i) {
            self.heap.get(*id).and_then(|o| o.matrix3d.clone())
        } else {
            None
        }
    }

    fn geom_arg_v3(&self, args: &[Value], i: usize) -> Option<[f64; 4]> {
        if let Some(Value::Object(id)) = args.get(i) {
            self.heap.get(*id).and_then(|o| o.vector3d)
        } else {
            None
        }
    }

    fn geom_arg_u32(&self, args: &[Value], i: usize) -> u32 {
        args.get(i).map(|v| v.as_uint32()).unwrap_or(0)
    }

    fn geom_arg_bool(&self, args: &[Value], i: usize) -> bool {
        args.get(i).map(|v| v.as_bool()).unwrap_or(false)
    }

    fn matrix3d_error(
        &mut self,
        err: crate::avm2_matrix3d::Matrix3DError,
        offset: usize,
    ) -> Avm2Error {
        let id = err.error_id() as i32;
        let msg = format!("Error #{}: {}", id, err.message());
        let val = self.new_error_obj(err.error_class(), &msg, id);
        Avm2Error::Threw { value: val, offset }
    }

    fn geom_vector_raw(&self, id: ObjId) -> Option<Vec<Value>> {
        self.heap
            .get(id)
            .and_then(|o| o.vector.as_ref())
            .map(|v| v.items.clone())
    }

    fn geom_vector_write_numbers(&mut self, id: ObjId, vals: &[f64]) {
        if let Some(vec) = self.heap.get_mut(id).and_then(|o| o.vector.as_mut()) {
            vec.items = vals.iter().map(|&n| Value::Number(n)).collect();
        }
    }

    fn geom_frame_name(op: GeomOp) -> &'static str {
        use GeomOp::*;
        match op {
            MIdentity => "flash.geom::Matrix3D/identity()",
            MClone => "flash.geom::Matrix3D/clone()",
            MAppend => "flash.geom::Matrix3D/append()",
            MPrepend => "flash.geom::Matrix3D/prepend()",
            MAppendTranslation => "flash.geom::Matrix3D/appendTranslation()",
            MPrependTranslation => "flash.geom::Matrix3D/prependTranslation()",
            MAppendScale => "flash.geom::Matrix3D/appendScale()",
            MPrependScale => "flash.geom::Matrix3D/prependScale()",
            MAppendRotation => "flash.geom::Matrix3D/appendRotation()",
            MPrependRotation => "flash.geom::Matrix3D/prependRotation()",
            MDeltaTransformVector => "flash.geom::Matrix3D/deltaTransformVector()",
            MTransformVector => "flash.geom::Matrix3D/transformVector()",
            MTransformVectors => "flash.geom::Matrix3D/transformVectors()",
            MTranspose => "flash.geom::Matrix3D/transpose()",
            MInvert => "flash.geom::Matrix3D/invert()",
            MRecompose => "flash.geom::Matrix3D/recompose()",
            MDecompose => "flash.geom::Matrix3D/decompose()",
            MCopyColumnTo => "flash.geom::Matrix3D/copyColumnTo()",
            MCopyColumnFrom => "flash.geom::Matrix3D/copyColumnFrom()",
            MCopyRowTo => "flash.geom::Matrix3D/copyRowTo()",
            MCopyRowFrom => "flash.geom::Matrix3D/copyRowFrom()",
            MCopyFrom => "flash.geom::Matrix3D/copyFrom()",
            MCopyToMatrix3D => "flash.geom::Matrix3D/copyToMatrix3D()",
            MCopyRawDataFrom => "flash.geom::Matrix3D/copyRawDataFrom()",
            MCopyRawDataTo => "flash.geom::Matrix3D/copyRawDataTo()",
            MInterpolate => "flash.geom::Matrix3D$/interpolate()",
            MInterpolateTo => "flash.geom::Matrix3D/interpolateTo()",
            VToString => "flash.geom::Vector3D/toString()",
            VClone => "flash.geom::Vector3D/clone()",
            VCopyFrom => "flash.geom::Vector3D/copyFrom()",
            VSetTo => "flash.geom::Vector3D/setTo()",
            VAdd => "flash.geom::Vector3D/add()",
            VSubtract => "flash.geom::Vector3D/subtract()",
            VIncrementBy => "flash.geom::Vector3D/incrementBy()",
            VDecrementBy => "flash.geom::Vector3D/decrementBy()",
            VScaleBy => "flash.geom::Vector3D/scaleBy()",
            VNegate => "flash.geom::Vector3D/negate()",
            VProject => "flash.geom::Vector3D/project()",
            VNormalize => "flash.geom::Vector3D/normalize()",
            VDotProduct => "flash.geom::Vector3D/dotProduct()",
            VCrossProduct => "flash.geom::Vector3D/crossProduct()",
            VEquals => "flash.geom::Vector3D/equals()",
            VNearEquals => "flash.geom::Vector3D/nearEquals()",
            VAngleBetween => "flash.geom::Vector3D$/angleBetween()",
            VDistance => "flash.geom::Vector3D$/distance()",
            UProjectVector => "flash.geom::Utils3D$/projectVector()",
            UProjectVectors => "flash.geom::Utils3D$/projectVectors()",
        }
    }

    fn call_geom_op(
        &mut self,
        abc: &abc::AbcFile,
        op: GeomOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let frame = Self::geom_frame_name(op);
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(frame),
        });
        let r = self.call_geom_op_inner(abc, op, this, args, offset);
        self.frames.pop();
        r
    }

    fn call_geom_op_inner(
        &mut self,
        abc: &abc::AbcFile,
        op: GeomOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        use crate::avm2_matrix3d::{Matrix3D, Matrix3DError, Orientation3D};
        use GeomOp::*;
        let this_id = match this {
            Value::Object(id) => Some(*id),
            _ => None,
        };
        match op {
            // ---------------- Matrix3D ----------------
            MIdentity => {
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(Matrix3D::new());
                    }
                }
                Ok(Value::Undefined)
            }
            MClone => {
                let m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                Ok(self.new_matrix3d_value(m))
            }
            MAppend | MPrepend => {
                let name = if matches!(op, MAppend) { "lhs" } else { "rhs" };
                let other = self.geom_arg_matrix(args, 0).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter(name), offset)
                })?;
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if matches!(op, MAppend) {
                    m.append(&other);
                } else {
                    m.prepend(&other);
                }
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(m);
                    }
                }
                Ok(Value::Undefined)
            }
            MAppendTranslation | MPrependTranslation => {
                let x = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let y = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let z = self.geom_arg_num(abc, args, 2, f64::NAN, offset)?;
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if matches!(op, MAppendTranslation) {
                    m.append_translation(x, y, z);
                } else {
                    m.prepend_translation(x, y, z);
                }
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(m);
                    }
                }
                Ok(Value::Undefined)
            }
            MAppendScale | MPrependScale => {
                let x = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let y = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let z = self.geom_arg_num(abc, args, 2, f64::NAN, offset)?;
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                let r = if matches!(op, MAppendScale) {
                    m.append_scale(x, y, z)
                } else {
                    m.prepend_scale(x, y, z)
                };
                if let Err(e) = r {
                    return Err(self.matrix3d_error(e, offset));
                }
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(m);
                    }
                }
                Ok(Value::Undefined)
            }
            MAppendRotation | MPrependRotation => {
                let degrees = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let axis = self.geom_arg_v3(args, 1).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("axis"), offset)
                })?;
                let pivot = match args.get(2) {
                    None | Some(Value::Null) | Some(Value::Undefined) => None,
                    Some(_) => self.geom_arg_v3(args, 2),
                };
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if matches!(op, MAppendRotation) {
                    m.append_rotation(degrees, axis, pivot);
                } else {
                    m.prepend_rotation(degrees, axis, pivot);
                }
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(m);
                    }
                }
                Ok(Value::Undefined)
            }
            MDeltaTransformVector | MTransformVector => {
                let v = self.geom_arg_v3(args, 0).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("vector"), offset)
                })?;
                let m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                let out = if matches!(op, MDeltaTransformVector) {
                    m.delta_transform_vector(v)
                } else {
                    m.transform_vector(v)
                };
                Ok(self.new_vector3d_value(out))
            }
            MTransformVectors => {
                let vin_id = match args.first() {
                    Some(Value::Object(id)) => Some(*id),
                    _ => None,
                };
                let vin_id = match vin_id {
                    Some(id) if self.heap.get(id).map(|o| o.vector.is_some()).unwrap_or(false) => id,
                    _ => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("vin"),
                            offset,
                        ))
                    }
                };
                let vout_id = match args.get(1) {
                    Some(Value::Object(id)) => Some(*id),
                    _ => None,
                };
                let vout_id = match vout_id {
                    Some(id) if self.heap.get(id).map(|o| o.vector.is_some()).unwrap_or(false) => id,
                    _ => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("vout"),
                            offset,
                        ))
                    }
                };
                let vin_items =
                    self.geom_vector_raw(vin_id).unwrap_or_default();
                let vin: Vec<f64> = vin_items.iter().map(|v| v.as_number()).collect();
                let (vout_fixed, vout_items) = match self.heap.get(vout_id) {
                    Some(o) => match &o.vector {
                        Some(v) => (
                            v.fixed,
                            v.items.iter().map(|x| x.as_number()).collect::<Vec<f64>>(),
                        ),
                        None => (false, Vec::new()),
                    },
                    None => (false, Vec::new()),
                };
                let mut vout = vout_items;
                let m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if let Err(e) = m.transform_vectors(&vin, &mut vout, vout_fixed) {
                    return Err(self.matrix3d_error(e, offset));
                }
                self.geom_vector_write_numbers(vout_id, &vout);
                Ok(Value::Undefined)
            }
            MTranspose => {
                if let Some(id) = this_id {
                    if let Some(m) = self.heap.get_mut(id).and_then(|o| o.matrix3d.as_mut()) {
                        m.transpose();
                    }
                }
                Ok(Value::Undefined)
            }
            MInvert => {
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                let ok = m.invert();
                if ok {
                    if let Some(id) = this_id {
                        if let Some(o) = self.heap.get_mut(id) {
                            o.matrix3d = Some(m);
                        }
                    }
                }
                Ok(Value::Bool(ok))
            }
            MRecompose => {
                let comps_id = match args.first() {
                    Some(Value::Object(id))
                        if self.heap.get(*id).map(|o| o.vector.is_some()).unwrap_or(false) =>
                    {
                        *id
                    }
                    _ => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("components"),
                            offset,
                        ))
                    }
                };
                let orient_str = match args.get(1) {
                    None | Some(Value::Undefined) => "eulerAngles".to_string(),
                    Some(v) if matches!(v, Value::Null) || is_string_null_value(v) => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("orientationStyle"),
                            offset,
                        ))
                    }
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                };
                let orient = match Orientation3D::from_name(&orient_str) {
                    Some(o) => o,
                    None => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::InvalidOrientationStyle(orient_str),
                            offset,
                        ))
                    }
                };
                let items = self.geom_vector_raw(comps_id).unwrap_or_default();
                let mut comps: Vec<Option<[f64; 4]>> = Vec::with_capacity(3);
                for item in items.iter().take(3) {
                    let v = match item {
                        Value::Object(id) => self.heap.get(*id).and_then(|o| o.vector3d),
                        _ => None,
                    };
                    comps.push(v);
                }
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                match m.recompose(&comps, orient) {
                    Ok(res) => {
                        if res {
                            if let Some(id) = this_id {
                                if let Some(o) = self.heap.get_mut(id) {
                                    o.matrix3d = Some(m);
                                }
                            }
                        }
                        Ok(Value::Bool(res))
                    }
                    Err(e) => Err(self.matrix3d_error(e, offset)),
                }
            }
            MDecompose => {
                let orient_str = match args.first() {
                    None | Some(Value::Undefined) => "eulerAngles".to_string(),
                    Some(v) if matches!(v, Value::Null) || is_string_null_value(v) => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("orientationStyle"),
                            offset,
                        ))
                    }
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                };
                let orient = match Orientation3D::from_name(&orient_str) {
                    Some(o) => o,
                    None => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::InvalidOrientationStyle(orient_str),
                            offset,
                        ))
                    }
                };
                let m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                let d = m.decompose(orient);
                let t = self.new_vector3d_value(d.translation);
                let r = self.new_vector3d_value(d.rotation);
                let s = self.new_vector3d_value(d.scale);
                let class_obj = self
                    .class_by_name
                    .get("Vector3D")
                    .map(|&ci| self.classes[ci].class_obj)
                    .unwrap_or(ObjId(0));
                let elem = VectorElem::Class {
                    class_obj,
                    local: Rc::from("Vector3D"),
                    qualified: "Vector3D".to_string(),
                };
                Ok(self.new_vector_value(elem, false, vec![t, r, s]))
            }
            MCopyColumnTo | MCopyColumnFrom | MCopyRowTo | MCopyRowFrom => {
                let index = self.geom_arg_u32(args, 0);
                let v_id = match args.get(1) {
                    Some(Value::Object(id))
                        if self.heap.get(*id).and_then(|o| o.vector3d).is_some() =>
                    {
                        *id
                    }
                    _ => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("vector3D"),
                            offset,
                        ))
                    }
                };
                if index > 3 {
                    return Err(self.matrix3d_error(Matrix3DError::ArgumentError, offset));
                }
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                let is_to = matches!(op, MCopyColumnTo | MCopyRowTo);
                if is_to {
                    let mut out = [0.0f64; 4];
                    let r = match op {
                        MCopyColumnTo => m.copy_column_to(index, &mut out),
                        MCopyRowTo => m.copy_row_to(index, &mut out),
                        _ => unreachable!(),
                    };
                    if let Err(e) = r {
                        return Err(self.matrix3d_error(e, offset));
                    }
                    if let Some(o) = self.heap.get_mut(v_id) {
                        o.vector3d = Some(out);
                    }
                } else {
                    let v = self
                        .heap
                        .get(v_id)
                        .and_then(|o| o.vector3d)
                        .unwrap_or([0.0; 4]);
                    let r = match op {
                        MCopyColumnFrom => m.copy_column_from(index, v),
                        MCopyRowFrom => m.copy_row_from(index, v),
                        _ => unreachable!(),
                    };
                    if let Err(e) = r {
                        return Err(self.matrix3d_error(e, offset));
                    }
                    if let Some(id) = this_id {
                        if let Some(o) = self.heap.get_mut(id) {
                            o.matrix3d = Some(m);
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            MCopyFrom => {
                let source = self.geom_arg_matrix(args, 0).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("source"), offset)
                })?;
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                m.copy_from(&source);
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(m);
                    }
                }
                Ok(Value::Undefined)
            }
            MCopyToMatrix3D => {
                let dest_id = match args.first() {
                    Some(Value::Object(id))
                        if self.heap.get(*id).and_then(|o| o.matrix3d.clone()).is_some() =>
                    {
                        *id
                    }
                    _ => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("dest"),
                            offset,
                        ))
                    }
                };
                let m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if let Some(dest) = self.heap.get_mut(dest_id).and_then(|o| o.matrix3d.as_mut()) {
                    m.copy_to_matrix3d(dest);
                }
                Ok(Value::Undefined)
            }
            MCopyRawDataFrom => {
                let source_id = match args.first() {
                    Some(Value::Object(id))
                        if self.heap.get(*id).map(|o| o.vector.is_some()).unwrap_or(false) =>
                    {
                        *id
                    }
                    _ => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("source"),
                            offset,
                        ))
                    }
                };
                let index = self.geom_arg_u32(args, 1);
                let transpose = self.geom_arg_bool(args, 2);
                let raw = self.geom_vector_raw(source_id).unwrap_or_default();
                let opts: Vec<Option<f64>> = raw
                    .iter()
                    .map(|v| match v {
                        Value::Number(n) => Some(*n),
                        Value::Undefined => None,
                        other => Some(other.as_number()),
                    })
                    .collect();
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if let Err(e) = m.copy_raw_data_from(&opts, index, transpose) {
                    return Err(self.matrix3d_error(e, offset));
                }
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(m);
                    }
                }
                Ok(Value::Undefined)
            }
            MCopyRawDataTo => {
                let dest_id = match args.first() {
                    Some(Value::Object(id))
                        if self.heap.get(*id).map(|o| o.vector.is_some()).unwrap_or(false) =>
                    {
                        *id
                    }
                    _ => {
                        return Err(self.matrix3d_error(
                            Matrix3DError::NullParameter("dest"),
                            offset,
                        ))
                    }
                };
                let index = self.geom_arg_u32(args, 1);
                let transpose = self.geom_arg_bool(args, 2);
                let (fixed, mut vals) = match self.heap.get(dest_id).and_then(|o| o.vector.as_ref())
                {
                    Some(v) => (v.fixed, v.items.iter().map(|x| x.as_number()).collect()),
                    None => (false, Vec::new()),
                };
                let m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if let Err(e) = m.copy_raw_data_to(&mut vals, index, transpose, fixed) {
                    return Err(self.matrix3d_error(e, offset));
                }
                self.geom_vector_write_numbers(dest_id, &vals);
                Ok(Value::Undefined)
            }
            MInterpolate => {
                let from = self.geom_arg_matrix(args, 0).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("fromMat"), offset)
                })?;
                let to = self.geom_arg_matrix(args, 1).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("toMat"), offset)
                })?;
                let percent = self.geom_arg_num(abc, args, 2, f64::NAN, offset)?;
                match Matrix3D::interpolate(&from, &to, percent) {
                    Ok(m) => Ok(self.new_matrix3d_value(m)),
                    Err(e) => Err(self.matrix3d_error(e, offset)),
                }
            }
            MInterpolateTo => {
                let to = self.geom_arg_matrix(args, 0).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("toMat"), offset)
                })?;
                let percent = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let mut m = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.matrix3d.clone())
                    .unwrap_or_else(Matrix3D::new);
                if let Err(e) = m.interpolate_to(&to, percent) {
                    return Err(self.matrix3d_error(e, offset));
                }
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        o.matrix3d = Some(m);
                    }
                }
                Ok(Value::Undefined)
            }

            // ---------------- Vector3D ----------------
            VToString => {
                let v = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.vector3d)
                    .unwrap_or([f64::NAN; 4]);
                Ok(Value::String(Rc::from(format!(
                    "Vector3D({}, {}, {})",
                    fmt_number(v[0]),
                    fmt_number(v[1]),
                    fmt_number(v[2])
                ))))
            }
            VClone => {
                let v = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.vector3d)
                    .unwrap_or([0.0; 4]);
                Ok(self.new_vector3d_value(v))
            }
            VCopyFrom => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(v) = o.vector3d.as_mut() {
                            v[0] = a[0];
                            v[1] = a[1];
                            v[2] = a[2];
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            VSetTo => {
                let x = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let y = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let z = self.geom_arg_num(abc, args, 2, f64::NAN, offset)?;
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(v) = o.vector3d.as_mut() {
                            v[0] = x;
                            v[1] = y;
                            v[2] = z;
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            VAdd | VSubtract => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                let v = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.vector3d)
                    .unwrap_or([0.0; 4]);
                let out = if matches!(op, VAdd) {
                    [v[0] + a[0], v[1] + a[1], v[2] + a[2], 0.0]
                } else {
                    [v[0] - a[0], v[1] - a[1], v[2] - a[2], 0.0]
                };
                Ok(self.new_vector3d_value(out))
            }
            VIncrementBy | VDecrementBy => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(v) = o.vector3d.as_mut() {
                            if matches!(op, VIncrementBy) {
                                v[0] += a[0];
                                v[1] += a[1];
                                v[2] += a[2];
                            } else {
                                v[0] -= a[0];
                                v[1] -= a[1];
                                v[2] -= a[2];
                            }
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            VScaleBy => {
                let s = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(v) = o.vector3d.as_mut() {
                            v[0] *= s;
                            v[1] *= s;
                            v[2] *= s;
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            VNegate => {
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(v) = o.vector3d.as_mut() {
                            v[0] *= -1.0;
                            v[1] *= -1.0;
                            v[2] *= -1.0;
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            VProject => {
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(v) = o.vector3d.as_mut() {
                            let w = v[3];
                            v[0] /= w;
                            v[1] /= w;
                            v[2] /= w;
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            VNormalize => {
                let mut len = f64::NAN;
                if let Some(id) = this_id {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(v) = o.vector3d.as_mut() {
                            len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                            if len == 0.0 {
                                v[0] = 0.0;
                                v[1] = 0.0;
                                v[2] = 0.0;
                            } else if len > 0.0 {
                                v[0] /= len;
                                v[1] /= len;
                                v[2] /= len;
                            } else {
                                v[0] = f64::NAN;
                                v[1] = f64::NAN;
                                v[2] = f64::NAN;
                            }
                        }
                    }
                }
                Ok(Value::Number(len))
            }
            VDotProduct => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                let v = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.vector3d)
                    .unwrap_or([0.0; 4]);
                Ok(Value::Number(v[0] * a[0] + v[1] * a[1] + v[2] * a[2]))
            }
            VCrossProduct => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                let v = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.vector3d)
                    .unwrap_or([0.0; 4]);
                Ok(self.new_vector3d_value([
                    v[1] * a[2] - v[2] * a[1],
                    v[2] * a[0] - v[0] * a[2],
                    v[0] * a[1] - v[1] * a[0],
                    1.0,
                ]))
            }
            VEquals => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                let all_four = self.geom_arg_bool(args, 1);
                let v = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.vector3d)
                    .unwrap_or([0.0; 4]);
                let eq = v[0] == a[0]
                    && v[1] == a[1]
                    && v[2] == a[2]
                    && (!all_four || v[3] == a[3]);
                Ok(Value::Bool(eq))
            }
            VNearEquals => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                let tol = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let all_four = self.geom_arg_bool(args, 2);
                let v = this_id
                    .and_then(|id| self.heap.get(id))
                    .and_then(|o| o.vector3d)
                    .unwrap_or([0.0; 4]);
                let xyz_ok = (v[0] - a[0]).abs() < tol
                    && (v[1] - a[1]).abs() < tol
                    && (v[2] - a[2]).abs() < tol;
                let mut result = xyz_ok;
                if xyz_ok && all_four {
                    let new_w = a[3];
                    if let Some(id) = this_id {
                        if let Some(o) = self.heap.get_mut(id) {
                            if let Some(vm) = o.vector3d.as_mut() {
                                vm[3] = new_w;
                            }
                        }
                    }
                    // Flash bug: compares the assigned toCompare.w, not this.w - toCompare.w.
                    result = new_w.abs() < tol;
                }
                Ok(Value::Bool(result))
            }
            VAngleBetween => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                let b = self.geom_arg_v3(args, 1).unwrap_or([0.0; 4]);
                let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                let la = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
                let lb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
                Ok(Value::Number((dot / (la * lb)).acos()))
            }
            VDistance => {
                let a = self.geom_arg_v3(args, 0).unwrap_or([0.0; 4]);
                let b = self.geom_arg_v3(args, 1).unwrap_or([0.0; 4]);
                let dx = b[0] - a[0];
                let dy = b[1] - a[1];
                let dz = b[2] - a[2];
                Ok(Value::Number((dx * dx + dy * dy + dz * dz).sqrt()))
            }
            UProjectVector => {
                let m = self.geom_arg_matrix(args, 0).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("m"), offset)
                })?;
                let v = self.geom_arg_v3(args, 1).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("v"), offset)
                })?;
                let t = m.transform_vector(v);
                let w = t[3];
                let wf = w as f32;
                let out = [
                    ((t[0] as f32) / wf) as f64,
                    ((t[1] as f32) / wf) as f64,
                    ((t[2] as f32) / wf) as f64,
                    w,
                ];
                Ok(self.new_vector3d_value(out))
            }
            UProjectVectors => {
                let m = self.geom_arg_matrix(args, 0).ok_or_else(|| {
                    self.matrix3d_error(Matrix3DError::NullParameter("m"), offset)
                })?;
                let verts_id = match args.get(1) {
                    Some(Value::Object(id)) => *id,
                    _ => return Ok(Value::Undefined),
                };
                let proj_id = match args.get(2) {
                    Some(Value::Object(id)) => *id,
                    _ => return Ok(Value::Undefined),
                };
                let uvts_id = match args.get(3) {
                    Some(Value::Object(id)) => Some(*id),
                    _ => None,
                };
                let verts: Vec<f64> = self
                    .geom_vector_raw(verts_id)
                    .unwrap_or_default()
                    .iter()
                    .map(|v| v.as_number())
                    .collect();
                let n = (verts.len() / 3) * 3;
                let mut projected: Vec<f64> = Vec::new();
                let mut ts: Vec<f64> = Vec::new();
                let mut i = 0;
                while i < n {
                    let t = m.transform_vector([
                        verts[i],
                        verts[i + 1],
                        verts[i + 2],
                        0.0,
                    ]);
                    let wf = t[3] as f32;
                    projected.push(((t[0] as f32) / wf) as f64);
                    projected.push(((t[1] as f32) / wf) as f64);
                    ts.push(1.0 / t[3]);
                    i += 3;
                }
                if let Some(obj) = self.heap.get(proj_id) {
                    if let Some(vec) = obj.vector.as_ref() {
                        if vec.fixed && vec.items.len() < projected.len() {
                            return Err(self.vector_fixed_error(offset));
                        }
                    }
                }
                if let Some(vec) = self.heap.get_mut(proj_id).and_then(|o| o.vector.as_mut()) {
                    vec.items = projected.iter().map(|&x| Value::Number(x)).collect();
                }
                if let Some(uid) = uvts_id {
                    let needed = ts.len() * 3;
                    if let Some(obj) = self.heap.get(uid) {
                        if let Some(vec) = obj.vector.as_ref() {
                            if vec.fixed && vec.items.len() < needed {
                                return Err(self.vector_fixed_error(offset));
                            }
                        }
                    }
                    if let Some(vec) = self.heap.get_mut(uid).and_then(|o| o.vector.as_mut()) {
                        if vec.items.len() < needed {
                            vec.items.resize(needed, Value::Number(0.0));
                        }
                        for (vi, t) in ts.iter().enumerate() {
                            if 3 * vi + 2 < vec.items.len() {
                                vec.items[3 * vi + 2] = Value::Number(*t);
                            }
                        }
                    }
                }
                Ok(Value::Undefined)
            }
        }
    }

    fn vector_class_display(&self, ci: usize) -> String {
        let local = self.classes[ci].name.to_string();
        let d = self.class_qualified_name(ci);
        if d != local {
            return d;
        }
        match local.as_str() {
            "Sprite" => "flash.display::Sprite".to_string(),
            "MovieClip" => "flash.display::MovieClip".to_string(),
            "DisplayObject" => "flash.display::DisplayObject".to_string(),
            "DisplayObjectContainer" => "flash.display::DisplayObjectContainer".to_string(),
            "InteractiveObject" => "flash.display::InteractiveObject".to_string(),
            "Shape" => "flash.display::Shape".to_string(),
            "MorphShape" => "flash.display::MorphShape".to_string(),
            "Stage" => "flash.display::Stage".to_string(),
            "Bitmap" => "flash.display::Bitmap".to_string(),
            "Loader" => "flash.display::Loader".to_string(),
            "SimpleButton" => "flash.display::SimpleButton".to_string(),
            "TextField" => "flash.text::TextField".to_string(),
            "TextFormat" => "flash.text::TextFormat".to_string(),
            "EventDispatcher" => "flash.events::EventDispatcher".to_string(),
            "Event" => "flash.events::Event".to_string(),
            "ByteArray" => "flash.utils::ByteArray".to_string(),
            "Dictionary" => "flash.utils::Dictionary".to_string(),
            _ => local,
        }
    }

    fn vector_elem_from_type_value(&self, v: &Value) -> VectorElem {
        if let Value::Object(id) = v {
            if let Some(elem) = self.vector_class_elem.get(id) {
                let ci = self.class_idx_by_obj.get(id).copied();
                let local = ci
                    .map(|ci| self.classes[ci].name.to_string())
                    .unwrap_or_else(|| format!("Vector.<{}>", elem.qualified_name()));
                return VectorElem::Vector {
                    elem: Box::new(elem.clone()),
                    qualified: format!("__AS3__.vec::{}", local),
                };
            }
            if let Some(&ci) = self.class_idx_by_obj.get(id) {
                let local: Rc<str> = self.classes[ci].name.clone();
                match &*local {
                    "int" => return VectorElem::Int,
                    "uint" => return VectorElem::UInt,
                    "Number" | "double" | "float" => return VectorElem::Number,
                    "String" => return VectorElem::String,
                    "Boolean" => return VectorElem::Boolean,
                    "Object" => return VectorElem::Object,
                    "void" => return VectorElem::Star,
                    _ => {
                        let qualified = self.vector_class_display(ci);
                        return VectorElem::Class {
                            class_obj: *id,
                            local,
                            qualified,
                        };
                    }
                }
            }
        }
        if let Value::String(s) = v {
            return match s.as_ref() {
                "*" => VectorElem::Star,
                "int" => VectorElem::Int,
                "uint" => VectorElem::UInt,
                "Number" => VectorElem::Number,
                "String" => VectorElem::String,
                "Boolean" => VectorElem::Boolean,
                "Object" => VectorElem::Object,
                _ => VectorElem::Star,
            };
        }
        VectorElem::Star
    }

    /// Parse a parameterised vector type name such as `Vector.<int>` or
    /// `__AS3__.vec::Vector.<rs.ruffle::CustomClass>` (nested vectors
    /// included) back into a [`VectorElem`]. Does not create classes.
    fn vector_elem_from_type_name(&self, raw: &str) -> Option<VectorElem> {
        let name = raw.strip_prefix("__AS3__.vec::").unwrap_or(raw);
        let rest = name.strip_prefix("Vector.<")?;
        let inner = rest.strip_suffix('>')?;
        // Split top-level comma-separated parameters (only one is valid).
        let mut parts: Vec<&str> = Vec::new();
        let mut depth = 0i32;
        let mut start = 0usize;
        for (i, ch) in inner.char_indices() {
            match ch {
                '<' => depth += 1,
                '>' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(&inner[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&inner[start..]);
        if parts.len() != 1 {
            return None;
        }
        self.vector_param_elem(parts[0].trim())
    }

    fn vector_param_elem(&self, p: &str) -> Option<VectorElem> {
        match p {
            "*" => Some(VectorElem::Star),
            "int" => Some(VectorElem::Int),
            "uint" => Some(VectorElem::UInt),
            "Number" | "double" | "float" => Some(VectorElem::Number),
            "String" => Some(VectorElem::String),
            "Boolean" => Some(VectorElem::Boolean),
            "Object" | "void" => Some(VectorElem::Object),
            _ => {
                if p.starts_with("Vector.<") || p.starts_with("__AS3__.vec::Vector.<") {
                    let inner = self.vector_elem_from_type_name(p)?;
                    let qualified = if p.starts_with("__AS3__.vec::") {
                        p.to_string()
                    } else {
                        format!("__AS3__.vec::{p}")
                    };
                    return Some(VectorElem::Vector {
                        elem: Box::new(inner),
                        qualified,
                    });
                }
                // Resolve either a qualified name (`pkg::Class`) or a plain
                // local name; also accept dot-qualified names produced by
                // `getDefinitionByName("Vector.<rs.ruffle.CustomClass>")`.
                let dot_to_qname = if !p.contains("::") {
                    if let Some(pos) = p.rfind('.') {
                        format!("{}::{}", &p[..pos], &p[pos + 1..])
                    } else {
                        p.to_string()
                    }
                } else {
                    p.to_string()
                };
                let ci = self
                    .class_by_name
                    .get(p)
                    .or_else(|| self.class_by_name.get(dot_to_qname.as_str()))
                    .copied()
                    .or_else(|| {
                        (0..self.classes.len()).find(|&ci| {
                            self.class_qualified_name(ci) == p
                                || self.class_qualified_name(ci) == dot_to_qname
                                || self.class_display_name(ci) == p
                        })
                    })
                    .or_else(|| {
                        let local = p.rsplit("::").next().unwrap_or(p);
                        self.class_by_name.get(local).copied()
                    })?;
                let class_obj = self.classes[ci].class_obj;
                let local = self.classes[ci].name.clone();
                let qualified = self.vector_class_display(ci);
                Some(VectorElem::Class {
                    class_obj,
                    local,
                    qualified,
                })
            }
        }
    }

    /// Qualified parameterised class name form used in error messages, e.g.
    /// `__AS3__.vec::Vector.<int>`.
    fn vector_type_target_name(elem: &VectorElem) -> String {
        format!("__AS3__.vec::Vector.<{}>", elem.qualified_name())
    }

    fn value_matches_vector_type(&self, v: &Value, elem: &VectorElem) -> bool {
        let Value::Object(id) = v else { return false };
        if *elem == VectorElem::Star {
            return self.heap.get(*id).map(|o| o.vector.is_some()).unwrap_or(false);
        }
        self.heap
            .get(*id)
            .and_then(|o| o.vector.as_ref())
            .map(|vec| vec.elem == *elem)
            .unwrap_or(false)
    }

    /// Get or create the parameterised class object for \`Vector.<T>\`.
    fn ensure_vector_class(&mut self, elem: VectorElem) -> ObjId {
        let class_name = format!("Vector.<{}>", elem.qualified_name());
        if let Some(&ci) = self.class_by_name.get(class_name.as_str()) {
            return self.classes[ci].class_obj;
        }
        let Some(gci) = self.class_by_name.get("Vector").copied() else {
            return self.heap.allocate(ScriptObject::default());
        };
        let (gproto, gclass) = (self.classes[gci].proto_obj, self.classes[gci].class_obj);
        let proto_obj = self.heap.allocate(ScriptObject {
            prototype: Some(gproto),
            ..Default::default()
        });
        let class_obj = self.heap.allocate(ScriptObject {
            prototype: Some(gclass),
            ..Default::default()
        });
        let ci = self.classes.len();
        self.classes.push(RuntimeClass {
            name: Rc::from(class_name.as_str()),
            super_name: Rc::from("Vector"),
            abc_id: 0,
            class_obj,
            proto_obj,
            ctor: u32::MAX,
            cinit: u32::MAX,
            instance_traits: Vec::new(),
            class_traits: Vec::new(),
            super_idx: Some(gci),
            slot_base: 0,
            slot_count: 0,
            initialized: true,
            linked: true,
            interfaces: Vec::new(),
            class_scope: Vec::new(),
            is_interface: false,
            is_builtin: true,
        });
        self.class_idx_by_obj.insert(class_obj, ci);
        self.class_idx_by_proto.insert(proto_obj, ci);
        self.class_by_name.insert(Rc::from(class_name.as_str()), ci);
        self.vector_class_elem.insert(class_obj, elem);
        self.heap.set_prop(class_obj, Rc::from("prototype"), Value::Object(proto_obj));
        self.heap.set_prop(proto_obj, Rc::from("constructor"), Value::Object(class_obj));
        class_obj
    }

    fn vector_default(elem: &VectorElem) -> Value {
        if elem.is_numeric() {
            Value::Number(0.0)
        } else {
            Value::Null
        }
    }

    /// True when class `ci` is `target_ci`, extends it, or implements it
    /// (directly or transitively through an interface).
    fn class_is_or_implements(&self, ci: usize, target_ci: usize, depth: u32) -> bool {
        if depth > 32 {
            return false;
        }
        let target_name = &*self.classes[target_ci].name;
        let target_abc = self.classes[target_ci].abc_id;
        let mut cur = Some(ci);
        for _ in 0..64 {
            let Some(c) = cur else { break };
            // Re-executing `NewClass` builds fresh runtime class objects for
            // the same ABC class definition; they are type-identical.
            if c == target_ci
                || (self.classes[c].abc_id == target_abc
                    && self.classes[c].name == self.classes[target_ci].name)
            {
                return true;
            }
            for iname in &self.classes[c].interfaces {
                if &**iname == target_name {
                    return true;
                }
                if let Some(&ici) = self.class_by_name.get(&**iname) {
                    if self.class_is_or_implements(ici, target_ci, depth + 1) {
                        return true;
                    }
                }
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn value_matches_class_obj(&self, v: &Value, target_ci: usize) -> bool {
        let Value::Object(id) = v else { return false };
        if let Some(&ci) = self.class_idx_by_obj.get(id) {
            // `id` is a class object: it is an instance of `Class`, not of
            // the class it defines (`Test is Test` is false while
            // `Test is Class` and `Test is Object` are true).
            let class_ci = self.class_by_name.get("Class").copied().unwrap_or(ci);
            return self.class_is_or_implements(class_ci, target_ci, 0);
        }
        let mut cur = self.heap.get(*id).and_then(|o| o.prototype);
        for _ in 0..64 {
            let Some(p) = cur else { break };
            if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                return self.class_is_or_implements(ci, target_ci, 0);
            }
            cur = self.heap.get(p).and_then(|o| o.prototype);
        }
        false
    }

    fn value_matches_vector_elem(&self, v: &Value, elem: &VectorElem) -> bool {
        match elem {
            VectorElem::Star => !matches!(v, Value::Undefined),
            VectorElem::Object => !matches!(v, Value::Undefined | Value::Null),
            VectorElem::Int => matches!(v, Value::Number(n) if n.is_finite() && n.fract() == 0.0 && *n >= i32::MIN as f64 && *n <= i32::MAX as f64),
            VectorElem::UInt => matches!(v, Value::Number(n) if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= u32::MAX as f64),
            VectorElem::Number => matches!(v, Value::Number(_)),
            VectorElem::Boolean => matches!(v, Value::Bool(_)),
            VectorElem::String => matches!(v, Value::String(_)),
            VectorElem::Class { class_obj, .. } => {
                let Some(&target_ci) = self.class_idx_by_obj.get(class_obj) else {
                    return false;
                };
                self.value_matches_class_obj(v, target_ci)
            }
            VectorElem::Vector { elem: expected, .. } => {
                let Value::Object(id) = v else { return false };
                self.heap
                    .get(*id)
                    .and_then(|o| o.vector.as_ref())
                    .map(|vec| vec.elem == **expected)
                    .unwrap_or(false)
            }
        }
    }

    fn vector_type_error(&mut self, value: &Value, target: &str, offset: usize) -> Avm2Error {
        let debug = match value {
            Value::Object(id) => {
                if let Some(vec) = self.heap.get(*id).and_then(|o| o.vector.as_ref()) {
                    format!("__AS3__.vec::Vector.<{}>@0", vec.elem.qualified_name())
                } else if let Some(&ci) = self.class_idx_by_obj.get(id) {
                    format!("[class {}]", self.vector_class_display(ci))
                } else {
                    format!("[object Object]@0")
                }
            }
            Value::String(s) => format!("\"{}\"", s),
            other => other.as_string(),
        };
        // Ruffle's qualified-name-for-error joins the package and name
        // with a dot for vector specialisations.
        let target_fmt = if let Some(rest) = target.strip_prefix("__AS3__.vec::") {
            format!("__AS3__.vec.{}", rest)
        } else {
            target.to_string()
        };
        let msg = format!(
            "Error #1034: Type Coercion failed: cannot convert {} to {}.",
            debug, target_fmt
        );
        let err = self.new_error_obj("TypeError", &msg, 1034);
        Avm2Error::Threw { value: err, offset }
    }

    fn vector_coerce_element(
        &mut self,
        abc: &abc::AbcFile,
        elem: &VectorElem,
        value: Value,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        match elem {
            VectorElem::Star | VectorElem::Object => Ok(value),
            VectorElem::Int => {
                let n = self.coerce_to_number_vm(abc, &value, offset)?;
                Ok(Value::Number(f64::from(to_int32(n))))
            }
            VectorElem::UInt => {
                let n = self.coerce_to_number_vm(abc, &value, offset)?;
                Ok(Value::Number(f64::from(to_uint32(n))))
            }
            VectorElem::Number => {
                let n = self.coerce_to_number_vm(abc, &value, offset)?;
                Ok(Value::Number(n))
            }
            VectorElem::Boolean => Ok(Value::Bool(value.as_bool())),
            VectorElem::String => match value {
                Value::Undefined | Value::Null => Ok(Value::Null),
                other => {
                    let s = self.coerce_to_string_vm(abc, &other, offset, 0)?;
                    Ok(Value::String(Rc::from(s)))
                }
            },
            VectorElem::Class { qualified, .. } => {
                if matches!(value, Value::Undefined | Value::Null) {
                    return Ok(Value::Null);
                }
                if self.value_matches_vector_elem(&value, elem) {
                    Ok(value)
                } else {
                    Err(self.vector_type_error(&value, qualified, offset))
                }
            }
            VectorElem::Vector { elem: inner, .. } => {
                if matches!(value, Value::Undefined | Value::Null) {
                    return Ok(Value::Null);
                }
                if self.value_matches_vector_elem(&value, elem) {
                    Ok(value)
                } else {
                    let target = format!("__AS3__.vec::Vector.<{}>", inner.qualified_name());
                    Err(self.vector_type_error(&value, &target, offset))
                }
            }
        }
    }

    fn vector_range_error(&mut self, index: f64, range: usize, offset: usize) -> Avm2Error {
        let msg = format!(
            "Error #1125: The index {} is out of range {}.",
            fmt_number(index),
            range
        );
        let err = self.new_error_obj("RangeError", &msg, 1125);
        Avm2Error::Threw { value: err, offset }
    }

    fn vector_fixed_error(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(
            "RangeError",
            "Error #1126: Cannot change the length of a fixed Vector.",
            1126,
        );
        Avm2Error::Threw { value: err, offset }
    }

    fn vector_reference_error(&mut self, prop: &str, elem: &VectorElem, offset: usize) -> Avm2Error {
        let msg = format!(
            "Error #1069: Property {} not found on __AS3__.vec.Vector.<{}> and there is no default value.",
            prop,
            elem.qualified_name()
        );
        let err = self.new_error_obj("ReferenceError", &msg, 1069);
        Avm2Error::Threw { value: err, offset }
    }

    fn vector_index_name(name: &str) -> Option<usize> {
        let index: f64 = name.parse().ok()?;
        let idx = index as u32;
        if idx as f64 == index {
            Some(idx as usize)
        } else {
            None
        }
    }

    /// Legacy ActionScript 3 vector class aliases (`Vector$int`, etc.).
    fn legacy_vector_alias_elem(name: &str) -> Option<VectorElem> {
        let local = name.rsplit(&['.', ':'][..]).next().unwrap_or(name);
        match local {
            "Vector$int" => Some(VectorElem::Int),
            "Vector$uint" => Some(VectorElem::UInt),
            "Vector$double" => Some(VectorElem::Number),
            "Vector$object" => Some(VectorElem::Star),
            _ => None,
        }
    }

    /// Inner ActionScript wrapper frame used by Flash when `Vector.sort` runs
    /// (`Vector.<T>$/_sort()`).
    fn vector_sort_inner_frame(elem: &VectorElem) -> &'static str {
        match elem {
            VectorElem::Int => "Vector.<int>$/_sort()",
            VectorElem::UInt => "Vector.<uint>$/_sort()",
            VectorElem::Number => "Vector.<Number>$/_sort()",
            _ => "Vector.<*>$/_sort()",
        }
    }

    /// True when `v` is a callable function value (class objects are not
    /// accepted where Flash expects a Function).
    fn is_sort_function(&self, v: &Value) -> bool {
        let Value::Object(id) = v else { return false };
        if self.class_idx_by_obj.contains_key(id) {
            return false;
        }
        self.heap
            .get(*id)
            .map(|o| {
                o.script_method.is_some()
                    || o.native.is_some()
                    || o.builtin.is_some()
                    || o.is_function_obj
            })
            .unwrap_or(false)
    }

    /// Flash `Value` debug representation used in sort argument coercion
    /// errors (`cannot convert <debug> to Function/Number`).
    fn sort_value_debug(&self, v: &Value) -> String {
        match v {
            Value::String(s) => format!("\"{}\"", s),
            Value::Number(n) => fmt_number(*n),
            Value::Bool(b) => if *b { "true".to_string() } else { "false".to_string() },
            Value::Null => "null".to_string(),
            Value::Undefined => "undefined".to_string(),
            Value::Object(id) => {
                if let Some(&ci) = self.class_idx_by_obj.get(id) {
                    return format!("{}$", self.class_display_name(ci));
                }
                if let Some(vec) = self.heap.get(*id).and_then(|o| o.vector.as_ref()) {
                    return format!(
                        "__AS3__.vec::Vector.<{}>@0",
                        vec.elem.qualified_name()
                    );
                }
                if let Some(o) = self.heap.get(*id) {
                    if o.is_array {
                        return "[]@0".to_string();
                    }
                    if o.script_method.is_some()
                        || o.native.is_some()
                        || o.builtin.is_some()
                        || o.is_function_obj
                    {
                        return "Function".to_string();
                    }
                    let mut cur = o.prototype;
                    for _ in 0..MAX_PROTO_DEPTH {
                        let Some(p) = cur else { break };
                        if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                            return format!("{}@0", self.class_display_name(ci));
                        }
                        cur = self.heap.get(p).and_then(|o| o.prototype);
                    }
                }
                "Object@0".to_string()
            }
        }
    }

    fn sort_is_nan_literal(s: &str) -> bool {
        let t = s.trim();
        t.eq_ignore_ascii_case("nan")
            || t.eq_ignore_ascii_case("+nan")
            || t.eq_ignore_ascii_case("-nan")
    }

    /// Numeric coercion used by Vector numeric sort. Flash rejects primitive
    /// non-number values (including numeric-looking strings that do not parse)
    /// with TypeError #1034 instead of ECMAScript ToNumber coercion, while
    /// objects may supply a numeric value via valueOf/toString.
    fn sort_coerce_number(
        &mut self,
        abc: &abc::AbcFile,
        v: &Value,
        offset: usize,
    ) -> Result<f64, Avm2Error> {
        match v {
            Value::Number(n) => Ok(*n),
            Value::String(s) => {
                let n = parse_number_str(s);
                if n.is_nan() && !Self::sort_is_nan_literal(s) {
                    Err(self.vector_type_error(v, "Number", offset))
                } else {
                    Ok(n)
                }
            }
            Value::Bool(_) | Value::Null | Value::Undefined => {
                Err(self.vector_type_error(v, "Number", offset))
            }
            Value::Object(_) => {
                let p = self.to_primitive_vm(abc, v, false, offset, 0)?;
                match p {
                    Value::Number(n) => Ok(n),
                    Value::String(ref s) => {
                        let n = parse_number_str(s);
                        if n.is_nan() && !Self::sort_is_nan_literal(s) {
                            Err(self.vector_type_error(&p, "Number", offset))
                        } else {
                            Ok(n)
                        }
                    }
                    _ => Err(self.vector_type_error(&p, "Number", offset)),
                }
            }
        }
    }

    fn sort_normalize_i32(v: &Value) -> Option<i32> {
        match v {
            Value::Number(n)
                if n.is_finite()
                    && n.fract() == 0.0
                    && *n >= -(1i32 << 28) as f64
                    && *n < (1i32 << 28) as f64 =>
            {
                Some(*n as i32)
            }
            _ => None,
        }
    }

    fn sort_numeric_compare(
        &mut self,
        abc: &abc::AbcFile,
        a: &Value,
        b: &Value,
        offset: usize,
    ) -> Result<Ordering, Avm2Error> {
        if self.swf_version < 11 {
            if let (Some(x), Some(y)) = (Self::sort_normalize_i32(a), Self::sort_normalize_i32(b)) {
                let ax = x.wrapping_shl(3) | 6;
                let by = y.wrapping_shl(3) | 6;
                return Ok(ax.wrapping_sub(by).cmp(&0));
            }
        }
        let na = self.sort_coerce_number(abc, a, offset)?;
        let nb = self.sort_coerce_number(abc, b, offset)?;
        if na.is_nan() && nb.is_nan() {
            Ok(Ordering::Equal)
        } else if na.is_nan() {
            Ok(Ordering::Greater)
        } else if nb.is_nan() {
            Ok(Ordering::Less)
        } else {
            Ok(na.partial_cmp(&nb).unwrap())
        }
    }

    fn vector_element_of(&self, id: ObjId) -> Option<VectorElem> {
        self.heap.get(id).and_then(|o| o.vector.as_ref()).map(|v| v.elem.clone())
    }

    fn sort_type_error(&mut self, value: &Value, target: &str, offset: usize) -> Avm2Error {
        let debug = self.sort_value_debug(value);
        let msg = format!(
            "Error #1034: Type Coercion failed: cannot convert {} to {}.",
            debug, target
        );
        let err = self.new_error_obj("TypeError", &msg, 1034);
        Avm2Error::Threw { value: err, offset }
    }

    /// Numeric coercion for `Array.sort(Array.NUMERIC)`: booleans and null
    /// use their ECMAScript numeric values, strings must parse strictly (Flash
    /// throws #1034 for non-numeric strings), and objects go through
    /// ToPrimitive.
    fn array_sort_number(
        &mut self,
        abc: &abc::AbcFile,
        v: &Value,
        offset: usize,
    ) -> Result<f64, Avm2Error> {
        match v {
            Value::Number(n) => Ok(*n),
            Value::String(s) => {
                let n = parse_number_str(s);
                if n.is_nan() && !Self::sort_is_nan_literal(s) {
                    Err(self.vector_type_error(v, "Number", offset))
                } else {
                    Ok(n)
                }
            }
            Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            Value::Null => Ok(0.0),
            Value::Undefined => Ok(f64::NAN),
            Value::Object(_) => {
                let p = self.to_primitive_vm(abc, v, false, offset, 0)?;
                self.array_sort_number(abc, &p, offset)
            }
        }
    }

    fn array_sort_numeric_compare(
        &mut self,
        abc: &abc::AbcFile,
        a: &Value,
        b: &Value,
        offset: usize,
    ) -> Result<Ordering, Avm2Error> {
        if self.swf_version < 11 {
            if let (Some(x), Some(y)) = (Self::sort_normalize_i32(a), Self::sort_normalize_i32(b)) {
                let ax = x.wrapping_shl(3) | 6;
                let by = y.wrapping_shl(3) | 6;
                return Ok(ax.wrapping_sub(by).cmp(&0));
            }
        }
        let na = self.array_sort_number(abc, a, offset)?;
        let nb = self.array_sort_number(abc, b, offset)?;
        if na.is_nan() && nb.is_nan() {
            Ok(Ordering::Equal)
        } else if na.is_nan() {
            Ok(Ordering::Greater)
        } else if nb.is_nan() {
            Ok(Ordering::Less)
        } else {
            Ok(na.partial_cmp(&nb).unwrap())
        }
    }

    /// ECMAScript ToNumber used by `Array.sortOn` numeric field comparison
    /// (non-numeric strings yield NaN instead of throwing).
    fn array_sorton_number(
        &mut self,
        abc: &abc::AbcFile,
        v: &Value,
        offset: usize,
    ) -> Result<f64, Avm2Error> {
        match v {
            Value::Number(n) => Ok(*n),
            Value::String(s) => Ok(parse_number_str(s)),
            Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            Value::Null => Ok(0.0),
            Value::Undefined => Ok(f64::NAN),
            Value::Object(_) => {
                let p = self.to_primitive_vm(abc, v, false, offset, 0)?;
                self.array_sorton_number(abc, &p, offset)
            }
        }
    }

    fn array_sorton_numeric_compare(
        &mut self,
        abc: &abc::AbcFile,
        a: &Value,
        b: &Value,
        offset: usize,
    ) -> Result<Ordering, Avm2Error> {
        if self.swf_version < 11 {
            if let (Some(x), Some(y)) = (Self::sort_normalize_i32(a), Self::sort_normalize_i32(b)) {
                let ax = x.wrapping_shl(3) | 6;
                let by = y.wrapping_shl(3) | 6;
                return Ok(ax.wrapping_sub(by).cmp(&0));
            }
        }
        let na = self.array_sorton_number(abc, a, offset)?;
        let nb = self.array_sorton_number(abc, b, offset)?;
        if na.is_nan() && nb.is_nan() {
            Ok(Ordering::Equal)
        } else if na.is_nan() {
            Ok(Ordering::Greater)
        } else if nb.is_nan() {
            Ok(Ordering::Less)
        } else {
            Ok(na.partial_cmp(&nb).unwrap())
        }
    }

    fn sort_on_field(
        &mut self,
        abc: &abc::AbcFile,
        obj: &Value,
        field: &str,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        match obj {
            Value::Undefined | Value::Null => Ok(Value::Undefined),
            _ => self.resolve_property_ext(abc, obj, field, offset, false, false),
        }
    }

    fn array_own_get(&self, id: ObjId, idx: usize) -> Option<Value> {
        self.heap
            .get(id)?
            .props
            .iter()
            .find(|(k, _)| array_index_from_key(k) == Some(idx))
            .map(|(_, v)| v.clone())
    }

    fn array_sort_inner<F>(
        &mut self,
        values: &mut [(usize, Value)],
        options: u8,
        mut sort_func: F,
    ) -> Result<bool, Avm2Error>
    where
        F: FnMut(&mut Self, &Value, &Value) -> Result<Ordering, Avm2Error>,
    {
        let mut unique_satisfied = true;
        {
            let mut cmp = |a: &(usize, Value), b: &(usize, Value)| -> Result<Ordering, Avm2Error> {
                let ua = &a.1;
                let ub = &b.1;
                if matches!(ua, Value::Undefined) && matches!(ub, Value::Undefined) {
                    unique_satisfied = false;
                    return Ok(Ordering::Equal);
                } else if matches!(ua, Value::Undefined) {
                    return Ok(Ordering::Greater);
                } else if matches!(ub, Value::Undefined) {
                    return Ok(Ordering::Less);
                }
                let ord = sort_func(self, ua, ub)?;
                if ord == Ordering::Equal {
                    unique_satisfied = false;
                    Ok(Ordering::Equal)
                } else if options & 2 != 0 {
                    Ok(ord.reverse())
                } else {
                    Ok(ord)
                }
            };
            qsort_by(values, &mut cmp)?;
        }
        Ok(options & 4 == 0 || unique_satisfied)
    }

    fn array_sort_finish(
        &mut self,
        id: ObjId,
        receiver: &Value,
        options: u8,
        unique_satisfied: bool,
        values: Vec<(usize, Value)>,
    ) -> Result<Value, Avm2Error> {
        if !unique_satisfied {
            return Ok(Value::Number(0.0));
        }
        if options & 8 != 0 {
            let indices: Vec<Value> = values
                .iter()
                .map(|(i, _)| Value::Number(*i as f64))
                .collect();
            return Ok(self.new_array_with(indices, None));
        }
        let new_len = values.len();
        let mut entries: Vec<(usize, Value)> = Vec::with_capacity(new_len);
        for (pos, (src, v)) in values.into_iter().enumerate() {
            if let Some(old) = self.array_own_get(id, src) {
                entries.push((pos, old));
            } else if !matches!(v, Value::Undefined) {
                entries.push((pos, v));
            }
        }
        let extras: Vec<(Rc<str>, Value)> = self
            .heap
            .get(id)
            .map(|o| {
                o.props
                    .iter()
                    .filter(|(k, _)| array_index_from_key(k).is_none() && &**k != "length")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let mut props = extras;
        for (i, v) in entries {
            props.push((Rc::from(i.to_string()), v));
        }
        props.push((Rc::from("length"), Value::Number(new_len as f64)));
        if let Some(o) = self.heap.get_mut(id) {
            o.props = props;
        }
        Ok(receiver.clone())
    }


    fn new_vector_value(&mut self, elem: VectorElem, fixed: bool, items: Vec<Value>) -> Value {
        let class_obj = self.ensure_vector_class(elem.clone());
        let proto = self
            .class_idx_by_obj
            .get(&class_obj)
            .map(|ci| self.classes[*ci].proto_obj);
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            vector: Some(VectorObj { elem, fixed, items }),
            ..Default::default()
        });
        Value::Object(id)
    }

    fn vector_write_items(&mut self, id: ObjId, items: Vec<Value>) {
        if let Some(vec) = self.heap.get_mut(id).and_then(|o| o.vector.as_mut()) {
            vec.items = items;
        }
    }

    fn vector_call_handler(
        &mut self,
        abc: &abc::AbcFile,
        class_id: ObjId,
        args: Vec<Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let elem = self
            .vector_class_elem
            .get(&class_id)
            .cloned()
            .unwrap_or(VectorElem::Star);
        if args.len() != 1 {
            let msg = format!(
                "Error #1112: Argument count mismatch on class coercion.  Expected 1, got {}.",
                args.len()
            );
            let err = self.new_error_obj("ArgumentError", &msg, 1112);
            return Err(Avm2Error::Threw { value: err, offset });
        }
        let arg = args[0].clone();
        if let Value::Object(arg_id) = &arg {
            if let Some(vec) = self.heap.get(*arg_id).and_then(|o| o.vector.as_ref()) {
                if vec.elem == elem {
                    return Ok(arg);
                }
            }
        }
        let Value::Object(arg_id) = arg.clone() else {
            let target = format!(
                "__AS3__.vec::Vector.<{}>",
                elem.qualified_name()
            );
            return Err(self.vector_type_error(&arg, &target, offset));
        };
        let length = self
            .resolve_property(abc, &arg, "length", offset)?
            .as_uint32() as usize;
        let mut items = Vec::with_capacity(length.min(1 << 20));
        for i in 0..length {
            let item = self.resolve_property(abc, &arg, &i.to_string(), offset)?;
            let coerced = self.vector_coerce_element(abc, &elem, item, offset)?;
            let v = match coerced {
                Value::Undefined | Value::Null => Self::vector_default(&elem),
                v => v,
            };
            items.push(v);
        }
        let _ = arg_id;
        Ok(self.new_vector_value(elem, false, items))
    }

}
