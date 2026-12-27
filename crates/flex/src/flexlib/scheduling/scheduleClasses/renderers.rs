//! flexlib.scheduling.scheduleClasses.renderers：调度条目渲染器族。
//!
//! 对照 Legacy 的 `.mxml` 渲染器（`AbstractSolid/AbstractGradient…` 等）：
//! - `set_data` 接收条目后，`set_text_content` 填充 `contentLabel`（`"L:NNAA"` 时间段）
//!   与 `contentText`（条目标签），`toolTip` 为 `"时间段\n标签"`；空标签回落到
//!   `default_label`（默认 `""`）；
//! - 选中样式与 Legacy 一致：Solid 切换 `dropShadow/borderColor/borderThickness/alpha`，
//!   Gradient 把原始 `fillColors` 分别以 `adjustBrightness2(+25)`（选中）/ `(+0)` 重新着色，
//!   并用 `changeSelection` 标志避免把内部着色误记为外部样式修改（`styleChanged` 语义）；
//! - Rust 数据侧的条目起止是数值时间（`SimpleScheduleEntry.start/end`），渲染器按
//!   “当日毫秒偏移”解释以格式化 `"L:NNAA"`（与 `DateUtil` 约定一致）。
//!
//! 渲染器为数据层结构（与 `viewers::EntryRenderItem`、`SimpleTimelineEntryRenderer` 同风格），
//! 不直接挂 UI 树；宿主按 `content_label_text` / `content_text_text` / 样式字段绘制。

use super::BackgroundLayoutItem;
use super::ColoredScheduleEntry;
use crate::core::Size;
use crate::flexlib::scheduling::simple_schedule_entry::SimpleScheduleEntry;
use crate::flexlib::scheduling::util::DateUtil;

/// Legacy 渲染器默认 `formatString`。
pub const DEFAULT_FORMAT_STRING: &str = "L:NNAA";

/// `mx.utils.ColorUtil.adjustBrightness2`：逐通道增亮/压暗。
/// 正百分比向 255 靠拢，负百分比按比例缩放，通道夹紧到 `[0, 255]`；
/// 百分比为 0 时恒等（Gradient 渲染器取消选中时即靠此恢复原始填充色）。
pub fn adjust_brightness2(color: u32, percent: f64) -> u32 {
    let clamp = |v: f64| v.round().clamp(0.0, 255.0) as u32;
    let (r, g, b) = (
        ((color >> 16) & 0xFF) as f64,
        ((color >> 8) & 0xFF) as f64,
        (color & 0xFF) as f64,
    );
    let (r, g, b) = if percent > 0.0 {
        let lift = |c: f64| c + (255.0 - c) * percent / 100.0;
        (lift(r), lift(g), lift(b))
    } else {
        let scale = 1.0 + percent / 100.0;
        (r * scale, g * scale, b * scale)
    };
    (clamp(r) << 16) | (clamp(g) << 8) | clamp(b)
}

/// 渲染器持有的条目快照（Legacy `entry` 的数据侧投影）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScheduleEntrySnapshot {
    pub label: String,
    /// 起止：当日毫秒偏移。
    pub start_ms: f64,
    pub end_ms: f64,
    /// 仅 `ColoredScheduleEntry` 有；`0xRRGGBB`。
    pub background_color: Option<u32>,
}

impl ScheduleEntrySnapshot {
    pub fn new(label: impl Into<String>, start_ms: f64, end_ms: f64) -> Self {
        Self { label: label.into(), start_ms, end_ms, background_color: None }
    }
    pub fn from_simple(entry: &SimpleScheduleEntry) -> Self {
        Self {
            label: entry.label.clone(),
            start_ms: entry.start as f64,
            end_ms: entry.end as f64,
            background_color: None,
        }
    }
    pub fn from_colored(entry: &ColoredScheduleEntry) -> Self {
        Self {
            label: entry.base.label.clone(),
            start_ms: entry.base.start as f64,
            end_ms: entry.base.end as f64,
            background_color: Some(entry.background_color()),
        }
    }
    /// `"开始 - 结束"`（`"L:NNAA"`）。
    pub fn time_range(&self) -> String {
        format!(
            "{} - {}",
            DateUtil::format_l_nnaa(self.start_ms),
            DateUtil::format_l_nnaa(self.end_ms)
        )
    }
}

