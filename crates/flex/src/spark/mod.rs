//! Spark（Flex 4）组件库：`spark.components.*`、`spark.layouts.*`、
//! `spark.effects.*`、`spark.primitives.*`。
//!
//! Spark 复用 `crate::core::Component` 生命周期与 `mx.effects`/`mx.states`
//! 管线，行为对齐 Apache Flex SDK `spark` 项目。

pub mod components;
pub mod effects;
pub mod layouts;
pub mod primitives;

pub use components::{
    border_container, button, group, hgroup, panel, spark_slider, text_area, text_input, vgroup,
    SparkButton, SparkContainer, SparkList, SparkNumericStepper, SparkText, TITLE_BAR_HEIGHT,
};
pub use effects::{
    animate_property, combine_parallel, combine_sequence, cross_fade, fade, move_, parallel,
    resize, rotate, scale, sequence, set_target_property, to_player, wipe, SparkEffect,
};
pub use layouts::{
    ConstraintColumn, ConstraintLayout, ConstraintRow, Layout, LayoutKind, TileOrientation,
};
pub use primitives::{parse_path_data, Ellipse, Graphic, GraphicStyle, Line, Path, Rect};

use crate::core::{ClassRegistry, Component};

/// 注册全部 Spark 组件类名到 `ClassRegistry`。
pub fn register_spark(reg: &mut ClassRegistry) {
    // 容器
    macro_rules! container {
        ($name:literal) => {
            reg.register($name, || Box::new(SparkContainer::new($name)));
        };
    }
    container!("spark.components.Group");
    container!("spark.components.HGroup");
    container!("spark.components.VGroup");
    container!("spark.components.SkinnableContainer");
    container!("spark.components.SkinnableDataContainer");
    container!("spark.components.BorderContainer");
    container!("spark.components.Panel");
    container!("spark.components.TitleWindow");
    container!("spark.components.NavigatorContent");
    container!("spark.components.DataGroup");
    container!("spark.components.TileGroup");
    container!("spark.components.Form");
    container!("spark.components.FormItem");
    container!("spark.components.FormHeading");
    container!("spark.components.Application");
    container!("spark.components.Scroller");
    container!("spark.components.ButtonBar");

    // 文本
    macro_rules! text {
        ($name:literal) => {
            reg.register($name, || Box::new(SparkText::new($name)));
        };
    }
    text!("spark.components.Label");
    text!("spark.components.RichText");
    text!("spark.components.RichEditableText");
    text!("spark.components.TextInput");
    text!("spark.components.TextArea");

    // 按钮
    macro_rules! btn {
        ($name:literal) => {
            reg.register($name, || Box::new(SparkButton::new($name)));
        };
    }
    btn!("spark.components.Button");
    btn!("spark.components.ToggleButton");
    btn!("spark.components.ButtonBarButton");
    btn!("spark.components.CheckBox");
    btn!("spark.components.RadioButton");
    btn!("spark.components.CalloutButton");

    // 数值步进
    reg.register("spark.components.NumericStepper", || {
        Box::new(SparkNumericStepper::numeric_stepper())
    });
    reg.register("spark.components.Spinner", || {
        Box::new(SparkNumericStepper::new("spark.components.Spinner"))
    });

    // 列表
    reg.register("spark.components.List", || Box::new(SparkList::list()));
    reg.register("spark.components.DropDownList", || Box::new(SparkList::drop_down_list()));
    reg.register("spark.components.ComboBox", || Box::new(SparkList::combo_box()));

    // 滑块（复用 mx.controls.Slider，仅覆盖类名）
    reg.register("spark.components.HSlider", || Box::new(spark_slider(false)));
    reg.register("spark.components.VSlider", || Box::new(spark_slider(true)));

    // 图元
    reg.register("spark.primitives.Rect", || Box::new(Rect::new(0.0, 0.0)));
    reg.register("spark.primitives.Ellipse", || Box::new(Ellipse::new(0.0, 0.0)));
    reg.register("spark.primitives.Line", || Box::new(Line::new(0.0, 0.0, 0.0, 0.0)));
    reg.register("spark.primitives.Path", || Box::new(Path::new("")));
    reg.register("spark.primitives.Graphic", || Box::new(Graphic::default()));

    // 布局（非可视组件）
    macro_rules! layout {
        ($name:literal) => {
            reg.register($name, || Box::new(SparkLayoutObject($name)));
        };
    }
    layout!("spark.layouts.BasicLayout");
    layout!("spark.layouts.VerticalLayout");
    layout!("spark.layouts.HorizontalLayout");
    layout!("spark.layouts.TileLayout");
    layout!("spark.layouts.FormLayout");
    layout!("spark.layouts.ConstraintLayout");

    // 效果（非可视配置组件）
    macro_rules! effect {
        ($name:literal) => {
            reg.register($name, || Box::new(SparkEffect::new($name)));
        };
    }
    effect!("spark.effects.Fade");
    effect!("spark.effects.Move");
    effect!("spark.effects.Move3D");
    effect!("spark.effects.Resize");
    effect!("spark.effects.Scale");
    effect!("spark.effects.Scale3D");
    effect!("spark.effects.Rotate");
    effect!("spark.effects.Rotate3D");
    effect!("spark.effects.Wipe");
    effect!("spark.effects.CrossFade");
    effect!("spark.effects.Animate");
    effect!("spark.effects.AnimateColor");
    effect!("spark.effects.AnimateProperty");
    effect!("spark.effects.SetAction");
    effect!("spark.effects.AddAction");
    effect!("spark.effects.RemoveAction");
    effect!("spark.effects.Parallel");
    effect!("spark.effects.Sequence");
}

