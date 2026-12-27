//! 类型化、声明式 UI 接口（受 iced 启发）。
//!
//! 这一层直接驱动现有的 Flex/MX 组件栈：用户只写 `State + Message + view()`，
//! 由 [`Program`] 负责把 [`Element`] 编译为 `mx` 组件树、分发指针事件并在
//! 消息更新后重建视图。既保留 Flexlib 的布局/绘制/GPU 能力，又把界面代码
//! 简化为声明式构建器。
//!
//! ```
//! use rustflash_flex::typed_ui::{button, column, rgb, text, Align, Element, Length, Program};
//!
//! #[derive(Default)]
//! struct State { count: i32 }
//! enum Message { Increment }
//!
//! fn update(state: &mut State, msg: Message) {
//!     match msg { Message::Increment => state.count += 1 }
//! }
//!
//! fn view(state: &State) -> Element<Message> {
//!     column![
//!         text("Hello World").font_size(24.0).width(Length::Fill).max_width(360.0),
//!         button(format!("点击计数: {}", state.count))
//!             .on_press(Message::Increment)
//!             .width(Length::Fill)
//!             .max_width(260.0),
//!     ]
//!     .padding(24.0)
//!     .spacing(8.0)
//!     .align_x(Align::Center)
//!     .background(rgb(245, 247, 250))
//! }
//!
//! let mut program = Program::new_sized(600.0, 400.0, State::default(), update, view);
//! program.send(Message::Increment); // 直接投递消息并重建视图
//! assert_eq!(program.state().count, 1);
//! ```

use std::collections::{hash_map::DefaultHasher, HashMap};
use std::hash::{Hash, Hasher};

use crate::core::{
    BoxDirection, Color, Component, HAlign, NodeId, Rect, StyleValue, UiRoot, VAlign,
};
use crate::display::skin::input_caret_for_point;
use crate::flexlib::controls::{prompting_display_text, PromptingTextArea, PromptingTextInput};
use input::{char_len, input_kind_of};
use crate::mx::{
    Application, Button, Canvas, CheckBox, ColorPicker, ComboBox, ControlBar, DataGrid, Form,
    FormItem, HBox, Label, List, NumericStepper, Panel, RadioButton, Spacer, TextInput, Tile,
    TitleWindow, ToggleButtonBar, VBox, ViewStack, VRule,
};

pub mod input;
mod reconcile;
pub mod reactive;
pub mod runtime;
pub mod wasm;
#[cfg(windows)]
pub mod native;
#[cfg(windows)]
mod d3d11_renderer;

pub use input::{InputKind, InputSlot, TextKey};
pub use reactive::{BindingId, Selector, Signal};
pub use runtime::{RenderBackend, Runtime};
pub use crate::flex_wasm_app;

/// 在基础类库内注册外部矢量字体 SWF（供 wasm ABI 宏调用，返回轮廓字体数或 -1）。
#[doc(hidden)]
pub fn register_font_swf(name: &str, data: &[u8]) -> i32 {
    match rustflash_render::fonts::register_font_swf(name, data) {
        Ok(n) => n as i32,
        Err(_) => -1,
    }
}


/// 默认逻辑尺寸（与 FlexHello 默认一致）。
pub const DEFAULT_WIDTH: f32 = 360.0;
pub const DEFAULT_HEIGHT: f32 = 220.0;

/// 主轴/交叉轴对齐方式，映射到 Flex 的 `HAlign` / `VAlign`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    /// 起始（左 / 上）
    Start,
    /// 居中
    Center,
    /// 末尾（右 / 下）
    End,
}

impl Align {
    fn h(self) -> HAlign {
        match self {
            Align::Start => HAlign::Left,
            Align::Center => HAlign::Center,
            Align::End => HAlign::Right,
        }
    }
    fn v(self) -> VAlign {
        match self {
            Align::Start => VAlign::Top,
            Align::Center => VAlign::Middle,
            Align::End => VAlign::Bottom,
        }
    }
    fn css(self) -> &'static str {
        match self {
            Align::Start => "left",
            Align::Center => "center",
            Align::End => "right",
        }
    }
}

/// 控件尺寸策略（对应 CSS/Flex 的 shrink / fill / fixed / percent）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// 使用组件测量尺寸
    Shrink,
    /// 填满父容器可用空间（100%）
    Fill,
    /// 固定像素
    Fixed(f32),
    /// 父容器百分比（0..=100）
    Percent(f32),
}

impl Hash for Length {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Length::Shrink => 0_u8.hash(state),
            Length::Fill => 1_u8.hash(state),
            Length::Fixed(value) => {
                2_u8.hash(state);
                hash_float(*value, state);
            }
            Length::Percent(value) => {
                3_u8.hash(state);
                hash_float(*value, state);
            }
        }
    }
}

fn hash_float<H: Hasher>(value: f32, state: &mut H) {
    // Keep numerically equal zero values on the same declaration-hash path.
    let bits = if value == 0.0 { 0.0_f32.to_bits() } else { value.to_bits() };
    bits.hash(state);
}

impl Length {
    fn apply(self, explicit: &mut f32, percent: &mut f32) {
        *explicit = f32::NAN;
        *percent = f32::NAN;
        match self {
            Length::Shrink => {}
            Length::Fill => *percent = 100.0,
            Length::Percent(p) => *percent = p,
            Length::Fixed(v) => *explicit = v,
        }
    }
}

impl From<f32> for Length {
    fn from(v: f32) -> Self {
        Length::Fixed(v)
    }
}
impl From<f64> for Length {
    fn from(v: f64) -> Self {
        Length::Fixed(v as f32)
    }
}
impl From<i32> for Length {
    fn from(v: i32) -> Self {
        Length::Fixed(v as f32)
    }
}
impl From<u32> for Length {
    fn from(v: u32) -> Self {
        Length::Fixed(v as f32)
    }
}

/// 便捷构造 sRGB 颜色。
pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r, g, b)
}

/// 便捷构造带 alpha 的 ARGB 颜色。
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_argb(a, r, g, b)
}

/// 事件处理器：固定消息、延迟闭包，或从控件当前值（选中索引 / 数值 / 颜色）映射消息。
enum ClickHandler<Message> {
    Message(Message),
    With(Box<dyn Fn() -> Message>),
    Select(Box<dyn Fn(usize) -> Message>),
    Change(Box<dyn Fn(f64) -> Message>),
    Color(Box<dyn Fn(Color) -> Message>),
    /// 以点击点相对处理器节点的本地坐标生成消息。
    At(Box<dyn Fn(f32, f32) -> Message>),
    /// 同时携带 Shift/Ctrl 修饰键的本地坐标点击处理器。
    AtModifiers(Box<dyn Fn(f32, f32, bool, bool) -> Message>),
}

impl<Message> ClickHandler<Message> {
    /// 该处理器依赖的控件值是否已就绪；未就绪时保留处理器并继续冒泡。
    fn ready(&self, root: &UiRoot, id: NodeId) -> bool {
        match self {
            ClickHandler::Select(_) => selection_index(root, id).is_some(),
            ClickHandler::Change(_) => numeric_value(root, id).is_some(),
            ClickHandler::Color(_) => color_value(root, id).is_some(),
            ClickHandler::Message(_)
            | ClickHandler::With(_)
            | ClickHandler::At(_)
            | ClickHandler::AtModifiers(_) => true,
        }
    }

    fn resolve(self, root: &UiRoot, id: NodeId, x: f32, y: f32, shift: bool, ctrl: bool) -> Option<Message> {
        Some(match self {
            ClickHandler::Message(m) => m,
            ClickHandler::With(f) => f(),
            ClickHandler::Select(f) => f(selection_index(root, id)?),
            ClickHandler::Change(f) => f(numeric_value(root, id)?),
            ClickHandler::Color(f) => f(color_value(root, id)?),
            ClickHandler::At(f) => f(x, y),
            ClickHandler::AtModifiers(f) => f(x, y, shift, ctrl),
        })
    }
}

/// 读取选择类控件的当前选中索引（ComboBox / List / DataGrid / ToggleButtonBar）。
fn selection_index(root: &UiRoot, id: NodeId) -> Option<usize> {
    let c = root.component(id)?;
    if let Some(v) = c.as_any().and_then(|a| a.downcast_ref::<ComboBox>()) {
        return Some(v.selected_index);
    }
    if let Some(v) = c.as_any().and_then(|a| a.downcast_ref::<List>()) {
        return v.selected_index;
    }
    if let Some(v) = c.as_any().and_then(|a| a.downcast_ref::<DataGrid>()) {
        return v.selected_row;
    }
    if let Some(v) = c.as_any().and_then(|a| a.downcast_ref::<ToggleButtonBar>()) {
        return v.selected_index;
    }
    None
}

/// 读取数值步进控件的当前值。
fn numeric_value(root: &UiRoot, id: NodeId) -> Option<f64> {
    root.component(id)?
        .as_any()
        .and_then(|a| a.downcast_ref::<NumericStepper>())
        .map(|v| v.value)
}

/// 读取取色控件的当前颜色。
fn color_value(root: &UiRoot, id: NodeId) -> Option<Color> {
    root.component(id)?
        .as_any()
        .and_then(|a| a.downcast_ref::<ColorPicker>())
        .map(|v| v.selected_color)
}

#[derive(Clone, Debug, PartialEq)]
struct Style {
    width: Option<Length>,
    height: Option<Length>,
    min_width: Option<f32>,
    max_width: Option<f32>,
    min_height: Option<f32>,
    max_height: Option<f32>,
    padding: Option<[f32; 4]>,
    spacing: Option<f32>,
    align_x: Align,
    align_y: Align,
    background: Option<Color>,
    opacity: Option<f32>,
    text_color: Option<Color>,
    font_size: Option<f32>,
    text_align: Option<Align>,
    border: Option<bool>,
    visible: Option<bool>,
    left: Option<f32>,
    top: Option<f32>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            padding: None,
            spacing: None,
            align_x: Align::Start,
            align_y: Align::Start,
            background: None,
            opacity: None,
            text_color: None,
            font_size: None,
            text_align: None,
            border: None,
            visible: None,
            left: None,
            top: None,
        }
    }
}

impl Style {
    fn hash_into<H: Hasher>(&self, state: &mut H) {
        self.width.hash(state);
        self.height.hash(state);
        self.min_width.map(f32::to_bits).hash(state);
        self.max_width.map(f32::to_bits).hash(state);
        self.min_height.map(f32::to_bits).hash(state);
        self.max_height.map(f32::to_bits).hash(state);
        self.padding.map(|v| v.map(f32::to_bits)).hash(state);
        self.spacing.map(f32::to_bits).hash(state);
        self.align_x.hash(state);
        self.align_y.hash(state);
        self.background.map(|c| c.to_argb()).hash(state);
        self.opacity.map(f32::to_bits).hash(state);
        self.text_color.map(|c| c.to_argb()).hash(state);
        self.font_size.map(f32::to_bits).hash(state);
        self.text_align.hash(state);
        self.border.hash(state);
        self.visible.hash(state);
        self.left.map(f32::to_bits).hash(state);
        self.top.map(f32::to_bits).hash(state);
    }
}

enum Kind<Message> {
    Text { content: String },
    Button { label: String },
    Checkbox { label: String, checked: bool },
    Radio { label: String, selected: bool },
    TextInput { text: String, prompt: String, multiline: bool },
    Space,
    Column { children: Vec<Element<Message>> },
    Row { children: Vec<Element<Message>> },
    Panel { title: String, children: Vec<Element<Message>> },
    VRuler,
    ComboBox { items: Vec<String>, selected_index: usize },
    List { items: Vec<String>, selected_index: Option<usize> },
    ToggleButtonBar { items: Vec<String>, selected_index: Option<usize> },
    DataGrid { columns: Vec<String>, rows: Vec<Vec<String>>, selected_row: Option<usize> },
    NumericStepper { value: f64, minimum: f64, maximum: f64, step_size: f64 },
    ColorPicker { color: Color },
    Form { children: Vec<Element<Message>> },
    FormItem { label: String, children: Vec<Element<Message>> },
    TitleWindow { title: String, children: Vec<Element<Message>> },
    Tile { columns: usize, children: Vec<Element<Message>> },
    Canvas { children: Vec<Element<Message>> },
    ViewStack { selected_index: usize, children: Vec<Element<Message>> },
    ControlBar { children: Vec<Element<Message>> },
    Custom { component: Option<Box<dyn Component>>, children: Vec<Element<Message>> },
}

/// 指针拖拽阶段：按下、移动、抬起或双击按下。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    /// 首次按下（开始拖拽）。
    Start,
    /// 按住指针移动。
    Move,
    /// 指针抬起（结束拖拽）。
    End,
    /// 快速第二次按下（同一拖拽控件、同一位置附近）。
    DoubleClick,
}

/// 指针悬停阶段：进入/移动控件内，或离开控件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverPhase {
    Move,
    Leave,
}

/// 类型化视图元素：由控件构造器/宏生成，再通过链式构建器配置样式与事件。
/// 拖拽处理器：以拖拽阶段与指针相对控件节点左上角的本地坐标生成消息。
type DragHandler<Message> = Box<dyn Fn(DragPhase, f32, f32) -> Message>;
/// 悬停处理器：以悬停阶段与本地坐标生成消息。
type HoverHandler<Message> = Box<dyn Fn(HoverPhase, f32, f32) -> Message>;
/// 鼠标滚轮处理器：`(delta, local_x, local_y)`。delta 为滚轮行数，
/// 正值表示向下滚动（与浏览器 WheelEvent.deltaY 的方向一致）。
type WheelHandler<Message> = Box<dyn Fn(f32, f32, f32) -> Message>;
/// 输入框文本变化处理器：以新的完整文本生成消息。
type InputHandler<Message> = Box<dyn Fn(&str) -> Message>;

