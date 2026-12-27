//! flexlib.scheduling.scheduleClasses 中的接口与内部命名空间。
//!
//! Legacy 版本以 ActionScript interface 暴露调度布局/查看器契约；Rust 版用 trait
//! 保持同名接口并提供若干默认实现，方便按接口编程。

use super::layout::{
    BackgroundLayout, BackgroundLayoutItem, EntryLayout, HorizontalLinesLayout,
    LayoutBase, LayoutUpdateEvent, VerticalLinesLayout,
};
use super::viewers::{EntryRenderItem, HorizontalLinesViewer, VerticalLinesViewer};
use super::ScheduleEntry;
use crate::flexlib::scheduling::timeline_classes::{SimpleTimeDescriptor, TimelineLayout};

/// Legacy `schedule_internal` 命名空间 URI（仅用于名称/兼容性保留）。
pub mod schedule_internal {
    pub const NAMESPACE_URI: &str = "http://www.adobe.com/ac/scheduling/internal";
}

/// 对应 `IScheduleEntry`：调度条目接口（`ScheduleEntry` 的接口别名）。
pub trait IScheduleEntry: ScheduleEntry {}
impl<T: ScheduleEntry + ?Sized> IScheduleEntry for T {}

/// 对应 `ILayout`：布局公共数据接口。
pub trait ILayout {
    fn start_date(&self) -> f64 {
        0.0
    }
    fn end_date(&self) -> f64 {
        0.0
    }
    fn content_width(&self) -> f32 {
        0.0
    }
    fn content_height(&self) -> f32 {
        0.0
    }
    fn viewport_width(&self) -> f32 {
        0.0
    }
    fn viewport_height(&self) -> f32 {
        0.0
    }
    fn x_position(&self) -> f32 {
        0.0
    }
    fn y_position(&self) -> f32 {
        0.0
    }
    fn total_milliseconds(&self) -> f64 {
        (self.end_date() - self.start_date()).max(0.0)
    }
}

impl ILayout for LayoutBase {
    fn start_date(&self) -> f64 {
        self.start_date
    }
    fn end_date(&self) -> f64 {
        self.end_date
    }
    fn content_width(&self) -> f32 {
        self.content_width
    }
    fn content_height(&self) -> f32 {
        self.content_height
    }
    fn viewport_width(&self) -> f32 {
        self.viewport_width
    }
    fn viewport_height(&self) -> f32 {
        self.viewport_height
    }
    fn x_position(&self) -> f32 {
        self.x_position
    }
    fn y_position(&self) -> f32 {
        self.y_position
    }
    fn total_milliseconds(&self) -> f64 {
        LayoutBase::total_milliseconds(self)
    }
}

impl ILayout for EntryLayout {
    fn start_date(&self) -> f64 {
        self.start_date
    }
    fn end_date(&self) -> f64 {
        self.end_date
    }
    fn content_width(&self) -> f32 {
        self.content_width
    }
    fn content_height(&self) -> f32 {
        self.content_height
    }
    fn viewport_width(&self) -> f32 {
        self.viewport_width
    }
    fn viewport_height(&self) -> f32 {
        self.viewport_height
    }
    fn x_position(&self) -> f32 {
        self.x_position
    }
    fn y_position(&self) -> f32 {
        self.y_position
    }
    fn total_milliseconds(&self) -> f64 {
        EntryLayout::total_milliseconds(self)
    }
}

impl ILayout for BackgroundLayout {
    fn content_width(&self) -> f32 {
        self.content_width
    }
    fn x_position(&self) -> f32 {
        self.x_position
    }
}

impl ILayout for HorizontalLinesLayout {
    fn viewport_width(&self) -> f32 {
        self.viewport_width
    }
    fn viewport_height(&self) -> f32 {
        self.viewport_height
    }
    fn y_position(&self) -> f32 {
        self.y_position
    }
}

impl ILayout for VerticalLinesLayout {
    fn viewport_width(&self) -> f32 {
        self.viewport_width
    }
    fn viewport_height(&self) -> f32 {
        self.viewport_height
    }
    fn x_position(&self) -> f32 {
        self.x_position
    }
}

impl ILayout for TimelineLayout {
    fn start_date(&self) -> f64 {
        self.start_date
    }
    fn end_date(&self) -> f64 {
        self.end_date
    }
    fn content_width(&self) -> f32 {
        self.content_width as f32
    }
    fn viewport_width(&self) -> f32 {
        self.viewport_width as f32
    }
    fn viewport_height(&self) -> f32 {
        self.viewport_height as f32
    }
    fn x_position(&self) -> f32 {
        self.x_position as f32
    }
    fn total_milliseconds(&self) -> f64 {
        TimelineLayout::total_milliseconds(self)
    }
}

/// 对应 `ILayoutClient`：接收布局更新事件的客户端。
pub trait ILayoutClient: ILayout {
    fn update(&mut self, event: &LayoutUpdateEvent);
}

impl ILayoutClient for LayoutBase {
    fn update(&mut self, event: &LayoutUpdateEvent) {
        *self = event.layout.clone();
    }
}

impl ILayoutClient for EntryLayout {
    fn update(&mut self, event: &LayoutUpdateEvent) {
        self.start_date = event.layout.start_date;
        self.end_date = event.layout.end_date;
        self.content_width = event.layout.content_width;
        self.content_height = event.layout.content_height;
        self.viewport_width = event.layout.viewport_width;
        self.viewport_height = event.layout.viewport_height;
        self.x_position = event.layout.x_position;
        self.y_position = event.layout.y_position;
    }
}

impl ILayoutClient for BackgroundLayout {
    fn update(&mut self, event: &LayoutUpdateEvent) {
        self.content_width = event.layout.content_width;
        self.x_position = event.layout.x_position;
    }
}