/// 两种 Abstract 渲染器共享的状态：条目、选中态、填充后的文案与通用样式。
#[derive(Clone, Debug, PartialEq)]
struct EntryRendererBase {
    entry: Option<ScheduleEntrySnapshot>,
    selected: bool,
    alpha: f32,
    drop_shadow_enabled: bool,
    border_color: u32,
    border_thickness: f32,
    default_label: String,
    format_string: String,
    /// `contentLabel.text`：时间段。
    content_label_text: String,
    /// `contentText.text`：条目标签。
    content_text_text: String,
    tool_tip: String,
}

impl Default for EntryRendererBase {
    fn default() -> Self {
        Self {
            entry: None,
            selected: false,
            alpha: 0.6,
            drop_shadow_enabled: false,
            border_color: 0xCCCCCC,
            border_thickness: 1.0,
            default_label: String::new(),
            format_string: DEFAULT_FORMAT_STRING.to_string(),
            content_label_text: String::new(),
            content_text_text: String::new(),
            tool_tip: String::new(),
        }
    }
}

impl EntryRendererBase {
    fn set_text_content(&mut self, snapshot: ScheduleEntrySnapshot) {
        let label = if snapshot.label.is_empty() {
            self.default_label.clone()
        } else {
            snapshot.label.clone()
        };
        let time = snapshot.time_range();
        self.tool_tip = format!("{time}\n{label}");
        self.content_label_text = time;
        self.content_text_text = label;
        self.entry = Some(snapshot);
    }
}

macro_rules! entry_renderer_accessors {
    () => {
        pub fn entry(&self) -> Option<&ScheduleEntrySnapshot> {
            self.base.entry.as_ref()
        }
        pub fn selected(&self) -> bool {
            self.base.selected
        }
        pub fn is_selected(&self) -> bool {
            self.base.selected
        }
        pub fn alpha(&self) -> f32 {
            self.base.alpha
        }
        pub fn drop_shadow_enabled(&self) -> bool {
            self.base.drop_shadow_enabled
        }
        pub fn border_color(&self) -> u32 {
            self.base.border_color
        }
        pub fn border_thickness(&self) -> f32 {
            self.base.border_thickness
        }
        pub fn content_label_text(&self) -> &str {
            &self.base.content_label_text
        }
        pub fn content_text_text(&self) -> &str {
            &self.base.content_text_text
        }
        pub fn tool_tip(&self) -> &str {
            &self.base.tool_tip
        }
        pub fn default_label(&self) -> &str {
            &self.base.default_label
        }
        pub fn set_default_label(&mut self, label: impl Into<String>) {
            self.base.default_label = label.into();
        }
        pub fn format_string(&self) -> &str {
            &self.base.format_string
        }
    };
}

/// `AbstractSolidScheduleEntryRenderer`：纯色条目渲染器。
#[derive(Clone, Debug, PartialEq)]
pub struct AbstractSolidScheduleEntryRenderer {
    base: EntryRendererBase,
    pub background_color: u32,
    pub padding: f32,
    pub font_size: f32,
    pub color: u32,
    pub time_font_size: f32,
    pub time_font_weight_bold: bool,
    pub time_style_name: String,
}

impl Default for AbstractSolidScheduleEntryRenderer {
    fn default() -> Self {
        Self {
            base: EntryRendererBase::default(),
            background_color: 0xCCCCCC,
            padding: 5.0,
            font_size: 11.0,
            color: 0x000000,
            time_font_size: 9.0,
            time_font_weight_bold: true,
            time_style_name: "defaultTimeStyle".to_string(),
        }
    }
}

impl AbstractSolidScheduleEntryRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Legacy `entry` setter：只存引用，不重排文案。
    pub fn set_entry(&mut self, entry: Option<ScheduleEntrySnapshot>) {
        self.base.entry = entry;
    }

    pub fn set_selected(&mut self, selected: bool) {
        self.base.selected = selected;
        self.update_selected();
    }

    fn update_selected(&mut self) {
        if self.base.selected {
            self.base.drop_shadow_enabled = true;
            self.base.border_color = 0xFFFFFF;
            self.base.border_thickness = 2.0;
            self.base.alpha = 1.0;
        } else {
            self.base.drop_shadow_enabled = false;
            self.base.border_color = 0xCCCCCC;
            self.base.border_thickness = 1.0;
            self.base.alpha = 0.6;
        }
    }

    /// `set data`（SolidScheduleEntryRenderer 覆写）：`SimpleScheduleEntry` → 文案 + 选中样式。
    pub fn set_data_simple(&mut self, entry: &SimpleScheduleEntry) {
        self.set_text_content(ScheduleEntrySnapshot::from_simple(entry));
    }

    /// `set data`（ColoredSolidScheduleEntryRenderer 覆写）：先取 `backgroundColor` 再填文案。
    pub fn set_data_colored(&mut self, entry: &ColoredScheduleEntry) {
        self.background_color = entry.background_color();
        self.set_text_content(ScheduleEntrySnapshot::from_colored(entry));
    }

    fn set_text_content(&mut self, snapshot: ScheduleEntrySnapshot) {
        self.base.set_text_content(snapshot);
        self.update_selected();
    }

    entry_renderer_accessors!();
}

/// `AbstractGradientScheduleEntryRenderer`：渐变条目渲染器。
#[derive(Clone, Debug, PartialEq)]
pub struct AbstractGradientScheduleEntryRenderer {
    base: EntryRendererBase,
    pub fill_colors: [u32; 2],
    pub background_color: u32,
    pub border_color: u32,
    pub corner_radius: f32,
    pub highlight_alphas: [f64; 2],
    pub fill_alphas: [f64; 2],
    pub shadow_distance: f32,
    orig_fill_colors: Option<[u32; 2]>,
    change_selection: bool,
}

impl Default for AbstractGradientScheduleEntryRenderer {
    fn default() -> Self {
        Self {
            base: EntryRendererBase::default(),
            fill_colors: [0x7AA4BC, 0x53839F],
            background_color: 0x996633,
            border_color: 0x339966,
            corner_radius: 6.0,
            highlight_alphas: [0.08, 0.0],
            fill_alphas: [1.0, 1.0],
            shadow_distance: 2.0,
            orig_fill_colors: None,
            change_selection: false,
        }
    }
}

impl AbstractGradientScheduleEntryRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_entry(&mut self, entry: Option<ScheduleEntrySnapshot>) {
        self.base.entry = entry;
    }

    pub fn set_selected(&mut self, selected: bool) {
        self.base.selected = selected;
        self.update_selected();
    }

    pub fn orig_fill_colors(&self) -> Option<[u32; 2]> {
        self.orig_fill_colors
    }

    /// 外部 `setStyle("fillColors", …)`：非内部着色时记为原始填充色。
    pub fn set_fill_colors(&mut self, colors: [u32; 2]) {
        self.fill_colors = colors;
        if !self.change_selection {
            self.orig_fill_colors = Some(colors);
        }
    }

    fn update_selected(&mut self) {
        if self.orig_fill_colors.is_none() {
            self.orig_fill_colors = Some(self.fill_colors);
        }
        let orig = self.orig_fill_colors.unwrap_or(self.fill_colors);
        let percent = if self.base.selected { 25.0 } else { 0.0 };
        // Legacy 内部 setStyle("fillColors") 会触发 styleChanged 并清 changeSelection。
        self.change_selection = true;
        self.fill_colors = [
            adjust_brightness2(orig[0], percent),
            adjust_brightness2(orig[1], percent),
        ];
        self.change_selection = false;
        self.base.drop_shadow_enabled = self.base.selected;
    }

    pub fn set_data_simple(&mut self, entry: &SimpleScheduleEntry) {
        self.set_text_content(ScheduleEntrySnapshot::from_simple(entry));
    }

    pub fn set_data_colored(&mut self, entry: &ColoredScheduleEntry) {
        let bg = entry.background_color();
        // Legacy 先 setStyle("fillColors", [亮化(bg), bg]) 再 setTextContent。
        self.set_fill_colors([adjust_brightness2(bg, 25.0), bg]);
        self.set_text_content(ScheduleEntrySnapshot::from_colored(entry));
    }

    fn set_text_content(&mut self, snapshot: ScheduleEntrySnapshot) {
        self.base.set_text_content(snapshot);
        self.update_selected();
    }

    entry_renderer_accessors!();
}

/// `SolidScheduleEntryRenderer`：`AbstractSolid…` 的具体子类（Legacy `.mxml`）。
#[derive(Clone, Debug, PartialEq)]
pub struct SolidScheduleEntryRenderer {
    pub abstract_renderer: AbstractSolidScheduleEntryRenderer,
}

