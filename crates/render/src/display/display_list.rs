impl DisplayList {
    pub fn new(
        dictionary: HashMap<u16, Rc<Character>>,
        jpeg_tables: Vec<u8>,
        frame: SRect,
        bg: u32,
        view_w: usize,
        view_h: usize,
    ) -> Self {
        let mut objects = vec![SObject::empty()];
        objects[0].alive = true;
        objects[0].visible = true;
        let mut d = Self {
            dictionary,
            jpeg_tables,
            bitmaps: HashMap::new(),
            objects,
            free_objects: Vec::new(),
            child_index: HashMap::new(),
            threads: Vec::new(),
            free_threads: Vec::new(),
            first_thread: None,
            root: 0,
            camera: STransform::identity(),
            antialias: true,
            view_w,
            view_h,
            bg,
            frame,
            scale_mode: SCALE_SHOW_ALL,
            pending_actions: Vec::new(),
            next_thread_id: 1,
            instance_counter: 0,
            max_recursion: 0,
            next_uid: 1,
            play_count: 0,
            dirty_rects: Vec::new(),
            force_full: true,
            needs_prepass: true,
            focus_edit: None,
            cursor_on: false,
            sound_events: Vec::new(),
            stream: StreamState::default(),
            filter_bypass: None,
        };
        d.compute_camera();
        d
    }

    // ------------------------------------------------------------------
    // Camera
    // ------------------------------------------------------------------
    pub fn compute_camera(&mut self) {
        let hr: i64 = if self.antialias { 4 } else { 1 };
        let vw = self.view_w as i64 * hr;
        let vh = self.view_h as i64 * hr;
        let fw = (self.frame.xmax - self.frame.xmin).max(1) as i64;
        let fh = (self.frame.ymax - self.frame.ymin).max(1) as i64;
        let sx = ((vw << 16) / fw) as i32;
        let sy = ((vh << 16) / fh) as i32;
        let (ax, ay) = match self.scale_mode {
            SCALE_NO_BORDER => (sx.max(sy), sx.max(sy)),
            SCALE_EXACT_FIT => (sx, sy),
            SCALE_NO_SCALE => {
                let s = fdiv(hr as i32, 20);
                (s, s)
            }
            _ => (sx.min(sy), sx.min(sy)),
        };
        let fcx = self.frame.xmin + (self.frame.xmax - self.frame.xmin) / 2;
        let fcy = self.frame.ymin + (self.frame.ymax - self.frame.ymin) / 2;
        let vcx = (self.view_w as i32 * hr as i32) / 2;
        let vcy = (self.view_h as i32 * hr as i32) / 2;
        let mut m = Matrix::identity();
        m.a = ax;
        m.d = ay;
        m.b = 0;
        m.c = 0;
        m.tx = vcx.wrapping_sub(fmul(fcx, ax));
        m.ty = vcy.wrapping_sub(fmul(fcy, ay));
        let changed = m != self.camera.mat;
        if changed {
            self.camera.mat = m;
            self.invalidate_all_caches();
            self.force_full = true;
        }
    }

    pub fn set_quality(&mut self, antialias: bool) {
        if self.antialias != antialias {
            self.antialias = antialias;
            self.invalidate_all_caches();
            self.force_full = true;
            self.compute_camera();
        }
    }

    pub fn set_scale_mode(&mut self, mode: u8) {
        if self.scale_mode != mode {
            self.scale_mode = mode;
            self.compute_camera();
        }
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if self.view_w != w || self.view_h != h {
            self.view_w = w.max(1);
            self.view_h = h.max(1);
            self.invalidate_all_caches();
            self.force_full = true;
            self.compute_camera();
        }
    }

    pub fn invalidate_all_caches(&mut self) {
        for o in self.objects.iter_mut() {
            o.cache = None;
            o.needs_redraw = true;
            o.dev_bounds = SRect::empty();
        }
        self.needs_prepass = true;
    }

    // ------------------------------------------------------------------
    // Dirty rectangles
    // ------------------------------------------------------------------
    pub fn hr(&self) -> i32 {
        if self.antialias { 4 } else { 1 }
    }

    pub fn view_device_rect(&self) -> SRect {
        let hr = self.hr();
        SRect::new(0, 0, self.view_w as i32 * hr, self.view_h as i32 * hr)
    }

    pub fn intersect_rect(a: &SRect, b: &SRect) -> SRect {
        if a.is_empty() || b.is_empty() {
            return SRect::empty();
        }
        let xmin = a.xmin.max(b.xmin);
        let ymin = a.ymin.max(b.ymin);
        let xmax = a.xmax.min(b.xmax);
        let ymax = a.ymax.min(b.ymax);
        if xmin >= xmax || ymin >= ymax {
            SRect::empty()
        } else {
            SRect::new(xmin, ymin, xmax, ymax)
        }
    }

    pub fn rect_intersects(a: &SRect, b: &SRect) -> bool {
        !a.is_empty() && !b.is_empty() && a.xmin < b.xmax && b.xmin < a.xmax && a.ymin < b.ymax && b.ymin < a.ymax
    }

    /// Queue a device-space rectangle for repainting (pads and clips it).
    pub fn mark_rect(&mut self, r: SRect) {
        if r.is_empty() {
            return;
        }
        let pad = if self.antialias { 8 } else { 2 };
        let view = self.view_device_rect();
        let mut p = SRect::new(r.xmin - pad, r.ymin - pad, r.xmax + pad, r.ymax + pad);
        p = Self::intersect_rect(&p, &view);
        if p.is_empty() || self.force_full {
            return;
        }
        // Merge with any overlapping/touching rects.
        let mut i = 0;
        while i < self.dirty_rects.len() {
            let d = self.dirty_rects[i];
            if d.xmin <= p.xmax && p.xmin <= d.xmax && d.ymin <= p.ymax && p.ymin <= d.ymax {
                p = SRect::new(
                    d.xmin.min(p.xmin),
                    d.ymin.min(p.ymin),
                    d.xmax.max(p.xmax),
                    d.ymax.max(p.ymax),
                );
                self.dirty_rects.swap_remove(i);
                i = 0;
            } else {
                i += 1;
            }
        }
        self.dirty_rects.push(p);
        // Cap the list: merge the pair whose union costs the least extra area.
        while self.dirty_rects.len() > 16 {
            let mut best = (0usize, 1usize, i64::MAX);
            for a in 0..self.dirty_rects.len() {
                for b in (a + 1)..self.dirty_rects.len() {
                    let ra = self.dirty_rects[a];
                    let rb = self.dirty_rects[b];
                    let u = SRect::new(
                        ra.xmin.min(rb.xmin),
                        ra.ymin.min(rb.ymin),
                        ra.xmax.max(rb.xmax),
                        ra.ymax.max(rb.ymax),
                    );
                    let area = |r: &SRect| (r.xmax - r.xmin) as i64 * (r.ymax - r.ymin) as i64;
                    let cost = area(&u) - area(&ra) - area(&rb);
                    if cost < best.2 {
                        best = (a, b, cost);
                    }
                }
            }
            let (a, b, _) = best;
            let ra = self.dirty_rects[a];
            let rb = self.dirty_rects[b];
            let u = SRect::new(
                ra.xmin.min(rb.xmin),
                ra.ymin.min(rb.ymin),
                ra.xmax.max(rb.xmax),
                ra.ymax.max(rb.ymax),
            );
            self.dirty_rects.swap_remove(b);
            self.dirty_rects[a] = u;
        }
    }

    pub fn mark_obj_bounds(&mut self, idx: usize) {
        if idx >= self.objects.len() || !self.objects[idx].alive {
            return;
        }
        let b = self.objects[idx].dev_bounds;
        if !b.is_empty() {
            self.mark_rect(b);
        }
    }

    /// Mark one object as needing a cache rebuild/repaint.
    pub fn invalidate_object(&mut self, idx: usize) {
        if idx >= self.objects.len() || !self.objects[idx].alive {
            return;
        }
        self.mark_obj_bounds(idx);
        self.objects[idx].cache = None;
        self.objects[idx].needs_redraw = true;
        self.needs_prepass = true;
    }

    /// Mark a whole subtree dirty and drop its caches (state preserved).
    pub fn invalidate_subtree(&mut self, idx: usize) {
        let mut stack = vec![idx];
        while let Some(i) = stack.pop() {
            if i >= self.objects.len() || !self.objects[i].alive {
                continue;
            }
            self.mark_obj_bounds(i);
            self.objects[i].cache = None;
            self.objects[i].needs_redraw = true;
            let mut c = self.objects[i].bottom_child;
            while let Some(ci) = c {
                stack.push(ci);
                c = self.objects[ci].above;
            }
        }
        self.needs_prepass = true;
    }

    // ------------------------------------------------------------------
    // Object arena helpers
    // ------------------------------------------------------------------
    fn alloc_object(&mut self) -> usize {
        let uid = self.next_uid;
        self.next_uid = self.next_uid.wrapping_add(1);
        if let Some(i) = self.free_objects.pop() {
            self.objects[i] = SObject::empty();
            self.objects[i].alive = true;
            self.objects[i].uid = uid;
            i
        } else {
            let mut o = SObject::empty();
            o.alive = true;
            o.uid = uid;
            self.objects.push(o);
            self.objects.len() - 1
        }
    }

    fn free_object(&mut self, idx: usize) {
        self.mark_obj_bounds(idx);
        if self.focus_edit == Some(idx) {
            self.focus_edit = None;
            self.cursor_on = false;
        }
        if let Some(tid) = self.objects[idx].thread.take() {
            self.remove_thread(tid);
        }
        self.children_remove_node(idx);
        self.objects[idx].cache = None;
        self.objects[idx].edit = None;
        self.objects[idx].bottom_child = None;
        self.objects[idx].above = None;
        self.objects[idx].parent = None;
        self.objects[idx].character = None;
        self.objects[idx].dev_bounds = SRect::empty();
        self.objects[idx].alive = false;
        self.free_objects.push(idx);
    }

    /// Remove any child-index bookkeeping for an object that is being freed.
    fn children_remove_node(&mut self, idx: usize) {
        self.child_index.remove(&idx);
    }

    /// Look up a direct child by depth in O(log n).
    pub fn child_at(&self, parent: usize, depth: u16) -> Option<usize> {
        self.child_index.get(&parent).and_then(|m| m.get(&depth).copied())
    }

    /// Live direct children of `parent`, ordered by ascending depth.
    pub fn child_indices(&self, parent: usize) -> Vec<usize> {
        let mut out: Vec<usize> = self
            .child_index
            .get(&parent)
            .map(|m| {
                m.values()
                    .copied()
                    .filter(|&i| self.objects.get(i).map(|o| o.alive).unwrap_or(false))
                    .collect()
            })
            .unwrap_or_default();
        // Render-list order (bottom to top): `collect_timeline_specs`
        // walks children in this order, and construction must follow
        // depth order (displayobject_parent).
        out.sort_by_key(|&i| self.objects.get(i).map(|o| o.depth).unwrap_or(0));
        out
    }

    fn free_subtree_caches(&mut self, idx: usize) {
        self.invalidate_subtree(idx);
    }

    fn free_children(&mut self, obj: usize) {
        let kids: Vec<usize> = self
            .child_index
            .remove(&obj)
            .map(|m| m.into_values().collect())
            .unwrap_or_default();
        self.objects[obj].bottom_child = None;
        for ci in kids {
            self.free_children(ci);
            self.free_object(ci);
        }
        self.needs_prepass = true;
    }

    pub fn remove_all_children(&mut self, obj: usize) {
        self.free_children(obj);
        self.dirty_rects.clear();
        self.force_full = true;
        self.focus_edit = None;
        self.cursor_on = false;
    }

    // ------------------------------------------------------------------
    // Object list operations
    // ------------------------------------------------------------------
    fn start_sprite_thread(&mut self, idx: usize, character: &Option<Rc<Character>>) {
        if let Some(ch) = character.clone() {
            if let Character::Sprite(spr) = &*ch {
                let depth = self.objects[idx].depth;
                let tid = self.new_thread(Rc::new(spr.tags.clone()), depth, spr.frame_count, 0);
                self.objects[idx].thread = Some(tid);
                self.threads[tid].as_mut().unwrap().root_object = Some(idx);
                self.draw_frame(tid, 0, false);
            }
        }
    }

    pub fn place_object(&mut self, parent: usize, info: &PlaceInfo) -> usize {
        // Unnamed placements get an auto-generated `instanceN` name
        // (Ruffle `set_default_instance_name`), used for paths
        // such as `_level0.instance1`.
        let name = match &info.name {
            Some(n) => Some(n.clone()),
            None => {
                let n = format!("instance{}", self.instance_counter);
                self.instance_counter = self.instance_counter.wrapping_add(1);
                Some(n)
            }
        };
        if let Some(idx) = self.child_at(parent, info.depth) {
            // A `Place` action at an occupied depth is ignored (Ruffle
            // `instantiate_child` refuses it); re-placement at an occupied
            // depth only happens through the `Move` action (`move_object`),
            // which keeps the object's identity (place_object_same_depth_frame,
            // place_object_replace_2).
            return idx;
        }
        let idx = self.alloc_object();
        {
            let obj = &mut self.objects[idx];
            obj.parent = Some(parent);
            obj.character = info.character.clone();
            obj.xform = info.fx;
            obj.depth = info.depth;
            obj.ratio = info.ratio;
            obj.puppet = false;
            obj.clip_depth = info.clip_depth;
            obj.name = name.clone();
            obj.visible = true;
            obj.state = 0;
            obj.dev_bounds = SRect::empty();
            obj.blend_mode = info.blend_mode.unwrap_or(0);
            obj.filters = info.filters.clone().unwrap_or_default();
            obj.edit = match &obj.character {
                Some(c) => match &**c {
                    Character::EditText(def) => Some(EditState::new(def)),
                    _ => None,
                },
                None => None,
            };
        }
        let (prev, next) = {
            let map = self.child_index.entry(parent).or_default();
            let prev = map.range(..info.depth).next_back().map(|(_, &i)| i);
            let next = map.range(info.depth..).next().map(|(_, &i)| i);
            map.insert(info.depth, idx);
            (prev, next)
        };
        self.objects[idx].above = next;
        if let Some(li) = prev {
            self.objects[li].above = Some(idx);
        } else {
            self.objects[parent].bottom_child = Some(idx);
        }
        self.needs_prepass = true;
        self.start_sprite_thread(idx, &info.character);
        idx
    }

    pub fn move_object(&mut self, parent: usize, info: &PlaceInfo) -> Option<usize> {
        let oi = self.child_at(parent, info.depth)?;
        if !self.objects[oi].alive || self.objects[oi].puppet {
            return None;
        }
        self.free_subtree_caches(oi);
        self.objects[oi].cache = None;
        if info.flags & PLACE_CHARACTER != 0 {
            self.objects[oi].character = info.character.clone();
        }
        if info.flags & PLACE_MATRIX != 0 {
            self.objects[oi].xform.mat = info.fx.mat;
        }
        if info.flags & PLACE_CXFORM != 0 {
            self.objects[oi].xform.cxform = info.fx.cxform;
        }
        if info.flags & PLACE_RATIO != 0 {
            self.objects[oi].ratio = info.ratio;
        }
        if info.flags & PLACE_CLIP_DEPTH != 0 {
            self.objects[oi].clip_depth = info.clip_depth;
        }
        if let Some(mode) = info.blend_mode {
            self.objects[oi].blend_mode = mode;
        }
        if let Some(filters) = &info.filters {
            self.objects[oi].filters = filters.clone();
        }
        if info.flags & PLACE_CHARACTER != 0 {
            self.objects[oi].edit = match &self.objects[oi].character {
                Some(c) => match &**c {
                    Character::EditText(def) => Some(EditState::new(def)),
                    _ => None,
                },
                None => None,
            };
        }
        self.needs_prepass = true;
        Some(oi)
    }

    pub fn remove_object(&mut self, parent: usize, depth: u16) {
        let Some(oi) = self.child_at(parent, depth) else { return };
        let above = self.objects[oi].above;
        let prev = if let Some(m) = self.child_index.get_mut(&parent) {
            let p = m.range(..depth).next_back().map(|(_, &i)| i);
            m.remove(&depth);
            p
        } else {
            None
        };
        if let Some(li) = prev {
            self.objects[li].above = above;
        } else {
            self.objects[parent].bottom_child = above;
        }
        self.free_children(oi);
        self.free_object(oi);
    }

    // ------------------------------------------------------------------
    // Threads / timeline
    // ------------------------------------------------------------------
    pub fn new_thread(&mut self, tags: Rc<Vec<Tag>>, layer_depth: u16, num_frames: u16, id: i32) -> usize {
        let tid = if let Some(i) = self.free_threads.pop() {
            self.threads[i].replace(ScriptThread {
                alive: true,
                tags,
                root_object: None,
                pos: 0,
                cur_frame: -1,
                at_end: false,
                seeking: false,
                current_label: None,
                layer_depth,
                num_frames,
                playing: true,
                loop_: true,
                id,
                next: None,
            });
            i
        } else {
            self.threads.push(Some(ScriptThread {
                alive: true,
                tags,
                root_object: None,
                pos: 0,
                cur_frame: -1,
                at_end: false,
                seeking: false,
                current_label: None,
                layer_depth,
                num_frames,
                playing: true,
                loop_: true,
                id,
                next: None,
            }));
            self.threads.len() - 1
        };
        let old_first = self.first_thread;
        if let Some(t) = self.threads[tid].as_mut() {
            t.next = old_first;
        }
        self.first_thread = Some(tid);
        if id == 0 {
            self.next_thread_id = self.next_thread_id.wrapping_add(1);
            let _ = self.next_thread_id;
        }
        tid
    }

    /// Create the root (player) thread.
    pub fn create_root_thread(&mut self, tags: Rc<Vec<Tag>>, num_frames: u16) -> usize {
        self.new_thread(tags, 0, num_frames, 1)
    }

    pub fn remove_thread(&mut self, tid: usize) {
        let mut link = self.first_thread;
        let mut last: Option<usize> = None;
        while let Some(ti) = link {
            let next = self.threads[ti].as_ref().and_then(|t| t.next);
            if ti == tid {
                if let Some(li) = last {
                    if let Some(t) = self.threads[li].as_mut() {
                        t.next = next;
                    }
                } else {
                    self.first_thread = next;
                }
                if let Some(t) = self.threads[tid].as_mut() {
                    t.alive = false;
                    t.root_object = None;
                }
                self.free_threads.push(tid);
                return;
            }
            last = link;
            link = next;
        }
    }

    pub fn thread_alive(&self, tid: usize) -> bool {
        self.threads.get(tid).and_then(|t| t.as_ref()).map(|t| t.alive).unwrap_or(false)
    }

    pub fn draw_frame(&mut self, tid: usize, fnum: i32, seek: bool) -> i32 {
        if !self.thread_alive(tid) {
            return 2;
        }
        let mut res;
        let root = self.threads[tid].as_ref().unwrap().root_object;
        if root.is_none() {
            let mut info = PlaceInfo::default();
            info.depth = self.threads[tid].as_ref().unwrap().layer_depth;
            // The root clip keeps an empty name (Ruffle
            // `set_default_root_name` for AVM1) and does not
            // consume an `instanceN` counter slot.
            info.name = Some(String::new());
            let root = self.root;
            let idx = self.place_object(root, &info);
            if let Some(t) = self.threads[tid].as_mut() {
                t.root_object = Some(idx);
            }
        }
        let root = self.threads[tid].as_ref().unwrap().root_object.unwrap();
        if self.objects[root].owner_thread.is_none() {
            self.objects[root].owner_thread = Some(tid);
        }
        if seek {
            let cur = self.threads[tid].as_ref().unwrap().cur_frame;
            if cur > fnum {
                if let Some(t) = self.threads[tid].as_mut() {
                    t.pos = 0;
                    t.cur_frame = -1;
                    t.current_label = None;
                    t.at_end = false;
                }
                self.free_children(root);
                if let Some(t) = self.threads[tid].as_mut() {
                    t.seeking = true;
                }
                res = self.do_tags(tid, fnum - 1);
                if let Some(t) = self.threads[tid].as_mut() {
                    t.seeking = false;
                }
                res = self.do_tags(tid, fnum);
            } else {
                if let Some(t) = self.threads[tid].as_mut() {
                    t.seeking = true;
                }
                res = self.do_tags(tid, fnum - 1);
                if let Some(t) = self.threads[tid].as_mut() {
                    t.seeking = false;
                }
                res = self.do_tags(tid, fnum);
            }
        } else {
            res = self.do_tags(tid, fnum);
        }
        let _ = &mut res;
        res
    }

    fn do_tags(&mut self, tid: usize, fnum: i32) -> i32 {
        let mut res = 0;
        loop {
            let cur = match self.threads[tid].as_ref() {
                Some(t) if t.alive => t.cur_frame,
                _ => break,
            };
            if !(cur < fnum && res == 0) {
                break;
            }
            res = self.do_tag(tid);
        }
        res
    }

    fn do_tag(&mut self, tid: usize) -> i32 {
        let (at_end, pos) = match self.threads[tid].as_ref() {
            Some(t) => (t.at_end, t.pos),
            None => return 2,
        };
        if at_end {
            return 2;
        }
        let tag = match self.threads[tid].as_ref().and_then(|t| t.tags.get(pos)).cloned() {
            Some(t) => t,
            None => {
                if let Some(t) = self.threads[tid].as_mut() {
                    t.at_end = true;
                }
                return 2;
            }
        };
        match tag {
            Tag::End => {
                if let Some(t) = self.threads[tid].as_mut() {
                    t.at_end = true;
                }
            }
            Tag::ShowFrame => {
                if let Some(t) = self.threads[tid].as_mut() {
                    t.cur_frame += 1;
                }
            }
            Tag::Place(pt) => {
                self.place_tag(tid, &pt);
            }
            Tag::RemoveObject { depth } => {
                let root = self.threads[tid].as_ref().and_then(|t| t.root_object);
                if let Some(r) = root {
                    self.remove_object(r, depth);
                }
            }
            Tag::DoAction(code) => {
                let seeking = self.threads[tid].as_ref().map(|t| t.seeking).unwrap_or(false);
                if !seeking {
                    self.pending_actions.push((tid, code));
                }
            }
            Tag::FrameLabel(label) => {
                if let Some(t) = self.threads[tid].as_mut() {
                    t.current_label = Some(label);
                }
            }
            Tag::StartSound { id, info } => {
                let seeking = self.threads[tid].as_ref().map(|t| t.seeking).unwrap_or(false);
                if !seeking {
                    self.sound_events.push(SoundEvent::Play { id, info });
                }
            }
            Tag::InitAction { code, .. } => {
                // Ruffle executes InitAction immediately when the
                // tag is reached (`do_init_action`), while
                // DoActions are only queued. Queue InitAction at
                // the front so class definitions land before the
                // frame's DoActions run (e.g. MTASC `Test.main`
                // calls).
                let seeking = self.threads[tid].as_ref().map(|t| t.seeking).unwrap_or(false);
                if !seeking {
                    self.pending_actions.insert(0, (tid, code));
                }
            }
            Tag::StopSound { .. } => {}
            Tag::ScriptLimits { max_recursion, .. } => {
                self.max_recursion = max_recursion as u32;
            }
            Tag::FileAttributes { .. }
            | Tag::Metadata(_)
            | Tag::DoAbc { .. }
            | Tag::SymbolClass(_)
            | Tag::ExportAssets(_)
            | Tag::ScalingGrid { .. }
            | Tag::SceneAndFrameLabelData { .. }
            | Tag::BinaryData { .. }
            | Tag::FontName { .. }
            | Tag::Font4 { .. }
            | Tag::VideoStream { .. }
            | Tag::VideoFrame { .. } => {}
            Tag::SoundStreamHead(h) => {
                // A new head restarts the stream accumulation (also covers
                // movie loops and seeks that replay frame 0).
                self.stream.clear_data();
                self.stream.format = h.format;
                self.stream.sample_count = h.sample_count;
                self.stream.delay = h.delay;
                self.stream.head_seen = true;
            }
            Tag::SoundStreamBlock(data) => {
                let cur = self.threads[tid].as_ref().map(|t| t.cur_frame).unwrap_or(-1);
                self.collect_stream_block(cur, &data);
            }
        }
        if let Some(t) = self.threads[tid].as_mut() {
            t.pos += 1;
        }
        0
    }

    /// Accumulate one SoundStreamBlock payload into the streaming-audio buffer.
    ///
    /// MP3 stream blocks carry a 4-byte header (u16 sample count + i16 seek
    /// offset, SWF19 p.184) followed by raw MP3 frame data; the header is
    /// stripped so `stream.buf` is a plain, continuously playable MP3 stream.
    /// Zero-sample blocks (gap fillers) contribute nothing.
    fn collect_stream_block(&mut self, cur_frame: i32, data: &[u8]) {
        if !self.stream.head_seen || !self.stream.is_mp3() {
            return;
        }
        // Wrapped around to an earlier frame (movie loop) without the head tag
        // being re-processed: start a fresh accumulation pass.
        if self.stream.last_frame >= 0 && cur_frame < self.stream.last_frame {
            self.stream.clear_data();
        }
        if data.len() < 4 {
            return;
        }
        let block_samples = u16::from_le_bytes([data[0], data[1]]) as u64;
        self.stream.last_frame = cur_frame;
        let payload = &data[4..];
        if payload.is_empty() {
            return;
        }
        if self.stream.start_frame < 0 {
            self.stream.start_frame = cur_frame;
        }
        self.stream.buf.extend_from_slice(payload);
        self.stream.samples += block_samples;
        self.stream.blocks += 1;
    }

    fn place_tag(&mut self, tid: usize, tag: &PlaceTag) {
        let root = match self.threads[tid].as_ref().and_then(|t| t.root_object) {
            Some(r) => r,
            None => return,
        };
        let character: Option<Rc<Character>> = if tag.flags & PLACE_CHARACTER != 0 {
            tag.character_id.and_then(|id| self.dictionary.get(&id).cloned())
        } else {
            None
        };
        let mut fx = STransform::identity();
        if let Some(m) = tag.matrix {
            fx.mat = m;
        }
        if let Some(cx) = tag.cxform {
            fx.cxform = cx;
        }
        let info = PlaceInfo {
            flags: tag.flags,
            depth: tag.depth,
            character,
            fx,
            ratio: tag.ratio.unwrap_or(0),
            name: tag.name.clone(),
            clip_depth: tag.clip_depth.unwrap_or(0),
            blend_mode: tag.blend_mode.map(|b| if b == 1 { 0 } else { b }),
            filters: tag.filters.clone(),
        };
        if tag.flags & PLACE_MOVE != 0 {
            if let Some(oi) = self.move_object(root, &info) {
                self.objects[oi].owner_thread = Some(tid);
                if let Some(v) = tag.visible {
                    self.objects[oi].visible = v;
                }
            }
        } else {
            let oi = self.place_object(root, &info);
            self.objects[oi].owner_thread = Some(tid);
            if let Some(v) = tag.visible {
                self.objects[oi].visible = v;
            }
        }
    }

    pub fn do_frame(&mut self, tid: usize) {
        if !self.thread_alive(tid) {
            return;
        }
        let playing = self.threads[tid].as_ref().unwrap().playing;
        if !playing {
            return;
        }
        let frame_num = self.threads[tid].as_ref().unwrap().cur_frame + 1;
        let res = self.draw_frame(tid, frame_num, false);
        if res == 2 {
            let (lp, cur) = {
                let t = self.threads[tid].as_ref().unwrap();
                (t.loop_, t.cur_frame)
            };
            if lp && cur != 0 {
                self.draw_frame(tid, 0, true);
            } else if let Some(t) = self.threads[tid].as_mut() {
                t.playing = false;
            }
        }
    }

    /// Advance every live thread by one frame (the C# DPlay loop).
    pub fn advance_all(&mut self) {
        self.play_count += 1;
        let mut list: Vec<usize> = Vec::new();
        let mut link = self.first_thread;
        while let Some(ti) = link {
            list.push(ti);
            link = self.threads[ti].as_ref().and_then(|t| t.next);
        }
        for tid in list {
            if self.thread_alive(tid) {
                self.do_frame(tid);
            }
        }
    }

    // ------------------------------------------------------------------
    // Edge building
    // ------------------------------------------------------------------
    pub fn build_edges(&mut self, idx: usize, x: &STransform) {
        if !self.objects[idx].alive || self.objects[idx].cache.is_some() {
            return;
        }
        let character = self.objects[idx].character.clone();
        let ratio = self.objects[idx].ratio;
        let clip_depth = self.objects[idx].clip_depth;
        let state = self.objects[idx].state;
        let antialias = self.antialias;
        let mut cache = ObjectCache::new();
        if let Some(ch) = character {
            match &*ch {
                Character::Button(def) => {
                    let mut ctx = BuildCtx {
                        dictionary: &self.dictionary,
                        bitmaps: &mut self.bitmaps,
                        jpeg_tables: &self.jpeg_tables,
                        antialias,
                    };
                    build_button(&mut ctx, &mut cache, def, x, clip_depth, state);
                }
                Character::EditText(def) => {
                    let focused = self.focus_edit == Some(idx);
                    let cursor_on = self.cursor_on;
                    let mut st = match self.objects[idx].edit.take() {
                        Some(s) => s,
                        None => EditState::new(def),
                    };
                    {
                        let mut ctx = BuildCtx {
                            dictionary: &self.dictionary,
                            bitmaps: &mut self.bitmaps,
                            jpeg_tables: &self.jpeg_tables,
                            antialias,
                        };
                        build_edit_text_object(&mut ctx, &mut cache, def, x, clip_depth, &st, focused, cursor_on);
                    }
                    // Keep state (apply any scroll clamping performed by layout
                    // separately when the edit runtime calls us).
                    let _ = &mut st;
                    self.objects[idx].edit = Some(st);
                }
                _ => {
                    let mut ctx = BuildCtx {
                        dictionary: &self.dictionary,
                        bitmaps: &mut self.bitmaps,
                        jpeg_tables: &self.jpeg_tables,
                        antialias,
                    };
                    build_character(&mut ctx, &mut cache, &ch, x, ratio, clip_depth);
                }
            }
        }
        self.objects[idx].dev_bounds = Self::cache_bounds(&cache);
        self.objects[idx].cache = Some(cache);
    }

    fn cache_bounds(cache: &ObjectCache) -> SRect {
        let mut r = SRect::empty();
        for e in &cache.edges {
            r.union_point(e.a1);
            r.union_point(e.a2);
            if !e.is_line {
                r.union_point(e.ctrl);
            }
        }
        if r.is_empty() {
            return r;
        }
        SRect::new(r.xmin - 1, r.ymin - 1, r.xmax + 1, r.ymax + 1)
    }

    // ------------------------------------------------------------------
    // Prepass: build caches and collect dirty rectangles
    // ------------------------------------------------------------------
    fn prepass(&mut self) {
        if !self.needs_prepass && !self.force_full {
            return;
        }
        self.needs_prepass = false;
        let cam = self.camera;
        self.prepass_object(self.root, &cam);
    }

    fn prepass_object(&mut self, idx: usize, x: &STransform) {
        if !self.objects[idx].alive {
            return;
        }
        let old = self.objects[idx].dev_bounds;
        if !self.objects[idx].visible {
            if !old.is_empty() && !self.force_full {
                self.mark_rect(old);
            }
            self.objects[idx].dev_bounds = SRect::empty();
            self.objects[idx].needs_redraw = false;
            return;
        }
        let mut xx = *x;
        xx.concat(&self.objects[idx].xform);
        self.objects[idx].world = xx;
        let had_cache = self.objects[idx].cache.is_some();
        self.build_edges(idx, &xx);
        let built = !had_cache && self.objects[idx].cache.is_some();
        let new = self.objects[idx].dev_bounds;
        let nr = self.objects[idx].needs_redraw;
        if !self.force_full && (built || nr || new != old) {
            if !old.is_empty() {
                self.mark_rect(old);
            }
            if !new.is_empty() {
                self.mark_rect(new);
            }
        }
        self.objects[idx].needs_redraw = false;
        let mut child = self.objects[idx].bottom_child;
        while let Some(ci) = child {
            if self.objects[ci].alive {
                self.prepass_object(ci, &xx);
            }
            child = self.objects[ci].above;
        }
    }

    // ------------------------------------------------------------------
    // Drawing
    // ------------------------------------------------------------------
    pub fn render_dirty(&mut self, raster: &mut Raster, rgba: &mut Vec<u8>) -> Vec<SRect> {
        let mut out: Vec<SRect> = Vec::new();
        if raster.width != self.view_w || raster.height != self.view_h || raster.antialias != self.antialias {
            raster.set_size(self.view_w, self.view_h, self.antialias);
            self.force_full = true;
            self.invalidate_all_caches();
        }
        self.prepass();
        if self.force_full {
            self.force_full = false;
            self.dirty_rects.clear();
            let view = self.view_device_rect();
            raster.begin_paint_clip(view);
            raster.add_background(self.bg);
            let cam = self.camera;
            self.draw_object(self.root, raster, &cam, None);
            raster.paint_bits();
            raster.export_rgba(rgba);
            out.push(SRect::new(0, 0, self.view_w as i32, self.view_h as i32));
            return out;
        }
        let rects = std::mem::take(&mut self.dirty_rects);
        if rects.is_empty() {
            return out;
        }
        let view = self.view_device_rect();
        let full_px = SRect::new(0, 0, self.view_w as i32, self.view_h as i32);
        for r in rects {
            let mut c = Self::intersect_rect(&r, &view);
            if c.is_empty() {
                continue;
            }
            if self.antialias {
                c.xmin &= !3;
                c.ymin &= !3;
                c.xmax = (c.xmax + 3) & !3;
                c.ymax = (c.ymax + 3) & !3;
                c = Self::intersect_rect(&c, &view);
            }
            if c.is_empty() || c.xmax <= c.xmin || c.ymax <= c.ymin {
                continue;
            }
            raster.begin_paint_clip(c);
            raster.add_background(self.bg);
            let cam = self.camera;
            self.draw_object(self.root, raster, &cam, None);
            raster.paint_bits();
            let px = if self.antialias {
                SRect::new(c.xmin >> 2, c.ymin >> 2, c.xmax >> 2, c.ymax >> 2)
            } else {
                c
            };
            let pr = Self::intersect_rect(&px, &full_px);
            if !pr.is_empty() {
                raster.export_rgba_rect(rgba, pr);
                out.push(pr);
            }
        }
        out
    }

    /// GPU rendering path: run the same prepass/cache/dirty tracking as the
    /// CPU renderer, then tessellate the visible display list into a scene for
    /// WebGL2. Returns a single full-view dirty rect when the scene was rebuilt.
    pub fn render_gpu(&mut self, scene: &mut crate::gpu::GpuScene) -> Vec<SRect> {
        if scene.view_w != self.view_w || scene.view_h != self.view_h {
            self.force_full = true;
            self.invalidate_all_caches();
        }
        self.prepass();
        if !self.force_full && self.dirty_rects.is_empty() {
            return Vec::new();
        }
        self.force_full = false;
        self.dirty_rects.clear();
        crate::gpu::build_scene(self, scene);
        vec![SRect::new(0, 0, self.view_w as i32, self.view_h as i32)]
    }

    pub fn draw_frame_raster(&mut self, raster: &mut Raster) {
        let mut tmp = Vec::new();
        self.force_full = true;
        self.render_dirty(raster, &mut tmp);
    }

    /// Repaint one device-space clip directly into the raster (diagnostics).
    pub fn render_clip_only(&mut self, raster: &mut Raster, rgba: &mut Vec<u8>, c: SRect) {
        self.prepass();
        raster.begin_paint_clip(c);
        raster.add_background(self.bg);
        let cam = self.camera;
        self.draw_object(self.root, raster, &cam, None);
        raster.paint_bits();
        let px = if self.antialias {
            SRect::new(c.xmin >> 2, c.ymin >> 2, c.xmax >> 2, c.ymax >> 2)
        } else {
            c
        };
        raster.export_rgba_rect(rgba, px);
    }

    fn draw_object(&mut self, idx: usize, raster: &mut Raster, x: &STransform, clip: Option<ClipRef>) {
        if !self.objects[idx].alive || !self.objects[idx].visible {
            return;
        }
        if !self.objects[idx].filters.is_empty() && self.filter_bypass != Some(self.objects[idx].uid) {
            self.draw_filtered_object(idx, raster, x, clip);
            return;
        }
        let mut xx = *x;
        xx.concat(&self.objects[idx].xform);
        self.build_edges(idx, &xx);
        if Self::rect_intersects(&self.objects[idx].dev_bounds, &raster.edge_clip) {
            let cache = self.objects[idx].cache.as_ref().unwrap();
            if !cache.edges.is_empty() {
                raster.add_object_blend(cache, clip, self.objects[idx].blend_mode);
            }
        }
        let mut child = self.objects[idx].bottom_child;
        while let Some(ci) = child {
            if !self.objects[ci].alive {
                child = self.objects[ci].above;
                continue;
            }
            if self.objects[ci].clip_depth > 0 {
                let mut cx = xx;
                cx.concat(&self.objects[ci].xform);
                self.build_edges(ci, &cx);
                if !Self::rect_intersects(&self.objects[ci].dev_bounds, &raster.edge_clip) {
                    child = self.skip_clip_bracket(ci);
                } else {
                    child = self.draw_clip_bracket(ci, raster, &xx, clip);
                }
            } else {
                self.draw_object(ci, raster, &xx, clip);
                child = self.objects[ci].above;
            }
        }
    }

    /// Render a filtered display object into a transparent offscreen layer and
    /// run its filter chain. Returns `(width, height, premultiplied RGBA8
    /// bytes)`, shared by the CPU raster and GPU scene paths.
    pub fn render_filtered_layer(
        &mut self,
        idx: usize,
        x: &STransform,
        w: usize,
        h: usize,
        aa: bool,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let filters = self.objects[idx].filters.clone();
        if filters.is_empty() || w == 0 || h == 0 {
            return None;
        }
        let uid = self.objects[idx].uid;
        let mut layer = Raster::new(w, h, aa);
        layer.begin_paint_layer();
        let prev = self.filter_bypass;
        self.filter_bypass = Some(uid);
        self.draw_object(idx, &mut layer, x, None);
        self.filter_bypass = prev;
        layer.paint_bits();
        let mut bytes = Vec::new();
        layer.export_premultiplied_rgba(&mut bytes);
        let mut buf = crate::filter_engine::RgbaBuf::from_premultiplied_rgba(
            w as u32,
            h as u32,
            bytes,
        );
        crate::filter_engine::apply_filters(&mut buf, &filters);
        Some((w as u32, h as u32, buf.data))
    }

    /// Render a filtered display object into a transparent offscreen layer,
    /// run its filter chain, and composite the result into `raster` at the
    /// current layer depth (honouring the object's blend mode and parent clip).
    fn draw_filtered_object(
        &mut self,
        idx: usize,
        raster: &mut Raster,
        x: &STransform,
        clip: Option<ClipRef>,
    ) {
        let blend = self.objects[idx].blend_mode;
        let Some((w, h, data)) =
            self.render_filtered_layer(idx, x, raster.width, raster.height, raster.antialias)
        else {
            return;
        };
        let pixels: Vec<u32> = data
            .chunks_exact(4)
            .map(|c| {
                ((c[0] as u32) << 16)
                    | ((c[1] as u32) << 8)
                    | (c[2] as u32)
                    | ((c[3] as u32) << 24)
            })
            .collect();
        raster.add_image_layer(w, h, pixels, clip, blend);
    }

    fn skip_clip_bracket(&self, idx: usize) -> Option<usize> {
        let cd = self.objects[idx].clip_depth;
        let mut c = self.objects[idx].above;
        while let Some(ci) = c {
            if !self.objects[ci].alive {
                c = self.objects[ci].above;
                continue;
            }
            if self.objects[ci].depth > cd {
                return Some(ci);
            }
            c = self.objects[ci].above;
        }
        None
    }

    fn draw_clip_bracket(
        &mut self,
        idx: usize,
        raster: &mut Raster,
        x: &STransform,
        outer_clip: Option<ClipRef>,
    ) -> Option<usize> {
        let mut xx = *x;
        xx.concat(&self.objects[idx].xform);
        self.build_edges(idx, &xx);
        let clip_depth = self.objects[idx].clip_depth;
        // Reserve colors for the clipper first so the clip color index is known.
        let has_cache_colors = !self.objects[idx].cache.as_ref().unwrap().colors.is_empty();
        let base = if has_cache_colors {
            let cache = self.objects[idx].cache.take().unwrap();
            let clip_for_colors = Some(outer_clip.unwrap_or(ClipRef::One));
            let base = raster.add_colors(&cache, clip_for_colors);
            self.objects[idx].cache = Some(cache);
            Some(base)
        } else {
            None
        };
        let clip_ref = base.map(|b| ClipRef::Color(b));

        // Draw the children between this clipper and clip_depth
        let mut child = self.objects[idx].above;
        while let Some(ci) = child {
            if !self.objects[ci].alive {
                child = self.objects[ci].above;
                continue;
            }
            if self.objects[ci].depth > clip_depth {
                break;
            }
            if self.objects[ci].clip_depth > 0 {
                let mut cx = xx;
                cx.concat(&self.objects[ci].xform);
                self.build_edges(ci, &cx);
                if !Self::rect_intersects(&self.objects[ci].dev_bounds, &raster.edge_clip) {
                    child = self.skip_clip_bracket(ci);
                } else {
                    child = self.draw_clip_bracket(ci, raster, &xx, clip_ref);
                }
            } else {
                self.draw_object(ci, raster, &xx, clip_ref);
                child = self.objects[ci].above;
            }
        }

        // Finally add the clipper's own edges on top
        if let Some(b) = base {
            if Self::rect_intersects(&self.objects[idx].dev_bounds, &raster.edge_clip) {
                let cache = self.objects[idx].cache.take().unwrap();
                raster.add_edges_for_base(&cache, b);
                self.objects[idx].cache = Some(cache);
            }
        }
        child
    }

    // ------------------------------------------------------------------
    // Hit testing (for buttons / mouse events)
    // ------------------------------------------------------------------
    pub fn hit_test(&mut self, px: i32, py: i32) -> Option<usize> {
        let mut pt = SPoint::new(px, py);
        if self.antialias {
            pt.x *= 4;
            pt.y *= 4;
        }
        let cam = self.camera;
        self.hit_test_obj(self.root, &cam, pt).map(|i| i)
    }

    fn hit_test_obj(&mut self, idx: usize, x: &STransform, pt: SPoint) -> Option<usize> {
        if !self.objects[idx].alive || !self.objects[idx].visible {
            return None;
        }
        let mut xx = *x;
        xx.concat(&self.objects[idx].xform);
        let mut hit_obj = None;
        if self.hit_test_one(idx, &xx, pt) {
            hit_obj = Some(idx);
        }
        let mut child = self.objects[idx].bottom_child;
        while let Some(ci) = child {
            if !self.objects[ci].alive {
                child = self.objects[ci].above;
                continue;
            }
            if self.objects[ci].clip_depth > 0 {
                child = self.hit_test_clipper(ci, &xx, pt, &mut hit_obj);
            } else {
                if let Some(v) = self.hit_test_obj(ci, &xx, pt) {
                    hit_obj = Some(v);
                }
                child = self.objects[ci].above;
            }
        }
        hit_obj
    }

    fn hit_test_clipper(
        &mut self,
        idx: usize,
        x: &STransform,
        pt: SPoint,
        hit_obj: &mut Option<usize>,
    ) -> Option<usize> {
        let mut xx = *x;
        xx.concat(&self.objects[idx].xform);
        if self.hit_test_one(idx, &xx, pt) {
            let clip_depth = self.objects[idx].clip_depth;
            let mut child = self.objects[idx].above;
            while let Some(ci) = child {
                if !self.objects[ci].alive {
                    child = self.objects[ci].above;
                    continue;
                }
                if self.objects[ci].depth > clip_depth {
                    return child;
                }
                if self.objects[ci].clip_depth > 0 {
                    child = self.hit_test_clipper(ci, &xx, pt, hit_obj);
                } else {
                    if let Some(v) = self.hit_test_obj(ci, &xx, pt) {
                        *hit_obj = Some(v);
                    }
                    child = self.objects[ci].above;
                }
            }
            None
        } else {
            let clip_depth = self.objects[idx].clip_depth;
            let mut obj = idx;
            loop {
                match self.objects[obj].above {
                    None => return None,
                    Some(a) => {
                        if self.objects[a].depth > clip_depth {
                            return Some(a);
                        }
                        obj = a;
                    }
                }
            }
        }
    }

    pub fn hit_test_cache(&self, cache: &ObjectCache, pt: SPoint) -> bool {
        if cache.edges.is_empty() {
            return false;
        }
        let mut vis = vec![0i32; cache.colors.len()];
        let mut colors_inited = false;
        for e in &cache.edges {
            if e.a1.y <= pt.y && pt.y < e.a2.y {
                let curve = e.curve();
                if curve.xray_sect(pt, 0) {
                    colors_inited = true;
                    match e.fill_rule {
                        FILL_EDGE => {
                            if let Some(c1) = e.color1 {
                                vis[c1] ^= 1;
                            }
                            if let Some(c2) = e.color2 {
                                vis[c2] ^= 1;
                            }
                        }
                        FILL_EVEN_ODD => {
                            if let Some(c1) = e.color1 {
                                vis[c1] ^= 1;
                            }
                        }
                        FILL_WINDING => {
                            if let Some(c1) = e.color1 {
                                vis[c1] += e.dir as i32;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if colors_inited {
            for &v in &vis {
                if v != 0 {
                    return true;
                }
            }
        }
        false
    }

    fn hit_test_one(&mut self, idx: usize, x: &STransform, pt: SPoint) -> bool {
        if !self.objects[idx].alive {
            return false;
        }
        if !self.objects[idx].dev_bounds.is_empty() && !self.objects[idx].dev_bounds.point_in(pt) {
            // devBounds are optional; only use as a quick reject when computed
        }
        if self.objects[idx].cache.is_none() {
            self.build_edges(idx, x);
        }
        let cache = self.objects[idx].cache.take();
        let hit = match &cache {
            Some(c) => self.hit_test_cache(c, pt),
            None => false,
        };
        self.objects[idx].cache = cache;
        hit
    }

    /// Update button hover/pressed states for the given mouse position (in
    /// view pixels) and button status. Returns true if any state changed.
    pub fn update_buttons(&mut self, mouse: Option<SPoint>, mouse_down: bool) -> bool {
        // Find the top-most button under the cursor
        let hovered: Option<usize> = if let Some(m) = mouse {
            let mut pt = SPoint::new(m.x, m.y);
            if self.antialias {
                pt.x *= 4;
                pt.y *= 4;
            }
            let cam = self.camera;
            let mut found: Option<usize> = None;
            self.find_hovered_button(self.root, &cam, pt, &mut found);
            found
        } else {
            None
        };
        let mut changed = false;
        let mut sounds: Vec<SoundEvent> = Vec::new();
        let ids: Vec<usize> = self.objects.iter().enumerate().filter(|(_, o)| o.alive).map(|(i, _)| i).collect();
        for i in ids {
            let is_button = matches!(&self.objects[i].character, Some(c) if matches!(&**c, Character::Button(_)));
            if !is_button {
                continue;
            }
            let new_state = if Some(i) == hovered {
                if mouse_down { 2 } else { 1 }
            } else {
                0
            };
            if self.objects[i].state != new_state {
                let old_state = self.objects[i].state;
                let old = self.objects[i].dev_bounds;
                if !old.is_empty() {
                    self.mark_rect(old);
                }
                self.objects[i].state = new_state;
                self.objects[i].cache = None;
                self.objects[i].needs_redraw = true;
                self.needs_prepass = true;
                changed = true;
                // Button state transition sounds (Up / Over / Down).
                if let Some(c) = self.objects[i].character.as_ref() {
                    if let Character::Button(def) = &**c {
                        let bs = if new_state == 2 {
                            def.sounds.down.as_ref()
                        } else if old_state == 2 && new_state != 2 {
                            def.sounds.up.as_ref()
                        } else if new_state == 1 && old_state == 0 {
                            def.sounds.over.as_ref()
                        } else {
                            None
                        };
                        if let Some(bs) = bs {
                            if bs.char_id != 0 {
                                sounds.push(SoundEvent::Play { id: bs.char_id, info: bs.info.clone() });
                            }
                        }
                        // Fire matching button actions for the state transition.
                        // Condition bits: 1 IdleToOverUp, 2 OverUpToIdle,
                        // 4 OverUpToOverDown, 8 OverDownToOverUp, 16 OverDownToOutDown,
                        // 32 OutDownToOverDown, 64 OutDownToIdle, 128 IdleToOverDown,
                        // 256 OverDownToIdle.
                        let cond: u16 = match (old_state, new_state) {
                            (0, 1) => 0x0001,
                            (1, 0) => 0x0002,
                            (1, 2) => 0x0004,
                            (2, 1) => 0x0008,
                            (2, 0) => 0x0100, // OverDownToIdle (release outside approximation)
                            (0, 2) => 0x0080, // IdleToOverDown
                            _ => 0,
                        };
                        if cond != 0 && !def.actions.is_empty() {
                            let tid = self.objects[i].owner_thread.unwrap_or_else(|| self.root_thread_tid());
                            for (conditions, code) in &def.actions {
                                // Skip key-press actions (bits 9..15) here.
                                if *conditions & 0x7F00 == 0 && (*conditions & cond) != 0 {
                                    self.pending_actions.push((tid, code.clone()));
                                }
                            }
                        }
                    }
                }
            }
        }
        self.sound_events.extend(sounds);
        changed
    }

    fn find_hovered_button(
        &mut self,
        idx: usize,
        x: &STransform,
        pt: SPoint,
        found: &mut Option<usize>,
    ) {
        if !self.objects[idx].alive || !self.objects[idx].visible {
            return;
        }
        let mut xx = *x;
        xx.concat(&self.objects[idx].xform);
        let is_button = matches!(&self.objects[idx].character, Some(c) if matches!(&**c, Character::Button(_)));
        if is_button {
            // Build an all-states cache for hit testing
            let ch = self.objects[idx].character.clone().unwrap();
            let clip_depth = self.objects[idx].clip_depth;
            let antialias = self.antialias;
            let mut cache = ObjectCache::new();
            if let Character::Button(def) = &*ch {
                let mut ctx = BuildCtx {
                    dictionary: &self.dictionary,
                    bitmaps: &mut self.bitmaps,
                    jpeg_tables: &self.jpeg_tables,
                    antialias,
                };
                build_button(&mut ctx, &mut cache, def, &xx, clip_depth, 2);
            }
            if self.hit_test_cache(&cache, pt) {
                *found = Some(idx);
            }
        }
        let mut child = self.objects[idx].bottom_child;
        while let Some(ci) = child {
            if !self.objects[ci].alive {
                child = self.objects[ci].above;
                continue;
            }
            if self.objects[ci].clip_depth > 0 {
                // check clipper
                let mut cx = xx;
                cx.concat(&self.objects[ci].xform);
                let hit = self.hit_test_one(ci, &cx, pt);
                if hit {
                    let cd = self.objects[ci].clip_depth;
                    let mut c2 = self.objects[ci].above;
                    while let Some(k) = c2 {
                        if !self.objects[k].alive {
                            c2 = self.objects[k].above;
                            continue;
                        }
                        if self.objects[k].depth > cd {
                            break;
                        }
                        self.find_hovered_button_sub(k, &cx, pt, found);
                        c2 = self.objects[k].above;
                    }
                    child = c2;
                } else {
                    let cd = self.objects[ci].clip_depth;
                    let mut obj = ci;
                    let mut next = None;
                    loop {
                        match self.objects[obj].above {
                            None => break,
                            Some(a) => {
                                if self.objects[a].depth > cd {
                                    next = Some(a);
                                    break;
                                }
                                obj = a;
                            }
                        }
                    }
                    child = next;
                }
            } else {
                self.find_hovered_button(ci, &xx, pt, found);
                child = self.objects[ci].above;
            }
        }
    }

    fn find_hovered_button_sub(&mut self, idx: usize, x: &STransform, pt: SPoint, found: &mut Option<usize>) {
        self.find_hovered_button(idx, x, pt, found);
    }

    // ------------------------------------------------------------------
    // EditText runtime: focus, mouse selection, keyboard editing, variables
    // ------------------------------------------------------------------
    pub fn edit_def(&self, idx: usize) -> Option<EditTextDef> {
        let o = self.objects.get(idx)?;
        if !o.alive {
            return None;
        }
        match o.character.as_ref() {
            Some(c) => match &**c {
                Character::EditText(d) => Some((**d).clone()),
                _ => None,
            },
            None => None,
        }
    }

    pub fn edit_is_read_only(&self, idx: usize) -> bool {
        self.edit_def(idx).map(|d| d.read_only).unwrap_or(true)
    }

    pub fn edit_text(&self, idx: usize) -> Option<String> {
        self.objects.get(idx)?.edit.as_ref().map(|s| s.text_string())
    }

    pub fn pick_edit(&mut self, px: i32, py: i32) -> Option<(usize, SPoint)> {
        let hr = self.hr();
        let pt = SPoint::new(px.saturating_mul(hr), py.saturating_mul(hr));
        let cam = self.camera;
        let mut out: Option<(usize, SPoint)> = None;
        self.pick_edit_obj(self.root, &cam, pt, &mut out);
        out
    }

    fn pick_edit_obj(&mut self, idx: usize, x: &STransform, pt: SPoint, out: &mut Option<(usize, SPoint)>) {
        if !self.objects[idx].alive || !self.objects[idx].visible {
            return;
        }
        let mut xx = *x;
        xx.concat(&self.objects[idx].xform);
        let mut hit_edit = false;
        if let Some(c) = self.objects[idx].character.as_ref() {
            if let Character::EditText(def) = &**c {
                if !def.no_select {
                    let inv = Matrix::invert(&xx.mat);
                    let local = inv.transform_point(pt);
                    if def.bounds.point_in(local) {
                        hit_edit = true;
                        *out = Some((idx, local));
                    }
                }
            }
        }
        let _ = hit_edit;
        let bottom = self.objects[idx].bottom_child;
        self.pick_edit_children(bottom, None, &xx, pt, out);
    }

    fn pick_edit_children(
        &mut self,
        mut child: Option<usize>,
        limit: Option<u16>,
        xx: &STransform,
        pt: SPoint,
        out: &mut Option<(usize, SPoint)>,
    ) -> Option<usize> {
        while let Some(ci) = child {
            if !self.objects[ci].alive {
                child = self.objects[ci].above;
                continue;
            }
            if let Some(ld) = limit {
                if self.objects[ci].depth > ld {
                    return Some(ci);
                }
            }
            if self.objects[ci].clip_depth > 0 {
                let mut cx = *xx;
                cx.concat(&self.objects[ci].xform);
                let hit = self.hit_test_one(ci, &cx, pt);
                if hit {
                    let cd = self.objects[ci].clip_depth;
                    let above = self.objects[ci].above;
                    child = self.pick_edit_children(above, Some(cd), &cx, pt, out);
                } else {
                    child = self.skip_clip_bracket(ci);
                }
            } else {
                self.pick_edit_obj(ci, xx, pt, out);
                child = self.objects[ci].above;
            }
        }
        None
    }

    fn edit_local_point(&self, idx: usize, px: i32, py: i32) -> SPoint {
        let hr = self.hr();
        let pt = SPoint::new(px.saturating_mul(hr), py.saturating_mul(hr));
        let inv = Matrix::invert(&self.objects[idx].world.mat);
        inv.transform_point(pt)
    }

    fn edit_cursor_from_local(&self, idx: usize, def: &EditTextDef, local: SPoint) -> Option<(usize, bool)> {
        let st = self.objects[idx].edit.as_ref()?;
        let layout = build_layout(def, st, &self.dictionary);
        Some(st.cursor_for_local(&layout, local))
    }

    fn edit_ensure_cursor(&mut self, idx: usize, def: &EditTextDef) {
        if let Some(st) = self.objects[idx].edit.as_mut() {
            let layout = build_layout(def, st, &self.dictionary);
            st.ensure_cursor_visible(def, &layout);
        }
    }

    /// Remove EditText focus and selection (e.g. an HTML control such as a
    /// dropdown took focus in the browser host). Repaints the previously
    /// focused field on the next render.
    pub fn edit_blur(&mut self) -> bool {
        let Some(old) = self.focus_edit.take() else { return false };
        if let Some(st) = self.objects[old].edit.as_mut() {
            st.clear_selection();
            st.mouse_down = false;
            st.selecting = false;
        }
        self.cursor_on = false;
        self.invalidate_object(old);
        true
    }

    pub fn edit_focus_at(&mut self, px: i32, py: i32, now_ms: f64) -> bool {
        let Some((idx, local)) = self.pick_edit(px, py) else {
            return self.edit_blur();
        };
        let Some(def) = self.edit_def(idx) else { return false };
        let old_focus = self.focus_edit;
        if old_focus != Some(idx) {
            if let Some(old) = old_focus {
                if let Some(st) = self.objects[old].edit.as_mut() {
                    st.clear_selection();
                    st.mouse_down = false;
                    st.selecting = false;
                }
                self.invalidate_object(old);
            }
            self.focus_edit = Some(idx);
            self.cursor_on = true;
            self.invalidate_object(idx);
        }
        let Some((pos, at_end)) = self.edit_cursor_from_local(idx, &def, local) else { return false };
        let dbl = {
            let st = self.objects[idx].edit.as_mut().unwrap();
            let dbl = now_ms - st.click_time < 500.0 && st.click_pos == (px, py);
            st.click_time = now_ms;
            st.click_pos = (px, py);
            dbl
        };
        {
            let st = self.objects[idx].edit.as_mut().unwrap();
            if dbl {
                st.select_word_at(pos);
                st.mouse_down = false;
                st.selecting = false;
            } else {
                st.mouse_down = true;
                st.selecting = true;
                st.sel_start = pos;
                st.sel_end = pos;
                st.at_line_end = at_end;
            }
        }
        let def2 = self.edit_def(idx).unwrap_or(def);
        self.edit_ensure_cursor(idx, &def2);
        self.invalidate_object(idx);
        true
    }

    /// Mouse press/release routed to the focused EditText. Returns true if
    /// anything visual changed. `down=false` ends a drag/selection.
    pub fn edit_mouse_press(&mut self, px: i32, py: i32, down: bool, now_ms: f64) -> bool {
        if down {
            return self.edit_focus_at(px, py, now_ms);
        }
        self.edit_mouse_up()
    }

    pub fn edit_mouse_up(&mut self) -> bool {
        let Some(f) = self.focus_edit else { return false };
        if let Some(st) = self.objects[f].edit.as_mut() {
            let was = st.mouse_down || st.selecting;
            st.mouse_down = false;
            st.selecting = false;
            return was;
        }
        false
    }

    /// Mouse drag selection while button is held.
    pub fn edit_mouse_drag(&mut self, px: i32, py: i32) -> bool {
        let Some(f) = self.focus_edit else { return false };
        let (mouse_down, selecting) = match self.objects[f].edit.as_ref() {
            Some(st) => (st.mouse_down, st.selecting),
            None => return false,
        };
        if !mouse_down || !selecting {
            return false;
        }
        let Some(def) = self.edit_def(f) else { return false };
        let local = self.edit_local_point(f, px, py);
        let Some((pos, at_end)) = self.edit_cursor_from_local(f, &def, local) else { return false };
        let changed = {
            let st = self.objects[f].edit.as_mut().unwrap();
            let ch = st.sel_end != pos || st.at_line_end != at_end;
            st.sel_end = pos;
            st.at_line_end = at_end;
            ch
        };
        if changed {
            self.edit_ensure_cursor(f, &def);
            self.invalidate_object(f);
        }
        changed
    }

    /// Normalise pasted text: strip control characters, and line breaks when
    /// the field is not multiline.
    pub fn edit_insert_text(&mut self, s: &str) -> bool {
        let Some(f) = self.focus_edit else { return false };
        let Some(def) = self.edit_def(f) else { return false };
        if def.read_only {
            return false;
        }
        let mut units = string_to_text(&s.replace("\r\n", "\r"));
        if !def.multiline {
            units.retain(|&c| c != 13 && c != 10);
        }
        let mut st = match self.objects[f].edit.take() {
            Some(s) => s,
            None => return false,
        };
        let changed = st.insert_raw(&def, &units);
        if changed {
            let layout = build_layout(&def, &st, &self.dictionary);
            st.ensure_cursor_visible(&def, &layout);
        }
        self.objects[f].edit = Some(st);
        if changed {
            self.invalidate_object(f);
        }
        changed
    }

    pub fn edit_handle_key(&mut self, key: EditKey, ctrl: bool, shift: bool) -> bool {
        let Some(f) = self.focus_edit else { return false };
        let Some(def) = self.edit_def(f) else { return false };
        let mut st = match self.objects[f].edit.take() {
            Some(s) => s,
            None => return false,
        };
        let changed = match key {
            EditKey::Left
            | EditKey::Right
            | EditKey::Up
            | EditKey::Down
            | EditKey::Home
            | EditKey::End
            | EditKey::PageUp
            | EditKey::PageDown => {
                let layout = build_layout(&def, &st, &self.dictionary);
                let moved = st.nav_key(key, ctrl, shift, &layout);
                if moved {
                    let layout2 = build_layout(&def, &st, &self.dictionary);
                    st.ensure_cursor_visible(&def, &layout2);
                }
                moved
            }
            EditKey::SelectAll => {
                // C++ `EditText::HandleKeyDown(ID_KEY_SELECT_ALL)` always selects
                // the whole buffer (selectionStart = length, selectionEnd = 0).
                let changed = !(st.sel_start == st.text.len() && st.sel_end == 0);
                st.select_all();
                changed
            }
            EditKey::Insert => {
                st.insert_mode = !st.insert_mode;
                false
            }
            EditKey::Backspace => {
                if def.read_only {
                    false
                } else {
                    st.backspace()
                }
            }
            EditKey::Delete => {
                if def.read_only {
                    false
                } else {
                    st.delete_forward()
                }
            }
            EditKey::Enter => {
                if def.multiline && !def.read_only {
                    st.insert_raw(&def, &[13])
                } else {
                    false
                }
            }
            EditKey::Clear => {
                if def.read_only {
                    false
                } else {
                    st.delete_selection()
                }
            }
        };
        if changed {
            let layout = build_layout(&def, &st, &self.dictionary);
            st.ensure_cursor_visible(&def, &layout);
        }
        self.objects[f].edit = Some(st);
        if changed {
            self.invalidate_object(f);
        }
        changed
    }

    pub fn edit_copy(&mut self) -> Option<String> {
        let f = self.focus_edit?;
        let def = self.edit_def(f)?;
        let st = self.objects[f].edit.as_ref()?;
        if !st.has_selection() {
            return None;
        }
        // Password fields never expose their contents (Ruffle and the C++
        // context menu both disable Copy/Cut for password fields).
        if def.password {
            return None;
        }
        Some(st.selected_string())
    }

    pub fn edit_cut(&mut self) -> Option<String> {
        let f = self.focus_edit?;
        let def = self.edit_def(f)?;
        // C++ ignores Cut on read-only fields entirely (no copy, no delete);
        // password fields also never copy or cut (Ruffle behaviour).
        if def.read_only || def.password {
            return None;
        }
        let text = self.edit_copy().unwrap_or_default();
        let changed = {
            let st = self.objects[f].edit.as_mut()?;
            st.delete_selection()
        };
        if changed {
            self.edit_ensure_cursor(f, &def);
            self.invalidate_object(f);
        }
        Some(text)
    }

    pub fn edit_focused_info(&self) -> Option<(usize, String, String)> {
        let f = self.focus_edit?;
        let def = self.edit_def(f)?;
        let text = self.edit_text(f)?;
        Some((f, def.variable_name, text))
    }

    pub fn stop_all_sounds(&mut self) {
        self.sound_events.push(SoundEvent::StopAll);
    }

}
