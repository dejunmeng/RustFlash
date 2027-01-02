//! Flexlib Demos：可导航浏览各个 Legacy flexlib 示例的 Rust Flex 应用。
//!
//! 左侧示例列表 + 顶部上一个/下一个 + 右侧示例内容区；页面实现与 Legacy `examples/`
//! 对应，可编译为 wasm（`web/FlexDemos.html`）和 Windows EXE（`dist/flex_demos.exe`）。

use rustflash_flex::flexlib::{
    AccordionHeaderLocation, AdobeFlowLayout, AdvancedColumnGroup, AdvancedDataGrid, AdvancedForm,
    AdvancedSelectionMode, Area, Base64Image, FOOTER_TEXT_FIELD,
    ButtonScrollingCanvas, CanvasButton, ConvertibleTreeList,
    format_cell_value, sorted_indices_for_rows, DataGrid, DataGridColumn, DataGridScrollBar, Docker, DockableToolBar, DragScrollingCanvas, EnhancedButtonSkin, Fire, FlowBox,
    FlowContainer, HAccordion, HSlider, Highlighter, HorizontalAxisDataSelector,
    IconLoader, ImageMap, MDICanvas, MDIDragSession, MDIManager, MDIWindow, MDIWindowHit,
    PopUpToolBar, PromptingTextArea, PromptingTextInput,
    ScheduleViewer, ScrollableArrowMenu, ScrollableMenu, ScrollableMenuBar,
    ScrollablePopUpMenuButton, SliderHighlightSkin, SliderThumbHighlightSkin, SuperTabBar,
    SuperTabNavigator, TabPopUpButtonSkin, Timeline, TreeGrid, VAccordion, VSlider,
    VerticalMenuBar, WindowShade, row_of, GROUP_HEADER_TEXT_FIELD,
};
use rustflash_flex::typed_ui::{
    button, checkbox, column, combo_box, container, custom, custom_with, list, rgb, row,
    text, text_input, Align, DragPhase, Element, HoverPhase, Length,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};

static INITIAL_PAGE: AtomicI32 = AtomicI32::new(0);

/// 设置下一次 `rf_flex_init` 使用的初始示例页（供对比页/URL 参数联动）。
#[no_mangle]
pub extern "C" fn rf_flex_set_initial_page(page: i32) {
    INITIAL_PAGE.store(page, Ordering::Relaxed);
}

/// 每个 Rust 示例页对应的 Legacy 示例目录/名称（用于 Ruffle 对比）。
pub const SAMPLE_NAMES: &[&str] = &[
    "CanvasButton",
    "WindowShade",
    "FlowBox / FlowContainer",
    "PromptingTextInput",
    "DraggableSlider (HSlider/VSlider)",
    "HAccordion / VAccordion",
    "SuperTabNavigator",
    "DockingToolBar (Docker)",
    "DragCanvas (ScrollingCanvas)",
    "ScrollableMenus",
    "VerticalMenuBar",
    "TreeGrid",
    "ConvertibleTreeList",
    "MDI",
    "SchedulingFramework",
    "AdvancedForm / Highlighter",
    "Base64Image / Fire / IconLoader / ImageMap",
    "Charts / Skins / Layout",
    "PopUpToolBar",
    "Tweener",
    "DataGrid (AdvancedDataGrid)",
    "DataGrid 5000×20 Performance",
    "AdvancedDataGrid Complex Header (CNBlogs)",
];

/// 每个示例页对应的 Legacy 示例 SWF 相对路径（Ruffle 对比页使用）。
pub const SAMPLE_SWFS: &[&str] = &[
    "CanvasButton/CanvasButton_Sample.swf",
    "WindowShade/WindowShade_Sample.swf",
    "FlowBox/FlowBox_Sample.swf",
    "PromptingTextInput/PromptingTextInput_Sample.swf",
    "DraggableSlider/Slider_Sample.swf",
    "HAccordion/HAccordion_Sample.swf",
    "SuperTabNavigator/SuperTabNavigator_Sample.swf",
    "DockingToolBar/DockingToolBar_Sample.swf",
    "DragCanvas/DragCanvas_Sample.swf",
    "ScrollableMenus/ScrollableMenu_Sample.swf",
    "VerticalMenuBar/VerticalMenu_Sample.swf",
    "TreeGrid/TreeGrid_Sample.swf",
    "ConvertibleTreeList/ConvertibleTreeList_Sample.swf",
    "MDI/MDI_Sample.swf",
    "SchedulingFramework/ScheduleViewer1_Sample.swf",
    "AdvancedForm/AdvancedForm_Sample.swf",
    "Base64Image/Base64Image_Sample.swf",
    "EnhancedButtonSkin/EnhancedButton_Sample.swf",
    "PopUpToolBar/PopUpToolBar_Sample.swf",
    "Tweener/tweener.swc",
    "AdvancedDataGrid/FormatStringDemo.swf",
    "AdvancedDataGrid/FormatDataDemo.swf",
    // 该复杂表头示例来自 CNBlogs，没有对应的 Legacy SWF。
    "",
];

/// 侧栏显示的简短示例名（避免过长名称被列表列宽裁切）。
pub const DEMO_LABELS: &[&str] = &[
    "CanvasButton",
    "WindowShade",
    "FlowBox / Container",
    "PromptingTextInput",
    "DraggableSlider",
    "H/V Accordion",
    "SuperTabNavigator",
    "DockingToolBar",
    "DragCanvas",
    "ScrollableMenus",
    "VerticalMenuBar",
    "TreeGrid",
    "ConvertibleTreeList",
    "MDI",
    "SchedulingFramework",
    "AdvancedForm",
    "Base64Image / Fire",
    "Charts / Skins / Layout",
    "PopUpToolBar",
    "Tweener",
    "DataGrid",
    "DataGrid 5000×20",
    "Complex Header",
];

pub const DATAGRID_PERF_ROWS: usize = 5000;
pub const DATAGRID_PERF_COLS: usize = 20;
pub const DATAGRID_PERF_VISIBLE_ROWS: usize = 15;

#[derive(Clone, Debug, Default)]
pub struct DataGridPerfMetrics {
    pub generated_ms: f64,
    pub sorted_ms: f64,
    pub formatted_ms: f64,
    pub visible_build_ms: f64,
    pub rows: usize,
    pub columns: usize,
    pub cells: usize,
    pub rendered_cells: usize,
    pub checksum: u64,
    pub last_run: bool,
}

/// 大数据量 Demo 的惰性状态。`Rc` lets the view share the 5000×20 data set
/// without cloning 100,000 cells on every rebuild; `RefCell` allows the
/// immutable view to initialize it only when this page is first opened.
#[derive(Clone, Debug, Default)]
pub struct DataGridPerfState {
    pub rows: Option<Rc<Vec<rustflash_flex::flexlib::DataRow>>>,
    pub order: Vec<usize>,
    /// 缓存“分组标题 + 数据行”的显示序列，滚动时无需重新遍历 5000 行。
    display_entries: Vec<DataGridDisplayEntry>,
    pub selected_row: Option<usize>,
    pub sort_column: Option<usize>,
    pub sort_descending: bool,
    /// 第一个可见的显示行（分组标题也占一个显示行），而不是分页页码。
    pub scroll_offset: usize,
    /// 高分辨率滚轮累计的行数余数；一个标准滚轮 notch 滚动 3 行。
    wheel_remainder: f32,
    /// 0=不分组，1=年龄段，2=薪资区间，3=C10 分类。
    pub group_mode: usize,
    /// 已折叠的分组键；折叠后保留组标题，但不显示该组的数据行。
    pub collapsed_groups: BTreeSet<String>,
    /// 0=全部字段，1..=20 对应 f00..f19。
    pub filter_field: usize,
    pub filter_text: String,
    pub metrics: DataGridPerfMetrics,
}

#[derive(Clone, Debug)]
enum DataGridDisplayEntry {
    Group { label: String, count: usize },
    Row(usize),
}

#[derive(Clone, Debug)]
pub struct SamplesState {
    pub page: usize,
    pub canvas_clicks: u32,
    pub shade_open: bool,
    pub shade_clicks: u32,
    pub form_submitted: u32,
    pub form_name: String,
    pub slider_value: f64,
    pub color_index: usize,
    // 各示例页的可交互状态（用于 iced 重建后恢复并反馈）。
    pub prompt_focus: Option<usize>,
    pub accordion_h: usize,
    pub accordion_v: usize,
    pub supertab: usize,
    pub supertab_bar: usize,
    pub docker: usize,
    pub toolbar_docked: bool,
    pub drag_scroll_x: f32,
    pub drag_scroll_y: f32,
    /// 拖拽平移起点：(按下本地 x, y, 按下时 offset_x, offset_y)。
    pub drag_pan_start: Option<(f32, f32, f32, f32)>,
    pub btn_scroll_x: f32,
    pub btn_scroll_y: f32,
    pub menu1: Option<usize>,
    pub menu2_sel: Option<usize>,
    pub menu2_scroll: usize,
    pub menubar: Option<usize>,
    pub popup_open: bool,
    pub popup_sel: Option<usize>,
    pub vmenu: Option<usize>,
    pub treegrid_row: Option<usize>,
    pub datagrid_selected: Option<usize>,
    pub datagrid_sort_col: Option<usize>,
    pub datagrid_sort_desc: bool,
    pub datagrid_perf: Rc<RefCell<DataGridPerfState>>,
    /// AdvancedDataGrid 示例独立保存组件状态，避免 view 重建时丢失选择/折叠/分页。
    pub advanced_grid: Rc<RefCell<AdvancedDataGrid>>,
    /// CNBlogs 复杂表头示例独立状态，避免与普通 AdvancedDataGrid 示例混用。
    pub complex_grid: Rc<RefCell<AdvancedDataGrid>>,
    /// TreeGrid 已展开的分支行索引（默认全部展开：Root 与 Nested）。
    pub treegrid_open: Vec<usize>,
    pub convertible_sel: Option<usize>,
    pub convertible_expanded: bool,
    /// ConvertibleTreeList 显示模式索引：0=TREE 1=FULL_LIST 2=ICON_LIST 3=TEXT_LIST。
    pub convertible_mode: usize,
    /// MDI 示例页：窗口管理器、当前拖动/缩放会话与事件监视器。
    pub mdi: MDIManager,
    pub mdi_drag: Option<MDIDragSession>,
    pub mdi_log: Vec<String>,
    pub mdi_show_log: bool,
    pub mdi_confirm_close: bool,
    pub mdi_pending_close: Option<usize>,
    pub mdi_tile_padding_text: String,
    pub mdi_snap_distance_text: String,
    pub mdi_effect: usize,
    pub timeline_time: f32,
    pub schedule_sel: Option<usize>,
    pub fire_heat: f32,
    pub hotspot: Option<usize>,
    pub area_clicks: u32,
    pub chart_sel: Option<usize>,
    pub highlighter_step: usize,
    pub icon_clicks: u32,
    pub popup_toolbar_open: bool,
    pub popup_toolbar_sel: Option<usize>,
    /// Tweener 演示页：补间引擎、圆目标（x/radius）与视图快照。
    pub tweener_engine: std::rc::Rc<std::cell::RefCell<rustflash_flex::tweener::Tweener>>,
    pub tweener_circle: rustflash_flex::tweener::TweenTargetRef,
    pub tweener_circle_x: f64,
    pub tweener_circle_radius: f64,
    pub tweener_animating: bool,
    /// 0=空闲，1=向右（x→728、半径增大），2=返回原点（x→20、半径缩小）。
    pub tweener_phase: u8,
    pub tweener_transition: usize,
}

