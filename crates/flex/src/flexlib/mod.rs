//! FlexLib 首批组件（CanvasButton / WindowShade / FlowBox / FlowContainer / PromptingTextInput / PromptingTextArea）。

pub mod baseClasses;
pub mod charts;
pub mod containers;
pub mod controls;
pub mod events;
pub mod layout;
pub mod mdi;
pub mod scheduling;
pub mod skins;

#[cfg(test)]
mod slider_tests;

#[cfg(test)]
mod mdi_behavior_tests;

#[cfg(test)]
mod menu_tests;

#[cfg(test)]
mod accordion_tests;

#[cfg(test)]
mod docker_tests;

#[cfg(test)]
mod treegrid_tests;

#[cfg(test)]
mod supertab_mdi_tests;

#[cfg(test)]
mod batch9_tests;

#[cfg(test)]
mod scheduling_tests;

#[cfg(test)]
mod batch11_tests;

#[cfg(test)]
mod batch12_tests;

#[cfg(test)]
mod batch13_tests;

#[cfg(test)]
mod batch14_tests;

#[cfg(test)]
mod batch15_tests;

#[cfg(test)]
mod batch16_tests;

#[cfg(test)]
mod batch17_tests;

#[cfg(test)]
mod batch18_tests;

#[cfg(test)]
mod batch19_tests;

#[cfg(test)]
mod batch20_tests;

#[cfg(test)]
mod batch21_tests;

#[cfg(test)]
mod batch22_tests;

#[cfg(test)]
mod batch23_tests;

#[cfg(test)]
mod batch24_tests;

#[cfg(test)]
mod batch25_tests;

pub use baseClasses::{AccordionBase, AccordionPanel, PopUpMenuButtonBase, SliderBase};
pub use charts::HorizontalAxisDataSelector;
pub use containers::{
    AdvancedForm, ConvertibleTreeList, Docker, FlowBox, FlowContainer, HAccordion, MDICanvas,
    MDIWindow, MDIWindowHit, PopUpToolBar, SuperTab, SuperTabNavigator, VAccordion, WindowShade,
    DEFAULT_HEADER_HEIGHT,
};
pub use controls::{
    AccordionHeaderLocation, decode_base64, parse_data_uri, png_dimensions, prompting_display_text, format_cell_value, row_of, sorted_indices_for_rows, AccordionHeader, Area,
    Base64Image, ButtonScrollingCanvas, CanvasButton, CanvasButtonAccordionHeader,
    DockableToolBar, DragScrollingCanvas, DataGrid, DataGridColumn, DataRow, FlexDataGrid, FlexDataGridColumn, ExtendedSlider, Finder, Fire, HSlider, Highlighter, GROUP_HEADER_TEXT_FIELD,
    AdvancedCellIndex, AdvancedColumnGroup, AdvancedComplexHeader, AdvancedDataGrid, AdvancedDisplayRow, AdvancedRowKind, AdvancedSelectionMode, FOOTER_TEXT_FIELD, TREE_INDENT,
    DataGridScrollBar, DataGridScrollBarClick, DataGridScrollBarGeometry, DATA_GRID_SCROLL_BAR_MIN_THUMB_SIZE,
    DATA_GRID_SCROLL_BAR_THICKNESS, DATA_GRID_SCROLL_BAR_TRACK_INSET, DATA_GRID_SCROLL_BAR_WIDTH,
    BitmapInfoHeader, Hotspot, IconDirEntry, IconImage, IconLoader, IconParserFactory,
    IconPixels, IcnsParser, IcoParser, IIconParser, ImageMap, ShapeKind, decompress_bitmap,
    PromptingTextArea, PromptingTextInput, ScrollCanvasState, ScrollableArrowMenu, ScrollableMenu,
    ScrollableMenuBar, ScrollablePopUpMenuButton, SliderKind, SliderThumb, StringBoundaries,
    SuperTabBar, TreeGrid, TreeGridColumn, TreeGridItemRenderer, TreeGridListData,
    VerticalMenuBar, VerticalMenuItemRenderer, VSlider,
};
pub use mdi::{
    dash_line_segments, draw_dashed_line, draw_dashed_poly_line, DashSegment, DashState,
    GraphicsUtil, MDIDragSession, MDIEffectEvent, MDIEffectPlan, MDIEffectsDescriptorBase,
    MDIGroupEffectItem, RetileWhen,
    MDILinearEffects, MDIManager, MDIManagerEvent, MDIRelationalEffects, MDIResizeHandle,
    MDIVistaEffects, MDIWindowControlsContainer, MDIWindowEvent, MDIWindowState,
};
pub use skins::{
    EnhancedButtonSkin, SliderHighlightSkin, SliderThumbHighlightSkin,
    SliderThumbNoGripHighlightSkin, TabPopUpButtonSkin,
};
pub use events::{ImageMapEvent, SuperTabEvent, TabReorderEvent, WindowShadeEvent};
pub use layout::{flow_layout, flow_measure, AdobeFlowLayout, FlowLayout};
pub use scheduling::{
    AbstractGradientScheduleEntryRenderer, AbstractSolidScheduleEntryRenderer,
    BackgroundLayoutItemRenderer, ColoredGradientScheduleEntryRenderer,
    ColoredSolidScheduleEntryRenderer, GradientScheduleEntryRenderer,
    ScheduleEntrySnapshot, ScheduleViewer, SimpleScheduleEntry, SolidScheduleEntryRenderer,
    Timeline, adjust_brightness2,
};
pub use scheduling::scheduleClasses::layout::{
    AbstractEntryLayout, BackgroundLayout, BackgroundLayoutItem, BestFitLayout, CollectionEvent,
    EntryLayout, EntryLayoutItem, HorizontalLinesLayout, IEntryLayout, Layout, LayoutBase,
    LayoutScrollEvent, LayoutUpdateEvent, SimpleLayout, VerticalLinesLayout,
};
pub use scheduling::scheduleClasses::{
    BackgroundItem, BackgroundRect, BackgroundViewer, ColoredScheduleEntry,
    DatePositionConverter, DottedHorizontalLineRenderer, DottedVerticalLineRenderer,
    EntryRenderItem, EntryViewer, GraphicUtils, HorizontalLinesViewer, ILineRenderer, Line,
    LineOp, LineRenderer, RowLocatorItem, Schedule, ScheduleEntry, ScheduleNavigator, Selection,
    VerticalLinesViewer,
};
pub use scheduling::samples::{
    AlternatingHorizontalLinesViewer, ScheduleData, SolidVerticalLinesViewer,
};
pub use scheduling::timeline_classes::{
    ITimeDescriptor, ITimelineEntryRenderer, SimpleTimeDescriptor, SimpleTimelineEntryRenderer,
    TimeRangeDescriptorUtil, TimelineLayout, TimelineLayoutItem, TimelineViewer,
};

