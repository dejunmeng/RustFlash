/// Close the current subpath (if any) before a new subpath starts.
fn gfx_close_open_subpath(st: &mut DisplayObject) {
    if let (Some(start), Some(last)) = (st.gfx_path_start, st.gfx_path_last) {
        if (last.0 - start.0).abs() > 1e-6 || (last.1 - start.1).abs() > 1e-6 {
            st.gfx_path.push(GfxEdge::Line {
                x0: last.0,
                y0: last.1,
                x1: start.0,
                y1: start.1,
            });
        }
    }
}

fn gfx_begin_subpath(st: &mut DisplayObject, x: f64, y: f64) {
    if st.gfx_fill_active {
        gfx_close_open_subpath(st);
        st.gfx_path_start = Some((x, y));
        st.gfx_path_last = Some((x, y));
    }
}

fn gfx_path_segment(st: &mut DisplayObject, x0: f64, y0: f64, x1: f64, y1: f64) {
    if st.gfx_fill_active {
        if st.gfx_path_start.is_none() {
            st.gfx_path_start = Some((x0, y0));
        }
        st.gfx_path.push(GfxEdge::Line { x0, y0, x1, y1 });
        st.gfx_path_last = Some((x1, y1));
    }
    if st.gfx_line_width > 0.0 {
        st.gfx_draws.push(GfxDraw::Stroke {
            color: st.gfx_line_color,
            alpha: st.gfx_line_alpha,
            width: st.gfx_line_width,
            edges: vec![GfxEdge::Line { x0, y0, x1, y1 }],
        });
    }
}

fn gfx_finish_fill_path(st: &mut DisplayObject) {
    if st.gfx_fill_active {
        gfx_close_open_subpath(st);
        let edges = std::mem::take(&mut st.gfx_path);
        if std::env::var("RF_DEBUG_RENDER").is_ok() {
            eprintln!("RF_GFX finish color={:06x} alpha={} edges={}", st.gfx_fill_color, st.gfx_fill_alpha, edges.len());
        }
        if !edges.is_empty() {
            st.gfx_draws.push(GfxDraw::Fill {
                color: st.gfx_fill_color,
                alpha: st.gfx_fill_alpha,
                edges,
            });
        }
    } else {
        st.gfx_path.clear();
    }
    st.gfx_path_start = None;
    st.gfx_path_last = None;
}