impl Default for SamplesState {
    fn default() -> Self {
        Self {
            page: 0,
            canvas_clicks: 0,
            shade_open: true,
            shade_clicks: 0,
            form_submitted: 0,
            form_name: "Biology".to_string(),
            slider_value: 25.0,
            color_index: 0,
            prompt_focus: None,
            accordion_h: 0,
            accordion_v: 0,
            supertab: 0,
            supertab_bar: 0,
            docker: 0,
            toolbar_docked: true,
            drag_scroll_x: 0.0,
            drag_scroll_y: 0.0,
            drag_pan_start: None,
            btn_scroll_x: 0.0,
            btn_scroll_y: 0.0,
            menu1: None,
            menu2_sel: None,
            menu2_scroll: 0,
            menubar: None,
            popup_open: false,
            popup_sel: None,
            vmenu: None,
            treegrid_row: None,
            datagrid_selected: None,
            datagrid_sort_col: None,
            datagrid_sort_desc: false,
            datagrid_perf: Rc::new(RefCell::new(DataGridPerfState::default())),
            advanced_grid: Rc::new(RefCell::new(advanced_grid_demo())),
            complex_grid: Rc::new(RefCell::new(complex_grid_demo())),
            treegrid_open: vec![0, 3],
            convertible_sel: None,
            convertible_expanded: true,
            convertible_mode: 0,
            mdi: demo_mdi_manager(),
            mdi_drag: None,
            mdi_log: Vec::new(),
            mdi_show_log: true,
            mdi_confirm_close: false,
            mdi_pending_close: None,
            mdi_tile_padding_text: "10".into(),
            mdi_snap_distance_text: "16".into(),
            mdi_effect: 0,
            timeline_time: 0.0,
            schedule_sel: None,
            fire_heat: 0.0,
            hotspot: None,
            area_clicks: 0,
            chart_sel: None,
            highlighter_step: 0,
            icon_clicks: 0,
            popup_toolbar_open: false,
            popup_toolbar_sel: None,
            tweener_engine: std::rc::Rc::new(std::cell::RefCell::new(rustflash_flex::tweener::Tweener::new())),
            tweener_circle: {
                let target: rustflash_flex::tweener::TweenTargetRef = std::rc::Rc::new(std::cell::RefCell::new(
                    rustflash_flex::tweener::TweenObject::new().with("x", 20.0).with("radius", 12.0),
                ));
                target
            },
            tweener_circle_x: 20.0,
            tweener_circle_radius: 12.0,
            tweener_animating: false,
            tweener_phase: 0,
            tweener_transition: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Noop,
    Select(usize),
    Prev,
    Next,
    CanvasClick,
    ToggleShade,
    SubmitForm,
    StepSlider(f64),
    ColorPicked(rustflash_flex::core::Color),
    PromptFocus(Option<usize>),
    AccordionH(usize),
    AccordionV(usize),
    SuperTab(usize),
    SuperTabBar(usize),
    Docker(usize),
    ToggleToolbar,
    DragPan(DragPhase, f32, f32),
    ButtonScroll(f32, f32),
    Menu1(usize),
    Menu2Sel(usize),
    Menu2Scroll(usize),
    MenuBar(usize),
    PopupToggle,
    PopupToolbarToggle,
    PopupToolbarSelect(usize),
    VerticalMenu(usize),
    TreeGridRow(usize),
    TreeGridToggle(usize),
    DataGridSelect(usize),
    DataGridSort(usize),
    AdvancedGridClick(f32, f32, bool, bool),
    AdvancedGridMode(usize),
    AdvancedGridSelectAll,
    AdvancedGridPage(isize),
    AdvancedGridFilter(String),
    ComplexGridClick(f32, f32, bool, bool),
    ComplexGridHover(Option<usize>),
    ComplexGridSelectAll,
    ComplexGridClear,
    DataGridPerfSelect(usize),
    DataGridPerfSort(usize),
    DataGridPerfGroup(usize),
    DataGridPerfToggleGroup(String),
    DataGridPerfFilterField(usize),
    DataGridPerfFilterText(String),
    DataGridPerfClearFilter,
    DataGridPerfScroll(usize),
    DataGridPerfScrollBy(isize),
    DataGridPerfWheel(f32),
    DataGridPerfRun,
    Convertible(usize),
    ConvertibleRoot,
    ConvertibleMode(usize),
    MDIPointer(DragPhase, f32, f32),
    MDIAdd,
    MDICascade,
    MDITile(bool),
    MDIShowAll,
    MDITilePadding(String),
    MDISnapDistance(String),
    MDIToggleLog,
    MDIToggleConfirmClose,
    MDIConfirmCloseYes,
    MDIConfirmCloseNo,
    MDIEffect(usize),
    TimelineAt(f32),
    ScheduleRow(usize),
    FireClick,
    Hotspot(Option<usize>),
    AreaClick,
    ChartPoint(usize),
    HighlighterClick,
    IconClick,
    TweenerPrev,
    TweenerNext,
    TweenerPlay,
    TweenerStop,
    TweenerStep,
    TweenerReset,
    /// 宿主动画时钟（原生 WM_TIMER / Web setInterval），推进 `dt_ms`。
    TweenerTick(f64),
}

pub fn update(state: &mut SamplesState, message: Message) {
    match message {
        Message::Select(i) => {
            if i < SAMPLE_NAMES.len() {
                state.page = i;
                state.color_index = 0;
                state.prompt_focus = None;
                state.complex_grid.borrow_mut().set_rollover_row(None);
            }
        }
        Message::Prev => {
            if state.page == 0 {
                state.page = SAMPLE_NAMES.len() - 1;
            } else {
                state.page -= 1;
            }
            state.prompt_focus = None;
            state.complex_grid.borrow_mut().set_rollover_row(None);
        }
        Message::Next => {
            state.page = (state.page + 1) % SAMPLE_NAMES.len();
            state.prompt_focus = None;
            state.complex_grid.borrow_mut().set_rollover_row(None);
        }
        Message::CanvasClick => state.canvas_clicks += 1,
        Message::ToggleShade => {
            state.shade_open = !state.shade_open;
            state.shade_clicks += 1;
        }
        Message::SubmitForm => state.form_submitted += 1,
        Message::StepSlider(v) => state.slider_value = v,
        Message::Noop => {}
        Message::ColorPicked(_) => {
            state.color_index = (state.color_index + 1) % 6;
        }
        Message::PromptFocus(i) => {
            state.prompt_focus = i;
        }
        Message::AccordionH(i) => state.accordion_h = i.min(2),
        Message::AccordionV(i) => state.accordion_v = i.min(2),
        Message::SuperTab(i) => state.supertab = i.min(3),
        Message::SuperTabBar(i) => state.supertab_bar = i.min(5),
        Message::Docker(i) => state.docker = i.min(2),
        Message::ToggleToolbar => state.toolbar_docked = !state.toolbar_docked,
        Message::DragPan(phase, x, y) => {
            // Legacy DragScrollingCanvas：按下记录起点，移动时
            // offset = 起点 offset - 指针位移（内容跟手平移）。
            match phase {
                DragPhase::Start | DragPhase::DoubleClick => {
                    state.drag_pan_start = Some((x, y, state.drag_scroll_x, state.drag_scroll_y));
                }
                DragPhase::Move => {
                    if let Some((sx, sy, ox, oy)) = state.drag_pan_start {
                        state.drag_scroll_x = (ox - (x - sx)).clamp(0.0, 560.0);
                        state.drag_scroll_y = (oy - (y - sy)).clamp(0.0, 450.0);
                    }
                }
                DragPhase::End => {
                    state.drag_pan_start = None;
                }
            }
        }
        Message::ButtonScroll(x, y) => {
            state.btn_scroll_x = x.clamp(0.0, 560.0);
            state.btn_scroll_y = y.clamp(0.0, 450.0);
        }
        Message::Menu1(i) => state.menu1 = Some(i.min(9)),
        Message::Menu2Sel(i) => state.menu2_sel = Some(i.min(9)),
        Message::Menu2Scroll(p) => state.menu2_scroll = p.min(6),
        Message::MenuBar(i) => state.menubar = Some(i.min(9)),
        Message::PopupToggle => state.popup_open = !state.popup_open,
        Message::PopupToolbarToggle => state.popup_toolbar_open = !state.popup_toolbar_open,
        Message::PopupToolbarSelect(i) => state.popup_toolbar_sel = Some(i.min(4)),
        Message::VerticalMenu(i) => state.vmenu = Some(i.min(9)),
        Message::TreeGridRow(i) => state.treegrid_row = Some(i.min(4)),
        Message::DataGridSelect(i) => state.datagrid_selected = Some(i.min(7)),
        Message::DataGridSort(col) => {
            if state.datagrid_sort_col == Some(col) {
                state.datagrid_sort_desc = !state.datagrid_sort_desc;
            } else {
                state.datagrid_sort_col = Some(col);
                state.datagrid_sort_desc = false;
            }
        }
        Message::AdvancedGridClick(x, y, shift, ctrl) => {
            state.advanced_grid.borrow_mut().click_at_with_modifiers(x, y, shift, ctrl);
        }
        Message::AdvancedGridMode(mode) => {
            let mode = match mode {
                0 => AdvancedSelectionMode::SingleRow,
                1 => AdvancedSelectionMode::MultipleRows,
                _ => AdvancedSelectionMode::MultipleCells,
            };
            let mut grid = state.advanced_grid.borrow_mut();
            grid.selection_mode = mode;
            grid.clear_selection();
        }
        Message::AdvancedGridSelectAll => {
            state.advanced_grid.borrow_mut().select_all();
        }
        Message::AdvancedGridPage(delta) => {
            let mut grid = state.advanced_grid.borrow_mut();
            if delta >= 0 {
                grid.next_page();
            } else {
                grid.previous_page();
            }
        }
        Message::AdvancedGridFilter(text) => {
            state.advanced_grid.borrow_mut().set_filter(Some("department".into()), text);
        }
        Message::ComplexGridClick(x, y, shift, ctrl) => {
            state.complex_grid.borrow_mut().click_at_with_modifiers(x, y, shift, ctrl);
        }
        Message::ComplexGridHover(row) => {
            state.complex_grid.borrow_mut().set_rollover_row(row);
        }
        Message::ComplexGridSelectAll => {
            state.complex_grid.borrow_mut().select_all();
        }
        Message::ComplexGridClear => {
            state.complex_grid.borrow_mut().clear_selection();
        }
        Message::DataGridPerfSelect(row) => datagrid_perf_select(state, row),
        Message::DataGridPerfSort(col) => datagrid_perf_sort(state, col),
        Message::DataGridPerfGroup(mode) => datagrid_perf_group(state, mode),
        Message::DataGridPerfToggleGroup(label) => datagrid_perf_toggle_group(state, label),
        Message::DataGridPerfFilterField(field) => datagrid_perf_filter_field(state, field),
        Message::DataGridPerfFilterText(value) => datagrid_perf_filter_text(state, value),
        Message::DataGridPerfClearFilter => datagrid_perf_clear_filter(state),
        Message::DataGridPerfScroll(offset) => datagrid_perf_scroll(state, offset),
        Message::DataGridPerfScrollBy(delta) => datagrid_perf_scroll_by(state, delta),
        Message::DataGridPerfWheel(delta) => datagrid_perf_wheel(state, delta),
        Message::DataGridPerfRun => run_datagrid_perf_test(state),
        Message::TreeGridToggle(i) => {
            if state.treegrid_open.contains(&i) {
                state.treegrid_open.retain(|&x| x != i);
            } else {
                state.treegrid_open.push(i);
            }
        }
        Message::Convertible(i) => state.convertible_sel = Some(i.min(4)),
        Message::ConvertibleMode(m) => state.convertible_mode = m.min(3),
        Message::ConvertibleRoot => {
            state.convertible_sel = Some(0);
            state.convertible_expanded = !state.convertible_expanded;
        }
        Message::MDIPointer(phase, x, y) => mdi_pointer(state, phase, x, y),
        Message::MDIAdd => mdi_add_window(state),
        Message::MDICascade => {
            state.mdi.cascade();
            state.mdi_pending_close = None;
            mdi_log(state, "MDI", "cascade");
        }
        Message::MDITile(fill) => {
            let gap = state.mdi.tile_padding;
            state.mdi.tile(fill, gap);
            state.mdi_pending_close = None;
            mdi_log(state, "MDI", if fill { "tile + fill" } else { "tile" });
        }
        Message::MDIShowAll => {
            state.mdi.show_all_windows();
            state.mdi_pending_close = None;
            mdi_log(state, "MDI", "showAllWindows");
        }
        Message::MDITilePadding(s) => {
            state.mdi_tile_padding_text = s;
            state.mdi.tile_padding = parse_mdi_number(&state.mdi_tile_padding_text, 0.0, 100.0, 0.0);
        }
        Message::MDISnapDistance(s) => {
            state.mdi_snap_distance_text = s;
            state.mdi.snap_distance =
                parse_mdi_number(&state.mdi_snap_distance_text, 0.0, 100.0, 0.0);
        }
        Message::MDIToggleLog => state.mdi_show_log = !state.mdi_show_log,
        Message::MDIToggleConfirmClose => {
            state.mdi_confirm_close = !state.mdi_confirm_close;
            if !state.mdi_confirm_close {
                state.mdi_pending_close = None;
            }
        }
        Message::MDIConfirmCloseYes => {
            if let Some(idx) = state.mdi_pending_close.take() {
                if let Some(w) = state.mdi.window_list.get(idx) {
                    let title = w.title.clone();
                    state.mdi.remove(idx);
                    mdi_log(state, &title, "windowClose");
                }
            }
        }
        Message::MDIConfirmCloseNo => {
            state.mdi_pending_close = None;
        }
        Message::MDIEffect(i) => state.mdi_effect = i.min(2),
        Message::TimelineAt(t) => state.timeline_time = t,
        Message::ScheduleRow(i) => state.schedule_sel = Some(i.min(3)),
        Message::FireClick => state.fire_heat = (state.fire_heat + 0.1).min(1.0),
        Message::Hotspot(h) => state.hotspot = h,
        Message::AreaClick => state.area_clicks += 1,
        Message::ChartPoint(i) => state.chart_sel = Some(i.min(5)),
        Message::HighlighterClick => state.highlighter_step = (state.highlighter_step + 1) % 3,
        Message::IconClick => state.icon_clicks += 1,
        Message::TweenerPrev => {
            let total = rustflash_flex::tweener::equations::builtin_transitions().len();
            state.tweener_transition = (state.tweener_transition + total - 1) % total;
            reset_circle_demo(state);
        }
        Message::TweenerNext => {
            let total = rustflash_flex::tweener::equations::builtin_transitions().len();
            state.tweener_transition = (state.tweener_transition + 1) % total;
            reset_circle_demo(state);
        }
        Message::TweenerPlay => {
            reset_circle_demo(state);
            state.tweener_animating = true;
            start_circle_leg(state, true);
        }
        Message::TweenerStop => {
            state.tweener_animating = false;
            state.tweener_engine.borrow_mut().remove_all_tweens();
        }
        Message::TweenerStep => {
            if !state.tweener_animating {
                state.tweener_animating = true;
                start_circle_leg(state, true);
            }
            advance_circle(state, 100.0);
        }
        Message::TweenerTick(dt) => advance_circle(state, dt),
        Message::TweenerReset => reset_circle_demo(state),
    }
}

fn page_shell<M: 'static>(desc: &str, body: Element<M>) -> Element<M> {
    column![
        text(desc.to_string()).font_size(14.0).height(22.0).width(Length::Fill).text_color(rgb(70, 82, 100)),
        body,
    ]
    .spacing(6.0)
    .width(Length::Fill)
    .height(Length::Fill)
}

/// 圆动画：圆心起点 x=20（半径 12，左缘留 8px）→ 右移至 x=728
/// 同时半径增大到 64（右缘留 8px，舞台 800 宽全程不裁切），
/// 再返回原点并缩小；使用当前选中的过渡，播放时在两段间循环。
const CIRCLE_START_X: f64 = 20.0;
const CIRCLE_END_X: f64 = 728.0;
const CIRCLE_STAGE_W: f32 = 800.0;
const CIRCLE_START_R: f64 = 12.0;
const CIRCLE_END_R: f64 = 64.0;
const CIRCLE_LEG_SECONDS: f64 = 2.0;

fn reset_circle_demo(state: &mut SamplesState) {
    state.tweener_animating = false;
    state.tweener_phase = 0;
    state.tweener_engine.borrow_mut().remove_all_tweens();
    state.tweener_circle.borrow_mut().set_property("x", CIRCLE_START_X);
    state.tweener_circle.borrow_mut().set_property("radius", CIRCLE_START_R);
    state.tweener_circle_x = CIRCLE_START_X;
    state.tweener_circle_radius = CIRCLE_START_R;
}

fn start_circle_leg(state: &mut SamplesState, outbound: bool) {
    let transitions = rustflash_flex::tweener::equations::builtin_transitions();
    let (name, _) = transitions[state.tweener_transition % transitions.len()];
    state.tweener_phase = if outbound { 1 } else { 2 };
    let props = if outbound {
        rustflash_flex::tweener::TweenProps::new()
            .time(CIRCLE_LEG_SECONDS)
            .transition(name)
            .to("x", CIRCLE_END_X)
            .to("radius", CIRCLE_END_R)
    } else {
        rustflash_flex::tweener::TweenProps::new()
            .time(CIRCLE_LEG_SECONDS)
            .transition(name)
            .to("x", CIRCLE_START_X)
            .to("radius", CIRCLE_START_R)
    };
    state
        .tweener_engine
        .borrow_mut()
        .add_tween(state.tweener_circle.clone(), props);
}

/// 推进引擎时钟并同步视图快照；一段结束时自动衔接下一段（循环）。
fn advance_circle(state: &mut SamplesState, dt_ms: f64) {
    if !state.tweener_animating {
        return;
    }
    state.tweener_engine.borrow_mut().update_time(dt_ms);
    let circle = state.tweener_circle.borrow();
    state.tweener_circle_x = circle.get_property("x").unwrap_or(CIRCLE_START_X);
    state.tweener_circle_radius = circle.get_property("radius").unwrap_or(CIRCLE_START_R);
    drop(circle);
    if !state.tweener_engine.borrow().is_tweening(&state.tweener_circle, None) {
        start_circle_leg(state, state.tweener_phase != 1);
    }
}

/// Tweener 演示圆：半径由补间引擎驱动，皮肤 `tweenercircle` 绘制。
pub struct TweenerCircle {
    pub radius: f32,
}

impl TweenerCircle {
    pub fn new(radius: f64) -> Self {
        Self { radius: radius as f32 }
    }
}

impl rustflash_flex::core::Component for TweenerCircle {
    fn class_name(&self) -> &'static str {
        "TweenerCircle"
    }
    fn create_children(&mut self, id: rustflash_flex::core::NodeId, ctx: &mut rustflash_flex::core::BuildCtx) {
        ctx.tree.node_mut(id).style_overrides.insert(
            "radius".into(),
            rustflash_flex::core::StyleValue::Number(self.radius),
        );
    }
    fn measure(&mut self, _id: rustflash_flex::core::NodeId, _ctx: &mut rustflash_flex::core::LayoutCtx) -> rustflash_flex::core::Size {
        rustflash_flex::core::Size::new(self.radius * 2.0, self.radius * 2.0)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

fn p_tweener(state: &SamplesState) -> Element<Message> {
    use rustflash_flex::typed_ui::canvas;
    let transitions = rustflash_flex::tweener::equations::builtin_transitions();
    let total = transitions.len();
    let idx = state.tweener_transition % total;
    let (name, _) = transitions[idx];
    let phase = match state.tweener_phase {
        1 => "向右移动 · 半径增大",
        2 => "返回原点 · 半径缩小",
        _ => "待播放",
    };
    let r = state.tweener_circle_radius as f32;
    let cx = state.tweener_circle_x as f32;
    let stage_h = 200.0f32;
    let body = column![
        text(format!("过渡 #{}/{}：{}（圆：x 20 ↔ 728，半径 12 ↔ 64，每段 2 秒）", idx + 1, total, name))
            .font_size(14.0).height(20.0),
        row![
            button("◀ 上一个过渡").height(Length::Fixed(26.0)).on_press(Message::TweenerPrev),
            button(if state.tweener_animating { "⏸ 停止" } else { "▶ 播放" })
                .height(Length::Fixed(26.0))
                .on_press(if state.tweener_animating { Message::TweenerStop } else { Message::TweenerPlay }),
            button("单步 100ms").height(Length::Fixed(26.0)).on_press(Message::TweenerStep),
            button("重置").height(Length::Fixed(26.0)).on_press(Message::TweenerReset),
            button("下一个过渡 ▶").height(Length::Fixed(26.0)).on_press(Message::TweenerNext),
        ].spacing(8.0),
        canvas(vec![
            custom(TweenerCircle::new(state.tweener_circle_radius))
                .width(Length::Fixed(r * 2.0))
                .height(Length::Fixed(r * 2.0))
                .position(cx - r, stage_h * 0.5 - r),
        ])
        .width(Length::Fixed(480.0))
        .height(Length::Fixed(stage_h))
        .background(rgb(245, 247, 250)),
        text(format!(
            "圆心 x = {:.1} · 半径 = {:.1} · 阶段：{} · {}",
            state.tweener_circle_x,
            state.tweener_circle_radius,
            phase,
            if state.tweener_animating { "动画运行中（约 60fps 时钟）" } else { "已停止" }
        )).font_size(14.0).height(18.0),
        text("播放后圆从左向右移动并逐渐变大，回到原点后逐渐缩小，循环往复；切换过渡会重置。")
            .font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(8.0).width(Length::Fill);
    page_shell("Tweener 1.31.74：圆动画演示（caurina.transitions.Tweener 引擎驱动，Legacy: caurina.transitions.Tweener）。", body)
}

fn p_canvas_button(state: &SamplesState) -> Element<Message> {
    let mut cb1 = CanvasButton::new().with_label(format!("This is a crazy button!  ({})", state.canvas_clicks));
    cb1.font_size = 14.0;
    let cb2 = CanvasButton::new().with_label("Two icons!");
    let body = column![
        custom(cb1)
            .width(Length::Fixed(260.0))
            .height(Length::Fixed(64.0))
            .on_press(Message::CanvasClick),
        text(format!("CanvasButton 点击次数: {}", state.canvas_clicks)).font_size(14.0).height(22.0),
        custom(cb2).width(Length::Fixed(180.0)).height(Length::Fixed(52.0)),
        text("对应 Legacy: examples/CanvasButton/CanvasButton_Sample.swf").font_size(13.0).text_color(rgb(120, 130, 145)),
    ]
    .spacing(10.0).width(Length::Fill);
    page_shell("CanvasButton：可容纳子组件的按钮容器；点击按钮触发内部点击计数与类型化消息。", body)
}

fn p_window_shade(state: &SamplesState) -> Element<Message> {
    let mut ws = WindowShade::new(format!(
        "WindowShade {} — 点击标题栏折叠/展开",
        if state.shade_open { "▼" } else { "▶" }
    ));
    ws.opened = state.shade_open;
    let form = column![
        text("First name").font_size(13.0).height(16.0),
        text_input("John").value("John").height(Length::Fixed(24.0)).width(Length::Fill),
        text("Last name").font_size(13.0).height(16.0),
        text_input("Doe").value("Doe").height(Length::Fixed(24.0)).width(Length::Fill),
        text("Date of birth (mm/dd/yyyy)").font_size(13.0).height(16.0),
        text_input("01/01/2000").value("01/01/2000").height(Length::Fixed(24.0)).width(Length::Fill),
        text("SSN").font_size(13.0).height(16.0),
        text_input("000-00-0000").value("000-00-0000").height(Length::Fixed(24.0)).width(Length::Fill),
    ].spacing(4.0).padding(8.0).width(Length::Fill).height(Length::Fill);

    let body = column![
        custom_with(ws, vec![form])
            .width(Length::Fixed(460.0))
            .height(Length::Fixed(230.0))
            .on_press_at(|_, y| if y <= 22.0 { Message::ToggleShade } else { Message::Noop }),
        text(format!("WindowShade 折叠/展开回调: {}", state.shade_clicks)).font_size(14.0).height(20.0),
        text("对应 Legacy: examples/WindowShade/WindowShade_Sample.swf").font_size(13.0).text_color(rgb(120, 130, 145)),
    ].spacing(8.0).width(Length::Fill);
    page_shell("WindowShade：标题栏 + 可折叠内容区。", body)
}

fn flow_demo(center: bool) -> FlowBox {
    let mut fb = FlowBox::new();
    fb.layout.h_gap = Some(6.0);
    fb.layout.v_gap = Some(6.0);
    if center {
        fb.layout.h_align = rustflash_flex::core::HAlign::Center;
        fb.layout.v_align = rustflash_flex::core::VAlign::Middle;
    }
    fb
}

fn p_flow(state: &SamplesState) -> Element<Message> {
    let _ = state;
    let items = |_tag: &str| -> Vec<Element<Message>> {
        vec![
            button("Button").height(Length::Fixed(24.0)),
            text_input("TextInput").height(Length::Fixed(24.0)).width(Length::Fixed(110.0)),
            text("Label").font_size(14.0).height(24.0).width(Length::Fixed(50.0)),
            button("Another Button").height(Length::Fixed(24.0)),
            button("Button With a Longer Label").height(Length::Fixed(24.0)),
            text("Some Label").font_size(14.0).height(24.0).width(Length::Fixed(80.0)),
            text("Hello").font_size(14.0).height(24.0).width(Length::Fixed(50.0)).text_color(rgb(220, 0, 0)),
        ]
    };
    let body = row![
        column![
            text("FlowBox · hAlign=left, vAlign=top").font_size(14.0).height(20.0),
            custom_with(flow_demo(false), items("left")).width(Length::Fixed(300.0)).height(Length::Fixed(150.0)),
        ].spacing(4.0).width(Length::Fixed(310.0)),
        column![
            text("FlowBox · hAlign=center, vAlign=middle").font_size(14.0).height(20.0),
            custom_with(flow_demo(true), items("center")).width(Length::Fixed(300.0)).height(Length::Fixed(150.0)),
        ].spacing(4.0).width(Length::Fixed(310.0)),
        column![
            text("FlowContainer").font_size(14.0).height(20.0),
            custom_with(FlowContainer::new(), items("container")).width(Length::Fixed(300.0)).height(Length::Fixed(150.0)),
        ].spacing(4.0).width(Length::Fixed(310.0)),
    ].spacing(10.0).width(Length::Fill);
    page_shell("FlowBox / FlowContainer：按宽度自动换行的流式布局；对应 FlowBox_Sample.swf 与 FlowContainer_Sample.swf。", body)
}

fn p_prompting(state: &SamplesState) -> Element<Message> {
    let f = state.prompt_focus;
    let mut pwd = PromptingTextInput::new().with_prompt("Password");
    pwd.display_as_password = true;
    pwd.focused = f == Some(1);
    let mut a1 = PromptingTextInput::new().with_prompt("Address 1");
    a1.focused = f == Some(2);
    let mut a2 = PromptingTextInput::new().with_prompt("Address 2");
    a2.focused = f == Some(3);
    let mut city = PromptingTextInput::new().with_prompt("City");
    city.focused = f == Some(4);
    let mut st = PromptingTextInput::new().with_prompt("State");
    st.focused = f == Some(5);
    let mut zip = PromptingTextInput::new().with_prompt("Zip");
    zip.focused = f == Some(6);
    let mut desc = PromptingTextArea::new().with_prompt("Describe yourself...");
    desc.focused = f == Some(7);
    let body = column![
        row![
            text("Name:").width(Length::Fixed(80.0)).height(24.0),
            text_input("Full Name").height(Length::Fixed(24.0)).width(Length::Fixed(180.0)),
        ].spacing(8.0),
        row![
            text("Password:").width(Length::Fixed(80.0)).height(24.0),
            custom(pwd).width(Length::Fixed(180.0)).height(Length::Fixed(24.0)).on_press(Message::PromptFocus(Some(1))),
        ].spacing(8.0),
        row![
            text("Address:").width(Length::Fixed(80.0)).height(24.0),
            column![
                custom(a1).width(Length::Fixed(180.0)).height(Length::Fixed(24.0)).on_press(Message::PromptFocus(Some(2))),
                custom(a2).width(Length::Fixed(180.0)).height(Length::Fixed(24.0)).on_press(Message::PromptFocus(Some(3))),
            ].spacing(4.0),
        ].spacing(8.0),
        row![
            text("City / State / Zip:").width(Length::Fixed(120.0)).height(24.0),
            custom(city).width(Length::Fixed(100.0)).height(Length::Fixed(24.0)).on_press(Message::PromptFocus(Some(4))),
            custom(st).width(Length::Fixed(50.0)).height(Length::Fixed(24.0)).on_press(Message::PromptFocus(Some(5))),
            custom(zip).width(Length::Fixed(60.0)).height(Length::Fixed(24.0)).on_press(Message::PromptFocus(Some(6))),
        ].spacing(6.0),
        row![
            text("Self-description:").width(Length::Fixed(100.0)).height(70.0),
            custom(desc).width(Length::Fixed(240.0)).height(Length::Fixed(70.0)).on_press(Message::PromptFocus(Some(7))),
        ].spacing(8.0),
        text(format!("当前焦点字段: {}", match f { Some(i) => format!("#{i}（点击同一字段取消焦点）"), None => "无".into() }))
            .font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(8.0).width(Length::Fill);
    page_shell("PromptingTextInput / PromptingTextArea：空文本时显示 prompt 占位提示，点击切换焦点并隐藏/恢复占位。", body)
}

fn p_sliders(state: &SamplesState) -> Element<Message> {
    let mut hs = HSlider::new();
    hs.set_value(state.slider_value as f32);
    let mut vs = VSlider::new();
    vs.set_value(state.slider_value as f32);
    let body = row![
        column![
            text(format!("Horizontal  value={:.0}", state.slider_value)).font_size(14.0).height(20.0),
            custom(hs).width(Length::Fixed(260.0)).height(Length::Fixed(26.0)).on_drag_at(|x, _| {
                let v = (((x - 6.0) / 248.0).clamp(0.0, 1.0) * 100.0).round();
                Message::StepSlider(v as f64)
            }),
        ].spacing(6.0).width(Length::Fixed(280.0)),
        column![
            text(format!("Vertical  value={:.0}", state.slider_value)).font_size(14.0).height(20.0),
            custom(vs).width(Length::Fixed(40.0)).height(Length::Fixed(170.0)).on_drag_at(|_, y| {
                let v = (((y - 6.0) / 158.0).clamp(0.0, 1.0) * 100.0).round();
                Message::StepSlider(v as f64)
            }),
        ].spacing(6.0).width(Length::Fixed(150.0)),
        column![
            text("数值步进（同步状态）").font_size(14.0).height(20.0),
            rustflash_flex::typed_ui::numeric_stepper(state.slider_value, 0.0, 100.0, 5.0)
                .width(Length::Fixed(90.0)).height(Length::Fixed(26.0))
                .on_change(Message::StepSlider),
            text("点击/拖动滑块轨道即可改变数值，并同步 H/V 滑块与数值步进。").font_size(13.0).width(Length::Fixed(300.0)).height(34.0).text_color(rgb(120, 130, 145)),
        ].spacing(6.0).width(Length::Fixed(300.0)),
    ].spacing(16.0).width(Length::Fill);
    page_shell("DraggableSlider：Rust HSlider / VSlider（支持点击/拖动 API 与多 thumb 模型）；对应 Slider_Sample.swf。", body)
}

fn p_accordion(state: &SamplesState) -> Element<Message> {
    let mut h = HAccordion::new();
    for i in 1..=3 {
        h.add_panel(format!("Accordion Button for Panel {i}"), 120.0, 180.0);
    }
    h.select(state.accordion_h);
    let mut v = VAccordion::new();
    for i in 1..=3 {
        v.add_panel(format!("Accordion Button for Panel {i}"), 300.0, 40.0);
    }
    v.select(state.accordion_v);
    let cur_h = state.accordion_h;
    let cur_v = state.accordion_v;
    // AccordionHeaderLocation 常量（Legacy accordionClasses）
    let loc = format!(
        "HeaderLocation: {} / {} / {} / {}",
        AccordionHeaderLocation::ABOVE,
        AccordionHeaderLocation::BELOW,
        AccordionHeaderLocation::LEFT,
        AccordionHeaderLocation::RIGHT
    );
    let body = column![
        text(format!("HAccordion（点击标题切换，当前 Panel {}）", cur_h + 1)).font_size(14.0).height(18.0),
        custom(h).width(Length::Fixed(420.0)).height(Length::Fixed(200.0)).on_press_at(move |x, _| {
            // 水平手风琴：每个标题宽 22px（AccordionBase::header_height），
            // 选中面板的内容宽 120px（add_panel 的 content_width）插在标题之间，
            // 与 layout_accordion 的真实布局一致。
            let mut cx = 0.0f32;
            for i in 0..3usize {
                if x >= cx && x < cx + 22.0 {
                    return Message::AccordionH(i);
                }
                cx += 22.0;
                if i == cur_h {
                    cx += 120.0;
                }
            }
            Message::Noop
        }),
        text(format!("VAccordion（点击标题切换，当前 Panel {}）", cur_v + 1)).font_size(14.0).height(18.0),
        custom(v).width(Length::Fixed(320.0)).height(Length::Fixed(130.0)).on_press_at(move |_, y| {
            // 垂直手风琴：标题高 22px，选中面板的内容高 40px 插在标题之间。
            let mut cy = 0.0f32;
            for i in 0..3usize {
                if y >= cy && y < cy + 22.0 {
                    return Message::AccordionV(i);
                }
                cy += 22.0;
                if i == cur_v {
                    cy += 40.0;
                }
            }
            Message::Noop
        }),
        text(loc).font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(6.0).width(Length::Fill);
    page_shell("HAccordion / VAccordion：横向/纵向手风琴（点击标题切换选中面板）。", body)
}

fn p_supertab(state: &SamplesState) -> Element<Message> {
    let mut nav = SuperTabNavigator::new();
    for name in ["Tab One", "Tab Two", "Tab Three", "Tab Four"] {
        nav.add_tab(name);
    }
    nav.selected_index = state.supertab.min(3);
    let cur_nav = nav.selected_index;
    let nav_widths: Vec<f32> = (0..nav.tabs.len()).map(|i| nav.tab_width(i)).collect();
    let mut bar = SuperTabBar::new().with_tabs(vec![
        "Alabama".into(), "Alaska".into(), "Arkansas".into(), "California".into(),
        "Colorado".into(), "Connecticut".into(),
    ]);
    bar.selected_index = state.supertab_bar.min(5);
    let cur_bar = bar.selected_index;
    let bar_widths: Vec<f32> = (0..bar.tabs.len()).map(|i| bar.tab_width(i)).collect();
    let body = column![
        custom(nav).width(Length::Fixed(560.0)).height(Length::Fixed(230.0)).on_press_at(move |x, y| {
            if y <= 22.0 {
                let mut ax = 0.0f32;
                for (i, w) in nav_widths.iter().enumerate() {
                    if x < ax + *w { return Message::SuperTab(i); }
                    ax += *w;
                }
            }
            Message::SuperTab(cur_nav)
        }),
        text(format!("SuperTabBar（独立标签栏，当前 {}）", bar.selected_tab().unwrap_or(""))).font_size(14.0).height(18.0),
        custom(bar).width(Length::Fixed(560.0)).height(Length::Fixed(32.0)).on_press_at(move |x, _| {
            let mut ax = 0.0f32;
            for (i, w) in bar_widths.iter().enumerate() {
                if x < ax + *w { return Message::SuperTabBar(i); }
                ax += *w;
            }
            Message::SuperTabBar(cur_bar)
        }),
    ].spacing(8.0).width(Length::Fill);
    page_shell("SuperTabNavigator / SuperTabBar：带滚动和关闭能力的标签页容器（点击标签切换）。", body)
}

fn p_docker(state: &SamplesState) -> Element<Message> {
    let mut docker = Docker::new().with_items(vec![
        "MyToolBar: 格式工具栏 (B I U)".into(),
        "Menu 工具栏".into(),
        "ToolBar 2 (字体 / 对齐)".into(),
    ]);
    docker.active_index = state.docker.min(2);
    let cur_d = docker.active_index;
    let mut tb = DockableToolBar::new(format!(
        "MyToolBar — {}（点击切换）",
        if state.toolbar_docked { "已停靠" } else { "已浮动" }
    ));
    tb.docked = state.toolbar_docked;
    let body = column![
        text(format!("Docker（点击切换活动工具条，当前 #{}）", cur_d + 1)).font_size(14.0).height(18.0),
        custom(docker).width(Length::Fixed(620.0)).height(Length::Fixed(200.0)).on_press_at(move |x, _| {
            let idx = ((x / 620.0) * 3.0).floor() as usize;
            Message::Docker(if idx < 3 { idx } else { cur_d })
        }),
        text("DockableToolBar（点击切换停靠/浮动状态）").font_size(14.0).height(18.0),
        custom(tb).width(Length::Fixed(320.0)).height(Length::Fixed(30.0)).on_press(Message::ToggleToolbar),
    ].spacing(8.0).width(Length::Fill);
    page_shell("DockingToolBar：Docker + DockableToolBar 停靠工具条/菜单。", body)
}

fn p_drag_canvas(state: &SamplesState) -> Element<Message> {
    let mut drag = DragScrollingCanvas::new().with_content(900.0, 600.0);
    drag.state.offset_x = state.drag_scroll_x;
    drag.state.offset_y = state.drag_scroll_y;
    let mut btn = ButtonScrollingCanvas::new().with_content(900.0, 600.0);
    btn.state.offset_x = state.btn_scroll_x;
    btn.state.offset_y = state.btn_scroll_y;
    let bcur_x = state.btn_scroll_x;
    let bcur_y = state.btn_scroll_y;
    let body = column![
        row![
            column![
                text(format!("DragScrollingCanvas（按住拖拽平移 x={:.0}, y={:.0}）", state.drag_scroll_x, state.drag_scroll_y)).font_size(14.0).height(18.0),
                custom(drag).width(Length::Fixed(340.0)).height(Length::Fixed(150.0))
                    .on_drag(|phase, x, y| Message::DragPan(phase, x, y)),
            ].spacing(4.0),
            column![
                text(format!("ButtonScrollingCanvas（点击四边箭头滚动 x={:.0}, y={:.0}）", state.btn_scroll_x, state.btn_scroll_y)).font_size(14.0).height(18.0),
                custom(btn).width(Length::Fixed(340.0)).height(Length::Fixed(150.0)).on_press_at(move |x, y| {
                    // 与 skin 画的边缘箭头几何一致（bw=16，视口内边距 2）。
                    let bw = 16.0f32;
                    let (vp_x, vp_y, vp_w, vp_h) = (2.0, 2.0, 336.0, 146.0);
                    let mid_y = vp_y + vp_h * 0.5 - bw * 0.5;
                    let in_band = |v: f32, lo: f32, hi: f32| v >= lo && v <= hi;
                    let dx = if in_band(x, vp_x, vp_x + bw) && in_band(y, mid_y, mid_y + bw) { -60.0 }
                        else if in_band(x, vp_x + vp_w - bw, vp_x + vp_w) && in_band(y, mid_y, mid_y + bw) { 60.0 }
                        else { 0.0 };
                    let cx = vp_x + vp_w * 0.5;
                    let dy = if in_band(x, cx - bw * 0.5, cx + bw * 0.5) && in_band(y, vp_y, vp_y + bw * 0.8) { -60.0 }
                        else if in_band(x, cx - bw * 0.5, cx + bw * 0.5) && in_band(y, vp_y + vp_h - bw * 0.8, vp_y + vp_h) { 60.0 }
                        else { 0.0 };
                    Message::ButtonScroll((bcur_x + dx).clamp(0.0, 560.0), (bcur_y + dy).clamp(0.0, 450.0))
                }),
            ].spacing(4.0),
        ].spacing(16.0).width(Length::Fill),
        text("左画布按住拖拽平移内容（与 Legacy DragScrollingCanvas 一致）；右画布仅点击四边箭头按钮滚动。").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
        text("对应 Legacy: examples/DragCanvas/DragCanvas_Sample.swf").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(8.0).width(Length::Fill);
    page_shell("DragCanvas：大内容滚动容器（内部维护 ScrollCanvasState 偏移）。", body)
}

fn menu_items() -> Vec<String> {
    vec![
        "File".into(), "Edit".into(), "View".into(), "Insert".into(), "Modify".into(),
        "Text".into(), "Commands".into(), "Control".into(), "Window".into(), "Help".into(),
    ]
}

fn p_scroll_menus(state: &SamplesState) -> Element<Message> {
    let mut m1 = ScrollableMenu::new().with_items(menu_items());
    // 170px 盒内最多 7 项（7*22+8=162），其余通过滚动窗口隐藏。
    m1.max_visible_items = Some(7);
    m1.base.selected = state.menu1;
    let mut m2 = ScrollableArrowMenu::new().with_items(menu_items());
    m2.menu.max_visible_items = Some(4);
    m2.menu.scroll_position = state.menu2_scroll.min(6);
    m2.menu.base.selected = state.menu2_sel;
    m2.update_arrows();
    let m2_scroll = m2.menu.scroll_position;
    let m2_top = if m2.has_up_arrow { 12.0 } else { 0.0 };
    let mut m3 = ScrollableMenuBar::new().with_items(menu_items());
    m3.selected = state.menubar;
    // 命中测试与 update_display_list 一致：仅 300px 视口内的菜单项可点。
    let m3_layout: Vec<(usize, f32, f32)> = m3.visible_layout(300.0);
    let mut m4 = ScrollablePopUpMenuButton::new().with_items(menu_items());
    m4.base.open = state.popup_open;
    m4.base.selected = state.popup_sel;
    m4.label = if state.popup_open { "Menu ▲".into() } else { "Menu ▼".into() };
    let body = row![
        column![
            text("ScrollableMenu（点击选择）").font_size(14.0).height(18.0),
            custom(m1).width(Length::Fixed(170.0)).height(Length::Fixed(170.0)).on_press_at(|_, y| {
                let row = ((y - 4.0) / 22.0).floor() as i32;
                Message::Menu1(row.clamp(0, 6) as usize)
            }),
        ].spacing(4.0),
        column![
            text("ScrollableArrowMenu（箭头滚动，当前滚动位置）").font_size(14.0).height(18.0),
            custom(m2).width(Length::Fixed(170.0)).height(Length::Fixed(170.0)).on_press_at(move |_, y| {
                if y < 12.0 {
                    Message::Menu2Scroll(m2_scroll.saturating_sub(1))
                } else if y > 158.0 {
                    Message::Menu2Scroll((m2_scroll + 1).min(6))
                } else {
                    // 有上箭头时首项下移 arrow_height(12) 再加 padding(4)。
                    let i = ((y - m2_top - 4.0) / 22.0).floor() as i32;
                    if i >= 0 && i < 4 {
                        Message::Menu2Sel((i as usize + m2_scroll).min(9))
                    } else {
                        Message::Noop
                    }
                }
            }),
        ].spacing(4.0),
        column![
            text("ScrollableMenuBar（点击菜单项）").font_size(14.0).height(18.0),
            custom(m3).width(Length::Fixed(300.0)).height(Length::Fixed(34.0)).on_press_at(move |x, _| {
                for (i, vx, vw) in m3_layout.iter() {
                    if x >= *vx && x < vx + *vw { return Message::MenuBar(*i); }
                }
                Message::Noop
            }),
            text("ScrollablePopUpMenuButton（点击开关弹出菜单）").font_size(14.0).height(18.0),
            custom(m4).width(Length::Fixed(220.0)).height(Length::Fixed(32.0)).on_press(Message::PopupToggle),
        ].spacing(4.0),
    ].spacing(16.0).width(Length::Fill);
    page_shell("ScrollableMenus：可滚动菜单/菜单栏/弹出菜单按钮（行选中高亮、箭头滚动、弹出开关）。", body)
}

fn p_vertical_menu(state: &SamplesState) -> Element<Message> {
    let mut bar = VerticalMenuBar::new().with_items(menu_items());
    bar.selected = state.vmenu;
    let cur = state.vmenu.unwrap_or(0);
    let body = column![
        custom(bar).width(Length::Fixed(220.0)).height(Length::Fixed(230.0)).on_press_at(move |_, y| {
            let row = ((y - 4.0) / 22.0).floor() as i32;
            Message::VerticalMenu(if (0..10).contains(&row) { row as usize } else { cur })
        }),
        text("对应 Legacy: examples/VerticalMenuBar/VerticalMenu_Sample.swf").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(8.0).width(Length::Fill);
    page_shell("VerticalMenuBar：纵向菜单栏（支持左右方向与菜单项选择，点击菜单项高亮）。", body)
}

fn p_treegrid(state: &SamplesState) -> Element<Message> {
    let mut grid = TreeGrid::new()
        .with_data(
            vec!["name".into(), "desc".into(), "type".into()],
            vec![
                vec!["Root".into(), "根节点".into(), "folder".into()],
                vec!["Child A".into(), "子节点 A".into(), "leaf".into()],
                vec!["Child B".into(), "子节点 B".into(), "leaf".into()],
                vec!["Nested".into(), "嵌套节点".into(), "folder".into()],
                vec!["Nested Child".into(), "嵌套子节点".into(), "leaf".into()],
            ],
        )
        // 树深度（showRoot 时 indent = (depth - 1) * 18）：
        // Root=1, 子节点=2, Nested Child=3。
        .with_depths(vec![1, 2, 2, 2, 3]);
    grid.selected_row = state.treegrid_row;
    grid.open_items = state.treegrid_open.iter().copied().collect();
    // 可见行映射（折叠分支的子行不占行高）。
    let visible: Vec<usize> = grid.visible_rows();
    let depths: Vec<usize> = grid.depths.clone();
    let body = column![
        custom(grid).width(Length::Fixed(700.0)).height(Length::Fixed(230.0)).on_press_at(move |x, y| {
            if y > 22.0 {
                let pos = ((y - 22.0) / 20.0).floor() as i32;
                if pos >= 0 && (pos as usize) < visible.len() {
                    let row = visible[pos as usize];
                    // 披露图标区（indent + 5 .. indent + 16）：分支行折叠/展开。
                    let indent = ((depths.get(row).copied().unwrap_or(0) as i32 - 1).max(0)) as f32 * 18.0;
                    if x >= indent + 5.0 && x < indent + 16.0 && row + 1 < depths.len() && depths[row + 1] > depths[row] {
                        return Message::TreeGridToggle(row);
                    }
                    return Message::TreeGridRow(row);
                }
            }
            Message::Noop
        }),
        text("点击披露箭头折叠/展开分支，点击行选中；对应 Legacy: examples/TreeGrid/TreeGrid_Sample.swf").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(6.0).width(Length::Fill);
    page_shell("TreeGrid：带列头与树形层级的表格（点击披露箭头折叠/展开）。", body)
}

fn advanced_grid_demo() -> AdvancedDataGrid {
    AdvancedDataGrid::new()
        .with_columns(vec![
            DataGridColumn::new("姓名 / 部门", "name").with_width(150.0),
            DataGridColumn::new("部门", "department").with_width(120.0),
            DataGridColumn::new("薪资", "salary").with_width(130.0).with_format("money"),
        ])
        .with_data(vec![
            row_of(&[("name", "研发部"), ("department", "研发"), ("salary", "")]),
            row_of(&[("name", "Alice"), ("department", "研发"), ("salary", "85000")]),
            row_of(&[("name", "Carol"), ("department", "研发"), ("salary", "123456")]),
            row_of(&[("name", "市场部"), ("department", "市场"), ("salary", "")]),
            row_of(&[("name", "Bob"), ("department", "市场"), ("salary", "42000")]),
            row_of(&[("name", "Dan"), ("department", "市场"), ("salary", "55000")]),
        ])
        .with_hierarchy(vec![None, Some(0), Some(0), None, Some(3), Some(3)], vec![])
        .with_column_groups(vec![
            AdvancedColumnGroup::new("人员信息", 0, 2),
            AdvancedColumnGroup::new("统计", 2, 1),
        ])
        .with_selection_mode(AdvancedSelectionMode::MultipleCells)
        .with_page_size(Some(3))
        .with_footer_rows(vec![row_of(&[(FOOTER_TEXT_FIELD, "合计：6 人 · 薪资 $305,456")])])
}

/// CNBlogs `AdvancedDatagrid使用` 复杂表头示例：第一列使用自定义
/// HeaderRender，另外两组为“详细信息”和“统计信息”。
fn complex_grid_demo() -> AdvancedDataGrid {
    AdvancedDataGrid::new()
        .with_columns(vec![
            DataGridColumn::new("地区", "Region").with_width(100.0),
            DataGridColumn::new("发生时间", "Time").with_width(110.0),
            DataGridColumn::new("震级", "eqMagnitude").with_width(80.0),
            DataGridColumn::new("地区", "Region").with_width(90.0),
            DataGridColumn::new("震级范围", "Range").with_width(110.0),
            DataGridColumn::new("发震次数", "Count").with_width(90.0),
        ])
        .with_data(vec![
            row_of(&[("Region", "山东"), ("Time", "2013-3-1"), ("eqMagnitude", "2"), ("Range", "0-3级"), ("Count", "4")]),
            row_of(&[("Region", "山东"), ("Time", "2013-2-1"), ("eqMagnitude", "4"), ("Range", "3-5级"), ("Count", "3")]),
            row_of(&[("Region", "山东"), ("Time", "2013-8-1"), ("eqMagnitude", "6"), ("Range", "5级以上"), ("Count", "1")]),
            row_of(&[("Region", "山东"), ("Time", "2011-7-1"), ("eqMagnitude", "2.5"), ("Range", "0-3级"), ("Count", "4")]),
            row_of(&[("Region", "江苏"), ("Time", "2010-5-1"), ("eqMagnitude", "2"), ("Range", "0-3级"), ("Count", "2")]),
            row_of(&[("Region", "江苏"), ("Time", "2011-3-1"), ("eqMagnitude", "3"), ("Range", "0-3级"), ("Count", "2")]),
            row_of(&[("Region", "河北"), ("Time", "2003-6-1"), ("eqMagnitude", "2"), ("Range", "0-3级"), ("Count", "1")]),
            row_of(&[("Region", "河北"), ("Time", "2011-4-1"), ("eqMagnitude", "5.1"), ("Range", "5级以上"), ("Count", "1")]),
        ])
        .with_column_groups(vec![
            AdvancedColumnGroup::new("详细信息", 1, 2),
            AdvancedColumnGroup::new("统计信息", 3, 3),
        ])
        .with_complex_header(0, "分类", "内容", "详细")
        .with_article_style(true)
        .with_selection_mode(AdvancedSelectionMode::MultipleRows)
}

fn p_complex_grid(state: &SamplesState) -> Element<Message> {
    let grid = state.complex_grid.borrow().clone();
    let grid_w = grid.total_width();
    let grid_h = grid.measure_grid().h;
    let hover_grid = grid.clone();
    let selected = grid.selected_cell_texts();
    let selected_text = if selected.is_empty() {
        "点击数据行选择；复杂表头不会触发排序。".to_string()
    } else {
        format!("已选 {} 个单元格：{}", selected.len(), selected.join(" | "))
    };
    let body = column![
        text("复杂表头：自定义 headerRenderer + 分组列头 + 黑色网格 / 白色表头").font_size(14.0).height(22.0),
        text("第一列的“分类 / 内容 / 详细”分别位于左下、中间和右上，两条黑色斜线与 CNBlogs HeaderRender 对齐。")
            .font_size(13.0)
            .height(20.0)
            .text_color(rgb(80, 100, 125)),
        custom(grid)
            .width(Length::Fixed(grid_w))
            .height(Length::Fixed(grid_h))
            .on_press_at_with_modifiers(|x, y, shift, ctrl| {
                Message::ComplexGridClick(x, y, shift, ctrl)
            })
            .on_hover(move |phase, x, y| {
                let row = if phase == HoverPhase::Leave {
                    None
                } else {
                    hover_grid.rollover_row_at(x, y)
                };
                Message::ComplexGridHover(row)
            }),
        row![
            button("全选").on_press(Message::ComplexGridSelectAll),
            button("清除选择").on_press(Message::ComplexGridClear),
            text(selected_text).font_size(13.0).height(22.0),
        ].spacing(8.0),
        text("参考：https://www.cnblogs.com/junfly/p/3259934.html").font_size(12.0).height(20.0).text_color(rgb(120, 130, 145)),
    ]
    .spacing(6.0)
    .width(Length::Fill);
    page_shell("AdvancedDataGrid 复杂表头：分类 / 内容 / 详细，详细信息与统计信息分组列头。", body)
}

fn p_datagrid(state: &SamplesState) -> Element<Message> {
    let mut grid = DataGrid::new()
        .with_columns(vec![
            DataGridColumn::new("姓名", "name").with_width(120.0),
            DataGridColumn::new("部门", "department").with_width(140.0),
            DataGridColumn::new("薪资", "salary").with_width(140.0).with_format("money"),
            DataGridColumn::new("年龄", "age").with_width(80.0).with_format("0"),
            DataGridColumn::new("占比", "ratio").with_width(110.0).with_format("0.0%"),
        ])
        .with_data(vec![
            row_of(&[("name", "Alice"), ("department", "研发"), ("salary", "85000"), ("age", "32"), ("ratio", "0.256")]),
            row_of(&[("name", "Bob"), ("department", "市场"), ("salary", "42000"), ("age", "28"), ("ratio", "0.126")]),
            row_of(&[("name", "Carol"), ("department", "研发"), ("salary", "123456"), ("age", "41"), ("ratio", "0.37")]),
            row_of(&[("name", "David"), ("department", "财务"), ("salary", "67500"), ("age", "35"), ("ratio", "0.202")]),
            row_of(&[("name", "Eve"), ("department", "市场"), ("salary", "92000"), ("age", "29"), ("ratio", "0.276")]),
            row_of(&[("name", "Frank"), ("department", "财务"), ("salary", "55000"), ("age", "45"), ("ratio", "0.165")]),
            row_of(&[("name", "Grace"), ("department", "研发"), ("salary", "110000"), ("age", "38"), ("ratio", "0.33")]),
            row_of(&[("name", "Henry"), ("department", "市场"), ("salary", "38000"), ("age", "26"), ("ratio", "0.114")]),
        ]);
    grid.selected_row = state.datagrid_selected;
    grid.sort_column = state.datagrid_sort_col;
    grid.sort_descending = state.datagrid_sort_desc;

    let visible = grid.sorted_indices();
    let widths: Vec<f32> = (0..grid.columns.len()).map(|i| grid.col_width(i)).collect();
    let sortable: Vec<bool> = grid.columns.iter().map(|c| c.sortable).collect();
    let headers: Vec<String> = grid.columns.iter().map(|c| c.header_text.clone()).collect();
    let header_h = grid.header_height;
    let row_h = grid.row_height;
    let grid_w = grid.total_width();
    let grid_h = grid.measure_grid().h;
    let selected_name = state
        .datagrid_selected
        .and_then(|i| grid.rows.get(i))
        .and_then(|r| r.get("name"))
        .cloned()
        .unwrap_or_else(|| "未选择".to_string());
    let sort_text = state.datagrid_sort_col.map(|col| {
        format!(
            "{}（{}）",
            headers.get(col).map(String::as_str).unwrap_or("未知列"),
            if state.datagrid_sort_desc { "降序" } else { "升序" }
        )
    }).unwrap_or_else(|| "未排序".to_string());

    let advanced = state.advanced_grid.borrow().clone();
    let advanced_w = advanced.total_width();
    let advanced_h = advanced.measure_grid().h;
    let advanced_filter = advanced.filter_text.clone();
    let advanced_page_text = format!(
        "第 {} / {} 页 · 已选 {} 个单元格",
        advanced.page_index + 1,
        advanced.page_count().max(1),
        advanced.selected_cells.len()
    );
    let advanced_selection_text = {
        let selected = advanced.selected_cell_texts().join(" | ");
        if selected.is_empty() {
            "点击单元格选择；支持 Shift 连续选择 / Ctrl 非连续选择。".to_string()
        } else {
            format!("已选：{selected}")
        }
    };

    let body = column![
        custom(grid)
            .width(Length::Fixed(grid_w))
            .height(Length::Fixed(grid_h))
            .on_press_at(move |x, y| {
                if y < header_h {
                    let mut start = 0.0f32;
                    for (i, &w) in widths.iter().enumerate() {
                        if x >= start && x < start + w {
                            return if sortable[i] { Message::DataGridSort(i) } else { Message::Noop };
                        }
                        start += w;
                    }
                    return Message::Noop;
                }
                let row = ((y - header_h) / row_h.max(1.0)).floor() as i32;
                if row >= 0 && (row as usize) < visible.len() {
                    Message::DataGridSelect(visible[row as usize])
                } else {
                    Message::Noop
                }
            }),
        text(format!("选中：{} · 排序：{}", selected_name, sort_text)).font_size(14.0).height(20.0),
        text("点击表头排序（再次点击切换升/降序），点击数据行选中；薪资、年龄和占比演示 AdvancedDataGrid 格式化。")
            .font_size(13.0)
            .height(20.0)
            .text_color(rgb(120, 130, 145)),
        text("AdvancedDataGrid：树形层级 / 多单元格选择 / 分组列头 / 过滤 / 分页 / 汇总行")
            .font_size(14.0)
            .height(22.0),
        row![
            text("选择模式：").font_size(13.0),
            button("单行").on_press(Message::AdvancedGridMode(0)),
            button("多行").on_press(Message::AdvancedGridMode(1)),
            button("多单元格").on_press(Message::AdvancedGridMode(2)),
            button("全选").on_press(Message::AdvancedGridSelectAll),
            button("上一页").on_press(Message::AdvancedGridPage(-1)),
            button("下一页").on_press(Message::AdvancedGridPage(1)),
        ].spacing(6.0),
        row![
            text("部门过滤：").font_size(13.0),
            text_input("输入部门")
                .value(advanced_filter)
                .width(Length::Fixed(180.0))
                .height(Length::Fixed(24.0))
                .on_input(|value| Message::AdvancedGridFilter(value.to_string())),
        ].spacing(6.0),
        custom(advanced)
            .width(Length::Fixed(advanced_w))
            .height(Length::Fixed(advanced_h))
            .on_press_at_with_modifiers(|x, y, shift, ctrl| {
                Message::AdvancedGridClick(x, y, shift, ctrl)
            }),
        text(advanced_page_text).font_size(13.0).height(20.0),
        text(advanced_selection_text)
            .font_size(13.0)
            .height(20.0)
            .text_color(rgb(80, 100, 125)),
    ]
    .spacing(6.0)
    .width(Length::Fill);
    page_shell("DataGrid / AdvancedDataGrid：排序、多行/多单元格选择、树形分组、列头分组、过滤、分页与汇总。", body)
}

fn datagrid_perf_columns() -> Vec<DataGridColumn> {
    (0..DATAGRID_PERF_COLS)
        .map(|c| {
            let header = match c {
                0 => "ID".to_string(),
                1 => "NAME".to_string(),
                2 => "SALARY".to_string(),
                3 => "AGE".to_string(),
                4 => "RATIO".to_string(),
                _ => format!("C{:02}", c + 1),
            };
            let width = match c {
                0 => 45.0,
                1 => 70.0,
                2 => 85.0,
                3 => 45.0,
                4 => 60.0,
                _ => 50.0,
            };
            let mut column = DataGridColumn::new(header, format!("f{c:02}")).with_width(width);
            column.format_string = Some(match c {
                0 | 3 => "0".to_string(),
                1 => String::new(),
                2 => "$#,##0".to_string(),
                4 => "0.0%".to_string(),
                _ => match (c - 5) % 5 {
                    0 => "#,##0".to_string(),
                    1 => "#,##0.00".to_string(),
                    2 => "0.0%".to_string(),
                    3 => "$#,##0".to_string(),
                    _ => String::new(),
                },
            });
            if column.format_string.as_deref() == Some("") {
                column.format_string = None;
            }
            column
        })
        .collect()
}

fn generate_datagrid_perf_rows() -> Vec<rustflash_flex::flexlib::DataRow> {
    let mut rows = Vec::with_capacity(DATAGRID_PERF_ROWS);
    for r in 0..DATAGRID_PERF_ROWS {
        let mut row = rustflash_flex::flexlib::DataRow::new();
        for c in 0..DATAGRID_PERF_COLS {
            let value = match c {
                0 => r.to_string(),
                1 => format!("N{r:04}"),
                2 => (((r * 37) % 9000) + 1000).to_string(),
                3 => (20 + (r % 50)).to_string(),
                4 => format!("{:.3}", ((r * 13) % 1000) as f64 / 1000.0),
                _ => match (c - 5) % 5 {
                    0 => (((r + 1) * (c + 1) * 17) % 10000).to_string(),
                    1 => format!("{:.2}", (((r + 1) * (c + 1) * 17) % 1000) as f64 / 100.0),
                    2 => format!("{:.3}", ((r * 7 + c) % 1000) as f64 / 1000.0),
                    3 => (((r * 11 + c) % 9000) + 1000).to_string(),
                    _ => format!("S{r:04}"),
                },
            };
            row.insert(format!("f{c:02}"), value);
        }
        rows.push(row);
    }
    rows
}

fn ensure_datagrid_perf(state: &SamplesState) {
    let mut perf = state.datagrid_perf.borrow_mut();
    perf.metrics.rows = DATAGRID_PERF_ROWS;
    perf.metrics.columns = DATAGRID_PERF_COLS;
    perf.metrics.cells = DATAGRID_PERF_ROWS * DATAGRID_PERF_COLS;
    perf.metrics.rendered_cells = DATAGRID_PERF_VISIBLE_ROWS * DATAGRID_PERF_COLS;
    if perf.rows.is_none() {
        let started = rustflash_flex::typed_ui::clock_millis();
        let rows = generate_datagrid_perf_rows();
        perf.metrics.generated_ms = (rustflash_flex::typed_ui::clock_millis() - started).max(0.0);
        let rows = Rc::new(rows);
        perf.order = (0..DATAGRID_PERF_ROWS).collect();
        perf.display_entries = datagrid_perf_display_entries(rows.as_slice(), &perf.order, 0, &perf.collapsed_groups);
        perf.rows = Some(rows);
    } else if perf.display_entries.is_empty() && perf.order.len() > 0 {
        let rows = perf.rows.as_ref().expect("performance rows initialized").clone();
        perf.display_entries = datagrid_perf_display_entries(rows.as_slice(), &perf.order, perf.group_mode, &perf.collapsed_groups);
    }
}

fn datagrid_perf_select(state: &mut SamplesState, row: usize) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    let row_count = perf.rows.as_ref().map_or(0, |rows| rows.len());
    if row < row_count {
        perf.selected_row = Some(row);
    }
}

fn datagrid_perf_compare_values(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        _ => a.cmp(b),
    }
}

fn datagrid_perf_group_key(row: &rustflash_flex::flexlib::DataRow, mode: usize) -> String {
    match mode {
        1 => row
            .get("f03")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|age| format!("{}0s", (age / 10.0).floor() as i32))
            .unwrap_or_else(|| "其他".to_string()),
        2 => row
            .get("f02")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|salary| {
                let band = (salary / 1000.0).floor().max(0.0) as i32;
                format!("${}-${}", band * 1000, band * 1000 + 999)
            })
            .unwrap_or_else(|| "其他".to_string()),
        3 => row
            .get("f04")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|ratio| {
                let band = (ratio * 10.0).floor().clamp(0.0, 9.0) as i32;
                format!("{:.1}-{:.1}", band as f64 / 10.0, (band + 1) as f64 / 10.0)
            })
            .unwrap_or_else(|| "其他".to_string()),
        _ => String::new(),
    }
}

fn datagrid_perf_row_matches(
    row: &rustflash_flex::flexlib::DataRow,
    field_name: Option<&str>,
    query: &str,
) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    match field_name {
        Some(name) => row
            .get(name)
            .is_some_and(|value| value.to_lowercase().contains(&query)),
        None => row
            .values()
            .any(|value| value.to_lowercase().contains(&query)),
    }
}

/// 重建“过滤后 + 排序 + 分组”的原始行顺序。分组是第二级稳定排序，
/// 因此组内仍保持用户选择的排序方向。
fn datagrid_perf_rebuild_order(perf: &mut DataGridPerfState) {
    let Some(rows) = perf.rows.clone() else {
        perf.order.clear();
        return;
    };
    let columns = datagrid_perf_columns();
    let field_name = (perf.filter_field > 0)
        .then(|| format!("f{:02}", perf.filter_field - 1));
    let query = perf.filter_text.clone();
    let mut indices: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| datagrid_perf_row_matches(row, field_name.as_deref(), &query))
        .map(|(index, _)| index)
        .collect();
    if let Some(col) = perf.sort_column.filter(|&col| col < columns.len()) {
        let data_field = &columns[col].data_field;
        let descending = perf.sort_descending;
        indices.sort_by(|&a, &b| {
            let av = rows[a].get(data_field).map(String::as_str).unwrap_or("");
            let bv = rows[b].get(data_field).map(String::as_str).unwrap_or("");
            let ordering = datagrid_perf_compare_values(av, bv);
            if descending { ordering.reverse() } else { ordering }
        });
    }
    if perf.group_mode != 0 {
        let keys: Vec<String> = rows
            .iter()
            .map(|row| datagrid_perf_group_key(row, perf.group_mode))
            .collect();
        indices.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
    }
    perf.order = indices;
    perf.display_entries = datagrid_perf_display_entries(rows.as_slice(), &perf.order, perf.group_mode, &perf.collapsed_groups);
    perf.scroll_offset = 0;
    perf.wheel_remainder = 0.0;
}

fn datagrid_perf_sort(state: &mut SamplesState, col: usize) {
    ensure_datagrid_perf(state);
    if col >= DATAGRID_PERF_COLS {
        return;
    }
    let started = rustflash_flex::typed_ui::clock_millis();
    let mut perf = state.datagrid_perf.borrow_mut();
    if perf.sort_column == Some(col) {
        perf.sort_descending = !perf.sort_descending;
    } else {
        perf.sort_column = Some(col);
        perf.sort_descending = false;
    }
    datagrid_perf_rebuild_order(&mut perf);
    perf.metrics.sorted_ms = (rustflash_flex::typed_ui::clock_millis() - started).max(0.0);
}

fn datagrid_perf_group(state: &mut SamplesState, mode: usize) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    let mode = mode.min(3);
    if perf.group_mode != mode {
        perf.collapsed_groups.clear();
    }
    perf.group_mode = mode;
    datagrid_perf_rebuild_order(&mut perf);
}

