//! flexlib.scheduling.scheduleClasses：调度数据结构与布局。

use crate::core::{
    BuildCtx, Color, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size,
};
use crate::flexlib::scheduling::simple_schedule_entry::SimpleScheduleEntry;
use crate::flexlib::scheduling::util::DateUtil;

/// 调度条目统一接口。
pub trait ScheduleEntry {
    fn start(&self) -> f32;
    fn end(&self) -> f32;
    fn label(&self) -> &str;
}

impl ScheduleEntry for SimpleScheduleEntry {
    fn start(&self) -> f32 {
        self.start
    }
    fn end(&self) -> f32 {
        self.end
    }
    fn label(&self) -> &str {
        &self.label
    }
}

/// 带颜色的条目：包装 SimpleScheduleEntry。
pub struct ColoredScheduleEntry {
    pub base: SimpleScheduleEntry,
    pub color: Color,
}

impl ColoredScheduleEntry {
    pub fn new(label: impl Into<String>, start: f32, end: f32, color: Color) -> Self {
        Self {
            base: SimpleScheduleEntry::new(label, start, end),
            color,
        }
    }
    pub fn duration(&self) -> f32 {
        (self.end() - self.start()).max(0.0)
    }
    /// Legacy `backgroundColor`（`int`，`0xRRGGBB`）：取 `color` 的 RGB 部分。
    pub fn background_color(&self) -> u32 {
        self.color.0 & 0x00FF_FFFF
    }
    pub fn set_background_color(&mut self, color: u32) {
        self.color = Color::from_u32(0xFF00_0000 | (color & 0x00FF_FFFF));
    }
}

impl Default for ColoredScheduleEntry {
    fn default() -> Self {
        Self::new("", 0.0, 1.0, Color::from_rgb(0x22, 0x66, 0xAA))
    }
}

impl ScheduleEntry for ColoredScheduleEntry {
    fn start(&self) -> f32 {
        self.base.start
    }
    fn end(&self) -> f32 {
        self.base.end
    }
    fn label(&self) -> &str {
        &self.base.label
    }
}

#[derive(Clone, Debug, Default)]
pub struct BackgroundItem {
    pub start: f32,
    pub end: f32,
    pub label: String,
}