pub struct Element<Message> {
    /// 稳定标识。同级 keyed 子元素重排时会保留 NodeId 和可原地更新的 Component。
    key: Option<String>,
    kind: Kind<Message>,
    style: Style,
    click: Option<ClickHandler<Message>>,
    drag: Option<DragHandler<Message>>,
    hover: Option<HoverHandler<Message>>,
    wheel: Option<WheelHandler<Message>>,
    input: Option<InputHandler<Message>>,
}

fn hash_kind<Message, H: Hasher>(kind: &Kind<Message>, state: &mut H) {
    std::mem::discriminant(kind).hash(state);
    match kind {
        Kind::Text { content } => content.hash(state),
        Kind::Button { label } => label.hash(state),
        Kind::Checkbox { label, checked } => {
            label.hash(state);
            checked.hash(state);
        }
        Kind::Radio { label, selected } => {
            label.hash(state);
            selected.hash(state);
        }
        Kind::TextInput { text, prompt, multiline } => {
            text.hash(state);
            prompt.hash(state);
            multiline.hash(state);
        }
        Kind::Space | Kind::VRuler => {}
        Kind::Column { children } | Kind::Row { children } | Kind::Form { children }
        | Kind::Canvas { children } | Kind::ControlBar { children } => {
            for child in children {
                element_hash(child).hash(state);
            }
        }
        Kind::Panel { title, children } => {
            title.hash(state);
            for child in children {
                element_hash(child).hash(state);
            }
        }
        Kind::ComboBox { items, selected_index } => {
            items.hash(state);
            selected_index.hash(state);
        }
        Kind::List { items, selected_index } | Kind::ToggleButtonBar { items, selected_index } => {
            items.hash(state);
            selected_index.hash(state);
        }
        Kind::DataGrid { columns, rows, selected_row } => {
            columns.hash(state);
            rows.hash(state);
            selected_row.hash(state);
        }
        Kind::NumericStepper { value, minimum, maximum, step_size } => {
            value.to_bits().hash(state);
            minimum.to_bits().hash(state);
            maximum.to_bits().hash(state);
            step_size.to_bits().hash(state);
        }
        Kind::ColorPicker { color } => color.to_argb().hash(state),
        Kind::FormItem { label, children } | Kind::TitleWindow { title: label, children } => {
            label.hash(state);
            for child in children {
                element_hash(child).hash(state);
            }
        }
        Kind::Tile { columns, children } => {
            columns.hash(state);
            for child in children {
                element_hash(child).hash(state);
            }
        }
        Kind::ViewStack { selected_index, children } => {
            selected_index.hash(state);
            for child in children {
                element_hash(child).hash(state);
            }
        }
        Kind::Custom { component, children } => {
            match component {
                Some(component) => {
                    component.class_name().hash(state);
                    (component.as_ref() as *const dyn Component as *const () as usize).hash(state);
                }
                None => 0usize.hash(state),
            }
            for child in children {
                element_hash(child).hash(state);
            }
        }
    }
}

fn element_hash<Message>(element: &Element<Message>) -> u64 {
    let mut state = DefaultHasher::new();
    element.key.hash(&mut state);
    hash_kind(&element.kind, &mut state);
    element.style.hash_into(&mut state);
    state.finish()
}

impl<Message> Element<Message> {
    fn new(kind: Kind<Message>) -> Self {
        Self {
            key: None,
            kind,
            style: Style::default(),
            click: None,
            drag: None,
            hover: None,
            wheel: None,
            input: None,
        }
    }

    ///设置稳定 key。key 只需在同级兄弟之间唯一；重排时保留对应节点身份。
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// 宽度：`Shrink` / `Fill` / `Fixed(px)` / `Percent(p)`，也接受 `f32`、`i32`。
    pub fn width(mut self, length: impl Into<Length>) -> Self {
        self.style.width = Some(length.into());
        self
    }

    /// 高度。
    pub fn height(mut self, length: impl Into<Length>) -> Self {
        self.style.height = Some(length.into());
        self
    }

    /// 同时设置宽高固定像素。
    pub fn size(mut self, width: impl Into<Length>, height: impl Into<Length>) -> Self {
        self.style.width = Some(width.into());
        self.style.height = Some(height.into());
        self
    }

    pub fn min_width(mut self, px: f32) -> Self {
        self.style.min_width = Some(px);
        self
    }
    pub fn max_width(mut self, px: f32) -> Self {
        self.style.max_width = Some(px);
        self
    }
    pub fn min_height(mut self, px: f32) -> Self {
        self.style.min_height = Some(px);
        self
    }
    pub fn max_height(mut self, px: f32) -> Self {
        self.style.max_height = Some(px);
        self
    }

    /// 四边相同内边距（对 Application / VBox / HBox 生效）。
    pub fn padding(mut self, px: f32) -> Self {
        self.style.padding = Some([px, px, px, px]);
        self
    }

    /// 四边内边距，顺序为 top、right、bottom、left。
    pub fn padding_each(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        self.style.padding = Some([top, right, bottom, left]);
        self
    }

    /// 水平与垂直内边距。
    pub fn padding_xy(mut self, horizontal: f32, vertical: f32) -> Self {
        self.style.padding = Some([vertical, horizontal, vertical, horizontal]);
        self
    }

    /// 子元素间距（同时写入 horizontalGap / verticalGap）。
    pub fn spacing(mut self, px: f32) -> Self {
        self.style.spacing = Some(px);
        self
    }

    /// 交叉轴对齐（列：水平；行：垂直）。
    pub fn align_x(mut self, align: Align) -> Self {
        self.style.align_x = align;
        self
    }

    /// 主轴对齐（列：垂直；行：水平）。
    pub fn align_y(mut self, align: Align) -> Self {
        self.style.align_y = align;
        self
    }

    pub fn center_x(self) -> Self {
        self.align_x(Align::Center)
    }

    pub fn center_y(self) -> Self {
        self.align_y(Align::Center)
    }

    /// 背景色（对 Application / 容器 / 带背景的控件生效）。
    pub fn background(mut self, color: Color) -> Self {
        self.style.background = Some(color);
        self
    }

    /// 背景不透明度（0.0..=1.0）；未设置背景色时作用于控件默认背景。
    pub fn opacity(mut self, alpha: f32) -> Self {
        self.style.opacity = Some(alpha.clamp(0.0, 1.0));
        self
    }

    /// 文本颜色。
    pub fn text_color(mut self, color: Color) -> Self {
        self.style.text_color = Some(color);
        self
    }

    /// 字号（px），同时影响组件测量与文本绘制。
    pub fn font_size(mut self, px: f32) -> Self {
        self.style.font_size = Some(px);
        self
    }

    /// 文本对齐（left / center / right）。
    pub fn text_align(mut self, align: Align) -> Self {
        self.style.text_align = Some(align);
        self
    }

    /// 是否显示边框。
    pub fn border(mut self, visible: bool) -> Self {
        self.style.border = Some(visible);
        self
    }

    /// 是否参与布局与绘制。
    pub fn visible(mut self, visible: bool) -> Self {
        self.style.visible = Some(visible);
        self
    }

    /// Canvas 内子节点的绝对 x 坐标。
    pub fn left(mut self, px: f32) -> Self {
        self.style.left = Some(px);
        self
    }

    /// Canvas 内子节点的绝对 y 坐标。
    pub fn top(mut self, px: f32) -> Self {
        self.style.top = Some(px);
        self
    }

    /// Canvas 内子节点的绝对定位。
    pub fn position(mut self, x: f32, y: f32) -> Self {
        self.style.left = Some(x);
        self.style.top = Some(y);
        self
    }

    /// 点击/按下时发送固定消息。
    pub fn on_press(mut self, message: Message) -> Self {
        self.click = Some(ClickHandler::Message(message));
        self
    }

    /// `on_press` 的别名。
    pub fn on_click(self, message: Message) -> Self {
        self.on_press(message)
    }

    /// 点击时执行闭包生成消息（适合携带当前状态的消息）。
    pub fn on_press_with(mut self, f: impl Fn() -> Message + 'static) -> Self {
        self.click = Some(ClickHandler::With(Box::new(f)));
        self
    }

    /// 点击时以相对本节点的本地坐标 `(x, y)` 生成消息（适合自绘列表/标签/滑块等）。
    pub fn on_press_at(mut self, f: impl Fn(f32, f32) -> Message + 'static) -> Self {
        self.click = Some(ClickHandler::At(Box::new(f)));
        self
    }

    /// 点击时携带本地坐标和 Shift/Ctrl 修饰键生成消息。
    pub fn on_press_at_with_modifiers(
        mut self,
        f: impl Fn(f32, f32, bool, bool) -> Message + 'static,
    ) -> Self {
        self.click = Some(ClickHandler::AtModifiers(Box::new(f)));
        self
    }

    /// 指针按下并拖动时触发：闭包收到相对该节点左上角的本地坐标。
    ///
    /// 按下时立即发送一次消息，拖动过程中持续发送，适合 Slider / 滚动画布等拖拽控件。
    /// 连续快速第二次按下（双击）也按一次“按下”处理，保持原有拖拽控件行为不变。
    pub fn on_drag_at(mut self, f: impl Fn(f32, f32) -> Message + 'static) -> Self {
        self.drag = Some(Box::new(move |phase, x, y| {
            let _ = phase;
            f(x, y)
        }));
        self
    }

    /// 带阶段的指针拖拽：闭包收到 [`DragPhase`] 与相对该节点左上角的本地坐标。
    ///
    /// 适合窗口标题栏拖动、缩放手柄、双击标题栏最大化/还原等需要区分按下/移动/抬起的控件。
    pub fn on_drag(mut self, f: impl Fn(DragPhase, f32, f32) -> Message + 'static) -> Self {
        self.drag = Some(Box::new(f));
        self
    }

    /// 指针进入/移动控件或离开控件时生成消息，坐标相对该节点左上角。
    /// 适合 DataGrid 的 rollOverColor 等悬停高亮。
    pub fn on_hover(mut self, f: impl Fn(HoverPhase, f32, f32) -> Message + 'static) -> Self {
        self.hover = Some(Box::new(f));
        self
    }

    /// 鼠标滚轮事件：闭包收到 `(delta, local_x, local_y)`。
    /// `delta` 是滚轮行数，正值向下滚动；事件从命中节点向父节点冒泡，
    /// 第一个注册的处理器接收并消费该事件。
    pub fn on_wheel(mut self, f: impl Fn(f32, f32, f32) -> Message + 'static) -> Self {
        self.wheel = Some(Box::new(f));
        self
    }

    /// 文本输入框内容变化时以新的完整文本生成消息（受控输入，配合 value 使用）。
    pub fn on_input(mut self, f: impl Fn(&str) -> Message + 'static) -> Self {
        self.input = Some(Box::new(f));
        self
    }

    /// 选择变化时以当前选中索引生成消息（ComboBox / List / DataGrid / ToggleButtonBar）。
    pub fn on_select(mut self, f: impl Fn(usize) -> Message + 'static) -> Self {
        self.click = Some(ClickHandler::Select(Box::new(f)));
        self
    }

    /// 数值变化时以当前值生成消息（NumericStepper）。
    pub fn on_change(mut self, f: impl Fn(f64) -> Message + 'static) -> Self {
        self.click = Some(ClickHandler::Change(Box::new(f)));
        self
    }

    /// 颜色变化时以当前颜色生成消息（ColorPicker）。
    pub fn on_color(mut self, f: impl Fn(Color) -> Message + 'static) -> Self {
        self.click = Some(ClickHandler::Color(Box::new(f)));
        self
    }

    /// 设置 CheckBox 的选中状态。
    pub fn checked(mut self, checked: bool) -> Self {
        if let Kind::Checkbox { checked: c, .. } = &mut self.kind {
            *c = checked;
        }
        self
    }

    /// 设置 RadioButton 的选中状态。
    pub fn selected(mut self, selected: bool) -> Self {
        if let Kind::Radio { selected: s, .. } = &mut self.kind {
            *s = selected;
        }
        self
    }

    /// 设置 TextInput / TextArea 的当前文本。
    pub fn value(mut self, text: impl Into<String>) -> Self {
        if let Kind::TextInput { text: t, .. } = &mut self.kind {
            *t = text.into();
        }
        self
    }
}

/// 文本标签（`mx.controls.Label`）。
pub fn text<Message>(content: impl Into<String>) -> Element<Message> {
    Element::new(Kind::Text { content: content.into() })
}

/// 按钮（`mx.controls.Button`），配合 [`Element::on_press`] 发送消息。
pub fn button<Message>(label: impl Into<String>) -> Element<Message> {
    Element::new(Kind::Button { label: label.into() })
}

/// 复选框（`mx.controls.CheckBox`）。
pub fn checkbox<Message>(label: impl Into<String>) -> Element<Message> {
    Element::new(Kind::Checkbox { label: label.into(), checked: false })
}

/// 单选框（`mx.controls.RadioButton`）。
pub fn radio<Message>(label: impl Into<String>) -> Element<Message> {
    Element::new(Kind::Radio { label: label.into(), selected: false })
}

/// 单行文本输入框（`mx.controls.TextInput`）。
pub fn text_input<Message>(prompt: impl Into<String>) -> Element<Message> {
    Element::new(Kind::TextInput {
        text: String::new(),
        prompt: prompt.into(),
        multiline: false,
    })
}

/// 多行文本域（`mx.controls.TextArea`，由 TextInput::multiline 实现）。
pub fn text_area<Message>(prompt: impl Into<String>) -> Element<Message> {
    Element::new(Kind::TextInput {
        text: String::new(),
        prompt: prompt.into(),
        multiline: true,
    })
}

/// 空白占位（`mx.controls.Spacer`）。
pub fn space<Message>() -> Element<Message> {
    Element::new(Kind::Space)
}

/// 垂直布局容器（根容器编译为 `mx.core.Application`，嵌套容器为 `mx.containers.VBox`）。
pub fn column<Message>(children: Vec<Element<Message>>) -> Element<Message> {
    Element::new(Kind::Column { children })
}