fn datagrid_perf_toggle_group(state: &mut SamplesState, label: String) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    let Some(header_index) = perf.display_entries.iter().position(|entry| {
        matches!(entry, DataGridDisplayEntry::Group { label: current, .. } if current == &label)
    }) else {
        return;
    };
    if !perf.collapsed_groups.remove(&label) {
        perf.collapsed_groups.insert(label);
    }
    let rows = perf.rows.as_ref().expect("performance rows initialized").clone();
    perf.display_entries = datagrid_perf_display_entries(
        rows.as_slice(),
        &perf.order,
        perf.group_mode,
        &perf.collapsed_groups,
    );
    // 保留被点击的组标题在当前窗口中，避免折叠后页面跳到顶部。
    perf.scroll_offset = header_index.min(datagrid_perf_max_scroll(&perf));
    perf.wheel_remainder = 0.0;
}

fn datagrid_perf_filter_field(state: &mut SamplesState, field: usize) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    perf.filter_field = field.min(DATAGRID_PERF_COLS);
    datagrid_perf_rebuild_order(&mut perf);
}

fn datagrid_perf_filter_text(state: &mut SamplesState, value: String) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    perf.filter_text = value;
    datagrid_perf_rebuild_order(&mut perf);
}

fn datagrid_perf_clear_filter(state: &mut SamplesState) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    perf.filter_text.clear();
    datagrid_perf_rebuild_order(&mut perf);
}