use crate::core::{ClassRegistry, Component};

pub const CANVAS_BUTTON: &str = "flexlib.controls.CanvasButton";
pub const WINDOW_SHADE: &str = "flexlib.containers.WindowShade";
pub const FLOW_BOX: &str = "flexlib.containers.FlowBox";
pub const FLOW_CONTAINER: &str = "flexlib.containers.FlowContainer";
pub const PROMPTING_TEXT_INPUT: &str = "flexlib.controls.PromptingTextInput";
pub const PROMPTING_TEXT_AREA: &str = "flexlib.controls.PromptingTextArea";
pub const BASE64_IMAGE: &str = "flexlib.controls.Base64Image";
pub const IMAGE_MAP: &str = "flexlib.controls.ImageMap";
pub const ADVANCED_FORM: &str = "flexlib.containers.AdvancedForm";
pub const HIGHLIGHTER: &str = "flexlib.controls.Highlighter";
pub const VERTICAL_MENU_BAR: &str = "flexlib.controls.VerticalMenuBar";
pub const SLIDER_BASE: &str = "flexlib.baseClasses.SliderBase";
pub const H_SLIDER: &str = "flexlib.controls.HSlider";
pub const V_SLIDER: &str = "flexlib.controls.VSlider";
pub const EXTENDED_SLIDER: &str = "flexlib.controls.sliderClasses.ExtendedSlider";
pub const SLIDER_THUMB: &str = "flexlib.controls.sliderClasses.SliderThumb";
pub const POPUP_MENU_BUTTON_BASE: &str = "flexlib.baseClasses.PopUpMenuButtonBase";
pub const SCROLLABLE_MENU: &str = "flexlib.controls.ScrollableMenu";
pub const SCROLLABLE_ARROW_MENU: &str = "flexlib.controls.ScrollableArrowMenu";
pub const SCROLLABLE_POPUP_MENU_BUTTON: &str = "flexlib.controls.ScrollablePopUpMenuButton";
pub const SCROLLABLE_MENU_BAR: &str = "flexlib.controls.ScrollableMenuBar";
pub const ACCORDION_BASE: &str = "flexlib.baseClasses.AccordionBase";
pub const H_ACCORDION: &str = "flexlib.containers.HAccordion";
pub const V_ACCORDION: &str = "flexlib.containers.VAccordion";
pub const ACCORDION_HEADER: &str = "flexlib.controls.AccordionHeader";
pub const CANVAS_BUTTON_ACCORDION_HEADER: &str = "flexlib.controls.CanvasButtonAccordionHeader";
pub const DOCKER: &str = "flexlib.containers.Docker";
pub const DOCKABLE_TOOL_BAR: &str = "flexlib.controls.DockableToolBar";
pub const DRAG_SCROLLING_CANVAS: &str = "flexlib.controls.DragScrollingCanvas";
pub const BUTTON_SCROLLING_CANVAS: &str = "flexlib.controls.ButtonScrollingCanvas";
pub const TREE_GRID: &str = "flexlib.controls.TreeGrid";
pub const TREE_GRID_COLUMN: &str = "flexlib.controls.TreeGridColumn";
pub const DATA_GRID: &str = "flexlib.controls.DataGrid";
pub const DATA_GRID_SCROLL_BAR: &str = "flexlib.controls.DataGridScrollBar";
pub const ADVANCED_DATA_GRID: &str = "flexlib.controls.AdvancedDataGrid";
pub const DATA_GRID_COLUMN: &str = "flexlib.controls.DataGridColumn";
pub const DATA_GRID_CELL: &str = "flexlib.controls.DataGridCell";
pub const CONVERTIBLE_TREE_LIST: &str = "flexlib.containers.ConvertibleTreeList";
pub const SUPER_TAB_NAVIGATOR: &str = "flexlib.containers.SuperTabNavigator";
pub const SUPER_TAB_BAR: &str = "flexlib.controls.SuperTabBar";
pub const SUPER_TAB: &str = "flexlib.containers.SuperTab";
pub const MDI_WINDOW: &str = "flexlib.containers.MDIWindow";
pub const MDI_CANVAS: &str = "flexlib.containers.MDICanvas";
pub const ICON_LOADER: &str = "flexlib.controls.IconLoader";
pub const FIRE: &str = "flexlib.controls.Fire";
pub const POP_UP_TOOL_BAR: &str = "flexlib.containers.PopUpToolBar";
pub const HORIZONTAL_AXIS_DATA_SELECTOR: &str = "flexlib.charts.HorizontalAxisDataSelector";
pub const SCHEDULE_VIEWER: &str = "flexlib.scheduling.ScheduleViewer";
pub const TIMELINE: &str = "flexlib.scheduling.Timeline";
pub const SIMPLE_SCHEDULE_ENTRY: &str = "flexlib.scheduling.scheduleClasses.SimpleScheduleEntry";
pub const SCHEDULE: &str = "flexlib.scheduling.scheduleClasses.Schedule";
pub const VERTICAL_MENU_ITEM_RENDERER: &str =
    "flexlib.controls.menuClasses.VerticalMenuItemRenderer";
