impl TimelinePlayer {
    fn emit(
        &mut self,
        kind: TimelineEventKind,
        clip: ClipId,
        frame: FrameNumber,
        child: Option<ChildId>,
        message: &str,
    ) {
        let frame = self
            .clips
            .get(&clip)
            .map(|clip| clip.current_frame)
            .unwrap_or(frame);
        self.events.push(TimelineEvent {
            kind,
            clip,
            frame,
            child,
            message: message.to_string(),
        });
    }

    fn emit_lifecycle(&mut self, kind: TimelineEventKind, clip: ClipId) {
        let frame = self.clips.get(&clip).map(|c| c.current_frame).unwrap_or(0);
        self.emit(kind, clip, frame, None, "lifecycle");
        let callback = self.lifecycle_handler.clone();
        if let Some(callback) = callback {
            let context = self.clips.get(&clip).map(ScriptContext::new);
            if let Some(mut context) = context {
                callback(&mut context);
                self.apply_script_actions(clip, context.actions);
            }
        }
    }

    fn play_clip(&mut self, clip_id: ClipId) {
        let changed = if let Some(clip) = self.clips.get_mut(&clip_id) {
            if clip.total_frames() > 1 {
                clip.programmatically_played = true;
            }
            if !clip.playing {
                clip.playing = true;
                true
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            let frame = self.clips[&clip_id].current_frame;
            self.emit(TimelineEventKind::Play, clip_id, frame, None, "play");
        }
    }

    fn stop_clip(&mut self, clip_id: ClipId) {
        let changed = if let Some(clip) = self.clips.get_mut(&clip_id) {
            if clip.playing {
                clip.playing = false;
                clip.programmatically_played = false;
                true
            } else {
                clip.programmatically_played = false;
                false
            }
        } else {
            false
        };
        if changed {
            let frame = self.clips[&clip_id].current_frame;
            self.emit(TimelineEventKind::Stop, clip_id, frame, None, "stop");
        }
    }

    fn set_raw_playing(&mut self, clip_id: ClipId, playing: bool) {
        let changed = if let Some(clip) = self.clips.get_mut(&clip_id) {
            if clip.playing != playing {
                clip.playing = playing;
                true
            } else {
                false
            }
        } else {
            false
        };
        if playing {
            if let Some(clip) = self.clips.get_mut(&clip_id) {
                if clip.total_frames() > 1 {
                    clip.programmatically_played = true;
                }
            }
        }
        // Stop-style gotos preserve the independent isPlaying flag. Only an
        // explicit stop() clears it.
        if changed {
            let frame = self.clips[&clip_id].current_frame;
            let kind = if playing {
                TimelineEventKind::Play
            } else {
                TimelineEventKind::Stop
            };
            self.emit(kind, clip_id, frame, None, "goto");
        }
    }

    fn make_child(
        &mut self,
        parent: ClipId,
        symbol: CharacterId,
        depth: Option<Depth>,
        place_frame: FrameNumber,
        placed_by_script: bool,
        properties: PlaceProperties,
    ) -> Child {
        let id = self.allocate_child_id();
        let nested_definition = self
            .clips
            .get(&parent)
            .and_then(|clip| clip.definition.movie_clips.get(&symbol).cloned());
        let nested_clip = nested_definition.map(|definition| self.create_clip(definition));
        let mut concrete = ChildProperties::default();
        properties.apply_to(&mut concrete);
        Child {
            id,
            symbol,
            depth,
            place_frame,
            placed_by_script,
            properties: concrete,
            clip: nested_clip,
        }
    }

    fn detach_child_clip(&mut self, child: &Child) {
        if let Some(clip_id) = child.clip {
            if let Some(clip) = self.clips.get_mut(&clip_id) {
                clip.attached = false;
                clip.playing = false;
            }
        }
    }

    fn apply_script_actions(&mut self, clip_id: ClipId, actions: Vec<ScriptAction>) {
        for action in actions {
            match action {
                ScriptAction::Trace(message) => {
                    self.emit(TimelineEventKind::Trace, clip_id, 0, None, &message);
                }
                ScriptAction::Command(ScriptCommand::Play) => self.play_clip(clip_id),
                ScriptAction::Command(ScriptCommand::Stop) => self.stop_clip(clip_id),
                ScriptAction::Command(ScriptCommand::Goto {
                    selector,
                    scene,
                    stop_or_play,
                    programmatic,
                }) => {
                    let executing = self.clips.get(&clip_id).is_some_and(|c| c.executing_frame_script);
                    if programmatic && !executing {
                        if let Some(clip) = self.clips.get_mut(&clip_id) {
                            if clip.total_frames() > 1 {
                                clip.programmatically_played = true;
                            }
                        }
                    }
                    match self.resolve_goto(clip_id, &selector, scene.as_deref()) {
                        Ok(target) => {
                            if target == 0 && executing {
                                continue;
                            }
                            self.request_goto(
                                clip_id,
                                GotoInfo {
                                    frame: target.max(1),
                                    stop_or_play,
                                },
                            );
                        }
                        Err(error) => {
                            self.emit(TimelineEventKind::Error, clip_id, 0, None, &error.to_string());
                        }
                    }
                }
                ScriptAction::Command(ScriptCommand::NextFrame) => {
                    match self.next_frame_info(clip_id) {
                        Ok(Some(info)) => self.request_goto(clip_id, info),
                        Ok(None) => {}
                        Err(error) => {
                            self.emit(TimelineEventKind::Error, clip_id, 0, None, &error.to_string());
                        }
                    }
                }
                ScriptAction::Command(ScriptCommand::PrevFrame) => {
                    match self.prev_frame_info(clip_id) {
                        Ok(Some(info)) => self.request_goto(clip_id, info),
                        Ok(None) => {}
                        Err(error) => {
                            self.emit(TimelineEventKind::Error, clip_id, 0, None, &error.to_string());
                        }
                    }
                }
                ScriptAction::Command(ScriptCommand::NextScene) => {
                    match self.next_scene_info(clip_id) {
                        Ok(Some(info)) => self.request_goto(clip_id, info),
                        Ok(None) => {}
                        Err(error) => {
                            self.emit(TimelineEventKind::Error, clip_id, 0, None, &error.to_string());
                        }
                    }
                }
                ScriptAction::Command(ScriptCommand::PrevScene) => {
                    match self.prev_scene_info(clip_id) {
                        Ok(Some(info)) => self.request_goto(clip_id, info),
                        Ok(None) => {}
                        Err(error) => {
                            self.emit(TimelineEventKind::Error, clip_id, 0, None, &error.to_string());
                        }
                    }
                }
            }
        }
    }

    fn goto_now(&mut self, clip_id: ClipId, info: GotoInfo) {
        let Some(clip) = self.clips.get(&clip_id) else {
            return;
        };
        let loaded = clip.definition.loaded_frames;
        let target = info.frame.max(1).min(loaded.max(1));
        let current = clip.current_frame;
        let initialized = clip.initialized;
        self.set_raw_playing(clip_id, info.stop_or_play == StopOrPlay::Play);
        if target != current || !initialized {
            self.rebuild_to_target(clip_id, target);
        } else if let Some(clip) = self.clips.get_mut(&clip_id) {
            // AVM2 no-op gotos still run the nested construct/script/exit
            // phases, but an already-run script is not run a second time.
            clip.initialized = true;
            clip.queued_script_frame = target;
            clip.has_pending_script = clip.frame_scripts.contains_key(&target);
        }
        self.run_inner_goto(clip_id);
    }

    /// Rebuild the timeline delta state through `target`, reusing compatible
    /// existing children and leaving script-owned children untouched.
    fn rebuild_to_target(&mut self, clip_id: ClipId, target: FrameNumber) {
        let Some(clip) = self.clips.get(&clip_id) else {
            return;
        };
        let definition = clip.definition.clone();
        let old_children = clip.timeline_children.clone();
        let fold_target = target.min(definition.frames.len() as u32);
        let mut placements: BTreeMap<Depth, FinalPlacement> = BTreeMap::new();
        let mut once_depths = BTreeSet::new();
        for frame in 1..=fold_target {
            if let Some(frame_data) = definition.frame(frame) {
                for layer in &frame_data.layers {
                    for operation in &layer.operations {
                        fold_operation(
                            &mut placements,
                            &mut once_depths,
                            layer.depth,
                            frame,
                            operation,
                        );
                    }
                }
            }
        }

        let mut new_children = BTreeMap::new();
        let mut reused = HashSet::new();
        for (depth, placement) in placements {
            let old_child = old_children.get(&depth).filter(|child| {
                child.place_frame <= target && child.symbol == placement.character
            });
            let (child, was_reused) = if let Some(old) = old_child {
                let mut child = old.clone();
                placement.properties.apply_to(&mut child.properties);
                child.depth = Some(depth);
                child.placed_by_script = false;
                reused.insert(child.id);
                (child, true)
            } else {
                (
                    self.make_child(
                        clip_id,
                        placement.character,
                        Some(depth),
                        placement.frame,
                        false,
                        placement.properties.clone(),
                    ),
                    false,
                )
            };
            let child_id = child.id;
            new_children.insert(depth, child);
            if was_reused && placement.kind == PlacementKind::Replace {
                self.emit(
                    TimelineEventKind::Replace,
                    clip_id,
                    placement.frame,
                    Some(child_id),
                    "reused replace",
                );
            } else if !was_reused {
                self.emit(
                    TimelineEventKind::Place,
                    clip_id,
                    placement.frame,
                    Some(child_id),
                    "timeline",
                );
            }
        }

        for (_, old) in old_children {
            if !reused.contains(&old.id) {
                self.detach_child_clip(&old);
                self.emit(
                    TimelineEventKind::Remove,
                    clip_id,
                    target,
                    Some(old.id),
                    "rewind",
                );
            }
        }

        if let Some(clip) = self.clips.get_mut(&clip_id) {
            clip.timeline_children = new_children;
            clip.once_depths = once_depths;
            clip.current_frame = target;
            clip.initialized = true;
        }
        self.queue_arrival(clip_id, target);
    }

    fn queue_arrival(&mut self, clip_id: ClipId, frame: FrameNumber) {
        if let Some(clip) = self.clips.get_mut(&clip_id) {
            clip.queued_script_frame = frame;
            if clip.last_queued_script_frame != Some(frame) {
                clip.last_queued_script_frame = None;
            }
            clip.has_pending_script = clip.frame_scripts.contains_key(&frame);
        }
    }

    fn refresh_pending(&mut self, clip_id: ClipId) {
        if let Some(clip) = self.clips.get_mut(&clip_id) {
            clip.has_pending_script = clip.frame_scripts.contains_key(&clip.current_frame);
        }
    }

    fn ensure_initialized(&mut self, clip_id: ClipId) {
        let Some(clip) = self.clips.get(&clip_id) else {
            return;
        };
        if clip.initialized {
            return;
        }
        let target = clip
            .current_frame
            .max(1)
            .min(clip.definition.loaded_frames.max(1));
        self.rebuild_to_target(clip_id, target);
    }

    fn advance_clip(&mut self, clip_id: ClipId) {
        let Some(clip) = self.clips.get(&clip_id) else {
            return;
        };
        if !clip.initialized {
            self.ensure_initialized(clip_id);
            return;
        }
        if !clip.playing {
            return;
        }
        let current = clip.current_frame;
        let loaded = clip.definition.loaded_frames;
        let has_end_tag = clip.definition.has_end_tag;
        if loaded == 0 {
            self.stop_clip(clip_id);
        } else if current < loaded {
            let next = current + 1;
            if let Some(clip) = self.clips.get_mut(&clip_id) {
                clip.current_frame = next;
            }
            self.apply_frame(clip_id, next);
            self.queue_arrival(clip_id, next);
        } else if loaded <= 1 || !has_end_tag {
            self.stop_clip(clip_id);
        } else {
            self.rebuild_to_target(clip_id, 1);
            self.emit(TimelineEventKind::Loop, clip_id, 1, None, "loop");
        }
    }

    fn apply_frame(&mut self, clip_id: ClipId, frame: FrameNumber) {
        let Some(definition) = self.clips.get(&clip_id).map(|c| c.definition.clone()) else {
            return;
        };
        let Some(frame_data) = definition.frame(frame).cloned() else {
            return;
        };
        for layer in frame_data.layers {
            for operation in layer.operations {
                self.apply_normal_operation(clip_id, layer.depth, &operation, frame);
            }
        }
    }

    fn apply_normal_operation(
        &mut self,
        clip_id: ClipId,
        depth: Depth,
        operation: &LayerOperation,
        frame: FrameNumber,
    ) {
        match operation {
            LayerOperation::PlaceOnce {
                character,
                properties,
            } => {
                let ignored = self.clips.get(&clip_id).is_some_and(|clip| {
                    clip.once_depths.contains(&depth) || clip.timeline_children.contains_key(&depth)
                });
                if ignored {
                    return;
                }
                let child = self.make_child(
                    clip_id,
                    *character,
                    Some(depth),
                    frame,
                    false,
                    properties.clone(),
                );
                let child_id = child.id;
                if let Some(clip) = self.clips.get_mut(&clip_id) {
                    clip.once_depths.insert(depth);
                    clip.timeline_children.insert(depth, child);
                }
                self.emit(TimelineEventKind::Place, clip_id, frame, Some(child_id), "placeOnce");
            }
            LayerOperation::Place {
                character,
                properties,
            } => {
                if self.clips.get(&clip_id).is_some_and(|clip| {
                    clip.timeline_children.contains_key(&depth)
                }) {
                    return;
                }
                let child = self.make_child(
                    clip_id,
                    *character,
                    Some(depth),
                    frame,
                    false,
                    properties.clone(),
                );
                let child_id = child.id;
                if let Some(clip) = self.clips.get_mut(&clip_id) {
                    clip.timeline_children.insert(depth, child);
                }
                self.emit(TimelineEventKind::Place, clip_id, frame, Some(child_id), "place");
            }
            LayerOperation::Replace {
                character,
                properties,
            } => {
                let existing = self
                    .clips
                    .get(&clip_id)
                    .and_then(|clip| clip.timeline_children.get(&depth).cloned());
                if let Some(old) = existing
                    .as_ref()
                    .filter(|old| old.symbol == *character)
                    .cloned()
                {
                    let mut updated = old;
                    properties.apply_to(&mut updated.properties);
                    updated.depth = Some(depth);
                    updated.place_frame = frame;
                    let child_id = updated.id;
                    if let Some(clip) = self.clips.get_mut(&clip_id) {
                        clip.timeline_children.insert(depth, updated);
                    }
                    self.emit(TimelineEventKind::Replace, clip_id, frame, Some(child_id), "replace");
                } else {
                    if let Some(old) = existing {
                        self.detach_child_clip(&old);
                        self.emit(
                            TimelineEventKind::Remove,
                            clip_id,
                            frame,
                            Some(old.id),
                            "replace",
                        );
                    }
                    let child = self.make_child(
                        clip_id,
                        *character,
                        Some(depth),
                        frame,
                        false,
                        properties.clone(),
                    );
                    let child_id = child.id;
                    if let Some(clip) = self.clips.get_mut(&clip_id) {
                        clip.timeline_children.insert(depth, child);
                    }
                    self.emit(TimelineEventKind::Replace, clip_id, frame, Some(child_id), "replace");
                }
            }
            LayerOperation::Modify { properties } => {
                let child_id = if let Some(clip) = self.clips.get_mut(&clip_id) {
                    if let Some(child) = clip.timeline_children.get_mut(&depth) {
                        properties.apply_to(&mut child.properties);
                        Some(child.id)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(child_id) = child_id {
                    self.emit(TimelineEventKind::Replace, clip_id, frame, Some(child_id), "modify");
                }
            }
            LayerOperation::Remove => {
                let old = self
                    .clips
                    .get_mut(&clip_id)
                    .and_then(|clip| clip.timeline_children.remove(&depth));
                if let Some(old) = old {
                    self.detach_child_clip(&old);
                    self.emit(
                        TimelineEventKind::Remove,
                        clip_id,
                        frame,
                        Some(old.id),
                        "remove",
                    );
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Display-tree order and frame lifecycle
    // ------------------------------------------------------------------

    fn clip_children(&self, clip_id: ClipId) -> Vec<ClipId> {
        let Some(clip) = self.clips.get(&clip_id) else {
            return Vec::new();
        };
        clip.timeline_children
            .values()
            .chain(clip.script_children.iter())
            .filter_map(|child| child.clip)
            .filter(|id| self.clips.get(id).is_some_and(|clip| clip.attached))
            .collect()
    }

    fn enter_order(&self, root: ClipId) -> Vec<ClipId> {
        fn visit(
            player: &TimelinePlayer,
            id: ClipId,
            output: &mut Vec<ClipId>,
            seen: &mut HashSet<ClipId>,
        ) {
            if !seen.insert(id) {
                return;
            }
            let children = player.clip_children(id);
            for child in children.iter().rev() {
                visit(player, *child, output, seen);
            }
            output.push(id);
        }
        let mut output = Vec::new();
        visit(self, root, &mut output, &mut HashSet::new());
        output
    }

    fn construct_order(&self, root: ClipId) -> Vec<ClipId> {
        fn visit(
            player: &TimelinePlayer,
            id: ClipId,
            output: &mut Vec<ClipId>,
            seen: &mut HashSet<ClipId>,
        ) {
            if !seen.insert(id) {
                return;
            }
            for child in player.clip_children(id) {
                visit(player, child, output, seen);
            }
            output.push(id);
        }
        let mut output = Vec::new();
        visit(self, root, &mut output, &mut HashSet::new());
        output
    }

    fn script_order(&self, root: ClipId) -> Vec<ClipId> {
        fn visit(
            player: &TimelinePlayer,
            id: ClipId,
            output: &mut Vec<ClipId>,
            seen: &mut HashSet<ClipId>,
        ) {
            if !seen.insert(id) {
                return;
            }
            output.push(id);
            for child in player.clip_children(id) {
                visit(player, child, output, seen);
            }
        }
        let mut output = Vec::new();
        visit(self, root, &mut output, &mut HashSet::new());
        output
    }

    /// Run one complete AVM2 frame cycle for the root and its descendants.
    pub fn tick(&mut self) {
        let root = self.root;
        self.tick_tree(root);
    }

    /// Run one complete frame cycle rooted at a particular clip.
    pub fn tick_clip(&mut self, clip: ClipId) -> Result<(), TimelineError> {
        if !self.clips.contains_key(&clip) {
            return Err(TimelineError::UnknownClip(clip));
        }
        self.tick_tree(clip);
        Ok(())
    }

    fn tick_tree(&mut self, root: ClipId) {
        if self.reentrancy >= MAX_REENTRANCY {
            return;
        }
        self.reentrancy += 1;
        let old_phase = self.phase;

        self.phase = FramePhase::Enter;
        for id in self.enter_order(root) {
            // advance_clip initializes a new clip but does not advance it in
            // the same enter phase; frame 1 is therefore processed first.
            self.advance_clip(id);
        }
        for id in self.construct_order(root) {
            self.emit_lifecycle(TimelineEventKind::EnterFrame, id);
        }

        self.phase = FramePhase::Construct;
        for id in self.construct_order(root) {
            self.ensure_initialized(id);
            self.refresh_pending(id);
            self.emit_lifecycle(TimelineEventKind::FrameConstructed, id);
        }

        self.phase = FramePhase::FrameScripts;
        for id in self.script_order(root) {
            self.run_local_frame_scripts(id);
        }
        self.process_cleanup_queue();

        self.phase = FramePhase::Exit;
        for id in self.construct_order(root) {
            self.emit_lifecycle(TimelineEventKind::ExitFrame, id);
        }

        self.phase = old_phase;
        self.reentrancy -= 1;
    }

    /// Run construct/frame-script/exit phases for an explicit or queued goto.
    /// There is deliberately no enterFrame broadcast for this nested frame.
    fn run_inner_goto(&mut self, root: ClipId) {
        if self.reentrancy >= MAX_REENTRANCY {
            if let Some(clip) = self.clips.get_mut(&root) {
                clip.queued_goto = None;
            }
            return;
        }
        self.reentrancy += 1;
        let old_phase = self.phase;

        self.phase = FramePhase::Construct;
        for id in self.construct_order(root) {
            self.ensure_initialized(id);
            self.refresh_pending(id);
            self.emit_lifecycle(TimelineEventKind::FrameConstructed, id);
        }

        self.phase = FramePhase::FrameScripts;
        for id in self.script_order(root) {
            self.run_local_frame_scripts(id);
        }
        self.process_cleanup_queue();

        self.phase = FramePhase::Exit;
        for id in self.construct_order(root) {
            self.emit_lifecycle(TimelineEventKind::ExitFrame, id);
        }

        self.phase = old_phase;
        self.reentrancy -= 1;
    }

    fn run_local_frame_scripts(&mut self, clip_id: ClipId) {
        let Some(clip) = self.clips.get(&clip_id) else {
            return;
        };
        if clip.executing_frame_script {
            return;
        }
        let queued_frame = clip.queued_script_frame;
        let pending = clip.has_pending_script;
        let last = clip.last_queued_script_frame;
        let script_id = clip.frame_scripts.get(&queued_frame).copied();

        if pending && last != Some(queued_frame) {
            if let Some(script_id) = script_id {
                if let Some(clip) = self.clips.get_mut(&clip_id) {
                    clip.last_queued_script_frame = Some(queued_frame);
                    clip.has_pending_script = false;
                    clip.executing_frame_script = true;
                }
                self.emit(
                    TimelineEventKind::FrameScript,
                    clip_id,
                    queued_frame,
                    None,
                    "frame script",
                );
                let callback = self.scripts.get(&script_id).cloned();
                if let Some(callback) = callback {
                    let context = self.clips.get(&clip_id).map(ScriptContext::new);
                    if let Some(mut context) = context {
                        callback(&mut context);
                        // The clip is still marked as executing here, so goto
                        // requests are queued while play/stop remain immediate.
                        self.apply_script_actions(clip_id, context.actions);
                    }
                }
                if let Some(clip) = self.clips.get_mut(&clip_id) {
                    clip.executing_frame_script = false;
                }
            } else if let Some(clip) = self.clips.get_mut(&clip_id) {
                clip.has_pending_script = false;
            }
        }

        let queued_goto = self
            .clips
            .get_mut(&clip_id)
            .and_then(|clip| clip.queued_goto.take());
        if let Some(info) = queued_goto {
            self.goto_now(clip_id, info);
        }
    }

    fn process_cleanup_queue(&mut self) {
        for _ in 0..MAX_REENTRANCY {
            let Some(clip_id) = self.cleanup_queue.pop_front() else {
                break;
            };
            if let Some(clip) = self.clips.get_mut(&clip_id) {
                clip.last_queued_script_frame = None;
                clip.has_pending_script = clip.frame_scripts.contains_key(&clip.current_frame);
            }
            self.run_local_frame_scripts(clip_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player_with_frames(frames: Vec<Frame>) -> TimelinePlayer {
        let count = frames.len() as u32;
        let mut definition = TimelineDefinition::new(count);
        definition.frames = frames;
        TimelinePlayer::new(Rc::new(definition))
    }

    fn one_layer_frame(layer: Layer) -> Frame {
        Frame::new().with_layer(layer)
    }

    fn traces(player: &TimelinePlayer) -> Vec<String> {
        player
            .events()
            .iter()
            .filter(|event| event.kind == TimelineEventKind::Trace)
            .map(|event| event.message.clone())
            .collect()
    }

    fn lifecycle(player: &TimelinePlayer) -> Vec<TimelineEventKind> {
        player
            .events()
            .iter()
            .map(|event| event.kind)
            .filter(|kind| {
                matches!(
                    kind,
                    TimelineEventKind::EnterFrame
                        | TimelineEventKind::FrameConstructed
                        | TimelineEventKind::FrameScript
                        | TimelineEventKind::ExitFrame
                )
            })
            .collect()
    }

    fn count_kind(player: &TimelinePlayer, kind: TimelineEventKind) -> usize {
        player
            .events()
            .iter()
            .filter(|event| event.kind == kind)
            .count()
    }

    #[test]
    fn total_frames_and_default_scene() {
        let player = player_with_frames(vec![Frame::new(), Frame::new(), Frame::new()]);
        let root = player.root();
        assert_eq!(player.total_frames(root), Some(3));
        assert_eq!(player.frames_loaded(root), Some(3));
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(player.current_frame(root), Some(1));
        assert_eq!(player.playing(root), Some(true));
        assert_eq!(player.is_playing(root), Some(false));
        let scenes = player.scenes(root).unwrap();
        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].name, "");
        assert_eq!(scenes[0].start, 1);
        assert_eq!(scenes[0].length, 3);
        assert_eq!(player.current_scene(root).unwrap(), scenes[0].clone());
    }

    #[test]
    fn current_label_and_current_frame_label_differ() {
        let mut definition = TimelineDefinition::new(4);
        definition = definition
            .with_label(1, "intro")
            .with_label(2, "middle");
        let mut player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        player.goto_and_stop(3, None).unwrap();
        assert_eq!(player.current_label(root).unwrap().name, "middle");
        assert_eq!(player.current_frame_label(root), None);
        player.goto_and_stop(2, None).unwrap();
        assert_eq!(player.current_label(root).unwrap().name, "middle");
        assert_eq!(player.current_frame_label(root).as_deref(), Some("middle"));
    }

    #[test]
    fn duplicate_labels_use_latest_for_current_and_first_for_goto() {
        let mut definition = TimelineDefinition::new(3);
        definition = definition
            .with_label(2, "first")
            .with_label(2, "second");
        let mut player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        player.goto_and_stop(2, None).unwrap();
        assert_eq!(player.current_label(root).unwrap().name, "second");
        player.goto_and_stop("first", None).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(2));
    }

    #[test]
    fn scene_offsets_make_numeric_gotos_scene_local() {
        let mut definition = TimelineDefinition::new(6);
        definition = definition
            .with_scene(Scene::new("S1", 1, 3))
            .with_scene(Scene::new("S2", 4, 3));
        let mut player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        player.goto_and_stop(1, Some("S2")).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(4));
        assert_eq!(player.current_frame(root), Some(1));
        player.goto_and_stop(2, Some("S2")).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(5));
        assert_eq!(player.current_frame(root), Some(2));
        assert_eq!(player.current_scene(root).unwrap().name, "S2");
    }

    #[test]
    fn scene_labels_are_scene_local() {
        let mut definition = TimelineDefinition::new(6);
        definition = definition
            .with_scene(Scene::new("S1", 1, 3))
            .with_scene(Scene::new("S2", 4, 3))
            .with_label(1, "a")
            .with_label(4, "b")
            .with_label(5, "c");
        let player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        let scenes = player.scenes(root).unwrap();
        assert_eq!(scenes[1].labels.len(), 2);
        assert_eq!(scenes[1].labels[0].name, "b");
        assert_eq!(scenes[1].labels[0].frame, 1);
        assert_eq!(scenes[1].labels[1].name, "c");
        assert_eq!(scenes[1].labels[1].frame, 2);
    }

    #[test]
    fn goto_label_and_scene_label_validation() {
        let mut definition = TimelineDefinition::new(5);
        definition = definition
            .with_scene(Scene::new("S1", 1, 2))
            .with_scene(Scene::new("S2", 3, 3))
            .with_label(1, "a")
            .with_label(4, "b");
        let mut player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        player.goto_and_stop("b", None).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(4));
        let error = player.goto_and_stop("b", Some("S1")).unwrap_err();
        assert!(matches!(error, TimelineError::LabelNotInScene { .. }));
        assert_eq!(player.raw_current_frame(root), Some(4));
    }

    #[test]
    fn unknown_label_modern_error_and_legacy_fallback() {
        let mut modern = TimelinePlayer::new(Rc::new(TimelineDefinition::new(3)));
        assert!(matches!(
            modern.goto_and_stop("missing", None),
            Err(TimelineError::LabelNotFound(_))
        ));
        let legacy_definition = TimelineDefinition::new(3).with_swf_version(10);
        let mut legacy = TimelinePlayer::new(Rc::new(legacy_definition));
        legacy.goto_and_stop("missing", None).unwrap();
        assert_eq!(legacy.raw_current_frame(legacy.root()), Some(1));
    }

    #[test]
    fn goto_and_stop_preserves_is_playing_flag() {
        let mut player = player_with_frames(vec![Frame::new(); 4]);
        let root = player.root();
        player.play().unwrap();
        assert_eq!(player.is_playing(root), Some(true));
        player.goto_and_stop(3, None).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(3));
        assert_eq!(player.playing(root), Some(false));
        assert_eq!(player.is_playing(root), Some(true));
    }

    #[test]
    fn goto_and_play_sets_flag_and_plays() {
        let mut player = player_with_frames(vec![Frame::new(); 4]);
        let root = player.root();
        player.goto_and_play(2, None).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(player.playing(root), Some(true));
        assert_eq!(player.is_playing(root), Some(true));
    }

    #[test]
    fn next_and_prev_frame_use_stop_goto_and_preserve_flag() {
        let mut player = player_with_frames(vec![Frame::new(); 4]);
        let root = player.root();
        player.play().unwrap();
        player.next_frame().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(player.playing(root), Some(false));
        assert_eq!(player.is_playing(root), Some(true));
        player.prev_frame().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(1));
    }

    #[test]
    fn next_frame_at_last_is_noop() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player.goto_and_stop(3, None).unwrap();
        player.drain_events();
        player.next_frame().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(3));
        assert_eq!(count_kind(&player, TimelineEventKind::Goto), 0);
    }

