//! Slider 第3批单测：范围、位置、布局、点击/拖动。

use super::*;
use crate::core::{ClassRegistry, DirtyFlags, Size, UiRoot};
use crate::flexlib::baseClasses::SliderBase;
use crate::flexlib::controls::sliderClasses::{ExtendedSlider, SliderKind, SliderThumb};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn slider_base_range_and_value_mapping() {
    let mut sb = SliderBase::new(0.0, 100.0, 50.0);
    assert_eq!(sb.range(), 100.0);
    assert_eq!(sb.value, 50.0);
    // 夹紧
    assert!(sb.set_value(150.0));
    assert_eq!(sb.value, 100.0);
    assert!(sb.set_value(-5.0));
    assert_eq!(sb.value, 0.0);
    // value <-> position
    assert_eq!(sb.value_to_position(50.0, 200.0), 100.0);
    assert_eq!(sb.position_to_value(150.0, 200.0), 75.0);
    assert_eq!(sb.position_to_value(-20.0, 200.0), 0.0);
    assert_eq!(sb.position_to_value(999.0, 200.0), 100.0);
    // snap
    sb.snap_interval = 10.0;
    sb.set_value(43.0);
    assert_eq!(sb.value, 40.0);
    // 自定义范围
    let sb2 = SliderBase::new(-50.0, 50.0, 0.0);
    assert_eq!(sb2.range(), 100.0);
    assert_eq!(sb2.value_to_position(0.0, 100.0), 50.0);
    assert_eq!(sb2.position_to_value(0.0, 100.0), -50.0);
    // 测量
    let m = sb.measure_slider(false, 12.0);
    assert_eq!(m, Size::new(112.0, 18.0));
    let mv = sb.measure_slider(true, 12.0);
    assert_eq!(mv, Size::new(18.0, 112.0));
}

#[test]
fn hsllider_layout_places_thumb_from_value() {
    let (mut root, app) = app_root(400.0, 200.0);
    let id = root.mount(Some(Box::new(HSlider::new())), Some(app));
    root.tree.node_mut(id).explicit = Size::new(200.0, 20.0);
    {
        let c = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<HSlider>())
            .unwrap();
        c.set_value(50.0);
    }
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(200.0, 20.0));
    let thumb = root.tree.node(id).children[0];
    // track_len = 200 - 12 = 188; 50% -> 94; thumb y 居中 (20-18)/2=1
    assert_eq!(root.tree.node(thumb).pos, (94.0, 1.0));
    assert_eq!(root.tree.node(thumb).actual, Size::new(12.0, 18.0));

    // 值变化后重排
    {
        let c = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<HSlider>())
            .unwrap();
        c.set_value(100.0);
    }
    root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
    root.validate();
    assert_eq!(root.tree.node(thumb).pos, (188.0, 1.0));

    // 无父容器直接测试 valueToPosition/positionToValue
    let s = HSlider::new();
    assert_eq!(s.value_to_position(25.0, 100.0), 25.0);
    assert!((s.position_to_value(60.0, 100.0) - 60.0).abs() < 1e-3);
}

#[test]
fn vslider_layout_and_value() {
    let (mut root, app) = app_root(200.0, 400.0);
    let id = root.mount(Some(Box::new(VSlider::new())), Some(app));
    root.tree.node_mut(id).explicit = Size::new(20.0, 200.0);
    {
        let c = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<VSlider>())
            .unwrap();
        c.set_value(25.0);
    }
    root.validate();
    let thumb = root.tree.node(id).children[0];
    // track_len = 200 - 12 = 188; 25% -> 47; thumb x 居中 (20-18)/2=1
    assert_eq!(root.tree.node(thumb).pos, (1.0, 47.0));
    assert_eq!(root.tree.node(thumb).actual, Size::new(18.0, 12.0));
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<VSlider>())
        .unwrap();
    assert_eq!(comp.minimum(), 0.0);
    assert_eq!(comp.maximum(), 100.0);
    assert_eq!(comp.value(), 25.0);
}