pub const SOLID_SCHEDULE_ENTRY_RENDERER: &str =
    "flexlib.scheduling.scheduleClasses.renderers.SolidScheduleEntryRenderer";
pub const GRADIENT_SCHEDULE_ENTRY_RENDERER: &str =
    "flexlib.scheduling.scheduleClasses.renderers.GradientScheduleEntryRenderer";
pub const COLORED_SOLID_SCHEDULE_ENTRY_RENDERER: &str =
    "flexlib.scheduling.scheduleClasses.renderers.ColoredSolidScheduleEntryRenderer";
pub const COLORED_GRADIENT_SCHEDULE_ENTRY_RENDERER: &str =
    "flexlib.scheduling.scheduleClasses.renderers.ColoredGradientScheduleEntryRenderer";
pub const BACKGROUND_LAYOUT_ITEM_RENDERER: &str =
    "flexlib.scheduling.scheduleClasses.renderers.BackgroundLayoutItemRenderer";

/// 向 ClassRegistry 注册首批 flexlib 组件。
pub fn register_flexlib(reg: &mut ClassRegistry) {
    reg.register(CANVAS_BUTTON, || Box::new(CanvasButton::new()));
    reg.register(WINDOW_SHADE, || Box::new(WindowShade::default()));
    reg.register(FLOW_BOX, || Box::new(FlowBox::new()));
    reg.register(FLOW_CONTAINER, || Box::new(FlowContainer::new()));
    reg.register(PROMPTING_TEXT_INPUT, || Box::new(PromptingTextInput::new()));
    reg.register(PROMPTING_TEXT_AREA, || Box::new(PromptingTextArea::new()));
    reg.register(BASE64_IMAGE, || Box::new(Base64Image::new()));
    reg.register(IMAGE_MAP, || Box::new(ImageMap::new()));
    reg.register(ADVANCED_FORM, || Box::new(AdvancedForm::new()));
    reg.register(HIGHLIGHTER, || Box::new(Highlighter::new()));
    reg.register(VERTICAL_MENU_BAR, || Box::new(VerticalMenuBar::new()));
    reg.register(SLIDER_BASE, || Box::new(SliderBase::default()));
    reg.register(H_SLIDER, || Box::new(HSlider::new()));
    reg.register(V_SLIDER, || Box::new(VSlider::new()));
    reg.register(EXTENDED_SLIDER, || {
        Box::new(ExtendedSlider::horizontal())
    });
    reg.register(SLIDER_THUMB, || Box::new(SliderThumb::horizontal()));
    reg.register(POPUP_MENU_BUTTON_BASE, || Box::new(PopUpMenuButtonBase::new()));
    reg.register(SCROLLABLE_MENU, || Box::new(ScrollableMenu::new()));
    reg.register(SCROLLABLE_ARROW_MENU, || Box::new(ScrollableArrowMenu::new()));
    reg.register(SCROLLABLE_POPUP_MENU_BUTTON, || {
        Box::new(ScrollablePopUpMenuButton::new())
    });
    reg.register(SCROLLABLE_MENU_BAR, || Box::new(ScrollableMenuBar::new()));
    reg.register(ACCORDION_BASE, || Box::new(AccordionBase::default()));
    reg.register(H_ACCORDION, || Box::new(HAccordion::new()));
    reg.register(V_ACCORDION, || Box::new(VAccordion::new()));
    reg.register(ACCORDION_HEADER, || Box::new(AccordionHeader::default()));
    reg.register(CANVAS_BUTTON_ACCORDION_HEADER, || {
        Box::new(CanvasButtonAccordionHeader::default())
    });
    reg.register(DOCKER, || Box::new(Docker::new()));
    reg.register(DOCKABLE_TOOL_BAR, || Box::new(DockableToolBar::default()));
    reg.register(DRAG_SCROLLING_CANVAS, || Box::new(DragScrollingCanvas::new()));
    reg.register(BUTTON_SCROLLING_CANVAS, || {
        Box::new(ButtonScrollingCanvas::new())
    });
    reg.register(TREE_GRID, || Box::new(TreeGrid::new()));
    reg.register(TREE_GRID_COLUMN, || Box::new(TreeGridColumn::default()));
    reg.register(DATA_GRID, || Box::new(DataGrid::new()));
    reg.register(DATA_GRID_SCROLL_BAR, || Box::new(DataGridScrollBar::new()));
    reg.register(ADVANCED_DATA_GRID, || Box::new(AdvancedDataGrid::new()));
    reg.register(DATA_GRID_COLUMN, || Box::new(DataGridColumn::default()));
    reg.register(CONVERTIBLE_TREE_LIST, || {
        Box::new(ConvertibleTreeList::new())
    });
    reg.register(SUPER_TAB_NAVIGATOR, || Box::new(SuperTabNavigator::new()));
    reg.register(SUPER_TAB_BAR, || Box::new(SuperTabBar::new()));
    reg.register(SUPER_TAB, || Box::new(SuperTab::default()));
    reg.register(MDI_WINDOW, || Box::new(MDIWindow::new("")));
    reg.register(MDI_CANVAS, || Box::new(MDICanvas::new()));
    reg.register(ICON_LOADER, || Box::new(IconLoader::new()));
    reg.register(FIRE, || Box::new(Fire::new()));
    reg.register(POP_UP_TOOL_BAR, || Box::new(PopUpToolBar::new()));
    reg.register(HORIZONTAL_AXIS_DATA_SELECTOR, || {
        Box::new(HorizontalAxisDataSelector::new())
    });
    reg.register(SCHEDULE_VIEWER, || Box::new(ScheduleViewer::new()));
    reg.register(TIMELINE, || Box::new(Timeline::new()));
    reg.register(SIMPLE_SCHEDULE_ENTRY, || {
        Box::new(SimpleScheduleEntry::default())
    });
    // Legacy 小写 `area` 为主名，保留历史大写别名。
    reg.register("flexlib.controls.area", || Box::new(Area::new()));
    reg.register("flexlib.controls.Area", || Box::new(Area::new()));
    reg.register(SCHEDULE, || Box::new(Schedule::new()));
    reg.register("flexlib.skins.EnhancedButtonSkin", || Box::new(EnhancedButtonSkin::new()));
    reg.register("flexlib.skins.SliderHighlightSkin", || Box::new(SliderHighlightSkin::new()));
    reg.register("flexlib.skins.SliderThumbHighlightSkin", || Box::new(SliderThumbHighlightSkin::new()));
    reg.register("flexlib.skins.SliderThumbNoGripHighlightSkin", || Box::new(SliderThumbHighlightSkin::no_grip()));
    reg.register("flexlib.skins.TabPopUpButtonSkin", || Box::new(TabPopUpButtonSkin::new()));
    reg.register(VERTICAL_MENU_ITEM_RENDERER, || {
        Box::new(VerticalMenuItemRenderer::new(""))
    });
    // 调度渲染器族（renderers::*）为数据层结构，不实现 Component，不进注册表；
    // 仅通过 `flexlib::scheduling::renderers` 类型导出。
}