impl BackgroundItem {
    pub fn new(start: f32, end: f32, label: impl Into<String>) -> Self {
        Self { start, end, label: label.into() }
    }
    pub fn duration(&self) -> f32 {
        (self.end - self.start).max(0.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowLocatorItem {
    pub row: usize,
    pub row_item: usize,
    pub label: String,
    pub layout_item: Option<layout::EntryLayoutItem>,
}

impl RowLocatorItem {
    pub fn new(row: usize, label: impl Into<String>) -> Self {
        Self { row, row_item: 0, label: label.into(), layout_item: None }
    }
    pub fn with_row_item(mut self, row_item: usize) -> Self {
        self.row_item = row_item;
        self
    }
    pub fn with_layout_item(mut self, layout_item: layout::EntryLayoutItem) -> Self {
        self.layout_item = Some(layout_item);
        self
    }
}

/// 调度表（条目列表 + 选中行循环）。
pub struct Schedule {
    pub entries: Vec<String>,
    pub start_hour: f32,
    pub end_hour: f32,
    pub selected: Option<usize>,
    pub clicks: usize,
    pub is_viewlayers_initialized: bool,
    pub navigator: Option<ScheduleNavigator>,
    /// 各视图层工厂名称（Legacy `entryLayout` 等 IFactory 的 Rust 侧记录）。
    pub entry_layout_factory: Option<String>,
    pub entry_renderer_factory: Option<String>,
    pub background_layout_factory: Option<String>,
    pub horizontal_lines_layout_factory: Option<String>,
    pub horizontal_lines_viewer_factory: Option<String>,
    pub vertical_lines_layout_factory: Option<String>,
    pub vertical_lines_viewer_factory: Option<String>,
    pub entry_layout_impl_name: Option<String>,
    pub background_layout_impl_name: Option<String>,
    pub horizontal_lines_layout_impl_name: Option<String>,
    pub vertical_lines_layout_impl_name: Option<String>,
    pub horizontal_lines_viewer_impl_name: Option<String>,
    pub vertical_lines_viewer_impl_name: Option<String>,
    pub has_content: bool,
}

impl Schedule {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            start_hour: 8.0,
            end_hour: 18.0,
            selected: None,
            clicks: 0,
            is_viewlayers_initialized: false,
            navigator: None,
            entry_layout_factory: None,
            entry_renderer_factory: None,
            background_layout_factory: None,
            horizontal_lines_layout_factory: None,
            horizontal_lines_viewer_factory: None,
            vertical_lines_layout_factory: None,
            vertical_lines_viewer_factory: None,
            entry_layout_impl_name: None,
            background_layout_impl_name: None,
            horizontal_lines_layout_impl_name: None,
            vertical_lines_layout_impl_name: None,
            horizontal_lines_viewer_impl_name: None,
            vertical_lines_viewer_impl_name: None,
            has_content: false,
        }
    }

    pub fn initialize(&mut self) {
        self.initialize_compile_time_view_layers();
        self.initialize_runtime_view_layers();
        self.initialize_entry_layout();
        self.is_viewlayers_initialized = true;
    }

    pub fn initialize_compile_time_view_layers(&mut self) {
        // 编译期（声明式）视图层：默认工厂名。
        self.entry_layout_factory
            .get_or_insert_with(|| "flexlib.scheduling.scheduleClasses.layout.AbstractEntryLayout".into());
        self.entry_renderer_factory
            .get_or_insert_with(|| "flexlib.scheduling.scheduleClasses.renderers.SolidScheduleEntryRenderer".into());
    }

    pub fn initialize_runtime_view_layers(&mut self) {
        self.background_layout_factory
            .get_or_insert_with(|| "flexlib.scheduling.scheduleClasses.layout.BackgroundLayout".into());
        self.horizontal_lines_layout_factory
            .get_or_insert_with(|| "flexlib.scheduling.scheduleClasses.layout.HorizontalLinesLayout".into());
        self.vertical_lines_layout_factory
            .get_or_insert_with(|| "flexlib.scheduling.scheduleClasses.layout.VerticalLinesLayout".into());
        self.has_content = true;
    }

    pub fn initialize_entry_layout(&mut self) {
        self.entry_layout_impl_name = self.entry_layout_factory.clone();
    }

    pub fn attach_navigator(&mut self, navigator: ScheduleNavigator) {
        self.navigator = Some(navigator);
    }
    pub fn add_entry(&mut self, label: impl Into<String>) {
        self.entries.push(label.into());
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.selected.and_then(|i| self.entries.get(i).map(|s| s.as_str()))
    }
    pub fn select_next(&mut self) {
        if self.entries.is_empty() {
            self.selected = None;
            return;
        }
        self.selected = Some(match self.selected {
            Some(i) => (i + 1) % self.entries.len(),
            None => 0,
        });
    }
    /// 点击：计数并循环选中下一项。
    pub fn click(&mut self) {
        self.clicks += 1;
        self.select_next();
    }
    pub fn hour_span(&self) -> f32 {
        (self.end_hour - self.start_hour).max(0.0)
    }
    pub fn measure_schedule(&self) -> Size {
        Size::new((self.hour_span() * 30.0).max(120.0), 24.0 + self.entries.len() as Px * 22.0)
    }
}

impl Default for Schedule {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Schedule {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.scheduleClasses.Schedule"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        let w = self.measure_schedule().w;
        for (i, e) in self.entries.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.scheduling.scheduleClasses.SimpleScheduleEntry");
            let cn = ctx.tree.node_mut(child);
            cn.text = e.clone();
            cn.pos = (0.0, 24.0 + i as Px * 22.0);
            cn.explicit = Size::new(w, 22.0);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_schedule()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (0.0, 24.0 + i as Px * 22.0);
            n.actual = Size::new(w, 22.0);
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.click();
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 时间轴导航器：当前时间滚动与点击推进。
pub struct ScheduleNavigator {
    pub current_time: f32,
    pub start_time: f32,
    pub end_time: f32,
    pub clicks: usize,
    pub step: f32,
    /// 条目列表 `(起始毫秒, 结束毫秒, 标签)`，供 gotoEntry / moveToEntry 使用。
    pub entries: Vec<(f64, f64, String)>,
    pub start_date_ms: f64,
    pub end_date_ms: f64,
    pub content_width: f64,
    pub content_width_offset: f64,
    pub content_height_offset: f64,
    pub x_position: f32,
    pub y_position: f32,
    pub x_offset: f32,
    pub y_offset: f32,
    pub zoom: f64,
    pub pixel_scroll_enabled: bool,
    /// 动画目标位置（moveTo* 记录，goto* 直接应用）。
    pub animate_to_x: Option<f32>,
    pub animate_to_y: Option<f32>,
    pub entry_layout_impl_name: Option<String>,
}

impl ScheduleNavigator {
    pub const INVALIDATE_DISPLAY_LIST: &'static str = "invalidateDisplayList";

    pub fn new() -> Self {
        Self {
            current_time: 0.0,
            start_time: 0.0,
            end_time: 24.0 * 60.0,
            clicks: 0,
            step: 15.0,
            entries: Vec::new(),
            start_date_ms: 0.0,
            end_date_ms: 24.0 * 60.0 * 60.0 * 1000.0,
            content_width: 800.0,
            content_width_offset: 0.0,
            content_height_offset: 0.0,
            x_position: 0.0,
            y_position: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
            zoom: 1.0,
            pixel_scroll_enabled: false,
            animate_to_x: None,
            animate_to_y: None,
            entry_layout_impl_name: None,
        }
    }

    pub fn total_milliseconds(&self) -> f64 {
        (self.end_date_ms - self.start_date_ms).max(0.0)
    }

