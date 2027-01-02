//! MX 最小核心组件层（非 AVM2，直接基于 core::Tree/Component/UiRoot）。

pub mod charts;
pub mod containers;
pub mod controls;
pub mod core;
pub mod effects;
pub mod formatters;
pub mod managers;
pub mod modules;
pub mod preloaders;
pub mod rpc;
pub mod states;
pub mod validators;

pub use containers::{Accordion, AccordionHeader, ApplicationControlBar, BoxDivider, Canvas, ControlBar, DividedBox, FlexBox, Form, FormHeading, FormItem, Grid, GridItem, GridRow, HDividedBox, HBox, Panel, TabNavigator, Tile, TitleWindow, VBox, VDividedBox, ViewStack};
pub use charts::{
    AreaSeries, AxisBase, AxisComponent, AxisPlacement, AxisType, BarSeries, BubbleSeries,
    CandlestickSeries, CategoryAxis, ColumnSeries, DateTimeAxis, LineSeries,
    LinearAxis, LogAxis, PieSeries, PlotSeries, SeriesBase,
};
pub use controls::{Button, ButtonBar, CalendarDate, Chart, CheckBox, ColorPicker, ComboBox, DataGrid, DateChooser, DateField, HRule, HSlider, Image, Label, Legend, LinkButton, List, LoadState, Menu, MenuBar, MenuItem, NumericStepper, PopUpButton, PopUpMenuButton, ProgressBar, RadioButton, RadioButtonGroup, RichAlign, RichTextEditor, SWFLoader, Slider, Spacer, Text, TextInput, TileDirection, TileList, ToggleButtonBar, ToolBar, Tree, TreeItem, VSlider, VRule, VideoDisplay, VideoState};
pub use core::{Application, Container, Repeater, ScrollControlBase, UIComponent};
pub use effects::{apply_sample, Effect, EffectKind, EffectPlayer, EffectSample, Easing, WipeDirection};
pub use modules::{Module, ModuleLoader, ModuleState};
pub use preloaders::{DownloadProgressBar, Preloader};
pub use rpc::{
    ChannelSet, Fault, HTTPService, HttpMethod, RemoteObject, ResultEvent, ServiceState,
    WebService,
};
pub use formatters::{
    CurrencyFormatter, DateFormatter, NumberBase, NumberFormatter, PhoneFormatter, Rounding,
    StringFormatter, ZipCodeFormatter,
};
pub use managers::{
    Cursor, CursorManager, DragAction, DragManager, FocusManager, PopUpEntry, PopUpManager,
    SystemManager, ToolTipManager,
};
pub use states::{OverrideKind, State, StateList, StateOverride, Transition};
pub use validators::{
    CardType, CreditCardValidator, CurrencyValidator, DateValidator, EmailValidator,
    NumberDomain, NumberValidator, PhoneNumberValidator, RegExpValidator,
    SocialSecurityValidator, StringValidator, ValidationResult, ValidatorBase, ZipCodeValidator,
};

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
    reg.register("mx.containers.ApplicationControlBar", || Box::new(ApplicationControlBar::new()));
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
    reg.register("mx.charts.Chart", || Box::new(Chart::new("mx.charts.Chart")));
    reg.register("mx.charts.AreaChart", || Box::new(Chart::new("mx.charts.AreaChart")));
    reg.register("mx.charts.BarChart", || Box::new(Chart::new("mx.charts.BarChart")));
    reg.register("mx.charts.BubbleChart", || Box::new(Chart::new("mx.charts.BubbleChart")));
    reg.register("mx.charts.PlotChart", || Box::new(Chart::new("mx.charts.PlotChart")));
    reg.register("mx.charts.CandlestickChart", || Box::new(Chart::new("mx.charts.CandlestickChart")));
    reg.register("mx.charts.HLOCChart", || Box::new(Chart::new("mx.charts.HLOCChart")));
    reg.register("mx.charts.CategoryAxis", || {
        Box::new(AxisComponent::axis(CategoryAxis::new().base))
    });
    reg.register("mx.charts.LinearAxis", || {
        Box::new(AxisComponent::axis(LinearAxis::new().base))
    });
    reg.register("mx.charts.LogAxis", || {
        Box::new(AxisComponent::axis(LogAxis::new().base))
    });
    reg.register("mx.charts.DateTimeAxis", || {
        Box::new(AxisComponent::axis(DateTimeAxis::new().base))
    });
    reg.register("mx.charts.series.LineSeries", || {
        Box::new(AxisComponent::series(LineSeries::new().base))
    });
    reg.register("mx.charts.series.ColumnSeries", || {
        Box::new(AxisComponent::series(ColumnSeries::new().base))
    });
    reg.register("mx.charts.series.BarSeries", || {
        Box::new(AxisComponent::series(BarSeries::new().base))
    });
    reg.register("mx.charts.series.AreaSeries", || {
        Box::new(AxisComponent::series(AreaSeries::new().base))
    });
    reg.register("mx.charts.series.PieSeries", || {
        Box::new(AxisComponent::series(PieSeries::new().base))
    });
    reg.register("mx.charts.series.PlotSeries", || {
        Box::new(AxisComponent::series(PlotSeries::new().base))
    });
    reg.register("mx.charts.series.BubbleSeries", || {
        Box::new(AxisComponent::series(BubbleSeries::new().base))
    });
    reg.register("mx.charts.series.CandlestickSeries", || {
        Box::new(AxisComponent::series(CandlestickSeries::new().base))
    });
    reg.register("mx.charts.series.HLOCSeries", || {
        Box::new(AxisComponent::series(CandlestickSeries::hloc().base))
    });
    reg.register("mx.containers.Tile", || Box::new(Tile::new()));
    reg.register("mx.controls.HRule", || Box::new(HRule::new()));
    reg.register("mx.controls.LinkButton", || Box::new(LinkButton::new("")));
    reg.register("mx.controls.ButtonBar", || Box::new(ButtonBar::new()));
    reg.register("mx.controls.ProgressBar", || Box::new(ProgressBar::new()));
    reg.register("mx.controls.Slider", || Box::new(Slider::base(false)));
    reg.register("mx.controls.HSlider", || Box::new(Slider::h()));
    reg.register("mx.controls.VSlider", || Box::new(Slider::v()));
    reg.register("mx.controls.Menu", || Box::new(Menu::new()));
    reg.register("mx.controls.MenuBar", || Box::new(MenuBar::new()));
    reg.register("mx.controls.PopUpButton", || Box::new(PopUpButton::new("")));
    reg.register("mx.controls.PopUpMenuButton", || Box::new(PopUpMenuButton::new()));
    reg.register("mx.controls.RadioButtonGroup", || Box::new(RadioButtonGroup::new()));
    reg.register("mx.controls.TileList", || Box::new(TileList::new()));
    reg.register("mx.controls.Tree", || Box::new(Tree::new()));
    reg.register("mx.controls.DateChooser", || Box::new(DateChooser::new()));
    reg.register("mx.controls.DateField", || Box::new(DateField::new()));
    reg.register("mx.controls.RichTextEditor", || Box::new(RichTextEditor::new()));
    reg.register("mx.controls.SWFLoader", || Box::new(SWFLoader::new()));
    reg.register("mx.controls.VideoDisplay", || Box::new(VideoDisplay::new()));
    reg.register("mx.controls.richTextEditorClasses.ToolBar", || Box::new(ToolBar::new()));
    reg.register("mx.containers.Accordion", || Box::new(Accordion::new()));
    reg.register("mx.containers.accordionClasses.AccordionHeader", || Box::new(AccordionHeader::new("")));
    reg.register("mx.containers.DividedBox", || Box::new(DividedBox::h()));
    reg.register("mx.containers.HDividedBox", || Box::new(DividedBox::h()));
    reg.register("mx.containers.VDividedBox", || Box::new(DividedBox::v()));
    reg.register("mx.containers.dividedBoxClasses.BoxDivider", || Box::new(BoxDivider::default()));
    reg.register("mx.containers.Grid", || Box::new(Grid::new()));
    reg.register("mx.containers.GridRow", || Box::new(GridRow::new()));
    reg.register("mx.containers.GridItem", || Box::new(GridItem::new()));
    reg.register("mx.containers.FormHeading", || Box::new(FormHeading::new()));
    reg.register("mx.containers.TabNavigator", || Box::new(TabNavigator::new()));
    reg.register("mx.core.Repeater", || Box::new(Repeater::new()));
    reg.register("mx.core.ScrollControlBase", || Box::new(ScrollControlBase::new()));
    reg.register("mx.managers.PopUpManager", || Box::new(PopUpManager::new()));
    reg.register("mx.managers.ToolTipManager", || Box::new(ToolTipManager::new()));
    reg.register("mx.managers.DragManager", || Box::new(DragManager::new()));
    reg.register("mx.managers.FocusManager", || Box::new(FocusManager::new()));
    reg.register("mx.managers.CursorManager", || Box::new(CursorManager::new()));
    reg.register("mx.managers.SystemManager", || Box::new(SystemManager::new()));
    reg.register("mx.effects.EffectPlayer", || {
        Box::new(EffectPlayer::new(Effect::fade()))
    });
    reg.register("mx.modules.ModuleLoader", || Box::new(ModuleLoader::new()));
    reg.register("mx.modules.Module", || Box::new(Module::new()));
    reg.register("mx.rpc.http.HTTPService", || Box::new(HTTPService::new()));
    reg.register("mx.rpc.http.mxml.HTTPService", || Box::new(HTTPService::mxml()));
    reg.register("mx.rpc.soap.WebService", || Box::new(WebService::new()));
    reg.register("mx.rpc.remoting.RemoteObject", || Box::new(RemoteObject::new()));
    reg.register("mx.preloaders.DownloadProgressBar", || Box::new(DownloadProgressBar::new()));
    reg.register("mx.preloaders.Preloader", || Box::new(Preloader::new()));
    reg.register("mx.core.LayoutContainer", || {
        Box::new(Container::new(crate::core::BoxDirection::Vertical, "mx.core.LayoutContainer"))
    });

    crate::spark::register_spark(reg);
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
        "mx.containers.ApplicationControlBar" => Some(Box::new(ApplicationControlBar::new())),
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
        "mx.charts.Chart" => Some(Box::new(Chart::new("mx.charts.Chart"))),
        "mx.charts.AreaChart" => Some(Box::new(Chart::new("mx.charts.AreaChart"))),
        "mx.charts.BarChart" => Some(Box::new(Chart::new("mx.charts.BarChart"))),
        "mx.charts.BubbleChart" => Some(Box::new(Chart::new("mx.charts.BubbleChart"))),
        "mx.charts.PlotChart" => Some(Box::new(Chart::new("mx.charts.PlotChart"))),
        "mx.charts.CandlestickChart" => Some(Box::new(Chart::new("mx.charts.CandlestickChart"))),
        "mx.charts.HLOCChart" => Some(Box::new(Chart::new("mx.charts.HLOCChart"))),
        "mx.charts.CategoryAxis" => Some(Box::new(AxisComponent::axis(CategoryAxis::new().base))),
        "mx.charts.LinearAxis" => Some(Box::new(AxisComponent::axis(LinearAxis::new().base))),
        "mx.charts.LogAxis" => Some(Box::new(AxisComponent::axis(LogAxis::new().base))),
        "mx.charts.DateTimeAxis" => Some(Box::new(AxisComponent::axis(DateTimeAxis::new().base))),
        "mx.charts.series.LineSeries" => {
            Some(Box::new(AxisComponent::series(LineSeries::new().base)))
        }
        "mx.charts.series.ColumnSeries" => {
            Some(Box::new(AxisComponent::series(ColumnSeries::new().base)))
        }
        "mx.charts.series.BarSeries" => {
            Some(Box::new(AxisComponent::series(BarSeries::new().base)))
        }
        "mx.charts.series.AreaSeries" => {
            Some(Box::new(AxisComponent::series(AreaSeries::new().base)))
        }
        "mx.charts.series.PieSeries" => {
            Some(Box::new(AxisComponent::series(PieSeries::new().base)))
        }
        "mx.charts.series.PlotSeries" => {
            Some(Box::new(AxisComponent::series(PlotSeries::new().base)))
        }
        "mx.charts.series.BubbleSeries" => {
            Some(Box::new(AxisComponent::series(BubbleSeries::new().base)))
        }
        "mx.charts.series.CandlestickSeries" => {
            Some(Box::new(AxisComponent::series(CandlestickSeries::new().base)))
        }
        "mx.charts.series.HLOCSeries" => {
            Some(Box::new(AxisComponent::series(CandlestickSeries::hloc().base)))
        }
        "mx.containers.Tile" => Some(Box::new(Tile::new())),
        "mx.controls.HRule" => Some(Box::new(HRule::new())),
        "mx.controls.LinkButton" => Some(Box::new(LinkButton::new(""))),
        "mx.controls.ButtonBar" => Some(Box::new(ButtonBar::new())),
        "mx.controls.ProgressBar" => Some(Box::new(ProgressBar::new())),
        "mx.controls.Slider" => Some(Box::new(Slider::base(false))),
        "mx.controls.HSlider" => Some(Box::new(Slider::h())),
        "mx.controls.VSlider" => Some(Box::new(Slider::v())),
        "mx.controls.Menu" => Some(Box::new(Menu::new())),
        "mx.controls.MenuBar" => Some(Box::new(MenuBar::new())),
        "mx.controls.PopUpButton" => Some(Box::new(PopUpButton::new(""))),
        "mx.controls.PopUpMenuButton" => Some(Box::new(PopUpMenuButton::new())),
        "mx.controls.RadioButtonGroup" => Some(Box::new(RadioButtonGroup::new())),
        "mx.controls.TileList" => Some(Box::new(TileList::new())),
        "mx.controls.Tree" => Some(Box::new(Tree::new())),
        "mx.controls.DateChooser" => Some(Box::new(DateChooser::new())),
        "mx.controls.DateField" => Some(Box::new(DateField::new())),
        "mx.controls.RichTextEditor" => Some(Box::new(RichTextEditor::new())),
        "mx.controls.SWFLoader" => Some(Box::new(SWFLoader::new())),
        "mx.controls.VideoDisplay" => Some(Box::new(VideoDisplay::new())),
        "mx.controls.richTextEditorClasses.ToolBar" => Some(Box::new(ToolBar::new())),
        "mx.containers.Accordion" => Some(Box::new(Accordion::new())),
        "mx.containers.accordionClasses.AccordionHeader" => Some(Box::new(AccordionHeader::new(""))),
        "mx.containers.DividedBox" => Some(Box::new(DividedBox::h())),
        "mx.containers.HDividedBox" => Some(Box::new(DividedBox::h())),
        "mx.containers.VDividedBox" => Some(Box::new(DividedBox::v())),
        "mx.containers.dividedBoxClasses.BoxDivider" => Some(Box::new(BoxDivider::default())),
        "mx.containers.Grid" => Some(Box::new(Grid::new())),
        "mx.containers.GridRow" => Some(Box::new(GridRow::new())),
        "mx.containers.GridItem" => Some(Box::new(GridItem::new())),
        "mx.containers.FormHeading" => Some(Box::new(FormHeading::new())),
        "mx.containers.TabNavigator" => Some(Box::new(TabNavigator::new())),
        "mx.core.Repeater" => Some(Box::new(Repeater::new())),
        "mx.core.ScrollControlBase" => Some(Box::new(ScrollControlBase::new())),
        "mx.managers.PopUpManager" => Some(Box::new(PopUpManager::new())),
        "mx.managers.ToolTipManager" => Some(Box::new(ToolTipManager::new())),
        "mx.managers.DragManager" => Some(Box::new(DragManager::new())),
        "mx.managers.FocusManager" => Some(Box::new(FocusManager::new())),
        "mx.managers.CursorManager" => Some(Box::new(CursorManager::new())),
        "mx.managers.SystemManager" => Some(Box::new(SystemManager::new())),
        "mx.effects.EffectPlayer" => Some(Box::new(EffectPlayer::new(Effect::fade()))),
        "mx.modules.ModuleLoader" => Some(Box::new(ModuleLoader::new())),
        "mx.modules.Module" => Some(Box::new(Module::new())),
        "mx.rpc.http.HTTPService" => Some(Box::new(HTTPService::new())),
        "mx.rpc.http.mxml.HTTPService" => Some(Box::new(HTTPService::mxml())),
        "mx.rpc.soap.WebService" => Some(Box::new(WebService::new())),
        "mx.rpc.remoting.RemoteObject" => Some(Box::new(RemoteObject::new())),
        "mx.preloaders.DownloadProgressBar" => Some(Box::new(DownloadProgressBar::new())),
        "mx.preloaders.Preloader" => Some(Box::new(Preloader::new())),
        "mx.core.LayoutContainer" => Some(Box::new(Container::new(
            crate::core::BoxDirection::Vertical,
            "mx.core.LayoutContainer",
        ))),

        _ => crate::spark::create_spark(name),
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