/// 水平布局容器（根容器编译为水平 `mx.core.Application`，嵌套容器为 `mx.containers.HBox`）。
pub fn row<Message>(children: Vec<Element<Message>>) -> Element<Message> {
    Element::new(Kind::Row { children })
}

/// 单子元素容器（用于给任意控件加内边距/背景/居中）。
pub fn container<Message>(child: Element<Message>) -> Element<Message> {
    column(vec![child])
}

/// 带标题栏的面板（`mx.containers.Panel`），子元素从标题栏下方依次排布。
pub fn panel<Message>(title: impl Into<String>, children: Vec<Element<Message>>) -> Element<Message> {
    Element::new(Kind::Panel { title: title.into(), children })
}

/// 垂直分隔线（`mx.controls.VRule`）。
pub fn vruler<Message>() -> Element<Message> {
    Element::new(Kind::VRuler)
}

/// 下拉选择框（`mx.controls.ComboBox`），点击循环切换选中项。
pub fn combo_box<Message, I, S>(items: I, selected_index: usize) -> Element<Message>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    Element::new(Kind::ComboBox {
        items: items.into_iter().map(Into::into).collect(),
        selected_index,
    })
}

/// 列表（`mx.controls.List`），按点击行选中。
pub fn list<Message, I, S>(items: I, selected: Option<usize>) -> Element<Message>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    Element::new(Kind::List {
        items: items.into_iter().map(Into::into).collect(),
        selected_index: selected,
    })
}

/// 切换按钮条（`mx.controls.ToggleButtonBar`），按点击位置选中对应按钮。
pub fn toggle_button_bar<Message, I, S>(items: I, selected: Option<usize>) -> Element<Message>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    Element::new(Kind::ToggleButtonBar {
        items: items.into_iter().map(Into::into).collect(),
        selected_index: selected,
    })
}

/// 数据表格（`mx.controls.DataGrid`），按点击行选中。
pub fn data_grid<Message, C, S1, R, Row, S2>(
    columns: C,
    rows: R,
    selected_row: Option<usize>,
) -> Element<Message>
where
    C: IntoIterator<Item = S1>,
    S1: Into<String>,
    R: IntoIterator<Item = Row>,
    Row: IntoIterator<Item = S2>,
    S2: Into<String>,
{
    Element::new(Kind::DataGrid {
        columns: columns.into_iter().map(Into::into).collect(),
        rows: rows
            .into_iter()
            .map(|r| r.into_iter().map(Into::into).collect())
            .collect(),
        selected_row,
    })
}

/// 数值步进器（`mx.controls.NumericStepper`），点击按步长递增并钳制在范围内。
pub fn numeric_stepper<Message>(
    value: f64,
    minimum: f64,
    maximum: f64,
    step_size: f64,
) -> Element<Message> {
    Element::new(Kind::NumericStepper { value, minimum, maximum, step_size })
}

/// 取色器（`mx.controls.ColorPicker`），点击循环默认调色板。
pub fn color_picker<Message>(color: Color) -> Element<Message> {
    Element::new(Kind::ColorPicker { color })
}

/// 表单容器（`mx.containers.Form`）。
pub fn form<Message>(children: Vec<Element<Message>>) -> Element<Message> {
    Element::new(Kind::Form { children })
}

/// 表单项（`mx.containers.FormItem`），上方显示标签、下方排布子元素。
pub fn form_item<Message>(
    label: impl Into<String>,
    children: Vec<Element<Message>>,
) -> Element<Message> {
    Element::new(Kind::FormItem { label: label.into(), children })
}

/// 标题窗口（`mx.containers.TitleWindow`）。
pub fn title_window<Message>(
    title: impl Into<String>,
    children: Vec<Element<Message>>,
) -> Element<Message> {
    Element::new(Kind::TitleWindow { title: title.into(), children })
}

/// 网格容器（`mx.containers.Tile`）。
pub fn tile<Message>(columns: usize, children: Vec<Element<Message>>) -> Element<Message> {
    Element::new(Kind::Tile { columns, children })
}

/// 绝对定位画布（`mx.containers.Canvas`），子元素用 `.position(x, y)` 定位。
pub fn canvas<Message>(children: Vec<Element<Message>>) -> Element<Message> {
    Element::new(Kind::Canvas { children })
}

/// 堆叠视图（`mx.containers.ViewStack`），仅显示 `selected_index` 对应子元素。
pub fn view_stack<Message>(
    selected_index: usize,
    children: Vec<Element<Message>>,
) -> Element<Message> {
    Element::new(Kind::ViewStack { selected_index, children })
}

/// 控制栏（`mx.containers.ControlBar`）。
pub fn control_bar<Message>(children: Vec<Element<Message>>) -> Element<Message> {
    Element::new(Kind::ControlBar { children })
}

/// 自定义 Flexlib 组件逃生口：任何实现了 [`Component`] 的组件都可以接入类型化视图。
pub fn custom<Message, C: Component + 'static>(component: C) -> Element<Message> {
    Element::new(Kind::Custom { component: Some(Box::new(component)), children: Vec::new() })
}

/// 以任意 Flexlib [`Component`] 作为容器，挂载类型化子元素（如 FlowBox / WindowShade / AdvancedForm）。
pub fn custom_with<Message, C: Component + 'static>(
    component: C,
    children: Vec<Element<Message>>,
) -> Element<Message> {
    Element::new(Kind::Custom { component: Some(Box::new(component)), children })
}

/// 垂直容器宏：`column![a, b, c]`。
#[macro_export]
macro_rules! column {
    ($($child:expr),* $(,)?) => {
        $crate::typed_ui::column(::std::vec![$($child),*])
    };
}

/// 水平容器宏：`row![a, b, c]`。
#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => {
        $crate::typed_ui::row(::std::vec![$($child),*])
    };
}

// 让 `use rustflash_flex::typed_ui::*` 也能引入 column!/row! 宏。
pub use crate::{column, row};

fn apply_style(root: &mut UiRoot, id: NodeId, style: &Style) {
    let n = root.tree.node_mut(id);
    if let Some(w) = style.width {
        let (mut ex, mut pct) = (n.explicit.w, n.percent.w);
        w.apply(&mut ex, &mut pct);
        n.explicit.w = ex;
        n.percent.w = pct;
    }
    if let Some(h) = style.height {
        let (mut ex, mut pct) = (n.explicit.h, n.percent.h);
        h.apply(&mut ex, &mut pct);
        n.explicit.h = ex;
        n.percent.h = pct;
    }
    if let Some(v) = style.min_width {
        n.min_size.w = v;
    }
    if let Some(v) = style.max_width {
        n.max_size.w = v;
    }
    if let Some(v) = style.min_height {
        n.min_size.h = v;
    }
    if let Some(v) = style.max_height {
        n.max_size.h = v;
    }
    if let Some([top, right, bottom, left]) = style.padding {
        n.style_overrides.insert("paddingTop".into(), StyleValue::Number(top));
        n.style_overrides.insert("paddingRight".into(), StyleValue::Number(right));
        n.style_overrides.insert("paddingBottom".into(), StyleValue::Number(bottom));
        n.style_overrides.insert("paddingLeft".into(), StyleValue::Number(left));
    }
    if let Some(gap) = style.spacing {
        n.style_overrides.insert("verticalGap".into(), StyleValue::Number(gap));
        n.style_overrides.insert("horizontalGap".into(), StyleValue::Number(gap));
    }
    if let Some(color) = style.background {
        n.background_color = Some(color);
        n.background_alpha = color.alpha() as f32 / 255.0;
    }
    if let Some(alpha) = style.opacity {
        n.background_alpha = alpha;
    }
    if let Some(color) = style.text_color {
        n.color = color;
    }
    if let Some(px) = style.font_size {
        n.style_overrides.insert("fontSize".into(), StyleValue::Number(px));
    }
    if let Some(align) = style.text_align {
        n.style_overrides
            .insert("textAlign".into(), StyleValue::Str(align.css().into()));
    }
    if let Some(border) = style.border {
        n.border_style = Some(if border { "solid".into() } else { "none".into() });
    }
    if let Some(visible) = style.visible {
        n.visible = visible;
    }
    if let Some(x) = style.left {
        n.pos.0 = x;
    }
    if let Some(y) = style.top {
        n.pos.1 = y;
    }
    n.dirty.insert(crate::core::DirtyFlags::ALL);
}

/// 构建阶段收集的事件处理器表（节点 id 由本次构建决定）。
struct UiHandlers<Message> {
    clicks: HashMap<NodeId, ClickHandler<Message>>,
    drags: HashMap<NodeId, DragHandler<Message>>,
    hovers: HashMap<NodeId, HoverHandler<Message>>,
    wheels: HashMap<NodeId, WheelHandler<Message>>,
    inputs: HashMap<NodeId, InputHandler<Message>>,
}

impl<Message> UiHandlers<Message> {
    fn new() -> Self {
        Self {
            clicks: HashMap::new(),
            drags: HashMap::new(),
            hovers: HashMap::new(),
            wheels: HashMap::new(),
            inputs: HashMap::new(),
        }
    }
}