fn datagrid_perf_display_entries(
    rows: &[rustflash_flex::flexlib::DataRow],
    order: &[usize],
    group_mode: usize,
    collapsed_groups: &BTreeSet<String>,
) -> Vec<DataGridDisplayEntry> {
    if group_mode == 0 {
        return order.iter().copied().map(DataGridDisplayEntry::Row).collect();
    }
    let mut entries = Vec::with_capacity(order.len());
    let mut current_key: Option<String> = None;
    let mut current_group: Option<usize> = None;
    let mut current_collapsed = false;
    for &source in order {
        let Some(row) = rows.get(source) else { continue };
        let key = datagrid_perf_group_key(row, group_mode);
        if current_key.as_deref() != Some(key.as_str()) {
            current_collapsed = collapsed_groups.contains(&key);
            entries.push(DataGridDisplayEntry::Group { label: key.clone(), count: 0 });
            current_group = Some(entries.len() - 1);
            current_key = Some(key);
        }
        if let Some(index) = current_group {
            if let DataGridDisplayEntry::Group { count, .. } = &mut entries[index] {
                *count += 1;
            }
        }
        // 计数始终统计完整组；折叠只隐藏数据行，不丢失组标题或总数。
        if !current_collapsed {
            entries.push(DataGridDisplayEntry::Row(source));
        }
    }
    entries
}

fn datagrid_perf_max_scroll(perf: &DataGridPerfState) -> usize {
    perf.display_entries
        .len()
        .saturating_sub(DATAGRID_PERF_VISIBLE_ROWS)
}

fn datagrid_perf_scroll(state: &mut SamplesState, offset: usize) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    let maximum = datagrid_perf_max_scroll(&perf);
    perf.scroll_offset = offset.min(maximum);
    perf.wheel_remainder = 0.0;
}

fn datagrid_perf_scroll_by(state: &mut SamplesState, delta: isize) {
    ensure_datagrid_perf(state);
    let mut perf = state.datagrid_perf.borrow_mut();
    let maximum = datagrid_perf_max_scroll(&perf);
    let next = (perf.scroll_offset as isize + delta).max(0) as usize;
    perf.scroll_offset = next.min(maximum);
    perf.wheel_remainder = 0.0;
}

/// 鼠标滚轮按行累积，避免高分辨率触控板的小增量被四舍五入丢失。
/// 一个标准 notch（delta = 1）滚动 3 个显示行。
fn datagrid_perf_wheel(state: &mut SamplesState, delta: f32) {
    ensure_datagrid_perf(state);
    if !delta.is_finite() || delta == 0.0 {
        return;
    }
    let mut perf = state.datagrid_perf.borrow_mut();
    let scaled = perf.wheel_remainder + delta * 3.0;
    if !scaled.is_finite() {
        return;
    }
    let rows = scaled.trunc() as isize;
    perf.wheel_remainder = scaled - rows as f32;
    if rows == 0 {
        return;
    }
    let maximum = datagrid_perf_max_scroll(&perf);
    let previous = perf.scroll_offset;
    let next = (previous as isize).saturating_add(rows).max(0) as usize;
    perf.scroll_offset = next.min(maximum);
    // 到达边界后丢弃剩余增量，反向滚动时不会先出现“空转”。
    if perf.scroll_offset == previous
        && ((rows > 0 && previous >= maximum) || (rows < 0 && previous == 0))
    {
        perf.wheel_remainder = 0.0;
    }
}

fn datagrid_perf_scroll_offset(
    y: f32,
    track_y: f32,
    thumb_height: f32,
    travel: f32,
    maximum: f32,
) -> usize {
    if maximum <= 0.0 || travel <= 0.0 {
        return 0;
    }
    let desired_top = (y - thumb_height * 0.5).clamp(track_y, track_y + travel);
    (maximum * ((desired_top - track_y) / travel).clamp(0.0, 1.0)).round() as usize
}

fn run_datagrid_perf_test(state: &mut SamplesState) {
    let columns = datagrid_perf_columns();

    let generation_started = rustflash_flex::typed_ui::clock_millis();
    let rows = Rc::new(generate_datagrid_perf_rows());
    let generated_ms = (rustflash_flex::typed_ui::clock_millis() - generation_started).max(0.0);

    let sort_started = rustflash_flex::typed_ui::clock_millis();
    let order = sorted_indices_for_rows(&rows, &columns[2].data_field, false);
    let sorted_ms = (rustflash_flex::typed_ui::clock_millis() - sort_started).max(0.0);

    let format_started = rustflash_flex::typed_ui::clock_millis();
    let mut checksum = 0u64;
    for row in rows.iter() {
        for column in &columns {
            let raw = row.get(&column.data_field).map(String::as_str).unwrap_or("");
            let formatted = match &column.format_string {
                Some(fmt) if !fmt.is_empty() => format_cell_value(raw, fmt),
                _ => raw.to_string(),
            };
            checksum = checksum
                .wrapping_add(formatted.len() as u64)
                .wrapping_add(formatted.as_bytes().first().copied().unwrap_or(0) as u64);
        }
    }
    let formatted_ms = (rustflash_flex::typed_ui::clock_millis() - format_started).max(0.0);
    let _ = std::hint::black_box(checksum);

    // 只构建当前 15×20 的可见窗口，避免 100,000 个节点阻塞 Web 渲染。
    let visible_rows: Vec<_> = order
        .iter()
        .take(DATAGRID_PERF_VISIBLE_ROWS)
        .map(|&index| rows[index].clone())
        .collect();
    let visible_started = rustflash_flex::typed_ui::clock_millis();
    let grid = DataGrid::new()
        .with_columns(columns.clone())
        .with_data(visible_rows);
    let width = grid.total_width();
    let height = grid.measure_grid().h;
    let mut root = rustflash_flex::core::UiRoot::new(width, height);
    root.mount(Some(Box::new(grid)), None);
    root.validate();
    let visible_build_ms = (rustflash_flex::typed_ui::clock_millis() - visible_started).max(0.0);

    let metrics = DataGridPerfMetrics {
        generated_ms,
        sorted_ms,
        formatted_ms,
        visible_build_ms,
        rows: DATAGRID_PERF_ROWS,
        columns: DATAGRID_PERF_COLS,
        cells: DATAGRID_PERF_ROWS * DATAGRID_PERF_COLS,
        rendered_cells: DATAGRID_PERF_VISIBLE_ROWS * DATAGRID_PERF_COLS,
        checksum,
        last_run: true,
    };
    let mut perf = state.datagrid_perf.borrow_mut();
    perf.collapsed_groups.clear();
    perf.display_entries = datagrid_perf_display_entries(rows.as_slice(), &order, 0, &perf.collapsed_groups);
    perf.rows = Some(rows);
    perf.order = order;
    perf.scroll_offset = 0;
    perf.wheel_remainder = 0.0;
    perf.group_mode = 0;
    perf.filter_field = 0;
    perf.filter_text.clear();
    perf.sort_column = Some(2);
    perf.sort_descending = false;
    perf.metrics = metrics;
}

