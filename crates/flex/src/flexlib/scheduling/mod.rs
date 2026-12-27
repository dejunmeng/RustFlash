//! flexlib.scheduling：调度族组件与数据结构。

pub mod samples;
pub mod schedule_viewer;
#[allow(non_snake_case)]
pub mod scheduleClasses;
pub mod simple_schedule_entry;
pub mod timeline;
pub mod timeline_classes;
pub mod util;

pub use scheduleClasses::{
    BackgroundItem, BackgroundRect, BackgroundViewer, ColoredScheduleEntry,
    DatePositionConverter, DottedHorizontalLineRenderer, DottedVerticalLineRenderer,
    EntryRenderItem, EntryViewer, GraphicUtils, HorizontalLinesViewer, IBackgroundLayout,
    IHorizontalLinesLayout, IHorizontalLinesViewer, ILayout, ILayoutClient, ILayoutProvider,
    ILineRenderer, IScheduleEntry, IScheduleEntryRenderer, IVerticalLinesLayout,
    IVerticalLinesViewer, Line, LineOp, LineRenderer, RowLocatorItem, Schedule, ScheduleEntry,
    ScheduleNavigator, Selection, VerticalLinesViewer,
};
pub use samples::{
    AlternatingHorizontalLinesViewer, ScheduleData, SolidVerticalLinesViewer,
};
pub use schedule_viewer::ScheduleViewer;
pub use simple_schedule_entry::SimpleScheduleEntry;
pub use timeline::Timeline;
pub use timeline_classes::{
    ITimeDescriptor, ITimelineEntryRenderer, SimpleTimeDescriptor, SimpleTimelineEntryRenderer,
    TimeRangeDescriptorUtil, TimelineLayout, TimelineLayoutItem, TimelineViewer,
};
pub use scheduleClasses::layout::{
    AbstractEntryLayout, BackgroundLayout, BackgroundLayoutItem, BestFitLayout, CollectionEvent,
    EntryLayout, EntryLayoutItem, HorizontalLinesLayout, HorizontalLinesLayoutItem, IEntryLayout,
    Layout, LayoutBase, LayoutScrollEvent, LayoutUpdateEvent, SimpleLayout, VerticalLinesLayout,
    VerticalLinesLayoutItem,
};
pub use scheduleClasses::renderers::{
    AbstractGradientScheduleEntryRenderer, AbstractSolidScheduleEntryRenderer,
    BackgroundLayoutItemRenderer, ColoredGradientScheduleEntryRenderer,
    ColoredSolidScheduleEntryRenderer, GradientScheduleEntryRenderer,
    ScheduleEntrySnapshot, SolidScheduleEntryRenderer, adjust_brightness2,
    DEFAULT_FORMAT_STRING,
};
pub use util::DateUtil;

/// 与 Legacy 包路径一致的模块别名。
#[allow(non_snake_case)]
pub mod timelineClasses {
    pub use super::timeline_classes::*;
}