    /// 定位到时间（毫秒）：xPosition = ms * contentWidth / totalMilliseconds。
    pub fn goto_time(&mut self, milliseconds: f64) {
        let total = self.total_milliseconds();
        self.x_position = if total <= 0.0 {
            0.0
        } else {
            (milliseconds * self.content_width / total) as f32
        };
        self.current_time = (milliseconds / 60_000.0) as f32;
        self.animate_to_x = None;
    }

    /// 移动到时间：记录动画目标（不直接应用）。
    pub fn move_to_time(&mut self, milliseconds: f64) {
        let total = self.total_milliseconds();
        self.animate_to_x = if total <= 0.0 {
            Some(0.0)
        } else {
            Some((milliseconds * self.content_width / total) as f32 - self.x_offset)
        };
    }

    pub fn goto_entry(&mut self, index: usize) {
        if let Some((start_ms, _, _)) = self.entries.get(index) {
            let offset = start_ms - self.start_date_ms;
            self.goto_time(offset);
            self.y_position = index as f32 * 22.0;
            self.animate_to_y = None;
        }
    }

    pub fn move_to_entry(&mut self, index: usize) {
        if let Some((start_ms, _, _)) = self.entries.get(index) {
            self.move_to_time(start_ms - self.start_date_ms);
            self.animate_to_y = Some(index as f32 * 22.0 - self.y_offset);
        }
    }

    pub fn x_position_with_offset(&self) -> f32 {
        self.x_position + self.x_offset
    }
    pub fn y_position_with_offset(&self) -> f32 {
        self.y_position + self.y_offset
    }
    pub fn set_x_position_with_offset(&mut self, value: f32) {
        self.x_position = value - self.x_offset;
    }
    pub fn set_y_position_with_offset(&mut self, value: f32) {
        self.y_position = value - self.y_offset;
    }

    /// 滚动事件：按像素增量更新位置。
    pub fn on_scroll(&mut self, delta_x: f32, delta_y: f32) {
        self.x_position += delta_x;
        self.y_position += delta_y;
    }
    pub fn scroll_handler(&mut self, delta_x: f32, delta_y: f32) {
        self.on_scroll(delta_x, delta_y);
    }
    /// 鼠标滚轮：按 step 推进当前时间（分钟）。
    pub fn mouse_wheel_handler(&mut self, delta: f32) {
        self.scroll_by(delta * self.step);
    }
    pub fn update_item_scroll(&mut self) {
        // 条目滚动跟随：把 yPosition 对齐到当前时间对应的条目行。
        self.y_position = (self.current_time / self.step.max(1.0)).floor() * 22.0;
    }
    pub fn with_range(mut self, start: f32, end: f32) -> Self {
        self.start_time = start;
        self.end_time = end.max(start);
        self.current_time = start;
        self
    }
    /// 按分钟增量滚动，夹紧到 [start_time, end_time]，返回是否发生变化。
    pub fn scroll_by(&mut self, delta: f32) -> bool {
        let next = (self.current_time + delta).clamp(self.start_time, self.end_time);
        let moved = (next - self.current_time).abs() > f32::EPSILON;
        self.current_time = next;
        moved
    }
    /// 点击：计数并把当前时间推进一个 step（越界回绕到 start）。
    pub fn click(&mut self) {
        self.clicks += 1;
        let next = self.current_time + self.step;
        if next > self.end_time {
            self.current_time = self.start_time;
        } else {
            self.current_time = next;
        }
    }
    pub fn current_label(&self) -> String {
        DateUtil::minutes_to_hour_label(self.current_time)
    }
}

impl Default for ScheduleNavigator {
    fn default() -> Self {
        Self::new()
    }
}

/// flexlib.scheduling.scheduleClasses.layout：简单行布局与背景布局。
pub mod layout {
    use super::Px;

    pub struct SimpleLayout {
        pub rows: Vec<Vec<String>>,
        pub row_height: Px,
    }

    impl SimpleLayout {
        pub fn new(row_height: Px) -> Self {
            Self { rows: Vec::new(), row_height }
        }
        /// 按每行容量（取 rows 中最长行的列数，缺省 1）排布 items，
        /// 返回每项的 (行号, y 坐标)。
        pub fn layout_items(&self, items: &[String]) -> Vec<(usize, Px)> {
            let cols = self
                .rows
                .iter()
                .map(|r| r.len())
                .max()
                .unwrap_or(1)
                .max(1);
            items
                .iter()
                .enumerate()
                .map(|(i, _)| {
                    let row = i / cols;
                    (row, row as Px * self.row_height)
                })
                .collect()
        }
    }