fn p_datagrid_perf(state: &SamplesState) -> Element<Message> {
    ensure_datagrid_perf(state);
    let (
        rows,
        order,
        display_entries,
        selected,
        sort_column,
        sort_descending,
        requested_scroll,
        group_mode,
        collapsed_groups,
        filter_field,
        filter_text,
        mut metrics,
    ) = {
        let perf = state.datagrid_perf.borrow();
        (
            perf.rows.as_ref().expect("performance rows initialized").clone(),
            perf.order.clone(),
            perf.display_entries.clone(),
            perf.selected_row,
            perf.sort_column,
            perf.sort_descending,
            perf.scroll_offset,
            perf.group_mode,
            perf.collapsed_groups.clone(),
            perf.filter_field,
            perf.filter_text.clone(),
            perf.metrics.clone(),
        )
    };
    let entries = display_entries;
    let max_scroll = entries.len().saturating_sub(DATAGRID_PERF_VISIBLE_ROWS);
    let scroll_offset = requested_scroll.min(max_scroll);
    let visible_entries: Vec<_> = entries
        .iter()
        .skip(scroll_offset)
        .take(DATAGRID_PERF_VISIBLE_ROWS)
        .cloned()
        .collect();
    let visible_data_rows = visible_entries
        .iter()
        .filter(|entry| matches!(entry, DataGridDisplayEntry::Row(_)))
        .count();
    metrics.rendered_cells = visible_data_rows * DATAGRID_PERF_COLS;
    {
        let mut perf = state.datagrid_perf.borrow_mut();
        perf.scroll_offset = scroll_offset;
        perf.metrics.rendered_cells = metrics.rendered_cells;
    }

    let mut visible_rows = Vec::with_capacity(visible_entries.len());
    let mut visible_source: Vec<Option<usize>> = Vec::with_capacity(visible_entries.len());
    let mut visible_group_labels: Vec<Option<String>> = Vec::with_capacity(visible_entries.len());
    let mut group_header_rows = Vec::new();
    for (display_row, entry) in visible_entries.iter().enumerate() {
        match entry {
            DataGridDisplayEntry::Group { label, count } => {
                group_header_rows.push(display_row);
                let collapsed = collapsed_groups.contains(label);
                let marker = if collapsed { "▶" } else { "▼" };
                let mut row = rustflash_flex::flexlib::DataRow::new();
                row.insert(
                    GROUP_HEADER_TEXT_FIELD.to_string(),
                    format!("{} {} · {} 行", marker, label, count),
                );
                visible_rows.push(row);
                visible_source.push(None);
                visible_group_labels.push(Some(label.clone()));
            }
            DataGridDisplayEntry::Row(source) => {
                visible_rows.push(rows[*source].clone());
                visible_source.push(Some(*source));
                visible_group_labels.push(None);
            }
        }
    }
    let mut grid = DataGrid::new()
        .with_columns(datagrid_perf_columns())
        .with_data(visible_rows)
        .with_preserved_row_order(true)
        .with_group_header_rows(group_header_rows);
    grid.sort_column = sort_column;
    grid.sort_descending = sort_descending;
    grid.selected_row = selected.and_then(|source| {
        visible_source
            .iter()
            .position(|candidate| *candidate == Some(source))
    });

    let widths: Vec<f32> = (0..grid.columns.len()).map(|i| grid.col_width(i)).collect();
    let sortable: Vec<bool> = grid.columns.iter().map(|c| c.sortable).collect();
    let header_h = grid.header_height;
    let row_h = grid.row_height;
    let grid_w = grid.total_width();
    let grid_h = header_h + DATAGRID_PERF_VISIBLE_ROWS as f32 * row_h;
    let visible_for_click = visible_source;
    let visible_groups_for_click = visible_group_labels;
    let selected_text = selected
        .map(|row| format!("已选原始行 {}", row + 1))
        .unwrap_or_else(|| "未选择".to_string());
    let first_display = if entries.is_empty() { 0 } else { scroll_offset + 1 };
    let last_display = if entries.is_empty() {
        0
    } else {
        (scroll_offset + visible_entries.len()).min(entries.len())
    };

    let group_names = vec![
        "不分组".to_string(),
        "年龄段".to_string(),
        "薪资千位".to_string(),
        "占比十位".to_string(),
    ];
    let filter_names: Vec<String> = std::iter::once("全部字段".to_string())
        .chain(datagrid_perf_columns().iter().map(|column| column.header_text.clone()))
        .collect();
    let group_description = group_names
        .get(group_mode)
        .cloned()
        .unwrap_or_else(|| "不分组".to_string());
    let filter_name = filter_names
        .get(filter_field)
        .cloned()
        .unwrap_or_else(|| "全部字段".to_string());
    let filter_description = if filter_text.trim().is_empty() {
        "未过滤".to_string()
    } else {
        format!("{}：{}", filter_name, filter_text)
    };

    let scrollbar = DataGridScrollBar::new().with_range(
        max_scroll as f32,
        scroll_offset as f32,
        entries.len() as f32,
        DATAGRID_PERF_VISIBLE_ROWS as f32,
    );
    let scroll_geometry = scrollbar.geometry(grid_h);
    let scroll_track_y = scroll_geometry.track_y;
    let scroll_thumb_y = scroll_geometry.thumb_y;
    let scroll_thumb_h = scroll_geometry.thumb_height;
    let scroll_travel = (scroll_geometry.track_height - scroll_geometry.thumb_height).max(0.0);
    let scroll_max = max_scroll as f32;
    let scroll_page = DATAGRID_PERF_VISIBLE_ROWS as isize;
    let sample = format!(
        "格式化样例：{} · {} · {} · {}",
        format_cell_value("85000", "money"),
        format_cell_value("5551234567", "phone"),
        format_cell_value("123456789", "ssn"),
        format_cell_value("1980-02-03", "shortdate")
    );
    let performance_text = if metrics.last_run {
        format!(
            "性能测试：生成 {:.1} ms · 全量排序 {:.1} ms · 100k 格式化 {:.1} ms · 可见窗口构建 {:.1} ms",
            metrics.generated_ms, metrics.sorted_ms, metrics.formatted_ms, metrics.visible_build_ms
        )
    } else {
        "点击“运行性能测试”测量 5000×20 数据生成、全量排序、100k 格式化和可见窗口构建。".to_string()
    };

    let body = column![
        row![
            text("分组").font_size(13.0).height(24.0),
            combo_box(group_names, group_mode)
                .width(Length::Fixed(110.0))
                .height(Length::Fixed(24.0))
                .on_select(Message::DataGridPerfGroup),
            text("过滤字段").font_size(13.0).height(24.0),
            combo_box(filter_names, filter_field)
                .width(Length::Fixed(110.0))
                .height(Length::Fixed(24.0))
                .on_select(Message::DataGridPerfFilterField),
            text_input("过滤关键词")
                .value(filter_text.clone())
                .width(Length::Fixed(170.0))
                .height(Length::Fixed(24.0))
                .on_input(|value| Message::DataGridPerfFilterText(value.to_string())),
            button("清空过滤").on_press(Message::DataGridPerfClearFilter),
        ].spacing(6.0),
        rustflash_flex::typed_ui::canvas(vec![
            custom(grid)
                .width(Length::Fixed(grid_w))
                .height(Length::Fixed(grid_h))
                .position(0.0, 0.0)
                .on_press_at(move |x, y| {
                    if y < header_h {
                        let mut start = 0.0f32;
                        for (i, &w) in widths.iter().enumerate() {
                            if x >= start && x < start + w {
                                return if sortable[i] {
                                    Message::DataGridPerfSort(i)
                                } else {
                                    Message::Noop
                                };
                            }
                            start += w;
                        }
                        return Message::Noop;
                    }
                    let row = ((y - header_h) / row_h.max(1.0)).floor() as i32;
                    if row < 0 {
                        return Message::Noop;
                    }
                    match visible_for_click.get(row as usize) {
                        Some(Some(source)) => Message::DataGridPerfSelect(*source),
                        _ => match visible_groups_for_click.get(row as usize) {
                            Some(Some(label)) => Message::DataGridPerfToggleGroup(label.clone()),
                            _ => Message::Noop,
                        },
                    }
                })
                .on_wheel(|delta, _, _| Message::DataGridPerfWheel(delta)),
            custom(scrollbar)
                .width(Length::Fixed(10.0))
                .height(Length::Fixed(grid_h))
                .position(grid_w - 10.0, 0.0)
                .visible(max_scroll > 0)
                .on_drag(move |phase, _, y| {
                    match phase {
                        DragPhase::Start | DragPhase::DoubleClick => {
                            if y < scroll_thumb_y {
                                Message::DataGridPerfScrollBy(-scroll_page)
                            } else if y >= scroll_thumb_y + scroll_thumb_h {
                                Message::DataGridPerfScrollBy(scroll_page)
                            } else {
                                Message::DataGridPerfScroll(datagrid_perf_scroll_offset(
                                    y,
                                    scroll_track_y,
                                    scroll_thumb_h,
                                    scroll_travel,
                                    scroll_max,
                                ))
                            }
                        }
                        DragPhase::Move => Message::DataGridPerfScroll(datagrid_perf_scroll_offset(
                            y,
                            scroll_track_y,
                            scroll_thumb_h,
                            scroll_travel,
                            scroll_max,
                        )),
                        DragPhase::End => Message::Noop,
                    }
                })
                .on_wheel(|delta, _, _| Message::DataGridPerfWheel(delta)),
        ])
        .width(Length::Fixed(grid_w))
        .height(Length::Fixed(grid_h)),
        row![
            button("向上滚动").on_press(Message::DataGridPerfScrollBy(-1)),
            button("向下滚动").on_press(Message::DataGridPerfScrollBy(1)),
            button("运行性能测试").on_press(Message::DataGridPerfRun),
            text(format!("{} · 当前窗口 {} 个数据单元格", selected_text, metrics.rendered_cells))
                .font_size(13.0)
                .height(24.0),
        ].spacing(8.0),
        text(format!(
            "{} · {} · 显示 {}–{} / {} 个显示行（滚动，不分页）",
            group_description, filter_description, first_display, last_display, entries.len()
        ))
        .font_size(13.0)
        .height(20.0),
        text(format!(
            "数据规模：{} 行 × {} 列 = {} 个单元格；过滤后 {} 行；滚动窗口最多 {} 个数据行。",
            metrics.rows, metrics.columns, metrics.cells, order.len(), DATAGRID_PERF_VISIBLE_ROWS
        ))
        .font_size(13.0)
        .height(20.0),
        text(performance_text).font_size(13.0).height(20.0),
        text(sample).font_size(12.0).height(20.0).text_color(rgb(80, 100, 125)),
    ]
    .spacing(5.0)
    .width(Length::Fill);
    page_shell("FlexDataGrid 5000×20：点击分组标题折叠/展开、过滤、排序、鼠标滚轮滚动与性能测试。", body)
}

fn p_convertible(state: &SamplesState) -> Element<Message> {
    let mut list = ConvertibleTreeList::new().with_items(vec![
        "Node 1".into(), "Node 2".into(), "Node 3".into(), "Node 4".into(), "Node 5".into(),
    ]);
    list.selected = state.convertible_sel;
    list.expanded = state.convertible_expanded;
    list.set_mode(match state.convertible_mode {
        1 => ConvertibleTreeList::FULL_LIST,
        2 => ConvertibleTreeList::ICON_LIST,
        3 => ConvertibleTreeList::TEXT_LIST,
        _ => ConvertibleTreeList::TREE,
    });
    let expanded = state.convertible_expanded;
    let mode_btn = |label: &'static str, idx: usize, cur: usize| {
        button(label).height(Length::Fixed(24.0)).on_press(Message::ConvertibleMode(idx))
            .background(if idx == cur { rgb(70, 130, 200) } else { rgb(232, 236, 242) })
    };
    let body = column![
        row![
            mode_btn("Tree", 0, state.convertible_mode),
            mode_btn("Full List", 1, state.convertible_mode),
            mode_btn("Icon List", 2, state.convertible_mode),
            mode_btn("Text List", 3, state.convertible_mode),
        ].spacing(6.0),
        custom(list).width(Length::Fixed(340.0)).height(Length::Fixed(220.0)).on_press_at(move |_, y| {
            let row = ((y - 4.0) / 20.0).floor() as i32;
            if row <= 0 {
                Message::ConvertibleRoot
            } else if expanded && (1..5).contains(&row) {
                Message::Convertible(row as usize)
            } else {
                Message::Noop
            }
        }),
        text("点击根节点展开/折叠，点击其他节点选中；上方切换 Tree / Full List / Icon List / Text List 模式；对应 Legacy: examples/ConvertibleTreeList/ConvertibleTreeList_Sample.swf").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(6.0).width(Length::Fill);
    page_shell("ConvertibleTreeList：Tree / List / Icon / Text 模式可切换的树列表。", body)
}

fn demo_mdi_manager() -> MDIManager {
    let mut m = MDIManager::new(820.0, 360.0);
    m.tile_padding = 10.0;
    m.snap_distance = 16.0;
    // 与 Legacy examples/MDI/MDI_Sample.mxml 的初始两个窗口一致。
    let w1 = MDIWindow::new(
        "Window 1 has a really really long title to show support for truncation",
    )
    .with_rect(30.0, 30.0, 400.0, 200.0);
    let w2 = MDIWindow::new("Window 2").with_rect(450.0, 30.0, 250.0, 300.0);
    m.adopt(w1);
    m.adopt(w2);
    m
}

fn parse_mdi_number(text: &str, min: f32, max: f32, fallback: f32) -> f32 {
    text.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(min, max))
        .unwrap_or(fallback)
}

fn mdi_log(state: &mut SamplesState, title: &str, event: &str) {
    state.mdi_log.push(format!("{title}: {event}"));
    if state.mdi_log.len() > 200 {
        let drain = state.mdi_log.len() - 200;
        state.mdi_log.drain(..drain);
    }
}

fn mdi_focus(state: &mut SamplesState, idx: usize) {
    if idx >= state.mdi.window_list.len() {
        return;
    }
    let prev = state.mdi.active_window();
    if prev == Some(idx) && state.mdi.z_order().last().copied() == Some(idx) {
        return;
    }
    if let Some(prev_idx) = prev {
        if prev_idx != idx && prev_idx < state.mdi.window_list.len() {
            let t = state.mdi.window_list[prev_idx].title.clone();
            mdi_log(state, &t, "windowFocusEnd");
        }
    }
    if prev != Some(idx) {
        let t = state.mdi.window_list[idx].title.clone();
        state.mdi.bring_to_front(idx);
        mdi_log(state, &t, "windowFocusStart");
    } else {
        state.mdi.bring_to_front(idx);
    }
}

fn mdi_rect_changed(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    (a.0 - b.0).abs() > 1e-4
        || (a.1 - b.1).abs() > 1e-4
        || (a.2 - b.2).abs() > 1e-4
        || (a.3 - b.3).abs() > 1e-4
}

fn mdi_drag_move(state: &mut SamplesState, x: f32, y: f32, log_move: bool) {
    let Some(session) = state.mdi_drag.clone() else {
        return;
    };
    let idx = session.window;
    let Some(win) = state.mdi.window_list.get(idx) else {
        state.mdi_drag = None;
        return;
    };
    let before = win.rect();
    let title = win.title.clone();
    let is_resize = session.handle.is_some();
    if let Some(handle) = session.handle {
        state.mdi.resize_window_with(idx, &session, x, y);
        if log_move {
            let after = state.mdi.window_list[idx].rect();
            if mdi_rect_changed(before, after) {
                mdi_log(state, &title, "windowResize");
            }
        }
        let _ = handle;
    } else {
        state.mdi.drag_window(idx, &session, x, y);
        if log_move {
            let after = state.mdi.window_list[idx].rect();
            if mdi_rect_changed(before, after) {
                mdi_log(state, &title, "windowDrag");
            }
        }
    }
    let _ = is_resize;
}

fn mdi_pointer(state: &mut SamplesState, phase: DragPhase, x: f32, y: f32) {
    match phase {
        DragPhase::Move => mdi_drag_move(state, x, y, true),
        DragPhase::End => {
            if let Some(session) = state.mdi_drag.take() {
                // 先应用抬起位置（兼容只发 down/up 的宿主），再结束拖动/缩放。
                state.mdi_drag = Some(session.clone());
                mdi_drag_move(state, x, y, true);
                state.mdi_drag = None;
                if let Some(w) = state.mdi.window_list.get_mut(session.window) {
                    w.dragging = false;
                    w.resizing = false;
                }
                if let Some(w) = state.mdi.window_list.get(session.window) {
                    let title = w.title.clone();
                    let ev = if session.handle.is_some() {
                        "windowResizeEnd"
                    } else {
                        "windowDragEnd"
                    };
                    mdi_log(state, &title, ev);
                }
            }
        }
        DragPhase::DoubleClick | DragPhase::Start => {
            let double = phase == DragPhase::DoubleClick;
            let Some((idx, hit)) = state.mdi.hit_test(x, y) else {
                state.mdi_drag = None;
                return;
            };
            if double && hit == MDIWindowHit::TitleBar {
                let title = state.mdi.window_list[idx].title.clone();
                let was_min = state.mdi.window_list[idx].minimized;
                let was_max = state.mdi.window_list[idx].maximized;
                if was_min {
                    state.mdi.restore_window(idx);
                    mdi_log(state, &title, "windowRestore");
                } else if was_max {
                    state.mdi.restore_window(idx);
                    mdi_log(state, &title, "windowRestore");
                } else {
                    state.mdi.maximize_restore_window(idx);
                    mdi_log(state, &title, "windowMaximize");
                }
                state.mdi_drag = None;
                return;
            }
            mdi_focus(state, idx);
            let win = state.mdi.window_list[idx].clone();
            let title = win.title.clone();
            match hit {
                MDIWindowHit::CloseButton => {
                    state.mdi_drag = None;
                    if state.mdi_confirm_close {
                        state.mdi_pending_close = Some(idx);
                        mdi_log(state, &title, "windowClose (confirm pending)");
                    } else {
                        state.mdi.remove(idx);
                        state.mdi_pending_close = None;
                        mdi_log(state, &title, "windowClose");
                    }
                }
                MDIWindowHit::MinimizeButton => {
                    state.mdi_drag = None;
                    state.mdi.minimize_window(idx);
                    mdi_log(state, &title, "windowMinimize");
                }
                MDIWindowHit::MaximizeButton => {
                    state.mdi_drag = None;
                    if win.maximized {
                        state.mdi.restore_window(idx);
                        mdi_log(state, &title, "windowRestore");
                    } else {
                        state.mdi.maximize_restore_window(idx);
                        mdi_log(state, &title, "windowMaximize");
                    }
                }
                MDIWindowHit::TitleBar => {
                    if win.minimized {
                        state.mdi_drag = None;
                        state.mdi.restore_window(idx);
                        mdi_log(state, &title, "windowRestore");
                    } else if win.maximized || !win.draggable {
                        state.mdi_drag = None;
                    } else {
                        let grab = (x - win.x, y - win.y);
                        if let Some(w) = state.mdi.window_list.get_mut(idx) {
                            w.dragging = true;
                        }
                        state.mdi_drag = Some(MDIDragSession {
                            window: idx,
                            handle: None,
                            start_pointer: (x, y),
                            grab_offset: grab,
                            original_rect: win.rect(),
                        });
                        mdi_log(state, &title, "windowDragStart");
                    }
                }
                MDIWindowHit::Resize(handle) => {
                    if win.minimized || win.maximized || !win.resizable {
                        state.mdi_drag = None;
                    } else {
                        if let Some(w) = state.mdi.window_list.get_mut(idx) {
                            w.resizing = true;
                        }
                        state.mdi_drag = Some(MDIDragSession {
                            window: idx,
                            handle: Some(handle),
                            start_pointer: (x, y),
                            grab_offset: (0.0, 0.0),
                            original_rect: win.rect(),
                        });
                        mdi_log(state, &title, "windowResizeStart");
                    }
                }
                MDIWindowHit::Client | MDIWindowHit::Outside => {
                    state.mdi_drag = None;
                }
            }
        }
    }
}

fn mdi_add_window(state: &mut SamplesState) {
    let title = format!("Window {}", state.mdi.window_list.len() + 1);
    let mut w = MDIWindow::new(title.clone());
    w.width = 350.0;
    w.height = 200.0;
    let w = w.fit_min_size();
    state.mdi.add(w);
    state.mdi_pending_close = None;
    mdi_log(state, &title, "windowAdd");
}

fn p_mdi(state: &SamplesState) -> Element<Message> {
    let mut desktop_children: Vec<Element<Message>> = Vec::new();
    for &ix in state.mdi.z_order() {
        if let Some(w) = state.mdi.window_list.get(ix) {
            desktop_children.push(
                custom(w.clone())
                    .width(Length::Fixed(w.width))
                    .height(Length::Fixed(w.height)),
            );
        }
    }
    let desktop = custom_with(MDICanvas::new(), desktop_children)
        .width(Length::Fixed(820.0))
        .height(Length::Fixed(360.0))
        .on_drag(|phase, x, y| Message::MDIPointer(phase, x, y));

    let toolbar1 = row![
        button("Add Window").height(Length::Fixed(24.0)).on_press(Message::MDIAdd),
        button("Cascade").height(Length::Fixed(24.0)).on_press(Message::MDICascade),
        button("Tile").height(Length::Fixed(24.0)).on_press(Message::MDITile(false)),
        button("Tile + Fill Space").height(Length::Fixed(24.0)).on_press(Message::MDITile(true)),
        button("Show All").height(Length::Fixed(24.0)).on_press(Message::MDIShowAll),
        text("Tile Padding").font_size(13.0).height(24.0),
        text_input("10")
            .value(state.mdi_tile_padding_text.clone())
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(24.0))
            .on_input(|v| Message::MDITilePadding(v.to_string())),
        text("Snap Distance").font_size(13.0).height(24.0),
        text_input("16")
            .value(state.mdi_snap_distance_text.clone())
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(24.0))
            .on_input(|v| Message::MDISnapDistance(v.to_string())),
    ]
    .spacing(6.0);

    let effects = ["No effects", "Vista", "Linear"];
    let toolbar2 = row![
        checkbox("Show Event Monitor")
            .checked(state.mdi_show_log)
            .font_size(13.0)
            .height(Length::Fixed(24.0))
            .on_press(Message::MDIToggleLog),
        checkbox("Confirm window close")
            .checked(state.mdi_confirm_close)
            .font_size(13.0)
            .height(Length::Fixed(24.0))
            .on_press(Message::MDIToggleConfirmClose),
        text("Effects").font_size(13.0).height(24.0),
        combo_box(effects.to_vec(), state.mdi_effect)
            .width(Length::Fixed(120.0))
            .height(Length::Fixed(24.0))
            .on_select(Message::MDIEffect),
    ]
    .spacing(10.0);

    let mut body_items: Vec<Element<Message>> = vec![toolbar1, toolbar2, desktop];

    if let Some(idx) = state.mdi_pending_close {
        if let Some(w) = state.mdi.window_list.get(idx) {
            body_items.push(
                row![
                    text(format!("Seriously? Close \"{}\"?", w.title))
                        .font_size(14.0)
                        .height(24.0),
                    button("Yes").height(Length::Fixed(24.0)).on_press(Message::MDIConfirmCloseYes),
                    button("No").height(Length::Fixed(24.0)).on_press(Message::MDIConfirmCloseNo),
                ]
                .spacing(8.0),
            );
        }
    }

    if state.mdi_show_log {
        let start = state.mdi_log.len().saturating_sub(6);
        let mut log_lines: Vec<Element<Message>> = state.mdi_log[start..]
            .iter()
            .map(|line| {
                text(line.clone())
                    .font_size(12.0)
                    .height(14.0)
                    .width(Length::Fill)
                    .text_color(rgb(40, 48, 60))
            })
            .collect();
        if log_lines.is_empty() {
            log_lines.push(
                text("(no events yet)")
                    .font_size(12.0)
                    .height(14.0)
                    .text_color(rgb(140, 148, 160)),
            );
        }
        body_items.push(
            column(log_lines)
                .spacing(0.0)
                .padding(4.0)
                .background(rgb(255, 255, 255))
                .width(Length::Fixed(820.0))
                .height(Length::Fixed(96.0)),
        );
    }

    let active = state
        .mdi
        .active_window()
        .map(|i| format!("{} / {}", i + 1, state.mdi.window_list.len()))
        .unwrap_or_else(|| format!("无 / {}", state.mdi.window_list.len()));
    body_items.push(
        text(format!(
            "当前活动窗口: {active}（拖动标题栏移动；拖边缘/角落缩放；双击标题栏最大化/还原；点标题栏按钮最小化/最大化/关闭）"
        ))
        .font_size(13.0)
        .height(18.0)
        .text_color(rgb(110, 120, 135)),
    );
    body_items.push(
        text("对应 Legacy: examples/MDI/MDI_Sample.swf（初始窗口、工具栏、吸附距离与事件监视器与 Legacy 对齐）")
            .font_size(13.0)
            .height(18.0)
            .text_color(rgb(120, 130, 145)),
    );

    let body = column(body_items).spacing(6.0).width(Length::Fill);
    page_shell("MDI：多文档窗口画布，支持拖动、缩放、焦点层叠、最小化托盘、平铺/层叠与吸附。", body)
}

