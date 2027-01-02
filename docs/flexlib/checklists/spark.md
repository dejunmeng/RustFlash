# Spark（Flex 4）组件实现清单

参考源码：`target/flexsdk-ref/sdk/frameworks/projects/spark/src`（Apache Flex SDK，sparse checkout）。
实现位置：`crates/flex/src/spark/`（复用 `core::Component` 生命周期与 `mx.effects`/`mx.states` 管线）。

## 模块

| 文件 | 内容 |
| --- | --- |
| `spark/components.rs` | `SparkContainer`（Group/HGroup/VGroup/SkinnableContainer/SkinnableDataContainer/BorderContainer/Panel/TitleWindow/NavigatorContent/DataGroup/TileGroup/Form/FormItem/FormHeading/Application/Scroller/ButtonBar）、`SparkText`（Label/RichText/RichEditableText/TextInput/TextArea）、`SparkButton`（Button/ToggleButton/ButtonBarButton/CheckBox/RadioButton/CalloutButton）、`SparkNumericStepper`（NumericStepper/Spinner）、`SparkList`（List/DropDownList/ComboBox）、`spark_slider()`（HSlider/VSlider 复用 mx Slider）、`panel`/`border_container`/`vgroup` 等工厂 |
| `spark/layouts.rs` | `LayoutKind`（Basic/Vertical/Horizontal/Tile/Form/Constraint）、`Layout`（gap/h_gap/v_gap/padding/align/columns/cell size/requestedColumnCount）、`ConstraintLayout`/`ConstraintRow`/`ConstraintColumn`、`TileOrientation` |
| `spark/effects.rs` | `SparkEffect`（`spark.effects.*` 类名 → mx `EffectKind`，`build()`/`player()`）、`set_target_property`、工厂 `fade/move_/scale/rotate/resize/wipe/cross_fade/animate_property/parallel/sequence` |
| `spark/primitives.rs` | `Rect`（半径/填充/描边）、`Ellipse`、`Line`、`Path`（M/L/H/V/Z/Q/C 解析 + 填充/描边）、`Graphic` |

## 行为要点

- 容器布局：`Vertical`/`Horizontal` 依次堆叠并应用 gap/padding/对齐；`Tile` 支持 `requestedColumnCount`/固定单元尺寸/gap；`Constraint` 按行列固定尺寸 + 百分比分配；`Basic` 保留子项相对坐标并叠加 padding。
- Panel/TitleWindow：标题栏高 `TITLE_BAR_HEIGHT = 24`，内容区从标题栏下方开始；自绘背景/边框/标题栏/标题文本。
- 状态：`SparkContainer` 持有 `StateHost`，在 `post_validate` 提交，支持基于 `StateOverride` 的状态切换。
- 按钮：Click 计数；ToggleButton/CheckBox 切换 `selected`；RadioButton 按 `groupName`（默认 `radioGroup`）与 mx RadioButton 同组互斥，支持 value。
- 列表：List 按行高选中；DropDownList/ComboBox 点击展开（`open`），展开区域点击行完成选择。
- NumericStepper/Spinner：值夹紧到 `[minimum, maximum]`，按步长增减；点击上下区/左右区触发。
- 滑块：直接复用 `mx.controls.Slider`，仅覆盖 `class_name` 为 `spark.components.HSlider`/`VSlider`。
- 效果：`SparkEffect::build()` 映射到 `mx.effects::EffectKind`，可用 `to_player()` 生成 `EffectPlayer` 由 `UiRoot::advance_time` 驱动并派发 `EffectEnd`。

## 注册 / MXML / 设计器

- `spark::register_spark()` 由 `mx::register_mx()` 自动调用；`create_mx()` 在未命中 mx 时回退 `spark::create_spark()`。
- `markup/mxml.rs::map_tag` 支持 `s:`/`spark:` 前缀（`map_spark_tag`）；`apply_spark_props()` 映射容器（含 `<s:layout>`）、文本、按钮、NumericStepper、List、图元属性。
- `markup/catalog.rs` 新增 `CATEGORY_SPARK_COMPONENTS` 及 32 个 `s:*` 目录项。
- `display/skin.rs::role_of` 为 Spark 文本/按钮/复选框/单选框映射既有皮肤角色；容器/面板/列表/图元自绘。
- 设计器 `preview.rs::instantiate` 未特判的目录项回退 `create_mx(entry.class_name)` 实例化。

## 测试

`cargo test -p rustflash-flex --lib`（459 passed）；含 `spark::components`、`spark::layouts`、`spark::effects`、`spark::primitives`、`spark::tests` 以及 `markup::mxml::tests::mxml_spark_components_layout_and_props`。

## 仍缺失 / 待补

- Spark 数据组件（`DataGrid`/`AdvancedDataGrid`/`Tree`/`MXAdvancedDataGridItemRenderer`）与虚拟化 item renderer 未实现（当前 List 为自绘行）。
- `SkinnableContainer`/`Panel` 未实现完整 skin 类体系（`Skin`/`SkinPart`），仅内建 chrome 自绘。
- `Scroller`/`Scroller` 滚动条交互与 `RichEditableText` 富文本编辑未实现（当前为简化文本输入）。
- `spark.layouts` 的 ConstraintLayout 行列跨格（rowSpan/columnSpan）与 `FormItemLayout` 标签/内容分栏未实现（当前 FormItem 走竖排）。
- `spark.effects` 仅提供配置→mx Effect 转换，未实现 Spark 动作序列（`AddAction`/`SetAction` 真正的子项增删）。
- `spark.transitions`、`spark.validators`（`spark.validators.*` 复用 mx 校验器未接入）未实现。
