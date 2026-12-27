//! flexlib.controls.IconLoader：最小图标加载占位（默认 16x16 / 显式尺寸，点击计数）。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};

pub const DEFAULT_ICON_SIZE: Px = 16.0;

pub struct IconLoader {
    pub source: String,
    pub scale_content: bool,
    pub clicks: usize,
    pub bytes: Vec<u8>,
    pub default_size: Px,
    pub ico: Option<crate::flexlib::controls::iconLoaderClasses::IcoParser>,
    pub icns: Option<crate::flexlib::controls::iconLoaderClasses::IcnsParser>,
}

impl IconLoader {
    pub fn new() -> Self {
        Self {
            source: String::new(),
            scale_content: false,
            clicks: 0,
            bytes: Vec::new(),
            default_size: DEFAULT_ICON_SIZE,
            ico: None,
            icns: None,
        }
    }
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = source.into();
        self
    }
    /// 记录 source 对应的字节（无实际解析，仅保存占位数据）。
    pub fn set_source(&mut self, source: String) {
        self.source = source;
        self.bytes = self.source.as_bytes().to_vec();
    }

    /// 加载图标字节并按头自动选择 ICO/ICNS 解析器（对应 Legacy 加载流程）。
    pub fn load_bytes(&mut self, data: Vec<u8>) {
        self.bytes = data.clone();
        if crate::flexlib::controls::iconLoaderClasses::IcnsParser::supports(&data) {
            let mut p = crate::flexlib::controls::iconLoaderClasses::IcnsParser::new();
            p.set_data(data);
            p.parse();
            self.icns = Some(p);
            self.ico = None;
        } else if crate::flexlib::controls::iconLoaderClasses::IcoParser::supports(&data) {
            let mut p = crate::flexlib::controls::iconLoaderClasses::IcoParser::new();
            p.set_data(data);
            p.parse();
            self.ico = Some(p);
            self.icns = None;
        } else {
            self.ico = None;
            self.icns = None;
        }
    }

    pub fn valid_icon(&self) -> bool {
        self.icns.as_ref().is_some_and(|p| p.valid_icon())
            || self.ico.as_ref().is_some_and(|p| p.valid_icon())
    }

    pub fn sizes(&self) -> Vec<usize> {
        if let Some(p) = &self.icns {
            return p.sizes_list();
        }
        self.ico.as_ref().map(|p| p.sizes()).unwrap_or_default()
    }

    /// 按请求尺寸取最近的可用图标像素（降级规则见解析器）。
    pub fn icon_for_size(
        &self,
        size: usize,
    ) -> Option<crate::flexlib::controls::iconLoaderClasses::IconPixels> {
        if let Some(p) = &self.icns {
            if let Some(px) = p.get_icon_for_size(size) {
                return Some(px);
            }
        }
        self.ico.as_ref().and_then(|p| p.get_icon_for_size(size))
    }

    pub fn measured_size(&self) -> Size {
        if let Some(size) = self.sizes().first().copied() {
            Size::new(size as Px, size as Px)
        } else {
            Size::new(self.default_size, self.default_size)
        }
    }
}

impl Default for IconLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for IconLoader {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.IconLoader"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.source.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.source.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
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