impl ILayoutClient for HorizontalLinesLayout {
    fn update(&mut self, event: &LayoutUpdateEvent) {
        self.viewport_width = event.layout.viewport_width;
        self.viewport_height = event.layout.viewport_height;
        self.y_position = event.layout.y_position;
    }
}

impl ILayoutClient for VerticalLinesLayout {
    fn update(&mut self, event: &LayoutUpdateEvent) {
        self.viewport_width = event.layout.viewport_width;
        self.viewport_height = event.layout.viewport_height;
        self.x_position = event.layout.x_position;
    }
}

impl ILayoutClient for TimelineLayout {
    fn update(&mut self, event: &LayoutUpdateEvent) {
        self.start_date = event.layout.start_date;
        self.end_date = event.layout.end_date;
        self.content_width = event.layout.content_width as f64;
        self.viewport_width = event.layout.viewport_width as f64;
        self.viewport_height = event.layout.viewport_height as f64;
        self.x_position = event.layout.x_position as f64;
    }
}

/// 对应 `ILayoutProvider`：主动重新计算布局的提供者。
pub trait ILayoutProvider: ILayout {
    fn update(&mut self);
}

impl ILayoutProvider for LayoutBase {
    fn update(&mut self) {}
}

/// 对应 `IBackgroundLayout`：背景布局接口。
pub trait IBackgroundLayout: ILayoutClient {
    fn background_items(&self) -> &[BackgroundLayoutItem];
    fn set_background_items(&mut self, items: Vec<BackgroundLayoutItem>);
    fn minimum_time_range_width(&self) -> f32 {
        0.0
    }
    fn time_ranges(&self) -> &[SimpleTimeDescriptor] {
        &[]
    }
}

impl IBackgroundLayout for BackgroundLayout {
    fn background_items(&self) -> &[BackgroundLayoutItem] {
        &self.rect_items
    }
    fn set_background_items(&mut self, items: Vec<BackgroundLayoutItem>) {
        self.layout_background_items(&items);
    }
}

/// 对应 `IHorizontalLinesLayout`：水平行线布局接口。
pub trait IHorizontalLinesLayout: ILayoutClient {
    fn row_height(&self) -> f32;
}

impl IHorizontalLinesLayout for HorizontalLinesLayout {
    fn row_height(&self) -> f32 {
        self.row_height
    }
}

/// 对应 `IVerticalLinesLayout`：垂直列线布局接口。
pub trait IVerticalLinesLayout: ILayoutClient {
    fn minimum_time_range_width(&self) -> f32 {
        0.0
    }
    fn time_ranges(&self) -> &[SimpleTimeDescriptor] {
        &[]
    }
}

impl IVerticalLinesLayout for VerticalLinesLayout {}

/// 对应 `IScheduleEntryRenderer`：条目渲染器接口。
pub trait IScheduleEntryRenderer {
    fn entry_index(&self) -> usize;
    fn selected(&self) -> bool;
    fn set_selected(&mut self, selected: bool);
}

impl IScheduleEntryRenderer for EntryRenderItem {
    fn entry_index(&self) -> usize {
        self.entry_index
    }
    fn selected(&self) -> bool {
        self.selected
    }
    fn set_selected(&mut self, selected: bool) {
        self.selected = selected;
    }
}

/// 对应 `IHorizontalLinesViewer`：水平网格线查看器接口。
pub trait IHorizontalLinesViewer {
    fn dotted_grid_lines(&self) -> bool;
    fn set_dotted_grid_lines(&mut self, dotted: bool);
    fn horizontal_grid_line_thickness(&self) -> f64;
    fn horizontal_grid_line_color(&self) -> u32;
    fn horizontal_grid_line_alpha(&self) -> f64;
    fn update(&mut self, event: &LayoutUpdateEvent);
}

impl IHorizontalLinesViewer for HorizontalLinesViewer {
    fn dotted_grid_lines(&self) -> bool {
        self.dotted_grid_lines
    }
    fn set_dotted_grid_lines(&mut self, dotted: bool) {
        self.dotted_grid_lines = dotted;
    }
    fn horizontal_grid_line_thickness(&self) -> f64 {
        self.horizontal_grid_line_thickness
    }
    fn horizontal_grid_line_color(&self) -> u32 {
        self.horizontal_grid_line_color
    }
    fn horizontal_grid_line_alpha(&self) -> f64 {
        self.horizontal_grid_line_alpha
    }
    fn update(&mut self, event: &LayoutUpdateEvent) {
        self.y_position = event.layout.y_position;
    }
}

/// 对应 `IVerticalLinesViewer`：垂直网格线查看器接口。
pub trait IVerticalLinesViewer {
    fn dotted_grid_lines(&self) -> bool;
    fn set_dotted_grid_lines(&mut self, dotted: bool);
    fn vertical_grid_line_thickness(&self) -> f64;
    fn vertical_grid_line_color(&self) -> u32;
    fn vertical_grid_line_alpha(&self) -> f64;
    fn update(&mut self, event: &LayoutUpdateEvent);
}

impl IVerticalLinesViewer for VerticalLinesViewer {
    fn dotted_grid_lines(&self) -> bool {
        self.dotted_grid_lines
    }
    fn set_dotted_grid_lines(&mut self, dotted: bool) {
        self.dotted_grid_lines = dotted;
    }
    fn vertical_grid_line_thickness(&self) -> f64 {
        self.vertical_grid_line_thickness
    }
    fn vertical_grid_line_color(&self) -> u32 {
        self.vertical_grid_line_color
    }
    fn vertical_grid_line_alpha(&self) -> f64 {
        self.vertical_grid_line_alpha
    }
    fn update(&mut self, event: &LayoutUpdateEvent) {
        self.x_position = event.layout.x_position as f32;
    }
}