    impl Default for SimpleLayout {
        fn default() -> Self {
            Self { rows: Vec::new(), row_height: 22.0 }
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct BackgroundLayout {
        pub items: Vec<String>,
        pub row_height: Px,
        /// 旧版 `BackgroundLayout.items` 语义的矩形项（含颜色与 tooltip）。
        pub rect_items: Vec<BackgroundLayoutItem>,
        pub x_position: Px,
        pub content_width: Px,
    }

    impl BackgroundLayout {
        pub fn new(row_height: Px) -> Self {
            Self {
                items: Vec::new(),
                row_height,
                rect_items: Vec::new(),
                x_position: 0.0,
                content_width: 0.0,
            }
        }
        pub fn item_y(&self, index: usize) -> Px {
            index as Px * self.row_height
        }
        pub fn height(&self) -> Px {
            self.items.len() as Px * self.row_height
        }
        /// 按背景条目生成矩形布局（对应旧版 `BackgroundLayout` 的 update）。
        pub fn layout_background_items(&mut self, items: &[BackgroundLayoutItem]) -> &[BackgroundLayoutItem] {
            self.rect_items = items.to_vec();
            self.content_width = self
                .rect_items
                .iter()
                .map(|it| it.x + it.width)
                .fold(0.0, f32::max);
            &self.rect_items
        }
    }

    impl Default for BackgroundLayout {
        fn default() -> Self {
            Self::new(22.0)
        }
    }

    /// 集合变化事件（对应 `mx.events.CollectionEvent` 的简化形态）。
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CollectionEvent {
        pub kind: String,
        pub items: Vec<String>,
        pub old_index: Option<usize>,
        pub new_index: Option<usize>,
    }

    impl CollectionEvent {
        pub const COLLECTION_CHANGE: &'static str = "collectionChange";
        pub fn new(kind: impl Into<String>, items: Vec<String>) -> Self {
            Self { kind: kind.into(), items, old_index: None, new_index: None }
        }
        pub fn add(items: Vec<String>, new_index: usize) -> Self {
            Self { kind: Self::COLLECTION_CHANGE.into(), items, old_index: None, new_index: Some(new_index) }
        }
        pub fn remove(items: Vec<String>, old_index: usize) -> Self {
            Self { kind: Self::COLLECTION_CHANGE.into(), items, old_index: Some(old_index), new_index: None }
        }
        pub fn add_index(mut self, index: usize) -> Self {
            self.new_index = Some(index);
            self
        }
        pub fn move_event(items: Vec<String>, old_index: usize, new_index: usize) -> Self {
            Self { kind: Self::COLLECTION_CHANGE.into(), items, old_index: Some(old_index), new_index: Some(new_index) }
        }
    }

    /// 条目布局接口（对应 `IEntryLayout`，继承 `ILayoutProvider`）。
    pub trait IEntryLayout {
        fn data_provider(&self) -> &[String];
        fn set_data_provider(&mut self, items: Vec<String>);
        fn row_height(&self) -> f32;
        fn set_row_height(&mut self, row_height: f32);
        fn find_layout_item(&self, entry_index: usize) -> Option<EntryLayoutItem>;
        fn create_layout(&mut self);
        fn add_item(&mut self, event: &CollectionEvent);
        fn remove_item(&mut self, event: &CollectionEvent);
        fn replace_item(&mut self, event: &CollectionEvent);
        fn update_item(&mut self, event: &CollectionEvent);
        fn reset_item(&mut self, event: &CollectionEvent);
        fn refresh_item(&mut self, event: &CollectionEvent);
        fn move_item(&mut self, event: &CollectionEvent);
    }

    /// 条目布局结果项。
    #[derive(Clone, Debug, PartialEq)]
    pub struct EntryLayoutItem {
        pub entry_index: usize,
        pub row: usize,
        pub x: f32,
        pub y: f32,
        pub width: f32,
        pub height: f32,
        /// 缩放因子（Legacy `zoom`）。
        pub zoom: f32,
    }

    impl Default for EntryLayoutItem {
        fn default() -> Self {
            Self::new(0, 0, 0.0, 0.0, 0.0, 0.0)
        }
    }

    impl EntryLayoutItem {
        pub fn new(
            entry_index: usize,
            row: usize,
            x: f32,
            y: f32,
            width: f32,
            height: f32,
        ) -> Self {
            Self { entry_index, row, x, y, width, height, zoom: 1.0 }
        }

        pub fn to_string(&self) -> String {
            format!(
                "[object EntryLayoutItem entry_index:{} row:{} x:{} y:{} width:{} height:{} zoom:{}]",
                self.entry_index, self.row, self.x, self.y, self.width, self.height, self.zoom
            )
        }
    }

    /// 背景布局结果项。
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackgroundLayoutItem {
        pub row: usize,
        pub x: f32,
        pub y: f32,
        pub width: f32,
        pub height: f32,
        pub background_color: u32,
        pub tooltip: String,
    }

    impl BackgroundLayoutItem {
        pub fn new(row: usize, y: f32, height: f32) -> Self {
            Self {
                row,
                x: 0.0,
                y,
                width: 0.0,
                height,
                background_color: 0,
                tooltip: String::new(),
            }
        }
        /// 旧版语义：带位置、尺寸、背景色与提示文本。
        pub fn rect(
            x: f32,
            y: f32,
            width: f32,
            height: f32,
            background_color: u32,
            tooltip: impl Into<String>,
        ) -> Self {
            Self {
                row: 0,
                x,
                y,
                width,
                height,
                background_color,
                tooltip: tooltip.into(),
            }
        }
    }

    /// 横向网格线项。
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HorizontalLinesLayoutItem {
        pub width: f32,
        pub height: f32,
        pub x: f32,
        pub y: f32,
    }

    /// 纵向网格线项。
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct VerticalLinesLayoutItem {
        pub width: f32,
        pub height: f32,
        pub x: f32,
        pub y: f32,
    }

    /// 布局基础数据（对应 `Layout` 基类）。
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct LayoutBase {
        pub start_date: f64,
        pub end_date: f64,
        pub content_width: f32,
        pub content_height: f32,
        pub viewport_width: f32,
        pub viewport_height: f32,
        pub x_position: f32,
        pub y_position: f32,
    }

    impl LayoutBase {
        pub fn total_milliseconds(&self) -> f64 {
            (self.end_date - self.start_date).max(0.0)
        }
        pub fn scroll_to(&mut self, x: f32, y: f32) {
            if x.is_finite() {
                self.x_position = x;
            }
            if y.is_finite() {
                self.y_position = y;
            }
        }
    }

    /// 布局更新事件（对应 `LayoutUpdateEvent`）。
    #[derive(Clone, Debug, PartialEq)]
    pub struct LayoutUpdateEvent {
        pub layout: LayoutBase,
    }

    impl LayoutUpdateEvent {
        pub const UPDATE: &'static str = "update";
        pub fn new(layout: LayoutBase) -> Self {
            Self { layout }
        }
    }

    /// 布局滚动事件（对应 `LayoutScrollEvent`）。
    #[derive(Clone, Debug, PartialEq)]
    pub struct LayoutScrollEvent {
        pub kind: String,
    }

    impl LayoutScrollEvent {
        pub const ITEM_SCROLL: &'static str = "itemScroll";
        pub const PIXEL_SCROLL: &'static str = "pixelScroll";
        pub fn new(kind: impl Into<String>) -> Self {
            Self { kind: kind.into() }
        }
    }

    /// 调度条目布局（对应 `IEntryLayout` 的数据侧）：按条目起止时间与行宽生成矩形。
    #[derive(Clone, Debug, PartialEq)]
    pub struct EntryLayout {
        pub items: Vec<EntryLayoutItem>,
        pub row_height: f32,
        pub start_date: f64,
        pub end_date: f64,
        pub content_width: f32,
        pub content_height: f32,
        pub viewport_width: f32,
        pub viewport_height: f32,
        pub x_position: f32,
        pub y_position: f32,
    }

    impl Default for EntryLayout {
        fn default() -> Self {
            Self {
                items: Vec::new(),
                row_height: 22.0,
                start_date: 0.0,
                end_date: 24.0 * 60.0 * 1000.0,
                content_width: 0.0,
                content_height: 0.0,
                viewport_width: 0.0,
                viewport_height: 0.0,
                x_position: 0.0,
                y_position: 0.0,
            }
        }
    }

    impl EntryLayout {
        pub fn new(row_height: f32) -> Self {
            Self { row_height, ..Self::default() }
        }

        pub fn total_milliseconds(&self) -> f64 {
            (self.end_date - self.start_date).max(0.0)
        }

        /// 根据条目 (行, 起始, 结束, 标签) 计算布局；宽度按时间比例映射到 `content_width`。
        pub fn layout_entries(&mut self, entries: &[(usize, f64, f64, String)]) -> &[EntryLayoutItem] {
            self.items.clear();
            let span = self.total_milliseconds();
            let mut max_row = 0usize;
            for (idx, (row, start, end, label)) in entries.iter().enumerate() {
                let s = start.clamp(self.start_date.min(self.end_date), self.end_date.max(self.start_date));
                let e = end.max(*start);
                let x = if span > 0.0 {
                    ((s - self.start_date) / span * self.content_width as f64) as f32
                } else {
                    0.0
                };
                let width = if span > 0.0 {
                    (((e - s).min(span.max(1.0))) / span * self.content_width as f64) as f32
                } else {
                    0.0
                };
                let w = width.max(label.len() as f32 * 6.0 + 8.0);
                self.items.push(EntryLayoutItem {
                    entry_index: idx,
                    row: *row,
                    x,
                    y: *row as f32 * self.row_height,
                    width: w,
                    height: self.row_height,
                    zoom: 1.0,
                });
                max_row = max_row.max(*row);
            }
            self.content_height = (max_row + 1) as f32 * self.row_height;
            &self.items
        }
    }

    /// 抽象条目布局：顺序布局，一项一行。
    #[derive(Clone, Debug)]
    pub struct AbstractEntryLayout {
        pub items: Vec<EntryLayoutItem>,
        pub row_height: f32,
        pub item_width: f32,
        pub data_provider: Vec<String>,
        pub row_locators: std::collections::HashMap<usize, super::RowLocatorItem>,
    }

    impl PartialEq for AbstractEntryLayout {
        fn eq(&self, other: &Self) -> bool {
            self.items == other.items
                && self.row_height == other.row_height
                && self.item_width == other.item_width
                && self.data_provider == other.data_provider
                && self.row_locators == other.row_locators
        }
    }

    impl Default for AbstractEntryLayout {
        fn default() -> Self {
            Self { items: Vec::new(), row_height: 22.0, item_width: 80.0, data_provider: Vec::new(), row_locators: std::collections::HashMap::new() }
        }
    }

    impl AbstractEntryLayout {
        pub fn new(row_height: f32) -> Self {
            Self { items: Vec::new(), row_height, item_width: 80.0, data_provider: Vec::new(), row_locators: std::collections::HashMap::new() }
        }
        pub fn set_row_locator_item(&mut self, entry_index: usize, item: super::RowLocatorItem) {
            self.row_locators.insert(entry_index, item);
        }
        pub fn get_row_locator_item(&self, entry_index: usize) -> Option<super::RowLocatorItem> {
            self.row_locators.get(&entry_index).cloned()
        }
        pub fn delete_row_locator_item(&mut self, entry_index: usize) -> Option<super::RowLocatorItem> {
            self.row_locators.remove(&entry_index)
        }
        /// 简单顺序布局：每个条目占一行，y = i * row_height。
        pub fn layout_entries(&mut self, entries: &[String]) -> Vec<EntryLayoutItem> {
            self.items.clear();
            for (i, _e) in entries.iter().enumerate() {
                self.items.push(EntryLayoutItem {
                    entry_index: i,
                    row: i,
                    x: 0.0,
                    y: i as f32 * self.row_height,
                    width: self.item_width,
                    height: self.row_height,
                    zoom: 1.0,
                });
            }
            self.items.clone()
        }

        fn relayout(&mut self) {
            let dp = self.data_provider.clone();
            self.layout_entries(&dp);
        }
    }

    impl IEntryLayout for AbstractEntryLayout {
        fn data_provider(&self) -> &[String] {
            &self.data_provider
        }
        fn set_data_provider(&mut self, items: Vec<String>) {
            self.data_provider = items;
            self.relayout();
        }
        fn row_height(&self) -> f32 {
            self.row_height
        }
        fn set_row_height(&mut self, row_height: f32) {
            self.row_height = row_height;
            self.relayout();
        }
        fn find_layout_item(&self, entry_index: usize) -> Option<EntryLayoutItem> {
            self.items.iter().find(|it| it.entry_index == entry_index).cloned()
        }
        fn create_layout(&mut self) {
            self.relayout();
        }
        fn add_item(&mut self, event: &CollectionEvent) {
            let at = event.new_index.unwrap_or(self.data_provider.len());
            for (k, item) in event.items.iter().enumerate() {
                let pos = (at + k).min(self.data_provider.len());
                self.data_provider.insert(pos, item.clone());
            }
            self.relayout();
        }
        fn remove_item(&mut self, event: &CollectionEvent) {
            if let Some(old) = event.old_index {
                let count = event.items.len().max(1);
                for _ in 0..count {
                    if old < self.data_provider.len() {
                        self.data_provider.remove(old);
                    }
                }
            }
            self.relayout();
        }
        fn replace_item(&mut self, event: &CollectionEvent) {
            if let Some(idx) = event.new_index.or(event.old_index) {
                for (k, item) in event.items.iter().enumerate() {
                    let pos = idx + k;
                    if pos < self.data_provider.len() {
                        self.data_provider[pos] = item.clone();
                    }
                }
            }
            self.relayout();
        }
        fn update_item(&mut self, event: &CollectionEvent) {
            self.replace_item(event);
        }
        fn reset_item(&mut self, _event: &CollectionEvent) {
            self.relayout();
        }
        fn refresh_item(&mut self, event: &CollectionEvent) {
            self.update_item(event);
        }
        fn move_item(&mut self, event: &CollectionEvent) {
            if let (Some(from), Some(to)) = (event.old_index, event.new_index) {
                if from < self.data_provider.len() && to < self.data_provider.len() {
                    let item = self.data_provider.remove(from);
                    self.data_provider.insert(to, item);
                }
            }
            self.relayout();
        }
    }

    /// BestFitLayout：包装 AbstractEntryLayout 复用其顺序布局。
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BestFitLayout {
        pub wrapper: AbstractEntryLayout,
    }

    impl BestFitLayout {
        pub fn new(row_height: f32) -> Self {
            Self { wrapper: AbstractEntryLayout::new(row_height) }
        }
        pub fn layout_entries(&mut self, entries: &[String]) -> Vec<EntryLayoutItem> {
            self.wrapper.layout_entries(entries)
        }
    }

    impl IEntryLayout for BestFitLayout {
        fn data_provider(&self) -> &[String] {
            self.wrapper.data_provider()
        }
        fn set_data_provider(&mut self, items: Vec<String>) {
            self.wrapper.set_data_provider(items);
        }
        fn row_height(&self) -> f32 {
            self.wrapper.row_height()
        }
        fn set_row_height(&mut self, row_height: f32) {
            self.wrapper.set_row_height(row_height);
        }
        fn find_layout_item(&self, entry_index: usize) -> Option<EntryLayoutItem> {
            self.wrapper.find_layout_item(entry_index)
        }
        fn create_layout(&mut self) {
            self.wrapper.create_layout();
        }
        fn add_item(&mut self, event: &CollectionEvent) {
            self.wrapper.add_item(event);
        }
        fn remove_item(&mut self, event: &CollectionEvent) {
            self.wrapper.remove_item(event);
        }
        fn replace_item(&mut self, event: &CollectionEvent) {
            self.wrapper.replace_item(event);
        }
        fn update_item(&mut self, event: &CollectionEvent) {
            self.wrapper.update_item(event);
        }
        fn reset_item(&mut self, event: &CollectionEvent) {
            self.wrapper.reset_item(event);
        }
        fn refresh_item(&mut self, event: &CollectionEvent) {
            self.wrapper.refresh_item(event);
        }
        fn move_item(&mut self, event: &CollectionEvent) {
            self.wrapper.move_item(event);
        }
    }

    /// 布局聚合（对应 `Layout`）：持有条目布局与视口/日期范围。
    #[derive(Default)]
    pub struct Layout {
        pub entry_layout: Option<Box<dyn IEntryLayout + Send + Sync>>,
        pub start_date: f64,
        pub end_date: f64,
        pub content_width: f32,
        pub content_height: f32,
        pub viewport_width: f32,
        pub viewport_height: f32,
        pub x_position: f32,
        pub y_position: f32,
        pub items: Vec<EntryLayoutItem>,
    }

    impl Layout {
        pub fn new() -> Self {
            Self::default()
        }
        pub fn total_milliseconds(&self) -> f64 {
            (self.end_date - self.start_date).max(0.0)
        }
        pub fn scroll_to(&mut self, x: f32, y: f32) {
            self.x_position = x;
            self.y_position = y;
        }
        pub fn set_entry_layout(&mut self, layout: Box<dyn IEntryLayout + Send + Sync>) {
            self.entry_layout = Some(layout);
        }
        /// 委托条目布局重新计算（若已设置）。
        pub fn update(&mut self) {
            if let Some(layout) = self.entry_layout.as_mut() {
                layout.create_layout();
            }
        }
    }

    /// HorizontalLinesLayout：生成水平行线 y 坐标列表与可见项。
    #[derive(Clone, Debug)]
    pub struct HorizontalLinesLayout {
        pub row_height: f32,
        pub line_count: usize,
        pub items: Vec<HorizontalLinesLayoutItem>,
        pub viewport_width: f32,
        pub viewport_height: f32,
        pub y_position: f32,
    }

    impl Default for HorizontalLinesLayout {
        fn default() -> Self {
            Self {
                row_height: 22.0,
                line_count: 0,
                items: Vec::new(),
                viewport_width: 0.0,
                viewport_height: 0.0,
                y_position: 0.0,
            }
        }
    }

    impl HorizontalLinesLayout {
        pub fn new(row_height: f32, line_count: usize) -> Self {
            Self { row_height, line_count, ..Self::default() }
        }
        /// 行 y 列表：0, row_height, 2*row_height, ...
        pub fn line_positions(&self) -> Vec<f32> {
            (0..self.line_count).map(|i| i as f32 * self.row_height).collect()
        }
        /// 布局项：按视口范围计算可见行线（对应旧版 `HorizontalLinesLayout.update`）。
        pub fn update(&mut self, viewport_width: f32, viewport_height: f32, y_position: f32) -> &[HorizontalLinesLayoutItem] {
            self.viewport_width = viewport_width;
            self.viewport_height = viewport_height;
            self.y_position = y_position;
            let rh = self.row_height.max(1.0);
            let first = (y_position / rh).floor() as i32;
            let last = ((y_position + viewport_height) / rh).ceil() as i32;
            self.items = (first..=last)
                .map(|i| HorizontalLinesLayoutItem {
                    x: 0.0,
                    y: i as f32 * rh,
                    width: viewport_width,
                    height: 0.0,
                })
                .collect();
            &self.items
        }
        pub fn line_items(&self) -> Vec<HorizontalLinesLayoutItem> {
            if !self.items.is_empty() {
                return self.items.clone();
            }
            self.line_positions()
                .into_iter()
                .map(|y| HorizontalLinesLayoutItem {
                    x: 0.0,
                    y,
                    width: if self.viewport_width > 0.0 { self.viewport_width } else { 200.0 },
                    height: 0.0,
                })
                .collect()
        }
    }

    /// VerticalLinesLayout：生成垂直列线 x 坐标列表与可见项。
    #[derive(Clone, Debug)]
    pub struct VerticalLinesLayout {
        pub col_count: usize,
        pub width: f32,
        pub items: Vec<VerticalLinesLayoutItem>,
        pub viewport_width: f32,
        pub viewport_height: f32,
        pub x_position: f32,
    }

    impl Default for VerticalLinesLayout {
        fn default() -> Self {
            Self {
                col_count: 0,
                width: 30.0,
                items: Vec::new(),
                viewport_width: 0.0,
                viewport_height: 0.0,
                x_position: 0.0,
            }
        }
    }

    impl VerticalLinesLayout {
        pub fn new(col_count: usize, width: f32) -> Self {
            Self { col_count, width, ..Self::default() }
        }
        /// 列 x 列表：0, width, 2*width, ...
        pub fn line_positions(&self) -> Vec<f32> {
            (0..self.col_count).map(|i| i as f32 * self.width).collect()
        }
        /// 按当前可见列计算网格线项。
        pub fn update(&mut self, viewport_width: f32, viewport_height: f32, x_position: f32) -> &[VerticalLinesLayoutItem] {
            self.viewport_width = viewport_width;
            self.viewport_height = viewport_height;
            self.x_position = x_position;
            let cw = self.width.max(1.0);
            let first = (x_position / cw).floor() as i32;
            let last = ((x_position + viewport_width) / cw).ceil() as i32;
            self.items = (first..last)
                .map(|i| VerticalLinesLayoutItem {
                    x: i as f32 * cw,
                    y: 0.0,
                    width: cw,
                    height: viewport_height,
                })
                .collect();
            &self.items
        }
        /// 按时间跨度与刻度描述计算列线（对应旧版基于 timeDescriptor 的布局）。
        pub fn update_for_time(
            &mut self,
            start_date: f64,
            end_date: f64,
            content_width: f32,
            viewport_width: f32,
            viewport_height: f32,
            x_position: f32,
            step_ms: f64,
            minimum_time_range_width: f32,
        ) -> &[VerticalLinesLayoutItem] {
            let total_ms = (end_date - start_date).max(1.0);
            let step = step_ms.max(1.0);
            let count = (total_ms / step).max(1.0);
            let mut column_width = content_width as f64 / count;
            if (column_width as f32) < minimum_time_range_width {
                column_width = minimum_time_range_width as f64;
            }
            self.width = column_width as f32;
            self.viewport_width = viewport_width;
            self.viewport_height = viewport_height;
            self.x_position = x_position;
            let first = (x_position as f64 / column_width).floor() as i32;
            let last = ((x_position + viewport_width) as f64 / column_width).ceil() as i32;
            self.items = (first..last)
                .map(|i| VerticalLinesLayoutItem {
                    x: i as f32 * column_width as f32,
                    y: 0.0,
                    width: column_width as f32,
                    height: viewport_height,
                })
                .collect();
            &self.items
        }
    }
}

pub use layout::{
    AbstractEntryLayout, BackgroundLayout, BackgroundLayoutItem, BestFitLayout, CollectionEvent,
    EntryLayout, EntryLayoutItem, HorizontalLinesLayout, HorizontalLinesLayoutItem, IEntryLayout,
    Layout, LayoutBase, LayoutScrollEvent, LayoutUpdateEvent, SimpleLayout, VerticalLinesLayout,
    VerticalLinesLayoutItem,
};

pub mod converters;
pub mod interfaces;
pub mod line_renderers;
#[allow(non_snake_case)]
pub mod renderers;
pub mod viewers;

pub use converters::{DatePositionConverter, GraphicUtils, Selection};
pub use interfaces::{
    schedule_internal, IBackgroundLayout, IHorizontalLinesLayout, IHorizontalLinesViewer,
    ILayout, ILayoutClient, ILayoutProvider, IScheduleEntry, IScheduleEntryRenderer,
    IVerticalLinesLayout, IVerticalLinesViewer,
};
pub use line_renderers::{
    DottedHorizontalLineRenderer, DottedVerticalLineRenderer, ILineRenderer, Line, LineOp,
    LineRenderer,
};
pub use renderers::{
    AbstractGradientScheduleEntryRenderer, AbstractSolidScheduleEntryRenderer,
    BackgroundLayoutItemRenderer, ColoredGradientScheduleEntryRenderer,
    ColoredSolidScheduleEntryRenderer, GradientScheduleEntryRenderer,
    ScheduleEntrySnapshot, SolidScheduleEntryRenderer, adjust_brightness2,
    DEFAULT_FORMAT_STRING,
};
pub use viewers::{
    BackgroundRect, BackgroundViewer, EntryRenderItem, EntryViewer, HorizontalLinesViewer,
    VerticalLinesViewer,
};

/// 与 Legacy 包路径一致的模块别名。
#[allow(non_snake_case)]
pub mod lineRenderer {
    pub use super::line_renderers::*;
}
#[allow(non_snake_case)]
pub mod utils {
    pub use super::converters::*;
}