fn mount_element<Message>(
    root: &mut UiRoot,
    element: Element<Message>,
    parent: Option<NodeId>,
    handlers: &mut UiHandlers<Message>,
) -> NodeId {
    let declaration_hash = element_hash(&element);
    let Element { key, kind, style, click, drag, hover, wheel, input } = element;
    let (id, children): (NodeId, Vec<Element<Message>>) = match kind {
        Kind::Text { content } => {
            let fs = style.font_size.unwrap_or(14.0);
            let id = root.mount(Some(Box::new(Label::new(content).font_size(fs))), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::Button { label } => {
            let mut b = Button::new(label);
            if let Some(fs) = style.font_size {
                b.font_size = fs;
            }
            let id = root.mount(Some(Box::new(b)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::Checkbox { label, checked } => {
            let mut c = CheckBox::new(label);
            c.selected = checked;
            if let Some(fs) = style.font_size {
                c.font_size = fs;
            }
            let id = root.mount(Some(Box::new(c)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::Radio { label, selected } => {
            let mut r = RadioButton::new(label);
            r.selected = selected;
            if let Some(fs) = style.font_size {
                r.font_size = fs;
            }
            let id = root.mount(Some(Box::new(r)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::TextInput { text, prompt, multiline } => {
            let mut t = TextInput::new(multiline);
            t.text = text;
            t.prompt = prompt;
            if let Some(fs) = style.font_size {
                t.font_size = fs;
            }
            let id = root.mount(Some(Box::new(t)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::Space => {
            let id = root.mount(Some(Box::new(Spacer)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::Column { children } => {
            let mut vb = VBox::new();
            vb.h_align = style.align_x.h();
            vb.v_align = style.align_y.v();
            let id = root.mount(Some(Box::new(vb)), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::Row { children } => {
            let mut hb = HBox::new();
            hb.h_align = style.align_x.h();
            hb.v_align = style.align_y.v();
            let id = root.mount(Some(Box::new(hb)), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::Panel { title, children } => {
            let id = root.mount(Some(Box::new(Panel::new(title))), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::VRuler => {
            let id = root.mount(Some(Box::new(VRule)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::ComboBox { items, selected_index } => {
            let mut c = ComboBox::new();
            c.items = items;
            c.selected_index = selected_index.min(c.items.len().saturating_sub(1));
            if let Some(fs) = style.font_size {
                c.font_size = fs;
            }
            let id = root.mount(Some(Box::new(c)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::List { items, selected_index } => {
            let mut l = List::new();
            l.items = items;
            l.selected_index = selected_index.filter(|i| *i < l.items.len());
            if let Some(fs) = style.font_size {
                l.font_size = fs;
            }
            let id = root.mount(Some(Box::new(l)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::ToggleButtonBar { items, selected_index } => {
            let mut b = ToggleButtonBar::new();
            b.items = items;
            b.selected_index = selected_index.filter(|i| *i < b.items.len());
            if let Some(fs) = style.font_size {
                b.font_size = fs;
            }
            let id = root.mount(Some(Box::new(b)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::DataGrid { columns, rows, selected_row } => {
            let mut g = DataGrid::new();
            g.columns = columns;
            g.rows = rows;
            g.selected_row = selected_row.filter(|i| *i < g.rows.len());
            let id = root.mount(Some(Box::new(g)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::NumericStepper { value, minimum, maximum, step_size } => {
            let mut s = NumericStepper::default();
            s.value = value.clamp(minimum.min(maximum), maximum.max(minimum));
            s.minimum = minimum;
            s.maximum = maximum;
            s.step_size = step_size;
            let id = root.mount(Some(Box::new(s)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::ColorPicker { color } => {
            let mut p = ColorPicker::default();
            p.selected_color = color;
            let id = root.mount(Some(Box::new(p)), parent);
            apply_style(root, id, &style);
            (id, vec![])
        }
        Kind::Form { children } => {
            let id = root.mount(Some(Box::new(Form)), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::FormItem { label, children } => {
            let mut item = FormItem::new();
            item.label = label;
            let id = root.mount(Some(Box::new(item)), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::TitleWindow { title, children } => {
            let mut w = TitleWindow::new();
            w.title = title;
            let id = root.mount(Some(Box::new(w)), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::Tile { columns, children } => {
            let mut t = Tile::new();
            t.columns = columns.max(1);
            let id = root.mount(Some(Box::new(t)), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::Canvas { children } => {
            let id = root.mount(Some(Box::new(Canvas::new())), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::ViewStack { selected_index, children } => {
            let mut s = ViewStack { selected_index };
            let n = children.len();
            if n > 0 {
                s.selected_index = s.selected_index.min(n - 1);
            }
            let id = root.mount(Some(Box::new(s)), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::ControlBar { children } => {
            let id = root.mount(Some(Box::new(ControlBar { horizontal: true })), parent);
            apply_style(root, id, &style);
            (id, children)
        }
        Kind::Custom { component, children } => {
            let id = root.mount(component, parent);
            apply_style(root, id, &style);
            (id, children)
        }
    };

    {
        let node = root.tree.node_mut(id);
        node.key = key;
        node.typed_element = true;
        node.declaration_hash = declaration_hash;
    }
    if let Some(handler) = click {
        handlers.clicks.insert(id, handler);
    }
    if let Some(handler) = drag {
        handlers.drags.insert(id, handler);
    }
    if let Some(handler) = hover {
        handlers.hovers.insert(id, handler);
    }
    if let Some(handler) = wheel {
        handlers.wheels.insert(id, handler);
    }
    if let Some(handler) = input {
        handlers.inputs.insert(id, handler);
    }
    for child in children {
        mount_element(root, child, Some(id), handlers);
    }
    id
}

fn build_ui<Message>(
    element: Element<Message>,
    width: f32,
    height: f32,
) -> (UiRoot, UiHandlers<Message>) {
    let mut root = UiRoot::new(width, height);
    let mut handlers = UiHandlers::new();
    let root_hash = element_hash(&element);
    let Element { key, kind, style, click, drag, hover, wheel, input } = element;
    match kind {
        Kind::Column { children } => {
            let app = Application::new(width, height)
                .with_align(style.align_x.h(), style.align_y.v());
            let id = root.mount(Some(Box::new(app)), None);
            apply_style(&mut root, id, &style);
            root.tree.node_mut(id).key = key.clone();
            root.tree.node_mut(id).typed_element = true;
            root.tree.node_mut(id).declaration_hash = root_hash;
            if let Some(handler) = click { handlers.clicks.insert(id, handler); }
            if let Some(handler) = drag { handlers.drags.insert(id, handler); }
            if let Some(handler) = hover { handlers.hovers.insert(id, handler); }
            if let Some(handler) = wheel { handlers.wheels.insert(id, handler); }
            if let Some(handler) = input { handlers.inputs.insert(id, handler); }
            for child in children {
                mount_element(&mut root, child, Some(id), &mut handlers);
            }
        }
        Kind::Row { children } => {
            let app = Application::new(width, height)
                .with_layout(BoxDirection::Horizontal)
                .with_align(style.align_x.h(), style.align_y.v());
            let id = root.mount(Some(Box::new(app)), None);
            apply_style(&mut root, id, &style);
            root.tree.node_mut(id).key = key.clone();
            root.tree.node_mut(id).typed_element = true;
            root.tree.node_mut(id).declaration_hash = root_hash;
            if let Some(handler) = click { handlers.clicks.insert(id, handler); }
            if let Some(handler) = drag { handlers.drags.insert(id, handler); }
            if let Some(handler) = hover { handlers.hovers.insert(id, handler); }
            if let Some(handler) = wheel { handlers.wheels.insert(id, handler); }
            if let Some(handler) = input { handlers.inputs.insert(id, handler); }
            for child in children {
                mount_element(&mut root, child, Some(id), &mut handlers);
            }
        }
        kind => {
            // 根不是容器时，自动包一层居中的 Application。
            let app = Application::new(width, height).with_align(HAlign::Center, VAlign::Middle);
            let id = root.mount(Some(Box::new(app)), None);
            root.tree.node_mut(id).typed_element = true;
            root.tree.node_mut(id).declaration_hash = root_hash;
            mount_element(
                &mut root,
                Element { key, kind, style, click, drag, hover, wheel, input },
                Some(id),
                &mut handlers,
            );
        }
    }
    (root, handlers)
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn rf_now_ms() -> f64;
}

/// 单调毫秒时钟：原生使用 `Instant`，wasm 使用页面提供的 `performance.now()`。
pub fn clock_millis() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        unsafe { rf_now_ms() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
    }
}

/// 正在拖拽的控件（跨重建保留节点 id 与类名用于校验）。
#[derive(Clone, Copy)]
struct ActiveDrag {
    id: NodeId,
    class_name: &'static str,
}

/// 读取可编辑输入组件的初始文本 / prompt / 密码标记。
fn read_input_info(root: &UiRoot, id: NodeId) -> Option<(InputKind, String, String, bool)> {
    let kind = input_kind_of(root.tree.node(id).class_name)?;
    let c = root.component(id)?;
    if let Some(t) = c.as_any().and_then(|a| a.downcast_ref::<TextInput>()) {
        return Some((kind, t.prompt.clone(), t.text.clone(), false));
    }
    if let Some(t) = c.as_any().and_then(|a| a.downcast_ref::<PromptingTextInput>()) {
        return Some((kind, t.prompt.clone(), t.text.clone(), t.display_as_password));
    }
    if let Some(t) = c.as_any().and_then(|a| a.downcast_ref::<PromptingTextArea>()) {
        return Some((kind, t.prompt.clone(), t.text.clone(), t.display_as_password));
    }
    None
}

/// 把编辑状态（文本、焦点）写回输入组件与节点，并写入光标/选区样式供皮肤绘制。
fn apply_input_state(root: &mut UiRoot, id: NodeId, slot: &InputSlot, focused: bool, caret_on: bool) -> bool {
    let before = root.tree.node(id).clone();
    let mut shown = String::new();
    let mut prompt_only = false;
    if let Some(c) = root.component_mut(id) {
        if let Some(t) = c.as_any_mut().and_then(|a| a.downcast_mut::<TextInput>()) {
            t.text = slot.text.clone();
            t.focused = focused;
            shown = if t.text.is_empty() {
                if focused { String::new() } else { t.prompt.clone() }
            } else {
                t.text.clone()
            };
            prompt_only = t.text.is_empty() && !t.prompt.is_empty() && !focused;
        } else if let Some(t) = c.as_any_mut().and_then(|a| a.downcast_mut::<PromptingTextInput>()) {
            t.text = slot.text.clone();
            t.focused = focused;
            shown = prompting_display_text(&t.text, &t.prompt, focused, t.display_as_password);
            prompt_only = t.text.is_empty() && !focused && !t.prompt.is_empty();
        } else if let Some(t) = c.as_any_mut().and_then(|a| a.downcast_mut::<PromptingTextArea>()) {
            t.text = slot.text.clone();
            t.focused = focused;
            shown = prompting_display_text(&t.text, &t.prompt, focused, t.display_as_password);
            prompt_only = t.text.is_empty() && !focused && !t.prompt.is_empty();
        }
    }
    let n = root.tree.node_mut(id);
    n.text = shown;
    n.style_overrides.insert("input_focused".into(), StyleValue::Bool(focused));
    n.style_overrides.insert("input_prompt".into(), StyleValue::Bool(prompt_only));
    n.style_overrides.insert("input_caret_visible".into(), StyleValue::Bool(caret_on));
    n.style_overrides.insert("caret".into(), StyleValue::Number(slot.caret as f32));
    n.style_overrides.insert("sel_anchor".into(), StyleValue::Number(slot.anchor as f32));
    let changed = before.text != n.text || before.style_overrides != n.style_overrides;
    if changed {
        n.dirty.insert(crate::core::DirtyFlags::DISPLAY_LIST);
    }
    changed
}

/// 类 iced 的程序循环：`State + update(&mut State, Message) + view(&State) -> Element`。
///
/// `Program` 持有 Flex 的 [`UiRoot`]，把点击/拖动/滚轮/键盘输入解析为类型化消息，调用
/// `update` 后通过 `view` 重建组件树并执行布局校验。CPU/GPU 绘制仍由调用方按现有
/// `display::cpu` / `display::gpu` 接口完成。
pub struct Program<State, Message> {
    state: State,
    update: Box<dyn FnMut(&mut State, Message)>,
    view: Box<dyn Fn(&State) -> Element<Message>>,
    root: UiRoot,
    clicks: HashMap<NodeId, ClickHandler<Message>>,
    drags: HashMap<NodeId, DragHandler<Message>>,
    hovers: HashMap<NodeId, HoverHandler<Message>>,
    wheels: HashMap<NodeId, WheelHandler<Message>>,
    active_drag: Option<ActiveDrag>,
    hover_id: Option<NodeId>,
    /// 最近一次拖拽控件上的按下记录，用于识别双击。
    last_press: Option<(f64, NodeId, &'static str, f32, f32)>,
    /// 双击判定时间窗口（毫秒）。
    double_click_ms: u64,
    input_handlers: HashMap<usize, InputHandler<Message>>,
    inputs: Vec<InputSlot>,
    input_nodes: Vec<NodeId>,
    focus: Option<usize>,
    /// 光标闪烁状态；每次输入或焦点/选区变化都重新从可见相位开始。
    caret_on: bool,
    caret_elapsed_ms: f32,
    caret_focus: Option<usize>,
    width: f32,
    height: f32,
    /// 是否已经完成第一次 view 构建；之后复用同一个 UiRoot/NodeId arena。
    has_view: bool,
    /// 等待宿主消费的脏区域；None 表示没有待重绘内容。
    pending_dirty_rect: Option<Rect>,
    pending_full_repaint: bool,
    /// Keyed selector bindings used by the opt-in fine-grained update path.
    bindings: Vec<(BindingId, Box<dyn reactive::BindingOps<State>>)>,
    next_binding: BindingId,
    reactive_mode: bool,
}

impl<State, Message> Program<State, Message>
where
    State: 'static,
    Message: 'static,
{
    /// 以默认逻辑尺寸创建程序。
    pub fn new(
        state: State,
        update: impl FnMut(&mut State, Message) + 'static,
        view: impl Fn(&State) -> Element<Message> + 'static,
    ) -> Self {
        Self::new_sized(DEFAULT_WIDTH, DEFAULT_HEIGHT, state, update, view)
    }

    /// 指定初始逻辑尺寸创建程序。
    pub fn new_sized(
        width: f32,
        height: f32,
        state: State,
        update: impl FnMut(&mut State, Message) + 'static,
        view: impl Fn(&State) -> Element<Message> + 'static,
    ) -> Self {
        let width = width.max(1.0);
        let height = height.max(1.0);
        let mut program = Self {
            state,
            update: Box::new(update),
            view: Box::new(view),
            root: UiRoot::new(width, height),
            clicks: HashMap::new(),
            drags: HashMap::new(),
            hovers: HashMap::new(),
            wheels: HashMap::new(),
            active_drag: None,
            hover_id: None,
            last_press: None,
            double_click_ms: 500,
            input_handlers: HashMap::new(),
            inputs: Vec::new(),
            input_nodes: Vec::new(),
            focus: None,
            caret_on: true,
            caret_elapsed_ms: 0.0,
            caret_focus: None,
            width,
            height,
            has_view: false,
            pending_dirty_rect: None,
            pending_full_repaint: false,
            bindings: Vec::new(),
            next_binding: 0,
            reactive_mode: false,
        };
        program.rebuild();
        program
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }

    /// 当前 Flex 组件树与样式。
    pub fn root(&self) -> &UiRoot {
        &self.root
    }

    pub fn root_mut(&mut self) -> &mut UiRoot {
        &mut self.root
    }

    /// 根节点 id（固定为 Flex 树的 0）。
    pub fn root_id(&self) -> NodeId {
        0
    }

    fn note_repaint(&mut self, rect: Rect, full: bool) {
        if full {
            self.pending_full_repaint = true;
            self.pending_dirty_rect = None;
            return;
        }
        if self.pending_full_repaint {
            return;
        }
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        self.pending_dirty_rect = Some(match self.pending_dirty_rect {
            None => rect,
            Some(current) => {
                let x = current.x.min(rect.x);
                let y = current.y.min(rect.y);
                let right = (current.x + current.w).max(rect.x + rect.w);
                let bottom = (current.y + current.h).max(rect.y + rect.h);
                Rect::new(x, y, right - x, bottom - y)
            }
        });
    }

    /// Request a full repaint for backend switches, font registration, or other
    /// changes which are not represented by a single node rectangle.
    pub fn request_full_repaint(&mut self) {
        self.pending_full_repaint = true;
        self.pending_dirty_rect = None;
    }

    /// Take the next repaint region in logical coordinates. `None` means that
    /// no repaint is needed; a full-viewport rectangle means a full present.
    pub fn take_repaint_region(&mut self) -> Option<Rect> {
        if self.pending_full_repaint {
            self.pending_full_repaint = false;
            self.pending_dirty_rect = None;
            return Some(self.root.tree.local_rect(self.root_id()));
        }
        self.pending_dirty_rect.take()
    }

    /// Register a selector bound to a keyed element. The callback receives the
    /// retained UiRoot, the matched NodeId, and the selected value.
    ///
    /// Bindings are polled after state updates when reactive mode is enabled;
    /// unchanged `PartialEq` values do not invalidate the node.
    pub fn bind<T, F, A>(
        &mut self,
        key: impl Into<String>,
        selector: F,
        apply: A,
    ) -> BindingId
    where
        T: PartialEq + Clone + 'static,
        F: Fn(&State) -> T + 'static,
        A: Fn(&mut UiRoot, NodeId, &T) + 'static,
    {
        let id = self.next_binding;
        self.next_binding += 1;
        let binding = reactive::SelectorBinding::new(
            key,
            &self.state,
            Selector::new(selector),
            apply,
        );
        self.bindings.push((id, Box::new(binding)));
        self.poll_bindings();
        id
    }

    pub fn unbind(&mut self, id: BindingId) -> bool {
        let old_len = self.bindings.len();
        self.bindings.retain(|(binding_id, _)| *binding_id != id);
        old_len != self.bindings.len()
    }

    /// Enable the fine-grained path: after a message, registered selectors
    /// update their keyed nodes instead of executing `view` again. Views with
    /// unbound dynamic content should keep reactive mode disabled or call
    /// [`Program::rebuild`] explicitly after such updates.
    pub fn enable_reactive(&mut self) {
        self.reactive_mode = true;
    }

    pub fn disable_reactive(&mut self) {
        self.reactive_mode = false;
        self.rebuild();
    }

    pub fn reactive_mode(&self) -> bool {
        self.reactive_mode
    }

    fn poll_bindings(&mut self) {
        let mut changed = Vec::new();
        {
            let state = &self.state;
            let root = &mut self.root;
            for (_, binding) in &mut self.bindings {
                if let Some(id) = binding.poll(state, root) {
                    changed.push(id);
                }
            }
        }
        if changed.is_empty() {
            return;
        }
        self.root.validate();
        for id in changed {
            if self.root.tree.is_alive(id) {
                let rect = self.root.tree.local_rect(id);
                self.note_repaint(rect, false);
            }
        }
    }

    fn dispatch_message(&mut self, message: Message) {
        (self.update)(&mut self.state, message);
        if self.reactive_mode && !self.bindings.is_empty() {
            self.poll_bindings();
        } else {
            self.rebuild();
        }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// 直接向程序投递一条消息并重建视图。
    pub fn send(&mut self, message: Message) {
        self.dispatch_message(message);
    }

    // ------------------------------------------------------------------
    // 文本输入 / 焦点 / 光标 / 选区
    // ------------------------------------------------------------------

    const CARET_BLINK_INTERVAL_MS: f32 = 400.0;

    fn reset_caret_blink(&mut self) {
        self.caret_on = true;
        self.caret_elapsed_ms = 0.0;
        self.caret_focus = self.focus;
    }

    /// 推进光标闪烁相位。返回 true 时调用方应重绘；不重建整个视图，
    /// 避免每 400ms 重新执行应用的 view 函数。
    pub fn tick_caret(&mut self, dt_ms: f32) -> bool {
        if self.caret_focus != self.focus {
            self.reset_caret_blink();
        }
        let Some(idx) = self.focus else {
            self.caret_on = true;
            self.caret_elapsed_ms = 0.0;
            return false;
        };
        self.caret_elapsed_ms += dt_ms.max(0.0);
        let mut changed = false;
        while self.caret_elapsed_ms >= Self::CARET_BLINK_INTERVAL_MS {
            self.caret_elapsed_ms -= Self::CARET_BLINK_INTERVAL_MS;
            self.caret_on = !self.caret_on;
            changed = true;
        }
        if changed {
            if let Some(&id) = self.input_nodes.get(idx) {
                {
                    let node = self.root.tree.node_mut(id);
                    node.style_overrides.insert(
                        "input_caret_visible".into(),
                        StyleValue::Bool(self.caret_on),
                    );
                    node.dirty.insert(crate::core::DirtyFlags::DISPLAY_LIST);
                }
                let rect = self.root.tree.local_rect(id);
                self.note_repaint(rect, false);
            }
        }
        changed
    }

    /// 当前获得键盘焦点的输入框序号（按输入框在树中的先后顺序，从 0 开始）。
    pub fn focused_input(&self) -> Option<usize> {
        self.focus
    }

    /// 文本输入框数量。
    pub fn input_count(&self) -> usize {
        self.inputs.len()
    }

    /// 读取第 index 个输入框的当前文本。
    pub fn input_text(&self, index: usize) -> Option<&str> {
        self.inputs.get(index).map(|s| s.text.as_str())
    }

    /// 当前焦点输入框是否多行。
    pub fn focused_multiline(&self) -> Option<bool> {
        self.focus.and_then(|i| self.inputs.get(i)).map(|s| s.kind.multiline())
    }

    /// 读取当前焦点输入框的文本。
    pub fn focused_text(&self) -> Option<&str> {
        self.focus.and_then(|i| self.inputs.get(i)).map(|s| s.text.as_str())
    }

    /// 当前焦点输入框的光标与选区（char 索引：(anchor, caret)）。
    pub fn focused_selection(&self) -> Option<(usize, usize)> {
        self.focus
            .and_then(|i| self.inputs.get(i))
            .map(|s| (s.anchor.min(s.caret), s.anchor.max(s.caret)))
    }

    /// 设为焦点输入框并把光标移动到末尾；返回焦点是否变化或需要重绘。
    pub fn focus_input(&mut self, index: usize) -> bool {
        if index >= self.inputs.len() {
            return false;
        }
        let changed = self.focus != Some(index);
        self.focus = Some(index);
        let len = char_len(&self.inputs[index].text);
        self.inputs[index].set_caret(len, false);
        self.reset_caret_blink();
        self.rebuild();
        changed
    }

    /// 取消输入焦点（相当于点击画布空白处）。
    pub fn blur_input(&mut self) -> bool {
        if self.focus.take().is_some() {
            self.reset_caret_blink();
            self.rebuild();
            true
        } else {
            false
        }
    }

    fn editable_ancestor(&self, hit: NodeId) -> Option<usize> {
        let mut cur = Some(hit);
        while let Some(id) = cur {
            if let Some(idx) = self.input_nodes.iter().position(|n| *n == id) {
                return Some(idx);
            }
            cur = self.root.tree.node(id).parent;
        }
        None
    }

    /// 把点击落到输入框上：切换焦点并按真实字形布局定位光标。
    fn note_pointer_focus(&mut self, hit: NodeId, x: f32, y: f32) -> bool {
        let target = self.editable_ancestor(hit);
        match target {
            Some(idx) => {
                self.focus = Some(idx);
                self.reset_caret_blink();
                let node_id = self.input_nodes[idx];
                let rect = self.root.tree.local_rect(node_id);
                let node = self.root.tree.node(node_id).clone();
                let caret = input_caret_for_point(&node, rect.w, rect.h, x - rect.x, y - rect.y);
                if self.inputs[idx].caret != caret || self.inputs[idx].anchor != caret {
                    self.inputs[idx].set_caret(caret, false);
                }
                // 即使光标没有移动，点击也会重新显示被闪烁隐藏的光标。
                true
            }
            None => {
                if self.focus.take().is_some() {
                    self.reset_caret_blink();
                    true
                } else {
                    false
                }
            }
        }
    }

    /// 向当前焦点输入框插入文本（键入、粘贴、输入法上屏）。
    pub fn insert_text(&mut self, text: &str) -> bool {
        let Some(idx) = self.focus else { return false };
        if idx >= self.inputs.len() {
            self.focus = None;
            return false;
        }
        if !self.inputs[idx].insert(text) {
            return false;
        }
        self.after_text_change(idx, true);
        true
    }

    /// 浏览器/宿主直接同步整个焦点输入框的文本与选区（char 索引），用于 textarea 代理输入。
    pub fn set_focused_text(&mut self, text: &str, caret: usize, anchor: usize) -> bool {
        let Some(idx) = self.focus else { return false };
        if idx >= self.inputs.len() {
            self.focus = None;
            return false;
        }
        let normalized: String = if self.inputs[idx].kind.multiline() {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.chars().filter(|c| *c != '\r' && *c != '\n').collect()
        };
        let len = char_len(&normalized);
        let caret = caret.min(len);
        let anchor = anchor.min(len);
        let slot = &mut self.inputs[idx];
        let text_changed = slot.text != normalized;
        if !text_changed && slot.caret == caret && slot.anchor == anchor {
            return false;
        }
        slot.text = normalized;
        slot.caret = caret;
        slot.anchor = anchor;
        self.after_text_change(idx, text_changed);
        true
    }

    /// 处理非文本按键（方向键、退格、回车、Tab 切换焦点等）。
    pub fn text_key(&mut self, key: TextKey, shift: bool, ctrl: bool) -> bool {
        if key == TextKey::Tab {
            if self.inputs.is_empty() {
                return false;
            }
            let n = self.inputs.len();
            let next = match self.focus {
                Some(i) if shift => (i + n - 1) % n,
                Some(i) => (i + 1) % n,
                None => 0,
            };
            self.focus = Some(next);
            let len = char_len(&self.inputs[next].text);
            self.inputs[next].set_caret(len, false);
            self.reset_caret_blink();
            self.rebuild();
            return true;
        }
        let Some(idx) = self.focus else { return false };
        if idx >= self.inputs.len() {
            self.focus = None;
            return false;
        }
        if key == TextKey::Escape {
            self.focus = None;
            self.reset_caret_blink();
            self.rebuild();
            return true;
        }
        let multiline = self.inputs[idx].kind.multiline();
        let before_text = self.inputs[idx].text.clone();
        let changed = match key {
            TextKey::Backspace => self.inputs[idx].backspace(),
            TextKey::Delete => self.inputs[idx].delete(),
            TextKey::Enter => {
                if multiline {
                    self.inputs[idx].insert("\n")
                } else {
                    false
                }
            }
            TextKey::SelectAll => self.inputs[idx].select_all(),
            TextKey::Left | TextKey::Right | TextKey::Up | TextKey::Down | TextKey::Home
            | TextKey::End => self.inputs[idx].move_caret(key, shift, ctrl),
            TextKey::Tab | TextKey::Escape => unreachable!(),
        };
        if changed {
            let text_changed = self.inputs[idx].text != before_text;
            self.after_text_change(idx, text_changed);
        }
        changed
    }

    /// 当前焦点输入框中选中的文本（用于复制/剪切）。
    pub fn selection_text(&self) -> Option<String> {
        self.focus.and_then(|i| self.inputs.get(i)).and_then(|s| s.selected_text())
    }

    /// 全选当前焦点输入框文本。
    pub fn select_all(&mut self) -> bool {
        let Some(idx) = self.focus else { return false };
        if idx >= self.inputs.len() {
            return false;
        }
        if !self.inputs[idx].select_all() {
            return false;
        }
        self.reset_caret_blink();
        self.after_text_change(idx, false);
        true
    }

    /// 剪切当前选中的文本（返回被剪切的内容并更新输入框）。
    pub fn cut_selection(&mut self) -> Option<String> {
        let idx = self.focus?;
        let cut = self.inputs.get(idx)?.selected_text()?;
        self.inputs[idx].delete_selection()?;
        self.after_text_change(idx, true);
        Some(cut)
    }

    fn after_text_change(&mut self, idx: usize, text_changed: bool) {
        self.reset_caret_blink();
        if text_changed {
            let msg = self.input_handlers.get(&idx).map(|h| h(&self.inputs[idx].text));
            if let Some(message) = msg {
                self.dispatch_message(message);
                return;
            }
        }
        self.rebuild();
    }

    // ------------------------------------------------------------------
    // 指针事件：按下 / 拖动 / 抬起
    // ------------------------------------------------------------------

    /// 设置双击判定的时间窗口（毫秒）。
    pub fn set_double_click_ms(&mut self, ms: u64) {
        self.double_click_ms = ms.max(1);
    }

    /// 指针按下：命中的控件若注册了 on_drag_at，则开始拖拽并立即发送消息。
    pub fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        let Some(hit) = self.root.tree.hit_test(0, x, y) else { return false };
        let mut cur = Some(hit);
        while let Some(id) = cur {
            if self.drags.contains_key(&id) {
                let class_name = self.root.tree.node(id).class_name;
                let now = clock_millis();
                let is_double = self.last_press.is_some_and(|(t, pid, pc, px, py)| {
                    pid == id
                        && pc == class_name
                        && now - t <= self.double_click_ms as f64
                        && (x - px).abs() <= 6.0
                        && (y - py).abs() <= 6.0
                });
                // 双击后清空记录，下一次按下重新按 Start 处理。
                self.last_press = if is_double {
                    None
                } else {
                    Some((now, id, class_name, x, y))
                };
                let phase = if is_double { DragPhase::DoubleClick } else { DragPhase::Start };
                self.active_drag = Some(ActiveDrag { id, class_name });
                let rect = self.root.tree.local_rect(id);
                let msg = self.drags.get(&id).map(|h| h(phase, x - rect.x, y - rect.y));
                if let Some(message) = msg {
                    self.dispatch_message(message);
                }
                return true;
            }
            cur = self.root.tree.node(id).parent;
        }
        false
    }

    /// 指针移动：如果正在拖拽，持续把本地坐标映射为消息；否则派发悬停/离开消息。
    /// 返回是否触发重绘。
    pub fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        if let Some(drag) = self.active_drag {
            let valid = self.drags.contains_key(&drag.id)
                && self.root.tree.ids().contains(&drag.id)
                && self.root.tree.node(drag.id).class_name == drag.class_name;
            if !valid {
                self.active_drag = None;
                return self.pointer_hover_move(x, y);
            }
            let rect = self.root.tree.local_rect(drag.id);
            let msg = self
                .drags
                .get(&drag.id)
                .map(|h| h(DragPhase::Move, x - rect.x, y - rect.y));
            if let Some(message) = msg {
                self.dispatch_message(message);
                return true;
            }
            return false;
        }
        self.pointer_hover_move(x, y)
    }

    fn pointer_hover_move(&mut self, x: f32, y: f32) -> bool {
        let hit = self.root.tree.hit_test(0, x, y);
        let mut target = None;
        let mut cur = hit;
        while let Some(id) = cur {
            if self.hovers.contains_key(&id) {
                target = Some(id);
                break;
            }
            cur = self.root.tree.node(id).parent;
        }

        let previous = self.hover_id.take();
        let mut changed = false;
        if previous != target {
            if let Some(id) = previous.filter(|id| self.root.tree.ids().contains(id)) {
                let rect = self.root.tree.local_rect(id);
                let msg = self
                    .hovers
                    .get(&id)
                    .map(|h| h(HoverPhase::Leave, x - rect.x, y - rect.y));
                if let Some(message) = msg {
                    (self.update)(&mut self.state, message);
                    changed = true;
                }
            }
        }
        if let Some(id) = target {
            self.hover_id = Some(id);
            let rect = self.root.tree.local_rect(id);
            let msg = self
                .hovers
                .get(&id)
                .map(|h| h(HoverPhase::Move, x - rect.x, y - rect.y));
            if let Some(message) = msg {
                (self.update)(&mut self.state, message);
                changed = true;
            }
        }
        if changed {
            if self.reactive_mode && !self.bindings.is_empty() {
                self.poll_bindings();
            } else {
                self.rebuild();
            }
            true
        } else {
            false
        }
    }

    /// 指针离开当前控件/视口；拖拽期间不把离开事件误当作拖拽移动。
    pub fn pointer_leave(&mut self) -> bool {
        if self.active_drag.is_some() {
            return false;
        }
        self.pointer_hover_move(-1.0, -1.0)
    }

    /// 派发鼠标滚轮。`delta` 为滚轮行数，正值向下滚动；从命中节点向父节点
    /// 冒泡，第一个 `on_wheel` 处理器接收事件并生成消息。返回是否消费事件。
    pub fn wheel(&mut self, x: f32, y: f32, delta: f32) -> bool {
        if !delta.is_finite() || delta == 0.0 {
            return false;
        }
        let Some(hit) = self.root.tree.hit_test(0, x, y) else { return false };
        let mut cur = Some(hit);
        while let Some(id) = cur {
            if self.wheels.contains_key(&id) {
                let rect = self.root.tree.local_rect(id);
                let msg = self
                    .wheels
                    .get(&id)
                    .map(|handler| handler(delta, x - rect.x, y - rect.y));
                if let Some(message) = msg {
                    self.dispatch_message(message);
                    return true;
                }
            }
            cur = self.root.tree.node(id).parent;
        }
        false
    }

    /// 处理一次指针抬起；命中带消息的控件时触发 `update` + 重建并返回 `true`。
    /// 若正在拖拽（按下时命中了 on_drag_at 控件），抬起只结束拖拽，不再触发点击消息。
    pub fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        self.pointer_up_with_modifiers(x, y, false, false)
    }

    /// 处理一次指针抬起，并把 Shift/Ctrl 传给支持修饰键的点击处理器。
    pub fn pointer_up_with_modifiers(&mut self, x: f32, y: f32, shift: bool, ctrl: bool) -> bool {
        if let Some(drag) = self.active_drag.take() {
            let valid = self.drags.contains_key(&drag.id)
                && self.root.tree.ids().contains(&drag.id)
                && self.root.tree.node(drag.id).class_name == drag.class_name;
            if valid {
                let rect = self.root.tree.local_rect(drag.id);
                let msg = self
                    .drags
                    .get(&drag.id)
                    .map(|h| h(DragPhase::End, x - rect.x, y - rect.y));
                if let Some(message) = msg {
                    self.dispatch_message(message);
                }
            }
            return true;
        }
        let hit = self.root.pointer_up_with_modifiers(x, y, shift, ctrl);
        let focus_changed = match hit {
            Some(h) => self.note_pointer_focus(h, x, y),
            None => {
                if self.focus.take().is_some() {
                    self.reset_caret_blink();
                    true
                } else {
                    false
                }
            }
        };
        if let Some(hit) = hit {
            // 事件冒泡：从命中节点向父节点查找最近的消息处理器。
            let mut cur = Some(hit);
            while let Some(id) = cur {
                let has_handler = self.clicks.contains_key(&id);
                if has_handler && self.clicks.get(&id).is_some_and(|h| h.ready(&self.root, id)) {
                    if let Some(handler) = self.clicks.remove(&id) {
                        let rect = self.root.tree.local_rect(id);
                        if let Some(message) = handler.resolve(&self.root, id, x - rect.x, y - rect.y, shift, ctrl) {
                            self.dispatch_message(message);
                            return true;
                        }
                    }
                }
                cur = self.root.tree.node(id).parent;
            }
        }
        if focus_changed {
            self.rebuild();
            return true;
        }
        false
    }

    /// 调整逻辑视口尺寸；保留状态并重新执行 `view` 与布局。
    pub fn resize(&mut self, width: f32, height: f32) {
        let width = width.max(1.0);
        let height = height.max(1.0);
        if (self.width - width).abs() > f32::EPSILON || (self.height - height).abs() > f32::EPSILON {
            self.width = width;
            self.height = height;
            self.rebuild();
        }
    }

    /// 重新执行 `view` 并将声明树与保留树做 keyed reconciliation。
    /// 第一次构建仍创建根；之后复用 UiRoot、NodeId 和可原地更新的 Component。
    pub fn rebuild(&mut self) {
        let element = (self.view)(&self.state);
        let (mut fresh_root, mut handlers) = build_ui(element, self.width, self.height);
        let old_root = std::mem::replace(
            &mut self.root,
            UiRoot::new(self.width, self.height),
        );

        let mut root = if self.has_view {
            let mut retained = old_root;
            let unchanged = retained.size == fresh_root.size
                && retained.tree.node(0).declaration_hash
                    == fresh_root.tree.node(0).declaration_hash
                && retained.tree.ids().into_iter().all(|id| retained.tree.node(id).dirty.is_empty());
            if unchanged && reconcile::remap_equivalent(&retained, &fresh_root, &mut handlers) {
                // The declaration is identical and there is no pending component
                // invalidation. Keep all layout/drawing caches and only refresh
                // the event closures from the fresh declaration.
                retained
            } else {
                fresh_root.validate();
                let outcome = reconcile::reconcile(&mut retained, &mut fresh_root, &mut handlers);
                retained.validate();
                if outcome.full_repaint {
                    self.request_full_repaint();
                } else if let Some(rect) = outcome.dirty_rect {
                    self.note_repaint(rect, false);
                }
                for id in outcome.changed_ids {
                    if retained.tree.is_alive(id) {
                        let rect = retained.tree.local_rect(id);
                        self.note_repaint(rect, false);
                    }
                }
                retained
            }
        } else {
            self.has_view = true;
            fresh_root.validate();
            self.request_full_repaint();
            fresh_root
        };

        self.drags = std::mem::take(&mut handlers.drags);
        self.clicks = std::mem::take(&mut handlers.clicks);
        self.hovers = std::mem::take(&mut handlers.hovers);
        self.wheels = std::mem::take(&mut handlers.wheels);
        let editable: Vec<NodeId> = root
            .tree
            .ids()
            .into_iter()
            .filter(|id| input_kind_of(root.tree.node(*id).class_name).is_some())
            .collect();
        let fresh_slots: Vec<InputSlot> = editable
            .iter()
            .filter_map(|id| {
                let (kind, prompt, text, password) = read_input_info(&root, *id)?;
                Some(InputSlot::new(kind, prompt, text, password))
            })
            .collect();
        let same = fresh_slots.len() == self.inputs.len() && editable.len() == fresh_slots.len()
            && fresh_slots.iter().zip(self.inputs.iter()).all(|(f, old)| {
                f.kind == old.kind
                    && f.prompt == old.prompt
                    && (f.baseline == old.baseline || f.baseline == old.text)
            });
        if same {
            for (f, old) in fresh_slots.into_iter().zip(self.inputs.iter_mut()) {
                old.baseline = f.baseline;
                old.password = f.password;
                old.kind = f.kind;
                old.clamp();
            }
        } else {
            self.inputs = fresh_slots;
            self.focus = None;
        }
        if let Some(f) = self.focus {
            if f >= self.inputs.len() {
                self.focus = None;
            }
        }
        self.input_nodes = editable;
        self.input_handlers.clear();
        for (i, id) in self.input_nodes.iter().enumerate() {
            if let Some(h) = handlers.inputs.remove(id) {
                self.input_handlers.insert(i, h);
            }
        }
        let mut input_changed = false;
        let mut input_rects = Vec::new();
        for (i, id) in self.input_nodes.iter().enumerate() {
            if let Some(slot) = self.inputs.get(i) {
                if apply_input_state(&mut root, *id, slot, self.focus == Some(i), self.caret_on) {
                    input_changed = true;
                    input_rects.push(root.tree.local_rect(*id));
                }
            }
        }
        if input_changed {
            root.validate();
            for id in &self.input_nodes {
                input_rects.push(root.tree.local_rect(*id));
            }
        }
        for rect in input_rects {
            self.note_repaint(rect, false);
        }
        self.root = root;
        if self.hover_id.is_some_and(|id| {
            !self.hovers.contains_key(&id) || !self.root.tree.ids().contains(&id)
        }) {
            self.hover_id = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::EventKind;
    use crate::mx::Button as MxButton;

    fn find_node<State: 'static, Message: 'static>(
        program: &Program<State, Message>,
        class_name: &str,
    ) -> Vec<NodeId> {
        program
            .root()
            .tree
            .ids()
            .into_iter()
            .filter(|id| program.root().tree.node(*id).class_name == class_name)
            .collect()
    }

    fn center<State: 'static, Message: 'static>(
        program: &Program<State, Message>,
        id: NodeId,
    ) -> (f32, f32) {
        let r = program.root().tree.local_rect(id);
        (r.x + r.w * 0.5, r.y + r.h * 0.5)
    }

    #[test]
    fn program_dispatches_typed_message_and_rebuilds() {
        #[derive(Default)]
        struct State {
            count: i32,
        }
        enum Msg {
            Inc,
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Inc => s.count += 1,
            }
        }
        fn view(s: &State) -> Element<Msg> {
            column![
                text("Hello World")
                    .font_size(24.0)
                    .width(Length::Fill)
                    .max_width(360.0)
                    .height(36.0),
                button(format!("点击计数: {}", s.count))
                    .font_size(14.0)
                    .width(Length::Fill)
                    .max_width(260.0)
                    .height(34.0)
                    .on_press(Msg::Inc),
                text(format!("点击次数: {}", s.count))
                    .font_size(13.0)
                    .width(Length::Fill)
                    .max_width(320.0)
                    .height(24.0),
            ]
            .padding(24.0)
            .spacing(6.0)
            .align_x(Align::Center)
            .align_y(Align::Center)
            .background(rgb(245, 247, 250))
        }

        let mut p = Program::new_sized(600.0, 400.0, State::default(), update, view);
        let buttons = find_node(&p, "mx.controls.Button");
        assert_eq!(buttons.len(), 1);
        let btn = buttons[0];
        let n = p.root().tree.node(btn);
        assert_eq!(n.actual.w, 260.0);
        assert_eq!(n.actual.h, 34.0);
        // 垂直居中：内容总高 36 + 6 + 34 + 6 + 24 = 106，容器高 400，padding 24。
        // 内容在 padding 内居中，x 方向按钮 260 居中于 600 => x=170。
        assert!((n.pos.0 - 170.0).abs() < 0.01, "x={}", n.pos.0);
        let root_node = p.root().tree.node(0);
        assert_eq!(root_node.background_color, Some(rgb(245, 247, 250)));

        let (cx, cy) = center(&p, btn);
        assert!(p.pointer_up(cx, cy));
        assert_eq!(p.state().count, 1);
        let label = &p.root().tree.node(btn).text;
        assert_eq!(label, "点击计数: 1");

        // 新树重新生成，再次命中仍然生效。
        let btn2 = find_node(&p, "mx.controls.Button")[0];
        let (cx2, cy2) = center(&p, btn2);
        assert!(p.pointer_up(cx2, cy2));
        assert_eq!(p.state().count, 2);
        assert_eq!(p.root().tree.node(btn2).text, "点击计数: 2");

        // 点击空白区域不发送消息。
        assert!(!p.pointer_up(5.0, 5.0));
        assert_eq!(p.state().count, 2);
    }

    #[test]
    fn program_dispatches_wheel_with_bubbling_and_local_coordinates() {
        #[derive(Default)]
        struct State {
            child_event: Option<(f32, f32, f32)>,
            parent_event: Option<(f32, f32, f32)>,
        }
        enum Msg {
            Child(f32, f32, f32),
            Parent(f32, f32, f32),
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Child(delta, x, y) => s.child_event = Some((delta, x, y)),
                Msg::Parent(delta, x, y) => s.parent_event = Some((delta, x, y)),
            }
        }
        fn view(_: &State) -> Element<Msg> {
            column![
                button("child")
                    .size(120.0, 40.0)
                    .on_wheel(|delta, x, y| Msg::Child(delta, x, y)),
                button("bubbles").size(120.0, 40.0),
            ]
            .on_wheel(|delta, x, y| Msg::Parent(delta, x, y))
        }

        let mut p = Program::new_sized(400.0, 300.0, State::default(), update, view);
        let buttons = find_node(&p, "mx.controls.Button");
        assert_eq!(buttons.len(), 2);
        let r = p.root().tree.local_rect(buttons[0]);
        assert!(p.wheel(r.x + r.w * 0.5, r.y + r.h * 0.5, 2.0));
        let (delta, x, y) = p.state().child_event.expect("child wheel handler");
        assert_eq!(delta, 2.0);
        assert!((x - r.w * 0.5).abs() < 0.01);
        assert!((y - r.h * 0.5).abs() < 0.01);
        assert!(p.state().parent_event.is_none(), "child must consume the event");

        // 第二个按钮没有 wheel 处理器，事件继续冒泡到父容器。
        let buttons = find_node(&p, "mx.controls.Button");
        let r = p.root().tree.local_rect(buttons[1]);
        assert!(p.wheel(r.x + r.w * 0.5, r.y + r.h * 0.5, -1.0));
        assert_eq!(p.state().parent_event.map(|event| event.0), Some(-1.0));
        assert!(!p.wheel(r.x, r.y, 0.0), "zero delta is not an event");
    }

    #[test]
    fn fill_and_max_width_adapt_to_resize() {
        #[derive(Default)]
        struct State;
        enum Msg {}
        fn update(_: &mut State, _: Msg) {}
        fn view(_: &State) -> Element<Msg> {
            column![button("Go").width(Length::Fill).max_width(260.0).height(34.0)]
                .padding(24.0)
        }
        let mut p = Program::new_sized(800.0, 400.0, State, update, view);
        let btn = find_node(&p, "mx.controls.Button")[0];
        assert_eq!(p.root().tree.node(btn).actual.w, 260.0);
        // 视口小于 24*2+260 后按钮跟随父容器可用宽度收缩。
        p.resize(200.0, 400.0);
        let btn = find_node(&p, "mx.controls.Button")[0];
        assert_eq!(p.root().tree.node(btn).actual.w, 152.0);
        p.resize(320.0, 400.0);
        let btn = find_node(&p, "mx.controls.Button")[0];
        assert_eq!(p.root().tree.node(btn).actual.w, 260.0);
    }

    #[test]
    fn row_alignment_and_closure_messages_work() {
        #[derive(Default)]
        struct State {
            label: String,
        }
        enum Msg {
            Pick(&'static str),
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Pick(v) => s.label = v.to_string(),
            }
        }
        fn view(s: &State) -> Element<Msg> {
            column![
                row![
                    button("A").size(80.0, 30.0).on_press(Msg::Pick("A")),
                    button("B").size(80.0, 30.0).on_press(Msg::Pick("B")),
                ]
                .width(Length::Fill)
                .height(60.0)
                .spacing(10.0)
                .align_x(Align::Center)
                .align_y(Align::Center),
                text(format!("选择: {}", s.label)).height(20.0),
            ]
            .padding(10.0)
            .width(Length::Fill)
            .height(Length::Fill)
        }
        let mut p = Program::new_sized(400.0, 300.0, State::default(), update, view);
        let buttons = find_node(&p, "mx.controls.Button");
        assert_eq!(buttons.len(), 2);
        // row 占满宽 380，两个按钮总宽 80+10+80=170，水平居中 => 行内相对 x=(380-170)/2=105。
        let a = p.root().tree.node(buttons[0]);
        assert!((a.pos.0 - 105.0).abs() < 0.01, "x={}", a.pos.0);
        // 垂直居中于高 60 => 行内相对 y=(60-30)/2=15。
        assert!((a.pos.1 - 15.0).abs() < 0.01, "y={}", a.pos.1);
        let (bx, by) = center(&p, buttons[1]);
        assert!(p.pointer_up(bx, by));
        assert_eq!(p.state().label, "B");
        assert_eq!(p.root().tree.node(buttons[1]).text, "B");
    }

    #[test]
    fn widgets_and_custom_component_mount() {
        #[derive(Default)]
        struct State {
            checked: bool,
        }
        #[derive(Clone, Copy)]
        enum Msg {
            Toggle,
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Toggle => s.checked = !s.checked,
            }
        }
        fn view(s: &State) -> Element<Msg> {
            column![
                checkbox("同意").checked(s.checked).on_press(Msg::Toggle),
                radio("选项").selected(true),
                text_input("请输入").value("abc"),
                text_area("备注"),
                space().height(4.0),
                panel("标题", vec![text("内容").height(18.0)]).width(Length::Fill).height(120.0),
                custom(MxButton::new("自定义").click_action("x")),
            ]
            .padding(12.0)
            .spacing(4.0)
            .width(Length::Fill)
        }
        let mut p = Program::new_sized(400.0, 400.0, State::default(), update, view);
        assert_eq!(find_node(&p, "mx.controls.CheckBox").len(), 1);
        assert_eq!(find_node(&p, "mx.controls.RadioButton").len(), 1);
        assert_eq!(find_node(&p, "mx.controls.TextInput").len(), 1);
        assert_eq!(find_node(&p, "mx.controls.TextArea").len(), 1);
        assert_eq!(find_node(&p, "mx.controls.Spacer").len(), 1);
        assert_eq!(find_node(&p, "mx.containers.Panel").len(), 1);
        // 原生 Button + 自定义 Button 各一个。
        assert_eq!(find_node(&p, "mx.controls.Button").len(), 1);
        assert_eq!(p.root().tree.node(p.root_id()).background_color, None);

        let cb = find_node(&p, "mx.controls.CheckBox")[0];
        let (cx, cy) = center(&p, cb);
        // CheckBox 节点自身可点击（buttonMode）。
        assert!(p.pointer_up(cx, cy));
        assert!(p.state().checked);
        let cb = find_node(&p, "mx.controls.CheckBox")[0];
        let comp = p.root().component(cb).unwrap().as_any().unwrap();
        let cb_comp = comp.downcast_ref::<CheckBox>().unwrap();
        assert!(cb_comp.selected);
        assert_eq!(p.root().tree.node(cb).text, "同意");
    }

    #[test]
    fn send_and_resize_preserve_state() {
        #[derive(Default)]
        struct State {
            n: i32,
        }
        enum Msg {
            Add(i32),
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Add(v) => s.n += v,
            }
        }
        fn view(s: &State) -> Element<Msg> {
            column![text(format!("n={}", s.n)).width(Length::Fill).height(20.0).on_press(Msg::Add(1))]
                .width(Length::Fill)
                .height(Length::Fill)
        }
        let mut p = Program::new_sized(300.0, 200.0, State::default(), update, view);
        p.send(Msg::Add(5));
        assert_eq!(p.state().n, 5);
        p.resize(640.0, 480.0);
        assert_eq!(p.state().n, 5);
        assert_eq!(find_node(&p, "mx.controls.Label")[0], p.root_id() + 1);
        let lbl = find_node(&p, "mx.controls.Label")[0];
        assert_eq!(p.root().tree.node(lbl).actual.w, 640.0);
        // 点击 Label 触发闭包消息。
        let (x, y) = center(&p, lbl);
        assert!(p.pointer_up(x, y));
        assert_eq!(p.state().n, 6);
    }

    #[test]
    fn container_root_non_layout_wraps_application() {
        enum Msg {}
        fn update(_: &mut (), _: Msg) {}
        fn view(_: &()) -> Element<Msg> {
            button("Solo").on_press_with(|| unreachable!()).size(100.0, 40.0)
        }
        let p = Program::new_sized(300.0, 200.0, (), update, view);
        let root = p.root().tree.node(0);
        assert_eq!(root.class_name, "mx.core.Application");
        let b = find_node(&p, "mx.controls.Button")[0];
        let n = p.root().tree.node(b);
        assert!((n.pos.0 - 100.0).abs() < 0.01);
        assert!((n.pos.1 - 80.0).abs() < 0.01);
    }

    #[test]
    fn event_bubbles_to_parent_handler() {
        #[derive(Default)]
        struct State {
            hits: i32,
        }
        enum Msg {
            Hit,
        }
        fn update(s: &mut State, _: Msg) {
            s.hits += 1;
        }
        fn view(s: &State) -> Element<Msg> {
            column![
                column![text(format!("hits={}", s.hits)).size(120.0, 30.0)]
                    .size(160.0, 60.0)
                    .on_press(Msg::Hit),
            ]
            .size(Length::Fill, Length::Fill)
        }
        let mut p = Program::new_sized(400.0, 300.0, State::default(), update, view);
        let lbl = find_node(&p, "mx.controls.Label")[0];
        let (x, y) = center(&p, lbl);
        assert!(p.pointer_up(x, y));
        assert_eq!(p.state().hits, 1);
        let _ = EventKind::Click;
    }

    #[test]
    fn selection_controls_emit_typed_indices() {
        #[derive(Default)]
        struct State {
            picks: Vec<(&'static str, usize)>,
        }
        enum Msg {
            Pick(&'static str, usize),
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Pick(k, i) => s.picks.push((k, i)),
            }
        }
        fn view(_: &State) -> Element<Msg> {
            column![
                list(["A", "B", "C"], None).height(66.0).on_select(|i| Msg::Pick("list", i)),
                toggle_button_bar(["One", "Two", "Three"], None)
                    .height(24.0)
                    .on_select(|i| Msg::Pick("bar", i)),
                combo_box(["X", "Y", "Z"], 0).height(24.0).on_select(|i| Msg::Pick("combo", i)),
                data_grid(["C1", "C2"], [["a", "b"], ["c", "d"]], None)
                    .height(66.0)
                    .on_select(|i| Msg::Pick("grid", i)),
            ]
            .padding(10.0)
            .spacing(4.0)
            .width(Length::Fill)
        }
        let mut p = Program::new_sized(400.0, 400.0, State::default(), update, view);

        // List 第 2 行。
        let lst = find_node(&p, "mx.controls.List")[0];
        let r = p.root().tree.local_rect(lst);
        assert!(p.pointer_up(r.x + 8.0, r.y + 22.0 * 1.5));

        // ToggleButtonBar 最右端 => 最后一项。
        let bar = find_node(&p, "mx.controls.ToggleButtonBar")[0];
        let r = p.root().tree.local_rect(bar);
        assert!(p.pointer_up(r.x + r.w - 1.0, r.y + r.h * 0.5));

        // ComboBox 点击循环到下一项。
        let combo = find_node(&p, "mx.controls.ComboBox")[0];
        let (cx, cy) = center(&p, combo);
        assert!(p.pointer_up(cx, cy));

        // DataGrid 带表头，点击第 2 个数据行。
        let grid = find_node(&p, "mx.controls.DataGrid")[0];
        let r = p.root().tree.local_rect(grid);
        assert!(p.pointer_up(r.x + 8.0, r.y + 22.0 * 2.5));

        assert_eq!(p.state().picks, vec![("list", 1), ("bar", 2), ("combo", 1), ("grid", 1)]);
    }

    #[test]
    fn numeric_stepper_and_color_picker_emit_values() {
        #[derive(Default)]
        struct State {
            value: f64,
            color: Color,
        }
        enum Msg {
            Step(f64),
            Pick(Color),
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Step(v) => s.value = v,
                Msg::Pick(c) => s.color = c,
            }
        }
        fn view(s: &State) -> Element<Msg> {
            column![
                numeric_stepper(s.value, 0.0, 10.0, 2.0).height(22.0).on_change(Msg::Step),
                color_picker(rgb(0, 0, 0)).height(22.0).on_color(Msg::Pick),
            ]
            .padding(10.0)
            .spacing(6.0)
        }
        let mut p = Program::new_sized(300.0, 200.0, State::default(), update, view);
        let stepper = find_node(&p, "mx.controls.NumericStepper")[0];
        let (x, y) = center(&p, stepper);
        assert!(p.pointer_up(x, y));
        assert_eq!(p.state().value, 2.0);
        // 步进条（右缘 15px）：上半区 +step，下半区 -step。
        let rect = p.root().tree.local_rect(stepper);
        assert!(p.pointer_up(rect.x + rect.w - 8.0, rect.y + 5.0));
        assert_eq!(p.state().value, 4.0, "up arrow should increase");
        assert!(p.pointer_up(rect.x + rect.w - 8.0, rect.y + rect.h - 5.0));
        assert_eq!(p.state().value, 2.0, "down arrow should decrease");

        let picker = find_node(&p, "mx.controls.ColorPicker")[0];
        let (x, y) = center(&p, picker);
        assert!(p.pointer_up(x, y));
        assert_eq!(p.state().color, crate::mx::controls::selection::COLOR_PICKER_PALETTE[1]);
    }

    #[test]
    fn extra_containers_mount_with_layout_roles() {
        enum Msg {}
        fn update(_: &mut (), _: Msg) {}
        fn view(_: &()) -> Element<Msg> {
            column![
                form(vec![form_item(
                    "名称",
                    vec![text_input("输入").width(Length::Fill)],
                )
                .width(Length::Fill)]),
                title_window("窗口", vec![text("内容").height(18.0)]).height(60.0),
                tile(2, vec![
                    button("1").size(40.0, 20.0),
                    button("2").size(40.0, 20.0),
                    button("3").size(40.0, 20.0),
                ])
                .spacing(8.0),
                canvas(vec![
                    text("定位").position(30.0, 12.0).size(50.0, 18.0),
                ])
                .size(120.0, 40.0),
                view_stack(1, vec![
                    text("第一页").height(20.0),
                    text("第二页").height(20.0),
                ])
                .size(120.0, 24.0),
                row![vruler().height(16.0), control_bar(vec![button("确定").size(50.0, 22.0)])]
                    .height(24.0),
            ]
            .padding(8.0)
            .width(Length::Fill)
        }
        let p = Program::new_sized(400.0, 400.0, (), update, view);
        for class in [
            "mx.containers.Form",
            "mx.containers.FormItem",
            "mx.containers.TitleWindow",
            "mx.containers.Tile",
            "mx.containers.Canvas",
            "mx.containers.ViewStack",
            "mx.containers.ControlBar",
            "mx.controls.VRule",
        ] {
            assert_eq!(find_node(&p, class).len(), 1, "missing {class}");
        }
        let placed = find_node(&p, "mx.controls.Label")
            .into_iter()
            .find(|id| p.root().tree.node(*id).text == "定位")
            .unwrap();
        let n = p.root().tree.node(placed);
        assert_eq!((n.pos.0, n.pos.1), (30.0, 12.0));

        let _stack = find_node(&p, "mx.containers.ViewStack")[0];
        let pages = find_node(&p, "mx.controls.Label")
            .into_iter()
            .filter(|id| {
                let t = &p.root().tree.node(*id).text;
                t == "第一页" || t == "第二页"
            })
            .collect::<Vec<_>>();
        assert_eq!(pages.len(), 2);
        assert!(!p.root().tree.node(pages[0]).visible);
        assert!(p.root().tree.node(pages[1]).visible);

        // Tile 的 spacing 生效：第 2 列 x = 40 + 8。
        let second = find_node(&p, "mx.controls.Button")
            .into_iter()
            .find(|id| p.root().tree.node(*id).text == "2")
            .unwrap();
        assert_eq!(p.root().tree.node(second).pos.0, 48.0);
    }

    #[test]
    fn program_drag_dispatch_and_text_input_binding() {
        struct State {
            drag_x: f32,
            value: String,
        }
        enum Msg {
            Drag(f32),
            Text(String),
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Drag(x) => s.drag_x = x,
                Msg::Text(t) => s.value = t,
            }
        }
        fn view(s: &State) -> Element<Msg> {
            column![
                text_input("Name").value(s.value.clone()).height(Length::Fixed(24.0)).on_input(|t| Msg::Text(t.to_string())),
                custom(crate::flexlib::controls::HSlider::new())
                    .width(Length::Fixed(260.0))
                    .height(Length::Fixed(26.0))
                    .on_drag_at(|x, _| Msg::Drag(x)),
                text(format!("x={:.0}", s.drag_x)).height(Length::Fixed(20.0)),
            ]
            .padding(12.0)
            .spacing(6.0)
        }
        let mut p = Program::new_sized(
            400.0,
            300.0,
            State { drag_x: -1.0, value: String::new() },
            update,
            view,
        );
        assert_eq!(p.input_count(), 1);
        let input = find_node(&p, "mx.controls.TextInput")[0];
        let (ix, iy) = center(&p, input);
        assert!(p.pointer_up(ix, iy));
        assert_eq!(p.focused_input(), Some(0));
        assert!(p.insert_text("Hi"));
        assert_eq!(p.state().value, "Hi");
        assert_eq!(p.focused_text(), Some("Hi"));
        assert_eq!(find_node(&p, "mx.controls.TextInput").len(), 1);
        let shown = p.root().tree.node(find_node(&p, "mx.controls.TextInput")[0]).text.clone();
        assert_eq!(shown, "Hi");
        assert!(p.text_key(TextKey::Backspace, false, false));
        assert_eq!(p.state().value, "H");

        // 点击空白区域清除焦点。
        p.pointer_up(380.0, 280.0);
        assert_eq!(p.focused_input(), None);

        // 拖动：按下 / 移动 / 抬起，抬起不再触发点击。
        let slider = find_node(&p, "flexlib.controls.HSlider")[0];
        let r = p.root().tree.local_rect(slider);
        assert!(p.pointer_down(r.x + 42.0, r.y + 13.0));
        assert!((p.state().drag_x - 42.0).abs() < 0.01);
        assert!(p.pointer_move(r.x + 99.0, r.y + 13.0));
        assert!((p.state().drag_x - 99.0).abs() < 0.01);
        assert!(p.pointer_up(r.x + 99.0, r.y + 13.0));
        assert!((p.state().drag_x - 99.0).abs() < 0.01);
        // 结束拖拽后普通点击可继续触发其它控件。
        assert!(p.pointer_down(r.x + 10.0, r.y + 13.0));
        assert!((p.state().drag_x - 10.0).abs() < 0.01);
        assert!(p.pointer_up(r.x + 10.0, r.y + 13.0));
    }

    #[test]
    fn pointer_caret_uses_glyph_boundaries() {
        struct State;
        enum Msg {}
        fn update(_: &mut State, _: Msg) {}
        fn view(_: &State) -> Element<Msg> {
            text_input("Name").value("WWWW").width(Length::Fixed(180.0)).height(Length::Fixed(24.0))
        }
        let mut p = Program::new_sized(300.0, 100.0, State, update, view);
        let input = find_node(&p, "mx.controls.TextInput")[0];
        let r = p.root().tree.local_rect(input);
        assert!(p.pointer_up(r.x + 19.0, r.y + 12.0));
        assert_eq!(p.focused_selection(), Some((1, 1)));
    }

    #[test]
    fn caret_blinks_and_restarts_after_editing() {
        struct State;
        enum Msg {}
        fn update(_: &mut State, _: Msg) {}
        fn view(_: &State) -> Element<Msg> {
            text_input("Name").value("abc").width(Length::Fixed(180.0)).height(Length::Fixed(24.0))
        }
        let mut p = Program::new_sized(300.0, 100.0, State, update, view);
        let input = find_node(&p, "mx.controls.TextInput")[0];
        let visible = |p: &Program<State, Msg>| {
            p.root().tree.node(input).get_style_value("input_caret_visible")
                .and_then(|v| v.as_bool()).unwrap_or(false)
        };
        p.focus_input(0);
        assert!(visible(&p));
        assert!(p.tick_caret(400.0));
        assert!(!visible(&p));
        assert!(!p.tick_caret(399.0));
        assert!(!visible(&p));
        assert!(p.tick_caret(1.0));
        assert!(visible(&p));

        // 输入后从可见相位重新开始，并且重建 view 不会丢失当前相位。
        assert!(p.tick_caret(400.0));
        assert!(!visible(&p));
        assert!(p.insert_text("d"));
        assert!(visible(&p));
        assert!(p.tick_caret(400.0));
        assert!(!visible(&p));
        p.rebuild();
        assert!(!visible(&p));
    }

    #[test]
    fn keyed_reorder_preserves_ids_and_component_state() {
        #[derive(Default)]
        struct State {
            reverse: bool,
        }
        enum Msg {
            Reverse,
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Reverse => s.reverse = !s.reverse,
            }
        }
        fn view(s: &State) -> Element<Msg> {
            let (first, second) = if s.reverse { ("B", "A") } else { ("A", "B") };
            column![
                button(first).key(if first == "A" { "a" } else { "b" }),
                button(second).key(if second == "A" { "a" } else { "b" }),
            ]
        }
        let mut p = Program::new_sized(300.0, 200.0, State::default(), update, view);
        let find = |p: &Program<State, Msg>, key: &str| {
            p.root()
                .tree
                .ids()
                .into_iter()
                .find(|id| p.root().tree.node(*id).key.as_deref() == Some(key))
                .unwrap()
        };
        let a = find(&p, "a");
        let b = find(&p, "b");
        p.root_mut()
            .component_mut(a)
            .unwrap()
            .as_any_mut()
            .unwrap()
            .downcast_mut::<MxButton>()
            .unwrap()
            .clicks = 3;
        p.send(Msg::Reverse);
        assert_eq!(find(&p, "a"), a);
        assert_eq!(find(&p, "b"), b);
        assert_eq!(p.root().tree.node(0).children, vec![b, a]);
        let clicks = p.root().component(a).unwrap().as_any().unwrap()
            .downcast_ref::<MxButton>().unwrap().clicks;
        assert_eq!(clicks, 3, "keyed reconciliation must retain Button state");
    }

    #[test]
    fn handlers_survive_tombstones_and_unchanged_view_fast_path() {
        #[derive(Default)]
        struct State {
            include_b: bool,
            last: Option<&'static str>,
        }
        enum Msg {
            Toggle,
            Noop,
            A,
            B,
        }
        fn update(state: &mut State, message: Msg) {
            match message {
                Msg::Toggle => state.include_b = !state.include_b,
                Msg::Noop => {}
                Msg::A => state.last = Some("A"),
                Msg::B => state.last = Some("B"),
            }
        }
        fn view(state: &State) -> Element<Msg> {
            let mut children = vec![button("A").key("a").on_press(Msg::A)];
            if state.include_b {
                children.push(button("B").key("b").on_press(Msg::B));
            }
            column(children)
        }
        let mut program = Program::new_sized(
            300.0,
            200.0,
            State { include_b: true, last: None },
            update,
            view,
        );
        let find = |program: &Program<State, Msg>, key: &str| {
            program.root().tree.ids().into_iter()
                .find(|id| program.root().tree.node(*id).key.as_deref() == Some(key))
                .unwrap()
        };
        let old_b = find(&program, "b");
        program.send(Msg::Toggle);
        assert!(!program.root().tree.is_alive(old_b));
        program.send(Msg::Toggle);
        let new_b = find(&program, "b");
        assert_ne!(new_b, old_b);

        // The declaration is identical to the previous pass. This exercises
        // remap_equivalent with a fresh ID that differs from the retained ID.
        program.send(Msg::Noop);
        assert_eq!(find(&program, "b"), new_b);
        let (x, y) = center(&program, new_b);
        assert!(program.pointer_up(x, y));
        assert_eq!(program.state().last, Some("B"));
    }

    #[test]
    fn custom_component_can_update_without_losing_state() {
        struct Stateful {
            text: String,
            clicks: usize,
        }
        impl Component for Stateful {
            fn class_name(&self) -> &'static str {
                "test.Stateful"
            }
            fn create_children(&mut self, id: NodeId, ctx: &mut crate::core::BuildCtx) {
                ctx.tree.node_mut(id).text = self.text.clone();
            }
            fn commit_properties(&mut self, id: NodeId, ctx: &mut crate::core::BuildCtx) {
                ctx.tree.node_mut(id).text = self.text.clone();
            }
            fn measure(&mut self, _id: NodeId, _ctx: &mut crate::core::LayoutCtx) -> crate::core::Size {
                crate::core::Size::new(40.0, 20.0)
            }
            fn update_from(&mut self, other: &dyn Component) -> bool {
                if let Some(other) = other.as_any().and_then(|a| a.downcast_ref::<Stateful>()) {
                    self.text = other.text.clone();
                    true
                } else {
                    false
                }
            }
            fn as_any(&self) -> Option<&dyn std::any::Any> {
                Some(self)
            }
            fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
                Some(self)
            }
        }
        struct State {
            text: String,
        }
        enum Msg {
            Change,
        }
        fn update(s: &mut State, _: Msg) {
            s.text = "new".to_string();
        }
        fn view(s: &State) -> Element<Msg> {
            custom(Stateful { text: s.text.clone(), clicks: 0 }).key("stateful")
        }
        let mut p = Program::new_sized(
            200.0,
            100.0,
            State { text: "old".to_string() },
            update,
            view,
        );
        let id = p.root().tree.ids().into_iter()
            .find(|id| p.root().tree.node(*id).key.as_deref() == Some("stateful"))
            .unwrap();
        p.root_mut().component_mut(id).unwrap().as_any_mut().unwrap()
            .downcast_mut::<Stateful>().unwrap().clicks = 7;
        p.send(Msg::Change);
        let component = p.root().component(id).unwrap().as_any().unwrap()
            .downcast_ref::<Stateful>().unwrap();
        assert_eq!(component.text, "new");
        assert_eq!(component.clicks, 7);
    }

    #[test]
    fn replaced_component_replaces_its_internal_children() {
        struct Internal {
            version: usize,
        }
        impl Component for Internal {
            fn class_name(&self) -> &'static str {
                "test.Internal"
            }
            fn create_children(&mut self, id: NodeId, ctx: &mut crate::core::BuildCtx) {
                let child = ctx.tree.add_node("test.InternalChild");
                {
                    let node = ctx.tree.node_mut(child);
                    node.text = self.version.to_string();
                    node.explicit = crate::core::Size::new(20.0, 20.0);
                }
                ctx.tree.add_child(id, child);
            }
            fn measure(&mut self, _id: NodeId, _ctx: &mut crate::core::LayoutCtx) -> crate::core::Size {
                crate::core::Size::new(20.0, 20.0)
            }
        }
        #[derive(Default)]
        struct State {
            version: usize,
        }
        enum Msg {
            Change,
        }
        fn update(state: &mut State, _: Msg) {
            state.version += 1;
        }
        fn view(state: &State) -> Element<Msg> {
            custom(Internal { version: state.version }).key("internal")
        }

        let mut program = Program::new_sized(200.0, 100.0, State::default(), update, view);
        let internal = program.root().tree.ids().into_iter()
            .find(|id| program.root().tree.node(*id).key.as_deref() == Some("internal"))
            .unwrap();
        let old_child = program.root().tree.node(internal).children[0];
        program.send(Msg::Change);
        let new_internal = program.root().tree.ids().into_iter()
            .find(|id| program.root().tree.node(*id).key.as_deref() == Some("internal"))
            .unwrap();
        let new_child = program.root().tree.node(new_internal).children[0];
        assert_eq!(new_internal, internal, "the keyed parent NodeId is retained");
        assert!(!program.root().tree.is_alive(old_child));
        assert_ne!(new_child, old_child, "internal state must not leak across replacement");
        assert_eq!(program.root().tree.node(new_child).text, "1");
    }

    #[test]
    fn selectors_skip_view_and_unchanged_signals() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        #[derive(Default)]
        struct State {
            count: usize,
            other: usize,
        }
        enum Msg {
            Inc,
            Other,
        }
        fn update(s: &mut State, m: Msg) {
            match m {
                Msg::Inc => s.count += 1,
                Msg::Other => s.other += 1,
            }
        }
        let calls = Rc::new(Cell::new(0));
        let view_calls = calls.clone();
        let view = move |s: &State| {
            view_calls.set(view_calls.get() + 1);
            column![
                text("static").key("static"),
                text(format!("count={}", s.count)).key("count"),
            ]
        };
        let mut p = Program::new_sized(300.0, 200.0, State::default(), update, view);
        p.bind("count", |s: &State| s.count, |root, id, value| {
            if let Some(label) = root.component_mut(id)
                .and_then(|c| c.as_any_mut())
                .and_then(|a| a.downcast_mut::<Label>())
            {
                label.text = format!("count={}", value);
                root.tree.node_mut(id).text = label.text.clone();
            }
        });
        p.enable_reactive();
        let _ = p.take_repaint_region();
        let count_id = p.root().tree.ids().into_iter()
            .find(|id| p.root().tree.node(*id).key.as_deref() == Some("count"))
            .unwrap();
        let before = calls.get();
        p.send(Msg::Other);
        assert_eq!(calls.get(), before, "selector update must not execute view");
        assert!(p.take_repaint_region().is_none(), "unchanged selector must not dirty UI");
        p.send(Msg::Inc);
        assert_eq!(calls.get(), before);
        assert_eq!(p.root().tree.node(count_id).text, "count=1");
        assert!(p.take_repaint_region().is_some());

        let state = State::default();
        let mut signal = Signal::new(&state, Selector::new(|s: &State| s.count));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_clone = seen.clone();
        signal.subscribe(move |value| seen_clone.borrow_mut().push(*value));
        assert!(!signal.update(&state));
        let mut changed = State { count: 1, other: 9 };
        assert!(signal.update(&changed));
        changed.other = 10;
        assert!(!signal.update(&changed));
        assert_eq!(*seen.borrow(), vec![1]);
    }
}