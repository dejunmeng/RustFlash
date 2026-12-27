//! MX 最小核心组件层（非 AVM2，直接基于 core::Tree/Component/UiRoot）。

pub mod containers;
pub mod controls;
pub mod core;

pub use containers::{Canvas, ControlBar, FlexBox, Form, FormItem, HBox, Panel, Tile, TitleWindow, VBox, ViewStack};
pub use controls::{Button, Chart, CheckBox, ColorPicker, ComboBox, DataGrid, Image, Label, Legend, List, NumericStepper, RadioButton, Spacer, Text, TextInput, ToggleButtonBar, VRule};
pub use core::{Application, Container, UIComponent};

use crate::core::{ClassRegistry, Component};

/// 向 ClassRegistry 注册首批 mx 组件（MXML 标签 / ClassReference 名）。
pub fn register_mx(reg: &mut ClassRegistry) {
    reg.register("mx.core.UIComponent", || Box::new(UIComponent::new()));
    reg.register("mx.core.Container", || {
        Box::new(Container::new(
            crate::core::BoxDirection::Vertical,
            "mx.core.Container",
        ))
    });
    reg.register("mx.core.Application", || {
        Box::new(Application::new(0.0, 0.0))
    });
    reg.register("mx.controls.Label", || Box::new(Label::new("")));
    reg.register("mx.controls.TextInput", || Box::new(TextInput::new(false)));
    reg.register("mx.controls.TextArea", || Box::new(TextInput::new(true)));
    reg.register("mx.controls.Image", || Box::new(Image::new()));
    reg.register("mx.controls.Spacer", || Box::new(Spacer));
    reg.register("mx.containers.Form", || Box::new(Form));
    reg.register("mx.containers.FormItem", || Box::new(FormItem::new()));
    reg.register("mx.containers.Box", || Box::new(FlexBox { direction: crate::core::BoxDirection::Vertical }));
    reg.register("mx.containers.TitleWindow", || Box::new(TitleWindow::new()));
    reg.register("mx.containers.ControlBar", || Box::new(ControlBar { horizontal: true }));
    reg.register("mx.containers.ApplicationControlBar", || Box::new(ControlBar { horizontal: false }));
    reg.register("mx.containers.ViewStack", || Box::new(ViewStack { selected_index: 0 }));
    reg.register("mx.controls.Button", || Box::new(Button::new("")));
    reg.register("mx.containers.Canvas", || Box::new(Canvas::new()));
    reg.register("mx.containers.VBox", || Box::new(VBox::new()));
    reg.register("mx.containers.HBox", || Box::new(HBox::new()));
    reg.register("mx.containers.Panel", || Box::new(Panel::default()));
    reg.register("mx.controls.CheckBox", || Box::new(CheckBox::new("")));
    reg.register("mx.controls.RadioButton", || Box::new(RadioButton::new("")));
    reg.register("mx.controls.NumericStepper", || Box::new(NumericStepper::default()));
    reg.register("mx.controls.ComboBox", || Box::new(ComboBox::new()));
    reg.register("mx.controls.ColorPicker", || Box::new(ColorPicker::default()));
    reg.register("mx.controls.ToggleButtonBar", || Box::new(ToggleButtonBar::new()));
    reg.register("mx.controls.Text", || Box::new(Text::new("")));
    reg.register("mx.controls.VRule", || Box::new(VRule));
    reg.register("mx.controls.List", || Box::new(List::new()));
    reg.register("mx.controls.DataGrid", || Box::new(DataGrid::new()));
    reg.register("mx.charts.LineChart", || Box::new(Chart::new("mx.charts.LineChart")));
    reg.register("mx.charts.ColumnChart", || Box::new(Chart::new("mx.charts.ColumnChart")));
    reg.register("mx.charts.PieChart", || Box::new(Chart::new("mx.charts.PieChart")));
    reg.register("mx.charts.CartesianChart", || Box::new(Chart::new("mx.charts.CartesianChart")));
    reg.register("mx.charts.Legend", || Box::new(Legend::default()));
    reg.register("mx.containers.Tile", || Box::new(Tile::new()));

}