    #[test]
    fn prev_frame_at_first_is_noop() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player.prev_frame().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(count_kind(&player, TimelineEventKind::Goto), 0);
    }

    #[test]
    fn next_and_prev_scene_wrap_to_current_scene() {
        let mut definition = TimelineDefinition::new(6);
        definition = definition
            .with_scene(Scene::new("S1", 1, 2))
            .with_scene(Scene::new("S2", 3, 2))
            .with_scene(Scene::new("S3", 5, 2));
        let mut player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        player.next_scene().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(3));
        player.next_scene().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(5));
        player.next_scene().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(5));
        player.prev_scene().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(3));
        player.prev_scene().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(1));
        player.prev_scene().unwrap();
        assert_eq!(player.raw_current_frame(root), Some(1));
    }

    #[test]
    fn explicit_play_and_stop_control_independent_flag() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        assert_eq!(player.is_playing(root), Some(false));
        player.play().unwrap();
        assert_eq!(player.is_playing(root), Some(true));
        player.stop().unwrap();
        assert_eq!(player.is_playing(root), Some(false));
        player.play().unwrap();
        player.goto_and_stop(2, None).unwrap();
        assert_eq!(player.is_playing(root), Some(true));
        player.stop().unwrap();
        assert_eq!(player.is_playing(root), Some(false));
    }

    #[test]
    fn single_frame_play_never_reports_playing() {
        let mut player = player_with_frames(vec![Frame::new()]);
        let root = player.root();
        player.play().unwrap();
        assert_eq!(player.is_playing(root), Some(false));
        player.stop().unwrap();
        assert_eq!(player.is_playing(root), Some(false));
    }

    #[test]
    fn first_tick_runs_frame_one_script_once() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("f1"))
            .unwrap();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(traces(&player), vec!["f1"]);
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(traces(&player), vec!["f1"]);
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(3));
        assert_eq!(traces(&player), vec!["f1"]);
    }

    #[test]
    fn stopped_clip_does_not_advance() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player.stop().unwrap();
        player.tick();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(player.playing(root), Some(false));
    }

    #[test]
    fn each_arrival_runs_its_script_once() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("f1"))
            .unwrap();
        player
            .add_frame_script_fn(root, 1, |ctx| ctx.trace("f2"))
            .unwrap();
        player
            .add_frame_script_fn(root, 2, |ctx| ctx.trace("f3"))
            .unwrap();
        player.tick();
        player.tick();
        player.tick();
        assert_eq!(traces(&player), vec!["f1", "f2", "f3"]);
    }

    #[test]
    fn loop_wraps_and_reruns_first_frame_script_once() {
        let mut player = player_with_frames(vec![Frame::new(); 2]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("f1"))
            .unwrap();
        player.tick();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(2));
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(traces(&player), vec!["f1", "f1"]);
        assert_eq!(count_kind(&player, TimelineEventKind::Loop), 1);
    }

    #[test]
    fn no_end_tag_stops_at_last_frame() {
        let mut definition = TimelineDefinition::new(2).with_end_tag(false);
        definition.frames = vec![Frame::new(), Frame::new()];
        let mut player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        player.tick();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(2));
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(player.playing(root), Some(false));
        assert_eq!(count_kind(&player, TimelineEventKind::Loop), 0);
    }

    #[test]
    fn single_frame_stops_after_initial_cycle() {
        let mut player = player_with_frames(vec![Frame::new()]);
        let root = player.root();
        player.tick();
        assert_eq!(player.playing(root), Some(true));
        player.tick();
        assert_eq!(player.playing(root), Some(false));
        assert_eq!(player.raw_current_frame(root), Some(1));
    }

    #[test]
    fn add_frame_script_is_zero_based_and_overwrites() {
        let mut player = player_with_frames(vec![Frame::new(); 2]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("old"))
            .unwrap();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("new"))
            .unwrap();
        player
            .add_frame_script_fn(root, 1, |ctx| ctx.trace("second"))
            .unwrap();
        player.tick();
        player.tick();
        assert_eq!(traces(&player), vec!["new", "second"]);
    }

    #[test]
    fn remove_frame_script_clears_registration() {
        let mut player = player_with_frames(vec![Frame::new()]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("should not run"))
            .unwrap();
        assert!(player.remove_frame_script(root, 0).unwrap());
        assert!(!player.remove_frame_script(root, 0).unwrap());
        player.tick();
        assert_eq!(count_kind(&player, TimelineEventKind::FrameScript), 0);
        assert!(traces(&player).is_empty());
    }

    #[test]
    fn stop_inside_frame_script_is_immediate() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| {
                ctx.stop();
                ctx.trace(format!("{}", ctx.is_playing()));
            })
            .unwrap();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(player.playing(root), Some(false));
        assert_eq!(player.is_playing(root), Some(false));
        assert_eq!(traces(&player), vec!["false"]);
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(count_kind(&player, TimelineEventKind::FrameScript), 1);
    }

    #[test]
    fn play_inside_frame_script_resumes_playback() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| {
                ctx.play();
                ctx.trace(format!("{}", ctx.is_playing()));
            })
            .unwrap();
        player.tick();
        assert_eq!(traces(&player), vec!["true"]);
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(2));
    }

    #[test]
    fn goto_inside_frame_script_is_queued_until_script_completes() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| {
                ctx.goto_and_stop(2, None);
                ctx.trace(format!("{}", ctx.raw_current_frame()));
            })
            .unwrap();
        player
            .add_frame_script_fn(root, 1, |ctx| ctx.trace("f2"))
            .unwrap();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(traces(&player), vec!["1", "f2"]);
        assert!(player
            .events()
            .iter()
            .any(|event| event.kind == TimelineEventKind::Goto && event.message == "queued"));
    }

    #[test]
    fn last_goto_inside_frame_script_wins() {
        let mut player = player_with_frames(vec![Frame::new(); 4]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| {
                ctx.goto_and_stop(2, None);
                ctx.goto_and_stop(3, None);
            })
            .unwrap();
        player
            .add_frame_script_fn(root, 1, |ctx| ctx.trace("f2"))
            .unwrap();
        player
            .add_frame_script_fn(root, 2, |ctx| ctx.trace("f3"))
            .unwrap();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(3));
        assert_eq!(traces(&player), vec!["f3"]);
    }

    #[test]
    fn goto_play_flag_is_deferred_inside_frame_script() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| {
                ctx.goto_and_play(2, None);
                ctx.trace(format!("{}", ctx.is_playing()));
            })
            .unwrap();
        player.tick();
        assert_eq!(traces(&player), vec!["false"]);
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(player.is_playing(root), Some(true));
    }

    #[test]
    fn next_frame_inside_frame_script_is_queued() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| {
                ctx.next_frame();
                ctx.trace(format!("{}", ctx.raw_current_frame()));
            })
            .unwrap();
        player.tick();
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(traces(&player), vec!["1"]);
    }

    #[test]
    fn prev_frame_inside_frame_script_is_queued() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 1, |ctx| {
                ctx.prev_frame();
                ctx.trace(format!("{}", ctx.raw_current_frame()));
            })
            .unwrap();
        player.goto_and_play(2, None).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(1));
        assert_eq!(traces(&player), vec!["2"]);
    }

    #[test]
    fn noop_goto_does_not_rerun_frame_script() {
        let mut player = player_with_frames(vec![Frame::new(); 2]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("f1"))
            .unwrap();
        player.tick();
        let scripts_before = count_kind(&player, TimelineEventKind::FrameScript);
        player.goto_and_stop(1, None).unwrap();
        assert_eq!(count_kind(&player, TimelineEventKind::FrameScript), scripts_before);
        player.tick();
        assert_eq!(count_kind(&player, TimelineEventKind::FrameScript), scripts_before);
        assert_eq!(traces(&player), vec!["f1"]);
    }

    #[test]
    fn explicit_goto_reruns_target_script_once_on_new_arrival() {
        let mut player = player_with_frames(vec![Frame::new(); 2]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("f1"))
            .unwrap();
        player
            .add_frame_script_fn(root, 1, |ctx| ctx.trace("f2"))
            .unwrap();
        player.tick();
        player.goto_and_stop(2, None).unwrap();
        player.goto_and_stop(1, None).unwrap();
        assert_eq!(traces(&player), vec!["f1", "f2", "f1"]);
    }

    #[test]
    fn lifecycle_order_is_enter_construct_script_exit() {
        let mut player = player_with_frames(vec![Frame::new(); 2]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 0, |ctx| ctx.trace("script"))
            .unwrap();
        player.tick();
        assert_eq!(
            lifecycle(&player),
            vec![
                TimelineEventKind::EnterFrame,
                TimelineEventKind::FrameConstructed,
                TimelineEventKind::FrameScript,
                TimelineEventKind::ExitFrame,
            ]
        );
    }

    #[test]
    fn inner_goto_has_no_enter_frame_broadcast() {
        let mut player = player_with_frames(vec![Frame::new(); 3]);
        let root = player.root();
        player
            .add_frame_script_fn(root, 1, |ctx| ctx.trace("f2"))
            .unwrap();
        player.tick();
        player.drain_events();
        player.goto_and_stop(2, None).unwrap();
        assert_eq!(
            lifecycle(&player),
            vec![
                TimelineEventKind::FrameConstructed,
                TimelineEventKind::FrameScript,
                TimelineEventKind::ExitFrame,
            ]
        );
    }

    #[test]
    fn nested_frame_scripts_run_parent_before_child() {
        let child_definition = Rc::new(TimelineDefinition::new(1));
        let mut root_definition = TimelineDefinition::new(2);
        root_definition.frames = vec![
            one_layer_frame(Layer::new(1).place(1)),
            Frame::new(),
        ];
        root_definition = root_definition.with_movie_clip(1, child_definition);
        let mut player = TimelinePlayer::new(Rc::new(root_definition));
        let root = player.root();
        // Parent script belongs to the new frame-two arrival; the child script
        // is pending on its first frame and must follow the parent script.
        player
            .add_frame_script_fn(root, 1, |ctx| ctx.trace("parent"))
            .unwrap();
        player.tick();
        let child = player.child_at_depth(root, 1).unwrap().clip.unwrap();
        player
            .add_frame_script_fn(child, 0, |ctx| ctx.trace("child"))
            .unwrap();
        player.drain_events();
        player.goto_and_play(2, None).unwrap();
        assert_eq!(traces(&player), vec!["parent", "child"]);
    }

    #[test]
    fn place_once_is_one_shot_even_after_remove() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place_once(10)),
            one_layer_frame(Layer::new(1).remove()),
            one_layer_frame(Layer::new(1).place_once(10)),
        ]);
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().id;
        player.tick();
        assert!(player.child_at_depth(root, 1).is_none());
        player.tick();
        assert!(player.child_at_depth(root, 1).is_none());
        assert_ne!(first, 0);
    }

    #[test]
    fn place_on_occupied_depth_is_ignored() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place(10)),
            one_layer_frame(Layer::new(1).place(11)),
        ]);
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().clone();
        player.tick();
        let second = player.child_at_depth(root, 1).unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.symbol, 10);
    }

    #[test]
    fn replace_preserves_identity_and_updates_properties() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place_with(
                10,
                PlaceProperties::new().at(1.0, 2.0).alpha(0.5),
            )),
            one_layer_frame(Layer::new(1).replace_with(
                10,
                PlaceProperties::new().at(3.0, 4.0).visible(false),
            )),
        ]);
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().id;
        player.tick();
        let child = player.child_at_depth(root, 1).unwrap();
        assert_eq!(child.id, first);
        assert_eq!(child.symbol, 10);
        assert_eq!(child.place_frame, 2);
        assert_eq!(child.properties.x, 3.0);
        assert_eq!(child.properties.y, 4.0);
        assert_eq!(child.properties.alpha, 0.5);
        assert!(!child.properties.visible);
    }

    #[test]
    fn replace_with_different_symbol_creates_new_identity() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place(10)),
            one_layer_frame(Layer::new(1).replace(11)),
        ]);
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().id;
        player.tick();
        let second = player.child_at_depth(root, 1).unwrap();
        assert_ne!(second.id, first);
        assert_eq!(second.symbol, 11);
    }

    #[test]
    fn replace_on_vacant_depth_instantiates() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).remove()),
            one_layer_frame(Layer::new(1).replace(10)),
        ]);
        let root = player.root();
        player.tick();
        player.tick();
        assert_eq!(player.child_at_depth(root, 1).unwrap().symbol, 10);
    }

    #[test]
    fn remove_deletes_timeline_child() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place(10)),
            one_layer_frame(Layer::new(1).remove()),
        ]);
        let root = player.root();
        player.tick();
        player.tick();
        assert!(player.child_at_depth(root, 1).is_none());
        assert_eq!(count_kind(&player, TimelineEventKind::Remove), 1);
    }

    #[test]
    fn modify_preserves_identity_and_original_place_frame() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place_with(
                10,
                PlaceProperties::new().at(1.0, 2.0),
            )),
            one_layer_frame(Layer::new(1).modify(
                PlaceProperties::new().alpha(0.25).named("renamed"),
            )),
        ]);
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().id;
        player.tick();
        let child = player.child_at_depth(root, 1).unwrap();
        assert_eq!(child.id, first);
        assert_eq!(child.place_frame, 1);
        assert_eq!(child.properties.alpha, 0.25);
        assert_eq!(child.properties.name.as_deref(), Some("renamed"));
    }

    #[test]
    fn forward_goto_reuses_compatible_child_identity() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place(10)),
            one_layer_frame(Layer::new(1).modify(PlaceProperties::new().alpha(0.5))),
            one_layer_frame(Layer::new(1).replace(10)),
        ]);
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().id;
        player.goto_and_play(3, None).unwrap();
        let child = player.child_at_depth(root, 1).unwrap();
        assert_eq!(child.id, first);
        assert_eq!(child.properties.alpha, 0.5);
    }

    #[test]
    fn rewind_reuses_surviving_child_and_removes_future_child() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place(10)),
            one_layer_frame(Layer::new(2).place(11)),
            one_layer_frame(Layer::new(1).modify(PlaceProperties::new().alpha(0.5))),
        ]);
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().id;
        player.tick();
        assert!(player.child_at_depth(root, 2).is_some());
        player.goto_and_stop(1, None).unwrap();
        assert_eq!(player.child_at_depth(root, 1).unwrap().id, first);
        assert!(player.child_at_depth(root, 2).is_none());
    }

    #[test]
    fn rewind_to_intermediate_frame_keeps_only_target_state() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place(10)),
            one_layer_frame(Layer::new(2).place(11)),
            one_layer_frame(Layer::new(2).remove()),
        ]);
        let root = player.root();
        player.tick();
        player.tick();
        player.tick();
        assert!(player.child_at_depth(root, 2).is_none());
        player.goto_and_stop(2, None).unwrap();
        assert!(player.child_at_depth(root, 2).is_some());
        player.goto_and_stop(1, None).unwrap();
        assert!(player.child_at_depth(root, 2).is_none());
    }

    #[test]
    fn script_children_are_distinct_and_survive_timeline_gotos() {
        let mut player = player_with_frames(vec![
            one_layer_frame(Layer::new(1).place(10)),
            one_layer_frame(Layer::new(1).remove()),
        ]);
        let root = player.root();
        player.tick();
        let timeline_id = player.child_at_depth(root, 1).unwrap().id;
        let script_id = player
            .add_script_child(root, 10, PlaceProperties::new())
            .unwrap();
        assert_ne!(timeline_id, script_id);
        player.tick();
        assert!(player.child_at_depth(root, 1).is_none());
        assert_eq!(player.script_children(root).unwrap().len(), 1);
        assert_eq!(player.script_children(root).unwrap()[0].id, script_id);
        player.goto_and_stop(1, None).unwrap();
        assert_eq!(player.script_children(root).unwrap()[0].id, script_id);
        assert_ne!(player.child_at_depth(root, 1).unwrap().id, script_id);
    }

    #[test]
    fn nested_clip_identity_is_reused_on_modify() {
        let child_definition = Rc::new(TimelineDefinition::new(1));
        let mut root_definition = TimelineDefinition::new(2);
        root_definition.frames = vec![
            one_layer_frame(Layer::new(1).place(1)),
            one_layer_frame(Layer::new(1).modify(PlaceProperties::new().alpha(0.5))),
        ];
        root_definition = root_definition.with_movie_clip(1, child_definition);
        let mut player = TimelinePlayer::new(Rc::new(root_definition));
        let root = player.root();
        player.tick();
        let first = player.child_at_depth(root, 1).unwrap().clone();
        player.tick();
        let second = player.child_at_depth(root, 1).unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.clip, first.clip);
        assert_eq!(second.properties.alpha, 0.5);
    }

    #[test]
    fn total_frames_header_and_goto_clamps_to_loaded_frames() {
        let definition = TimelineDefinition::new(5).with_loaded_frames(2);
        let mut player = TimelinePlayer::new(Rc::new(definition));
        let root = player.root();
        assert_eq!(player.total_frames(root), Some(5));
        assert_eq!(player.frames_loaded(root), Some(2));
        player.goto_and_stop(5, None).unwrap();
        assert_eq!(player.raw_current_frame(root), Some(2));
        assert_eq!(player.total_frames(root), Some(5));
    }

    #[test]
    fn stop_all_movie_clips_stops_nested_clips() {
        let child_definition = Rc::new(TimelineDefinition::new(2));
        let mut root_definition = TimelineDefinition::new(2);
        root_definition.frames = vec![
            one_layer_frame(Layer::new(1).place(1)),
            Frame::new(),
        ];
        root_definition = root_definition.with_movie_clip(1, child_definition);
        let mut player = TimelinePlayer::new(Rc::new(root_definition));
        let root = player.root();
        player.tick();
        let child = player.child_at_depth(root, 1).unwrap().clip.unwrap();
        player.play_on(root).unwrap();
        player.play_on(child).unwrap();
        player.stop_all_movie_clips().unwrap();
        assert_eq!(player.playing(root), Some(false));
        assert_eq!(player.playing(child), Some(false));
        assert_eq!(player.is_playing(root), Some(false));
        assert_eq!(player.is_playing(child), Some(false));
    }

    #[test]
    fn malformed_host_inputs_return_errors() {
        let mut player = player_with_frames(vec![Frame::new()]);
        let root = player.root();
        assert!(matches!(
            player.next_frame_on(999),
            Err(TimelineError::UnknownClip(999))
        ));
        assert!(matches!(
            player.add_frame_script_fn(root, u32::MAX, |_| {}),
            Err(TimelineError::InvalidScriptFrame(_))
        ));
        assert!(matches!(
            player.add_script_child(999, 1, PlaceProperties::new()),
            Err(TimelineError::UnknownClip(999))
        ));
    }
}
