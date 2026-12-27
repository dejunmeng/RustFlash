//! 第11批（events / iconLoaderClasses / area）单测。

use super::*;
use crate::core::{ClassRegistry, Size, UiRoot};
use crate::flexlib::events::{ImageMapEvent, SuperTabEvent, TabReorderEvent, WindowShadeEvent};
use crate::flexlib::controls::iconLoaderClasses::{
    IconParserFactory, IcnsParser, IcoParser, IIconParser,
};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn events_carry_fields_clone_debug_and_names() {
    let area = Area::new().with_shape("rect").with_coords("0,0,10,10").with_href("http://x").with_target("_blank");
    let e = ImageMapEvent::from_area(ImageMapEvent::SHAPE_CLICK, 2, &area);
    assert_eq!(e.kind, "shapeClick");
    assert_eq!(e.hotspot_index, 2);
    assert_eq!(e.href, "http://x");
    assert_eq!(e.link_target, "_blank");
    assert_eq!(e.item.as_ref().unwrap().coords, "0,0,10,10");
    assert!(!e.bubbles && !e.cancelable);
    assert_eq!(e.clone(), e);
    assert!(!format!("{:?}", e).is_empty());
    // Legacy 六种形状事件常量
    assert_eq!(ImageMapEvent::SHAPE_DOUBLECLICK, "shapeDoubleClick");
    assert_eq!(ImageMapEvent::SHAPE_OVER, "shapeOver");
    assert_eq!(ImageMapEvent::SHAPE_OUT, "shapeOut");
    assert_eq!(ImageMapEvent::SHAPE_DOWN, "shapeDown");
    assert_eq!(ImageMapEvent::SHAPE_UP, "shapeUp");

    let s = SuperTabEvent::new(1, "Tab A");
    assert_eq!(s.tab_index, 1);
    assert_eq!(s.tab, "Tab A");
    assert_eq!(s.clone(), s);
    assert!(!SuperTabEvent::EVENT_NAME.is_empty());

    let r = TabReorderEvent::new(0, 3);
    assert_eq!((r.from, r.to), (0, 3));
    assert_eq!(r.clone(), r);
    assert!(!TabReorderEvent::EVENT_NAME.is_empty());

    let w = WindowShadeEvent::new(true);
    assert!(w.opened);
    assert_eq!(w.clone(), w);
    assert!(!WindowShadeEvent::EVENT_NAME.is_empty());
}

#[test]
fn icon_parsers_and_factory() {
    let icns = b"icns\x00\x00\x00\x08test";
    let ico8 = [0x00u8, 0x00, 0x01, 0x00, 0x01, 0x00, 32, 48, 0, 0];
    let ico_zero = [0x00u8, 0x00, 0x01, 0x00, 0x01, 0x00, 0, 0];
    let ico_short = [0x00u8, 0x00, 0x01, 0x00];
    let unknown = [1u8, 2, 3, 4, 5, 6];

    let p_icns = IcnsParser::new();
    assert!(p_icns.supports(icns));
    assert_eq!(p_icns.parse_dimensions(icns), Some((16, 16)));
    assert!(!p_icns.supports(&ico8));
    assert_eq!(p_icns.parse_dimensions(&ico8), None);

    let p_ico = IcoParser::new();
    assert!(p_ico.supports(&ico8));
    assert_eq!(p_ico.parse_dimensions(&ico8), Some((32, 48)));
    assert_eq!(p_ico.parse_dimensions(&ico_zero), Some((256, 256)));
    assert!(!p_ico.supports(&ico_short));
    assert!(!p_ico.supports(&unknown));

    let icns_p = IconParserFactory::parser_for(icns).expect("icns parser");
    assert_eq!(icns_p.parse_dimensions(icns), Some((16, 16)));
    let ico_p = IconParserFactory::parser_for(&ico8).expect("ico parser");
    assert_eq!(ico_p.parse_dimensions(&ico8), Some((32, 48)));
    assert!(IconParserFactory::parser_for(&unknown).is_none());
    assert!(IconParserFactory::parser_for(&ico_short).is_none());
}

#[test]
fn area_min_size_and_click_count() {
    // Legacy 数据模型：单一 coords 字符串 + shape/target 五字段。
    let mut a = Area::new().with_coords("0,0,10,10").with_shape("rect");
    a.alt = "hot spot".into();
    a.href = "http://example".into();
    a.target = "_blank".into();
    assert_eq!(a.measured_size(), Size::new(10.0, 10.0));
    assert_eq!(a.class_name(), "flexlib.controls.area");
    assert_eq!(a.bounds(), Some((0.0, 0.0, 10.0, 10.0)));
    assert!(a.contains_point(5.0, 5.0) && !a.contains_point(11.0, 5.0));

    let (mut root, app) = app_root(100.0, 100.0);
    let id = root.mount(Some(Box::new(a)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(10.0, 10.0));
    assert_eq!(root.tree.node(id).text, "hot spot");
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Area>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.href, "http://example");
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Area>())
        .unwrap();
    assert_eq!(comp.clicks, 2);
}

#[test]
fn registry_covers_area() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    // 小写主名（Legacy）与历史大写别名都应可创建，类名均为小写。
    for name in ["flexlib.controls.area", "flexlib.controls.Area"] {
        assert!(reg.contains(name), "missing {name}");
        assert!(reg.create(name).is_some());
        let c = create_flexlib(name).unwrap();
        assert_eq!(c.class_name(), "flexlib.controls.area");
    }
}