/// 程序化创建 Spark 组件（按类名）。
pub fn create_spark(name: &str) -> Option<Box<dyn Component>> {
    let mut reg = ClassRegistry::new();
    register_spark(&mut reg);
    reg.create(name)
}

/// 非可视的 Spark 布局占位组件（类名即布局类，`measure` 返回 0×0）。
pub struct SparkLayoutObject(pub &'static str);

impl Component for SparkLayoutObject {
    fn class_name(&self) -> &'static str {
        self.0
    }
    fn measure(&mut self, _id: crate::core::NodeId, _ctx: &mut crate::core::LayoutCtx) -> crate::core::Size {
        crate::core::Size::new(0.0, 0.0)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn register_spark_covers_core_categories() {
        let mut reg = ClassRegistry::new();
        register_spark(&mut reg);
        for name in [
            "spark.components.Group",
            "spark.components.VGroup",
            "spark.components.Panel",
            "spark.components.Label",
            "spark.components.Button",
            "spark.components.TextInput",
            "spark.components.List",
            "spark.components.DropDownList",
            "spark.components.NumericStepper",
            "spark.components.Spinner",
            "spark.components.HSlider",
            "spark.components.VSlider",
            "spark.components.CheckBox",
            "spark.components.RadioButton",
            "spark.components.Application",
            "spark.primitives.Rect",
            "spark.primitives.Ellipse",
            "spark.primitives.Path",
            "spark.layouts.VerticalLayout",
            "spark.effects.Fade",
        ] {
            assert!(reg.contains(name), "missing {name}");
            assert!(create_spark(name).is_some(), "create failed for {name}");
        }
    }

    #[test]
    fn spark_components_mount_from_classes_registry() {
        let mut root = UiRoot::new(400.0, 300.0);
        root.classes = {
            let mut reg = ClassRegistry::new();
            crate::mx::register_mx(&mut reg);
            register_spark(&mut reg);
            reg
        };
        let app = root.mount(root.classes.create("spark.components.Application"), None);
        let panel = root.mount(root.classes.create("spark.components.Panel"), Some(app));
        root.component_mut(panel)
            .unwrap()
            .as_any_mut()
            .unwrap()
            .downcast_mut::<SparkContainer>()
            .unwrap()
            .title = "Hello".into();
        let btn = root.mount(root.classes.create("spark.components.Button"), Some(panel));
        root.component_mut(btn)
            .unwrap()
            .as_any_mut()
            .unwrap()
            .downcast_mut::<SparkButton>()
            .unwrap()
            .label = "Run".into();
        root.validate();
        assert_eq!(root.tree.node(panel).class_name, "spark.components.Panel");
        assert_eq!(root.tree.node(btn).text, "Run");
        let ops = root.tree.node(panel).custom_draw.as_ref().unwrap().ops.clone();
        assert!(ops.iter().any(|op| matches!(op, crate::core::DrawOp::Text { text, .. } if text == "Hello")));
    }
}
