//! flexlib.skins：自定义皮肤（按钮、滑块高亮与缩略图、Tab 下拉按钮）。

use crate::core::{BuildCtx, Color, Component, LayoutCtx, NodeId, Size};

fn skin_node(id: NodeId, ctx: &mut BuildCtx, fill: Color, border: Color) {
    let n = ctx.tree.node_mut(id);
    n.background_color = Some(fill);
    n.background_alpha = 1.0;
    n.border_style = Some("solid".into());
    let _ = border;
}

/// EnhancedButtonSkin：支持选中态填充色的按钮皮肤（默认 100×22）。
#[derive(Clone, Debug)]
pub struct EnhancedButtonSkin {
    pub fill_color: Color,
    pub selected_fill_color: Color,
    pub border_color: Color,
    pub corner_radius: f32,
    pub selected: bool,
    pub measured_width: f32,
    pub measured_height: f32,
}

impl Default for EnhancedButtonSkin {
    fn default() -> Self {
        Self {
            fill_color: Color::from_rgb(0xF4, 0xF4, 0xF4),
            selected_fill_color: Color::from_rgb(0xCC, 0xCC, 0xCC),
            border_color: Color::from_rgb(0xA6, 0xA6, 0xA6),
            corner_radius: 2.0,
            selected: false,
            measured_width: 100.0,
            measured_height: 22.0,
        }
    }
}

impl EnhancedButtonSkin {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fill_for_state(&self) -> Color {
        if self.selected {
            self.selected_fill_color
        } else {
            self.fill_color
        }
    }

    pub fn measured_size(&self) -> Size {
        Size::new(self.measured_width, self.measured_height)
    }
}

impl Component for EnhancedButtonSkin {
    fn class_name(&self) -> &'static str {
        "flexlib.skins.EnhancedButtonSkin"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        skin_node(id, ctx, self.fill_for_state(), self.border_color);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// SliderHighlightSkin：滑块轨道高亮（1×2，三条叠加线）。
#[derive(Clone, Debug)]
pub struct SliderHighlightSkin {
    pub theme_color: Color,
}

impl Default for SliderHighlightSkin {
    fn default() -> Self {
        Self { theme_color: Color::from_rgb(0x00, 0x66, 0xCC) }
    }
}

impl SliderHighlightSkin {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn measured_size(&self) -> Size {
        Size::new(1.0, 2.0)
    }
    /// 三条高亮线的 alpha 序列（对应 Legacy 的 0.7 / 1.0 / 0.4）。
    pub fn line_alphas(&self) -> [f32; 3] {
        [0.7, 1.0, 0.4]
    }
}

impl Component for SliderHighlightSkin {
    fn class_name(&self) -> &'static str {
        "flexlib.skins.SliderHighlightSkin"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.background_color = Some(self.theme_color);
        n.background_alpha = 0.7;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// SliderThumbHighlightSkin / SliderThumbNoGripHighlightSkin：滑块缩略图高亮（15×11）。
#[derive(Clone, Debug)]
pub struct SliderThumbHighlightSkin {
    pub fill_color: Color,
    pub border_color: Color,
    pub grip_color: Color,
    pub grip_visible: bool,
    pub corner_radius: f32,
    pub horizontal: bool,
}

impl Default for SliderThumbHighlightSkin {
    fn default() -> Self {
        Self {
            fill_color: Color::from_rgb(0xFF, 0xFF, 0xFF),
            border_color: Color::from_rgb(0xA6, 0xA6, 0xA6),
            grip_color: Color::from_rgb(0x6F, 0x77, 0x77),
            grip_visible: true,
            corner_radius: 4.0,
            horizontal: false,
        }
    }
}

impl SliderThumbHighlightSkin {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn no_grip() -> Self {
        Self { grip_visible: false, ..Self::default() }
    }
    pub fn measured_size(&self) -> Size {
        Size::new(15.0, 11.0)
    }
}

impl Component for SliderThumbHighlightSkin {
    fn class_name(&self) -> &'static str {
        if self.grip_visible {
            "flexlib.skins.SliderThumbHighlightSkin"
        } else {
            "flexlib.skins.SliderThumbNoGripHighlightSkin"
        }
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        skin_node(id, ctx, self.fill_color, self.border_color);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// SliderThumbNoGripHighlightSkin 独立类型别名式包装，便于按类名注册。
pub type SliderThumbNoGripHighlightSkin = SliderThumbHighlightSkin;

fn no_grip_ctor() -> Box<dyn Component> {
    Box::new(SliderThumbHighlightSkin::no_grip())
}

/// TabPopUpButtonSkin：Tab 下拉箭头按钮皮肤。
#[derive(Clone, Debug)]
pub struct TabPopUpButtonSkin {
    pub fill_color: Color,
    pub arrow_color: Color,
    pub measured_width: f32,
    pub measured_height: f32,
}

impl Default for TabPopUpButtonSkin {
    fn default() -> Self {
        Self {
            fill_color: Color::from_rgb(0xE8, 0xE8, 0xE8),
            arrow_color: Color::from_rgb(0x33, 0x33, 0x33),
            measured_width: 16.0,
            measured_height: 16.0,
        }
    }
}

impl TabPopUpButtonSkin {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn measured_size(&self) -> Size {
        Size::new(self.measured_width, self.measured_height)
    }
}

impl Component for TabPopUpButtonSkin {
    fn class_name(&self) -> &'static str {
        "flexlib.skins.TabPopUpButtonSkin"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.background_color = Some(self.fill_color);
        n.button_mode = true;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 按类名创建皮肤组件（注册表用）。
pub fn create_skin(name: &str) -> Option<Box<dyn Component>> {
    match name {
        "flexlib.skins.EnhancedButtonSkin" => Some(Box::new(EnhancedButtonSkin::new())),
        "flexlib.skins.SliderHighlightSkin" => Some(Box::new(SliderHighlightSkin::new())),
        "flexlib.skins.SliderThumbHighlightSkin" => {
            Some(Box::new(SliderThumbHighlightSkin::new()))
        }
        "flexlib.skins.SliderThumbNoGripHighlightSkin" => Some(no_grip_ctor()),
        "flexlib.skins.TabPopUpButtonSkin" => Some(Box::new(TabPopUpButtonSkin::new())),
        _ => None,
    }
}
