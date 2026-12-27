impl Avm2 {
    /// Construct the state children of a linked SimpleButton. A ButtonRecord
    /// can belong to several states, and Flash constructs a separate state
    /// object for each membership (notably a movie-clip OVER/DOWN state).
    fn init_simple_button_instance(
        &mut self,
        id: ObjId,
        ci: usize,
        placement_char: Option<u16>,
    ) -> Result<(), Avm2Error> {
        let class_name = self.classes[ci].name.clone();
        // The button character comes from the timeline placement (the
        // builtin `SimpleButton` class has no symbol id of its own);
        // fall back to a SymbolClass lookup for other constructions.
        let char_id = placement_char.or_else(|| self.lookup_class_timeline_id(&class_name));
        let Some(char_id) = char_id else {
            return Ok(());
        };
        // Ruffle assigns `parent.<childName>` before creating the states (the
        // un-constructed button object is exposed to its constructor and to
        // the state clips' constructors).
        self.assign_pending_timeline_parent_field(id);
        let Some(bytes) = self.root_loader_bytes.clone() else {
            return Ok(());
        };
        let Ok(swf) = crate::swf::parse_swf(&bytes) else {
            return Ok(());
        };
        let Some(character) = swf.dictionary.get(&char_id) else {
            return Ok(());
        };
        let crate::swf::Character::Button(button) = &**character else {
            return Ok(());
        };
        let records = button.records.clone();
        let has_movie_state = records.iter().any(|record| {
            (record.up || record.over || record.down || record.hit_test)
                && swf
                    .dictionary
                    .get(&record.char_id)
                    .map(|child| matches!(&**child, crate::swf::Character::Sprite(_)))
                    .unwrap_or(false)
        });
        // (depth, object) per state, in record order; each state becomes
        // its record's object (one record) or a Sprite wrapper (several,
        // Ruffle `SimpleButton::create_state`).
        let mut state_objs: [Vec<(i32, ObjId)>; 4] = Default::default();
        // Wrapped (multi-record) states: (wrapper, record objects).
        let mut wrapped_states: Vec<(ObjId, Vec<ObjId>)> = Vec::new();
        for (record_index, record) in records.iter().enumerate() {
            let Some(child_character) = swf.dictionary.get(&record.char_id) else {
                continue;
            };
            let kind = match &**child_character {
                crate::swf::Character::Sprite(_) => TimelineChildKind::Sprite,
                crate::swf::Character::Shape(_) => TimelineChildKind::Shape,
                crate::swf::Character::Morph(_) => TimelineChildKind::Morph,
                crate::swf::Character::Bitmap(_) => TimelineChildKind::Bitmap,
                crate::swf::Character::EditText(_) | crate::swf::Character::Text(_) => {
                    TimelineChildKind::TextField
                }
                crate::swf::Character::Button(_) => TimelineChildKind::Button,
                _ => continue,
            };
            let total_frames = match &**child_character {
                crate::swf::Character::Sprite(sprite) => sprite.frame_count as i32,
                _ => 1,
            };
            let class_name = self.class_symbol_ids.iter().find_map(|(name, cid)| {
                (*cid == record.char_id).then(|| name.clone())
            });
            let matrix = record.matrix;
            for (state_index, (active, property)) in [
                (record.up, "upState"),
                (record.over, "overState"),
                (record.down, "downState"),
                (record.hit_test, "hitTestState"),
            ]
            .into_iter()
            .enumerate()
            {
                if !active {
                    continue;
                }
                let salt = id.0 as usize * 64 + record_index * 4 + state_index;
                let spec = TimelineChildSpec {
                    so_id: usize::MAX - salt,
                    placement_uid: (1u64 << 63) | salt as u64,
                    depth: record.depth as i32,
                    clip_depth: 0,
                    class_name: class_name.clone(),
                    character_id: Some(record.char_id),
                    shape_edges: Rc::new(Vec::new()),
                    kind,
                    name: None,
                    visible: true,
                    filters: Vec::new(),
                    mouse_enabled: true,
                    was_static: false,
                    initial_text: None,
                    initial_html: None,
                    text_format: None,
                    mat_a: matrix.a as f32 / 65536.0,
                    mat_b: matrix.b as f32 / 65536.0,
                    mat_c: matrix.c as f32 / 65536.0,
                    mat_d: matrix.d as f32 / 65536.0,
                    tx: matrix.tx,
                    ty: matrix.ty,
                    bounds: None,
                    edge_bounds: None,
                    total_frames,
                    children: Vec::new(),
                };
                if let Some(state) = self.construct_timeline_child_obj(&spec, id)? {
                    self.flush_deferred_timeline_ctor(state)?;
                    // Records without a constructor body never run
                    // `complete_timeline_ctor`; mark them constructed so
                    // state getters and getChildAt expose them.
                    if let Some(d) = self.heap.display_object_mut(state) {
                        d.avm2_constructed = true;
                    }
                    state_objs[state_index].push((record.depth as i32, state));
                }
            }
        }
        for (state_index, property) in
            ["upState", "overState", "downState", "hitTestState"]
                .into_iter()
                .enumerate()
        {
            let objs = &mut state_objs[state_index];
            objs.sort_by_key(|(depth, _)| *depth);
            let mut wrapped_state: Option<(ObjId, Vec<ObjId>)> = None;
            match objs.len() {
                0 => {}
                1 => {
                    self.heap
                        .set_prop(id, Rc::from(property), Value::Object(objs[0].1));
                }
                _ => {
                    // Several records share the state: Ruffle wraps them in
                    // a plain Sprite parented to the button.
                    let wrapper_spec = TimelineChildSpec {
                        so_id: usize::MAX - (id.0 as usize * 64 + 60 + state_index),
                        placement_uid: (1u64 << 63) | (id.0 as u64 * 64 + 60 + state_index as u64),
                        depth: 0,
                        clip_depth: 0,
                        class_name: Some("Sprite".to_string()),
                        character_id: None,
                        shape_edges: Rc::new(Vec::new()),
                        kind: TimelineChildKind::Sprite,
                        name: None,
                        visible: true,
                        filters: Vec::new(),
                        mouse_enabled: true,
                        was_static: false,
                        initial_text: None,
                        initial_html: None,
                        text_format: None,
                        mat_a: 1.0,
                        mat_b: 0.0,
                        mat_c: 0.0,
                        mat_d: 1.0,
                        tx: 0,
                        ty: 0,
                        bounds: None,
                        edge_bounds: None,
                        total_frames: 1,
                        children: Vec::new(),
                    };
                    if let Some(wrapper) = self.construct_timeline_child_obj(&wrapper_spec, id)? {
                        self.flush_deferred_timeline_ctor(wrapper)?;
                        if let Some(d) = self.heap.display_object_mut(wrapper) {
                            d.avm2_constructed = true;
                        }
                        for (depth, child) in objs.iter() {
                            if let Some(d) = self.heap.display_object_mut(*child) {
                                d.parent = Some(wrapper);
                                d.depth = *depth;
                            }
                            if let Some(d) = self.heap.display_object_mut(wrapper) {
                                d.link_child(*child);
                            }
                        }
                        self.heap
                            .set_prop(id, Rc::from(property), Value::Object(wrapper));
                        wrapped_state =
                            Some((wrapper, objs.iter().map(|(_, c)| *c).collect()));
                    }
                }
            }
            if let Some((wrapper, children)) = wrapped_state {
                wrapped_states.push((wrapper, children));
            }
        }
        // Ruffle `fire_state_events` + `dispatch_added_event`: a wrapped
        // state's record children get `added` with the wrapper temporarily
        // detached (the bubble stops there), then the wrapper itself gets
        // `added` (bubbling), then the children's `addedToStage`.
        for (wrapper, children) in &wrapped_states {
            let old_parent = self.heap.display_object(*wrapper).and_then(|d| d.parent);
            if let Some(d) = self.heap.display_object_mut(*wrapper) {
                d.parent = None;
            }
            for child in children {
                self.dispatch_bare_event(*child, "Event", "added", true, false, &[])?;
            }
            if let Some(d) = self.heap.display_object_mut(*wrapper) {
                d.parent = old_parent;
            }
            self.dispatch_bare_event(*wrapper, "Event", "added", true, false, &[])?;
            for child in children {
                self.dispatch_bare_event(*child, "Event", "addedToStage", false, false, &[])?;
            }
        }
        // Ruffle `set_state(Up)`: only the active (up) state stays parented
        // to the button; the other states are detached with no events (they
        // still receive frame events through the button's state walk).
        for property in ["overState", "downState", "hitTestState"] {
            if let Some(Value::Object(state)) = self.heap.lookup(id, property) {
                if let Some(d) = self.heap.display_object_mut(state) {
                    d.parent = None;
                }
            }
        }
        // Ruffle runs a nested frame for buttons with movie-clip states
        // (SWF10+): the state clips' frame scripts run here, before the
        // outer frame's script phase, in the states' creation order
        // (`weird_framescript_order`).
        if has_movie_state && self.swf_version > 9 {
            // Ruffle's nested frame around the state frame scripts.
            self.broadcast_event_list("frameConstructed")?;
            for objs in &state_objs {
                for (_, state) in objs {
                    self.run_frame_scripts(*state, 0)?;
                }
            }
            // The nested frame's script phase also covers the root's own
            // frame script (`stage.run_frame_scripts`); the outer phase's
            // freshness guard keeps it to one run.
            if let Some(root) = self.root_obj {
                let frame = self
                    .frame_info
                    .get(&root)
                    .map(|i| i.current_frame.saturating_sub(1))
                    .unwrap_or(0);
                self.run_own_frame_scripts(root, frame)?;
            }
            self.broadcast_event_list("exitFrame")?;
        }
        Ok(())
    }

    fn construct_timeline_child_obj(
        &mut self,
        spec: &TimelineChildSpec,
        parent: ObjId,
    ) -> Result<Option<ObjId>, Avm2Error> {
        let local = spec.class_name.as_deref().map(|n| {
            if let Some(p) = n.rfind("::") {
                &n[p + 2..]
            } else if let Some(p) = n.rfind('.') {
                &n[p + 1..]
            } else {
                n
            }
        });
        let mut class_ci = local.and_then(|l| self.class_index_for_name(l));
        if spec.kind == TimelineChildKind::Morph {
            // Timeline morph shapes always use the built-in MorphShape class,
            // even when the SymbolClass map names them Shape.
            class_ci = self.class_by_name.get("MorphShape").copied();
        }
        // A Bitmap character whose linkage class extends BitmapData still
        // places a Bitmap display object; the linked class supplies its
        // `bitmapData` payload (seen in `bitmap_timeline`).
        let bitmap_linked_ci = if spec.kind == TimelineChildKind::Bitmap {
            class_ci.filter(|&ci| self.class_is_kind(ci, "BitmapData"))
        } else {
            None
        };
        if bitmap_linked_ci.is_some() {
            class_ci = self.class_by_name.get("Bitmap").copied();
        }
        if class_ci.is_none() {
            let default_name = match spec.kind {
                TimelineChildKind::Sprite => "MovieClip",
                TimelineChildKind::Shape => "Shape",
                TimelineChildKind::Morph => "MorphShape",
                TimelineChildKind::Bitmap => "Bitmap",
                TimelineChildKind::TextField => "TextField",
                TimelineChildKind::Button => "SimpleButton",
                TimelineChildKind::Other => return Ok(None),
            };
            class_ci = self.class_index_for_name(default_name);
        }
        let Some(ci) = class_ci else {
            return Ok(None);
        };
        let class_obj = self.classes[ci].class_obj;
        let abc_id = self.classes[ci].abc_id;
        let abc_rc = match self.abcs.get(abc_id as usize).cloned() {
            Some(a) => a,
            None => match self.abcs.first().cloned() {
                Some(a) => a,
                None => return Ok(None),
            },
        };
        // Any placed Sprite with a registered symbol timeline gets a
        // VM-owned timeline (driven by VM templates in
        // advance_vm_timeline_children), whether the spec came from a
        // DisplayList walk or a goto template. The DisplayList thread
        // for the same clip is re-created on seeks, so walking its
        // snapshot children would fight the VM's frame state.
        let vm_spec_char = spec
            .character_id
            .filter(|cid| self.symbol_timeline_for(*cid).is_some());
        // The instance name is applied before the constructor body runs (Flash
        // places timeline children on the display list before constructing
        // them), so `this.name` sees the timeline name.
        let final_name: Rc<str> = match &spec.name {
            Some(n) => Rc::from(n.as_str()),
            None => {
                let default_name = format!("instance{}", self.instance_counter);
                self.instance_counter = self.instance_counter.wrapping_add(1);
                Rc::from(default_name.as_str())
            }
        };
        let prev_pending = std::mem::replace(&mut self.pending_symbol_timeline, vm_spec_char);
        let prev_placement = self.pending_child_placement.replace((
            parent,
            Rc::clone(&final_name),
            spec.children.clone(),
            spec.initial_text.clone(),
            spec.initial_html.clone(),
        ));
        // Commit this placement's identity before the constructor runs: a
        // goto issued from a constructor re-enters timeline sync and must
        // see the child as an existing placement (otherwise it re-creates
        // it and re-enters the constructor, looping forever).
        let prev_bookkeeping = self.pending_ctor_bookkeeping.replace(TimelinePlacementCommit {
            so_id: spec.so_id,
            uid: spec.placement_uid,
            char_id: spec.character_id,
            depth: spec.depth,
            parent,
        });
        self.constructing_timeline_child += 1;
        let construct_res = {
            let abc: &abc::AbcFile = &abc_rc;
            self.construct_timeline_instance(abc, class_obj, Vec::new(), 0)
        };
        self.constructing_timeline_child -= 1;
        self.pending_symbol_timeline = prev_pending;
        self.pending_child_placement = prev_placement;
        self.pending_ctor_bookkeeping = prev_bookkeeping;
        let obj = construct_res?;
        let Value::Object(id) = obj else {
            return Ok(None);
        };
        // Timeline render-list entries start without a constructed AVM2
        // side, including built-in shapes with no script constructor body.
        // The enclosing sync/ConstructSuper marks them constructed later.
        if let Some(display) = self.heap.display_object_mut(id) {
            display.avm2_constructed = false;
        }
        // Unlinked Sprite placements fall back to the builtin MovieClip
        // constructor, whose early-return path skips the symbol-timeline
        // attach in `construct_timeline_instance`. Attach here so the
        // clip's frame-1 children (e.g. a Shape inside `child_obj`) are
        // placed under this object instead of never appearing.
        if let Some(cid) = vm_spec_char {
            if self.obj_timelines.get(&id).is_none() && self.symbol_timeline_for(cid).is_some() {
                self.attach_symbol_timeline(id, cid)?;
                // This fallback runs after the constructor has returned, so
                // there will be no later ConstructSuper to drain the reserve.
                self.construct_deferred_timeline_children(id)?;
            }
        }
        if let Some(lci) = bitmap_linked_ci {
            // Build the linked BitmapData-class instance and attach it to the
            // placed Bitmap's `bitmapData`.
            let asset = spec
                .character_id
                .and_then(|cid| self.bitmap_asset_for_id(cid))
                .or_else(|| self.bitmap_asset_for_class(lci))
                .or_else(|| {
                    spec.class_name
                        .as_deref()
                        .and_then(|n| self.lookup_class_timeline_id(n))
                        .and_then(|cid| self.bitmap_asset_for_id(cid))
                });
            if let Some(asset) = asset {
                let linked_class = self.classes[lci].class_obj;
                let linked_abc_id = self.classes[lci].abc_id;
                let linked_abc = self
                    .abcs
                    .get(linked_abc_id as usize)
                    .cloned()
                    .or_else(|| self.abcs.first().cloned())
                    .unwrap_or_else(|| Rc::new(abc_rc.as_ref().clone()));
                // Flash constructs custom BitmapData classes linked from a
                // timeline with 1x1 constructor arguments. Their super()
                // call replaces the dummy data with the linked asset's pixels.
                let made = self.construct_instance(
                    &linked_abc,
                    linked_class,
                    vec![Value::Number(1.0), Value::Number(1.0)],
                    0,
                )?;
                let Value::Object(did) = made else {
                    return Err(Avm2Error::NotAnObject { offset: 0 });
                };
                let bd = crate::avm2_bitmapdata::BitmapData::from_argb_pixels(
                    asset.width as u32,
                    asset.height as u32,
                    true,
                    asset.pixels.clone(),
                )
                .ok();
                if let Some(o) = self.heap.get_mut(did) {
                    o.bitmap_data = bd;
                }
                let (bw, bh) = self.bitmap_data_dims(did);
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(b) = o.bitmap.as_mut() {
                        b.bitmap_data = Some(did);
                        b.width = bw;
                        b.height = bh;
                    }
                }
            }
        } else if spec.kind == TimelineChildKind::Bitmap {
            // Unlinked timeline Bitmap: use the character's decoded pixels.
            if let Some(asset) = spec
                .character_id
                .and_then(|cid| self.bitmap_asset_for_id(cid))
            {
                let did = self.alloc_bitmap_data_object(&asset);
                let (bw, bh) = self.bitmap_data_dims(did);
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(b) = o.bitmap.as_mut() {
                        b.bitmap_data = Some(did);
                        b.width = bw;
                        b.height = bh;
                    }
                }
            }
        }
        // Timeline names are applied before post-instantiation; the name was
        // computed before construction (see above) so constructors could see
        // it.
        if let Some(o) = self.heap.get_mut(id) {
            if o.display.is_none() {
                o.display = Some(DisplayObject::default());
            }
            if let Some(d) = o.display.as_mut() {
                d.name = Some(final_name);
                d.instantiated_by_timeline = true;
                d.parent = Some(parent);
                d.depth = spec.depth;
                d.clip_depth = spec.clip_depth;
                d.mat_a = spec.mat_a;
                d.mat_b = spec.mat_b;
                d.mat_c = spec.mat_c;
                d.mat_d = spec.mat_d;
                d.mat_tx = spec.tx;
                d.mat_ty = spec.ty;
                d.transform_cached = false;
                d.shape_edges = Rc::clone(&spec.shape_edges);
                self.timeline_place_mat.insert(
                    id,
                    [
                        spec.mat_a,
                        spec.mat_b,
                        spec.mat_c,
                        spec.mat_d,
                        spec.tx as f32,
                        spec.ty as f32,
                    ],
                );
                if let Some((bx, by, bw, bh)) = spec.bounds {
                    d.bounds = (bx, by, bw, bh);
                    d.bounds_valid = true;
                    let (rx, ry, rw, rh) = spec.edge_bounds.unwrap_or((bx, by, bw, bh));
                    d.rect_bounds = (rx, ry, rw, rh);
                    d.rect_bounds_valid = true;
                }
            }
        }
        let playing = self
            .pending_playing
            .remove(&id)
            .or_else(|| self.frame_info.get(&id).map(|i| i.playing))
            .unwrap_or(true);
        self.frame_info.insert(
            id,
            TimelineFrameInfo {
                current_frame: 1,
                total_frames: spec.total_frames,
                playing,
            },
        );
        if !spec.visible {
            self.heap.set_prop(id, Rc::from("visible"), Value::Bool(false));
        }
        if matches!(spec.kind, TimelineChildKind::TextField) {
            if let Some(format) = spec.text_format.clone() {
                self.text_field_ensure_data(id);
                let default = self.text_field_default_format_object();
                for (name, value) in [
                    ("font", Value::String(Rc::from(format.font))),
                    ("size", Value::Number(format.size)),
                    ("color", Value::Number(format.color as f64)),
                    ("align", Value::String(Rc::from(format.align))),
                    ("leftMargin", Value::Number(format.left_margin)),
                    ("rightMargin", Value::Number(format.right_margin)),
                    ("indent", Value::Number(format.indent)),
                    ("leading", Value::Number(format.leading)),
                    ("bold", Value::Bool(format.bold)),
                    ("italic", Value::Bool(format.italic)),
                ] {
                    self.heap.set_prop(default, Rc::from(name), value);
                }
                self.text_field_set_default_from_format(id, default);
                self.heap.set_prop(
                    id,
                    Rc::from("multiline"),
                    Value::Bool(format.multiline),
                );
                self.heap.set_prop(
                    id,
                    Rc::from("wordWrap"),
                    Value::Bool(format.word_wrap),
                );
                self.heap.set_prop(
                    id,
                    Rc::from("autoSize"),
                    Value::String(Rc::from(if format.auto_size { "left" } else { "none" })),
                );
                self.heap.set_prop(
                    id,
                    Rc::from("textColor"),
                    Value::Number(format.color as f64),
                );
                self.heap.set_prop(
                    id,
                    Rc::from("antiAliasType"),
                    Value::String(Rc::from(if format.advanced_rendering {
                        "advanced"
                    } else {
                        "normal"
                    })),
                );
                let grid_fit = match format.grid_fit {
                    0 => "none",
                    1 => "pixel",
                    2 => "subpixel",
                    _ => "none",
                };
                self.heap.set_prop(
                    id,
                    Rc::from("gridFitType"),
                    Value::String(Rc::from(grid_fit)),
                );
                self.heap.set_prop(
                    id,
                    Rc::from("thickness"),
                    Value::Number(format.thickness as f64),
                );
                self.heap.set_prop(
                    id,
                    Rc::from("sharpness"),
                    Value::Number(format.sharpness as f64),
                );
            }
            // The initial text is installed before the constructor body by
            // `construct_instance_impl_inner`; applying it again here would
            // overwrite changes made by a linked TextField constructor.
            self.heap
                .set_prop(id, Rc::from("selectable"), Value::Bool(spec.mouse_enabled));
            self.heap
                .set_prop(id, Rc::from("was_static"), Value::Bool(spec.was_static));
            if !spec.was_static {
                let len = Self::u16_len(&self.text_field_text_value(id));
                self.text_field_set_range(id, len, len);
            }
            // The SWF NoSelect flag controls `selectable`, not mouse input.
            // Timeline text remains mouse-enabled; the pick logic below
            // handles static and non-selectable fields separately.
            self.heap
                .set_prop(id, Rc::from("mouseEnabled"), Value::Bool(true));
        }
        Ok(Some(id))
    }

    /// Invoke the frame script registered for 0-based `frame` on `obj` (once)
    /// and then recurse into its display children, matching Ruffle's
    /// `MovieClip::run_frame_scripts` traversal (self before children).
    pub fn run_frame_scripts(&mut self, obj: ObjId, frame: i32) -> Result<(), Avm2Error> {
        self.run_own_frame_scripts(obj, frame)?;
        let kids: Vec<ObjId> = self.heap.display_object(obj)
            .map(|d| d.children.clone())
            .unwrap_or_default();
        for kid in kids {
            // Each clip runs the script of its own current frame: a goto
            // inside this pass may already have moved a child off the frame
            // this walk started at (gotoandstop_queueing load chains).
            let kid_frame = self
                .frame_info
                .get(&kid)
                .map(|i| i.current_frame.saturating_sub(1))
                .unwrap_or(frame);
            self.run_frame_scripts(kid, kid_frame)?;
        }
        Ok(())
    }

    pub fn run_pending_reattach_frames(&mut self) -> Result<(), Avm2Error> {
        let ids = std::mem::take(&mut self.pending_reattach_frames);
        for id in ids {
            self.run_own_frame_scripts(id, 1)?;
            if let Some(o) = self.heap.get_mut(id) {
                o.ran_frames.retain(|frame| *frame != 0);
            }
            self.run_frame_scripts(id, 0)?;
        }
        Ok(())
    }

    fn run_own_frame_scripts(&mut self, obj: ObjId, frame: i32) -> Result<(), Avm2Error> {
        let Some(abc_rc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        let mut frame = frame;
        loop {
            let funcs: Vec<Value> = match self.heap.get_mut(obj) {
                Some(o) => {
                    // Ruffle `last_queued_script_frame`: a frame script runs
                    // when the clip's frame differs from the last one it ran
                    // on (returning to an earlier frame re-runs it), and is
                    // skipped while the frame is unchanged. The frame is only
                    // recorded when there was a callable to run — addFrameScript
                    // may register later in the same frame (a constructor runs
                    // before its own addFrameScript call).
                    if o.ran_frames.last().copied() != Some(frame) {
                        let fns: Vec<Value> = o
                            .frame_scripts
                            .iter()
                            .filter(|(f, _)| *f == frame)
                            .map(|(_, v)| v.clone())
                            .collect();
                        if !fns.is_empty() {
                            o.ran_frames.clear();
                            o.ran_frames.push(frame);
                        }
                        fns
                    } else {
                        Vec::new()
                    }
                }
                None => return Ok(()),
            };
            if funcs.is_empty() {
                return Ok(());
            }
            let mut chained_goto = false;
            for func in funcs {
                // Ruffle only ever queues callable frame scripts: addFrameScript
                // may legally register null/undefined/non-callables
                // (movieclip_addframescript registers the string "primitive").
                if !self.is_function_value(&func) {
                    continue;
                }
                let prev_exec = self.executing_frame_script.replace(obj);
                frame_script_stack_push(obj);
                let r = self.call_value(&abc_rc, func, Value::Object(obj), Vec::new(), 0);
                frame_script_stack_pop();
                self.executing_frame_script = prev_exec;
                r?;
                // A goto queued while this clip's own frame script ran takes
                // effect as soon as the script completes (Ruffle queued_goto).
                if let Some(pos) = self.queued_gotos.iter().position(|(o, ..)| *o == obj) {
                    let (id, frame_arg, scene_arg, play, abs) = self.queued_gotos.remove(pos);
                    let resolved = abs
                        .or_else(|| self.resolve_timeline_goto(id, &frame_arg, scene_arg.as_ref()));
                    // In SWF<=9 a queued goto to the current frame is a complete
                    // no-op (Ruffle runs it as an immediate no-op goto).
                    let skip = self.swf_version <= 9
                        && resolved
                            .map(|f| {
                                let cur = self
                                    .frame_info
                                    .get(&id)
                                    .map(|i| i.current_frame.saturating_sub(1))
                                    .unwrap_or(0);
                                f == cur
                            })
                            .unwrap_or(false);
                    if !skip {
                        match abs {
                            Some(frame0) => self.run_goto_abs_now(id, frame0, play)?,
                            None => self.run_goto_now(id, &frame_arg, scene_arg.as_ref(), play)?,
                        }
                        if self.swf_version <= 9 {
                            // Ruffle constructs the goto's children right
                            // away so a chained frame script sees them
                            // (`construct_frame` after a queued goto), and
                            // the new frame's script chains in the same
                            // phase (`frame_script_cleanup_queue`).
                            self.flush_pending_goto_sync_for(id)?;
                            chained_goto = true;
                        }
                    }
                }
            }
            if !chained_goto {
                return Ok(());
            }
            frame = self
                .frame_info
                .get(&obj)
                .map(|i| i.current_frame.saturating_sub(1))
                .unwrap_or(0);
        }
    }

    /// Run each timeline object's own frame script for its current frame,
    /// pre-order (self before children): child symbol timelines advance at
    /// their own rate, so each object's own frame index is used.
    fn run_subtree_frame_scripts(&mut self, obj: ObjId) -> Result<(), Avm2Error> {
        let frame = self
            .frame_info
            .get(&obj)
            .map(|i| i.current_frame.saturating_sub(1))
            .unwrap_or(0);
        // Ruffle gates script execution on `has_pending_script`, evaluated
        // at the Construct phase: a clip whose construct-check frame had no
        // script must not run one pulled in by a later same-tick goto.
        if self.script_gate.get(&obj).copied().unwrap_or(true) {
            self.run_own_frame_scripts(obj, frame)?;
        }
        if std::env::var("RF_DBG_WALK").is_ok() {
            eprintln!("DBG-WALK obj={obj:?} frame={frame} kids={:?}", self.heap.display_object(obj).map(|d| d.children.clone()).unwrap_or_default());
        }
        let kids: Vec<ObjId> = {
            let mut kids: Vec<ObjId> = Vec::new();
            // Ruffle walks a button's states in state-slot order
            // (`all_state_children`: hit, up, down, over), not construction
            // order; the states may also be detached (`set_state`).
            let is_button = self
                .class_idx_for_instance(obj)
                .map(|ci| self.class_is_kind(ci, "SimpleButton"))
                .unwrap_or(false);
            if is_button {
                for prop in ["hitTestState", "upState", "downState", "overState"] {
                    if let Some(Value::Object(s)) = self.heap.lookup(obj, prop) {
                        if !kids.contains(&s) {
                            kids.push(s);
                        }
                    }
                }
            }
            if std::env::var("RF_DBG_WALK").is_ok() {
                eprintln!("DBG-ORDER obj={obj:?} is_button={is_button} ordered={kids:?}");
            }
            for k in self
                .heap
                .display_object(obj)
                .map(|d| d.children.clone())
                .unwrap_or_default()
            {
                if !kids.contains(&k) {
                    kids.push(k);
                }
            }
            kids
        };
        for kid in kids {
            self.run_subtree_frame_scripts(kid)?;
        }
        // VM-owned symbol timelines are not part of the DisplayList walk;
        // run their current-frame scripts in the FrameScripts phase (the
        // ran_frames guard keeps each frame's script to one run).
        // `vm_timeline_owned` is a HashSet; run its scripts in display
        // order (parent, then depth) so frame-script traces are
        // deterministic (displayobject_parent/visible).
        let mut vms: Vec<ObjId> = self.vm_timeline_owned.iter().copied().collect();
        vms.sort_by_key(|id| {
            self.heap.display_object(*id)
                .map(|d| (d.parent.map(|p| p.0).unwrap_or(u32::MAX), d.depth))
                .unwrap_or((u32::MAX, i32::MAX))
        });
        for v in vms {
            let f = self
                .frame_info
                .get(&v)
                .map(|i| i.current_frame.saturating_sub(1))
                .unwrap_or(0);
            if self.script_gate.get(&v).copied().unwrap_or(true) {
                self.run_own_frame_scripts(v, f)?;
            }
        }
        Ok(())
    }

    /// Sync the DisplayList's current frame tree into the AVM2 root and run
    /// the document class's `addFrameScript` callback for the newly reached
    /// 0-based timeline frame, plus frame 1 scripts of newly placed children.
    /// Advance VM-owned symbol timelines (clips created from ActionScript
    /// whose symbol timelines are not part of the DisplayList walk) by one
    /// frame, mirroring the Player's DisplayList thread advancement. Their
    /// placements reconcile from the symbol definition's per-frame specs.
    /// Enter phase of VM-owned symbol timeline advancement: move each
    /// playing clip's playhead and reconcile removals (their `removed`
    /// events fire before enterFrame). Returns the Construct-phase specs.
    fn advance_vm_timeline_children(&mut self) -> Result<Vec<(ObjId, Vec<TimelineChildSpec>)>, Avm2Error> {
        let mut pending: Vec<(ObjId, Vec<TimelineChildSpec>)> = Vec::new();
        let mut objs: Vec<ObjId> = self.vm_timeline_owned.iter().copied().collect();
        // Display order (parent, then depth); rewinds process depths in
        // reverse, like Ruffle's rewind removal pass.
        objs.sort_by_key(|&o| {
            self.heap
                .display_object(o)
                .map(|d| (d.parent.map(|p| p.0).unwrap_or(u32::MAX), d.depth))
                .unwrap_or((u32::MAX, i32::MAX))
        });
        let any_rewind = objs.iter().any(|&o| {
            self.obj_timelines
                .get(&o)
                .is_some_and(|st| st.current_frame > 1)
        });
        if any_rewind {
            objs.reverse();
        }
        for obj in objs {
            let Some(st) = self.obj_timelines.get(&obj).cloned() else {
                continue;
            };
            let playing = self
                .frame_info
                .get(&obj)
                .map(|i| i.playing)
                .unwrap_or(true);
            if !playing {
                continue;
            }
            let Some(def) = self.symbol_timeline_for(st.char_id) else {
                continue;
            };
            let total = def.frames.len();
            if total == 0 {
                continue;
            }
            let cur = st.current_frame.max(1) as usize;
            // Loop at the end, like the DisplayList threads do.
            let next = if cur >= total { 1 } else { cur + 1 };
            if next == cur {
                continue;
            }
            // On rewinds the playhead has already moved (removed
            // handlers observe the new frame); on forward advances
            // removals still read the previous frame (Flash increments
            // current_frame at ShowFrame).
            if next < cur {
                if let Some(i) = self.frame_info.get_mut(&obj) {
                    i.current_frame = next as i32;
                }
                if let Some(s) = self.obj_timelines.get_mut(&obj) {
                    s.current_frame = next as i32;
                }
            }
            let specs = self.instantiate_timeline_specs(obj, &def.frames[next - 1]);
            let mut newly = Vec::new();
            let prev_rewind = in_rewind_sync();
            set_rewind_sync(next < cur);
            let sync_res = self.sync_timeline_children(obj, &specs, &mut newly, TimelineSyncPhase::Enter);
            set_rewind_sync(prev_rewind);
            sync_res?;
            if next >= cur {
                if let Some(i) = self.frame_info.get_mut(&obj) {
                    i.current_frame = next as i32;
                }
                if let Some(s) = self.obj_timelines.get_mut(&obj) {
                    s.current_frame = next as i32;
                }
            }
            pending.push((obj, specs));
        }
        Ok(pending)
    }

    /// Construct phase: place the children computed by the Enter phase
    /// (their `added` events fire after enterFrame).
    fn construct_vm_timeline_children(
        &mut self,
        pending: Vec<(ObjId, Vec<TimelineChildSpec>)>,
    ) -> Result<(), Avm2Error> {
        // Added events fire in display order, even when the Enter
        // pass processed rewinds in reverse depth order.
        let mut pending = pending;
        pending.sort_by_key(|(obj, _)| {
            self.heap
                .display_object(*obj)
                .map(|d| (d.parent.map(|p| p.0).unwrap_or(u32::MAX), d.depth))
                .unwrap_or((u32::MAX, i32::MAX))
        });
        for (obj, specs) in pending {
            let mut newly = Vec::new();
            self.sync_timeline_children(obj, &specs, &mut newly, TimelineSyncPhase::Construct)?;
            self.prune_timeline_objs(&specs);
            // SWF<=9 goto syncs queued mid-pass (an `added` handler) run
            // only when their clip's display position is still ahead of the
            // walk (Ruffle's construct walk order).
            let key = self.clip_position_key(obj);
            self.flush_pending_goto_syncs_after(key)?;
        }
        Ok(())
    }

    /// Dispatch flash.events.Event.RENDER if Stage.invalidate() was called.
    /// Flash/Ruffle broadcast render once per frame before drawing and clear
    /// the invalidated flag afterwards.
    pub fn dispatch_render_event_if_invalidated(&mut self) -> Result<(), Avm2Error> {
        if !self.stage_invalidated {
            return Ok(());
        }
        let result = self.broadcast_event_list("render");
        self.stage_invalidated = false;
        result
    }

    pub fn advance_root_timeline(
        &mut self,
        frame: i32,
        timeline: &[TimelineChildSpec],
    ) -> Result<(), Avm2Error> {
        // Per-tick boundary: poll flash.net.Socket streams and fire their
        // Connect/SocketData/Close events (net_socket.rs).
        self.socket_tick()?;
        if let Some(obj) = self.root_obj {
            // AVM2 frame order (Ruffle frame_lifecycle.rs):
            //   Enter: detach outdated children (removed events, old frame
            //          numbers), then broadcast enterFrame.
            //   Construct: place and construct the new frame's children
            //          (their `added` events fire as each is constructed),
            //          then broadcast frameConstructed.
            //   FrameScripts: run queued frame scripts.
            //   Exit: broadcast exitFrame.
            //
            // `removed` events fire before the frame counter advances on a
            // natural frame transition (Flash increments `current_frame` at
            // ShowFrame, so tag processing still sees the previous frame):
            // reconcile under the previous tick's frame numbers. After a
            // wrap or seek the playhead already moved to the target frame,
            // so the new numbers apply (movieclip_displayevents_*).
            // A goto's nested frame already ran the target frame's
            // lifecycle; this tick re-runs only its Construct phase
            // with the playhead held on the goto frame (Ruffle
            // `skip_next_enter_frame`): no advance, no enterFrame.
            let prev_snapshot_present = self.prev_frame_info.contains_key(&obj);
            let prev_frame_no = self
                .prev_frame_info
                .get(&obj)
                .map(|i| i.current_frame)
                .unwrap_or(1);
            let cur_frame_no = self
                .frame_info
                .get(&obj)
                .map(|i| i.current_frame)
                .unwrap_or(prev_frame_no);
            // A goto's nested frame already ran the target frame's
            // lifecycle; this tick re-runs only its Construct phase
            // with the playhead held on the goto frame (Ruffle
            // `skip_next_enter_frame`): no advance, no enterFrame. The
            // Player has rewound the DisplayList thread to the held
            // frame, so `cur_frame_no` is the goto target.
            let skip_tick = self.skip_next_enter_frame.contains(&obj);
            // Process eager DoABC final scripts / SymbolClass class lookups
            // attached to the frame being entered (0-based SWF frame index).
            if !skip_tick {
                self.run_frame_eager_tags(cur_frame_no - 1)?;
            }
            // A skip tick holds the VM playhead while the DisplayList
            // thread advances one frame; the next tick is one behind.
            let owned_timeline: Option<Vec<TimelineChildSpec>> = if skip_tick {
                self.skip_next_enter_frame.remove(&obj);
                self.timeline_def_for(obj)
                    .and_then(|def| def.frames.get((cur_frame_no - 1).max(0) as usize).cloned())
                    .map(|frame| self.instantiate_timeline_specs(obj, &frame))
            } else {
                None
            };
            let timeline: &[TimelineChildSpec] = owned_timeline.as_deref().unwrap_or(timeline);
            let wrapped = cur_frame_no < prev_frame_no;
            let _ = prev_snapshot_present;
            // Only the root's own entry rewinds for the Enter pass; child
            // frame state stays live so VM-owned children advancing below
            // report their new frame while bubbling events still read
            // the root's previous frame number. After a wrap the playhead
            // has already moved, so the new number applies. On the first
            // advance there is no previous snapshot; step back one.
            // Rewind the root to its previous frame for the child
            // advances and (on forward advances) the root's own Enter
            // sync; on wraps the Enter sync reads the new frame.
            let saved_root_fi = match self.prev_frame_info.get(&obj).cloned() {
                Some(prev) => self.frame_info.insert(obj, prev),
                None => self.frame_info.get_mut(&obj).map(|i| {
                    let cur = i.current_frame;
                    i.current_frame = (cur - 1).max(1);
                    TimelineFrameInfo {
                        current_frame: cur,
                        total_frames: i.total_frames,
                        playing: i.playing,
                    }
                }),
            };
            // Skip propagates to VM-owned children on a skip tick.
            let vm_pending: Result<Vec<(ObjId, Vec<TimelineChildSpec>)>, Avm2Error> =
                if skip_tick {
                    Ok(Vec::new())
                } else {
                    self.advance_vm_timeline_children()
                };
            if wrapped && !skip_tick {
                if let Some(cur_fi) = &saved_root_fi {
                    self.frame_info.insert(obj, cur_fi.clone());
                }
            }
            let sync_enter =
                self.sync_timeline_children(obj, timeline, &mut Vec::new(), TimelineSyncPhase::Enter);
            if !skip_tick {
                if let Some(cur_fi) = saved_root_fi {
                    self.frame_info.insert(obj, cur_fi);
                }
            }
            let vm_pending = vm_pending?;
            sync_enter?;
            self.prev_frame_info = self.frame_info.clone();
            let render_text_fields: Vec<ObjId> = self
                .heap
                .ids()
                .filter(|id| {
                    self.heap.get(*id).and_then(|o| o.text_field.as_ref()).is_some()
                        && self.heap.display_object(*id)
                            .map(|display| display.parent.is_some())
                            .unwrap_or(false)
                })
                .collect();
            for id in render_text_fields {
                self.text_field_apply_autosize_bounds(id);
            }
            let frame_before_enter = self
                .frame_info
                .get(&obj)
                .map(|i| i.current_frame)
                .unwrap_or(cur_frame_no);
            if !skip_tick {
                self.in_enter_frame_broadcast = true;
                let enter_res = self.broadcast_event_list("enterFrame");
                self.in_enter_frame_broadcast = false;
                enter_res?;
            }
            // A goto issued from an enterFrame handler already ran the
            // nested frame (Construct/scripts/exitFrame) for the target
            // frame; the outer walk's specs are stale, so skip the rest
            // of this tick's phases.
            let goto_happened = self
                .frame_info
                .get(&obj)
                .map(|i| i.current_frame)
                .unwrap_or(frame_before_enter)
                != frame_before_enter;
            if !goto_happened {
                // Construct phase start: record each clip's frame-script
                // gate (Ruffle `check_has_pending_script`) and construct
                // the children placed by deferred SWF<=9 gotos queued
                // before this pass.
                self.collect_script_gates();
                self.flush_pending_goto_syncs()?;
                self.construct_vm_timeline_children(vm_pending)?;
                let mut newly = Vec::new();
                self.sync_timeline_children(
                    obj,
                    timeline,
                    &mut newly,
                    TimelineSyncPhase::Construct,
                )?;
                self.prune_timeline_objs(timeline);
                // Gotos queued by the root's own child constructors run if
                // their clip sits behind the deepest placement of this frame.
                let max_depth = timeline.iter().map(|s| s.depth).max().unwrap_or(0);
                self.flush_pending_goto_syncs_after((obj.0, max_depth))?;
                // The walk sync consumed any seek-relinked identities from
                // the previous tick; clear before this tick's
                // frameConstructed, where a goto may mark a fresh display
                // seek pending.
                clear_timeline_seek_pending();
                self.broadcast_event_list("frameConstructed")?;
                if frame >= 0 {
                    let _ = &newly;
                    self.run_subtree_frame_scripts(obj)?;
                }
                self.broadcast_event_list("exitFrame")?;
            }
            let text_fields: Vec<ObjId> = self
                .heap
                .ids()
                .filter(|id| {
                    self.heap.get(*id).and_then(|o| o.text_field.as_ref()).is_some()
                        && self.heap.display_object(*id)
                            .map(|display| display.parent.is_some())
                            .unwrap_or(false)
                })
                .collect();
            for id in text_fields {
                self.text_field_apply_autosize_bounds(id);
            }
            // A pending stage.invalidate() fires its RENDER event at the
            // tick boundary, after exitFrame and before the next enterFrame
            // (stage_invalidate).
            self.dispatch_render_event_if_invalidated()?;
        }
        Ok(())
    }

    /// Run the nested frame triggered by a `gotoAndStop`/`gotoAndPlay` seek
    /// on a DisplayList-driven timeline (Ruffle `run_inner_goto_frame`):
    /// place the target frame's children, broadcast frameConstructed, run
    /// frame scripts for the current frames, then broadcast exitFrame.
    pub fn goto_display_frame(&mut self, timeline: &[TimelineChildSpec]) -> Result<(), Avm2Error> {
        if let Some(obj) = self.root_obj {
            let mut newly = Vec::new();
            self.sync_timeline_children(obj, timeline, &mut newly, TimelineSyncPhase::All)?;
            self.prune_timeline_objs(timeline);
            self.broadcast_event_list("frameConstructed")?;
            self.run_subtree_frame_scripts(obj)?;
            self.broadcast_event_list("exitFrame")?;
        }
        Ok(())
    }

    /// Allow the frame script of `frame` to run again: a goto replays the
    /// target frame's script (unless it is the very script that issued the
    /// goto, which the caller guards by not calling this).
    pub fn replay_frame_script(&mut self, obj: ObjId, frame: i32) {
        if let Some(o) = self.heap.get_mut(obj) {
            o.ran_frames.retain(|&f| f != frame);
        }
    }

    fn method_display_name(&self, abc: &abc::AbcFile, method: u32) -> String {
        let f = FrameInfo {
            abc_id: self.abc_id_for(abc),
            method,
            class: self.cur_class.last().copied(),
            builtin: None,
        };
        self.display_frame(&f)
    }

    fn missing_body_method_name(&self, abc_id: u32, abc: &abc::AbcFile, method: u32) -> String {
        let cabc = self
            .abcs
            .get(abc_id as usize)
            .map(|a| &**a)
            .unwrap_or(abc);
        for ci in 0..self.classes.len() {
            let c = &self.classes[ci];
            if c.abc_id != abc_id {
                continue;
            }
            for (is_static, traits) in [(false, &c.instance_traits), (true, &c.class_traits)] {
                for tr in traits {
                    let m = match tr.kind {
                        abc::TraitKind::Method { method: m, .. }
                        | abc::TraitKind::Getter { method: m, .. }
                        | abc::TraitKind::Setter { method: m, .. } => m,
                        abc::TraitKind::Function { function: m, .. } => m,
                        _ => continue,
                    };
                    if m == method {
                        let name = self.class_display_name(ci);
                        let tn = Self::format_qname_display(cabc, tr.name);
                        return if is_static {
                            format!("{name}${tn}()")
                        } else {
                            format!("{name}/{tn}()")
                        };
                    }
                }
            }
        }
        if let Some(name) = abc.method_name(method) {
            if !name.is_empty() {
                return format!("{name}()");
            }
        }
        format!("MethodInfo-{method}()")
    }

    fn arg_count_error(&mut self, display: &str, expected: usize, got: usize) -> Avm2Error {
        let msg = format!(
            "Error #1063: Argument count mismatch on {display}. Expected {expected}, got {got}."
        );
        Avm2Error::Threw {
            value: self.new_error_obj("ArgumentError", &msg, 1063),
            offset: 0,
        }
    }

    fn coerce_to_number_vm(
        &mut self,
        abc: &abc::AbcFile,
        v: &Value,
        offset: usize,
    ) -> Result<f64, Avm2Error> {
        let p = self.to_primitive_vm(abc, v, false, offset, 0)?;
        Ok(p.as_number())
    }

    fn coerce_to_vector_type(
        &mut self,
        v: &Value,
        elem: &VectorElem,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        if matches!(v, Value::Undefined | Value::Null) {
            return Ok(Value::Null);
        }
        if self.value_matches_vector_type(v, elem) {
            return Ok(v.clone());
        }
        let target = Self::vector_type_target_name(elem);
        Err(self.vector_type_error(v, &target, offset))
    }

    fn coerce_to_type_value(
        &mut self,
        abc: &abc::AbcFile,
        v: &Value,
        name: &str,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        if name.starts_with("Vector.<") || name.starts_with("__AS3__.vec::Vector.<") {
            if let Some(elem) = self.vector_elem_from_type_name(name) {
                return self.coerce_to_vector_type(v, &elem, offset);
            }
        }
        let local = name.rsplit("::").next().unwrap_or(name);
        let local = local.rsplit('.').next().unwrap_or(local);
        match local {
            "int" => {
                let n = self.coerce_to_number_vm(abc, v, offset)?;
                Ok(Value::Number(f64::from(to_int32(n))))
            }
            "uint" => {
                let n = self.coerce_to_number_vm(abc, v, offset)?;
                Ok(Value::Number(f64::from(to_uint32(n))))
            }
            "Number" | "number" | "double" | "float" => {
                Ok(Value::Number(self.coerce_to_number_vm(abc, v, offset)?))
            }
            "Boolean" | "boolean" | "bool" => Ok(Value::Bool(v.as_bool())),
            _ => {
                if matches!(local, "String" | "string") && matches!(v, Value::Null) {
                    return Ok(string_null_value());
                }
                if matches!(v, Value::Undefined | Value::Null) {
                    return Ok(Value::Null);
                }
                match local {
                    "String" | "string" => {
                        if is_string_null_value(v) {
                            return Ok(v.clone());
                        }
                        let s = self.coerce_to_string_vm(abc, v, offset, 0)?;
                        Ok(Value::String(Rc::from(s)))
                    }
                    "Object" | "*" => Ok(v.clone()),
                    other => {
                        if self.type_matches(v, other) {
                            Ok(v.clone())
                        } else if self.class_by_name.contains_key(other)
                            || self.class_by_name.contains_key(name)
                        {
                            // TypeError #1034: Type Coercion failed. Only
                            // throw for names that resolve to a known class;
                            // exotic/unparsed spellings (e.g. malformed
                            // `Vector.<...>` names) pass through unchanged.
                            Err(self.type_coercion_error(v, name, offset))
                        } else {
                            Ok(v.clone())
                        }
                    }
                }
            }
        }
    }

    /// Invoke a method info index with `args` in declaration order.
    /// AVM2 local 0 is the receiver (`this`); parameters start at local 1.
    fn call_method(
        &mut self,
        abc: &abc::AbcFile,
        method: u32,
        this: Value,
        args: Vec<Value>,
    ) -> Result<Value, Avm2Error> {
        // A top-level script function does not have a class object that could
        // trigger its script initializer through `ensure_script_for_value`.
        // Initialize the defining script on the first actual method call.
        let abc_id = self.abc_id_for(abc);
        let stored_abc = self
            .abcs
            .get(abc_id as usize)
            .map(|stored| std::ptr::eq(&**stored, abc))
            .unwrap_or(false);
        if stored_abc {
            let script = abc.scripts.iter().enumerate().find_map(|(si, script)| {
                let defines_method = script.traits.iter().any(|tr| match tr.kind {
                    abc::TraitKind::Method { method: m, .. }
                    | abc::TraitKind::Getter { method: m, .. }
                    | abc::TraitKind::Setter { method: m, .. }
                    | abc::TraitKind::Function { function: m, .. } => m == method,
                    _ => false,
                });
                defines_method.then_some((abc_id, si as u32, script.init_method))
            });
            if let Some((id, si, init_method)) = script {
                if method != init_method {
                    self.run_script_init(id, si)?;
                }
            }
        }
        let supplied_callee = self.next_callee.take();
        let outer_scopes = self.pending_outer_scopes.take().unwrap_or_default();
        if self.call_depth >= 1024 {
            return Err(Avm2Error::InvalidIndex { what: "call depth", index: method, offset: 0 });
        }
        let body = match abc.method_bodies.iter().find(|b| b.method == method) {
            Some(body) => body,
            None => {
                let display = self.missing_body_method_name(abc_id, abc, method);
                let err = self.new_error_obj(
                    "VerifyError",
                    &format!("Error #1001: The method {display} is not implemented."),
                    1001,
                );
                return Err(Avm2Error::Threw { value: err, offset: 0 });
            }
        };
        let minfo = abc.methods.get(method as usize).cloned();
        let param_count = minfo.as_ref().map(|m| m.param_count as usize).unwrap_or(0);
        let need_rest = minfo
            .as_ref()
            .map_or(false, |m| m.flags & abc::method_flags::NEED_REST != 0);
        let need_arguments = minfo.as_ref().map_or(false, |m| m.need_arguments());
        let variadic = need_rest || need_arguments;
        let is_function = method_is_function(abc, method);
        let untyped = minfo.as_ref().map_or(true, |m| {
            let params_untyped = m.params.iter().all(|&pi| {
                matches!(multiname_name(abc, pi).as_deref(), None | Some("") | Some("*"))
            });
            params_untyped && m.optional_defaults.is_empty()
        });
        let unchecked = is_function && untyped;
        let defaults: Vec<Value> = minfo
            .as_ref()
            .map(|m| {
                m.optional_defaults
                    .iter()
                    .map(|dv| default_to_value(abc, Some(dv.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let default_start = param_count.saturating_sub(defaults.len());
        let required = default_start;
        if args.len() > param_count && !variadic && !unchecked {
            let display = self.method_display_name(abc, method);
            return Err(self.arg_count_error(&display, required, args.len()));
        }
        if args.len() < required && !unchecked {
            let display = self.method_display_name(abc, method);
            return Err(self.arg_count_error(&display, required, args.len()));
        }
        let mut bound: Vec<Value> = Vec::with_capacity(param_count);
        for i in 0..param_count {
            let mut v = if i < args.len() {
                args[i].clone()
            } else if i >= default_start && i - default_start < defaults.len() {
                defaults[i - default_start].clone()
            } else {
                Value::Undefined
            };
            if let Some(m) = &minfo {
                if let Some(&pm) = m.params.get(i) {
                    if let Some(tname) = multiname_name(abc, pm) {
                        if !tname.is_empty() && tname != "*" {
                            v = self.coerce_to_type_value(abc, &v, &tname, 0)?;
                        }
                    }
                }
            }
            bound.push(v);
        }

        // Every activation needs a callable identity for arguments.callee.
        // call_value supplies it for ordinary function calls; initializers
        // entered directly get a temporary MethodRef function object.
        let callee = if let Some(id) = supplied_callee {
            Some(id)
        } else if need_arguments {
            let class = self.cur_class.last().copied();
            let abc_id = self.abc_id_for(abc);
            let captured = self.scopes.clone();
            let id = self.heap.allocate(ScriptObject {
                script_method: Some(MethodRef { method, class, abc_id }),
                closure_scopes: Some(captured),
                ..Default::default()
            });
            self.ensure_function_object(id, method_required_params(abc, method));
            Some(id)
        } else {
            None
        };
        self.callee_stack.push(callee);

        // Cap local allocation defensively. Local 0 is `this`; params follow,
        // then the rest/arguments array for variadic methods.
        let extra = if variadic { 1 } else { 0 };
        let want = (body.num_locals as usize)
            .max(1 + param_count + extra)
            .min(1 << 20);
        let mut locals = vec![Value::Undefined; want];
        locals[0] = this;
        for i in 0..param_count {
            let li = 1 + i;
            if li < locals.len() {
                locals[li] = bound[i].clone();
            }
        }
        if variadic {
            let slot = 1 + param_count;
            let values: Vec<Value> = if need_rest {
                args.iter().skip(param_count).cloned().collect()
            } else {
                (0..args.len())
                    .map(|i| {
                        if i < param_count {
                            bound[i].clone()
                        } else {
                            args[i].clone()
                        }
                    })
                    .collect()
            };
            let arr = self.new_array_with(values, None);
            if need_arguments {
                if let Value::Object(aid) = arr {
                    if let Some(o) = self.heap.get_mut(aid) {
                        o.is_arguments = true;
                    }
                    let callee = self
                        .callee_stack
                        .last()
                        .copied()
                        .flatten()
                        .map(Value::Object)
                        .unwrap_or(Value::Undefined);
                    self.heap.set_prop(aid, Rc::from("callee"), callee);
                }
            }
            if slot < locals.len() {
                locals[slot] = arr;
            }
        }
        self.call_depth += 1;
        self.scope_frames
            .push((self.scopes.len(), outer_scopes));
        // Keep `cur_class` pointed at the class whose method is executing so
        // `super`/`super()` resolution and frame display names are correct
        // for ordinary instance-method calls (not just constructors).
        // A dispatch class set by `call_value` (the invoked method entry's
        // class) wins: re-executed `NewClass` leaves several classes sharing
        // one method index, so `method_owner_class` may guess wrong.
        let owner_class = self
            .dispatch_class
            .take()
            .or_else(|| self.method_owner_class(abc, method));
        if let Some(c) = owner_class {
            self.cur_class.push(c);
        }
        self.frames.push(FrameInfo {
            abc_id: self.abc_id_for(abc),
            method,
            class: owner_class.or_else(|| self.cur_class.last().copied()),
            builtin: None,
        });
        self.offset_stack.push(0);
        self.interpreter_stack
            .push(method_runs_in_interpreter_mode(abc, method));
        let mut start_offset: Option<usize> = None;
        let mut initial_stack: Vec<Value> = Vec::new();
        let r = loop {
            let exec = self
                .exec_body(
                    abc,
                    body,
                    &mut locals,
                    start_offset,
                    std::mem::take(&mut initial_stack),
                )
                .and_then(|v| {
                    // Return-type coercion happens at the return site so the
                    // method's own try/catch sees TypeError #1034 (AS3).
                    let ret_name = minfo
                        .as_ref()
                        .filter(|m| m.return_type != 0)
                        .and_then(|m| multiname_name(abc, m.return_type));
                    match ret_name {
                        Some(tname) if !tname.is_empty() && tname != "*" && tname != "void" => {
                            self.coerce_to_type_value(abc, &v, &tname, 0)
                        }
                        _ => Ok(v),
                    }
                });
            match exec {
                Ok(v) => break Ok(v),
                Err(e) => {
                    let err_off = self.offset_stack.last().copied().unwrap_or(0);
                    // A verification failure happens before the body starts;
                    // it must propagate to the caller rather than being caught
                    // by this method's own exception table.
                    let pre_exec_verify = matches!(
                        &e,
                        Avm2Error::Threw { offset, .. } if *offset == usize::MAX
                    );
                    let caught = if pre_exec_verify {
                        None
                    } else {
                        self.match_exception(abc, body, err_off, &e)
                    };
                    match caught {
                        Some((value, target)) => {
                            start_offset = Some(target as usize);
                            initial_stack = vec![value];
                            continue;
                        }
                        None => {
                            let extra = match &e {
                                Avm2Error::Threw { value: Value::Object(id), .. } => {
                                    self.format_error_object(*id)
                                }
                                _ => String::new(),
                            };
                            if std::env::var("RUSTFLASH_DEBUG_AVM2").is_ok() {
                                eprintln!(
                                    "TEMP uncaught {:?} {} method={} abc_id={} off={} exceptions={:?} depth={}",
                                    e,
                                    extra,
                                    body.method,
                                    self.abc_id_for(abc),
                                    err_off,
                                    body.exceptions,
                                    self.call_depth
                                );
                            }
                            // Once this activation has declined to catch its
                            // own pre-execution VerifyError, hand it to the
                            // caller as a regular throw so the caller's
                            // try/catch can catch it normally.
                            let e = if pre_exec_verify {
                                match e {
                                    Avm2Error::Threw { value, .. } => {
                                        Avm2Error::Threw { value, offset: 0 }
                                    }
                                    other => other,
                                }
                            } else {
                                e
                            };
                            break Err(e);
                        }
                    }
                }
            }
        };
        // Coerce the result to the method's declared return type (AS3
        // return-type coercion) happens inside the body loop above.
        if owner_class.is_some() {
            self.cur_class.pop();
        }
        self.frames.pop();
        self.scope_frames.pop();
        self.offset_stack.pop();
        self.interpreter_stack.pop();
        self.callee_stack.pop();
        self.call_depth -= 1;
        r
    }

    /// TypeError #1034 "Type Coercion failed: cannot convert %1 to %2." for
    /// failed typed assignments/returns/arguments.
    fn type_coercion_error(&mut self, v: &Value, target: &str, offset: usize) -> Avm2Error {
        let debug = match v {
            Value::Object(id) => {
                if let Some(&ci) = self.class_idx_by_obj.get(id) {
                    let d = self.class_qualified_name(ci);
                    let q = if &*self.classes[ci].name == d {
                        qualify_builtin_class_name(&d)
                    } else {
                        d
                    };
                    format!("{q}$@{:011x}", 0)
                } else {
                    let name = self
                        .class_idx_for_instance(*id)
                        .map(|ci| {
                            let d = self.class_qualified_name(ci);
                            if &*self.classes[ci].name == d {
                                qualify_builtin_class_name(&d)
                            } else {
                                d
                            }
                        })
                        .unwrap_or_else(|| "Object".to_string());
                    format!("{}@{:011x}", name, 0)
                }
            }
            other => match other {
                Value::String(s) => format!("\"{s}\""),
                v => self.value_to_string(v),
            },
        };
        let class_name = match self.class_by_name.get(target).copied() {
            Some(ci) => {
                let d = self.class_qualified_name(ci);
                let q = if &*self.classes[ci].name == d {
                    qualify_builtin_class_name(&d)
                } else {
                    d
                };
                q.replace("::", ".")
            }
            None => target.to_string(),
        };
        let err = self.new_error_obj(
            "TypeError",
            &format!("Error #1034: Type Coercion failed: cannot convert {debug} to {class_name}."),
            1034,
        );
        Avm2Error::Threw { value: err, offset }
    }

    /// Find the first exception table entry covering `error_offset` whose
    /// type matches `err`. Returns the caught value and target byte offset.
    fn match_exception(
        &self,
        abc: &abc::AbcFile,
        body: &abc::MethodBody,
        error_offset: usize,
        err: &Avm2Error,
    ) -> Option<(Value, u32)> {
        let is_thrown = matches!(err, Avm2Error::Threw { .. });
        let caught_value = match err {
            Avm2Error::Threw { value, .. } => value.clone(),
            other => Value::String(Rc::from(format!("Error: {other}"))),
        };
        for ex in &body.exceptions {
            if error_offset < ex.from_offset as usize || error_offset >= ex.to_offset as usize {
                continue;
            }
            let matches = if ex.type_name == 0 {
                true
            } else {
                match multiname_name(abc, ex.type_name) {
                    None => true,
                    Some(name) if name.is_empty() || name == "*" => true,
                    Some(name) => {
                        if is_thrown {
                            self.type_matches(&caught_value, &name)
                        } else {
                            // Runtime failures behave as Error objects.
                            matches!(
                                name.as_str(),
                                "Error"
                                    | "Object"
                                    | "ArgumentError"
                                    | "TypeError"
                                    | "RangeError"
                                    | "ReferenceError"
                                    | "SyntaxError"
                                    | "URIError"
                                    | "EvalError"
                                    | "SecurityError"
                                    | "VerifyError"
                                    | "DefinitionError"
                                    | "IOError"
                                    | "EOFError"
                                    | "MemoryError"
                                    | "StackOverflowError"
                                    | "IllegalOperationError"
                                    | "ScriptTimeoutError"
                                    | "InvalidSWFError"
                                    | "UninitializedError"
                                    | "DRMManagerError"
                            )
                        }
                    }
                }
            };
            if matches {
                return Some((caught_value, ex.target_offset));
            }
        }
        None
    }

    /// Stringify a runtime value the way ActionScript's `String(v)`/`trace`
    /// does for the object kinds implemented so far. Class objects print as
    /// `[class Name]`, instances as `[object ClassName]` (plain objects as
    /// `[object Object]`), arrays via join, error instances via
    /// `name: message`. Function entries print the generic Function form.
    fn value_to_string(&self, v: &Value) -> String {
        match v {
            Value::Object(id) => {
                if *id == self.global_scope || *id == self.script_global {
                    return "[object global]".to_string();
                }
                if let Some(&ci) = self.class_idx_by_obj.get(id) {
                    return format!("[class {}]", self.classes[ci].name);
                }
                let Some(obj) = self.heap.get(*id) else { return "[object Object]".to_string() };
                if obj.script_method.is_some() || obj.native.is_some() || obj.builtin.is_some() {
                    return "function Function() {}".to_string();
                }
                if let Some(state) = &obj.xml {
                    return match &state.value {
                        avm2_e4x::XmlValue::Node(node) => avm2_e4x::node_xml_to_string(
                            node,
                            state.settings.pretty_printing,
                            state.settings.pretty_indent,
                        ),
                        avm2_e4x::XmlValue::List(list) => list.to_string(),
                        _ => String::new(),
                    };
                }
                if let Some((uri, local)) = &obj.qname {
                    return Self::qname_as_uri(uri.as_deref(), local);
                }
                if let Some(uri) = &obj.namespace_uri {
                    return uri.to_string();
                }
                if obj.is_array {
                    return self.array_join(*id, ",");
                }
                if let Some(info) = &obj.regexp {
                    return Self::regexp_string_value(info);
                }
                if let Some(ba) = &obj.bytearray {
                    return Self::bytearray_text(ba.as_slice());
                }
                // Error instances/prototypes print their custom form via the
                // same `name`/`message` rules as Error.prototype.toString.
                if self.error_class_name(*id).is_some() {
                    return self.format_error_object(*id);
                }
                // Prototype objects are plain Object instances in avmplus —
                // their class is Object — so they print "[object Object]"
                // even though they are registered as a class prototype
                // (corpus `supercalls_weird`).
                if self.class_idx_by_proto.contains_key(id) {
                    return "[object Object]".to_string();
                }
                let mut cur = obj.prototype;
                for _ in 0..MAX_PROTO_DEPTH {
                    let Some(p) = cur else { break };
                    if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                        return format!("[object {}]", self.classes[ci].name);
                    }
                    cur = self.heap.get(p).and_then(|o| o.prototype);
                }
                "[object Object]".to_string()
            }
            _ => v.as_string(),
        }
    }

    /// Format an Error-like object the way `Error.prototype.toString` does:
    /// `name` when `message` is the empty string, otherwise `name: message`.
    /// Missing `name`/`message` stringify as `undefined` (matching the
    /// playerglobal DRMManagerError prototype behavior).
    /// VM-aware ToString coercion: invokes a user-defined `toString` method
    /// (including prototype overrides) while falling back to the static
    /// formatting in [`Self::value_to_string`] for built-ins and plain values.
    fn coerce_to_string_vm(
        &mut self,
        abc: &abc::AbcFile,
        v: &Value,
        offset: usize,
        depth: u32,
    ) -> Result<String, Avm2Error> {
        if let Value::Object(id) = v {
            if self.class_idx_by_obj.contains_key(id) {
                return Ok(self.value_to_string(v));
            }
            let callable = self
                .heap
                .get(*id)
                .map_or(false, |o| o.script_method.is_some() || o.native.is_some() || o.builtin.is_some());
            if callable {
                return Ok("function Function() {}".to_string());
            }
            if depth < 8 {
                let is_proxy = self.object_is_proxy(*id) && !self.is_dictionary_obj(*id);
                if is_proxy {
                    // Proxy objects route toString/valueOf through their
                    // callProperty handler (side effects fire).
                    let prim = self.to_primitive_vm(abc, v, true, offset, depth)?;
                    return Ok(prim.as_string());
                }
                if let Some(f) = self.heap.lookup(*id, "toString") {
                    let is_callable = matches!(&f, Value::Object(fid) if self
                        .heap
                        .get(*fid)
                        .map_or(false, |o| o.builtin.is_some()
                            || o.native.is_some()
                            || o.script_method.is_some()));
                    if is_callable {
                        let r = self.call_value(abc, f, Value::Object(*id), Vec::new(), offset)?;
                        match r {
                            Value::String(ref s) => {
                                return Ok(if is_string_null_string(s) {
                                    "null".to_string()
                                } else {
                                    s.to_string()
                                });
                            }
                            Value::Number(_) | Value::Bool(_) | Value::Null | Value::Undefined => {
                                return Ok(r.as_string());
                            }
                            Value::Object(_) => {
                                // A toString that returns an object is ignored in
                                // favor of the default formatting below.
                            }
                        }
                    }
                } else if let Some(dname) = self.heap.get(*id).and_then(|o| {
                    if o.is_activation {
                        Some(Rc::from("activation"))
                    } else {
                        o.sealed_name.clone()
                    }
                }) {
                    // Catch-scope and activation objects have no inherited
                    // toString: the property access throws ReferenceError
                    // #1069 naming the variable.
                    let err = self.new_error_obj(
                        "ReferenceError",
                        &format!(
                            "Error #1069: Property toString not found on {dname} and there is no default value."
                        ),
                        1069,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
            }
            return Ok(self.value_to_string(v));
        }
        Ok(v.as_string())
    }

    /// Convert a value to a primitive, invoking `valueOf`/`toString` methods
    /// on objects as ECMAScript's ToPrimitive does. `prefer_string` selects
    /// the `toString`-first order (used for `+` and string contexts). Proxy
    /// objects resolve the methods through their `callProperty` handler;
    /// when both handlers return objects the call fails with TypeError
    /// #1050 ("Cannot convert %1 to primitive.").
    fn to_primitive_vm(
        &mut self,
        abc: &abc::AbcFile,
        v: &Value,
        prefer_string: bool,
        offset: usize,
        depth: u32,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = v else {
            return Ok(v.clone());
        };
        if self.class_idx_by_obj.contains_key(id) {
            return Ok(Value::String(Rc::from(self.value_to_string(v))));
        }
        if depth >= 8 {
            return Ok(Value::String(Rc::from(self.value_to_string(v))));
        }
        let is_proxy = self.object_is_proxy(*id) && !self.is_dictionary_obj(*id);
        let order: [&str; 2] = if prefer_string {
            ["toString", "valueOf"]
        } else {
            ["valueOf", "toString"]
        };
        for name in order {
            let r = if is_proxy {
                Some(self.proxy_call_property(
                    abc,
                    *id,
                    name,
                    Value::String(Rc::from(name)),
                    Vec::new(),
                    offset,
                )?)
            } else {
                self.heap.lookup(*id, name).and_then(|f| {
                    let callable = matches!(&f, Value::Object(fid) if self
                        .heap
                        .get(*fid)
                        .map_or(false, |o| o.builtin.is_some()
                            || o.native.is_some()
                            || o.script_method.is_some()));
                    callable.then_some(f)
                })
                .map(|f| self.call_value(abc, f, Value::Object(*id), Vec::new(), offset))
                .transpose()?
            };
            if let Some(r) = r {
                if !matches!(r, Value::Object(_) | Value::Null) {
                    return Ok(r);
                }
                // A Proxy returning object-null has not produced a primitive
                // yet: Flash continues with the other method and eventually
                // throws #1050. Undefined and String-null remain primitives.
                if matches!(r, Value::Null) && !is_proxy {
                    return Ok(r);
                }
            }
        }
        if is_proxy {
            // Both proxy handlers returned objects: TypeError #1050.
            let name = self
                .class_idx_for_instance(*id)
                .map(|ci| self.classes[ci].name.to_string())
                .unwrap_or_else(|| "Object".to_string());
            let err = self.new_error_obj(
                "TypeError",
                &format!("Error #1050: Cannot convert {name} to primitive."),
                1050,
            );
            return Err(Avm2Error::Threw { value: err, offset });
        }
        Ok(Value::String(Rc::from(self.value_to_string(v))))
    }

    /// ToNumber of an already-primitive value (AS3 numeric coercion of
    /// strings/booleans; `null` is 0, `undefined`/junk is NaN).
    fn vm_to_number(&self, v: &Value) -> f64 {
        match v {
            Value::Number(n) => *n,
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::String(s) => {
                let t = s.trim();
                if t.is_empty() {
                    return 0.0;
                }
                let (sign, body) = match t.as_bytes().first() {
                    Some(b'+') => (1.0, &t[1..]),
                    Some(b'-') => (-1.0, &t[1..]),
                    _ => (1.0, t),
                };
                // AS3 accepts exactly "Infinity" (any sign) but rejects
                // the lowercase "infinity"/"inf" spellings Rust's parse
                // allows; "NaN" maps to NaN either way.
                if body == "Infinity" {
                    return sign * f64::INFINITY;
                }
                if body.eq_ignore_ascii_case("inf")
                    || body.eq_ignore_ascii_case("infinity")
                    || body.eq_ignore_ascii_case("nan")
                {
                    return f64::NAN;
                }
                // AS3 parses 0x-prefixed strings as hexadecimal integers.
                if body.len() > 2 && (body.starts_with("0x") || body.starts_with("0X")) {
                    return match u64::from_str_radix(&body[2..], 16) {
                        Ok(n) => sign * n as f64,
                        Err(_) => f64::NAN,
                    };
                }
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
            Value::Null => 0.0,
            _ => f64::NAN,
        }
    }

    fn add_values(
        &mut self,
        abc: &abc::AbcFile,
        a: &Value,
        b: &Value,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        if let Some(value) = self.xml_add_values(abc, a, b, offset)? {
            return Ok(value);
        }
        let pa = self.to_primitive_vm(abc, a, true, offset, 0)?;
        let pb = self.to_primitive_vm(abc, b, true, offset, 0)?;
        if matches!(pa, Value::String(_)) || matches!(pb, Value::String(_)) {
            let sa = self.value_to_string(&pa);
            let sb = self.value_to_string(&pb);
            let joined = self.intern_concat_string(format!("{sa}{sb}"));
            return Ok(Value::String(joined));
        }
        Ok(Value::Number(pa.as_number() + pb.as_number()))
    }

    fn format_qname_display(abc: &abc::AbcFile, multiname_idx: u32) -> String {
        if let abc::Multiname::QName { namespace, name }
        | abc::Multiname::QNameA { namespace, name } = abc.multiname(multiname_idx).cloned().unwrap_or(
            abc::Multiname::QName { namespace: 0, name: 0 },
        )
        {
            let local = abc.string(name).unwrap_or("");
            let ns = abc.namespace(namespace);
            let public = matches!(ns.map(|n| n.kind), Some(0x08) | Some(0x16));
            if public {
                if let Some(uri) = abc.namespace_name(namespace) {
                    if !uri.is_empty() {
                        return format!("{uri}::{local}");
                    }
                }
            }
            return local.to_string();
        }
        multiname_name(abc, multiname_idx).unwrap_or_default()
    }

    fn class_display_name(&self, ci: usize) -> String {
        let c = &self.classes[ci];
        if let Some(cabc) = self.abcs.get(c.abc_id as usize) {
            if let Some(inst) = cabc.instances.iter().find(|inst| {
                inst.init_method == c.ctor
                    || multiname_name(cabc, inst.name).as_deref() == Some(&*c.name)
            }) {
                let s = Self::format_qname_display(cabc, inst.name);
                if !s.is_empty() {
                    return s;
                }
            }
        }
        c.name.to_string()
    }

    /// Flash's ReferenceError class spelling uses a dot between a non-empty
    /// namespace URI and the local class name (including compiler-generated
    /// private namespaces such as `Test.as$38`).
    fn class_error_name(&self, ci: usize) -> String {
        let c = &self.classes[ci];
        if let Some(cabc) = self.abcs.get(c.abc_id as usize) {
            if let Some(inst) = cabc.instances.iter().find(|inst| {
                inst.init_method == c.ctor
                    || multiname_name(cabc, inst.name).as_deref() == Some(&*c.name)
            }) {
                if let Some(abc::Multiname::QName { namespace, name, .. }
                | abc::Multiname::QNameA { namespace, name, .. }) = cabc.multiname(inst.name)
                {
                    let local = cabc.string(*name).map(str::to_owned).unwrap_or_else(|| c.name.to_string());
                    if let Some(uri) = cabc.namespace_name(*namespace) {
                        if !uri.is_empty() {
                            return format!("{uri}.{local}");
                        }
                    }
                    return local;
                }
                if let Some(qualified) = multiname_to_qualified_name(cabc, inst.name) {
                    if !qualified.is_empty() {
                        return qualified.replace("::", ".");
                    }
                }
            }
        }
        c.name.to_string()
    }

    /// Class name including its namespace URI when non-empty (Ruffle's
    /// `Multiname::to_qualified_name` form, e.g. `rs.ruffle::CustomClass`).
    fn class_qualified_name(&self, ci: usize) -> String {
        let c = &self.classes[ci];
        if let Some(cabc) = self.abcs.get(c.abc_id as usize) {
            if let Some(inst) = cabc.instances.iter().find(|inst| {
                inst.init_method == c.ctor
                    || multiname_name(cabc, inst.name).as_deref() == Some(&*c.name)
            }) {
                if let Some(s) = multiname_to_qualified_name(cabc, inst.name) {
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
        }
        c.name.to_string()
    }

    fn display_frame(&self, f: &FrameInfo) -> String {
        if let Some(name) = f.builtin {
            return name.to_string();
        }
        let Some(abc) = self.abcs.get(f.abc_id as usize) else {
            return format!("MethodInfo-{}()", f.method);
        };
        if abc.scripts.iter().any(|s| s.init_method == f.method) {
            return "global$init()".to_string();
        }
        if let Some(class_obj) = f.class {
            if let Some(&ci) = self.class_idx_by_obj.get(&class_obj) {
                let name = self.class_display_name(ci);
                let c = &self.classes[ci];
                let cabc = self.abcs.get(c.abc_id as usize).unwrap_or(abc);
                if f.method == c.ctor {
                    return format!("{name}()");
                }
                if f.method == c.cinit {
                    return format!("{name}$cinit()");
                }
                for tr in &c.instance_traits {
                    let (kind, m) = match tr.kind {
                        abc::TraitKind::Method { method, .. } | abc::TraitKind::Function { function: method, .. } => ("", method),
                        abc::TraitKind::Getter { method, .. } => ("get ", method),
                        abc::TraitKind::Setter { method, .. } => ("set ", method),
                        _ => ("", u32::MAX),
                    };
                    if m == f.method {
                        let tn = Self::format_qname_display(cabc, tr.name);
                        return format!("{name}/{kind}{tn}()");
                    }
                }
                for tr in &c.class_traits {
                    let (kind, m) = match tr.kind {
                        abc::TraitKind::Method { method, .. } | abc::TraitKind::Function { function: method, .. } => ("", method),
                        abc::TraitKind::Getter { method, .. } => ("get ", method),
                        abc::TraitKind::Setter { method, .. } => ("set ", method),
                        _ => ("", u32::MAX),
                    };
                    if m == f.method {
                        let tn = Self::format_qname_display(cabc, tr.name);
                        return format!("{name}$/{kind}{tn}()");
                    }
                }
            }
        }
        if method_is_function(abc, f.method)
            && abc.methods.get(f.method as usize).map_or(false, |m| m.name != 0)
        {
            let name = abc.method_name(f.method).unwrap_or("");
            return format!(
                "Function/{}()",
                if name.is_empty() { "<anonymous>" } else { name }
            );
        }
        let name = abc.method_name(f.method).unwrap_or("");
        if !name.is_empty() {
            return format!("{name}()");
        }
        format!("MethodInfo-{}()", f.method)
    }

    fn capture_stack_trace(&self) -> Rc<str> {
        let mut out = String::new();
        for f in self.frames.iter().rev().take(64) {
            out.push_str("\n\tat ");
            out.push_str(&self.display_frame(f));
        }
        Rc::from(out)
    }

    /// Current call-stack frames formatted like `Error.getStackTrace`, for
    /// host-side diagnostics of internal errors.
    pub fn stack_trace_string(&self) -> String {
        self.capture_stack_trace().to_string()
    }

    /// Format an uncaught AVM2 error the way Flash's debug trace does.
    /// Arbitrary thrown values are stringified through their own `toString`
    /// implementation (including side effects), and explicit throws retain
    /// the call stack even when the thrown value is not an Error object.
    pub fn format_uncaught_error(&mut self, err: &Avm2Error) -> Option<String> {
        let Avm2Error::Threw { value, .. } = err else {
            return None;
        };
        let object_stack = match value {
            Value::Object(id) => self
                .heap
                .get(*id)
                .and_then(|o| o.captured_stack.clone()),
            _ => None,
        };
        let throw_stack = self.last_throw.as_ref().and_then(|(thrown, stack)| {
            if thrown == value {
                Some(Rc::clone(stack))
            } else {
                None
            }
        });
        let stack = object_stack.or(throw_stack);
        let stringified = if let Some(abc) = self.abcs.first().cloned() {
            match self.coerce_to_string_vm(&abc, value, 0, 0) {
                Ok(s) => s,
                Err(_) => "<failed to display AVM error>".to_string(),
            }
        } else {
            self.value_to_string(value)
        };
        let mut out = stringified;
        if let Some(stack) = stack {
            out.push_str(&stack);
        }
        Some(out)
    }

    /// Perform Flash's second, log-only uncaught-error stringification pass.
    /// Callers trace the first formatted result before invoking this method;
    /// user-defined toString side effects therefore appear in the right order.
    pub fn stringify_uncaught_error_again(&mut self, err: &Avm2Error) {
        let Avm2Error::Threw { value, .. } = err else {
            return;
        };
        if let Some(abc) = self.abcs.first().cloned() {
            let _ = self.coerce_to_string_vm(&abc, value, 0, 0);
        }
    }

    fn format_error_object(&self, id: ObjId) -> String {
        // DRMManagerError instances override toString with a detailed
        // message; the prototype (which has no subErrorID) falls through to
        // the generic Error formatting (printing "undefined: undefined").
        if let Some(cn) = self.error_class_name(id) {
            if &*cn == "DRMManagerError" {
                if let Some(sub_v) = self.heap.lookup(id, "subErrorID") {
                    let msg_v = self.heap.lookup(id, "message").unwrap_or(Value::Undefined);
                    let eid_v = self.heap.lookup(id, "errorID").unwrap_or(Value::Undefined);
                    return format!(
                        "DRMManagerError: '{}', error ID:'{}', subErrorID:'{}'",
                        self.value_to_string(&msg_v),
                        self.value_to_string(&eid_v),
                        self.value_to_string(&sub_v)
                    );
                }
            }
        }
        let name_v = self.heap.lookup(id, "name").unwrap_or(Value::Undefined);
        let name = self.value_to_string(&name_v);
        let msg_v = self.heap.lookup(id, "message").unwrap_or(Value::Undefined);
        match &msg_v {
            Value::String(s) if s.is_empty() => name,
            _ => format!("{}: {}", name, self.value_to_string(&msg_v)),
        }
    }

    /// Class name of the nearest Error (or Error subclass) represented by an
    /// object (instance or prototype), if any.
    fn error_class_name(&self, id: ObjId) -> Option<Rc<str>> {
        // Direct prototype object, or the instance's own prototype.
        let mut ci_opt = self.class_idx_by_proto.get(&id).copied();
        if ci_opt.is_none() {
            let mut cur = self.heap.get(id).and_then(|o| o.prototype);
            for _ in 0..MAX_PROTO_DEPTH {
                let Some(p) = cur else { break };
                if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                    ci_opt = Some(ci);
                    break;
                }
                cur = self.heap.get(p).and_then(|o| o.prototype);
            }
        }
        let ci = ci_opt?;
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let c = cur?;
            if &*self.classes[c].name == "Error" {
                return Some(Rc::clone(&self.classes[ci].name));
            }
            cur = self.classes[c].super_idx;
        }
        None
    }

    fn class_is_event(&self, ci: usize) -> bool {
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if &*self.classes[c].name == "Event" {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn init_event_props(&mut self, id: ObjId, args: &[Value]) {
        let ty = args
            .first()
            .filter(|v| !matches!(v, Value::Undefined | Value::Null))
            .map(|v| self.value_to_string(v))
            .unwrap_or_default();
        let ci = self.class_idx_for_instance(id);
        let is_kind = |vm: &Self, name: &str| -> bool {
            ci.map(|ci| vm.class_is_kind(ci, name)).unwrap_or(false)
        };
        // MouseEvent/KeyboardEvent default to bubbling; plain Event does not.
        let default_bubbles = is_kind(self, "MouseEvent")
            || is_kind(self, "KeyboardEvent")
            || is_kind(self, "TextEvent")
            || is_kind(self, "ErrorEvent");
        let bubbles = args.get(1).map(|v| v.as_bool()).unwrap_or(default_bubbles);
        let cancelable = args.get(2).map(|v| v.as_bool()).unwrap_or(false);
        self.heap.set_prop(id, Rc::from("type"), Value::String(Rc::from(ty)));
        self.heap.set_prop(id, Rc::from("bubbles"), Value::Bool(bubbles));
        self.heap.set_prop(id, Rc::from("cancelable"), Value::Bool(cancelable));
        self.heap.set_prop(id, Rc::from("eventPhase"), Value::Number(2.0));
        self.heap.set_prop(id, Rc::from("target"), Value::Null);
        self.heap.set_prop(id, Rc::from("currentTarget"), Value::Null);
        if is_kind(self, "ContextMenuEvent") {
            self.heap.set_prop(id, Rc::from("mouseTarget"), args.get(3).cloned().unwrap_or(Value::Null));
            self.heap.set_prop(id, Rc::from("contextMenuOwner"), args.get(4).cloned().unwrap_or(Value::Null));
        }
        if is_kind(self, "MouseEvent") {
            // MouseEvent(type, bubbles, cancelable, localX, localY,
            // relatedObject, ctrlKey, altKey, shiftKey, buttonDown, delta,
            // commandKey, controlKey, clickCount): coordinates default to
            // NaN, everything else to null/false/0. stageX/stageY are not
            // constructor arguments — they are derived on read from
            // localX/localY via the target's global matrix.
            let num = |i: usize| -> Value {
                match args.get(i) {
                    Some(v) if !matches!(v, Value::Undefined | Value::Null) => {
                        Value::Number(v.as_number())
                    }
                    _ => Value::Number(f64::NAN),
                }
            };
            let boolean = |i: usize| -> Value {
                Value::Bool(args.get(i).map(|v| v.as_bool()).unwrap_or(false))
            };
            let integer = |i: usize| -> Value {
                Value::Number(f64::from(args.get(i).map(|v| v.as_int32()).unwrap_or(0)))
            };
            self.heap.set_prop(id, Rc::from("localX"), num(3));
            self.heap.set_prop(id, Rc::from("localY"), num(4));
            self.heap.set_prop(
                id,
                Rc::from("relatedObject"),
                args.get(5).cloned().unwrap_or(Value::Null),
            );
            self.heap.set_prop(id, Rc::from("ctrlKey"), boolean(6));
            self.heap.set_prop(id, Rc::from("altKey"), boolean(7));
            self.heap.set_prop(id, Rc::from("shiftKey"), boolean(8));
            self.heap.set_prop(id, Rc::from("buttonDown"), boolean(9));
            self.heap.set_prop(id, Rc::from("delta"), integer(10));
            self.heap.set_prop(id, Rc::from("commandKey"), boolean(11));
            self.heap.set_prop(id, Rc::from("controlKey"), boolean(12));
            self.heap.set_prop(id, Rc::from("clickCount"), integer(13));
            self.heap.set_prop(id, Rc::from("movementX"), Value::Number(0.0));
            self.heap.set_prop(id, Rc::from("movementY"), Value::Number(0.0));
            self.heap.set_prop(id, Rc::from("isRelatedObjectInaccessible"), Value::Bool(false));
        }
        if self
            .class_idx_for_instance(id)
            .map(|ci| &*self.classes[ci].name == "DataEvent")
            .unwrap_or(false)
        {
            let data = args.get(3).cloned().unwrap_or(Value::Null);
            self.heap.set_prop(id, Rc::from("data"), data);
        }
    }

    /// True for EditText-backed display objects: runtime TextFields and the
    /// timeline StaticText class.
    fn object_is_text_like(&self, id: ObjId) -> bool {
        self.object_is_text_field(id)
            || self
                .class_idx_for_instance(id)
                .map(|ci| &*self.classes[ci].name == "StaticText")
                .unwrap_or(false)
    }

    /// MouseEvent.stageX/stageY are derived on read (Ruffle native getters):
    /// NaN local coordinates yield NaN, a display target maps local through
    /// its global matrix, and no display target yields zero
    /// (mouseevent_stagexy / mouseevent_constr).
    fn event_get_property(&self, id: ObjId, name: &str) -> Option<Value> {
        if name != "stageX" && name != "stageY" {
            return None;
        }
        let ci = self.class_idx_for_instance(id)?;
        if !self.class_is_kind(ci, "MouseEvent") {
            return None;
        }
        let local_x = self
            .heap
            .lookup(id, "localX")
            .map(|v| v.as_number())
            .unwrap_or(f64::NAN);
        let local_y = self
            .heap
            .lookup(id, "localY")
            .map(|v| v.as_number())
            .unwrap_or(f64::NAN);
        let want_x = name == "stageX";
        if local_x.is_nan() || local_y.is_nan() {
            return Some(Value::Number(if want_x { local_x } else { local_y }));
        }
        let target = self.heap.lookup(id, "target").and_then(|v| match v {
            Value::Object(t) if self.object_is_display(t) => Some(t),
            _ => None,
        });
        if let Some(t) = target {
            if Some(t) == self.stage_obj {
                return Some(Value::Number(if want_x { local_x } else { local_y }));
            }
            let (gx, gy) = self.display_global_matrix(t).apply(local_x, local_y);
            return Some(Value::Number(if want_x { gx } else { gy }));
        }
        Some(Value::Number(if want_x {
            local_x * 0.0
        } else {
            local_y * 0.0
        }))
    }

    fn event_callback_eq(&self, a: &Value, b: &Value) -> bool {
        if Value::strict_eq(a, b) {
            return true;
        }
        let (Value::Object(a), Value::Object(b)) = (a, b) else {
            return false;
        };
        let (Some(a_obj), Some(b_obj)) = (self.heap.get(*a), self.heap.get(*b)) else {
            return false;
        };
        match (a_obj.bound_source, b_obj.bound_source) {
            (Some(a_source), Some(b_source)) if a_source == b_source => {
                a_obj.bound_this == b_obj.bound_this
            }
            _ => false,
        }
    }

    fn event_register(
        &mut self,
        target: ObjId,
        ty: &str,
        callback: Value,
        capture: bool,
        priority: i32,
    ) {
        // Flash registers the object in the global broadcast list the first
        // time any listener for a broadcast event type is added, regardless
        // of later duplicate adds or removals (Ruffle broadcast_list).
        if Self::is_broadcast_event(ty) {
            let list = self.broadcast_list.entry(ty.to_string()).or_default();
            if !list.contains(&target) {
                list.push(target);
            }
        }
        let exists = self.heap.get(target).map(|o| {
            o.event_listeners
                .iter()
                .find(|(k, _)| &**k == ty)
                .map(|(_, list)| {
                    list.iter().any(|e| {
                        e.capture == capture && self.event_callback_eq(&e.callback, &callback)
                    })
                })
                .unwrap_or(false)
        }).unwrap_or(false);
        if exists {
            return;
        }
        if let Some(o) = self.heap.get_mut(target) {
            if let Some((_, list)) = o.event_listeners.iter_mut().find(|(k, _)| &**k == ty) {
                list.push(EventListenerEntry { callback, capture, priority });
            } else {
                o.event_listeners.push((
                    Rc::from(ty),
                    vec![EventListenerEntry { callback, capture, priority }],
                ));
            }
        }
    }

    fn event_remove_listener_impl(
        &mut self,
        target: ObjId,
        ty: &str,
        callback: &Value,
        capture: bool,
    ) {
        let pos = self.heap.get(target).and_then(|o| {
            o.event_listeners
                .iter()
                .find(|(k, _)| &**k == ty)
                .and_then(|(_, list)| {
                    list.iter().position(|e| {
                        e.capture == capture && self.event_callback_eq(&e.callback, callback)
                    })
                })
        });
        if let (Some(pos), Some(o)) = (pos, self.heap.get_mut(target)) {
            if let Some((_, list)) = o.event_listeners.iter_mut().find(|(k, _)| &**k == ty) {
                list.remove(pos);
            }
        }
    }

    fn event_has_listener_impl(&self, target: ObjId, ty: &str) -> bool {
        self.heap
            .get(target)
            .map(|o| {
                o.event_listeners
                    .iter()
                    .any(|(k, l)| &**k == ty && !l.is_empty())
            })
            .unwrap_or(false)
    }

    fn event_collect(&self, target: ObjId, ty: &str, capture: bool) -> Vec<Value> {
        let mut entries: Vec<EventListenerEntry> = self
            .heap
            .get(target)
            .and_then(|o| {
                o.event_listeners
                    .iter()
                    .find(|(k, _)| &**k == ty)
                    .map(|(_, l)| l.iter().filter(|e| e.capture == capture).cloned().collect())
            })
            .unwrap_or_default();
        // Stable sort by descending priority preserves registration order for ties.
        entries.sort_by(|a, b| b.priority.cmp(&a.priority));
        entries.into_iter().map(|e| e.callback).collect()
    }

    fn event_would_trigger(&self, target: ObjId, ty: &str) -> bool {
        if self.event_has_listener_impl(target, ty) {
            return true;
        }
        let mut cur = self.display_parent_of(target);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(p) = cur else { break };
            if self.event_has_listener_impl(p, ty) {
                return true;
            }
            cur = self.display_parent_of(p);
        }
        false
    }

    fn event_ancestors(&self, target: ObjId) -> Vec<ObjId> {
        let mut out = Vec::new();
        let mut cur = self.display_parent_of(target);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(p) = cur else { break };
            out.push(p);
            cur = self.display_parent_of(p);
        }
        out
    }

    fn event_set_context(&mut self, eid: ObjId, target: ObjId, current: ObjId, phase: i32) {
        self.heap.set_prop(eid, Rc::from("target"), Value::Object(target));
        self.heap.set_prop(eid, Rc::from("currentTarget"), Value::Object(current));
        self.heap.set_prop(eid, Rc::from("eventPhase"), Value::Number(phase as f64));
    }

    #[allow(clippy::too_many_arguments)]
    fn event_invoke_node(
        &mut self,
        abc: &abc::AbcFile,
        eid: ObjId,
        ty: &str,
        node: ObjId,
        real_target: ObjId,
        phase: i32,
        handlers: Vec<Value>,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if handlers.is_empty() {
            return Ok(());
        }
        self.event_set_context(eid, real_target, node, phase);
        for handler in handlers {
            let immediate = self
                .heap
                .get(eid)
                .map(|o| o.event_stopped_immediate)
                .unwrap_or(false);
            if immediate {
                break;
            }
            // Event listeners are invoked with the top-level global object
            // as `this`, not with the event target/currentTarget. Closures
            // must use captured variables (for example `self`) for target
            // state; using `node` here incorrectly exposes target traits as
            // `this` inside frameConstructed listeners.
            // Flash reports an uncaught exception from one event listener
            // (including its stack trace) and keeps dispatching to the
            // remaining listeners.
            if let Err(e) = self.call_value(
                abc,
                handler,
                Value::Object(self.global_scope),
                vec![Value::Object(eid)],
                offset,
            ) {
                if let Some(t) = self.format_uncaught_error(&e) {
                    self.trace_buf.borrow_mut().push(t);
                } else {
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    fn dispatch_event_native(
        &mut self,
        abc: &abc::AbcFile,
        dispatcher: ObjId,
        event: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        let Value::Object(eid) = event else {
            if matches!(event, Value::Null | Value::Undefined) {
                let err = self.new_error_obj(
                    "TypeError",
                    "Error #2007: Parameter event must be non-null.",
                    2007,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
            let err = self.new_error_obj(
                "TypeError",
                "Error #1034: Type Coercion failed: cannot convert value to flash.events.Event.",
                1034,
            );
            return Err(Avm2Error::Threw { value: err, offset });
        };
        // Flash clones an event that is re-dispatched (already carries a
        // target) through the event's own clone() override before
        // dispatching the copy.
        // AS3 `EventDispatcher.dispatchEvent` reads `event.target` first: a
        // non-null target (from an overridden getter too) marks the event as
        // already dispatched and dispatchEventFunction runs on a clone()
        // (event_target_getter).
        let redispatched = matches!(
            self.resolve_property(abc, &Value::Object(eid), "target", offset),
            Ok(Value::Object(_))
        );
        let eid = if redispatched {
            match self.resolve_property(abc, &Value::Object(eid), "clone", offset) {
                Ok(clone_fn) => {
                    match self.call_value(abc, clone_fn, Value::Object(eid), Vec::new(), offset) {
                        Ok(Value::Object(nid)) => nid,
                        Ok(Value::Null) | Ok(Value::Undefined) | Err(_) => {
                            // A clone() that returns null makes the re-dispatch
                                                       // dispatch null, which raises #2007.
                            let err = self.new_error_obj(
                                "TypeError",
                                "Error #2007: Parameter event must be non-null.",
                                2007,
                            );
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                        _ => eid,
                    }
                }
                _ => eid,
            }
        } else {
            eid
        };
        let (ty, bubbles) = match self.heap.get(eid) {
            Some(o) => {
                let ty = o
                    .props
                    .iter()
                    .rev()
                    .find(|(k, _)| &**k == "type")
                    .map(|(_, v)| self.value_to_string(v))
                    .unwrap_or_default();
                let bubbles = o
                    .props
                    .iter()
                    .rev()
                    .find(|(k, _)| &**k == "bubbles")
                    .map(|(_, v)| v.as_bool())
                    .unwrap_or(false);
                (ty, bubbles)
            }
            None => (String::new(), false),
        };
if let Some(o) = self.heap.get_mut(eid) {
            o.event_stopped = false;
            o.event_stopped_immediate = false;
        }
        // EventDispatcher(target) reports its constructor argument as the
        // real event target: dispatches walk the real target's ancestor
        // chain and report it as `target`, while the target phase still
        // pulls listeners from the dispatcher (movieclip_dispatchevent_target).
        let real_target = self
            .heap
            .lookup(dispatcher, "__ed_target")
            .and_then(|v| match v {
                Value::Object(t) => Some(t),
                _ => None,
            })
            .unwrap_or(dispatcher);
        let ancestors = if self.object_is_display(real_target) {
            self.event_ancestors(real_target)
        } else {
            Vec::new()
        };
        // Capture phase: root-most ancestor down to the target's parent.
        // Broadcast events (enterFrame/exitFrame/frameConstructed/render)
        // never run a capture phase (Flash dispatches them target-only).
        let broadcast_like = matches!(
            ty.as_str(),
            "enterFrame" | "exitFrame" | "frameConstructed" | "render"
        );
        // Flash collects a node's listener list when that node's phase
        // begins: handlers added by earlier nodes' handlers are visible to
        // later nodes, but listeners added inside the current node's phase
        // are not delivered in it. The target phase invokes the target's
        // bubbling listeners (movieclip_dispatchevent_selfadd).
        if !broadcast_like {
            for &anc in ancestors.iter().rev() {
                let stopped = self.heap.get(eid).map(|o| o.event_stopped).unwrap_or(false);
                if stopped {
                    break;
                }
                let handlers = self.event_collect(anc, &ty, true);
                self.event_invoke_node(abc, eid, &ty, anc, real_target, 1, handlers, offset)?;
            }
        }
        // Target phase.
        let stopped = self.heap.get(eid).map(|o| o.event_stopped).unwrap_or(false);
        if !stopped {
            let target_handlers = self.event_collect(dispatcher, &ty, false);
            self.event_invoke_node(abc, eid, &ty, real_target, real_target, 2, target_handlers, offset)?;
        }
        // Bubble phase.
        if bubbles {
            for &anc in ancestors.iter() {
                let stopped = self.heap.get(eid).map(|o| o.event_stopped).unwrap_or(false);
                if stopped {
                    break;
                }
                let handlers = self.event_collect(anc, &ty, false);
                self.event_invoke_node(abc, eid, &ty, anc, real_target, 3, handlers, offset)?;
            }
        }
        let cancelled = self.heap.get(eid).map(|o| o.event_cancelled).unwrap_or(false);
        Ok(!cancelled)
    }

    fn event_make_object(
        &mut self,
        abc: &abc::AbcFile,
        class_name: &str,
        ty: &str,
        bubbles: bool,
        cancelable: bool,
    ) -> Result<Option<Value>, Avm2Error> {
        let Some(&ci) = self.class_by_name.get(class_name) else {
            return Ok(None);
        };
        let class_obj = self.classes[ci].class_obj;
        let args = vec![
            Value::String(Rc::from(ty)),
            Value::Bool(bubbles),
            Value::Bool(cancelable),
        ];
        Ok(Some(self.construct_instance(abc, class_obj, args, 0)?))
    }

    /// Dispatch a freshly constructed Event / Event subclass on `target`.
    pub fn dispatch_bare_event_class(
        &mut self,
        abc: &abc::AbcFile,
        target: ObjId,
        class_name: &str,
        ty: &str,
        bubbles: bool,
        cancelable: bool,
        extra: &[(&str, Value)],
    ) -> Result<bool, Avm2Error> {
        if !self.event_would_trigger(target, ty) {
            return Ok(true);
        }
        let Some(Value::Object(eid)) = self.event_make_object(abc, class_name, ty, bubbles, cancelable)?
        else {
            return Ok(true);
        };
        for (k, v) in extra {
            self.heap.set_prop(eid, Rc::from(*k), v.clone());
        }
        self.dispatch_event_native(abc, target, Value::Object(eid), 0)
    }

    /// Dispatch a bare Event using the first loaded ABC (for engine-originated
    /// lifecycle events outside an AVM2 call frame).
    pub fn dispatch_bare_event(
        &mut self,
        target: ObjId,
        class_name: &str,
        ty: &str,
        bubbles: bool,
        cancelable: bool,
        extra: &[(&str, Value)],
    ) -> Result<bool, Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(true);
        };
        self.dispatch_bare_event_class(&abc, target, class_name, ty, bubbles, cancelable, extra)
    }

    fn dispatch_mouse_event_with_bubbles(
        &mut self,
        target: ObjId,
        ty: &str,
        x: f64,
        y: f64,
        button: u8,
        related: Option<ObjId>,
        bubbles: bool,
        delta: f64,
    ) -> Result<(), Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        // Ruffle dispatch: selectable static timeline text owns the click
        // entirely — no event is dispatched at all, not even to the Stage
        // (mouse_pick_text).
        if self.object_is_text_like(target)
            && self
                .heap
                .lookup(target, "selectable")
                .map(|v| v.as_bool())
                .unwrap_or(true)
            && self
                .heap
                .lookup(target, "was_static")
                .map(|v| v.as_bool())
                .unwrap_or(false)
        {
            return Ok(());
        }
        let (local_x, local_y) = if Some(target) == self.stage_obj {
            (x, y)
        } else {
            self.display_global_matrix(target)
                .inverted()
                .map(|inv| inv.apply(x, y))
                .unwrap_or((x, y))
        };
        let related_value = related.map(Value::Object).unwrap_or(Value::Null);
        let extra = [
            ("localX", Value::Number(local_x)),
            ("localY", Value::Number(local_y)),
            ("relatedObject", related_value),
            ("ctrlKey", Value::Bool(false)),
            ("altKey", Value::Bool(false)),
            ("shiftKey", Value::Bool(false)),
            ("button", Value::Number(button as f64)),
            ("buttonDown", Value::Bool(self.mouse_down_target.is_some())),
            ("delta", Value::Number(delta)),
        ];
        self.dispatch_bare_event_class(
            &abc,
            target,
            "MouseEvent",
            ty,
            bubbles,
            false,
            &extra,
        )?;
        Ok(())
    }

    fn dispatch_mouse_event(
        &mut self,
        target: ObjId,
        ty: &str,
        x: f64,
        y: f64,
        button: u8,
        related: Option<ObjId>,
    ) -> Result<(), Avm2Error> {
        self.dispatch_mouse_event_with_bubbles(target, ty, x, y, button, related, true, 0.0)
    }

    /// Update the AVM2 mouse position and dispatch over/out/move events.
    pub fn handle_mouse_move(&mut self, x: f64, y: f64) -> Result<(), Avm2Error> {
        self.mouse_x = x;
        self.mouse_y = y;
        self.update_drag();
        let previous = self.mouse_target;
        let current = self.mouse_target_at(x, y);
        // Stage/root clips are event dispatchers for blank-area button events,
        // but they are not hover targets and never receive rollOver/rollOut.
        let previous_hover = previous.filter(|id| !self.display_is_root_target(*id));
        let current_hover = current.filter(|id| !self.display_is_root_target(*id));
        self.mouse_target = current;
        if self.mouse_down_button == 0 {
            if let Some(target) = self.mouse_down_target.filter(|id| self.object_is_text_field(*id)) {
                self.text_field_mouse_drag(target, x, y);
            }
        }
        if previous_hover != current_hover {
            if let Some(old) = previous_hover {
                self.dispatch_mouse_event_with_bubbles(
                    old, "rollOut", x, y, 0, current_hover, false, 0.0,
                )?;
                self.dispatch_mouse_event(old, "mouseOut", x, y, 0, current_hover)?;
            }
            if let Some(new) = current_hover {
                self.dispatch_mouse_event_with_bubbles(
                    new, "rollOver", x, y, 0, previous_hover, false, 0.0,
                )?;
                self.dispatch_mouse_event(new, "mouseOver", x, y, 0, previous_hover)?;
            }
        }
        if let Some(target) = current {
            self.dispatch_mouse_event(target, "mouseMove", x, y, 0, None)?;
        }
        self.refresh_mouse_ui_cursor();
        Ok(())
    }

    /// Dispatch a mouse wheel event at explicit stage coordinates.
    pub fn handle_mouse_wheel_at(
        &mut self,
        x: f64,
        y: f64,
        delta: f64,
    ) -> Result<(), Avm2Error> {
        self.mouse_x = x;
        self.mouse_y = y;
        self.handle_mouse_wheel(delta)
    }

    /// Dispatch a mouse wheel event at the current pointer position.
    pub fn handle_mouse_wheel(&mut self, delta: f64) -> Result<(), Avm2Error> {
        let x = self.mouse_x;
        let y = self.mouse_y;
        let target = self.mouse_target_at(x, y);
        self.mouse_target = target;
        if let Some(target) = target {
            self.dispatch_mouse_event_with_bubbles(
                target, "mouseWheel", x, y, 0, None, true, delta,
            )?;
            if self.object_is_text_field(target)
                && self
                    .heap
                    .lookup(target, "mouseWheelEnabled")
                    .map(|v| v.as_bool())
                    .unwrap_or(true)
            {
                let current = self
                    .heap
                    .lookup(target, "scrollV")
                    .map(|v| v.as_number())
                    .filter(|v| v.is_finite())
                    .unwrap_or(1.0);
                let lines = self.text_field_line_info(target);
                let max = self.text_field_max_scroll_v(target, &lines).max(1) as i32;
                let next = to_int32(current - delta).clamp(1, max);
                let old = to_int32(current);
                self.heap
                    .set_prop(target, Rc::from("scrollV"), Value::Number(next as f64));
                if old != next {
                    if let Some(abc) = self.abcs.first().cloned() {
                        self.dispatch_bare_event_class(
                            &abc,
                            target,
                            "Event",
                            "scroll",
                            false,
                            false,
                            &[],
                        )?;
                    }
                }
            }
        }
        self.refresh_mouse_ui_cursor();
        Ok(())
    }

    /// Dispatch a mouse button press. `button` uses Flash's values: 0 left,
    /// 1 middle, 2 right.
    pub fn handle_mouse_down(
        &mut self,
        x: f64,
        y: f64,
        button: u8,
    ) -> Result<(), Avm2Error> {
        self.handle_mouse_down_index(x, y, button, None)
    }

    pub fn handle_mouse_down_index(
        &mut self,
        x: f64,
        y: f64,
        button: u8,
        click_index: Option<u32>,
    ) -> Result<(), Avm2Error> {
        self.mouse_x = x;
        self.mouse_y = y;
        let target = self.mouse_target_at(x, y);
        self.mouse_target = target;
        if button == 0 {
            let focus_target = target.filter(|id| !self.display_is_root_target(*id));
            self.set_focus_by_mouse(focus_target)?;
        }
        self.mouse_down_target = target;
        self.mouse_down_button = button;
        self.mouse_down_click_index = click_index;
        if button == 0 {
            if let Some(target) = target.filter(|id| self.object_is_text_field(*id)) {
                self.text_field_mouse_down(target, x, y, click_index);
            } else {
                self.text_selection_anchor = None;
            }
        }
        if let Some(target) = target {
            let ty = match button {
                0 => "mouseDown",
                1 => "middleMouseDown",
                _ => "rightMouseDown",
            };
            self.dispatch_mouse_event(target, ty, x, y, button, None)?;
        }
        self.update_drag();
        self.refresh_mouse_ui_cursor();
        Ok(())
    }

    /// Dispatch a mouse button release and, for a click on the same target,
    /// the subsequent button-specific click event.
    pub fn handle_mouse_up(
        &mut self,
        x: f64,
        y: f64,
        button: u8,
    ) -> Result<(), Avm2Error> {
        self.handle_mouse_up_index(x, y, button, None)
    }

    /// Variant used by automated input, which can specify the click index.
    /// Odd indices denote a double-click, matching Ruffle's input format.
    pub fn handle_mouse_up_index(
        &mut self,
        x: f64,
        y: f64,
        button: u8,
        click_index: Option<u32>,
    ) -> Result<(), Avm2Error> {
        self.mouse_x = x;
        self.mouse_y = y;
        let target = self.mouse_target_at(x, y);
        self.mouse_target = target;
        let click_index = click_index.or(self.mouse_down_click_index);
        let should_click = self.mouse_down_button == button
            && self.mouse_down_target == target
            && target.is_some();
        if button == 0 {
            if let Some(target) = self.mouse_down_target.filter(|id| self.object_is_text_field(*id)) {
                self.text_field_mouse_drag(target, x, y);
            }
            self.text_selection_anchor = None;
        }
        self.mouse_down_target = None;
        self.mouse_down_click_index = None;
        if let Some(target) = target {
            let ty = match button {
                0 => "mouseUp",
                1 => "middleMouseUp",
                _ => "rightMouseUp",
            };
            self.dispatch_mouse_event(target, ty, x, y, button, None)?;
        }
        if should_click {
            if let Some(target) = target {
                let ty = if click_index.map(|index| index % 2 == 1).unwrap_or(false) {
                    "doubleClick"
                } else {
                    match button {
                        0 => "click",
                        1 => "middleClick",
                        _ => "rightClick",
                    }
                };
                self.dispatch_mouse_event(target, ty, x, y, button, None)?;
            }
        }
        if button == 0 {
            self.text_field_dispatch_link_at_point(x, y, 0)?;
        }
        self.update_drag();
        self.refresh_mouse_ui_cursor();
        Ok(())
    }

    fn is_on_stage(&self, id: ObjId) -> bool {
        if Some(id) == self.stage_obj {
            return true;
        }
        let mut cur = Some(id);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { break };
            if Some(c) == self.stage_obj {
                return true;
            }
            match self.display_parent_of(c) {
                Some(p) => cur = Some(p),
                None => {
                    let root_self = self.heap.display_object(c)
                        .map(|d| d.root_self)
                        .unwrap_or(false);
                    return root_self && self.root_on_stage.get(&c).copied().unwrap_or(false);
                }
            }
        }
        false
    }

    /// Find the nearest root clip for `id` (its own `root_self` ancestor or
    /// `id` itself when it is a document root).
    fn root_clip_of(&self, id: ObjId) -> ObjId {
        let mut cur = id;
        for _ in 0..MAX_PROTO_DEPTH {
            if self.heap.display_object(cur)
                .map(|d| d.root_self)
                .unwrap_or(false)
            {
                return cur;
            }
            match self.display_parent_of(cur) {
                Some(p) => cur = p,
                None => return id,
            }
        }
        id
    }

    /// Attach a document root clip to the Stage display hierarchy so that
    /// `stage.removeChild(root)` and `stage.addChild(root)` behave like Flash.
    fn attach_root_to_stage(&mut self, id: ObjId) {
        let Some(stage) = self.stage_obj else { return };
        self.root_on_stage.insert(id, true);
        let already = self.heap.display_object(stage)
            .map(|d| d.children.contains(&id))
            .unwrap_or(false);
        if !already {
            if let Some(d) = self.heap.display_object_mut(stage) {
                d.link_child(id);
            }
        }
        if let Some(o) = self.heap.get_mut(id) {
            if let Some(d) = o.display.as_mut() {
                d.parent = Some(stage);
                d.stage = Some(stage);
            }
        }
    }

    fn dispatch_added_to_stage_rec(&mut self, abc: &abc::AbcFile, child: ObjId) -> Result<(), Avm2Error> {
        self.dispatch_bare_event_class(abc, child, "Event", "addedToStage", false, false, &[])?;
        let kids: Vec<ObjId> = self.heap.display_object(child)
            .map(|d| d.children.clone())
            .unwrap_or_default();
        for k in kids {
            self.dispatch_added_to_stage_rec(abc, k)?;
        }
        Ok(())
    }

    fn dispatch_removed_from_stage_rec(&mut self, abc: &abc::AbcFile, child: ObjId) -> Result<(), Avm2Error> {
        if self.focus_target == Some(child) {
            self.focus_target = None;
        }
        self.dispatch_bare_event_class(abc, child, "Event", "removedFromStage", false, false, &[])?;
        let kids: Vec<ObjId> = self.heap.display_object(child)
            .map(|d| d.children.clone())
            .unwrap_or_default();
        for k in kids {
            self.dispatch_removed_from_stage_rec(abc, k)?;
        }
        Ok(())
    }

    fn dispatch_added_display(
        &mut self,
        abc: &abc::AbcFile,
        parent: ObjId,
        child: ObjId,
        was_on_stage: bool,
    ) -> Result<(), Avm2Error> {
        self.dispatch_bare_event_class(abc, child, "Event", "added", true, false, &[])?;
        if !was_on_stage && self.is_on_stage(parent) {
            self.dispatch_added_to_stage_rec(abc, child)?;
        }
        Ok(())
    }

    fn dispatch_removed_display(&mut self, abc: &abc::AbcFile, child: ObjId) -> Result<(), Avm2Error> {
        self.dispatch_bare_event_class(abc, child, "Event", "removed", true, false, &[])?;
        if self.is_on_stage(child) {
            self.dispatch_removed_from_stage_rec(abc, child)?;
        }
        Ok(())
    }

    fn dispatch_added_to_stage_rec_stored(&mut self, child: ObjId) -> Result<(), Avm2Error> {
        self.dispatch_bare_event(child, "Event", "addedToStage", false, false, &[])?;
        let kids: Vec<ObjId> = self.heap.display_object(child)
            .map(|d| d.children.clone())
            .unwrap_or_default();
        for k in kids {
            self.dispatch_added_to_stage_rec_stored(k)?;
        }
        Ok(())
    }

    fn dispatch_removed_from_stage_rec_stored(&mut self, child: ObjId) -> Result<(), Avm2Error> {
        if self.focus_target == Some(child) {
            self.focus_target = None;
        }
        self.dispatch_bare_event(child, "Event", "removedFromStage", false, false, &[])?;
        let kids: Vec<ObjId> = self.heap.display_object(child)
            .map(|d| d.children.clone())
            .unwrap_or_default();
        for k in kids {
            self.dispatch_removed_from_stage_rec_stored(k)?;
        }
        Ok(())
    }

    fn dispatch_added_display_stored(
        &mut self,
        parent: ObjId,
        child: ObjId,
        was_on_stage: bool,
    ) -> Result<(), Avm2Error> {
        let fire_added_to_stage = !was_on_stage && self.is_on_stage(parent);
        if self.defer_added_events {
            // Timeline placements run in the frame tick's Enter phase, but
            // their events fire after the enterFrame broadcast (Ruffle
            // constructs placed children -- and fires their events -- in the
            // Construct phase).
            self.deferred_added.push((child, fire_added_to_stage));
            return Ok(());
        }
        self.dispatch_bare_event(child, "Event", "added", true, false, &[])?;
        if fire_added_to_stage {
            // Timeline placements notify the placed child only: its subtree
            // was placed (and notified) during its construction, before the
            // child's own placement completes (unlike addChild, which moves
            // an existing subtree and must notify the whole subtree).
            self.dispatch_bare_event(child, "Event", "addedToStage", false, false, &[])?;
        }
        Ok(())
    }

    /// Dispatch queued timeline-placement `added`/`addedToStage` events (see
    /// `defer_added_events`), in placement order.
    pub fn flush_deferred_added_events(&mut self) -> Result<(), Avm2Error> {
        let queued = std::mem::take(&mut self.deferred_added);
        for (child, fire_added_to_stage) in queued {
            self.dispatch_bare_event(child, "Event", "added", true, false, &[])?;
            if fire_added_to_stage {
                self.dispatch_bare_event(child, "Event", "addedToStage", false, false, &[])?;
            }
        }
        Ok(())
    }

    fn dispatch_removed_display_stored(&mut self, child: ObjId) -> Result<(), Avm2Error> {
        self.dispatch_bare_event(child, "Event", "removed", true, false, &[])?;
        if self.is_on_stage(child) {
            self.dispatch_removed_from_stage_rec_stored(child)?;
        }
        Ok(())
    }

    /// Event types Flash broadcasts through its global broadcast list.
    fn is_broadcast_event(ty: &str) -> bool {
        matches!(ty, "enterFrame" | "exitFrame" | "frameConstructed" | "render")
    }

    /// Broadcast `ty` to every object that has ever registered a listener
    /// for it, in registration order. Unlike a display-tree walk this also
    /// reaches off-stage objects (Flash delivers enterFrame/exitFrame/
    /// frameConstructed to any object with a listener).
    fn broadcast_event_list(&mut self, ty: &str) -> Result<(), Avm2Error> {
        if self.fscommand_quit == 3 || (self.fscommand_quit >= 2 && ty != "exitFrame") {
            return Ok(());
        }
        if ty == "exitFrame" {
            if self.fscommand_quit == 1 {
                self.fscommand_quit = 2;
            } else if self.fscommand_quit == 2 {
                self.fscommand_quit = 3;
            }
        }
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        let ids: Vec<ObjId> = match self.broadcast_list.get(ty) {
            Some(v) => v.clone(),
            None => return Ok(()),
        };
        for id in ids {
            if !self.event_has_listener_impl(id, ty) {
                continue;
            }
            self.dispatch_bare_event_class(&abc, id, "Event", ty, false, false, &[])?;
        }
        Ok(())
    }

    pub fn fscommand_quit_complete(&self) -> bool {
        self.fscommand_quit == 3
    }

    fn broadcast_event_rec(&mut self, obj: ObjId, ty: &str) -> Result<(), Avm2Error> {
        self.dispatch_bare_event(obj, "Event", ty, false, false, &[])?;
        let kids: Vec<ObjId> = self.heap.display_object(obj)
            .map(|d| d.children.clone())
            .unwrap_or_default();
        for k in kids {
            self.broadcast_event_rec(k, ty)?;
        }
        Ok(())
    }

    fn event_format_to_string(
        &mut self,
        abc: &abc::AbcFile,
        eid: ObjId,
        class_name: &str,
        names: &[&str],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let mut fmt = format!("[{class_name}");
        for &key in names {
            let val = self.resolve_property(abc, &Value::Object(eid), key, offset)?;
            fmt.push(' ');
            fmt.push_str(key);
            fmt.push('=');
            match &val {
                Value::String(s) => {
                    fmt.push('"');
                    fmt.push_str(s);
                    fmt.push('"');
                }
                other => fmt.push_str(&self.value_to_string(other)),
            }
        }
        fmt.push(']');
        Ok(Value::String(Rc::from(fmt)))
    }

    fn class_is_error(&self, ci: usize) -> bool {
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if &*self.classes[c].name == "Error" {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn class_is_array(&self, ci: usize) -> bool {
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if &*self.classes[c].name == "Array" {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn class_is_dictionary(&self, ci: usize) -> bool {
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if &*self.classes[c].name == "Dictionary" {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn class_is_kind(&self, ci: usize, kind: &str) -> bool {
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if &*self.classes[c].name == kind {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn bitmap_asset_for_class(&self, ci: usize) -> Option<crate::bitmap::BitmapData> {
        let cid = self.lookup_class_timeline_id(&self.classes[ci].name)?;
        self.bitmap_asset_for_id(cid)
    }

}
