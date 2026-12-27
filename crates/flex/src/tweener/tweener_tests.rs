//! Tweener 引擎行为测试：线性/缓动推进、延迟、重复、回调、暂停恢复、
//! 覆盖、caller、特殊属性与拆分器、帧模式。

use super::properties::*;
use super::tween::TweenObject;
use super::{TweenProps, Tweener, VERSION};
use std::cell::RefCell;
use std::rc::Rc;

fn target(values: &[(&str, f64)]) -> super::TweenTargetRef {
    let obj: super::TweenTargetRef = Rc::new(RefCell::new(
        values
            .iter()
            .fold(TweenObject::new(), |obj, (k, v)| obj.with(k, *v)),
    ));
    obj
}

fn get(obj: &super::TweenTargetRef, name: &str) -> f64 {
    obj.borrow().get_property(name).unwrap()
}

#[test]
fn version_and_linear_progress() {
    assert_eq!(VERSION, "AS3 1.31.74");
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    assert!(engine.add_tween(
        obj.clone(),
        TweenProps::new().time(1.0).to("x", 100.0),
    ));
    engine.update_time(500.0);
    assert_eq!(get(&obj, "x"), 50.0);
    engine.update_time(500.0);
    assert_eq!(get(&obj, "x"), 100.0);
    assert!(!engine.is_tweening(&obj, Some("x")));
    assert_eq!(engine.get_tween_count(&obj, None), 0);
}

#[test]
fn ease_in_quad_progress() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    engine.add_tween(
        obj.clone(),
        TweenProps::new().time(1.0).transition("easeInQuad").to("x", 100.0),
    );
    engine.update_time(500.0);
    assert_eq!(get(&obj, "x"), 25.0);
}

#[test]
fn delay_and_count_repeat() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    let completions = Rc::new(RefCell::new(0));
    let completions2 = Rc::clone(&completions);
    engine.add_tween(
        obj.clone(),
        TweenProps {
            time: 1.0,
            delay: 1.0,
            count: 2,
            on_complete: Some(Box::new(move |_params| *completions2.borrow_mut() += 1)),
            values: vec![("x".into(), 10.0)],
            ..Default::default()
        },
    );
    engine.update_time(999.0);
    assert_eq!(get(&obj, "x"), 0.0); // 延迟未到
    engine.update_time(1001.0);
    assert_eq!(get(&obj, "x"), 10.0);
    assert_eq!(*completions.borrow(), 1);
    assert!(engine.is_tweening(&obj, Some("x"))); // 第二轮
    engine.update_time(1000.0);
    assert_eq!(*completions.borrow(), 2);
    assert!(!engine.is_tweening(&obj, Some("x")));
}

#[test]
fn on_start_and_on_update_callbacks() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    let log = Rc::new(RefCell::new(Vec::new()));
    let log2 = Rc::clone(&log);
    let log3 = Rc::clone(&log);
    engine.add_tween(
        obj.clone(),
        TweenProps {
            time: 1.0,
            on_start: Some(Box::new(move |p| log2.borrow_mut().push(("start".into(), p.to_vec())))),
            on_start_params: vec![7.0],
            on_update: Some(Box::new(move |p| log3.borrow_mut().push(("update".into(), p.to_vec())))),
            on_update_params: vec![9.0],
            values: vec![("x".into(), 10.0)],
            ..Default::default()
        },
    );
    engine.update_time(100.0);
    assert_eq!(log.borrow().as_slice(), [("start".to_string(), vec![7.0]), ("update".to_string(), vec![9.0])]);
}

#[test]
fn pause_and_resume_shifts_window() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    engine.add_tween(obj.clone(), TweenProps::new().time(1.0).to("x", 100.0));
    engine.update_time(200.0);
    engine.pause_tweens(&obj, None);
    engine.update_time(5000.0); // 暂停期间不推进
    assert_eq!(get(&obj, "x"), 20.0);
    engine.resume_tweens(&obj, None);
    engine.update_time(300.0);
    assert_eq!(get(&obj, "x"), 50.0);
}

#[test]
fn overwrite_triggers_callback() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    let overwritten = Rc::new(RefCell::new(0));
    let overwritten2 = Rc::clone(&overwritten);
    engine.add_tween(
        obj.clone(),
        TweenProps {
            time: 1.0,
            on_overwrite: Some(Box::new(move |_p| *overwritten2.borrow_mut() += 1)),
            values: vec![("x".into(), 100.0)],
            ..Default::default()
        },
    );
    engine.add_tween(obj.clone(), TweenProps::new().time(1.0).to("x", 50.0));
    assert_eq!(*overwritten.borrow(), 1);
    assert_eq!(engine.get_tween_count(&obj, Some("x")), 1);
    engine.update_time(1000.0);
    assert_eq!(get(&obj, "x"), 50.0);
}

