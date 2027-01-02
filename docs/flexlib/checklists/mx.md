# MX 标准组件实现清单（对齐 Adobe Flex SDK）

实现位置：`crates/flex/src/mx/`（非 AVM2 轻量 Rust 版，基于 `core::Component`）。
行为参考：Apache Flex SDK 源码（本地参考副本 `target/flexsdk-ref/sdk/frameworks/projects/{mx,framework}/src`）。

## mx.core

| 类 | 文件 | 说明 |
| --- | --- | --- |
| `UIComponent` | `core/uicomponent.rs` | 基类（padding/样式读取等） |
| `Container` | `core/container.rs` | 容器基类（box 布局） |
| `LayoutContainer` | 注册为 `Container` 实例 | Flex 4 布局容器（兼容占位） |
| `Application` | `core/application.rs` | 应用根容器 |
| `Repeater` | `core/repeater.rs` | `data`/`count`/`startingIndex`/`recycleChildren`/`currentIndex`/`currentItem`/`execute()` |
| `ScrollControlBase` | `core/scroll_control.rs` | 滚动策略/位置/最大值/`view_metrics()`/`liveScrolling` |

## mx.controls

| 类 | 文件 | 关键行为 |
| --- | --- | --- |
| `Button` / `CheckBox` / `RadioButton` | `button.rs` / `selection.rs` | 点击事件、单选组（`RadioButtonGroup`，字段 `group_name`/`value`） |
| `RadioButtonGroup` | `radio_group.rs` | 非可视协调器：`select_index`/`select_value`/组状态写入 `Node.style_overrides` |
| `Label` / `Text` / `TextInput` / `TextArea` | `label.rs` / `text_input.rs` | 文本测量/编辑 |
| `Image` / `Spacer` / `VRule` / `HRule` | `image.rs` / `spacer.rs` / `rule.rs` | `HRule` 高度 = strokeWidth + 阴影线 |
| `NumericStepper` / `ComboBox` / `ColorPicker` | `list.rs` 等 | 选择类控件 |
| `List` / `DataGrid` / `TileList` / `Tree` | `list.rs` / `tile_list.rs` / `tree.rs` | `Tree`：`showRoot=false` 时根的子节点为顶层、首 13px 命中切换展开 |
| `ButtonBar` / `LinkButton` | `button_bar.rs` | `toggle_on_click`、`href`/`target` |
| `ProgressBar` | `progress_bar.rs` | 默认 160×22、`"LOADING %3%%"`、`Event`/`Poll`/`Manual` 模式 |
| `Slider` / `HSlider` / `VSlider` | `slider.rs` | `snap_interval`、`live_dragging=false`、垂直方向自下而上 |
| `Menu` / `MenuBar` / `PopUpButton` / `PopUpMenuButton` | `menu.rs` | `MenuItem`（`separator()`/`disabled()`/`toggled()`/`with_children()`） |
| `DateChooser` / `DateField` | `date_controls.rs` | `CalendarDate`（month 0-based、day 1-based）、`format_date`（YYYY/YY/MMMM/MMM/MM/M/DD/D/EEEE/EEE/EE/E/A/J/N） |
| `RichTextEditor` | `rich_text_editor.rs` | 5 个格式按钮（bold/italic/underline/align/bullet）；`ToolBar` |
| `SWFLoader` / `VideoDisplay` | `media.rs` | `LoadState` / `VideoState` 状态机、`content_rect` |
| `Chart` 族 | `chart.rs` | `ChartStyle`：Pie/Line/Area/Column/HorizontalBar/Scatter/Bubble/Candlestick/Hloc |
| 轴与系列 | `charts.rs` | `CategoryAxis`/`LinearAxis`/`LogAxis`/`DateTimeAxis`；`*Series` 数据描述（注册为 `AxisComponent`） |
| `Legend` | `chart.rs` | 图例 |

## mx.containers

| 类 | 文件 | 说明 |
| --- | --- | --- |
| `Canvas` / `VBox` / `HBox` / `Box` / `Tile` / `Panel` | 各自文件 | 基础布局 |
| `Form` / `FormItem` / `FormHeading` | `form.rs` | `FormHeading` 标题 + 竖排 FormItem |
| `ViewStack` / `TabNavigator` / `Accordion` | `tab_navigator.rs` / `accordion.rs` | `Accordion`：头部叠加层、仅选中面板可见 |
| `DividedBox` / `HDividedBox` / `VDividedBox` | `divided_box.rs` | 拖动分隔条（MouseDown/MouseUp/Click） |
| `Grid` / `GridRow` / `GridItem` | `grid.rs` | 跨行/跨列；span 元数据存 `Node.style_overrides` |
| `ApplicationControlBar` / `ControlBar` / `TitleWindow` | `panel.rs` / `form.rs` | 已有 |

## mx.managers

| 类 | 文件 | 说明 |
| --- | --- | --- |
| `PopUpManager` | `managers.rs` | 弹窗栈/模态计数/居中/`bring_to_front` |
| `ToolTipManager` | `managers.rs` | `show_delay=500`/`hide_delay=100`、自绘提示框 |
| `DragManager` | `managers.rs` | `DragAction`（none/copy/move/link）、`do_drag`/`accept_drag_drop`/`end_drag` |
| `FocusManager` | `managers.rs` | `set_focus`/`focus_next`/`focus_previous` |
| `CursorManager` | `managers.rs` | `Cursor`、忙状态计数 |
| `SystemManager` | `managers.rs` | 屏幕尺寸、帧计数 |

