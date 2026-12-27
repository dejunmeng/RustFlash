//! Tweener 演示：运行 `cargo run -p rustflash-flex --example tweener_demo`
//! 依次演示：缓动补间（x/y/alpha/rotation）、延迟 + 重复计数、
//! `addCaller` 延迟回调、特殊属性 `autoAlpha`、贝塞尔曲线修改器。

use rustflash_flex::tweener::properties::{
    init_all, BezierModifier, DisplayState,
};
use rustflash_flex::tweener::{
    TweenObject, TweenProps, Tweener, TweenTarget,
};
use std::cell::RefCell;
use std::rc::Rc;

fn target(values: &[(&str, f64)]) -> Rc<RefCell<TweenObject>> {
    Rc::new(RefCell::new(
        values
            .iter()
            .fold(TweenObject::new(), |obj, (k, v)| obj.with(k, *v)),
    ))
}

fn main() {
    println!("Tweener {} 演示", rustflash_flex::tweener::VERSION);
    println!("内置过渡数：{}", rustflash_flex::tweener::equations::builtin_transitions().len());
    println!();

    // 1) 缓动补间：小球在 1.5 秒内从 (0, 0) 移动到 (300, 120)，
    //    同时旋转 360° 并淡入；easeInOutBack 带轻微过冲。
    let mut engine = Tweener::new();
    let ball = target(&[("x", 0.0), ("y", 0.0), ("alpha", 0.0), ("rotation", 0.0)]);
    let ball_ref: rustflash_flex::tweener::TweenTargetRef = ball.clone();
    engine.add_tween(
        ball_ref.clone(),
        TweenProps::new()
            .time(1.5)
            .transition("easeInOutBack")
            .to("x", 300.0)
            .to("y", 120.0)
            .to("alpha", 1.0)
            .to("rotation", 360.0),
    );
    println!("1) easeInOutBack 补间 x/y/alpha/rotation（每 250ms）：");
    for _ in 0..6 {
        engine.update_time(250.0);
        let b = ball.borrow();
        println!(
            "   t={:4.0}ms  x={:7.2}  y={:7.2}  alpha={:5.3}  rotation={:7.2}",
            engine.current_time(),
            b.get_property("x").unwrap(),
            b.get_property("y").unwrap(),
            b.get_property("alpha").unwrap(),
            b.get_property("rotation").unwrap(),
        );
    }
    assert_eq!(engine.get_tween_count(&ball_ref, None), 0);
    println!();

    // 2) 延迟 + 重复：1 秒后开始、播放 2 次的闪烁。
    let mut engine = Tweener::new();
    let lamp = target(&[("alpha", 1.0)]);
    let lamp_ref: rustflash_flex::tweener::TweenTargetRef = lamp.clone();
    let completions = Rc::new(RefCell::new(0));
    let completions2 = Rc::clone(&completions);
    engine.add_tween(
        lamp_ref.clone(),
        TweenProps {
            time: 0.5,
            delay: 1.0,
            count: 2,
            on_complete: Some(Box::new(move |_p| *completions2.borrow_mut() += 1)),
            values: vec![("alpha".into(), 0.2)],
            ..Default::default()
        },
    );
    for _ in 0..4 {
        engine.update_time(500.0);
        println!(
            "2) 延迟 1s + count=2：t={:4.0}ms  alpha={:5.3}  完成次数={}",
            engine.current_time(),
            lamp.borrow().get_property("alpha").unwrap(),
            completions.borrow()
        );
    }
    println!();

    // 3) addCaller：0.5 秒后回调一次。
    let mut engine = Tweener::new();
    let dummy = target(&[]);
    engine.add_caller(
        dummy,
        0.5,
        1,
        0,
        false,
        Box::new(|params| println!("3) addCaller 触发，params={:?}", params)),
        vec![42.0],
    );
    engine.update_time(500.0);
    println!();

    // 4) 特殊属性 autoAlpha：淡出时自动隐藏。
    let mut engine = Tweener::new();
    init_all(&mut engine);
    let state = Rc::new(RefCell::new(DisplayState::new()));
    let state_ref: rustflash_flex::tweener::TweenTargetRef = state.clone();
    engine.add_tween(
        state_ref,
        TweenProps::new().time(1.0).transition("easeInOutSine").to("autoAlpha", 0.0),
    );
    engine.update_time(1000.0);
    let state = state.borrow();
    println!(
        "4) autoAlpha → 0：alpha={} visible={}（应为 0 / false）",
        state.alpha, state.visible
    );
    println!();

    // 5) 贝塞尔曲线修改器：沿三次贝塞尔曲线采样位置。
    let curve = BezierModifier::new(vec![(0.0, 0.0), (0.0, 100.0), (100.0, 100.0), (100.0, 0.0)]);
    println!("5) 贝塞尔曲线 (0,0) → (100,0)，控制点 (0,100)/(100,100)：");
    for i in 0..=4 {
        let (x, y) = curve.position_at(i as f64 / 4.0);
        println!("   t={:.2}  ({x:.2}, {y:.2})", i as f64 / 4.0);
    }
    println!("\n演示完成。");
}