/// 按类名创建 flexlib 组件。
pub fn create_flexlib(name: &str) -> Option<Box<dyn Component>> {
    match name {
        CANVAS_BUTTON => Some(Box::new(CanvasButton::new())),
        WINDOW_SHADE => Some(Box::new(WindowShade::default())),
        FLOW_BOX => Some(Box::new(FlowBox::new())),
        FLOW_CONTAINER => Some(Box::new(FlowContainer::new())),
        PROMPTING_TEXT_INPUT => Some(Box::new(PromptingTextInput::new())),
        PROMPTING_TEXT_AREA => Some(Box::new(PromptingTextArea::new())),
        BASE64_IMAGE => Some(Box::new(Base64Image::new())),
        IMAGE_MAP => Some(Box::new(ImageMap::new())),
        ADVANCED_FORM => Some(Box::new(AdvancedForm::new())),
        HIGHLIGHTER => Some(Box::new(Highlighter::new())),
        VERTICAL_MENU_BAR => Some(Box::new(VerticalMenuBar::new())),
        SLIDER_BASE => Some(Box::new(SliderBase::default())),
        H_SLIDER => Some(Box::new(HSlider::new())),
        V_SLIDER => Some(Box::new(VSlider::new())),
        EXTENDED_SLIDER => Some(Box::new(ExtendedSlider::horizontal())),
        SLIDER_THUMB => Some(Box::new(SliderThumb::horizontal())),
        POPUP_MENU_BUTTON_BASE => Some(Box::new(PopUpMenuButtonBase::new())),
        SCROLLABLE_MENU => Some(Box::new(ScrollableMenu::new())),
        SCROLLABLE_ARROW_MENU => Some(Box::new(ScrollableArrowMenu::new())),
        SCROLLABLE_POPUP_MENU_BUTTON => Some(Box::new(ScrollablePopUpMenuButton::new())),
        SCROLLABLE_MENU_BAR => Some(Box::new(ScrollableMenuBar::new())),
        ACCORDION_BASE => Some(Box::new(AccordionBase::default())),
        H_ACCORDION => Some(Box::new(HAccordion::new())),
        V_ACCORDION => Some(Box::new(VAccordion::new())),
        ACCORDION_HEADER => Some(Box::new(AccordionHeader::default())),
        CANVAS_BUTTON_ACCORDION_HEADER => Some(Box::new(CanvasButtonAccordionHeader::default())),
        DOCKER => Some(Box::new(Docker::new())),
        DOCKABLE_TOOL_BAR => Some(Box::new(DockableToolBar::default())),
        DRAG_SCROLLING_CANVAS => Some(Box::new(DragScrollingCanvas::new())),
        BUTTON_SCROLLING_CANVAS => Some(Box::new(ButtonScrollingCanvas::new())),
        TREE_GRID => Some(Box::new(TreeGrid::new())),
        TREE_GRID_COLUMN => Some(Box::new(TreeGridColumn::default())),
        DATA_GRID => Some(Box::new(DataGrid::new())),
        DATA_GRID_SCROLL_BAR => Some(Box::new(DataGridScrollBar::new())),
        ADVANCED_DATA_GRID => Some(Box::new(AdvancedDataGrid::new())),
        DATA_GRID_COLUMN => Some(Box::new(DataGridColumn::default())),
        CONVERTIBLE_TREE_LIST => Some(Box::new(ConvertibleTreeList::new())),
        SUPER_TAB_NAVIGATOR => Some(Box::new(SuperTabNavigator::new())),
        SUPER_TAB_BAR => Some(Box::new(SuperTabBar::new())),
        SUPER_TAB => Some(Box::new(SuperTab::default())),
        MDI_WINDOW => Some(Box::new(MDIWindow::new(""))),
        MDI_CANVAS => Some(Box::new(MDICanvas::new())),
        ICON_LOADER => Some(Box::new(IconLoader::new())),
        FIRE => Some(Box::new(Fire::new())),
        POP_UP_TOOL_BAR => Some(Box::new(PopUpToolBar::new())),
        HORIZONTAL_AXIS_DATA_SELECTOR => Some(Box::new(HorizontalAxisDataSelector::new())),
        SCHEDULE_VIEWER => Some(Box::new(ScheduleViewer::new())),
        TIMELINE => Some(Box::new(Timeline::new())),
        SIMPLE_SCHEDULE_ENTRY => Some(Box::new(SimpleScheduleEntry::default())),
        "flexlib.controls.area" | "flexlib.controls.Area" => Some(Box::new(Area::new())),
        VERTICAL_MENU_ITEM_RENDERER => Some(Box::new(VerticalMenuItemRenderer::new(""))),
        SCHEDULE => Some(Box::new(Schedule::new())),
        name if name.starts_with("flexlib.skins.") => crate::flexlib::skins::create_skin(name),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{DirtyFlags, Event, EventKind, Size, StyleValue, UiRoot};
    use crate::mx::{Application, Label};

    fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
        let mut root = UiRoot::new(w, h);
        let app = root.mount(Some(Box::new(Application::new(w, h))), None);
        (root, app)
    }

    #[test]
    fn canvas_button_hosts_children_and_clicks() {
        let (mut root, app) = app_root(300.0, 200.0);
        let cb = root.mount(Some(Box::new(CanvasButton::new())), Some(app));
        root.tree.node_mut(cb).explicit = Size::new(150.0, 60.0);
        let child = root.mount(Some(Box::new(Label::new("Hi"))), Some(cb));
        root.tree.node_mut(child).pos = (4.0, 6.0);
        root.tree.node_mut(child).percent.w = 100.0;
        root.validate();
        // 子组件在 CanvasButton 内可按百分比伸展
        assert_eq!(root.tree.node(child).actual.w, 150.0);
        assert_eq!(root.tree.node(cb).actual, Size::new(150.0, 60.0));

        // 空白处命中 CanvasButton 自身并触发 Click（Application 把它放在 (0,0)）
        let hit = root.pointer_up(2.0, 2.0);
        assert_eq!(hit, Some(cb));
        let comp = root
            .component(cb)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<CanvasButton>())
            .unwrap();
        assert_eq!(comp.clicks(), 1);
    }

    #[test]
    fn window_shade_collapses_and_expands() {
        let (mut root, app) = app_root(300.0, 200.0);
        let ws = root.mount(Some(Box::new(WindowShade::new("Personal Information"))), Some(app));
        let content = root.mount(Some(Box::new(Label::new("First name"))), Some(ws));
        root.tree.node_mut(content).explicit = Size::new(200.0, 40.0);
        root.validate();
        let header = DEFAULT_HEADER_HEIGHT;
        assert_eq!(root.tree.node(ws).actual.h, header + 40.0);
        assert_eq!(root.tree.node(content).pos, (0.0, header));
        assert_eq!(root.tree.node(ws).text, "Personal Information");

        // 点击折叠
        let hit = root.pointer_up(5.0, 5.0);
        assert_eq!(hit, Some(ws));
        root.validate();
        assert_eq!(root.tree.node(ws).actual.h, header);
        let comp = root
            .component(ws)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<WindowShade>())
            .unwrap();
        assert!(!comp.opened);
        assert_eq!(comp.clicks_on_header, 1);

        // 再次点击展开
        root.pointer_up(5.0, 5.0);
        root.validate();
        assert_eq!(root.tree.node(ws).actual.h, header + 40.0);
    }

    #[test]
    fn flow_box_wraps_rows_with_gaps_and_align() {
        let (mut root, app) = app_root(300.0, 200.0);
        let fb = root.mount(Some(Box::new(FlowBox::new())), Some(app));
        root.tree.node_mut(fb).explicit = Size::new(100.0, 80.0);
        {
            let n = root.tree.node_mut(fb);
            n.style_overrides.insert("horizontalGap".into(), StyleValue::Number(5.0));
            n.style_overrides.insert("verticalGap".into(), StyleValue::Number(5.0));
        }
        let mut kids = Vec::new();
        for _ in 0..3 {
            let l = root.mount(Some(Box::new(Label::new("X"))), Some(fb));
            root.tree.node_mut(l).explicit = Size::new(40.0, 10.0);
            kids.push(l);
        }
        root.validate();
        // 40+5+40=85 <= 100 同行；第三个折到下一行 (0, 15)
        assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(kids[1]).pos, (45.0, 0.0));
        assert_eq!(root.tree.node(kids[2]).pos, (0.0, 15.0));
        // 测量高度 = 10 + 5 + 10 = 25
        assert!((root.tree.node(fb).measured.h - 25.0).abs() < 1e-3);
    }

    #[test]
    fn flow_box_center_and_right_alignment() {
        let (mut root, app) = app_root(300.0, 200.0);
        let fb = root.mount(Some(Box::new(FlowBox::new())), Some(app));
        root.tree.node_mut(fb).explicit = Size::new(100.0, 50.0);
        {
            let n = root.tree.node_mut(fb);
            n.style_overrides.insert("horizontalGap".into(), StyleValue::Number(0.0));
            n.style_overrides.insert("verticalGap".into(), StyleValue::Number(0.0));
            n.style_overrides.insert("horizontalAlign".into(), StyleValue::Str("center".into()));
            n.style_overrides.insert("verticalAlign".into(), StyleValue::Str("middle".into()));
        }
        let a = root.mount(Some(Box::new(Label::new("A"))), Some(fb));
        root.tree.node_mut(a).explicit = Size::new(40.0, 10.0);
        let b = root.mount(Some(Box::new(Label::new("B"))), Some(fb));
        root.tree.node_mut(b).explicit = Size::new(40.0, 10.0);
        root.validate();
        // 行宽 80，剩余 20，center → 起点 10；行高 10，行位置在 y=0（单行）
        assert_eq!(root.tree.node(a).pos, (10.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (50.0, 0.0));
    }

    #[test]
    fn flow_container_uses_same_layout() {
        let (mut root, app) = app_root(300.0, 200.0);
        let fc = root.mount(Some(Box::new(FlowContainer::new())), Some(app));
        root.tree.node_mut(fc).explicit = Size::new(50.0, 60.0);
        {
            let n = root.tree.node_mut(fc);
            n.style_overrides.insert("horizontalGap".into(), StyleValue::Number(0.0));
            n.style_overrides.insert("verticalGap".into(), StyleValue::Number(2.0));
        }
        let a = root.mount(Some(Box::new(Label::new("A"))), Some(fc));
        root.tree.node_mut(a).explicit = Size::new(30.0, 10.0);
        let b = root.mount(Some(Box::new(Label::new("B"))), Some(fc));
        root.tree.node_mut(b).explicit = Size::new(30.0, 10.0);
        root.validate();
        // 30+30>50 换行
        assert_eq!(root.tree.node(a).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (0.0, 12.0));
    }

    #[test]
    fn prompting_text_input_shows_and_hides_prompt() {
        let (mut root, app) = app_root(300.0, 200.0);
        let id = root.mount(
            Some(Box::new(PromptingTextInput::new().with_prompt("Password"))),
            Some(app),
        );
        root.validate();
        assert_eq!(root.tree.node(id).text, "Password");

        // 聚焦 → prompt 消失
        root.dispatch(Event::with_target(EventKind::FocusIn, id));
        root.flush_events();
        assert_eq!(root.tree.node(id).text, "");
        assert_eq!(
            root.component(id)
                .and_then(|c| c.as_any())
                .and_then(|a| a.downcast_ref::<PromptingTextInput>())
                .unwrap()
                .focused,
            true
        );

        // 失焦且无文本 → prompt 回来
        root.dispatch(Event::with_target(EventKind::FocusOut, id));
        root.flush_events();
        assert_eq!(root.tree.node(id).text, "Password");

        // 密码模式：非空文本显示为 *，失焦后仍显示密码掩码
        {
            let c = root
                .component_mut(id)
                .and_then(|c| c.as_any_mut())
                .and_then(|a| a.downcast_mut::<PromptingTextInput>())
                .unwrap();
            c.display_as_password = true;
            c.text = "abc".into();
            c.focused = false;
        }
        root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
        root.validate();
        assert_eq!(root.tree.node(id).text, "***");
    }

    #[test]
    fn prompting_text_area_prompt_and_registry() {
        let (mut root, app) = app_root(300.0, 200.0);
        let ta = root.mount(
            Some(Box::new(PromptingTextArea::new().with_prompt("Describe yourself..."))),
            Some(app),
        );
        root.validate();
        assert_eq!(root.tree.node(ta).text, "Describe yourself...");
        assert_eq!(root.tree.node(ta).actual.h, 60.0);

        let mut reg = ClassRegistry::new();
        register_flexlib(&mut reg);
        for name in [
            CANVAS_BUTTON,
            WINDOW_SHADE,
            FLOW_BOX,
            FLOW_CONTAINER,
            PROMPTING_TEXT_INPUT,
            PROMPTING_TEXT_AREA,
            ADVANCED_DATA_GRID,
        ] {
            assert!(reg.contains(name), "missing {name}");
            let c = create_flexlib(name).expect(name);
            assert_eq!(c.class_name(), name);
            assert!(reg.create(name).is_some());
        }
        assert!(create_flexlib("flexlib.controls.Nope").is_none());
    }

    #[test]
    fn base64_image_decodes_and_sizes() {
        // 1x1 PNG (最小合法 PNG 头部 + IHDR 宽高 1x1)
        let png: Vec<u8> = vec![
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, // signature
            0, 0, 0, 13, b'I', b'H', b'D', b'R',
            0, 0, 0, 1, // width=1
            0, 0, 0, 1, // height=1
            8, 6, 0, 0, 0,
        ];
        assert_eq!(decode_base64("SGVsbG8="), Some(b"Hello".to_vec()));
        assert_eq!(decode_base64("!!!"), None);
        let dims = png_dimensions(&png).unwrap();
        assert_eq!(dims, (1.0, 1.0));
        assert_eq!(parse_data_uri("data:image/png;base64,SGVsbG8=").unwrap().0, "image/png");

        // 手工构造 data URI 便于测试真实解码路径
        let b64 = {
            const TBL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut out = String::new();
            for chunk in png.chunks(3) {
                let b0 = chunk[0] as u32;
                let b1 = *chunk.get(1).unwrap_or(&0) as u32;
                let b2 = *chunk.get(2).unwrap_or(&0) as u32;
                let n = (b0 << 16) | (b1 << 8) | b2;
                out.push(TBL[((n >> 18) & 63) as usize] as char);
                out.push(TBL[((n >> 12) & 63) as usize] as char);
                out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
                out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
            }
            out
        };
        let mut root = UiRoot::new(100.0, 100.0);
        let app = root.mount(Some(Box::new(Application::new(100.0, 100.0))), None);
        let id = root.mount(
            Some(Box::new(Base64Image::from_data_uri(format!("data:image/png;base64,{b64}")))),
            Some(app),
        );
        root.validate();
        let comp = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Base64Image>())
            .unwrap();
        assert_eq!(comp.byte_len(), png.len());
        assert_eq!(comp.mime, "image/png");
        assert_eq!((comp.img_width, comp.img_height), (1.0, 1.0));
        assert_eq!(root.tree.node(id).actual, Size::new(1.0, 1.0));
        // 显式宽高布置
        root.tree.node_mut(id).explicit = Size::new(64.0, 48.0);
        root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(64.0, 48.0));
    }

    #[test]
    fn image_map_lays_out_hotspots() {
        let mut root = UiRoot::new(200.0, 150.0);
        let app = root.mount(Some(Box::new(Application::new(200.0, 150.0))), None);
        let mut map = ImageMap::new();
        map.src_width = 100.0;
        map.src_height = 50.0;
        map.add_hotspot(Hotspot::new(10.0, 10.0, 20.0, 10.0, "A"));
        map.add_hotspot(Hotspot::new(50.0, 30.0, 20.0, 10.0, "B"));
        let id = root.mount(Some(Box::new(map)), Some(app));
        root.tree.node_mut(id).explicit = Size::new(200.0, 100.0); // 2x 缩放
        root.validate();
        let kids = root.tree.node(id).children.clone();
        assert_eq!(kids.len(), 2);
        assert_eq!(root.tree.node(kids[0]).pos, (20.0, 20.0));
        assert_eq!(root.tree.node(kids[0]).actual, Size::new(40.0, 20.0));
        assert_eq!(root.tree.node(kids[1]).pos, (100.0, 60.0));
        // 命中热点
        let hit = root.pointer_up(25.0, 25.0);
        assert_eq!(hit, Some(kids[0]));
    }

    #[test]
    fn advanced_form_vertical_rows() {
        let mut root = UiRoot::new(300.0, 200.0);
        let app = root.mount(Some(Box::new(Application::new(300.0, 200.0))), None);
        let form = root.mount(Some(Box::new(AdvancedForm::new())), Some(app));
        root.tree.node_mut(form).explicit = Size::new(240.0, 100.0);
        let a = root.mount(Some(Box::new(Label::new("First name"))), Some(form));
        root.tree.node_mut(a).explicit = Size::new(120.0, 20.0);
        let b = root.mount(Some(Box::new(Label::new("Last name"))), Some(form));
        root.tree.node_mut(b).explicit = Size::new(120.0, 20.0);
        root.validate();
        // 控件列在 label_width=80 右侧，行间距 6
        assert_eq!(root.tree.node(a).pos, (80.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (80.0, 26.0));
        assert_eq!(root.tree.node(form).actual, Size::new(240.0, 100.0));
    }

    #[test]
    fn highlighter_finds_all_matches() {
        let mut root = UiRoot::new(200.0, 100.0);
        let app = root.mount(Some(Box::new(Application::new(200.0, 100.0))), None);
        let mut hl = Highlighter::new().with_text("Rust flash Flex FLASH");
        hl.set_search("flash");
        assert_eq!(hl.match_count(), 2);
        assert_eq!(hl.highlights(), &[5..10, 16..21]);
        assert_eq!(Finder::find_next_from("abcABC", "ABC", 0, true), Some(3..6));
        assert_eq!(Finder::find_next_from("abcABC", "ABC", 0, false), Some(0..3));
        assert_eq!(Finder::find_all("aaaa", "aa", true), vec![0..2, 2..4]);
        assert_eq!(StringBoundaries::word_at("hello world", 7), 6..11);
        let id = root.mount(Some(Box::new(hl)), Some(app));
        root.validate();
        assert_eq!(root.tree.node(id).text, "Rust flash Flex FLASH");
        assert!(root.tree.node(id).measured.w > 0.0);
    }

    #[test]
    fn vertical_menu_bar_min_width_and_stacking() {
        let mut root = UiRoot::new(200.0, 150.0);
        let app = root.mount(Some(Box::new(Application::new(200.0, 150.0))), None);
        let mb = VerticalMenuBar::new().with_items(vec!["File".into(), "Longer Item".into()]);
        let expect_w = mb.min_width();
        assert!(expect_w >= 11.0 * 12.0 * 0.55);
        let id = root.mount(Some(Box::new(mb)), Some(app));
        root.validate();
        assert_eq!(root.tree.node(id).measured.w, expect_w);
        let kids = root.tree.node(id).children.clone();
        assert_eq!(kids.len(), 2);
        // 堆叠：item_height=22, padding_y=4
        assert_eq!(root.tree.node(kids[0]).pos, (8.0, 4.0));
        assert_eq!(root.tree.node(kids[1]).pos, (8.0, 26.0));
        assert_eq!(root.tree.node(id).measured.h, 4.0 + 22.0 * 2.0 + 4.0);
        // 点击菜单项
        let hit = root.pointer_up(10.0, 10.0);
        assert_eq!(hit, Some(kids[0]));
    }

    #[test]
    fn registry_covers_second_batch() {
        let mut reg = ClassRegistry::new();
        register_flexlib(&mut reg);
        for name in [
            BASE64_IMAGE,
            IMAGE_MAP,
            ADVANCED_FORM,
            HIGHLIGHTER,
            VERTICAL_MENU_BAR,
        ] {
            assert!(reg.contains(name), "missing {name}");
            let c = create_flexlib(name).expect(name);
            assert_eq!(c.class_name(), name);
            assert!(reg.create(name).is_some());
        }
    }
}