## mx.formatters / mx.validators / mx.effects / mx.states

- `formatters.rs`：`NumberFormatter`（默认 precision -1、rounding none；0.5→".5"）、`CurrencyFormatter`（负号在货币符号前 `-$5`）、`DateFormatter`（默认 `MM/DD/YYYY`）、`PhoneFormatter`（长度须等于 `#` 数）、`ZipCodeFormatter`（长度 5/9、5→9 补 "0000"）、`StringFormatter`（令牌式内部类）、`NumberBase`。
- `validators.rs`：`NumberValidator`（Real/Int/allowNegative）、`CurrencyValidator`、`StringValidator`、`EmailValidator`、`DateValidator`、`PhoneNumberValidator`、`ZipCodeValidator`、`SocialSecurityValidator`、`CreditCardValidator`（Luhn）、`RegExpValidator`（内置轻量正则，支持 `^ $ . * + ? [] () | \d \w \s`）。
- `effects.rs`：`Effect` + `EffectKind`（Fade/Move/Resize/Zoom/Rotate/Blur/Glow/Dissolve/Wipe/Iris/AnimateProperty/Pause/Parallel/Sequence）、`Easing`、`tick/sample`。
- `states.rs`：`State`（`basedOn`、`overrides`）、`StateOverride`（SetProperty/SetStyle/SetEventHandler/AddChild/RemoveChild/AddItems/RemoveItems）、`Transition`、`StateList`。

## 注册与 MXML

- `mx/mod.rs`：`register_mx()` 与 `create_mx()` 已注册上述所有类名。
- `markup/catalog.rs`：新增 `mx:*` 目录项（除 `mx:HSlider`/`mx:VSlider`/`mx:MenuBar`/`mx:PopUpMenuButton`/`mx:Accordion`——这 5 个标签沿用 `map_tag` 旧别名映射到 flexlib 对应类，以保持既有 MXML 行为）。
- `markup/mxml.rs`：`apply_mx_new_props()` 为新组件映射 MXML 属性。

## 播放管线 / 运行期扩展（第二轮补齐）

- `mx.effects`：新增 `apply_sample`（把采样写回节点 pos/style/explicit）与 `EffectPlayer`（实现 `Component`，`advance_time` 推进、结束时派发 `EventKind::EffectEnd`、支持 loop）。
- `mx.states`：新增 `resolve_target`/`apply_property`/`apply_state`/`StateHost`；`Application` 与 `Container` 持有 `StateHost`，在 `post_validate`（`validate` 末尾）应用状态覆盖，避免被子组件属性提交覆盖。
- `mx.controls.Chart`：支持配置 `y_axis`/`x_axis`（`AxisBase`），用 `computed_range`/`tick_values` 驱动网格与数值映射；X 轴支持标签函数与顶部放置。
- `mx.modules`（`ModuleLoader`/`Module`/`ModuleState`）：加载状态机（Unloaded/Loading/Loaded/Error）、进度推进与完成事件。
- `mx.rpc`：`HTTPService`/`WebService`/`RemoteObject`/`ChannelSet`/`Fault`/`ResultEvent`/`ServiceState`/`HttpMethod`（非可视组件）。
- `mx.preloaders`：`DownloadProgressBar`（自绘进度条 + 百分比文本）与 `Preloader`（下载/初始化权重 0.5+0.5）。
- MXML：`mx:states` 解析与覆盖应用、`build_node` 写入 `id` → `Node.key`；新增 `mx:ModuleLoader`/`mx:HTTPService`/`mx:WebService`/`mx:RemoteObject`/`mx:DownloadProgressBar`/`mx:Preloader` 目录项与属性映射。
- `ApplyMx`/`EffectPlayer`/`ModuleLoader`/RPC/Preloader 均注册进 `register_mx` 与 `create_mx`。
- Spark（Flex 4）实现见 [spark.md](spark.md)。

## 测试

`cargo test -p rustflash-flex --lib`（459 passed）；`cargo test -p rust-mxmlc`（25 passed）；`cargo test -p rustflash-flex-designer`（27 passed）。

## 仍缺失 / 待补

- `mx.charts` 图表 `Chart::style()` 与 `SeriesBase` 仍未把 `x_field`/`y_field` 自动绑定到图表布局（目前轴已接入，系列取值仍按数值列回退）。
- `mx.states` 的 `Transition` 尚未在状态切换时自动创建 `EffectPlayer` 播放。
- `mx.modules` 尚未接入真实模块字节加载/AVM2 执行（当前为状态机 + 占位子组件）。
- `mx.rpc` 尚未接入真实网络/AMF 编解码（当前为请求/结果状态机）。
- `mx.controls.advancedDataGridClasses`、`mx.olap` 未实现。
- `RadioButton` 的 MXML `groupName` 组内联动仅在树内生效（跨文档/脚本创建组需配合 `RadioButtonGroup`）。