fn p_scheduling(state: &SamplesState) -> Element<Message> {
    let mut timeline = Timeline::new().with_range(0.0, 24.0);
    timeline.step = 1.0;
    timeline.current_time = state.timeline_time;
    let mut viewer = ScheduleViewer::new()
        .with_entries(vec![
            "08:00 晨会".into(),
            "09:30 需求评审".into(),
            "13:00 开发实现".into(),
            "16:00 代码评审".into(),
        ])
        .with_hours(8.0, 18.0);
    viewer.selected = state.schedule_sel;
    let cur_s = state.schedule_sel.unwrap_or(0);
    let body = column![
        text(format!("Timeline（点击定位当前时间，当前 {:.0}:00）", state.timeline_time)).font_size(14.0).height(18.0),
        custom(timeline).width(Length::Fixed(720.0)).height(Length::Fixed(32.0)).on_press_at(|x, _| {
            Message::TimelineAt((x / 30.0).clamp(0.0, 24.0).round())
        }),
        text("ScheduleViewer（点击选择日程）").font_size(14.0).height(18.0),
        custom(viewer).width(Length::Fixed(720.0)).height(Length::Fixed(260.0)).on_press_at(move |_, y| {
            if y >= 24.0 {
                let row = ((y - 24.0) / 22.0).floor() as i32;
                if (0..4).contains(&row) { return Message::ScheduleRow(row as usize); }
            }
            Message::ScheduleRow(cur_s)
        }),
        text("对应 Legacy: examples/SchedulingFramework/ScheduleViewer1_Sample.swf").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(6.0).width(Length::Fill);
    page_shell("SchedulingFramework：时间轴 + 日程查看器（点击定位时间 / 选中日程）。", body)
}

fn p_forms(state: &SamplesState) -> Element<Message> {
    let mut form = AdvancedForm::new();
    form.row_gap = Some(6.0);
    let children = vec![
        prompt_row("Name", "First and Last Names", 10, state.prompt_focus),
        prompt_row("Department", "Biology", 11, state.prompt_focus),
        prompt_row("Address", "Address", 12, state.prompt_focus),
        row![
            button("Submit").height(Length::Fixed(26.0)).on_press(Message::SubmitForm),
            text(format!("已提交 {} 次", state.form_submitted)).font_size(14.0).height(26.0),
        ].spacing(8.0),
    ];
    let search = match state.highlighter_step {
        0 => "word",
        1 => "Highlight",
        _ => "",
    };
    let mut hi = Highlighter::new().with_text("Highlight all instances of word. Find and highlight next/previous.");
    hi.set_search(search);
    let matches = hi.match_count();
    let body = column![
        custom_with(form, children).width(Length::Fixed(560.0)).height(Length::Fixed(210.0)),
        text(format!("Highlighter（点击切换搜索词：\"{}\"，匹配 {} 处）", search, matches)).font_size(14.0).height(18.0),
        custom(hi).width(Length::Fixed(560.0)).height(Length::Fixed(24.0)).on_press(Message::HighlighterClick),
        text("对应 Legacy: AdvancedForm_Sample.swf / Highlighter_Sample.swf").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(8.0).width(Length::Fill);
    page_shell("AdvancedForm / Highlighter：可撤销表单与文本高亮匹配。", body)
}

fn prompt_row(label_text: &str, prompt: &str, idx: usize, focus: Option<usize>) -> Element<Message> {
    let mut input = PromptingTextInput::new().with_prompt(prompt);
    input.focused = focus == Some(idx);
    row![
        text(label_text.to_string()).font_size(14.0).width(Length::Fixed(150.0)).height(Length::Fixed(24.0)),
        custom(input)
            .width(Length::Fixed(220.0))
            .height(Length::Fixed(24.0))
            .on_press(Message::PromptFocus(Some(idx))),
    ].spacing(8.0)
}

fn p_misc(state: &SamplesState) -> Element<Message> {
    let mut img = Base64Image::from_data_uri(
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
    );
    img.img_width = 120.0;
    img.img_height = 90.0;
    let mut map = ImageMap::new();
    map.add_hotspot(rustflash_flex::flexlib::Hotspot::new(10.0, 10.0, 80.0, 40.0, "ImageMap Hotspot"));
    map.selected = state.hotspot;
    let area = Area::new().with_coords("0,0,60,30").with_shape("rect");
    let mut fire = Fire::new();
    fire.heat = state.fire_heat;
    fire.intensity = 1.0 + state.fire_heat;
    let body = row![
        column![
            text("Base64Image（1×1 PNG 解码，显示为 120×90）").font_size(14.0).height(18.0),
            custom(img).width(Length::Fixed(120.0)).height(Length::Fixed(90.0)),
        ].spacing(4.0),
        column![
            text(format!("Fire（点击加热 {}%）", (state.fire_heat * 100.0).round())).font_size(14.0).height(18.0),
            custom(fire).width(Length::Fixed(60.0)).height(Length::Fixed(60.0)).on_press(Message::FireClick),
        ].spacing(4.0),
        column![
            text(format!("IconLoader（点击 {} 次）", state.icon_clicks)).font_size(14.0).height(18.0),
            custom(IconLoader::new().with_source("assets/icon.png")).width(Length::Fixed(80.0)).height(Length::Fixed(80.0)).on_press(Message::IconClick),
        ].spacing(4.0),
        column![
            text(format!("ImageMap（热点: {}）", state.hotspot.map(|i| format!("#{}", i + 1)).unwrap_or_else(|| "无".into()))).font_size(14.0).height(18.0),
            custom(map).width(Length::Fixed(180.0)).height(Length::Fixed(120.0)).on_press_at(|x, y| {
                let hit = x >= 10.0 && x <= 90.0 && y >= 10.0 && y <= 50.0;
                Message::Hotspot(if hit { Some(0) } else { None })
            }),
        ].spacing(4.0),
        column![
            text(format!("Area（点击 {} 次）", state.area_clicks)).font_size(14.0).height(18.0),
            custom(area).width(Length::Fixed(140.0)).height(Length::Fixed(60.0)).on_press(Message::AreaClick),
        ].spacing(4.0),
    ].spacing(14.0).width(Length::Fill);
    page_shell("Base64Image / Fire / IconLoader / ImageMap / Area：自绘与资源类 Flexlib 控件。", body)
}

fn p_charts_skins(state: &SamplesState) -> Element<Message> {
    let mut chart = HorizontalAxisDataSelector::new().with_values(vec![10.0, 25.0, 18.0, 40.0, 32.0, 52.0]);
    chart.selected = state.chart_sel;
    let cur_c = chart.selected.unwrap_or(0);
    let mut flow = AdobeFlowLayout::new();
    flow.flow.h_gap = Some(6.0);
    flow.flow.v_gap = Some(6.0);
    let mut btn_skin = EnhancedButtonSkin::new();
    btn_skin.selected = state.color_index % 2 == 1;
    let thumb = if state.color_index % 2 == 1 {
        SliderThumbHighlightSkin::no_grip()
    } else {
        SliderThumbHighlightSkin::new()
    };
    let body = column![
        row![
            column![
                text(format!("HorizontalAxisDataSelector（点击选择数据点: {}）", chart.selected_value().map(|v| format!("{v}")).unwrap_or_else(|| "无".into()))).font_size(14.0).height(18.0),
                custom(chart).width(Length::Fixed(360.0)).height(Length::Fixed(90.0)).on_press_at(move |x, _| {
                    let i = (x / 24.0).floor() as i32;
                    Message::ChartPoint(if (0..6).contains(&i) { i as usize } else { cur_c })
                }),
                text("AdobeFlowLayout").font_size(14.0).height(18.0),
                custom_with(flow, vec![
                    button("A").height(Length::Fixed(24.0)),
                    button("B").height(Length::Fixed(24.0)),
                    button("C").height(Length::Fixed(24.0)),
                    button("D").height(Length::Fixed(24.0)),
                ]).width(Length::Fixed(260.0)).height(Length::Fixed(90.0)),
            ].spacing(6.0).width(Length::Fixed(380.0)),
            column![
                text("Skins（点击切换选中皮肤）").font_size(14.0).height(18.0),
                custom(btn_skin).width(Length::Fixed(140.0)).height(Length::Fixed(40.0)).on_press(Message::ColorPicked(rustflash_flex::core::Color::from_rgb(0, 0, 0))),
                row![
                    custom(SliderHighlightSkin::new()).width(Length::Fixed(140.0)).height(Length::Fixed(6.0)),
                    custom(thumb).width(Length::Fixed(24.0)).height(Length::Fixed(24.0)),
                    custom(TabPopUpButtonSkin::new()).width(Length::Fixed(20.0)).height(Length::Fixed(20.0)),
                ].spacing(8.0),
                text("ColorPicker（默认调色板循环）").font_size(14.0).height(18.0),
                rustflash_flex::typed_ui::color_picker(rustflash_flex::core::Color::from_rgb(0x22, 0x66, 0xAA))
                    .width(Length::Fixed(60.0)).height(Length::Fixed(24.0))
                    .on_color(|c| { let _ = c; Message::ColorPicked(c) }),
            ].spacing(6.0).width(Length::Fixed(240.0)),
        ].spacing(16.0).width(Length::Fill),
        text(format!("皮肤状态: selected={}  color index={}", state.color_index % 2 == 1, state.color_index)).font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
        text("对应 Legacy: EnhancedButtonSkin / EnhancedButtonSkin_Sample.swf").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(8.0).width(Length::Fill);
    page_shell("Charts / Skins / Layout：数据轴选择器、AdobeFlowLayout、5 个 Flexlib 皮肤类。", body)
}

fn p_popup_toolbar(state: &SamplesState) -> Element<Message> {
    let mut bar = PopUpToolBar::new().with_items(vec![
        "New".into(), "Open".into(), "Save".into(), "Export".into(), "Print".into(),
    ]);
    bar.open = state.popup_toolbar_open;
    bar.selected = state.popup_toolbar_sel;
    let open = state.popup_toolbar_open;
    let cur = state.popup_toolbar_sel.unwrap_or(0);
    let cur_label = bar.items.get(cur).map(|s| s.as_str()).unwrap_or("-").to_string();
    let body = column![
        custom(bar).width(Length::Fixed(320.0)).height(Length::Fixed(22.0 + 5.0 * 26.0)).on_press_at(move |_, y| {
            if y < 22.0 {
                Message::PopupToolbarToggle
            } else if open {
                let i = ((y - 22.0) / 26.0).floor() as i32;
                if (0..5).contains(&i) { return Message::PopupToolbarSelect(i as usize); }
                Message::Noop
            } else {
                Message::Noop
            }
        }),
        text(format!("状态: {} · 选中: {}", if open { "展开" } else { "折叠" }, cur_label)).font_size(14.0).height(18.0),
        text("点击标题栏展开/折叠，点击工具项选中；对应 Legacy: flexlib/containers/PopUpToolBar").font_size(13.0).height(18.0).text_color(rgb(120, 130, 145)),
    ].spacing(6.0).width(Length::Fill);
    page_shell("PopUpToolBar：可弹出工具条（标题栏展开/折叠，工具项选中）。", body)
}

/// 渲染指定序号的 Legacy flexlib 示例页面内容（不含顶部导航栏，供 flex-demos 等外壳复用）。
pub fn view_page(state: &SamplesState, page: usize) -> Element<Message> {
    match page.min(SAMPLE_NAMES.len().saturating_sub(1)) {
        0 => p_canvas_button(state),
        1 => p_window_shade(state),
        2 => p_flow(state),
        3 => p_prompting(state),
        4 => p_sliders(state),
        5 => p_accordion(state),
        6 => p_supertab(state),
        7 => p_docker(state),
        8 => p_drag_canvas(state),
        9 => p_scroll_menus(state),
        10 => p_vertical_menu(state),
        11 => p_treegrid(state),
        12 => p_convertible(state),
        13 => p_mdi(state),
        14 => p_scheduling(state),
        15 => p_forms(state),
        16 => p_misc(state),
        17 => p_charts_skins(state),
        18 => p_popup_toolbar(state),
        19 => p_tweener(state),
        20 => p_datagrid(state),
        21 => p_datagrid_perf(state),
        22 => p_complex_grid(state),
        _ => p_charts_skins(state),
    }
}

pub fn view(state: &SamplesState) -> Element<Message> {
    let page = state.page.min(SAMPLE_NAMES.len().saturating_sub(1));
    let total = SAMPLE_NAMES.len();
    let labels: Vec<String> = DEMO_LABELS.iter().map(|s| s.to_string()).collect();

    let header = row![
        text("Flexlib Demos")
            .font_size(16.0)
            .height(Length::Fixed(26.0))
            .width(Length::Fixed(118.0))
            .text_color(rgb(255, 255, 255)),
        text("Rust Flexlib 示例浏览器")
            .font_size(13.0)
            .height(Length::Fixed(26.0))
            .width(Length::Fixed(150.0))
            .text_color(rgb(168, 182, 202)),
        button("◀ 上一个").height(Length::Fixed(26.0)).on_press(Message::Prev),
        button("下一个 ▶").height(Length::Fixed(26.0)).on_press(Message::Next),
        text(format!("{} / {} · {}", page + 1, total, SAMPLE_NAMES[page]))
            .font_size(14.0)
            .height(Length::Fixed(26.0))
            .width(Length::Fill)
            .text_color(rgb(226, 234, 244)),
    ]
    .spacing(8.0)
    .padding_xy(12.0, 0.0)
    .align_y(Align::Center)
    .width(Length::Fill)
    .height(Length::Fixed(44.0))
    .background(rgb(36, 48, 66));

    let sidebar = column![
        text(format!("示例列表 ({})", total))
            .font_size(14.0)
            .height(Length::Fixed(24.0))
            .width(Length::Fill)
            .text_color(rgb(60, 74, 94)),
        list(labels, Some(page))
            .width(Length::Fill)
            .height(Length::Fill)
            .font_size(14.0)
            .on_select(|i| Message::Select(i)),
    ]
    .padding(10.0)
    .spacing(8.0)
    .width(Length::Fixed(236.0))
    .height(Length::Fill)
    .background(rgb(255, 255, 255));

    let content = container(view_page(state, page))
        .padding(10.0)
        .width(Length::Fill)
        .height(Length::Fill)
        .background(rgb(255, 255, 255));

    let body = row![sidebar, content]
        .spacing(10.0)
        .width(Length::Fill)
        .height(Length::Fill);

    column![header, body]
        .padding(12.0)
        .spacing(8.0)
        .width(Length::Fill)
        .height(Length::Fill)
        .background(rgb(245, 247, 250))
}

#[cfg(any(windows, target_arch = "wasm32"))]
/// 动画时钟：仅在 Tweener 页播放时才投递消息，避免其他页面每帧全量重建/重绘。
fn tweener_tick(state: &mut SamplesState, dt: f32) -> Option<Message> {
    if state.page == 19 && state.tweener_animating {
        Some(Message::TweenerTick(dt as f64))
    } else {
        None
    }
}

#[cfg(windows)]
pub fn run_native() -> i32 {
    rustflash_flex::typed_ui::native::run_native(
        |state| {
            let page = state.page.min(SAMPLE_NAMES.len() - 1);
            format!("Flexlib Demos — {} ({}/{})", SAMPLE_NAMES[page], page + 1, SAMPLE_NAMES.len())
        },
        rgb(245, 247, 250),
        SamplesState::default(),
        update,
        view,
        tweener_tick,
    )
}

#[cfg(target_arch = "wasm32")]
rustflash_flex::flex_wasm_app! {
    state: SamplesState,
    message: Message,
    initial: SamplesState { page: INITIAL_PAGE.load(Ordering::Relaxed).clamp(0, SAMPLE_NAMES.len() as i32 - 1) as usize, ..SamplesState::default() },
    update: update,
    view: view,
    background: rgb(245, 247, 250),
    default_size: (1280, 800),
    value: |state| state.page as i32,
    tick: tweener_tick,
}

#[cfg(test)]
mod tests {
    // Flex 绘制会访问 rustflash-render 的全局字体槽（非线程安全），测试串行执行。
    pub(crate) static TEST_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    use super::*;
    use rustflash_flex::flexlib::AdvancedCellIndex;
    use rustflash_flex::typed_ui::{Runtime, TextKey};

    fn non_bg(rt: &Runtime<SamplesState, Message>) -> usize {
        let bg = [245u8, 247, 250];
        rt.rgba().chunks_exact(4).filter(|p| p[0] != bg[0] || p[1] != bg[1] || p[2] != bg[2]).count()
    }

    #[test]
    fn every_sample_page_renders_and_selects() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(SAMPLE_NAMES.len(), SAMPLE_SWFS.len());
        for i in 0..SAMPLE_NAMES.len() {
            let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
            rt.send(Message::Select(i));
            assert_eq!(rt.state().page, i, "page {i} not selected");
            assert!(rt.program().root().tree.ids().len() > 5, "page {i} has too few nodes");
            let px = non_bg(&rt);
            assert!(px > 300, "page {i} ({}) rendered only {px} non-bg pixels", SAMPLE_NAMES[i]);
        }
    }

    #[test]
    fn tweener_demo_circle_animates_out_and_back() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(19));
        assert_eq!(rt.state().page, 19);
        assert_eq!(rt.state().tweener_circle_x, 20.0);
        assert_eq!(rt.state().tweener_circle_radius, 12.0);

        // 播放：推进 2 秒（一段），圆应右移到 x=728、半径增大到 64
        rt.send(Message::TweenerPlay);
        for _ in 0..120 {
            rt.send(Message::TweenerTick(16.6667));
        }
        assert!((rt.state().tweener_circle_x - 728.0).abs() < 5.0, "x={}", rt.state().tweener_circle_x);
        assert!((rt.state().tweener_circle_radius - 64.0).abs() < 5.0, "r={}", rt.state().tweener_circle_radius);

        // 再推进 2 秒：回到原点并缩小
        for _ in 0..120 {
            rt.send(Message::TweenerTick(16.6667));
        }
        assert!((rt.state().tweener_circle_x - 20.0).abs() < 5.0, "x={}", rt.state().tweener_circle_x);
        assert!((rt.state().tweener_circle_radius - 12.0).abs() < 5.0, "r={}", rt.state().tweener_circle_radius);
        assert!(rt.state().tweener_animating, "应循环播放");

        // 停止后时钟不再推进
        rt.send(Message::TweenerStop);
        let frozen_x = rt.state().tweener_circle_x;
        rt.send(Message::TweenerTick(500.0));
        assert_eq!(rt.state().tweener_circle_x, frozen_x);
        // 重置回原点
        rt.send(Message::TweenerReset);
        assert_eq!(rt.state().tweener_circle_x, 20.0);
        assert_eq!(rt.state().tweener_circle_radius, 12.0);
    }

    #[test]
    fn canvas_button_and_window_shade_callbacks_work() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        let before = rt.state().canvas_clicks;
        rt.send(Message::CanvasClick);
        assert_eq!(rt.state().canvas_clicks, before + 1);
        rt.send(Message::ToggleShade);
        assert!(!rt.state().shade_open);
        rt.send(Message::Next);
        assert_eq!(rt.state().page, 1);
        rt.send(Message::Prev);
        assert_eq!(rt.state().page, 0);
    }

    #[test]
    fn pointer_click_on_canvas_button_dispatches_typed_message() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        let id = rt.program().root().tree.ids().into_iter().find(|id| {
            rt.program().root().tree.node(*id).class_name == "flexlib.controls.CanvasButton"
        }).expect("CanvasButton node");
        let r = rt.program().root().tree.local_rect(id);
        let before = rt.state().canvas_clicks;
        assert!(rt.pointer_up(r.x + r.w * 0.5, r.y + r.h * 0.5));
        assert_eq!(rt.state().canvas_clicks, before + 1);
    }

    #[test]
    fn frame_layout_contains_rendered_pixels() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        assert!(non_bg(&rt) > 1000);
        assert_eq!(rt.width(), 1100);
        assert_eq!(rt.height(), 720);
    }


    #[test]
    fn demo_labels_match_samples() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(DEMO_LABELS.len(), SAMPLE_NAMES.len());
    }

    #[test]
    fn sidebar_list_click_switches_example() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1280, 800, rgb(245, 247, 250), SamplesState::default(), update, view);
        let list_id = rt
            .program()
            .root()
            .tree
            .ids()
            .into_iter()
            .find(|id| rt.program().root().tree.node(*id).class_name == "mx.controls.List")
            .expect("sidebar List node");
        let r = rt.program().root().tree.local_rect(list_id);
        // 点击第 6 行（索引 5）。
        let y = r.y + 5.0 * 22.0 + 11.0;
        assert!(rt.pointer_up(r.x + r.w * 0.5, y), "click sidebar row");
        assert_eq!(rt.state().page, 5);
    }
    fn click_node(rt: &mut Runtime<SamplesState, Message>, class_name: &str, lx: f32, ly: f32) {
        let tree = &rt.program().root().tree;
        // 某些容器会生成同名子节点（SuperTabBar 的标签子节点等），取面积最大的那个即组件本体。
        let id = tree
            .ids()
            .into_iter()
            .filter(|id| tree.node(*id).class_name == class_name)
            .max_by(|a, b| {
                let ra = tree.local_rect(*a);
                let rb = tree.local_rect(*b);
                (ra.w * ra.h).partial_cmp(&(rb.w * rb.h)).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or_else(|| panic!("{class_name} node not found on page {}", rt.state().page));
        let r = tree.local_rect(id);
        assert!(r.w > 0.0 && r.h > 0.0, "{class_name} has empty rect");
        assert!(
            rt.pointer_up(r.x + lx, r.y + ly),
            "click ({lx},{ly}) in {class_name} (rect {},{},{},{}) on page {} was not handled",
            r.x, r.y, r.w, r.h, rt.state().page
        );
    }

    fn drag_node(rt: &mut Runtime<SamplesState, Message>, class_name: &str, from_x: f32, from_y: f32, to_x: f32, to_y: f32) {
        let tree = &rt.program().root().tree;
        let id = tree
            .ids()
            .into_iter()
            .filter(|id| tree.node(*id).class_name == class_name)
            .max_by(|a, b| {
                let ra = tree.local_rect(*a);
                let rb = tree.local_rect(*b);
                (ra.w * ra.h).partial_cmp(&(rb.w * rb.h)).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or_else(|| panic!("{class_name} node not found on page {}", rt.state().page));
        let r = tree.local_rect(id);
        assert!(rt.pointer_down(r.x + from_x, r.y + from_y), "pointer down in {class_name}");
        rt.pointer_move(r.x + to_x, r.y + to_y);
        assert!(rt.pointer_up(r.x + to_x, r.y + to_y), "pointer up in {class_name}");
    }

    #[test]
    fn interactive_widgets_handle_pointer_clicks() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);

        // 5: H/V Accordion（点击各标题栏中心，避开展开面板内容区）
        // 布局：标题 22px，选中内容 120px。初始选中 0：标题1 在 [142,164)；
        // 选中 1 后标题2 在 [164,186)。
        rt.send(Message::Select(5));
        click_node(&mut rt, "flexlib.containers.HAccordion", 153.0, 100.0);
        assert_eq!(rt.state().accordion_h, 1);
        click_node(&mut rt, "flexlib.containers.HAccordion", 175.0, 100.0);
        assert_eq!(rt.state().accordion_h, 2);
        click_node(&mut rt, "flexlib.containers.VAccordion", 60.0, 70.0);
        assert_eq!(rt.state().accordion_v, 1);
        click_node(&mut rt, "flexlib.containers.VAccordion", 60.0, 90.0);
        assert_eq!(rt.state().accordion_v, 2);

        // 6: SuperTabNavigator / SuperTabBar
        rt.send(Message::Select(6));
        click_node(&mut rt, "flexlib.containers.SuperTabNavigator", 150.0, 10.0);
        let tab = rt.state().supertab;
        assert!(tab > 0, "supertab should change, got {tab}");
        click_node(&mut rt, "flexlib.controls.SuperTabBar", 150.0, 10.0);
        assert!(rt.state().supertab_bar > 0);

        // 7: Docker / DockableToolBar
        rt.send(Message::Select(7));
        click_node(&mut rt, "flexlib.containers.Docker", 516.0, 100.0);
        assert_eq!(rt.state().docker, 2);
        click_node(&mut rt, "flexlib.controls.DockableToolBar", 20.0, 12.0);
        assert!(!rt.state().toolbar_docked);

        // 8: Drag / Button scrolling canvas
        rt.send(Message::Select(8));
        // 拖拽向左上平移：内容跟手，offset = -(位移)。
        drag_node(&mut rt, "flexlib.controls.DragScrollingCanvas", 170.0, 75.0, 100.0, 50.0);
        assert_eq!(rt.state().drag_scroll_x, 70.0);
        assert_eq!(rt.state().drag_scroll_y, 25.0);
        // 仅四边箭头有效：右箭头 (330,75) → x+60；下箭头 (170,140) → y+60。
        click_node(&mut rt, "flexlib.controls.ButtonScrollingCanvas", 330.0, 75.0);
        assert_eq!(rt.state().btn_scroll_x, 60.0);
        assert_eq!(rt.state().btn_scroll_y, 0.0);
        click_node(&mut rt, "flexlib.controls.ButtonScrollingCanvas", 170.0, 140.0);
        assert_eq!(rt.state().btn_scroll_x, 60.0);
        assert_eq!(rt.state().btn_scroll_y, 60.0);
        // 画布中心点击不滚动。
        click_node(&mut rt, "flexlib.controls.ButtonScrollingCanvas", 170.0, 75.0);
        assert_eq!(rt.state().btn_scroll_x, 60.0);
        assert_eq!(rt.state().btn_scroll_y, 60.0);

        // 9: Scrollable menus / menu bar / popup
        rt.send(Message::Select(9));
        click_node(&mut rt, "flexlib.controls.ScrollableMenu", 40.0, 102.0);
        assert_eq!(rt.state().menu1, Some(4));
        click_node(&mut rt, "flexlib.controls.ScrollableArrowMenu", 40.0, 165.0);
        assert_eq!(rt.state().menu2_scroll, 1);
        // 滚动后首项下移 12（箭头区）+ 4（padding）：y=40 → 第 2 个可见项。
        click_node(&mut rt, "flexlib.controls.ScrollableArrowMenu", 40.0, 40.0);
        assert_eq!(rt.state().menu2_sel, Some(2));
        click_node(&mut rt, "flexlib.controls.ScrollableMenuBar", 8.0, 10.0);
        assert_eq!(rt.state().menubar, Some(0));
        click_node(&mut rt, "flexlib.controls.ScrollablePopUpMenuButton", 40.0, 12.0);
        assert!(rt.state().popup_open);

        // 10: VerticalMenuBar
        rt.send(Message::Select(10));
        click_node(&mut rt, "flexlib.controls.VerticalMenuBar", 40.0, 80.0);
        assert_eq!(rt.state().vmenu, Some(3));

        // 11: TreeGrid
        rt.send(Message::Select(11));
        click_node(&mut rt, "flexlib.controls.TreeGrid", 60.0, 72.0);
        assert_eq!(rt.state().treegrid_row, Some(2));

        // 12: ConvertibleTreeList
        rt.send(Message::Select(12));
        click_node(&mut rt, "flexlib.containers.ConvertibleTreeList", 40.0, 14.0);
        assert!(!rt.state().convertible_expanded);
        click_node(&mut rt, "flexlib.containers.ConvertibleTreeList", 40.0, 14.0);
        assert!(rt.state().convertible_expanded);
        click_node(&mut rt, "flexlib.containers.ConvertibleTreeList", 40.0, 54.0);
        assert_eq!(rt.state().convertible_sel, Some(2));

        // 13: MDI 交互（拖动/缩放/焦点/标题栏按钮）见 mdi_drag_resize_focus_and_controls
        rt.send(Message::Select(13));
        assert_eq!(rt.state().mdi.window_list.len(), 2);

        // 14: Scheduling
        rt.send(Message::Select(14));
        click_node(&mut rt, "flexlib.scheduling.Timeline", 180.0, 12.0);
        assert_eq!(rt.state().timeline_time, 6.0);
        click_node(&mut rt, "flexlib.scheduling.ScheduleViewer", 80.0, 78.0);
        assert_eq!(rt.state().schedule_sel, Some(2));

        // 15: AdvancedForm / Highlighter
        rt.send(Message::Select(15));
        click_node(&mut rt, "flexlib.controls.PromptingTextInput", 80.0, 12.0);
        assert!(matches!(rt.state().prompt_focus, Some(10..=12)), "prompt focus = {:?}", rt.state().prompt_focus);
        click_node(&mut rt, "flexlib.controls.Highlighter", 80.0, 12.0);
        assert_eq!(rt.state().highlighter_step, 1);

        // 16: Fire / IconLoader / ImageMap / Area
        rt.send(Message::Select(16));
        click_node(&mut rt, "flexlib.controls.Fire", 30.0, 30.0);
        assert!((rt.state().fire_heat - 0.1).abs() < 1e-6);
        click_node(&mut rt, "flexlib.controls.IconLoader", 40.0, 40.0);
        assert_eq!(rt.state().icon_clicks, 1);
        click_node(&mut rt, "flexlib.controls.ImageMap", 30.0, 30.0);
        assert_eq!(rt.state().hotspot, Some(0));
        click_node(&mut rt, "flexlib.controls.area", 40.0, 30.0);
        assert_eq!(rt.state().area_clicks, 1);

        // 17: Charts / Skins
        rt.send(Message::Select(17));
        click_node(&mut rt, "flexlib.charts.HorizontalAxisDataSelector", 84.0, 40.0);
        assert_eq!(rt.state().chart_sel, Some(3));
        click_node(&mut rt, "flexlib.skins.EnhancedButtonSkin", 60.0, 20.0);
        assert_eq!(rt.state().color_index, 1);
    }

    fn rect_of(rt: &Runtime<SamplesState, Message>, class_name: &str) -> (rustflash_flex::core::NodeId, rustflash_flex::core::Rect) {
        let tree = &rt.program().root().tree;
        let id = tree
            .ids()
            .into_iter()
            .filter(|id| tree.node(*id).class_name == class_name)
            .max_by(|a, b| {
                let ra = tree.local_rect(*a);
                let rb = tree.local_rect(*b);
                (ra.w * ra.h).partial_cmp(&(rb.w * rb.h)).unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or_else(|| panic!("{class_name} node not found on page {}", rt.state().page));
        let r = tree.local_rect(id);
        (id, r)
    }

    #[test]
    fn window_shade_collapses_only_from_header() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(1));
        let (_id, r) = rect_of(&rt, "flexlib.containers.WindowShade");
        // 点击内容区不应切换折叠状态。
        rt.pointer_up(r.x + r.w * 0.5, r.y + r.h - 40.0);
        assert!(rt.state().shade_open, "clicking panel body should not collapse WindowShade");
        // 点击标题栏折叠。
        rt.pointer_up(r.x + r.w * 0.5, r.y + 10.0);
        assert!(!rt.state().shade_open, "clicking header should collapse WindowShade");
        let (id2, r2) = rect_of(&rt, "flexlib.containers.WindowShade");
        {
            let tree = &rt.program().root().tree;
            let n = tree.node(id2);
            assert_eq!(
                n.style_overrides.get("collapsed").and_then(|v| v.as_bool()),
                Some(true),
                "collapsed styleOverride should be set"
            );
            assert!(
                n.children.iter().all(|c| !tree.node(*c).visible),
                "collapsed WindowShade should hide all content children"
            );
        }
        // 再次点击标题栏展开。
        rt.pointer_up(r2.x + r2.w * 0.5, r2.y + 10.0);
        assert!(rt.state().shade_open, "clicking header again should expand WindowShade");
        let (id3, _r3) = rect_of(&rt, "flexlib.containers.WindowShade");
        {
            let tree = &rt.program().root().tree;
            let n = tree.node(id3);
            assert_eq!(
                n.style_overrides.get("collapsed").and_then(|v| v.as_bool()),
                Some(false),
                "expanded styleOverride should be false"
            );
            assert!(
                n.children.iter().any(|c| tree.node(*c).visible),
                "expanded WindowShade should show content children"
            );
        }
    }

    #[test]
    fn draggable_sliders_update_value_and_thumb_while_dragging() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(4));
        // 水平滑块：本地 x=130 -> (130-6)/248 ≈ 50。
        let (h_id, hr) = rect_of(&rt, "flexlib.controls.HSlider");
        assert!(rt.pointer_down(hr.x + 130.0, hr.y + 13.0));
        let v1 = rt.state().slider_value;
        assert!((v1 - 50.0).abs() <= 1.0, "H slider value after down = {v1}");
        let thumb_pos = |rt: &Runtime<SamplesState, Message>, slider_id: rustflash_flex::core::NodeId| -> f32 {
            let tree = &rt.program().root().tree;
            let t = tree
                .ids()
                .into_iter()
                .find(|id| tree.node(*id).class_name.contains("SliderThumb") && tree.node(*id).parent == Some(slider_id))
                .expect("slider thumb");
            tree.local_rect(t).x - hr.x
        };
        let tx1 = thumb_pos(&rt, h_id);
        assert!(rt.pointer_move(hr.x + 200.0, hr.y + 13.0));
        let v2 = rt.state().slider_value;
        assert!((v2 - 78.0).abs() <= 1.5, "H slider value after move = {v2}");
        // 重建后 slider 节点 id 保持一致，thumb 位置应随值右移。
        let (h_id2, _) = rect_of(&rt, "flexlib.controls.HSlider");
        let tx2 = thumb_pos(&rt, h_id2);
        assert!(tx2 > tx1 + 20.0, "thumb should move right while dragging: {tx1} -> {tx2}");
        assert!(rt.pointer_up(hr.x + 200.0, hr.y + 13.0));

        // 垂直滑块：本地 y=85 -> (85-6)/158 ≈ 50。
        let (v_id, vr) = rect_of(&rt, "flexlib.controls.VSlider");
        assert!(rt.pointer_down(vr.x + 20.0, vr.y + 85.0));
        let v3 = rt.state().slider_value;
        assert!((v3 - 50.0).abs() <= 1.0, "V slider value after down = {v3}");
        let before = {
            let tree = &rt.program().root().tree;
            let t = tree
                .ids()
                .into_iter()
                .find(|id| tree.node(*id).class_name.contains("SliderThumb") && tree.node(*id).parent == Some(v_id))
                .expect("v slider thumb");
            tree.local_rect(t).y - vr.y
        };
        assert!(rt.pointer_move(vr.x + 20.0, vr.y + 164.0));
        assert!((rt.state().slider_value - 100.0).abs() <= 1.0);
        let (v_id2, _) = rect_of(&rt, "flexlib.controls.VSlider");
        let after = {
            let tree = &rt.program().root().tree;
            let t = tree
                .ids()
                .into_iter()
                .find(|id| tree.node(*id).class_name.contains("SliderThumb") && tree.node(*id).parent == Some(v_id2))
                .expect("v slider thumb");
            tree.local_rect(t).y - vr.y
        };
        assert!(after > before + 20.0, "v thumb should move down while dragging: {before} -> {after}");
        assert!(rt.pointer_up(vr.x + 20.0, vr.y + 164.0));
    }

    #[test]
    fn text_input_focus_typing_editing_and_password_mask() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(3));
        let (_id, r) = rect_of(&rt, "mx.controls.TextInput");
        assert_eq!(rt.program().input_count(), 8);
        assert!(rt.pointer_up(r.x + 20.0, r.y + 12.0));
        assert!(rt.program().focused_input().is_some());
        assert!(rt.insert_text("Hello"));
        assert_eq!(rt.program().focused_text(), Some("Hello"));
        let (_id, _) = rect_of(&rt, "mx.controls.TextInput");
        let tree = &rt.program().root().tree;
        let shown = tree.ids().into_iter()
            .find_map(|nid| {
                let n = tree.node(nid);
                (n.class_name == "mx.controls.TextInput").then_some(n.text.clone())
            })
            .unwrap_or_default();
        assert_eq!(shown, "Hello");

        // 光标左移后插入、全选替换、退格删除。
        assert!(rt.text_key(TextKey::Left, false, false));
        assert!(rt.insert_text("X"));
        assert_eq!(rt.program().focused_text(), Some("HellXo"));
        assert!(rt.text_key(TextKey::Home, false, false));
        assert!(rt.text_key(TextKey::Right, true, false));
        assert_eq!(rt.selection_text(), Some("H".to_string()));
        assert!(rt.insert_text("J"));
        assert_eq!(rt.program().focused_text(), Some("JellXo"));
        assert!(rt.select_all());
        assert!(rt.insert_text("中文"));
        assert_eq!(rt.program().focused_text(), Some("中文"));
        assert!(rt.text_key(TextKey::Backspace, false, false));
        assert_eq!(rt.program().focused_text(), Some("中"));

        // 密码框：显示为星号，实际文本保留。
        let pid = {
            let tree = &rt.program().root().tree;
            tree.ids()
                .into_iter()
                .find(|nid| {
                    let n = tree.node(*nid);
                    n.class_name == "flexlib.controls.PromptingTextInput" && n.text == "Password"
                })
                .expect("Password prompt node")
        };
        let pr = rt.program().root().tree.local_rect(pid);
        assert!(rt.pointer_up(pr.x + 30.0, pr.y + 12.0));
        assert!(rt.insert_text("secret"));
        assert_eq!(rt.program().focused_text(), Some("secret"));
        let tree = &rt.program().root().tree;
        let pwd_node = tree.ids().into_iter()
            .find(|nid| {
                let n = tree.node(*nid);
                n.class_name == "flexlib.controls.PromptingTextInput" && n.text.chars().all(|c| c == '*') && !n.text.is_empty()
            })
            .expect("masked password node");
        assert_eq!(tree.node(pwd_node).text, "******");
        let _ = pid;

        // Tab 切换焦点到下一个输入框，点击空白处清除焦点。
        assert!(rt.text_key(TextKey::Tab, false, false));
        assert_eq!(rt.program().focused_input(), Some(2));
        rt.click(5.0, 700.0);
        assert_eq!(rt.program().focused_input(), None);
    }

    #[test]
    fn accordion_content_click_does_not_switch_panel() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(5));
        let (_, hr) = rect_of(&rt, "flexlib.containers.HAccordion");
        // 当前选中 Panel 0：内容区位于 x=22..142，点击内容不应切换。
        rt.pointer_up(hr.x + 100.0, hr.y + 100.0);
        assert_eq!(rt.state().accordion_h, 0);
        // 点击 header 1（x=142..164）切换到 Panel 1。
        rt.pointer_up(hr.x + 153.0, hr.y + 100.0);
        assert_eq!(rt.state().accordion_h, 1);
        let (_, vr) = rect_of(&rt, "flexlib.containers.VAccordion");
        // 当前选中 Panel 0：内容区 y=22..62，点击内容不应切换。
        rt.pointer_up(vr.x + 60.0, vr.y + 40.0);
        assert_eq!(rt.state().accordion_v, 0);
        rt.pointer_up(vr.x + 60.0, vr.y + 73.0);
        assert_eq!(rt.state().accordion_v, 1);
        rt.pointer_up(vr.x + 60.0, vr.y + 95.0);
        assert_eq!(rt.state().accordion_v, 2);
    }

    #[test]
    fn drag_canvas_scrolls_during_pointer_move() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(8));
        let (_, r) = rect_of(&rt, "flexlib.controls.DragScrollingCanvas");
        // 按下只记录起点，不改变偏移；向左上拖动使内容跟手平移。
        assert!(rt.pointer_down(r.x + 170.0, r.y + 75.0));
        assert_eq!(rt.state().drag_scroll_x, 0.0);
        assert_eq!(rt.state().drag_scroll_y, 0.0);
        assert!(rt.pointer_move(r.x + 34.0, r.y + 15.0));
        assert!((rt.state().drag_scroll_x - 136.0).abs() <= 1.0);
        assert!((rt.state().drag_scroll_y - 60.0).abs() <= 1.0);
        assert!(rt.pointer_up(r.x + 34.0, r.y + 15.0));
    }

    #[test]
    fn mdi_drag_resize_focus_and_controls() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(
            1400,
            1000,
            rgb(245, 247, 250),
            SamplesState::default(),
            update,
            view,
        );
        rt.program_mut().set_double_click_ms(5000);
        rt.send(Message::Select(13));
        let (_, cr) = rect_of(&rt, "flexlib.containers.MDICanvas");
        assert!((cr.w - 820.0).abs() < 0.5 && (cr.h - 360.0).abs() < 0.5, "canvas rect {cr:?}");
        assert_eq!(rt.state().mdi.window_list.len(), 2);
        assert_eq!(rt.state().mdi.active_window(), Some(1));

        // 1) 点击窗口 1 标题栏并拖动 (+50, +30)：窗口实时移动、获得焦点并置顶。
        let x1 = cr.x + 30.0 + 150.0;
        let y1 = cr.y + 30.0 + 10.0;
        assert!(rt.pointer_down(x1, y1), "pointer down on window 1 title bar");
        assert!(rt.pointer_move(x1 + 50.0, y1 + 30.0), "pointer move drag window 1");
        assert!(rt.pointer_up(x1 + 50.0, y1 + 30.0), "pointer up drag window 1");
        {
            let w1 = &rt.state().mdi.window_list[0];
            assert!((w1.x - 80.0).abs() < 1e-3 && (w1.y - 60.0).abs() < 1e-3, "w1 pos {},{}", w1.x, w1.y);
            assert!(w1.has_focus);
            assert!(!w1.dragging);
        }
        assert!(!rt.state().mdi.window_list[1].has_focus);
        assert_eq!(rt.state().mdi.z_order(), &[1, 0]);
        assert!(rt.state().mdi_log.iter().any(|l| l.contains("windowDragStart")));
        assert!(rt.state().mdi_log.iter().any(|l| l.contains("windowDragEnd")));
        {
            // 渲染树中的窗口节点与状态坐标同步（不是静态占位）。
            let tree = &rt.program().root().tree;
            let node = tree
                .ids()
                .into_iter()
                .find(|id| {
                    tree.node(*id).class_name == "flexlib.containers.MDIWindow"
                        && tree.node(*id).text.starts_with("Window 1 has")
                })
                .expect("window 1 node");
            let nr = tree.local_rect(node);
            assert!((nr.x - (cr.x + 80.0)).abs() < 0.5, "node x {} vs {}", nr.x, cr.x + 80.0);
            assert!((nr.y - (cr.y + 60.0)).abs() < 0.5, "node y {} vs {}", nr.y, cr.y + 60.0);
        }

        // 2) 拖动右下角缩放手柄 (+35, +25)。
        let rx = cr.x + 80.0 + 400.0 - 2.0;
        let ry = cr.y + 60.0 + 200.0 - 2.0;
        assert!(rt.pointer_down(rx, ry), "pointer down on bottom-right resize handle");
        assert!(rt.pointer_move(rx + 35.0, ry + 25.0), "pointer move resize");
        assert!(rt.pointer_up(rx + 35.0, ry + 25.0), "pointer up resize");
        {
            let w1 = &rt.state().mdi.window_list[0];
            assert!((w1.width - 435.0).abs() < 1e-3, "w1 width {}", w1.width);
            assert!((w1.height - 225.0).abs() < 1e-3, "w1 height {}", w1.height);
            assert!(!w1.resizing);
        }
        assert!(rt.state().mdi_log.iter().any(|l| l.contains("windowResizeStart")));
        assert!(rt.state().mdi_log.iter().any(|l| l.contains("windowResizeEnd")));

        // 3) 点击最小化按钮：窗口缩为底部托盘（200x20），点击托盘标题栏还原。
        let mx = cr.x + 80.0 + 435.0 - 45.0;
        let my = cr.y + 60.0 + 10.0;
        assert!(rt.pointer_down(mx, my), "pointer down minimize button");
        assert!(rt.pointer_up(mx, my));
        {
            let w1 = &rt.state().mdi.window_list[0];
            assert!(w1.minimized);
            assert!((w1.x - 5.0).abs() < 1e-3 && (w1.y - 335.0).abs() < 1e-3, "min rect {},{}", w1.x, w1.y);
            assert_eq!((w1.width, w1.height), (200.0, 20.0));
        }
        assert!(rt.pointer_down(cr.x + 55.0, cr.y + 345.0), "pointer down minimized title");
        assert!(rt.pointer_up(cr.x + 55.0, cr.y + 345.0));
        {
            let w1 = &rt.state().mdi.window_list[0];
            assert!(!w1.minimized);
            assert!((w1.x - 80.0).abs() < 1e-3 && (w1.y - 60.0).abs() < 1e-3);
            assert!((w1.width - 435.0).abs() < 1e-3 && (w1.height - 225.0).abs() < 1e-3);
        }

        // 4) 双击标题栏最大化；再次双击还原。
        let tx = cr.x + 230.0;
        let ty = cr.y + 70.0;
        assert!(rt.pointer_down(tx, ty));
        assert!(rt.pointer_up(tx, ty));
        assert!(!rt.state().mdi.window_list[0].maximized, "first click must not maximize");
        assert!(rt.pointer_down(tx, ty), "double-click start");
        assert!(rt.pointer_up(tx, ty));
        {
            let w1 = &rt.state().mdi.window_list[0];
            assert!(w1.maximized);
            assert_eq!((w1.x, w1.y, w1.width, w1.height), (0.0, 0.0, 820.0, 360.0));
        }
        let tx2 = cr.x + 230.0;
        let ty2 = cr.y + 10.0;
        assert!(rt.pointer_down(tx2, ty2));
        assert!(rt.pointer_up(tx2, ty2));
        assert!(rt.pointer_down(tx2, ty2), "double-click restore");
        assert!(rt.pointer_up(tx2, ty2));
        {
            let w1 = &rt.state().mdi.window_list[0];
            assert!(!w1.maximized);
            assert!((w1.x - 80.0).abs() < 1e-3 && (w1.y - 60.0).abs() < 1e-3);
            assert!((w1.width - 435.0).abs() < 1e-3 && (w1.height - 225.0).abs() < 1e-3);
        }

        // 5) 工具栏消息：新增、层叠、平铺 + 填充。
        rt.send(Message::MDIAdd);
        assert_eq!(rt.state().mdi.window_list.len(), 3);
        {
            let w3 = &rt.state().mdi.window_list[2];
            assert_eq!(w3.title, "Window 3");
            assert_eq!((w3.x, w3.y, w3.width, w3.height), (60.0, 60.0, 350.0, 200.0));
        }
        assert_eq!(rt.state().mdi.active_window(), Some(2));
        rt.send(Message::MDICascade);
        {
            let list = &rt.state().mdi.window_list;
            assert_eq!(list[0].rect(), (0.0, 0.0, 410.0, 180.0));
            assert_eq!(list[1].rect(), (20.0, 40.0, 410.0, 180.0));
            assert_eq!(list[2].rect(), (40.0, 80.0, 410.0, 180.0));
        }
        rt.send(Message::MDITile(true));
        {
            let list = &rt.state().mdi.window_list;
            assert_eq!(list[0].rect(), (0.0, 0.0, 405.0, 175.0));
            assert_eq!(list[1].rect(), (415.0, 0.0, 405.0, 175.0));
            assert_eq!(list[2].rect(), (0.0, 185.0, 820.0, 175.0));
        }

        // 6) 关闭按钮：默认直接关闭；开启确认后先提示，Yes 才关闭。
        let cx = cr.x + 820.0 - 12.0;
        let cy = cr.y + 185.0 + 10.0;
        assert!(rt.pointer_down(cx, cy), "pointer down close button");
        assert!(rt.pointer_up(cx, cy));
        assert_eq!(rt.state().mdi.window_list.len(), 2);
        assert!(rt.state().mdi.window_list.iter().all(|w| !w.title.contains("Window 3")));
        assert!(rt.state().mdi_log.iter().any(|l| l.contains("windowClose")));

        rt.send(Message::MDIToggleConfirmClose);
        let cx2 = cr.x + 415.0 + 405.0 - 12.0;
        let cy2 = cr.y + 10.0;
        assert!(rt.pointer_down(cx2, cy2), "pointer down close with confirm");
        assert!(rt.pointer_up(cx2, cy2));
        assert_eq!(rt.state().mdi.window_list.len(), 2);
        assert_eq!(rt.state().mdi_pending_close, Some(1));
        rt.send(Message::MDIConfirmCloseNo);
        assert_eq!(rt.state().mdi_pending_close, None);
        assert_eq!(rt.state().mdi.window_list.len(), 2);
        assert!(rt.pointer_down(cx2, cy2), "pointer down close with confirm again");
        assert!(rt.pointer_up(cx2, cy2));
        assert_eq!(rt.state().mdi_pending_close, Some(1));
        rt.send(Message::MDIConfirmCloseYes);
        assert_eq!(rt.state().mdi.window_list.len(), 1);
        assert!(rt.state().mdi.window_list[0].title.starts_with("Window 1 has"));
        assert_eq!(rt.state().mdi_pending_close, None);
    }

    #[test]
    fn datagrid_sorts_selects_and_formats_cells() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(20));
        // 薪资列从 x=260 开始，宽 140；表头高 22，数据行高 20。
        click_node(&mut rt, "flexlib.controls.DataGrid", 330.0, 11.0);
        assert_eq!(rt.state().datagrid_sort_col, Some(2));
        assert!(!rt.state().datagrid_sort_desc);
        click_node(&mut rt, "flexlib.controls.DataGrid", 330.0, 11.0);
        assert!(rt.state().datagrid_sort_desc);
        // 降序第一行是 Carol（源行 2），点击该行选中。
        click_node(&mut rt, "flexlib.controls.DataGrid", 60.0, 32.0);
        assert_eq!(rt.state().datagrid_selected, Some(2));
        let tree = &rt.program().root().tree;
        let cells: Vec<_> = tree
            .ids()
            .into_iter()
            .filter(|&id| tree.node(id).class_name == "flexlib.controls.DataGridCell")
            .collect();
        assert!(cells.iter().any(|&id| tree.node(id).text == "$123,456.00"));
        assert!(cells.iter().any(|&id| tree.node(id).selected));
    }

    #[test]
    fn advanced_grid_pointer_modifiers_select_rectangle() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(20));
        let grid_id = rt.program().root().tree.ids().into_iter().find(|&id| {
            rt.program().root().tree.node(id).class_name == "flexlib.controls.AdvancedDataGrid"
        }).expect("AdvancedDataGrid node");
        let rect = rt.program().root().tree.local_rect(grid_id);
        let header = rt.state().advanced_grid.borrow().header_total_height();
        assert!(rt.pointer_up_with_modifiers(rect.x + 30.0, rect.y + header + 10.0, false, false));
        assert_eq!(rt.state().advanced_grid.borrow().selected_cells, vec![AdvancedCellIndex::new(0, 0)]);

        // Shift 点击第二行第二列，应选择两行两列组成的矩形区域。
        let rect = rt.program().root().tree.local_rect(grid_id);
        assert!(rt.pointer_up_with_modifiers(rect.x + 160.0, rect.y + header + 30.0, true, false));
        assert_eq!(
            rt.state().advanced_grid.borrow().selected_cells,
            vec![
                AdvancedCellIndex::new(0, 0),
                AdvancedCellIndex::new(0, 1),
                AdvancedCellIndex::new(1, 0),
                AdvancedCellIndex::new(1, 1),
            ]
        );
    }

    #[test]
    fn complex_header_demo_renders_and_interacts() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(22));
        assert_eq!(rt.state().page, 22);
        let (grid_id, rect) = rect_of(&rt, "flexlib.controls.AdvancedDataGrid");
        let header = rt.state().complex_grid.borrow().header_total_height();
        assert_eq!(header, 44.0);

        // 自定义复杂表头不排序。
        assert!(rt.pointer_up(rect.x + 20.0, rect.y + 10.0));
        assert_eq!(rt.state().complex_grid.borrow().sort_column, None);

        // 点击数据行选择整行，并保留独立状态。
        let rect = rt.program().root().tree.local_rect(grid_id);
        assert!(rt.pointer_up(rect.x + 20.0, rect.y + header + 10.0));
        let grid = rt.state().complex_grid.borrow();
        assert_eq!(grid.selected_row, Some(0));
        assert_eq!(grid.selected_cells.len(), grid.columns.len());
        drop(grid);

        // 悬停只改变 rollOverColor，不会把悬停行误写成选中行。
        let rect = rt.program().root().tree.local_rect(grid_id);
        assert!(rt.pointer_move(rect.x + 20.0, rect.y + header + 10.0));
        assert_eq!(rt.state().complex_grid.borrow().rollover_row, Some(0));
        assert_eq!(rt.state().complex_grid.borrow().selected_row, Some(0));
        assert!(rt.pointer_leave());
        assert_eq!(rt.state().complex_grid.borrow().rollover_row, None);

        // 普通第二行列头仍可排序；排序后第一行可能来自其他源行。
        let rect = rt.program().root().tree.local_rect(grid_id);
        assert!(rt.pointer_up(rect.x + 110.0, rect.y + 30.0));
        assert_eq!(rt.state().complex_grid.borrow().sort_column, Some(1));

        rt.send(Message::ComplexGridSelectAll);
        assert!(!rt.state().complex_grid.borrow().selected_cells.is_empty());
        rt.send(Message::ComplexGridClear);
        assert!(rt.state().complex_grid.borrow().selected_cells.is_empty());
    }

    #[test]
    fn datagrid_perf_generates_and_measures_5000_by_20() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = SamplesState::default();
        run_datagrid_perf_test(&mut state);
        let perf = state.datagrid_perf.borrow();
        let rows = perf.rows.as_ref().expect("generated rows");
        assert_eq!(rows.len(), DATAGRID_PERF_ROWS);
        assert!(rows.iter().all(|row| row.len() == DATAGRID_PERF_COLS));
        assert_eq!(perf.order.len(), DATAGRID_PERF_ROWS);
        assert_eq!(perf.metrics.rows, 5000);
        assert_eq!(perf.metrics.columns, 20);
        assert_eq!(perf.metrics.cells, 100_000);
        assert_eq!(perf.metrics.rendered_cells, 300);
        assert!(perf.metrics.last_run);
        let salary = &datagrid_perf_columns()[2].data_field;
        let first = rows[perf.order[0]][salary].parse::<f64>().unwrap();
        let second = rows[perf.order[1]][salary].parse::<f64>().unwrap();
        assert!(first <= second, "salary sort should be ascending");
    }

    #[test]
    fn datagrid_perf_sorts_scrolls_selects_groups_and_filters() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(21));
        let tree = &rt.program().root().tree;
        let cell_count = tree
            .ids()
            .into_iter()
            .filter(|&id| tree.node(id).class_name == "flexlib.controls.DataGridCell")
            .count();
        assert_eq!(cell_count, 300, "only the visible 15×20 window should be mounted");
        click_node(&mut rt, "flexlib.controls.DataGrid", 150.0, 11.0);
        assert_eq!(rt.state().datagrid_perf.borrow().sort_column, Some(2));
        rt.send(Message::DataGridPerfScrollBy(15));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, 15);
        click_node(&mut rt, "flexlib.controls.DataGrid", 20.0, 32.0);
        let perf = rt.state().datagrid_perf.borrow();
        let expected = perf.order[perf.scroll_offset];
        assert_eq!(perf.selected_row, Some(expected));
        drop(perf);

        rt.send(Message::DataGridPerfGroup(1));
        {
            let perf = rt.state().datagrid_perf.borrow();
            assert_eq!(perf.group_mode, 1);
            assert_eq!(perf.scroll_offset, 0);
            let entries = datagrid_perf_display_entries(
                perf.rows.as_ref().unwrap().as_slice(),
                &perf.order,
                perf.group_mode,
                &perf.collapsed_groups,
            );
            assert!(entries.iter().any(|entry| matches!(entry, DataGridDisplayEntry::Group { .. })));
        }
        let tree = &rt.program().root().tree;
        assert!(tree.ids().into_iter().any(|id| {
            let node = tree.node(id);
            node.class_name == "flexlib.controls.DataGridColumn" && node.text.contains("0s")
        }));

        rt.send(Message::DataGridPerfFilterField(2)); // NAME
        rt.send(Message::DataGridPerfFilterText("N0001".to_string()));
        {
            let perf = rt.state().datagrid_perf.borrow();
            assert_eq!(perf.order.len(), 1);
            assert_eq!(perf.order[0], 1);
        }
        rt.send(Message::DataGridPerfClearFilter);
        assert_eq!(rt.state().datagrid_perf.borrow().order.len(), DATAGRID_PERF_ROWS);
    }

    #[test]
    fn datagrid_perf_group_headers_collapse_and_expand() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(21));
        rt.send(Message::DataGridPerfGroup(1));
        let (label, entries_before) = {
            let perf = rt.state().datagrid_perf.borrow();
            let label = perf.display_entries.iter().find_map(|entry| match entry {
                DataGridDisplayEntry::Group { label, .. } => Some(label.clone()),
                _ => None,
            }).expect("first group header");
            (label, perf.display_entries.len())
        };

        // 第一组标题位于数据区第一行；点击它应折叠，再点击应展开。
        click_node(&mut rt, "flexlib.controls.DataGrid", 20.0, 32.0);
        {
            let perf = rt.state().datagrid_perf.borrow();
            assert!(perf.collapsed_groups.contains(&label));
            assert!(perf.display_entries.len() < entries_before);
            assert!(perf.display_entries.iter().any(|entry| {
                matches!(entry, DataGridDisplayEntry::Group { label: current, .. } if current == &label)
            }));
        }
        click_node(&mut rt, "flexlib.controls.DataGrid", 20.0, 32.0);
        let perf = rt.state().datagrid_perf.borrow();
        assert!(!perf.collapsed_groups.contains(&label));
        assert_eq!(perf.display_entries.len(), entries_before);
    }

    #[test]
    fn datagrid_perf_scrollbar_track_and_drag_update_offset() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(21));

        let scrollbar_id = |rt: &Runtime<SamplesState, Message>| {
            rt.program().root().tree.ids().into_iter().find(|&id| {
                rt.program().root().tree.node(id).class_name == "flexlib.controls.DataGridScrollBar"
            }).expect("DataGridScrollBar node")
        };

        // DragCanvas 风格没有独立箭头：轨道底部点击翻一页。
        let id = scrollbar_id(&rt);
        let r = rt.program().root().tree.local_rect(id);
        assert_eq!(r.w, 10.0);
        let (_, grid) = rect_of(&rt, "flexlib.controls.DataGrid");
        assert!((r.x + r.w - (grid.x + grid.w)).abs() < 0.01, "scrollbar should overlay the grid's right edge");
        assert_eq!(r.y, grid.y);
        assert!(rt.pointer_down(r.x + r.w * 0.5, r.y + r.h - 4.0));
        assert!(rt.pointer_up(r.x + r.w * 0.5, r.y + r.h - 4.0));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, DATAGRID_PERF_VISIBLE_ROWS);

        // 在中部位置点击轨道顶部，翻回一页。
        rt.send(Message::DataGridPerfScroll(100));
        let id = scrollbar_id(&rt);
        let r = rt.program().root().tree.local_rect(id);
        assert!(rt.pointer_down(r.x + r.w * 0.5, r.y + 4.0));
        assert!(rt.pointer_up(r.x + r.w * 0.5, r.y + 4.0));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, 100 - DATAGRID_PERF_VISIBLE_ROWS);

        // 从拇指拖到轨道底部，应到达最大偏移。
        rt.send(Message::DataGridPerfScroll(0));
        let id = scrollbar_id(&rt);
        let r = rt.program().root().tree.local_rect(id);
        let start_y = r.y + 8.0;
        let end_y = r.y + r.h - 8.0;
        assert!(rt.pointer_down(r.x + r.w * 0.5, start_y));
        assert!(rt.pointer_move(r.x + r.w * 0.5, end_y));
        assert!(rt.pointer_up(r.x + r.w * 0.5, end_y));
        let perf = rt.state().datagrid_perf.borrow();
        assert_eq!(perf.scroll_offset, datagrid_perf_max_scroll(&perf));
    }

    #[test]
    fn datagrid_perf_mouse_wheel_scrolls_and_accumulates_fractional_delta() {
        let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1400, 1000, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(21));
        let (_, grid) = rect_of(&rt, "flexlib.controls.DataGrid");
        let x = grid.x + grid.w * 0.5;
        let y = grid.y + 40.0;

        // 一个标准 notch 滚动 3 行；小增量累计而不是直接取整丢失。
        assert!(rt.wheel(x, y, 1.0));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, 3);
        assert!(rt.wheel(x, y, 0.25));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, 3);
        assert!(rt.wheel(x, y, 0.25));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, 4);

        // 显式滚动按钮/拖动会清除高分辨率余数，反向滚动方向清晰。
        rt.send(Message::DataGridPerfScrollBy(0));
        assert!(rt.wheel(x, y, -1.0));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, 1);

        // 滚动条本身也注册了同一个滚轮处理器。
        let (_, scrollbar) = rect_of(&rt, "flexlib.controls.DataGridScrollBar");
        assert!(rt.wheel(scrollbar.x + scrollbar.w * 0.5, scrollbar.y + 40.0, 1.0));
        assert_eq!(rt.state().datagrid_perf.borrow().scroll_offset, 4);
        assert!(!rt.wheel(5.0, 5.0, 1.0), "unhandled area must not consume wheel");
    }

}