#[test]
fn click_and_drag_update_value() {
    let (mut root, app) = app_root(400.0, 200.0);
    let id = root.mount(Some(Box::new(HSlider::new())), Some(app));
    root.tree.node_mut(id).explicit = Size::new(200.0, 20.0);
    root.validate();
    // 点击轨道中点：x=100 → raw=94, track_len=188 → value=50
    {
        let c = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<HSlider>())
            .unwrap();
        let v = c.click_at_local(100.0, 10.0, 200.0, 20.0);
        assert!((v - 50.0).abs() < 0.01, "v={v}");
        // 拖到最右端 → 100
        let v2 = c.drag_to_local(200.0, 10.0, 200.0, 20.0);
        assert_eq!(v2, 100.0);
        assert!(c.inner.dragging);
        c.release();
        assert!(!c.inner.dragging);
        // 反向拖动 -94px → 50
        let v3 = c.drag_by(-94.0, 200.0, 20.0);
        assert!((v3 - 50.0).abs() < 0.01, "v3={v3}");
        c.release();
        // tick 累计
        assert!(c.tick(16));
        assert_eq!(c.inner.tick_ms, 16);
        assert!(!c.tick(0));
    }
    // 通过事件系统点击 slider 自身：按指针位置跳转（trackClick）
    root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
    root.validate();
    let before = {
        let c = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<HSlider>())
            .unwrap();
        c.value()
    };
    // track_len = 188，x=180 → raw=174 → value ≈ 92.55
    let hit = root.pointer_up(180.0, 10.0);
    assert_eq!(hit, Some(id));
    let after = {
        let c = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<HSlider>())
            .unwrap();
        c.value()
    };
    assert!(after > before, "before={before} after={after}");
    assert!((after - 92.553).abs() < 0.5, "after={after}");
}

#[test]
fn drag_events_move_thumb_and_value() {
    use crate::core::{Event, EventKind};
    let (mut root, app) = app_root(400.0, 200.0);
    let id = root.mount(Some(Box::new(HSlider::new())), Some(app));
    root.tree.node_mut(id).explicit = Size::new(200.0, 20.0);
    root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
    root.validate();
    let thumb = root.tree.node(id).children[0];

    // 按下 thumb 中心（value=0 → thumb 中心 x=6）
    root.dispatch(Event::with_pointer(EventKind::MouseDown, id, 6.0, 10.0));
    root.flush_events();
    root.validate();
    // 拖到 x=100 → raw=94 → value ≈ 50
    root.dispatch(Event::with_pointer(EventKind::MouseMove, id, 100.0, 10.0));
    root.flush_events();
    root.validate();
    {
        let c = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<HSlider>())
            .unwrap();
        assert!((c.value() - 50.0).abs() < 0.5, "value={}", c.value());
        assert!(c.inner.dragging);
    }
    assert_eq!(root.tree.node(thumb).pos, (94.0, 1.0));

    // 抬起：结束拖动，值保持
    root.dispatch(Event::with_pointer(EventKind::MouseUp, id, 100.0, 10.0));
    root.flush_events();
    root.validate();
    {
        let c = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<HSlider>())
            .unwrap();
        assert!(!c.inner.dragging);
        assert!((c.value() - 50.0).abs() < 0.5, "value={}", c.value());
    }

    // 点击轨道（非 thumb）：直接跳到对应位置并保持拖动（allow_track_click）
    // 轨道终点 x = 6 + (200 - 12) = 194 → value = 100
    root.dispatch(Event::with_pointer(EventKind::MouseDown, id, 194.0, 10.0));
    root.flush_events();
    root.validate();
    {
        let c = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<HSlider>())
            .unwrap();
        assert!(c.value() > 99.0, "value={}", c.value());
        assert!(c.inner.dragging);
    }
}

#[test]
fn extended_slider_and_thumb_basics() {
    let mut es = ExtendedSlider::new(SliderKind::Horizontal, "x");
    es.base.minimum = 0.0;
    es.base.maximum = 10.0;
    assert!(es.set_value(5.0));
    assert_eq!(es.value(), 5.0);
    assert_eq!(es.range(), 10.0);
    assert_eq!(es.thumb_pos(100.0, 20.0), (44.0, 1.0));
    let mut th = SliderThumb::horizontal();
    assert_eq!(th.width, 12.0);
    th.tick();
    assert_eq!(th.ticks, 1);
    let tv = SliderThumb::vertical();
    assert_eq!((tv.width, tv.height), (18.0, 12.0));
}

#[test]
fn registry_covers_slider_batch() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.baseClasses.SliderBase",
        "flexlib.controls.HSlider",
        "flexlib.controls.VSlider",
        "flexlib.controls.sliderClasses.ExtendedSlider",
        "flexlib.controls.sliderClasses.SliderThumb",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