/// 按类名创建组件（未注册返回 None）。
pub fn create_mx(name: &str) -> Option<Box<dyn Component>> {
    match name {
        "mx.core.UIComponent" => Some(Box::new(UIComponent::new())),
        "mx.core.Container" => Some(Box::new(Container::new(
            crate::core::BoxDirection::Vertical,
            "mx.core.Container",
        ))),
        "mx.core.Application" => Some(Box::new(Application::new(0.0, 0.0))),
        "mx.controls.Label" => Some(Box::new(Label::new(""))),
        "mx.controls.TextInput" => Some(Box::new(TextInput::new(false))),
        "mx.controls.TextArea" => Some(Box::new(TextInput::new(true))),
        "mx.controls.Image" => Some(Box::new(Image::new())),
        "mx.controls.Spacer" => Some(Box::new(Spacer)),
        "mx.containers.Form" => Some(Box::new(Form)),
        "mx.containers.FormItem" => Some(Box::new(FormItem::new())),
        "mx.containers.Box" => Some(Box::new(FlexBox { direction: crate::core::BoxDirection::Vertical })),
        "mx.containers.TitleWindow" => Some(Box::new(TitleWindow::new())),
        "mx.containers.ControlBar" => Some(Box::new(ControlBar { horizontal: true })),
        "mx.containers.ApplicationControlBar" => Some(Box::new(ControlBar { horizontal: false })),
        "mx.containers.ViewStack" => Some(Box::new(ViewStack { selected_index: 0 })),
        "mx.controls.Button" => Some(Box::new(Button::new(""))),
        "mx.containers.Canvas" => Some(Box::new(Canvas::new())),
        "mx.containers.VBox" => Some(Box::new(VBox::new())),
        "mx.containers.HBox" => Some(Box::new(HBox::new())),
        "mx.containers.Panel" => Some(Box::new(Panel::default())),
        "mx.controls.CheckBox" => Some(Box::new(CheckBox::new(""))),
        "mx.controls.RadioButton" => Some(Box::new(RadioButton::new(""))),
        "mx.controls.NumericStepper" => Some(Box::new(NumericStepper::default())),
        "mx.controls.ComboBox" => Some(Box::new(ComboBox::new())),
        "mx.controls.ColorPicker" => Some(Box::new(ColorPicker::default())),
        "mx.controls.ToggleButtonBar" => Some(Box::new(ToggleButtonBar::new())),
        "mx.controls.Text" => Some(Box::new(Text::new(""))),
        "mx.controls.VRule" => Some(Box::new(VRule)),
        "mx.controls.List" => Some(Box::new(List::new())),
        "mx.controls.DataGrid" => Some(Box::new(DataGrid::new())),
        "mx.charts.LineChart" => Some(Box::new(Chart::new("mx.charts.LineChart"))),
        "mx.charts.ColumnChart" => Some(Box::new(Chart::new("mx.charts.ColumnChart"))),
        "mx.charts.PieChart" => Some(Box::new(Chart::new("mx.charts.PieChart"))),
        "mx.charts.CartesianChart" => Some(Box::new(Chart::new("mx.charts.CartesianChart"))),
        "mx.charts.Legend" => Some(Box::new(Legend::default())),
        "mx.containers.Tile" => Some(Box::new(Tile::new())),

        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Event, EventKind, Size, UiRoot};

    #[test]
    fn label_measures_text() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(Some(Box::new(Label::new("Hello").font_size(12.0))), None);
        root.validate();
        let m = root.tree.node(id).measured;
        // SimpleFontMetrics: advance 0.55em, line height 1.2em
        assert!((m.w - 5.0 * 12.0 * 0.55).abs() < 1e-3, "w={}", m.w);
        assert!((m.h - 12.0 * 1.2).abs() < 1e-3, "h={}", m.h);
        assert_eq!(root.tree.node(id).text, "Hello");
        assert_eq!(root.tree.node(id).actual, m);
    }

    #[test]
    fn vbox_lays_out_children_vertically() {
        let mut root = UiRoot::new(300.0, 200.0);
        let vb = root.mount(Some(Box::new(VBox::new())), None);
        root.tree.node_mut(vb).explicit = Size::new(200.0, 150.0);
        let a = root.mount(Some(Box::new(Label::new("AAAA").font_size(10.0))), Some(vb));
        let b = root.mount(Some(Box::new(Label::new("BB").font_size(10.0))), Some(vb));
        let c = root.mount(Some(Box::new(Label::new("CCCCCC").font_size(10.0))), Some(vb));
        root.validate();

        let h_a = 10.0 * 1.2;
        let gap = 6.0;
        assert_eq!(root.tree.node(vb).actual, Size::new(200.0, 150.0));
        assert_eq!(root.tree.node(a).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (0.0, h_a + gap));
        assert_eq!(root.tree.node(c).pos, (0.0, 2.0 * (h_a + gap)));
        // VBox 测量高度 = 3*12 + 2*6 = 48
        assert!((root.tree.node(vb).measured.h - 48.0).abs() < 1e-3);
        let _ = c;
    }

    #[test]
    fn button_click_dispatches_event() {
        let mut root = UiRoot::new(300.0, 200.0);
        let app = root.mount(Some(Box::new(Application::new(300.0, 200.0))), None);
        let id = root.mount(Some(Box::new(Button::new("Submit"))), Some(app));
        root.tree.node_mut(id).pos = (10.0, 10.0);
        root.tree.node_mut(id).explicit = Size::new(80.0, 30.0);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(80.0, 30.0));

        let hit = root.pointer_up(5.0, 5.0);
        assert_eq!(hit, Some(id));
        let btn = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Button>())
            .expect("Button component");
        assert_eq!(btn.clicks(), 1);

        // 直接事件派发也生效
        root.dispatch(Event::with_target(EventKind::Click, id));
        root.flush_events();
        let btn = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Button>())
            .unwrap();
        assert_eq!(btn.clicks(), 2);

        // 命中区域外不触发
        root.pointer_up(200.0, 150.0);
        let btn = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Button>())
            .unwrap();
        assert_eq!(btn.clicks(), 2);
    }

    #[test]
    fn registry_and_factory_cover_first_batch() {
        let mut reg = crate::core::ClassRegistry::new();
        register_mx(&mut reg);
        for name in [
            "mx.core.UIComponent",
            "mx.core.Container",
            "mx.core.Application",
            "mx.controls.Label",
            "mx.controls.Button",
            "mx.containers.Canvas",
            "mx.containers.VBox",
            "mx.containers.HBox",
            "mx.containers.Panel",
        ] {
            assert!(reg.contains(name), "missing {name}");
            let c = create_mx(name).expect(name);
            assert_eq!(c.class_name(), name);
            assert!(reg.create(name).is_some());
        }
        assert!(create_mx("mx.controls.Nope").is_none());
    }

    #[test]
    fn application_root_vertical_layout() {
        let mut root = UiRoot::new(200.0, 120.0);
        let app = root.mount(
            Some(Box::new(Application::new(200.0, 120.0))),
            None,
        );
        let p = root.mount(Some(Box::new(Panel::new("Title"))), Some(app));
        root.tree.node_mut(p).percent.w = 100.0;
        let btn = root.mount(Some(Box::new(Button::new("OK"))), Some(app));
        root.tree.node_mut(btn).explicit = Size::new(80.0, 30.0);
        root.validate();
        // 应用根高度 = 窗口高度，Panel 在顶部，Button 在其下方（gap=6）
        assert_eq!(root.tree.node(app).actual, Size::new(200.0, 120.0));
        let panel_pos = root.tree.node(p).pos;
        assert_eq!(panel_pos, (0.0, 0.0));
        assert_eq!(root.tree.node(p).actual.w, 200.0);
        let panel_h = root.tree.node(p).actual.h;
        assert_eq!(root.tree.node(btn).pos, (0.0, panel_h + 6.0));
        assert_eq!(root.tree.node(btn).actual, Size::new(80.0, 30.0));
    }
    #[test]
    fn selection_controls_list_grid_and_tile() {
        let mut root = UiRoot::new(300.0, 200.0);
        let app = root.mount(Some(Box::new(Application::new(300.0, 200.0))), None);
        let cb = root.mount(Some(Box::new(CheckBox::new("Accept"))), Some(app));
        let combo = root.mount(Some(Box::new(ComboBox { items: vec!["A".into(), "B".into()], ..ComboBox::new() })), Some(app));
        let list = root.mount(Some(Box::new(List { items: vec!["x".into(), "y".into()], ..List::new() })), Some(app));
        let grid = root.mount(Some(Box::new(DataGrid {
            columns: vec!["N".into()], rows: vec![vec!["1".into()], vec!["2".into()]], ..DataGrid::new()
        })), Some(app));
        let tile = root.mount(Some(Box::new(Tile::new())), Some(app));
        let a = root.mount(Some(Box::new(Label::new("aaaa"))), Some(tile));
        let b = root.mount(Some(Box::new(Label::new("bb"))), Some(tile));
        let c = root.mount(Some(Box::new(Label::new("cccc"))), Some(tile));
        root.validate();
        for id in [cb, combo, list, grid] {
            root.dispatch(Event::with_target(EventKind::Click, id));
        }
        root.flush_events();
        assert!(root.component(cb).unwrap().as_any().unwrap().downcast_ref::<CheckBox>().unwrap().selected);
        assert_eq!(root.component(combo).unwrap().as_any().unwrap().downcast_ref::<ComboBox>().unwrap().selected_index, 1);
        assert_eq!(root.component(list).unwrap().as_any().unwrap().downcast_ref::<List>().unwrap().selected_index, Some(0));
        assert_eq!(root.component(grid).unwrap().as_any().unwrap().downcast_ref::<DataGrid>().unwrap().selected_row, Some(0));
        let pa = root.tree.node(a).pos;
        let pb = root.tree.node(b).pos;
        let pc = root.tree.node(c).pos;
        assert_eq!(pa, (0.0, 0.0));
        assert!(pb.0 > 0.0 && pb.1 == 0.0);
        assert_eq!(pc.0, 0.0);
        assert!(pc.1 > 0.0);
    }
}