#[cfg(test)]
mod simsun_page_tests {
    use super::*;
    use rustflash_flex::typed_ui::Runtime;

    const SONGTI_SWF: &[u8] = include_bytes!("../../../assets/fonts/宋体.swf");

    fn dark_pixels(rt: &Runtime<SamplesState, Message>) -> usize {
        rt.rgba()
            .chunks_exact(4)
            .filter(|p| p[0] < 120 && p[1] < 120 && p[2] < 120)
            .count()
    }

    #[test]
    fn tweener_page_renders_chinese_with_simsun_registered() {
        let _serial = crate::tests::TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(rustflash_flex::typed_ui::register_font_swf("宋体", SONGTI_SWF), 1);
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(19));
        let dark = dark_pixels(&rt);
        eprintln!("page 19 dark pixels with fonts registered = {dark}");
        assert!(dark > 500, "Tweener 页中文标题/按钮应有大量深色文字像素，实际 {dark}");
        // 字体注册表为进程级静态，测试结束不清（其他测试不依赖其为空）。
    }
}

#[cfg(test)]
mod framebuffer_probe {
    use super::*;
    use rustflash_flex::typed_ui::Runtime;

    fn px(rt: &Runtime<SamplesState, Message>, x: usize, y: usize) -> [u8; 4] {
        let i = (y * rt.width() + x) * 4;
        rt.rgba()[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn probe_framebuffer_colors_page19() {
        let _serial = crate::tests::TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut rt = Runtime::new(1100, 720, rgb(245, 247, 250), SamplesState::default(), update, view);
        rt.send(Message::Select(19));
        for (x, y) in [(10, 10), (100, 100), (100, 400), (550, 360), (700, 200), (300, 300), (900, 600)] {
            eprintln!("px({x},{y}) = {:?}", px(&rt, x, y));
        }
        let mut black = 0; let mut white = 0; let mut bg = 0;
        for c in rt.rgba().chunks_exact(4) {
            if c[0] < 10 && c[1] < 10 && c[2] < 10 { black += 1; }
            if c[0] > 250 && c[1] > 250 && c[2] > 250 { white += 1; }
            if c[0] == 245 && c[1] == 247 && c[2] == 250 { bg += 1; }
        }
        eprintln!("black={black} white={white} bg={bg} total={}", rt.rgba().len() / 4);
    }
}
