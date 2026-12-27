#[cfg(test)]
mod tests_playback {
    use super::*;

    fn player_with_specs(specs: Vec<FrameSpec>) -> MovieClipPlayhead {
        let mut definition = TimelineDefinition::new(specs.len() as u32);
        definition.frames = specs;
        MovieClipPlayhead::new(Rc::new(definition))
    }

    fn player(frames: u32) -> MovieClipPlayhead {
        MovieClipPlayhead::new(Rc::new(TimelineDefinition::new(frames)))
    }

    fn traces(playhead: &MovieClipPlayhead) -> Vec<String> {
        playhead
            .events()
            .iter()
            .filter(|event| event.kind == PlayheadEventKind::Trace)
            .map(|event| event.message.clone())
            .collect()
    }

    fn count_kind(playhead: &MovieClipPlayhead, kind: PlayheadEventKind) -> usize {
        playhead
            .events()
            .iter()
            .filter(|event| event.kind == kind)
            .count()
    }

    #[test]
    fn first_tick_initializes_frame_one_and_runs_script_once() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("f1"))
            .unwrap();
        playhead.enter_frame();
        assert_eq!(playhead.raw_current_frame(), 1);
        assert_eq!(traces(&playhead), vec!["f1"]);
        playhead.enter_frame();
        assert_eq!(playhead.raw_current_frame(), 2);
        assert_eq!(traces(&playhead), vec!["f1"]);
        playhead.enter_frame();
        assert_eq!(playhead.raw_current_frame(), 3);
        assert_eq!(traces(&playhead), vec!["f1"]);
    }

    #[test]
    fn frame_scripts_run_in_frame_order() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("f1"))
            .unwrap();
        playhead
            .add_frame_script_fn(1, |ctx| ctx.trace("f2"))
            .unwrap();
        playhead
            .add_frame_script_fn(2, |ctx| ctx.trace("f3"))
            .unwrap();
        playhead.tick();
        playhead.tick();
        playhead.tick();
        assert_eq!(traces(&playhead), vec!["f1", "f2", "f3"]);
    }

    #[test]
    fn stop_inside_frame_script_stops_mid_timeline() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| {
                ctx.stop();
                ctx.trace(format!("{}", ctx.is_playing()));
            })
            .unwrap();
        playhead.enter_frame();
        assert_eq!(playhead.raw_current_frame(), 1);
        assert!(!playhead.playing());
        assert!(!playhead.is_playing());
        assert_eq!(traces(&playhead), vec!["false"]);
        playhead.enter_frame();
        assert_eq!(playhead.raw_current_frame(), 1);
        assert_eq!(count_kind(&playhead, PlayheadEventKind::FrameScript), 1);
    }

    #[test]
    fn play_inside_frame_script_resumes_playback() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| {
                ctx.play();
                ctx.trace(format!("{}", ctx.is_playing()));
            })
            .unwrap();
        playhead.enter_frame();
        assert!(playhead.is_playing());
        assert_eq!(traces(&playhead), vec!["true"]);
        playhead.enter_frame();
        assert_eq!(playhead.raw_current_frame(), 2);
    }

    #[test]
    fn loop_back_to_frame_one_reruns_first_script_once() {
        let mut playhead = player(2);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("f1"))
            .unwrap();
        playhead.tick();
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 2);
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 1);
        assert_eq!(traces(&playhead), vec!["f1", "f1"]);
        assert_eq!(count_kind(&playhead, PlayheadEventKind::Loop), 1);
    }

    #[test]
    fn no_end_tag_stops_at_last_frame() {
        let mut definition = TimelineDefinition::new(2).with_end_tag(false);
        definition.frames = vec![FrameSpec::new(), FrameSpec::new()];
        let mut playhead = MovieClipPlayhead::new(Rc::new(definition));
        playhead.tick();
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 2);
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 2);
        assert!(!playhead.playing());
        assert_eq!(count_kind(&playhead, PlayheadEventKind::Loop), 0);
    }

    #[test]
    fn single_frame_naturally_stops_after_initial_tick() {
        let mut playhead = player(1);
        playhead.tick();
        assert!(playhead.playing());
        playhead.tick();
        assert!(!playhead.playing());
        assert_eq!(playhead.raw_current_frame(), 1);
    }

    #[test]
    fn goto_current_does_not_rerun_frame_script() {
        let mut playhead = player(2);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("f1"))
            .unwrap();
        playhead.tick();
        let before = count_kind(&playhead, PlayheadEventKind::FrameScript);
        playhead.goto_and_stop(1, None).unwrap();
        assert_eq!(count_kind(&playhead, PlayheadEventKind::FrameScript), before);
        playhead.goto_and_play(1, None).unwrap();
        assert_eq!(count_kind(&playhead, PlayheadEventKind::FrameScript), before);
        assert_eq!(playhead.raw_current_frame(), 1);
        assert!(playhead.playing());
        assert!(playhead.is_playing());
    }

    #[test]
    fn goto_and_play_reruns_target_frame_script() {
        let mut playhead = player(2);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("f1"))
            .unwrap();
        playhead
            .add_frame_script_fn(1, |ctx| ctx.trace("f2"))
            .unwrap();
        playhead.tick();
        playhead.goto_and_play(2, None).unwrap();
        playhead.goto_and_play(1, None).unwrap();
        assert_eq!(traces(&playhead), vec!["f1", "f2", "f1"]);
    }

    #[test]
    fn goto_inside_frame_script_is_queued() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| {
                ctx.goto_and_stop(2, None);
                ctx.trace(format!("{}", ctx.raw_current_frame()));
            })
            .unwrap();
        playhead
            .add_frame_script_fn(1, |ctx| ctx.trace("f2"))
            .unwrap();
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 2);
        assert_eq!(traces(&playhead), vec!["1", "f2"]);
        assert!(playhead
            .events()
            .iter()
            .any(|event| event.kind == PlayheadEventKind::Goto && event.message == "queued"));
    }

    #[test]
    fn last_goto_inside_frame_script_wins() {
        let mut playhead = player(4);
        playhead
            .add_frame_script_fn(0, |ctx| {
                ctx.goto_and_stop(2, None);
                ctx.goto_and_stop(3, None);
            })
            .unwrap();
        playhead
            .add_frame_script_fn(1, |ctx| ctx.trace("f2"))
            .unwrap();
        playhead
            .add_frame_script_fn(2, |ctx| ctx.trace("f3"))
            .unwrap();
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 3);
        assert_eq!(traces(&playhead), vec!["f3"]);
    }

    #[test]
    fn goto_play_flag_is_deferred_inside_frame_script() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| {
                ctx.goto_and_play(2, None);
                ctx.trace(format!("{}", ctx.is_playing()));
            })
            .unwrap();
        playhead.tick();
        assert_eq!(traces(&playhead), vec!["false"]);
        assert_eq!(playhead.raw_current_frame(), 2);
        assert!(playhead.is_playing());
    }

    #[test]
    fn next_frame_inside_frame_script_is_queued() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| {
                ctx.next_frame();
                ctx.trace(format!("{}", ctx.raw_current_frame()));
            })
            .unwrap();
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 2);
        assert_eq!(traces(&playhead), vec!["1"]);
    }

    #[test]
    fn prev_frame_inside_frame_script_is_queued() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(1, |ctx| {
                ctx.prev_frame();
                ctx.trace(format!("{}", ctx.raw_current_frame()));
            })
            .unwrap();
        playhead.goto_and_play(2, None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 1);
        assert_eq!(traces(&playhead), vec!["2"]);
    }

    #[test]
    fn add_frame_script_is_zero_based_and_overwrites() {
        let mut playhead = player(2);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("old"))
            .unwrap();
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("new"))
            .unwrap();
        playhead
            .add_frame_script_fn(1, |ctx| ctx.trace("second"))
            .unwrap();
        playhead.tick();
        playhead.tick();
        assert_eq!(traces(&playhead), vec!["new", "second"]);
    }

    #[test]
    fn remove_frame_script_clears_registration() {
        let mut playhead = player(1);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.trace("not run"))
            .unwrap();
        assert!(playhead.remove_frame_script(0).unwrap());
        assert!(!playhead.remove_frame_script(0).unwrap());
        playhead.tick();
        assert_eq!(count_kind(&playhead, PlayheadEventKind::FrameScript), 0);
        assert!(traces(&playhead).is_empty());
    }

    #[test]
    fn child_placement_is_depth_sorted() {
        let mut playhead = player_with_specs(vec![FrameSpec::new()
            .place(20, 2, None)
            .place(10, 1, None)]);
        playhead.tick();
        let children = playhead.children();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].depth, 1);
        assert_eq!(children[0].symbol, 10);
        assert_eq!(children[1].depth, 2);
        assert_eq!(children[1].symbol, 20);
        let placed: Vec<Depth> = playhead
            .events()
            .iter()
            .filter(|event| event.kind == PlayheadEventKind::ChildPlaced)
            .map(|event| {
                playhead
                    .children()
                    .into_iter()
                    .find(|child| child.id == event.child.unwrap())
                    .unwrap()
                    .depth
            })
            .collect();
        assert_eq!(placed, vec![1, 2]);
    }

    #[test]
    fn child_remove_and_replace_lifecycle() {
        let mut playhead = player_with_specs(vec![
            FrameSpec::new()
                .place(10, 1, Some("a"))
                .place(20, 2, None),
            FrameSpec::new()
                .remove(1)
                .place(11, 1, Some("b"))
                .place(30, 3, None),
        ]);
        playhead.tick();
        let old = playhead.child_at_depth(1).unwrap().id;
        playhead.drain_events();
        playhead.tick();
        assert_eq!(playhead.child_at_depth(1).unwrap().symbol, 11);
        assert_eq!(playhead.child_at_depth(2).unwrap().symbol, 20);
        assert_eq!(playhead.child_at_depth(3).unwrap().symbol, 30);
        let events: Vec<PlayheadEventKind> = playhead
            .events()
            .iter()
            .map(|event| event.kind)
            .filter(|kind| {
                matches!(kind, PlayheadEventKind::ChildRemoved | PlayheadEventKind::ChildPlaced)
            })
            .collect();
        assert_eq!(
            events,
            vec![
                PlayheadEventKind::ChildRemoved,
                PlayheadEventKind::ChildPlaced,
                PlayheadEventKind::ChildPlaced,
            ]
        );
        assert!(playhead
            .events()
            .iter()
            .any(|event| event.kind == PlayheadEventKind::ChildRemoved && event.child == Some(old)));
    }

    #[test]
    fn instance_name_slot_persists_for_reused_child() {
        let mut playhead = player_with_specs(vec![
            FrameSpec::new().place(10, 1, Some("hero")),
            FrameSpec::new(),
            FrameSpec::new().place(10, 1, Some("hero")),
        ]);
        playhead.tick();
        let id = playhead.child_at_depth(1).unwrap().id;
        assert_eq!(playhead.name_slot("hero"), Some(id));
        playhead.tick();
        assert_eq!(playhead.child_at_depth(1).unwrap().id, id);
        assert_eq!(playhead.name_slot("hero"), Some(id));
        playhead.tick();
        assert_eq!(playhead.child_at_depth(1).unwrap().id, id);
        assert_eq!(playhead.child_by_name("hero").unwrap().id, id);
    }

    #[test]
    fn instance_name_slot_cleared_on_remove() {
        let mut playhead = player_with_specs(vec![
            FrameSpec::new().place(10, 1, Some("hero")),
            FrameSpec::new().remove(1),
        ]);
        playhead.tick();
        let id = playhead.name_slot("hero").unwrap();
        playhead.tick();
        assert_eq!(playhead.name_slot("hero"), None);
        assert!(playhead.child_by_name("hero").is_none());
        assert!(playhead.children().iter().all(|child| child.id != id));
    }

    #[test]
    fn goto_reuses_child_identity_and_name_slot() {
        let mut playhead = player_with_specs(vec![
            FrameSpec::new().place(10, 1, Some("hero")),
            FrameSpec::new().place(11, 2, None),
            FrameSpec::new().place(30, 3, None),
        ]);
        playhead.tick();
        let id = playhead.child_at_depth(1).unwrap().id;
        playhead.tick();
        playhead.tick();
        playhead.goto_and_stop(1, None).unwrap();
        assert_eq!(playhead.child_at_depth(1).unwrap().id, id);
        assert_eq!(playhead.name_slot("hero"), Some(id));
        assert!(playhead.child_at_depth(2).is_none());
        assert!(playhead.child_at_depth(3).is_none());
    }

    #[test]
    fn goto_removes_children_placed_after_target() {
        let mut playhead = player_with_specs(vec![
            FrameSpec::new().place(10, 1, None),
            FrameSpec::new().place(11, 2, None),
        ]);
        playhead.tick();
        playhead.tick();
        assert!(playhead.child_at_depth(2).is_some());
        playhead.goto_and_stop(1, None).unwrap();
        assert!(playhead.child_at_depth(2).is_none());
        assert!(playhead.child_at_depth(1).is_some());
    }

    #[test]
    fn duplicate_instance_name_uses_greatest_depth() {
        let mut playhead = player_with_specs(vec![FrameSpec::new()
            .place(10, 1, Some("dup"))
            .place(11, 2, Some("dup"))]);
        playhead.tick();
        let child = playhead.child_by_name("dup").unwrap();
        assert_eq!(child.depth, 2);
        assert_eq!(playhead.name_slot("dup"), Some(child.id));
    }

    #[test]
    fn frame_added_events_cover_advance_goto_and_noop_goto() {
        let mut playhead = player(3);
        playhead.tick();
        playhead.drain_events();
        playhead.tick();
        playhead.goto_and_stop(3, None).unwrap();
        playhead.goto_and_stop(3, None).unwrap();
        let frames: Vec<FrameNumber> = playhead
            .events()
            .iter()
            .filter(|event| event.kind == PlayheadEventKind::FrameAdded)
            .map(|event| event.frame)
            .collect();
        assert_eq!(frames, vec![2, 3, 3]);
    }

    #[test]
    fn stop_then_play_and_goto_resumes_advance() {
        let mut playhead = player(3);
        playhead
            .add_frame_script_fn(0, |ctx| ctx.stop())
            .unwrap();
        playhead.tick();
        assert!(!playhead.playing());
        playhead.play();
        playhead.goto_and_play(2, None).unwrap();
        assert_eq!(playhead.raw_current_frame(), 2);
        playhead.tick();
        assert_eq!(playhead.raw_current_frame(), 3);
    }

    #[test]
    fn frame_script_trace_and_stop_actions_keep_order() {
        let mut playhead = player(2);
        playhead
            .add_frame_script_fn(0, |ctx| {
                ctx.trace("before");
                ctx.stop();
                ctx.trace("after");
            })
            .unwrap();
        playhead.tick();
        assert_eq!(traces(&playhead), vec!["before", "after"]);
        let kinds: Vec<PlayheadEventKind> = playhead
            .events()
            .iter()
            .map(|event| event.kind)
            .filter(|kind| {
                matches!(kind, PlayheadEventKind::Trace | PlayheadEventKind::Stop)
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                PlayheadEventKind::Trace,
                PlayheadEventKind::Stop,
                PlayheadEventKind::Trace,
            ]
        );
    }

    #[test]
    fn invalid_script_frame_indices_return_errors() {
        let mut playhead = player(1);
        assert!(matches!(
            playhead.add_frame_script_fn(u32::MAX, |_| {}),
            Err(PlayheadError::InvalidScriptFrame(_))
        ));
        assert!(matches!(
            playhead.remove_frame_script(u32::MAX),
            Err(PlayheadError::InvalidScriptFrame(_))
        ));
    }
}