impl Default for SolidScheduleEntryRenderer {
    fn default() -> Self {
        Self { abstract_renderer: AbstractSolidScheduleEntryRenderer::new() }
    }
}

impl SolidScheduleEntryRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_data_simple(&mut self, entry: &SimpleScheduleEntry) {
        self.abstract_renderer.set_data_simple(entry);
    }
}

impl std::ops::Deref for SolidScheduleEntryRenderer {
    type Target = AbstractSolidScheduleEntryRenderer;
    fn deref(&self) -> &Self::Target {
        &self.abstract_renderer
    }
}

impl std::ops::DerefMut for SolidScheduleEntryRenderer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.abstract_renderer
    }
}

/// `GradientScheduleEntryRenderer`：`AbstractGradient…` 的具体子类。
#[derive(Clone, Debug, PartialEq)]
pub struct GradientScheduleEntryRenderer {
    pub abstract_renderer: AbstractGradientScheduleEntryRenderer,
}

impl Default for GradientScheduleEntryRenderer {
    fn default() -> Self {
        Self { abstract_renderer: AbstractGradientScheduleEntryRenderer::new() }
    }
}

impl GradientScheduleEntryRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_data_simple(&mut self, entry: &SimpleScheduleEntry) {
        self.abstract_renderer.set_data_simple(entry);
    }
}

impl std::ops::Deref for GradientScheduleEntryRenderer {
    type Target = AbstractGradientScheduleEntryRenderer;
    fn deref(&self) -> &Self::Target {
        &self.abstract_renderer
    }
}

impl std::ops::DerefMut for GradientScheduleEntryRenderer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.abstract_renderer
    }
}

/// `ColoredSolidScheduleEntryRenderer`：背景色取条目的 `backgroundColor`。
#[derive(Clone, Debug, PartialEq)]
pub struct ColoredSolidScheduleEntryRenderer {
    pub abstract_renderer: AbstractSolidScheduleEntryRenderer,
}

impl Default for ColoredSolidScheduleEntryRenderer {
    fn default() -> Self {
        Self { abstract_renderer: AbstractSolidScheduleEntryRenderer::new() }
    }
}

impl ColoredSolidScheduleEntryRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_data_colored(&mut self, entry: &ColoredScheduleEntry) {
        self.abstract_renderer.set_data_colored(entry);
    }
}

impl std::ops::Deref for ColoredSolidScheduleEntryRenderer {
    type Target = AbstractSolidScheduleEntryRenderer;
    fn deref(&self) -> &Self::Target {
        &self.abstract_renderer
    }
}

impl std::ops::DerefMut for ColoredSolidScheduleEntryRenderer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.abstract_renderer
    }
}

/// `ColoredGradientScheduleEntryRenderer`：`fillColors = [亮化(bg, 25), bg]`。
#[derive(Clone, Debug, PartialEq)]
pub struct ColoredGradientScheduleEntryRenderer {
    pub abstract_renderer: AbstractGradientScheduleEntryRenderer,
}

impl Default for ColoredGradientScheduleEntryRenderer {
    fn default() -> Self {
        Self { abstract_renderer: AbstractGradientScheduleEntryRenderer::new() }
    }
}

impl ColoredGradientScheduleEntryRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_data_colored(&mut self, entry: &ColoredScheduleEntry) {
        self.abstract_renderer.set_data_colored(entry);
    }
}

impl std::ops::Deref for ColoredGradientScheduleEntryRenderer {
    type Target = AbstractGradientScheduleEntryRenderer;
    fn deref(&self) -> &Self::Target {
        &self.abstract_renderer
    }
}

impl std::ops::DerefMut for ColoredGradientScheduleEntryRenderer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.abstract_renderer
    }
}

/// `BackgroundLayoutItemRenderer`：Legacy 仅为 `<mx:Box/>`，按背景布局项取位与背景色。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackgroundLayoutItemRenderer {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub background_color: u32,
    pub tooltip: String,
}

impl BackgroundLayoutItemRenderer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn from_layout_item(item: &BackgroundLayoutItem) -> Self {
        Self {
            x: item.x,
            y: item.y,
            width: item.width,
            height: item.height,
            background_color: item.background_color,
            tooltip: item.tooltip.clone(),
        }
    }
    pub fn measured_size(&self) -> Size {
        Size::new(self.width.max(0.0), self.height.max(0.0))
    }
}