#[test]
fn add_caller_fires_after_delay() {
    let mut engine = Tweener::new();
    let obj = target(&[]);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let calls2 = Rc::clone(&calls);
    engine.add_caller(
        obj.clone(),
        0.5,
        2,
        0,
        false,
        Box::new(move |params| calls2.borrow_mut().push(params.to_vec())),
        vec![42.0],
    );
    engine.update_time(499.0);
    assert!(calls.borrow().is_empty());
    engine.update_time(1.0);
    assert_eq!(calls.borrow().as_slice(), [vec![42.0]]);
    engine.update_time(500.0);
    assert_eq!(calls.borrow().len(), 2);
}

#[test]
fn use_frames_mode() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    engine.add_tween(
        obj.clone(),
        TweenProps {
            time: 10.0,
            use_frames: true,
            wait_frames: 2,
            values: vec![("x".into(), 100.0)],
            ..Default::default()
        },
    );
    engine.update_frame();
    engine.update_frame();
    assert_eq!(get(&obj, "x"), 0.0); // 等待帧未到
    for _ in 0..5 {
        engine.update_frame();
    }
    assert_eq!(get(&obj, "x"), 50.0);
}

#[test]
fn auto_alpha_special_property() {
    let mut engine = Tweener::new();
    super::properties::init_all(&mut engine);
    let state = Rc::new(RefCell::new(DisplayState::new()));
    let state_ref: super::TweenTargetRef = state.clone();
    engine.add_tween(
        state_ref.clone(),
        TweenProps::new().time(1.0).to("autoAlpha", 0.0),
    );
    engine.update_time(1000.0);
    let state = state.borrow();
    assert_eq!(state.alpha, 0.0);
    assert!(!state.visible);
}

#[test]
fn scale_splitter_expands_to_xy() {
    let mut engine = Tweener::new();
    super::properties::init_all(&mut engine);
    let state = Rc::new(RefCell::new(DisplayState::new()));
    let state_ref: super::TweenTargetRef = state.clone();
    engine.add_tween(state_ref.clone(), TweenProps::new().time(1.0).to("scale", 2.0));
    assert_eq!(engine.get_tween_count(&state_ref, None), 2);
    engine.update_time(1000.0);
    let state = state.borrow();
    assert_eq!(state.scale_x, 2.0);
    assert_eq!(state.scale_y, 2.0);
}

#[test]
fn color_special_property_tints() {
    let mut engine = Tweener::new();
    super::properties::init_all(&mut engine);
    let obj = Rc::new(RefCell::new(ColoredObject::new()));
    let obj_ref: super::TweenTargetRef = obj.clone();
    engine.add_tween(obj_ref.clone(), TweenProps::new().time(1.0).to("color", 0xFF6600 as f64));
    engine.update_time(1000.0);
    let obj = obj.borrow();
    assert_eq!(obj.transform.red_multiplier, 0.0);
    assert_eq!(obj.transform.red_offset, 255.0);
    assert_eq!(obj.transform.green_offset, 102.0);
}

#[test]
fn unknown_transition_is_an_error() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0)]);
    assert!(!engine.add_tween(
        obj,
        TweenProps::new().transition("noSuchEase").to("x", 1.0),
    ));
    assert_eq!(engine.errors().len(), 1);
}

#[test]
fn remove_tweens_and_by_time() {
    let mut engine = Tweener::new();
    let obj = target(&[("x", 0.0), ("y", 0.0)]);
    engine.add_tween(obj.clone(), TweenProps::new().time(1.0).to("x", 1.0).to("y", 1.0));
    engine.remove_tweens(&obj, Some(&["x"]));
    assert_eq!(engine.get_tween_count(&obj, None), 1);
    engine.remove_tweens_by_time(0.0, 500.0, None);
    // y 的时间窗 [0, 1000] 与 [0, 500] 重叠 → 被移除
    assert_eq!(engine.get_tween_count(&obj, None), 0);
}

#[test]
fn hue_matrix_preserves_identity_at_zero() {
    let m = super::properties::color_shortcuts::hue_matrix(0.0);
    assert!((m[0][0] - 1.0).abs() < 1e-9);
    assert!((m[1][1] - 1.0).abs() < 1e-9);
    assert!((m[2][2] - 1.0).abs() < 1e-9);
}

#[test]
fn filter_property_names() {
    assert_eq!(super::properties::filter_shortcuts::property_name(FilterKind::Blur, "blurX"), "Blur_blurX");
    assert_eq!(
        super::properties::filter_shortcuts::parse_property("Glow_color_r"),
        Some((FilterKind::Glow, "color_r".to_string()))
    );
    assert_eq!(super::properties::filter_shortcuts::parse_property("Nope_x"), None);
}
#[test]
fn delay_boundary_keeps_start_value() {
    let mut engine = Tweener::new();
    let lamp = target(&[("alpha", 1.0)]);
    engine.add_tween(
        lamp.clone(),
        TweenProps {
            time: 0.5,
            delay: 1.0,
            values: vec![("alpha".into(), 0.2)],
            ..Default::default()
        },
    );
    engine.update_time(500.0);
    assert_eq!(get(&lamp, "alpha"), 1.0);
    engine.update_time(500.0);
    assert_eq!(get(&lamp, "alpha"), 1.0, "at exact delay boundary, value should still be start");
    engine.update_time(250.0);
    assert!((get(&lamp, "alpha") - 0.6).abs() < 1e-9);
}