impl Avm2 {
    fn call_bitmapdata_op(
        &mut self,
        abc: &abc::AbcFile,
        op: BitmapDataOp,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = receiver else {
            return Ok(Value::Undefined);
        };
        let id = *id;
        let Some(bd) = self.heap.get(id).and_then(|o| o.bitmap_data.clone()) else {
            return Ok(Value::Undefined);
        };
        let ret = match op {
            BitmapDataOp::GetPixel | BitmapDataOp::GetPixel32 => {
                let x = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let y = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                let val = if x >= 0 && y >= 0 {
                    if op == BitmapDataOp::GetPixel {
                        bd.get_pixel(x as u32, y as u32)
                    } else {
                        bd.get_pixel32(x as u32, y as u32)
                    }
                } else {
                    Ok(0)
                };
                match val {
                    Ok(v) => Value::Number(v as f64),
                    Err(e) => return Err(self.bitmapdata_err(e, offset)),
                }
            }
            BitmapDataOp::SetPixel | BitmapDataOp::SetPixel32 => {
                let x = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let y = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                let color = args.get(2).map(|v| v.as_uint32()).unwrap_or(0);
                let mut nb = bd;
                let r = if x >= 0 && y >= 0 {
                    if op == BitmapDataOp::SetPixel {
                        nb.set_pixel(x as u32, y as u32, color)
                    } else {
                        nb.set_pixel32(x as u32, y as u32, color)
                    }
                } else {
                    Ok(())
                };
                if let Err(e) = r {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::FillRect => {
                let rect = self.bd_rect_arg(args, 0);
                let color = args.get(1).map(|v| v.as_uint32()).unwrap_or(0);
                let mut nb = bd;
                if let Err(e) = nb.fill_rect(&rect, color) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::Scroll => {
                let dx = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let dy = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                let mut nb = bd;
                if let Err(e) = nb.scroll(dx, dy) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::Clone => {
                let mut nb = bd;
                match nb.clone_data() {
                    Ok(clone) => {
                        let proto = self.class_proto_obj("BitmapData");
                        let cid = self.heap.allocate(ScriptObject {
                            prototype: proto,
                            bitmap_data: Some(clone),
                            ..Default::default()
                        });
                        Value::Object(cid)
                    }
                    Err(e) => return Err(self.bitmapdata_err(e, offset)),
                }
            }
            BitmapDataOp::Dispose => {
                let mut nb = bd;
                nb.dispose();
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::Lock => {
                let mut nb = bd;
                if let Err(e) = nb.lock() {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::Unlock => {
                let mut nb = bd;
                if let Err(e) = nb.unlock() {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::GetPixels => {
                self.bd_alive(&bd, offset)?;
                let _ = self.bd_arg_obj(args, 0, "rect", offset)?;
                let rect = self.bd_rect_arg(args, 0);
                let mut out = Vec::new();
                if let Err(e) = bd.get_pixels(&rect, &mut out) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                self.new_bytearray_value(out)
            }
            BitmapDataOp::SetPixels => {
                let _ = self.bd_arg_obj(args, 0, "rect", offset)?;
                let ba_id = self.bd_arg_obj(args, 1, "inputByteArray", offset)?;
                let rect = self.bd_rect_arg(args, 0);
                let (x, y, w, h) = rect.to_int_rect();
                let x_min = x.max(0);
                let y_min = y.max(0);
                let x_max = x.saturating_add(w).min(bd.width().unwrap_or(0) as i32);
                let y_max = y.saturating_add(h).min(bd.height().unwrap_or(0) as i32);
                let consumed = (x_max - x_min).max(0) as usize * (y_max - y_min).max(0) as usize * 4;
                let (pos, slice) = {
                    let ba = self
                        .heap
                        .get(ba_id)
                        .and_then(|o| o.bytearray.as_ref());
                    match ba {
                        Some(ba) => {
                            let pos = ba.position.min(ba.bytes.len());
                            let end = (pos + consumed).min(ba.bytes.len());
                            (ba.position, ba.bytes[pos..end].to_vec())
                        }
                        None => (0, Vec::new()),
                    }
                };
                if consumed > slice.len() {
                    let complete = slice.len() / 4 * 4;
                    if complete > 0 {
                        let clipped = crate::avm2_bitmapdata::Rect::new(
                            x_min as f64,
                            y_min as f64,
                            (x_max - x_min).max(0) as f64,
                            (y_max - y_min).max(0) as f64,
                        );
                        let mut full = Vec::new();
                        if bd.get_pixels(&clipped, &mut full).is_ok() && full.len() == consumed {
                            full[..complete].copy_from_slice(&slice[..complete]);
                            let mut nb = bd;
                            if nb.set_pixels(&rect, &full).is_ok() {
                                if let Some(o) = self.heap.get_mut(id) {
                                    o.bitmap_data = Some(nb);
                                }
                            }
                        }
                    }
                    if let Some(ba) = self.ba_mut(ba_id) {
                        ba.position = (pos + complete).min(ba.bytes.len());
                    }
                    return Err(self.ba_eof(offset));
                }
                let mut nb = bd;
                if let Err(e) = nb.set_pixels(&rect, &slice) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                if let Some(ba) = self.ba_mut(ba_id) {
                    ba.position = (pos + consumed).min(ba.bytes.len().max(pos + consumed));
                }
                Value::Undefined
            }
            BitmapDataOp::GetVector => {
                self.bd_alive(&bd, offset)?;
                let _ = self.bd_arg_obj(args, 0, "rect", offset)?;
                let rect = self.bd_rect_arg(args, 0);
                match bd.get_vector(&rect) {
                    Ok(vals) => {
                        let items = vals.into_iter().map(|v| Value::Number(v as f64)).collect();
                        self.new_vector_value(VectorElem::UInt, false, items)
                    }
                    Err(e) => return Err(self.bitmapdata_err(e, offset)),
                }
            }
            BitmapDataOp::SetVector => {
                let _ = self.bd_arg_obj(args, 0, "rect", offset)?;
                let vec_id = self.bd_arg_obj(args, 1, "imputVector", offset)?;
                let rect = self.bd_rect_arg(args, 0);
                let values: Vec<u32> = self
                    .heap
                    .get(vec_id)
                    .and_then(|o| o.vector.as_ref())
                    .map(|v| v.items.iter().map(|it| it.as_uint32()).collect())
                    .unwrap_or_default();
                let mut nb = bd;
                if let Err(e) = nb.set_vector(&rect, &values) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::CopyPixels => {
                self.bd_alive(&bd, offset)?;
                let src_id = self.bd_arg_obj(args, 0, "sourceBitmapData", offset)?;
                let _ = self.bd_arg_obj(args, 1, "sourceRect", offset)?;
                let _ = self.bd_arg_obj(args, 2, "destPoint", offset)?;
                let srect = self.bd_rect_arg(args, 1);
                let dpoint = self.bd_point_arg(args, 2);
                let src = self.heap.get(src_id).and_then(|o| o.bitmap_data.clone());
                let Some(src) = src else {
                    return Ok(Value::Undefined);
                };
                self.bd_alive(&src, offset)?;
                let alpha_src = match args.get(3) {
                    Some(Value::Object(aid)) => {
                        self.heap.get(*aid).and_then(|o| o.bitmap_data.clone())
                    }
                    _ => None,
                };
                let alpha_point = match args.get(4) {
                    Some(Value::Object(_)) => Some(self.bd_point_arg(args, 4)),
                    _ => None,
                };
                let merge_alpha = args.get(5).map(|v| v.as_bool()).unwrap_or(false);
                let mut nb = bd;
                if let Err(e) = nb.copy_pixels(
                    &src,
                    &srect,
                    &dpoint,
                    alpha_src.as_ref(),
                    alpha_point.as_ref(),
                    merge_alpha,
                ) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::CopyChannel => {
                self.bd_alive(&bd, offset)?;
                let src_id = self.bd_arg_obj(args, 0, "sourceBitmapData", offset)?;
                let _ = self.bd_arg_obj(args, 1, "sourceRect", offset)?;
                let _ = self.bd_arg_obj(args, 2, "destPoint", offset)?;
                let srect = self.bd_rect_arg(args, 1);
                let dpoint = self.bd_point_arg(args, 2);
                let src = self.heap.get(src_id).and_then(|o| o.bitmap_data.clone());
                let Some(src) = src else {
                    return Ok(Value::Undefined);
                };
                let sc = args.get(3).map(|v| v.as_uint32()).unwrap_or(1);
                let dc = args.get(4).map(|v| v.as_uint32()).unwrap_or(1);
                let mut nb = bd;
                if let Err(e) = nb.copy_channel(&src, &srect, &dpoint, sc, dc) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::ColorTransform => {
                if bd.is_disposed() {
                    return Ok(Value::Undefined);
                }
                let _ = self.bd_arg_obj(args, 0, "rect", offset)?;
                let ct_id = self.bd_arg_obj(args, 1, "colorTransform", offset)?;
                let rect = self.bd_rect_arg(args, 0);
                let g = |n: &str, d: f64| {
                    self.heap.lookup(ct_id, n).map(|v| v.as_number()).unwrap_or(d)
                };
                let ct = crate::avm2_bitmapdata::ColorTransformParams::new(
                    g("redMultiplier", 1.0),
                    g("greenMultiplier", 1.0),
                    g("blueMultiplier", 1.0),
                    g("alphaMultiplier", 1.0),
                    g("redOffset", 0.0),
                    g("greenOffset", 0.0),
                    g("blueOffset", 0.0),
                    g("alphaOffset", 0.0),
                );
                let mut nb = bd;
                if let Err(e) = nb.color_transform(&rect, &ct) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::Compare => {
                let other_id = self.bd_arg_obj(args, 0, "otherBitmapData", offset)?;
                let src = self
                    .heap
                    .get(other_id)
                    .and_then(|o| o.bitmap_data.clone());
                let Some(src) = src else {
                    return Ok(Value::Number(-2.0));
                };
                if bd.is_disposed() {
                    return Ok(Value::Number(-1.0));
                }
                if src.is_disposed() {
                    return Ok(Value::Number(-2.0));
                }
                let (w, h) = match (bd.width(), bd.height()) {
                    (Ok(w), Ok(h)) => (w, h),
                    _ => return Ok(Value::Number(-1.0)),
                };
                let (ow, oh) = match (src.width(), src.height()) {
                    (Ok(w), Ok(h)) => (w, h),
                    _ => return Ok(Value::Number(-2.0)),
                };
                if w != ow {
                    return Ok(Value::Number(-3.0));
                }
                if h != oh {
                    return Ok(Value::Number(-4.0));
                }
                let rect = crate::avm2_bitmapdata::Rect::new(0.0, 0.0, w as f64, h as f64);
                let left = bd.get_vector(&rect).unwrap_or_default();
                let right = src.get_vector(&rect).unwrap_or_default();
                let mut different = false;
                let mut pixels = Vec::with_capacity(left.len());
                for (&a, &b) in left.iter().zip(right.iter()) {
                    if a == b {
                        pixels.push(0u32);
                        continue;
                    }
                    let (ar, ag, ab, aa) = (
                        (a >> 16) & 0xFF,
                        (a >> 8) & 0xFF,
                        a & 0xFF,
                        (a >> 24) & 0xFF,
                    );
                    let (br, bg, bb, ba) = (
                        (b >> 16) & 0xFF,
                        (b >> 8) & 0xFF,
                        b & 0xFF,
                        (b >> 24) & 0xFF,
                    );
                    different = true;
                    if (ar, ag, ab) != (br, bg, bb) {
                        let dr = ar.wrapping_sub(br);
                        let dg = ag.wrapping_sub(bg);
                        let db = ab.wrapping_sub(bb);
                        pixels.push(0xFF00_0000 | (dr << 16) | (dg << 8) | db);
                    } else {
                        let da = aa.wrapping_sub(ba);
                        pixels.push((da << 24) | (da << 16) | (da << 8) | da);
                    }
                }
                if different {
                    match crate::avm2_bitmapdata::BitmapData::from_argb_pixels(w, h, true, pixels) {
                        Ok(diff) => {
                            let proto = self.class_proto_obj("BitmapData");
                            let cid = self.heap.allocate(ScriptObject {
                                prototype: proto,
                                bitmap_data: Some(diff),
                                ..Default::default()
                            });
                            Value::Object(cid)
                        }
                        Err(e) => return Err(self.bitmapdata_err(e, offset)),
                    }
                } else {
                    Value::Number(0.0)
                }
            }
            BitmapDataOp::HitTest => {
                if bd.is_disposed() {
                    return Ok(Value::Bool(false));
                }
                let point_xy = |this: &Self, vid: ObjId| -> (i32, i32) {
                    let x = this
                        .heap
                        .lookup(vid, "x")
                        .map(|v| v.as_int32())
                        .unwrap_or(0);
                    let y = this
                        .heap
                        .lookup(vid, "y")
                        .map(|v| v.as_int32())
                        .unwrap_or(0);
                    (x, y)
                };
                let first_id = match args.first() {
                    Some(Value::Object(pid)) => *pid,
                    _ => {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #2007: Parameter firstPoint must be non-null.",
                            2007,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                };
                let (fx, fy) = point_xy(self, first_id);
                let first_thr = args
                    .get(1)
                    .map(|v| v.as_uint32())
                    .unwrap_or(0)
                    .min(255) as u8;
                let second_id = match args.get(2) {
                    Some(Value::Object(oid)) => *oid,
                    _ => {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2005: Parameter 0 is of the incorrect type. Should be type BitmapData.",
                            2005,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                };
                let second_proto = self.heap.get(second_id).and_then(|o| o.prototype);
                if second_proto == self.class_proto_obj("Point") {
                    let (px, py) = point_xy(self, second_id);
                    let tx = px - fx;
                    let ty = py - fy;
                    let w = bd.width().unwrap_or(0) as i32;
                    let h = bd.height().unwrap_or(0) as i32;
                    let hit = if tx >= 0 && ty >= 0 && tx < w && ty < h {
                        let alpha = bd
                            .get_pixel32(tx as u32, ty as u32)
                            .map(|c| (c >> 24) as u8)
                            .unwrap_or(0);
                        alpha >= first_thr.max(1)
                    } else {
                        false
                    };
                    Value::Bool(hit)
                } else if second_proto == self.class_proto_obj("Rectangle") {
                    let n = |k: &str| {
                        self.heap
                            .lookup(second_id, k)
                            .map(|v| v.as_int32())
                            .unwrap_or(0)
                    };
                    let rx = n("x");
                    let ry = n("y");
                    let rw = n("width");
                    let rh = n("height");
                    let x0 = (rx - fx).max(0);
                    let y0 = (ry - fy).max(0);
                    let w = bd.width().unwrap_or(0) as i32;
                    let h = bd.height().unwrap_or(0) as i32;
                    let x1 = (rx - fx).saturating_add(rw).min(w);
                    let y1 = (ry - fy).saturating_add(rh).min(h);
                    let mut hit = false;
                    'outer: for yy in y0..y1 {
                        for xx in x0..x1 {
                            let alpha = bd
                                .get_pixel32(xx as u32, yy as u32)
                                .map(|c| (c >> 24) as u8)
                                .unwrap_or(0);
                            if alpha >= first_thr {
                                hit = true;
                                break 'outer;
                            }
                        }
                    }
                    Value::Bool(hit)
                } else {
                    let other_bd: Option<crate::avm2_bitmapdata::BitmapData>;
                    let other_is_bitmap = self
                        .heap
                        .get(second_id)
                        .map(|o| o.bitmap.is_some())
                        .unwrap_or(false);
                    if other_is_bitmap {
                        let other_data = self
                            .heap
                            .get(second_id)
                            .and_then(|o| o.bitmap.as_ref())
                            .and_then(|b| b.bitmap_data);
                        match other_data.and_then(|d| {
                            self.heap.get(d).and_then(|o| {
                                o.bitmap_data.as_ref().map(|bd| (d, bd.clone()))
                            })
                        }) {
                            Some((d, _)) => {
                                let disposed = self
                                    .heap
                                    .get(d)
                                    .and_then(|o| o.bitmap_data.as_ref())
                                    .map(|b| b.is_disposed())
                                    .unwrap_or(true);
                                if disposed {
                                    return Err(self.bitmapdata_err(
                                        crate::avm2_bitmapdata::BitmapDataError::InvalidBitmapData,
                                        offset,
                                    ));
                                }
                                other_bd = self
                                    .heap
                                    .get(d)
                                    .and_then(|o| o.bitmap_data.clone());
                            }
                            None => other_bd = None,
                        }
                    } else if let Some(ob) =
                        self.heap.get(second_id).and_then(|o| o.bitmap_data.clone())
                    {
                        if ob.is_disposed() {
                            return Err(self.bitmapdata_err(
                                crate::avm2_bitmapdata::BitmapDataError::InvalidBitmapData,
                                offset,
                            ));
                        }
                        other_bd = Some(ob);
                    } else {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2005: Parameter 0 is of the incorrect type. Should be type BitmapData.",
                            2005,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    let Some(other) = other_bd else {
                        return Ok(Value::Bool(false));
                    };
                    let second_point_id = match args.get(3) {
                        Some(Value::Object(pid)) => *pid,
                        _ => {
                            let err = self.new_error_obj(
                                "TypeError",
                                "Error #2007: Parameter secondBitmapDataPoint must be non-null.",
                                2007,
                            );
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                    };
                    let (sx, sy) = point_xy(self, second_point_id);
                    let second_thr = args
                        .get(4)
                        .map(|v| v.as_uint32())
                        .unwrap_or(1)
                        .min(255) as u8;
                    let xd = sx - fx;
                    let yd = sy - fy;
                    let self_w = bd.width().unwrap_or(0) as i32;
                    let self_h = bd.height().unwrap_or(0) as i32;
                    let test_w = other.width().unwrap_or(0) as i32;
                    let test_h = other.height().unwrap_or(0) as i32;
                    let (self_x0, test_x0, width) = if xd < 0 {
                        (0, (-xd) as u32, self_w.min(test_w + xd).max(0) as u32)
                    } else {
                        (
                            xd as u32,
                            0,
                            test_w.min(self_w - xd).max(0) as u32,
                        )
                    };
                    let (self_y0, test_y0, height) = if yd < 0 {
                        (0, (-yd) as u32, self_h.min(test_h + yd).max(0) as u32)
                    } else {
                        (
                            yd as u32,
                            0,
                            test_h.min(self_h - yd).max(0) as u32,
                        )
                    };
                    let mut hit = false;
                    'ov: for yy in 0..height {
                        for xx in 0..width {
                            let a1 = bd
                                .get_pixel32(self_x0 + xx, self_y0 + yy)
                                .map(|c| (c >> 24) as u8)
                                .unwrap_or(0);
                            if a1 < first_thr {
                                continue;
                            }
                            let a2 = other
                                .get_pixel32(test_x0 + xx, test_y0 + yy)
                                .map(|c| (c >> 24) as u8)
                                .unwrap_or(0);
                            if a2 >= second_thr {
                                hit = true;
                                break 'ov;
                            }
                        }
                    }
                    Value::Bool(hit)
                }
            }
            BitmapDataOp::FloodFill => {
                let x = args.first().map(|v| v.as_uint32()).unwrap_or(0);
                let y = args.get(1).map(|v| v.as_uint32()).unwrap_or(0);
                let color = args.get(2).map(|v| v.as_uint32()).unwrap_or(0);
                let mut nb = bd;
                if let Err(e) = nb.flood_fill(x, y, color) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::Threshold => {
                self.bd_alive(&bd, offset)?;
                let src_id = self.bd_arg_obj(args, 0, "sourceBitmapData", offset)?;
                let _ = self.bd_arg_obj(args, 1, "sourceRect", offset)?;
                let _ = self.bd_arg_obj(args, 2, "destPoint", offset)?;
                let op_s = match args.get(3) {
                    Some(Value::Undefined) | Some(Value::Null) | None => {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #2007: Parameter operationStr must be non-null.",
                            2007,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    Some(v) => self.value_to_string(v),
                };
                let op_num = match op_s.as_str() {
                    "==" => 0u32,
                    "!=" => 1,
                    "<" => 2,
                    "<=" => 3,
                    ">" => 4,
                    ">=" => 5,
                    _ => {
                        return Err(self.bitmapdata_err(
                            crate::avm2_bitmapdata::BitmapDataError::InvalidThresholdOperation(99),
                            offset,
                        ));
                    }
                };
                let srect = self.bd_rect_arg(args, 1);
                let dpoint = self.bd_point_arg(args, 2);
                let src = self.heap.get(src_id).and_then(|o| o.bitmap_data.clone());
                let Some(src) = src else {
                    return Ok(Value::Undefined);
                };
                let threshold = args.get(4).map(|v| v.as_uint32()).unwrap_or(0);
                let color = args.get(5).map(|v| v.as_uint32()).unwrap_or(0);
                let mask = args.get(6).map(|v| v.as_uint32()).unwrap_or(0);
                let copy_source = args.get(7).map(|v| v.as_bool()).unwrap_or(false);
                let mut nb = bd;
                let modified = match nb.threshold(
                    &src,
                    &srect,
                    &dpoint,
                    op_num,
                    threshold,
                    color,
                    mask,
                    copy_source,
                ) {
                    Ok(n) => n,
                    Err(e) => return Err(self.bitmapdata_err(e, offset)),
                };
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Number(modified as f64)
            }
            BitmapDataOp::Merge => {
                if bd.is_disposed() {
                    return Ok(Value::Undefined);
                }
                let src_id = self.bd_arg_obj(args, 0, "sourceBitmapData", offset)?;
                let _ = self.bd_arg_obj(args, 1, "sourceRect", offset)?;
                let _ = self.bd_arg_obj(args, 2, "destPoint", offset)?;
                let src = self.heap.get(src_id).and_then(|o| o.bitmap_data.clone());
                let Some(src) = src else {
                    return Ok(Value::Undefined);
                };
                let srect = self.bd_rect_arg(args, 1);
                let dpoint = self.bd_point_arg(args, 2);
                let mult = |i: usize| -> u32 {
                    args.get(i)
                        .map(|v| v.as_int32().clamp(0, 256) as u32)
                        .unwrap_or(0)
                };
                let r = mult(3);
                let g = mult(4);
                let b = mult(5);
                let a = mult(6);
                if src.is_disposed() {
                    return Ok(Value::Undefined);
                }
                let mut nb = bd;
                if let Err(e) = nb.merge(&src, &srect, &dpoint, r, g, b, a) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::PaletteMap => {
                self.bd_alive(&bd, offset)?;
                let src_id = self.bd_arg_obj(args, 0, "sourceBitmapData", offset)?;
                let _ = self.bd_arg_obj(args, 1, "sourceRect", offset)?;
                let _ = self.bd_arg_obj(args, 2, "destPoint", offset)?;
                let src = self
                    .heap
                    .get(src_id)
                    .and_then(|o| o.bitmap_data.clone())
                    .ok_or_else(|| {
                        self.bitmapdata_err(crate::avm2_bitmapdata::BitmapDataError::InvalidBitmapData, offset)
                    })?;
                self.bd_alive(&src, offset)?;
                let srect = self.bd_rect_arg(args, 1);
                let dpoint = self.bd_point_arg(args, 2);
                // Extract up to 4 channel arrays sequentially. Coercing an
                // element can run user code that mutates arrays/later
                // channels, so each channel is snapshotted and read lazily.
                let mut channels: [Option<Vec<u32>>; 4] = [None, None, None, None];
                for (ci, arg_idx) in [3usize, 4, 5, 6].into_iter().enumerate() {
                    let arr_id = match args.get(arg_idx) {
                        Some(Value::Object(aid)) => *aid,
                        _ => continue,
                    };
                    let len = self.array_length_of(arr_id).min(256);
                    let mut values = vec![0u32; 256];
                    for i in 0..len {
                        let key = i.to_string();
                        let own = self.heap.get(arr_id).and_then(|o| {
                            o.props
                                .iter()
                                .find(|(k, _)| &**k == key.as_str())
                                .map(|(_, v)| v.clone())
                        });
                        let element = match own {
                            Some(v) => v,
                            None => match self.heap.get(arr_id).and_then(|o| o.prototype) {
                                Some(p) => {
                                    self.heap.lookup(p, &key).unwrap_or(Value::Undefined)
                                }
                                None => Value::Undefined,
                            },
                        };
                        let n = self.coerce_to_number_vm(abc, &element, offset)?;
                        values[i] = crate::avm2_bitmapdata::to_u32(n);
                    }
                    channels[ci] = Some(values);
                }
                let mut nb = bd;
                if let Err(e) = nb.palette_map_channels(
                    &src,
                    &srect,
                    &dpoint,
                    channels[0].as_deref(),
                    channels[1].as_deref(),
                    channels[2].as_deref(),
                    channels[3].as_deref(),
                ) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::Histogram => {
                let rect = match args.first() {
                    Some(Value::Object(_)) => self.bd_rect_arg(args, 0),
                    _ => match bd.rect() {
                        Ok(r) => r,
                        Err(e) => return Err(self.bitmapdata_err(e, offset)),
                    },
                };
                let mut out = Vec::new();
                if let Err(e) = bd.get_pixels(&rect, &mut out) {
                    return Err(self.bitmapdata_err(e, offset));
                }
                let mut counts = [[0.0f64; 256]; 4];
                for px in out.chunks_exact(4) {
                    counts[3][px[0] as usize] += 1.0; // alpha
                    counts[0][px[1] as usize] += 1.0; // red
                    counts[1][px[2] as usize] += 1.0; // green
                    counts[2][px[3] as usize] += 1.0; // blue
                }
                let mut inner_ids = Vec::with_capacity(4);
                for row in counts.iter() {
                    let items: Vec<Value> = row.iter().map(|&c| Value::Number(c)).collect();
                    match self.new_vector_value(VectorElem::Number, false, items) {
                        Value::Object(vid) => inner_ids.push(vid),
                        _ => {}
                    }
                }
                let items: Vec<Value> = inner_ids.into_iter().map(Value::Object).collect();
                let outer_elem = VectorElem::Vector {
                    elem: Box::new(VectorElem::Number),
                    qualified: "Vector.<Number>".to_string(),
                };
                self.new_vector_value(outer_elem, false, items)
            }
            BitmapDataOp::CopyPixelsToByteArray => {
                self.bd_alive(&bd, offset)?;
                let _ = self.bd_arg_obj(args, 0, "rect", offset)?;
                let ba_id = self.bd_arg_obj(args, 1, "data", offset)?;
                let rect = self.bd_rect_arg(args, 0);
                if let Some(ba) = self.ba_mut(ba_id) {
                    let mut out = Vec::new();
                    if let Err(e) = bd.get_pixels(&rect, &mut out) {
                        return Err(self.bitmapdata_err(e, offset));
                    }
                    let pos = ba.position;
                    let end = pos + out.len();
                    if ba.bytes.len() < end {
                        ba.bytes.resize(end, 0);
                    }
                    if pos <= ba.bytes.len() {
                        ba.bytes[pos..end].copy_from_slice(&out);
                    }
                    ba.position = end;
                }
                Value::Undefined
            }
            BitmapDataOp::GetColorBoundsRect => {
                let mask_in = args.first().map(|v| v.as_uint32()).unwrap_or(0);
                let color_in = args.get(1).map(|v| v.as_uint32()).unwrap_or(0);
                let find_color = args.get(2).map(|v| v.as_bool()).unwrap_or(true);
                let w = bd.width().unwrap_or(0) as i32;
                let h = bd.height().unwrap_or(0) as i32;
                let opaque = !bd.transparent().unwrap_or(true);
                let mut mask = mask_in;
                if opaque {
                    mask |= 0xFF00_0000;
                }
                let premul = |c: u32| -> u32 {
                    if opaque {
                        return (0xFF00_0000) | (c & 0x00FF_FFFF);
                    }
                    let a = (c >> 24) & 0xFF;
                    let f = |v: u32| ((v * a + 127) / 255) & 0xFF;
                    (a << 24) | (f((c >> 16) & 0xFF) << 16) | (f((c >> 8) & 0xFF) << 8) | f(c & 0xFF)
                };
                let color = premul(color_in);
                let mut min_x = w;
                let mut max_x = 0;
                let mut min_y = h;
                let mut max_y = 0;
                for y in 0..h {
                    for x in 0..w {
                        let raw = premul(bd.get_pixel32(x as u32, y as u32).unwrap_or(0));
                        let m = (raw & mask) == color;
                        if m == find_color {
                            min_x = min_x.min(x);
                            max_x = max_x.max(x);
                            min_y = min_y.min(y);
                            max_y = max_y.max(y);
                        }
                    }
                }
                if max_x > 0 || max_y > 0 {
                    self.new_rect_value(
                        min_x as f64,
                        min_y as f64,
                        (max_x - min_x + 1) as f64,
                        (max_y - min_y + 1) as f64,
                    )
                } else {
                    self.new_rect_value(0.0, 0.0, 0.0, 0.0)
                }
            }
            BitmapDataOp::PixelDissolve => {
                self.bd_alive(&bd, offset)?;
                let src_id = self.bd_arg_obj(args, 0, "sourceBitmapData", offset)?;
                let _ = self.bd_arg_obj(args, 1, "sourceRect", offset)?;
                let _ = self.bd_arg_obj(args, 2, "destPoint", offset)?;
                let srect = self.bd_rect_arg(args, 1);
                let dpoint = self.bd_point_arg(args, 2);
                let random_seed = args.get(3).map(|v| v.as_int32()).unwrap_or(0);
                let num_pixels = args.get(4).map(|v| v.as_int32()).unwrap_or(0);
                if num_pixels < 0 {
                    let msg = format!(
                        "Error #2027: Parameter numPixels must be a non-negative number; got {num_pixels}."
                    );
                    let err = self.new_error_obj("RangeError", &msg, 2027);
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                let fill_color = args.get(5).map(|v| v.as_uint32()).unwrap_or(0);
                let src = self.heap.get(src_id).and_then(|o| o.bitmap_data.clone());
                let Some(src) = src else {
                    return Ok(Value::Undefined);
                };
                self.bd_alive(&src, offset)?;
                let (sx, sy, sw, sh) = srect.to_int_rect();
                let sw0 = sw.max(0);
                let sh0 = sh.max(0);
                if sw0 == 0 || sh0 == 0 {
                    return Ok(Value::Number(0.0));
                }
                let dx = crate::avm2_bitmapdata::to_i32(dpoint.x);
                let dy = crate::avm2_bitmapdata::to_i32(dpoint.y);
                let dw = bd.width().unwrap_or(0) as i64;
                let dh = bd.height().unwrap_or(0) as i64;
                let src_w = src.width().unwrap_or(0) as i64;
                let src_h = src.height().unwrap_or(0) as i64;
                let (dx64, dy64, sx64, sy64) =
                    (dx as i64, dy as i64, sx as i64, sy as i64);
                let common_x0 = 0i64.max(-dx64).max(-sx64);
                let common_x1 = (sw0 as i64)
                    .min(dw - dx64)
                    .min(src_w - sx64);
                let common_y0 = 0i64.max(-dy64).max(-sy64);
                let common_y1 = (sh0 as i64)
                    .min(dh - dy64)
                    .min(src_h - sy64);
                if common_x1 <= common_x0 || common_y1 <= common_y0 {
                    return Ok(Value::Number(0.0));
                }
                let dest_x_min = (common_x0 + dx64) as i32;
                let dest_y_min = (common_y0 + dy64) as i32;
                let src_x_min = (common_x0 + sx64) as i32;
                let src_y_min = (common_y0 + sy64) as i32;
                let width = (common_x1 - common_x0) as u32;
                let height = (common_y1 - common_y0) as u32;
                let final_len = width * height;
                let num_pixels = num_pixels.min(final_len as i32);
                let same_source = src_id == id;

                fn block_size(mut sequence_length: u32) -> u32 {
                    sequence_length = sequence_length.max(2);
                    let mut bit_number: u32 = 0;
                    let mut num = sequence_length - 1;
                    while num > 0 {
                        num /= 2;
                        bit_number += 1;
                    }
                    bit_number + (bit_number % 2)
                }
                fn raw_to_feistel(raw: u32, block: u32) -> u32 {
                    let half = block / 2;
                    let h1 = raw >> half;
                    let h2 = raw & ((1u32 << half) - 1);
                    let f = (h2.wrapping_mul(h2).wrapping_add(1)) % (1u32 << half);
                    let nh1 = h2;
                    let nh2 = h1 ^ f;
                    (nh2 << half) | nh1
                }

                let mut nb = bd;
                let mut write_pixel = |nb: &mut crate::avm2_bitmapdata::BitmapData,
                                       bx: u32,
                                       by: u32| {
                    let wx = dest_x_min as u32 + bx;
                    let wy = dest_y_min as u32 + by;
                    if same_source {
                        let _ = nb.set_pixel32(wx, wy, fill_color);
                    } else {
                        let rx = src_x_min as u32 + bx;
                        let ry = src_y_min as u32 + by;
                        let color = src.get_pixel32(rx, ry).unwrap_or(0);
                        let _ = nb.set_pixel32(wx, wy, color);
                    }
                };
                // Flash always writes the pixel at (0, 0).
                write_pixel(&mut nb, 0, 0);

                let bsize = block_size(final_len);
                let perm_len = 1u32 << bsize;
                let mut raw_index = (random_seed % (perm_len as i32)) as u32;
                for _ in 0..num_pixels.max(0) {
                    let mut feistel = 0u32;
                    let mut loop_counter = 0u32;
                    while (feistel == 0 || feistel >= final_len) && final_len != 1 {
                        raw_index = (raw_index + 1) % perm_len;
                        feistel = raw_to_feistel(raw_index, bsize);
                        loop_counter += 1;
                        if loop_counter > perm_len + 2 {
                            break;
                        }
                    }
                    let bx = feistel % width;
                    let by = feistel / width;
                    write_pixel(&mut nb, bx, by);
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Number((raw_index as i32) as f64)
            }
            BitmapDataOp::Encode => {
                use crate::avm2_bitmap_encode::{encode_bitmap, EncodeError, EncoderOptions};
                let disposed = bd.is_disposed();
                let rect_opt = match args.first() {
                    Some(Value::Object(_)) => {
                        let r = self.bd_rect_arg(args, 0);
                        Some((r.x, r.y, r.width, r.height))
                    }
                    _ => None,
                };
                let mut encoder_opt: Option<EncoderOptions> = None;
                if let Some(Value::Object(eid)) = args.get(1) {
                    let eid = *eid;
                    let proto = self.heap.get(eid).and_then(|o| o.prototype);
                    let ci = proto.and_then(|p| self.class_idx_by_proto.get(&p).copied());
                    let is_kind = |this: &Self, name: &str| -> bool {
                        ci.map(|ci| this.class_is_kind(ci, name)).unwrap_or(false)
                    };
                    if is_kind(self, "JPEGXREncoderOptions") {
                        return Ok(Value::Null);
                    } else if is_kind(self, "PNGEncoderOptions") {
                        let fast = self
                            .heap
                            .lookup(eid, "fastCompression")
                            .map(|v| v.as_bool())
                            .unwrap_or(false);
                        encoder_opt = Some(EncoderOptions::Png { fast_compression: fast });
                    } else if is_kind(self, "JPEGEncoderOptions") {
                        let quality = self
                            .heap
                            .lookup(eid, "quality")
                            .map(|v| v.as_int32())
                            .unwrap_or(80);
                        encoder_opt = Some(EncoderOptions::Jpeg { quality });
                    } else {
                        encoder_opt = Some(EncoderOptions::Invalid);
                    }
                }
                let (width, height, transparent, pixels) = if disposed {
                    (0u32, 0u32, true, Vec::new())
                } else {
                    let w = bd.width().unwrap_or(0);
                    let h = bd.height().unwrap_or(0);
                    let tr = bd.transparent().unwrap_or(true);
                    let full_rect = crate::avm2_bitmapdata::Rect::new(0.0, 0.0, w as f64, h as f64);
                    let straight = bd.get_vector(&full_rect).unwrap_or_default();
                    let premul: Vec<u32> = straight
                        .into_iter()
                        .map(|c| {
                            let a = if tr { (c >> 24) & 0xFF } else { 0xFF };
                            let f = |v: u32| ((v * a + 127) / 255) & 0xFF;
                            (a << 24)
                                | (f((c >> 16) & 0xFF) << 16)
                                | (f((c >> 8) & 0xFF) << 8)
                                | f(c & 0xFF)
                        })
                        .collect();
                    (w, h, tr, premul)
                };
                let encoded = match encode_bitmap(
                    disposed,
                    width,
                    height,
                    transparent,
                    &pixels,
                    rect_opt,
                    encoder_opt.as_ref(),
                ) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        let (msg, code) = match e {
                            EncodeError::Disposed => (
                                "Error #2015: Invalid BitmapData.".to_string(),
                                2015,
                            ),
                            EncodeError::NullRect => (
                                "Error #2007: Parameter rect must be non-null.".to_string(),
                                2007,
                            ),
                            EncodeError::NullEncoder => (
                                "Error #2007: Parameter compressor must be non-null.".to_string(),
                                2007,
                            ),
                            EncodeError::InvalidEncoder => (
                                "Error #2004: One of the parameters is invalid.".to_string(),
                                2004,
                            ),
                            EncodeError::InvalidRect => (
                                "Error #2006: The supplied index is out of bounds.".to_string(),
                                2006,
                            ),
                            EncodeError::QualityOutOfRange => (
                                "Error #2006: The supplied index is out of bounds.".to_string(),
                                2006,
                            ),
                            EncodeError::TooLargeJpeg => (
                                "Error #3699: The image cannot be encoded.".to_string(),
                                3699,
                            ),
                        };
                        let err = self.new_error_obj(e.error_class(), &msg, code);
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                };
                let provided = match args.get(2) {
                    Some(Value::Object(ba_id)) => self
                        .heap
                        .get(*ba_id)
                        .map(|o| o.bytearray.is_some())
                        .unwrap_or(false)
                        .then_some(*ba_id),
                    _ => None,
                };
                match provided {
                    Some(ba_id) => {
                        if let Some(ba) = self.ba_mut(ba_id) {
                            let pos = ba.position;
                            let end = pos + encoded.len();
                            if ba.bytes.len() < end {
                                ba.bytes.resize(end, 0);
                            }
                            ba.bytes[pos..end].copy_from_slice(&encoded);
                            ba.position = end;
                        }
                        Value::Object(ba_id)
                    }
                    None => self.new_bytearray_value(encoded),
                }
            }
            BitmapDataOp::Noise => {
                let seed = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let low = (args.get(1).map(|v| v.as_uint32()).unwrap_or(0) & 0xFF) as u8;
                let high = (args.get(2).map(|v| v.as_uint32()).unwrap_or(255) & 0xFF) as u8;
                let channel_options = args.get(3).map(|v| v.as_uint32()).unwrap_or(7);
                let gray = args.get(4).map(|v| v.as_bool()).unwrap_or(false);
                let mut nb = bd;
                if let Err(e) =
                    nb.noise_seeded(seed, low, high.max(low), channel_options, gray, false)
                {
                    return Err(self.bitmapdata_err(e, offset));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(nb);
                }
                Value::Undefined
            }
            BitmapDataOp::PerlinNoise => Value::Undefined,
            BitmapDataOp::Draw | BitmapDataOp::DrawWithQuality => {
                let wq = matches!(op, BitmapDataOp::DrawWithQuality);
                return self.bitmapdata_draw_common(id, bd, args, offset, wq);
            }
            BitmapDataOp::ApplyFilter => {
                let src_id = self.bd_arg_obj(args, 0, "sourceBitmapData", offset)?;
                let _ = self.bd_arg_obj(args, 1, "sourceRect", offset)?;
                let filter_id = self.bd_arg_obj(args, 3, "filter", offset)?;
                let kind = self.filter_kind_name(filter_id);
                let _ = self.bd_arg_obj(args, 2, "destPoint", offset)?;
                let src = self.heap.get(src_id).and_then(|o| o.bitmap_data.clone());
                let Some(src) = src else {
                    return Ok(Value::Undefined);
                };
                let srect = self.bd_rect_arg(args, 1);
                let dpoint = self.bd_point_arg(args, 2);
                if kind == Some("ShaderFilter") {
                    // Flash runs the filter's Pixel Bender shader over the
                    // source bitmap and writes the output directly (corpus
                    // pixelbender_ordered_dither).
                    return self.pixelbender_apply_shader_filter(
                        id, bd, &src, filter_id, &srect, &dpoint, offset,
                    );
                }
                if kind == Some("ConvolutionFilter") {
                    use crate::avm2_bitmapdata::to_u32;
                    let gnum = |n: &str, d: f64| {
                        self.heap
                            .lookup(filter_id, n)
                            .map(|v| v.as_number())
                            .unwrap_or(d)
                    };
                    let matrix_x = to_u32(gnum("matrixX", 0.0)).min(255) as i32;
                    let matrix_y = to_u32(gnum("matrixY", 0.0)).min(255) as i32;
                    let matrix = {
                        let arr = self.heap.lookup(filter_id, "matrix").and_then(|v| match v {
                            Value::Object(a) => Some(a),
                            _ => None,
                        });
                        let mut out = Vec::new();
                        if let Some(aid) = arr {
                            let len = self.array_length_of(aid);
                            for i in 0..len {
                                out.push(self.array_get(aid, i).as_number() as f32 as f64);
                            }
                        }
                        out
                    };
                    let divisor = gnum("divisor", 1.0) as f32 as f64;
                    let bias = gnum("bias", 0.0) as f32 as f64;
                    let preserve_alpha = self
                        .heap
                        .lookup(filter_id, "preserveAlpha")
                        .map(|v| v.as_bool())
                        .unwrap_or(true);
                    let clamp = self
                        .heap
                        .lookup(filter_id, "clamp")
                        .map(|v| v.as_bool())
                        .unwrap_or(true);
                    let color = self
                        .heap
                        .lookup(filter_id, "color")
                        .map(|v| v.as_uint32())
                        .unwrap_or(0);
                    let alpha = gnum("alpha", 0.0);
                    let filter = crate::avm2_bitmapdata::ConvolutionFilterParams {
                        matrix_x,
                        matrix_y,
                        matrix,
                        divisor,
                        bias,
                        preserve_alpha,
                        clamp,
                        color,
                        alpha,
                    };
                    let mut nb = bd;
                    if let Err(e) = nb.apply_filter_from(&src, &srect, &dpoint, &filter) {
                        return Err(self.bitmapdata_err(e, offset));
                    }
                    if let Some(o) = self.heap.get_mut(id) {
                        o.bitmap_data = Some(nb);
                    }
                } else {
                    // All other filter families: quantize through the stored
                    // form, then apply. ColorMatrix/Blur use the pointwise
                    // path; glow/bevel/gradient families run through the CPU
                    // filter engine over the padded source region.
                    let stored = self.avm2_filter_to_stored(filter_id)?;
                    match &stored {
                        Some(StoredFilter::Swf(f @ (crate::swf::Filter::ColorMatrix(_)
                        | crate::swf::Filter::Blur(_)))) => {
                            use crate::avm2_bitmapdata::Filter as Bf;
                            let bf = match f {
                                crate::swf::Filter::ColorMatrix(c) => Bf::ColorMatrix(c.matrix),
                                crate::swf::Filter::Blur(b) => Bf::Blur {
                                    blur_x: b.blur_x.to_f64(),
                                    blur_y: b.blur_y.to_f64(),
                                    quality: i32::from(b.num_passes()),
                                },
                                _ => unreachable!(),
                            };
                            let mut nb = bd;
                            if let Err(e) = nb.apply_filter_kind_from(&src, &srect, &dpoint, &bf) {
                                return Err(self.bitmapdata_err(e, offset));
                            }
                            if let Some(o) = self.heap.get_mut(id) {
                                o.bitmap_data = Some(nb);
                            }
                        }
                        Some(StoredFilter::Displacement {
                            map_bitmap,
                            map_point,
                            component_x,
                            component_y,
                            scale_x,
                            scale_y,
                            mode,
                            color,
                            alpha,
                        }) => {
                            let map = map_bitmap.and_then(|mid| {
                                let mbd = self.heap.get(mid).and_then(|o| o.bitmap_data.clone())?;
                                let w = mbd.width().unwrap_or(0);
                                let h = mbd.height().unwrap_or(0);
                                let full =
                                    crate::avm2_bitmapdata::Rect::new(0.0, 0.0, w as f64, h as f64);
                                let vals = mbd.get_vector(&full).ok()?;
                                let tr = mbd.transparent().unwrap_or(true);
                                let px = vals
                                    .into_iter()
                                    .map(|p| Self::premul_for_storage(p, tr))
                                    .collect();
                                Some((w, h, px))
                            });
                            let params = crate::avm2_bitmapdata::DisplacementParams {
                                map,
                                map_point: (f64::from(map_point.0), f64::from(map_point.1)),
                                component_x: *component_x,
                                component_y: *component_y,
                                scale_x: f64::from(*scale_x),
                                scale_y: f64::from(*scale_y),
                                mode: mode.clone(),
                                color: *color,
                                alpha: f64::from(*alpha) / 255.0,
                            };
                            let mut nb = bd;
                            nb.apply_displacement_from(&src, &srect, &dpoint, &params);
                            if let Some(o) = self.heap.get_mut(id) {
                                o.bitmap_data = Some(nb);
                            }
                        }
                        Some(StoredFilter::Swf(f)) => {
                            // Glow/bevel/gradient families run through the
                            // CPU filter engine over the padded source region.
                            let mut nb = bd;
                            nb.apply_engine_filter_from(&src, &srect, &dpoint, f);
                            if let Some(o) = self.heap.get_mut(id) {
                                o.bitmap_data = Some(nb);
                            }
                        }
                        Some(StoredFilter::Shader { .. }) | None => {}
                    }
                }
                Value::Undefined
            }
            BitmapDataOp::GenerateFilterRect => {
                self.bd_alive(&bd, offset)?;
                let _ = self.bd_arg_obj(args, 0, "sourceRect", offset)?;
                let filter_id = self.bd_arg_obj(args, 1, "filterObject", offset)?;
                let rect = self.bd_rect_arg(args, 0);
                let kind = self.filter_kind_name(filter_id);
                let dispmap_mode = if kind == Some("DisplacementMapFilter") {
                    match self.heap.lookup(filter_id, "mode") {
                        Some(Value::String(s)) => {
                            let m = s.to_string();
                            if !matches!(m.as_str(), "clamp" | "ignore" | "color" | "wrap") {
                                let err = self.new_error_obj(
                                    "ArgumentError",
                                    "Error #2008: Parameter mode must be one of the accepted values.",
                                    2008,
                                );
                                return Err(Avm2Error::Threw { value: err, offset });
                            }
                            Some(m)
                        }
                        _ => Some("wrap".to_string()),
                    }
                } else {
                    None
                };
                let gnum = |n: &str, d: f64| {
                    self.heap
                        .lookup(filter_id, n)
                        .map(|v| v.as_number())
                        .unwrap_or(d)
                };
                let gbool = |n: &str, d: bool| {
                    self.heap
                        .lookup(filter_id, n)
                        .map(|v| v.as_bool())
                        .unwrap_or(d)
                };
                let gstr = |n: &str, d: &str| {
                    self.heap
                        .lookup(filter_id, n)
                        .and_then(|v| match v {
                            Value::String(s) => Some(s.to_string()),
                            _ => None,
                        })
                        .unwrap_or_else(|| d.to_string())
                };
                use crate::avm2_bitmapdata::to_u32;
                use crate::avm2_filter_rect_model::FilterRectFilter as FRF;
                let filter = match kind {
                    Some("BlurFilter") => FRF::Blur {
                        blur_x: gnum("blurX", 4.0),
                        blur_y: gnum("blurY", 4.0),
                        quality: gnum("quality", 1.0) as i32,
                    },
                    Some("GlowFilter") => FRF::Glow {
                        blur_x: gnum("blurX", 6.0),
                        blur_y: gnum("blurY", 6.0),
                        quality: gnum("quality", 1.0) as i32,
                        inner: gbool("inner", false),
                        knockout: gbool("knockout", false),
                    },
                    Some("DropShadowFilter") => FRF::DropShadow {
                        distance: gnum("distance", 4.0),
                        angle: gnum("angle", 45.0),
                        blur_x: gnum("blurX", 4.0),
                        blur_y: gnum("blurY", 4.0),
                        quality: gnum("quality", 1.0) as i32,
                        inner: gbool("inner", false),
                        knockout: gbool("knockout", false),
                    },
                    Some("BevelFilter") => FRF::Bevel {
                        distance: gnum("distance", 4.0),
                        angle: gnum("angle", 45.0),
                        blur_x: gnum("blurX", 4.0),
                        blur_y: gnum("blurY", 4.0),
                        quality: gnum("quality", 1.0) as i32,
                        kind: gstr("type", "inner"),
                        knockout: gbool("knockout", false),
                    },
                    Some("GradientGlowFilter") => FRF::GradientGlow {
                        distance: gnum("distance", 4.0),
                        angle: gnum("angle", 45.0),
                        blur_x: gnum("blurX", 4.0),
                        blur_y: gnum("blurY", 4.0),
                        quality: gnum("quality", 1.0) as i32,
                        kind: gstr("type", "inner"),
                        knockout: gbool("knockout", false),
                    },
                    Some("GradientBevelFilter") => FRF::GradientBevel {
                        distance: gnum("distance", 4.0),
                        angle: gnum("angle", 45.0),
                        blur_x: gnum("blurX", 4.0),
                        blur_y: gnum("blurY", 4.0),
                        quality: gnum("quality", 1.0) as i32,
                        kind: gstr("type", "inner"),
                        knockout: gbool("knockout", false),
                    },
                    Some("ConvolutionFilter") => FRF::Convolution {
                        matrix_x: to_u32(gnum("matrixX", 0.0)).min(255) as i32,
                        matrix_y: to_u32(gnum("matrixY", 0.0)).min(255) as i32,
                    },
                    Some("DisplacementMapFilter") => {
                        let map_val = self.heap.lookup(filter_id, "mapBitmap");
                        let (has_map, map_disposed, map_width, map_height, map_pixels) =
                            match map_val {
                                Some(Value::Object(mid)) => {
                                    let mbd = self
                                        .heap
                                        .get(mid)
                                        .and_then(|o| o.bitmap_data.clone());
                                    match mbd {
                                        Some(mbd) if mbd.is_disposed() => {
                                            (true, true, None, None, None)
                                        }
                                        Some(mbd) => {
                                            let w = mbd.width().unwrap_or(0);
                                            let h = mbd.height().unwrap_or(0);
                                            let full = crate::avm2_bitmapdata::Rect::new(
                                                0.0, 0.0, w as f64, h as f64,
                                            );
                                            let tr = mbd.transparent().unwrap_or(true);
                                            let pixels = mbd.get_vector(&full).ok().map(|vals| {
                                                vals.into_iter()
                                                    .map(|p| Self::premul_for_storage(p, tr))
                                                    .collect::<Vec<u32>>()
                                            });
                                            (true, false, Some(w), Some(h), pixels)
                                        }
                                        None => (false, false, None, None, None),
                                    }
                                }
                                _ => (false, false, None, None, None),
                            };
                        let (mpx, mpy) = match self.heap.lookup(filter_id, "mapPoint") {
                            Some(Value::Object(pid)) => {
                                let x = self
                                    .heap
                                    .lookup(pid, "x")
                                    .map(|v| v.as_number())
                                    .unwrap_or(0.0);
                                let y = self
                                    .heap
                                    .lookup(pid, "y")
                                    .map(|v| v.as_number())
                                    .unwrap_or(0.0);
                                (x, y)
                            }
                            _ => (0.0, 0.0),
                        };
                        let mode = dispmap_mode.unwrap_or_else(|| "wrap".to_string());
                        FRF::DisplacementMap {
                            map_width,
                            map_height,
                            map_point_x: mpx,
                            map_point_y: mpy,
                            component_x: to_u32(gnum("componentX", 0.0)) as i32,
                            component_y: to_u32(gnum("componentY", 0.0)) as i32,
                            scale_x: gnum("scaleX", 0.0),
                            scale_y: gnum("scaleY", 0.0),
                            mode,
                            has_map,
                            map_disposed,
                            map_pixels,
                        }
                    }
                    Some("ShaderFilter") => FRF::Shader {
                        left_extension: gnum("leftExtension", 0.0),
                        top_extension: gnum("topExtension", 0.0),
                        right_extension: gnum("rightExtension", 0.0),
                        bottom_extension: gnum("bottomExtension", 0.0),
                    },
                    _ => FRF::ColorMatrix,
                };
                let (x, y, w, h) = crate::avm2_filter_rect_model::generate_filter_rect(
                    bd.width().unwrap_or(0),
                    bd.height().unwrap_or(0),
                    (rect.x, rect.y, rect.width, rect.height),
                    &filter,
                );
                self.new_rect_value(x as f64, y as f64, w as f64, h as f64)
            }
        };
        Ok(ret)
    }

    fn graphics_frame_name(op: GraphicsOp) -> &'static str {
        match op {
            GraphicsOp::BeginFill => "flash.display::Graphics/beginFill()",
            GraphicsOp::BeginGradientFill => "flash.display::Graphics/beginGradientFill()",
            GraphicsOp::BeginBitmapFill => "flash.display::Graphics/beginBitmapFill()",
            GraphicsOp::DrawRect => "flash.display::Graphics/drawRect()",
            GraphicsOp::DrawRoundRect => "flash.display::Graphics/drawRoundRect()",
            GraphicsOp::DrawRoundRectComplex => "flash.display::Graphics/drawRoundRectComplex()",
            GraphicsOp::DrawCircle => "flash.display::Graphics/drawCircle()",
            GraphicsOp::DrawEllipse => "flash.display::Graphics/drawEllipse()",
            GraphicsOp::DrawPath => "flash.display::Graphics/drawPath()",
            GraphicsOp::DrawGraphicsData => "flash.display::Graphics/drawGraphicsData()",
            GraphicsOp::DrawTriangles => "flash.display::Graphics/drawTriangles()",
            GraphicsOp::LineStyle => "flash.display::Graphics/lineStyle()",
            GraphicsOp::LineGradientStyle => "flash.display::Graphics/lineGradientStyle()",
            GraphicsOp::LineBitmapStyle => "flash.display::Graphics/lineBitmapStyle()",
            GraphicsOp::MoveTo => "flash.display::Graphics/moveTo()",
            GraphicsOp::LineTo => "flash.display::Graphics/lineTo()",
            GraphicsOp::CurveTo => "flash.display::Graphics/curveTo()",
            GraphicsOp::CubicCurveTo => "flash.display::Graphics/cubicCurveTo()",
            GraphicsOp::EndFill => "flash.display::Graphics/endFill()",
            GraphicsOp::Clear => "flash.display::Graphics/clear()",
        }
    }

    /// Reduce a gradient fill's color/alpha arrays to one solid paint color
    /// for the software renderer.
    fn graphics_gradient_paint(&self, args: &[Value], color_idx: usize, alpha_idx: usize) -> (u32, f64) {
        let colors = match args.get(color_idx) {
            Some(Value::Object(id)) => self.array_items_for_graphics(*id),
            _ => Vec::new(),
        };
        let alphas = match args.get(alpha_idx) {
            Some(Value::Object(id)) => self.array_items_for_graphics(*id),
            _ => Vec::new(),
        };
        let mut r = 0.0;
        let mut g = 0.0;
        let mut b = 0.0;
        let mut n = 0.0;
        for c in &colors {
            let v = *c as i64;
            r += ((v >> 16) & 0xff) as f64;
            g += ((v >> 8) & 0xff) as f64;
            b += (v & 0xff) as f64;
            n += 1.0;
        }
        let color = if n > 0.0 {
            (((r / n).round() as u32 & 0xff) << 16)
                | (((g / n).round() as u32 & 0xff) << 8)
                | ((b / n).round() as u32 & 0xff)
        } else {
            0
        };
        let alpha = if alphas.is_empty() {
            1.0
        } else {
            let a: f64 = alphas.iter().sum::<f64>() / alphas.len() as f64;
            a.clamp(0.0, 1.0)
        };
        (color, alpha)
    }

    fn call_graphics_op(
        &mut self,
        op: GraphicsOp,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(gid) = receiver else {
            return Ok(Value::Undefined);
        };
        let Some(owner) = self.heap.get(*gid).and_then(|o| o.graphics_of) else {
            return Ok(Value::Undefined);
        };
        let arg = |i: usize| args.get(i).map(|v| v.as_number()).unwrap_or(0.0);
        let q = |v: f64| rf_twips_from_pixels(v) as f64 / 20.0;
        match op {
            GraphicsOp::BeginFill
            | GraphicsOp::BeginGradientFill
            | GraphicsOp::BeginBitmapFill => {
                let (color, alpha) = match op {
                    GraphicsOp::BeginFill => {
                        let c = arg(0) as i64;
                        // Flash applies the native optional default alpha=1 when
                        // the argument is omitted or explicitly passed as
                        // `undefined` (HaloBorder passes getStyle("backgroundAlpha")).
                        let a = match args.get(1) {
                            None | Some(Value::Undefined) => 1.0,
                            Some(v) => v.as_number(),
                        };
                        ((c as u32) & 0x00ff_ffff, a.clamp(0.0, 1.0))
                    }
                    GraphicsOp::BeginGradientFill => {
                        self.graphics_gradient_paint(args, 1, 2)
                    }
                    _ => (0x00ff_ffff, 1.0),
                };
                if let Some(st) = self.heap.display_object_mut(owner) {
                    if st.gfx_fill_active {
                        gfx_finish_fill_path(st);
                    } else {
                        st.gfx_path.clear();
                        st.gfx_path_start = None;
                        st.gfx_path_last = None;
                    }
                    st.gfx_fill_active = true;
                    st.gfx_fill_color = color;
                    st.gfx_fill_alpha = alpha;
                    if std::env::var("RF_DEBUG_RENDER").is_ok() {
                        eprintln!("RF_GFX begin owner={owner:?} op={op:?} color={color:06x} alpha={alpha} args={args:?}");
                    }
                }
            }
            GraphicsOp::EndFill => {
                if let Some(st) = self.heap.display_object_mut(owner) {
                    if st.gfx_fill_active {
                        gfx_finish_fill_path(st);
                    }
                    st.gfx_fill_active = false;
                    st.gfx_path.clear();
                    st.gfx_path_start = None;
                    st.gfx_path_last = None;
                }
            }
            GraphicsOp::LineStyle => {
                let w = arg(0);
                let c = arg(1) as i64;
                let a = if args.len() > 2 { arg(2) } else { 1.0 };
                if let Some(st) = self.heap.display_object_mut(owner) {
                    st.gfx_line_width = if w.is_finite() && w > 0.0 { w } else { 0.0 };
                    st.gfx_line_color = (c as u32) & 0x00ff_ffff;
                    st.gfx_line_alpha = a.clamp(0.0, 1.0);
                }
            }
            GraphicsOp::LineGradientStyle => {
                let (color, alpha) = self.graphics_gradient_paint(args, 1, 2);
                if let Some(st) = self.heap.display_object_mut(owner) {
                    st.gfx_line_color = color;
                    st.gfx_line_alpha = alpha;
                }
            }
            GraphicsOp::LineBitmapStyle => {}
            GraphicsOp::Clear => {
                if let Some(st) = self.heap.display_object_mut(owner) {
                    st.bounds = (0.0, 0.0, 0.0, 0.0);
                    st.bounds_valid = false;
                    st.rect_bounds = (0.0, 0.0, 0.0, 0.0);
                    st.rect_bounds_valid = false;
                    st.gfx_pen_x = 0.0;
                    st.gfx_pen_y = 0.0;
                    st.gfx_line_width = 0.0;
                    st.gfx_edges.clear();
                    st.gfx_draws.clear();
                    st.gfx_path.clear();
                    st.gfx_path_start = None;
                    st.gfx_path_last = None;
                    st.gfx_fill_active = false;
                }
            }
            GraphicsOp::MoveTo => {
                let x = q(arg(0));
                let y = q(arg(1));
                if let Some(st) = self.heap.display_object_mut(owner) {
                    gfx_begin_subpath(st, x, y);
                    st.gfx_pen_x = x;
                    st.gfx_pen_y = y;
                }
            }
            GraphicsOp::LineTo => {
                let x = q(arg(0));
                let y = q(arg(1));
                let (px, py) = self.heap.display_object(owner)
                    .map(|d| (d.gfx_pen_x, d.gfx_pen_y))
                    .unwrap_or((0.0, 0.0));
                self.graphics_extend_rect(owner, px, py, x, y);
                if let Some(st) = self.heap.display_object_mut(owner) {
                    if st.gfx_fill_active {
                        st.gfx_edges.push(GfxEdge::Line { x0: px, y0: py, x1: x, y1: y });
                    }
                    gfx_path_segment(st, px, py, x, y);
                    st.gfx_pen_x = x;
                    st.gfx_pen_y = y;
                }
            }
            GraphicsOp::CurveTo => {
                let cx = q(arg(0));
                let cy = q(arg(1));
                let x = q(arg(2));
                let y = q(arg(3));
                let (px, py) = self.heap.display_object(owner)
                    .map(|d| (d.gfx_pen_x, d.gfx_pen_y))
                    .unwrap_or((0.0, 0.0));
                let min_x = px.min(cx).min(x);
                let max_x = px.max(cx).max(x);
                let min_y = py.min(cy).min(y);
                let max_y = py.max(cy).max(y);
                self.graphics_extend_rect(owner, min_x, min_y, max_x, max_y);
                if let Some(st) = self.heap.display_object_mut(owner) {
                    let mut flat = Vec::new();
                    gfx_push_quad(&mut flat, px, py, cx, cy, x, y, 0.01);
                    if st.gfx_fill_active {
                        st.gfx_edges.extend_from_slice(&flat);
                    }
                    for e in flat {
                        let GfxEdge::Line { x0, y0, x1, y1 } = e;
                        gfx_path_segment(st, x0, y0, x1, y1);
                    }
                    st.gfx_pen_x = x;
                    st.gfx_pen_y = y;
                }
            }
            GraphicsOp::CubicCurveTo => {
                let c1x = q(arg(0));
                let c1y = q(arg(1));
                let c2x = q(arg(2));
                let c2y = q(arg(3));
                let x = q(arg(4));
                let y = q(arg(5));
                let (px, py) = self.heap.display_object(owner)
                    .map(|d| (d.gfx_pen_x, d.gfx_pen_y))
                    .unwrap_or((0.0, 0.0));
                let min_x = px.min(c1x).min(c2x).min(x);
                let max_x = px.max(c1x).max(c2x).max(x);
                let min_y = py.min(c1y).min(c2y).min(y);
                let max_y = py.max(c1y).max(c2y).max(y);
                self.graphics_extend_rect(owner, min_x, min_y, max_x, max_y);
                if let Some(st) = self.heap.display_object_mut(owner) {
                    st.gfx_pen_x = x;
                    st.gfx_pen_y = y;
                }
            }
            GraphicsOp::DrawRect | GraphicsOp::DrawRoundRect | GraphicsOp::DrawRoundRectComplex => {
                let x = q(arg(0));
                let y = q(arg(1));
                let w = q(arg(2));
                let h = q(arg(3));
                self.graphics_extend_rect(owner, x, y, x + w, y + h);
                if let Some(st) = self.heap.display_object_mut(owner) {
                    let (x1, y1) = (x + w, y + h);
                    if st.gfx_fill_active {
                        st.gfx_edges.push(GfxEdge::Line { x0: x, y0: y, x1, y1: y });
                        st.gfx_edges.push(GfxEdge::Line { x0: x1, y0: y, x1, y1 });
                        st.gfx_edges.push(GfxEdge::Line { x0: x1, y0: y1, x1: x, y1 });
                        st.gfx_edges.push(GfxEdge::Line { x0: x, y0: y1, x1: x, y1: y });
                    }
                    gfx_begin_subpath(st, x, y);
                    gfx_path_segment(st, x, y, x1, y);
                    gfx_path_segment(st, x1, y, x1, y1);
                    gfx_path_segment(st, x1, y1, x, y1);
                    gfx_path_segment(st, x, y1, x, y);
                }
            }
            GraphicsOp::DrawCircle => {
                let x = q(arg(0));
                let y = q(arg(1));
                let r = q(arg(2));
                self.graphics_extend_rect(owner, x - r, y - r, x + r, y + r);
                if let Some(st) = self.heap.display_object_mut(owner) {
                    let mut flat = Vec::new();
                    gfx_push_ellipse(&mut flat, x, y, r, r);
                    if st.gfx_fill_active {
                        st.gfx_edges.extend_from_slice(&flat);
                    }
                    if let Some(GfxEdge::Line { x0, y0, .. }) = flat.first().copied() {
                        gfx_begin_subpath(st, x0, y0);
                    }
                    for e in flat {
                        let GfxEdge::Line { x0, y0, x1, y1 } = e;
                        gfx_path_segment(st, x0, y0, x1, y1);
                    }
                }
            }
            GraphicsOp::DrawEllipse => {
                let x = q(arg(0));
                let y = q(arg(1));
                let w = q(arg(2));
                let h = q(arg(3));
                self.graphics_extend_rect(owner, x, y, x + w, y + h);
                if let Some(st) = self.heap.display_object_mut(owner) {
                    let mut flat = Vec::new();
                    gfx_push_ellipse(
                        &mut flat,
                        x + w * 0.5,
                        y + h * 0.5,
                        w.abs() * 0.5,
                        h.abs() * 0.5,
                    );
                    if st.gfx_fill_active {
                        st.gfx_edges.extend_from_slice(&flat);
                    }
                    if let Some(GfxEdge::Line { x0, y0, .. }) = flat.first().copied() {
                        gfx_begin_subpath(st, x0, y0);
                    }
                    for e in flat {
                        let GfxEdge::Line { x0, y0, x1, y1 } = e;
                        gfx_path_segment(st, x0, y0, x1, y1);
                    }
                }
            }
            GraphicsOp::DrawPath => {
                self.graphics_draw_path(owner, args, offset)?;
            }
            GraphicsOp::DrawGraphicsData => {
                self.graphics_draw_data(owner, args, offset)?;
            }
            GraphicsOp::DrawTriangles => {
                self.graphics_validate_triangles(
                    args.first(),
                    args.get(1),
                    args.get(3),
                    2004,
                    offset,
                )?;
                if let Some(Value::Object(arr)) = args.first() {
                    let items = self.array_items_for_graphics(*arr);
                    for pair in items.chunks(2) {
                        if pair.len() == 2 {
                            let x = pair[0];
                            let y = pair[1];
                            self.graphics_extend_rect(owner, x, y, x, y);
                        }
                    }
                }
            }
        }
        Ok(Value::Undefined)
    }

    fn graphics_process_path(
        &mut self,
        owner: ObjId,
        commands: Vec<f64>,
        data: Vec<f64>,
        winding: &str,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if !matches!(winding, "evenOdd" | "nonZero") {
            return Err(self.display_err_message(
                "ArgumentError",
                "Error #2008: Parameter winding must be one of the accepted values.",
                2008,
                offset,
            ));
        }
        // Flash ignores an odd data array when there are no commands, but
        // rejects it as soon as any command is present.
        if !commands.is_empty() && data.len() % 2 != 0 {
            return Err(self.display_err_message(
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
            ));
        }
        let q = |v: f64| rf_twips_from_pixels(v) as f64 / 20.0;
        let mut data_index = 0usize;
        for command in commands {
            let command = command as i32;
            let needed = match command {
                0 => 0,
                1 | 2 => 2,
                3 => 4,
                4 | 5 => 4,
                6 => 6,
                _ => break,
            };
            if data_index + needed > data.len() {
                break;
            }
            let point = |index: usize| (q(data[index]), q(data[index + 1]));
            match command {
                0 => {}
                1 | 4 => {
                    let skip = if command == 4 { 2 } else { 0 };
                    let (x, y) = point(data_index + skip);
                    if let Some(st) = self.heap.display_object_mut(owner) {
                        st.gfx_pen_x = x;
                        st.gfx_pen_y = y;
                    }
                }
                2 | 5 => {
                    let skip = if command == 5 { 2 } else { 0 };
                    let (x, y) = point(data_index + skip);
                    let (px, py) = self.heap.display_object(owner)
                        .map(|d| (d.gfx_pen_x, d.gfx_pen_y))
                        .unwrap_or((0.0, 0.0));
                    self.graphics_extend_rect(owner, px, py, x, y);
                    if let Some(st) = self.heap.display_object_mut(owner) {
                        if st.gfx_fill_active {
                            st.gfx_edges.push(GfxEdge::Line {
                                x0: px,
                                y0: py,
                                x1: x,
                                y1: y,
                            });
                        }
                        st.gfx_pen_x = x;
                        st.gfx_pen_y = y;
                    }
                }
                3 => {
                    let (cx, cy) = point(data_index);
                    let (x, y) = point(data_index + 2);
                    let (px, py) = self.heap.display_object(owner)
                        .map(|d| (d.gfx_pen_x, d.gfx_pen_y))
                        .unwrap_or((0.0, 0.0));
                    self.graphics_extend_rect(
                        owner,
                        px.min(cx).min(x),
                        py.min(cy).min(y),
                        px.max(cx).max(x),
                        py.max(cy).max(y),
                    );
                    if let Some(st) = self.heap.display_object_mut(owner) {
                        if st.gfx_fill_active {
                            gfx_push_quad(&mut st.gfx_edges, px, py, cx, cy, x, y, 0.01);
                        }
                        st.gfx_pen_x = x;
                        st.gfx_pen_y = y;
                    }
                }
                6 => {
                    let (c1x, c1y) = point(data_index);
                    let (c2x, c2y) = point(data_index + 2);
                    let (x, y) = point(data_index + 4);
                    let (px, py) = self.heap.display_object(owner)
                        .map(|d| (d.gfx_pen_x, d.gfx_pen_y))
                        .unwrap_or((0.0, 0.0));
                    self.graphics_extend_rect(
                        owner,
                        px.min(c1x).min(c2x).min(x),
                        py.min(c1y).min(c2y).min(y),
                        px.max(c1x).max(c2x).max(x),
                        py.max(c1y).max(c2y).max(y),
                    );
                    if let Some(st) = self.heap.display_object_mut(owner) {
                        if st.gfx_fill_active {
                            for (x0, y0, x1, y1) in [
                                (px, py, c1x, c1y),
                                (c1x, c1y, c2x, c2y),
                                (c2x, c2y, x, y),
                            ] {
                                st.gfx_edges.push(GfxEdge::Line { x0, y0, x1, y1 });
                            }
                        }
                        st.gfx_pen_x = x;
                        st.gfx_pen_y = y;
                    }
                }
                _ => unreachable!(),
            }
            data_index += needed;
        }
        Ok(())
    }

    fn graphics_path_set_property(
        &mut self,
        id: ObjId,
        name: &str,
        value: &Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        if name != "winding" {
            return Ok(false);
        }
        let is_path = self
            .class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "GraphicsPath"))
            .unwrap_or(false);
        if !is_path {
            return Ok(false);
        }
        let winding = match value {
            Value::Undefined => "evenOdd".to_string(),
            v => self.value_to_string(v),
        };
        if !matches!(winding.as_str(), "evenOdd" | "nonZero") {
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("flash.display::GraphicsPath/set winding()"),
            });
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("Error$/throwError()"),
            });
            let err = self.new_error_obj(
                "ArgumentError",
                "Error #2008: Parameter winding must be one of the accepted values.",
                2008,
            );
            self.frames.pop();
            self.frames.pop();
            return Err(Avm2Error::Threw { value: err, offset });
        }
        self.heap.set_prop(id, Rc::from("winding"), Value::String(Rc::from(winding)));
        Ok(true)
    }

    fn graphics_triangle_values(&self, value: Option<&Value>) -> Vec<f64> {
        match value {
            Some(Value::Object(id)) => self.array_items_for_graphics(*id),
            _ => Vec::new(),
        }
    }

    fn graphics_validate_triangles(
        &mut self,
        vertices: Option<&Value>,
        indices: Option<&Value>,
        culling: Option<&Value>,
        culling_error: u32,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let culling_str = match culling {
            None | Some(Value::Undefined) => "none".to_string(),
            Some(v) => self.value_to_string(v),
        };
        if !matches!(culling_str.as_str(), "none" | "positive" | "negative") {
            if culling_error == 2008 {
                return Err(self.display_err_message(
                    "ArgumentError",
                    "Error #2008: Parameter culling must be one of the accepted values.",
                    2008,
                    offset,
                ));
            }
            return Err(self.display_err_message(
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
            ));
        }
        let coords = self.graphics_triangle_values(vertices);
        let index_values = self
            .graphics_triangle_values(indices)
            .len();
        let has_indices = index_values > 0;
        if has_indices && index_values % 3 != 0 {
            return Err(self.display_err_message(
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
            ));
        }
        if !coords.is_empty() {
            let invalid = if has_indices {
                coords.len() % 2 != 0
            } else {
                coords.len() < 6 || coords.len() % 2 != 0
            };
            if invalid {
                return Err(self.display_err_message(
                    "ArgumentError",
                    "Error #2004: One of the parameters is invalid.",
                    2004,
                    offset,
                ));
            }
        }
        Ok(())
    }

    fn graphics_draw_path(
        &mut self,
        owner: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let numbers = |value: Option<&Value>, vm: &Self| match value {
            Some(Value::Object(id)) => vm.array_items_for_graphics(*id),
            _ => Vec::new(),
        };
        let commands = numbers(args.first(), self);
        let data = numbers(args.get(1), self);
        let winding = match args.get(2) {
            None | Some(Value::Undefined) => "evenOdd".to_string(),
            Some(v) => self.value_to_string(v),
        };
        self.graphics_process_path(owner, commands, data, &winding, offset)
    }

    fn graphics_draw_data(
        &mut self,
        owner: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let Some(Value::Object(vector)) = args.first() else {
            return Ok(());
        };
        let values = if let Some(items) = self
            .heap
            .get(*vector)
            .and_then(|o| o.vector.as_ref().map(|v| v.items.clone()))
        {
            items
        } else {
            (0..self.array_length_of(*vector))
                .map(|i| self.array_get(*vector, i))
                .collect()
        };
        for value in values {
            let Value::Object(id) = value else { continue };
            let class_name = self
                .class_idx_for_instance(id)
                .map(|ci| self.classes[ci].name.to_string())
                .unwrap_or_default();
            if class_name != "GraphicsPath" && class_name != "GraphicsTrianglePath" {
                continue;
            }
            if class_name == "GraphicsTrianglePath" {
                let vertices = self.heap.lookup(id, "vertices");
                let indices = self.heap.lookup(id, "indices");
                let culling = self.heap.lookup(id, "culling");
                self.graphics_validate_triangles(
                    vertices.as_ref(),
                    indices.as_ref(),
                    culling.as_ref(),
                    2008,
                    offset,
                )?;
                continue;
            }
            let number_prop = |vm: &Self, name: &str| match vm.heap.lookup(id, name) {
                Some(Value::Object(vector)) => vm.array_items_for_graphics(vector),
                _ => Vec::new(),
            };
            let commands = number_prop(self, "commands");
            let data = number_prop(self, "data");
            let winding = self
                .heap
                .lookup(id, "winding")
                .map(|v| self.value_to_string(&v))
                .unwrap_or_else(|| "evenOdd".to_string());
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("flash.display::Graphics/drawPathObject()"),
            });
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("flash.display::Graphics/drawPath()"),
            });
            let result = self.graphics_process_path(owner, commands, data, &winding, offset);
            self.frames.pop();
            self.frames.pop();
            result?;
        }
        Ok(())
    }

    fn array_items_for_graphics(&self, id: ObjId) -> Vec<f64> {
        if let Some(items) = self
            .heap
            .get(id)
            .and_then(|o| o.vector.as_ref().map(|v| v.items.clone()))
        {
            return items.iter().map(|v| v.as_number()).collect();
        }
        let mut out = Vec::new();
        let n = self.array_length_of(id);
        for i in 0..n {
            let v = self.heap.lookup(id, &i.to_string()).unwrap_or(Value::Undefined);
            out.push(v.as_number());
        }
        out
    }

    /// Bounds of `id` transformed into `target`'s coordinate space.
    fn display_bounds_in_mode(
        &self,
        id: ObjId,
        target: Option<ObjId>,
        with_strokes: bool,
    ) -> (f64, f64, f64, f64) {
        let (bx, by, bw, bh) = self.display_own_bounds_mode(id, with_strokes);
        let Some(target) = target.filter(|t| *t != id) else {
            return (bx, by, bw, bh);
        };
        let g = self.display_global_matrix(id);
        let tg = self.display_global_matrix(target);
        let Some(inv) = tg.inverted() else {
            return (bx, by, bw, bh);
        };
        let m = inv.mul(&g);
        let corners = [
            (bx, by),
            (bx + bw, by),
            (bx, by + bh),
            (bx + bw, by + bh),
        ];
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (px, py) in corners {
            let (tx, ty) = m.apply(px, py);
            min_x = min_x.min(tx);
            min_y = min_y.min(ty);
            max_x = max_x.max(tx);
            max_y = max_y.max(ty);
        }
        if !min_x.is_finite() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        (min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0))
    }

    fn display_bounds_in(&self, id: ObjId, target: Option<ObjId>) -> (f64, f64, f64, f64) {
        self.display_bounds_in_mode(id, target, true)
    }

    fn display_local_bounds_mode(
        &self,
        id: ObjId,
        with_strokes: bool,
    ) -> (f64, f64, f64, f64) {
        let (bx, by, bw, bh) = self.display_own_bounds_mode(id, with_strokes);
        if bw == 0.0 && bh == 0.0 && bx == 0.0 && by == 0.0 {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let m = self.display_local_matrix(id);
        let corners = [
            (bx, by),
            (bx + bw, by),
            (bx, by + bh),
            (bx + bw, by + bh),
        ];
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (px, py) in corners {
            let (tx, ty) = m.apply(px, py);
            min_x = min_x.min(tx);
            min_y = min_y.min(ty);
            max_x = max_x.max(tx);
            max_y = max_y.max(ty);
        }
        if !min_x.is_finite() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        (min_x, min_y, (max_x - min_x).max(0.0), (max_y - min_y).max(0.0))
    }

    /// Bounds in twips (as f64) for Stage width/height and other properties
    /// whose results are computed from twip extents (matching Ruffle's
    /// Rectangle<Twips> arithmetic).
    fn display_bounds_twips_local(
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
                    return self.display_bounds_twips_local(root, with_strokes, depth + 1);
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
            let x0 = (x * 20.0).round();
            let y0 = (y * 20.0).round();
            let x1 = ((x + w) * 20.0).round();
            let y1 = ((y + h) * 20.0).round();
            acc = Some((x0, y0, x1, y1));
        }
        let children = state.children.clone();
        for child in children {
            let Some((cx0, cy0, cx1, cy1)) =
                self.display_bounds_twips_local(child, with_strokes, depth + 1)
            else {
                continue;
            };
            let m = self.display_local_matrix(child);
            let identity = m.a == 1.0
                && m.b == 0.0
                && m.c == 0.0
                && m.d == 1.0
                && m.tx == 0
                && m.ty == 0;
            let (min_x, min_y, max_x, max_y) = if identity {
                (cx0, cy0, cx1, cy1)
            } else {
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for (px, py) in [(cx0, cy0), (cx1, cy0), (cx0, cy1), (cx1, cy1)] {
                    let (tx, ty) = m.apply_twips(px as i32, py as i32);
                    min_x = min_x.min(tx as f64);
                    min_y = min_y.min(ty as f64);
                    max_x = max_x.max(tx as f64);
                    max_y = max_y.max(ty as f64);
                }
                (min_x, min_y, max_x, max_y)
            };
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

}
