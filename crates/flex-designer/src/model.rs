//! 设计文档模型：带父子层级的组件树与文档级设置。
//!
//! 每个 [`Widget`] 仍保存自己在舞台上的绝对坐标/尺寸，但同时拥有 `children`
//! 子组件列表；容器组件（Canvas/VBox/HBox/Panel/Form/Tile/...）可以嵌套子组件。
//! 最终序列化为 `mx:Application` 下直接嵌套的 MXML（顶层组件不限于 `mx:Canvas`，
//! 可以是任意 UI 组件；旧的 `mx:Canvas#designSurface` 包裹层仍可被解析并自动展开）。

use crate::catalog::{find, CatalogEntry};
use crate::json;

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: String,
    pub tag: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Original MXML percentage, when width/height were specified as `%`.
    /// The pixel fields above remain the resolved size used by preview/layout.
    pub width_percent: Option<f32>,
    pub height_percent: Option<f32>,
    pub text: String,
    pub prompt: String,
    pub font_size: f32,
    pub visible: bool,
    pub enabled: bool,
    pub items: Vec<String>,
    pub selected_index: i32,
    pub selected: bool,
    pub value: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub step_size: f64,
    pub color: String,
    /// Preserved MXML event attributes (e.g. `click="onClick()"`), in original order.
    pub events: Vec<(String, String)>,
    /// 容器子组件（叶组件的 children 始终为空）。坐标仍为舞台绝对坐标。
    pub children: Vec<Widget>,
}

impl Widget {
    pub fn entry(&self) -> Option<&'static CatalogEntry> {
        find(&self.tag)
    }

    pub fn from_catalog(entry: &CatalogEntry, id: String) -> Self {
        Self {
            id,
            tag: entry.tag.to_string(),
            x: 0.0,
            y: 0.0,
            width: entry.default_width,
            height: entry.default_height,
            width_percent: None,
            height_percent: None,
            text: entry.default_text.to_string(),
            prompt: entry.default_prompt.to_string(),
            font_size: 12.0,
            visible: true,
            enabled: true,
            items: entry.default_items.iter().map(|s| s.to_string()).collect(),
            selected_index: entry.default_selected_index,
            selected: entry.default_selected,
            value: entry.default_value,
            minimum: entry.default_min,
            maximum: entry.default_max,
            step_size: entry.default_step,
            color: entry.default_color.to_string(),
            events: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn is_container(&self) -> bool {
        container_kind(&self.tag).is_some()
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }
}

fn optional_percent(value: Option<f32>) -> String {
    value.map(json::number_f32).unwrap_or_else(|| "null".into())
}

pub fn is_application_root(tag: &str) -> bool {
    tag.rsplit(':').next() == Some("Application")
}

pub fn canonical_root_tag(tag: &str) -> Option<String> {
    if is_application_root(tag) {
        Some("mx:Application".to_string())
    } else {
        find(tag).map(|entry| entry.tag.to_string())
    }
}

pub fn is_supported_root_tag(tag: &str) -> bool {
    canonical_root_tag(tag).is_some()
}

/// 设计器中支持子组件的容器布局方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// 子组件保持绝对坐标（Canvas / CanvasButton / MDIWindow）。
    Absolute,
    /// 纵向排列，间距 6（VBox / Form / Box）。
    VBox,
    /// 横向排列，间距 8（HBox）。
    HBox,
    /// 标题栏高 24，子组件按顺序纵向堆叠（Panel / TitleWindow）。
    Panel,
    /// 标签高度后纵向放置子组件（FormItem）。
    FormItem,
    /// 两列网格，间距 6（Tile）。
    Tile,
    /// 逐行折行，hgap 8 / vgap 6（FlowBox / FlowContainer）。
    Flow,
    /// 所有子组件叠放在左上角（ViewStack；预览只显示第一个）。
    Stack,
    /// 标题栏高 22，子组件按顺序纵向堆叠（WindowShade）。
    WindowShade,
}

/// 判断标签是否为设计器可容纳子组件的容器，并返回其布局方式。
pub fn container_kind(tag: &str) -> Option<ContainerKind> {
    match tag {
        "mx:Canvas" | "flexlib:CanvasButton" | "flexlib:MDIWindow" => Some(ContainerKind::Absolute),
        "mx:VBox" | "mx:Form" | "mx:Box" => Some(ContainerKind::VBox),
        "mx:HBox" | "mx:ApplicationControlBar" => Some(ContainerKind::HBox),
        "mx:Panel" | "mx:TitleWindow" => Some(ContainerKind::Panel),
        "mx:FormItem" => Some(ContainerKind::FormItem),
        "mx:Tile" => Some(ContainerKind::Tile),
        "flexlib:FlowBox" | "flexlib:FlowContainer" => Some(ContainerKind::Flow),
        "mx:ViewStack" => Some(ContainerKind::Stack),
        "flexlib:WindowShade" => Some(ContainerKind::WindowShade),
        _ => None,
    }
}

pub(crate) fn clamp_widget_in_rect(w: &mut Widget, ox: f32, oy: f32, width: f32, height: f32) {
    let old_size = (w.width, w.height);
    let entry = w.entry();
    let min_w = entry.map(|e| e.min_width).unwrap_or(20.0);
    let min_h = entry.map(|e| e.min_height).unwrap_or(12.0);
    if !w.width.is_finite() || w.width < min_w {
        w.width = min_w;
    }
    if !w.height.is_finite() || w.height < min_h {
        w.height = min_h;
    }
    let max_w = width.max(min_w);
    let max_h = height.max(min_h);
    w.width = w.width.min(max_w);
    w.height = w.height.min(max_h);
    // If clamping changed a resolved size, keep the resulting pixel geometry
    // instead of letting the next reflow restore the old percentage.
    if w.width != old_size.0 {
        w.width_percent = None;
    }
    if w.height != old_size.1 {
        w.height_percent = None;
    }
    if !w.x.is_finite() {
        w.x = ox;
    }
    if !w.y.is_finite() {
        w.y = oy;
    }
    w.x = w.x.clamp(ox, ox + (width - w.width).max(0.0));
    w.y = w.y.clamp(oy, oy + (height - w.height).max(0.0));
}

fn clamp_widget_in(w: &mut Widget, width: f32, height: f32) {
    clamp_widget_in_rect(w, 0.0, 0.0, width, height);
}

/// `<mx:Rust>`（或兼容别名 `<mx:Script>`）中的裸 Rust 代码块原文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptBlock {
    /// 原始 MXML 标签名（如 `mx:Rust` / `mx:Script`），序列化时保持原标签。
    pub tag: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DesignerDoc {
    pub width: f32,
    pub height: f32,
    pub background: String,
    /// MXML root element. Defaults to mx:Application; other catalog roots are supported.
    pub root_tag: String,
    /// Non-structural root attributes (for example Panel's title), preserved on roundtrip.
    pub root_attrs: Vec<(String, String)>,
    pub grid_size: f32,
    pub show_grid: bool,
    pub snap_to_grid: bool,
    pub widgets: Vec<Widget>,
    /// Raw `<mx:Rust>` / `<mx:Script>` blocks (round-tripped in MXML and fed to `rust-mxmlc`).
    pub scripts: Vec<ScriptBlock>,
}

impl Default for DesignerDoc {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl DesignerDoc {
    pub fn new_empty() -> Self {
        Self {
            width: 800.0,
            height: 600.0,
            background: "#f7f9fc".to_string(),
            root_tag: "mx:Application".to_string(),
            root_attrs: Vec::new(),
            grid_size: 8.0,
            show_grid: true,
            snap_to_grid: true,
            widgets: Vec::new(),
            scripts: Vec::new(),
        }
    }

    /// 默认展示一个用 flexlib 组件搭建的小表单，方便立即看到设计器效果；
    /// 点击 New 可得到空白设计面。
    pub fn new_demo() -> Self {
        let mut doc = Self::new_empty();
        let mut add = |tag: &str, id: &str, x: f32, y: f32, w: Option<f32>, h: Option<f32>| {
            let entry = find(tag).expect("demo catalog entry");
            let mut widget = Widget::from_catalog(entry, id.to_string());
            widget.x = x;
            widget.y = y;
            if let Some(w) = w {
                widget.width = w;
            }
            if let Some(h) = h {
                widget.height = h;
            }
            doc.widgets.push(widget);
        };
        add("flexlib:WindowShade", "windowShade1", 40.0, 32.0, Some(260.0), Some(132.0));
        add("flexlib:CanvasButton", "canvasButton1", 336.0, 48.0, Some(140.0), Some(36.0));
        add("flexlib:PromptingTextInput", "promptingTextInput1", 336.0, 96.0, Some(220.0), Some(28.0));
        add("flexlib:HSlider", "hSlider1", 336.0, 144.0, Some(220.0), Some(28.0));
        add("mx:CheckBox", "checkBox1", 336.0, 184.0, Some(180.0), Some(24.0));
        add("mx:ComboBox", "comboBox1", 40.0, 208.0, Some(200.0), Some(28.0));
        add("mx:List", "list1", 40.0, 256.0, Some(200.0), Some(140.0));
        add("flexlib:SuperTabNavigator", "superTabNavigator1", 280.0, 248.0, Some(360.0), Some(200.0));
        add("mx:Panel", "panel1", 656.0, 32.0, Some(110.0), Some(80.0));
        // Demo values
        if let Some(w) = doc.widgets.iter_mut().find(|w| w.tag == "flexlib:WindowShade") {
            w.text = "Toolbox".into();
        }
        if let Some(w) = doc.widgets.iter_mut().find(|w| w.tag == "mx:CheckBox") {
            w.text = "Snap to grid".into();
            w.selected = true;
        }
        if let Some(w) = doc.widgets.iter_mut().find(|w| w.tag == "mx:Panel") {
            w.text = "Inspector".into();
            w.width = 100.0;
            w.height = 60.0;
        }
        doc
    }

    /// Build the optional document-root component used by preview and root layout.
    /// Application remains the implicit stage and therefore has no Widget wrapper.
    pub fn root_container(&self) -> Option<Widget> {
        if is_application_root(&self.root_tag) {
            return None;
        }
        let entry = find(&self.root_tag)?;
        let mut root = Widget::from_catalog(entry, "root".to_string());
        root.x = 0.0;
        root.y = 0.0;
        root.width = self.width;
        root.height = self.height;
        root.children = self.widgets.clone();
        for (key, value) in &self.root_attrs {
            match key.as_str() {
                "title" | "label" => root.text = value.clone(),
                "visible" => {
                    if let Ok(visible) = parse_bool(value) {
                        root.visible = visible;
                    }
                }
                "enabled" => {
                    if let Ok(enabled) = parse_bool(value) {
                        root.enabled = enabled;
                    }
                }
                _ => {}
            }
        }
        Some(root)
    }

    pub fn id_exists(&self, id: &str) -> bool {
        fn rec(ws: &[Widget], id: &str) -> bool {
            ws.iter().any(|w| w.id == id || rec(&w.children, id))
        }
        rec(&self.widgets, id)
    }

    pub fn make_unique_id(&self, entry: &CatalogEntry) -> String {
        for n in 1..100_000 {
            let id = format!("{}{}", entry.id_prefix, n);
            if !self.id_exists(&id) {
                return id;
            }
        }
        format!("item{}", self.flat_count() + 1)
    }

    pub fn snap_value(&self, v: f32) -> f32 {
        if self.snap_to_grid && self.grid_size >= 1.0 {
            (v / self.grid_size).round() * self.grid_size
        } else {
            v.round()
        }
    }

    pub fn clamp_widget(&self, w: &mut Widget) {
        clamp_widget_in(w, self.width, self.height);
    }

    /// 平铺（前序）遍历所有组件，返回从顶层到该组件的索引路径。
    pub fn flat_paths(&self) -> Vec<Vec<usize>> {
        fn rec(ws: &[Widget], prefix: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
            for (i, w) in ws.iter().enumerate() {
                prefix.push(i);
                out.push(prefix.clone());
                rec(&w.children, prefix, out);
                prefix.pop();
            }
        }
        let mut out = Vec::new();
        let mut prefix = Vec::new();
        rec(&self.widgets, &mut prefix, &mut out);
        out
    }

    pub fn flat_count(&self) -> usize {
        fn rec(ws: &[Widget]) -> usize {
            ws.iter().map(|w| 1 + rec(&w.children)).sum()
        }
        rec(&self.widgets)
    }

    pub fn flat_widgets(&self) -> Vec<&Widget> {
        fn rec<'a>(ws: &'a [Widget], out: &mut Vec<&'a Widget>) {
            for w in ws {
                out.push(w);
                rec(&w.children, out);
            }
        }
        let mut out = Vec::new();
        rec(&self.widgets, &mut out);
        out
    }

    pub fn widget_path(&self, flat: usize) -> Option<Vec<usize>> {
        self.flat_paths().into_iter().nth(flat)
    }

    pub fn widget_by_path(&self, path: &[usize]) -> Option<&Widget> {
        let (first, rest) = path.split_first()?;
        let mut w = self.widgets.get(*first)?;
        for &i in rest {
            w = w.children.get(i)?;
        }
        Some(w)
    }

    pub fn widget_by_path_mut(&mut self, path: &[usize]) -> Option<&mut Widget> {
        fn rec<'a>(ws: &'a mut [Widget], path: &[usize]) -> Option<&'a mut Widget> {
            let (first, rest) = path.split_first()?;
            let w = ws.get_mut(*first)?;
            if rest.is_empty() {
                Some(w)
            } else {
                rec(&mut w.children, rest)
            }
        }
        rec(&mut self.widgets, path)
    }

    pub fn widget_by_index(&self, flat: usize) -> Option<&Widget> {
        let path = self.widget_path(flat)?;
        self.widget_by_path(&path)
    }

    pub fn parent_bounds(&self, path: &[usize]) -> (f32, f32, f32, f32, Option<ContainerKind>) {
        if path.len() <= 1 {
            (0.0, 0.0, self.width, self.height, container_kind(&self.root_tag))
        } else {
            match self.widget_by_path(&path[..path.len() - 1]) {
                Some(p) => (p.x, p.y, p.width, p.height, container_kind(&p.tag)),
                None => (0.0, 0.0, self.width, self.height, None),
            }
        }
    }

    /// 在 `parent`（None 表示舞台顶层）的末尾追加一个子组件；返回前序扁平索引。
    pub fn insert_child(&mut self, parent: Option<&[usize]>, widget: Widget) -> bool {
        match parent {
            None => {
                self.widgets.push(widget);
                true
            }
            Some(p) => match self.widget_by_path_mut(p) {
                Some(parent_w) => {
                    parent_w.children.push(widget);
                    true
                }
                None => false,
            },
        }
    }

    pub fn insert_widget_at(&mut self, parent: Option<&[usize]>, index: usize, widget: Widget) -> bool {
        match parent {
            None => {
                let idx = index.min(self.widgets.len());
                self.widgets.insert(idx, widget);
                true
            }
            Some(p) => match self.widget_by_path_mut(p) {
                Some(parent_w) => {
                    let idx = index.min(parent_w.children.len());
                    parent_w.children.insert(idx, widget);
                    true
                }
                None => false,
            },
        }
    }

    pub fn remove_widget_at(&mut self, path: &[usize]) -> Option<Widget> {
        fn rec(ws: &mut Vec<Widget>, path: &[usize]) -> Option<Widget> {
            let (first, rest) = path.split_first()?;
            if rest.is_empty() {
                if *first < ws.len() {
                    Some(ws.remove(*first))
                } else {
                    None
                }
            } else {
                let w = ws.get_mut(*first)?;
                rec(&mut w.children, rest)
            }
        }
        rec(&mut self.widgets, path)
    }

    /// 递归平移组件及其所有后代（用于拖动/微调容器）。
    pub fn translate_subtree(w: &mut Widget, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        w.x += dx;
        w.y += dy;
        for c in &mut w.children {
            Self::translate_subtree(c, dx, dy);
        }
    }

    /// 子组件相对父容器的位置变化后，重新计算流式布局容器中的子组件绝对坐标。
    pub fn reflow_all(&mut self) {
        fn resolve(w: &mut Widget, parent_w: f32, parent_h: f32) {
            if let Some(percent) = w.width_percent {
                w.width = parent_w * percent / 100.0;
            }
            if let Some(percent) = w.height_percent {
                w.height = parent_h * percent / 100.0;
            }
        }
        fn layout(w: &mut Widget, parent_w: f32, parent_h: f32) {
            resolve(w, parent_w, parent_h);
            if let Some(kind) = container_kind(&w.tag) {
                layout_children(w, kind);
            }
            for c in &mut w.children {
                layout(c, w.width, w.height);
            }
        }
        let (width, height) = (self.width, self.height);
        if let Some(mut root) = self.root_container() {
            if let Some(kind) = container_kind(&root.tag) {
                for child in &mut root.children {
                    resolve(child, width, height);
                }
                layout_children(&mut root, kind);
                self.widgets = root.children;
            }
        }
        for w in &mut self.widgets {
            layout(w, width, height);
        }
    }

    /// 将顶层组件夹紧到舞台、绝对定位容器的子组件夹紧到父容器，并平移被夹紧的子树。
    pub fn clamp_all(&mut self) {
        fn rec(ws: &mut [Widget], rect: (f32, f32, f32, f32), parent: Option<ContainerKind>) {
            for w in ws {
                let should_clamp = match parent {
                    None | Some(ContainerKind::Absolute) => true,
                    _ => false,
                };
                if should_clamp {
                    let old = (w.x, w.y);
                    clamp_widget_in_rect(w, rect.0, rect.1, rect.2, rect.3);
                    let (dx, dy) = (w.x - old.0, w.y - old.1);
                    if dx != 0.0 || dy != 0.0 {
                        for c in &mut w.children {
                            DesignerDoc::translate_subtree(c, dx, dy);
                        }
                    }
                }
                let kind = container_kind(&w.tag);
                let child_rect = (w.x, w.y, w.width, w.height);
                if kind.is_some() {
                    rec(&mut w.children, child_rect, kind);
                }
            }
        }
        let (ww, hh) = (self.width, self.height);
        rec(
            &mut self.widgets,
            (0.0, 0.0, ww, hh),
            container_kind(&self.root_tag),
        );
    }

    /// 在舞台坐标 `(drop_x, drop_y)` 处居中投放新组件（顶层，自动吸附网格并限制在舞台内）。
    pub fn add_from_catalog(
        &mut self,
        tag: &str,
        drop_x: f32,
        drop_y: f32,
    ) -> Result<usize, String> {
        let entry = find(tag).ok_or_else(|| format!("Unknown component {tag}"))?;
        let id = self.make_unique_id(entry);
        let mut widget = Widget::from_catalog(entry, id);
        widget.x = drop_x - widget.width * 0.5;
        widget.y = drop_y - widget.height * 0.5;
        widget.x = self.snap_value(widget.x);
        widget.y = self.snap_value(widget.y);
        self.clamp_widget(&mut widget);
        self.widgets.push(widget);
        Ok(self.widgets.len() - 1)
    }

    /// 在指定容器（None = 舞台顶层）内投放新组件；流式容器会按布局重新排列。
    /// 返回新组件在前序扁平列表中的索引。
    pub fn add_in_container(
        &mut self,
        tag: &str,
        parent: Option<&[usize]>,
        drop_x: f32,
        drop_y: f32,
    ) -> Result<usize, String> {
        let entry = find(tag).ok_or_else(|| format!("Unknown component {tag}"))?;
        let id = self.make_unique_id(entry);
        let new_id = id.clone();
        let mut widget = Widget::from_catalog(entry, id);
        let (ox, oy, ow, oh, kind) = match parent {
            None => (0.0, 0.0, self.width, self.height, None),
            Some(p) => {
                let pw = self
                    .widget_by_path(p)
                    .ok_or_else(|| "Drop target container no longer exists".to_string())?;
                (pw.x, pw.y, pw.width, pw.height, container_kind(&pw.tag))
            }
        };
        widget.x = self.snap_value(drop_x - widget.width * 0.5);
        widget.y = self.snap_value(drop_y - widget.height * 0.5);
        match kind {
            None | Some(ContainerKind::Absolute) => {
                clamp_widget_in_rect(&mut widget, ox, oy, ow, oh);
            }
            _ => {
                // 流式布局坐标由 reflow_all 决定；先保证有限值。
                if !widget.x.is_finite() {
                    widget.x = ox;
                }
                if !widget.y.is_finite() {
                    widget.y = oy;
                }
            }
        }
        if !self.insert_child(parent, widget) {
            return Err("Drop target container no longer exists".into());
        }
        self.reflow_all();
        self.find_index(&new_id)
            .ok_or_else(|| "Added component disappeared".to_string())
    }

    /// 查找最近的可见容器路径（用于工具箱拖放落点）；无容器时返回 None（舞台顶层）。
    pub fn drop_target_at(&self, x: f32, y: f32) -> Option<Vec<usize>> {
        fn rec(ws: &[Widget], prefix: &[usize], x: f32, y: f32) -> Option<Vec<usize>> {
            for (i, w) in ws.iter().enumerate().rev() {
                if !w.visible || x < w.x || x > w.right() || y < w.y || y > w.bottom() {
                    continue;
                }
                let mut path = prefix.to_vec();
                path.push(i);
                if let Some(deeper) = rec(&w.children, &path, x, y) {
                    return Some(deeper);
                }
                if w.is_container() {
                    return Some(path);
                }
            }
            None
        }
        rec(&self.widgets, &[], x, y)
    }

    /// 查找落点容器，但跳过 `exclude` 路径对应的组件子树（拖动该组件自身时用）。
    pub fn drop_target_excluding(
        &self,
        x: f32,
        y: f32,
        exclude: &[usize],
    ) -> Option<Vec<usize>> {
        fn rec(
            ws: &[Widget],
            prefix: &[usize],
            exclude: &[usize],
            x: f32,
            y: f32,
        ) -> Option<Vec<usize>> {
            for (i, w) in ws.iter().enumerate().rev() {
                let mut path = prefix.to_vec();
                path.push(i);
                if path.as_slice() == exclude {
                    continue;
                }
                if !w.visible || x < w.x || x > w.right() || y < w.y || y > w.bottom() {
                    continue;
                }
                if let Some(deeper) = rec(&w.children, &path, exclude, x, y) {
                    return Some(deeper);
                }
                if w.is_container() {
                    return Some(path);
                }
            }
            None
        }
        rec(&self.widgets, &[], exclude, x, y)
    }

    /// 把组件子树从原位置移到新父容器（None = 舞台顶层），保留绝对坐标并夹紧到新父容器。
    pub fn move_widget_to_parent(&mut self, path: &[usize], target: Option<&[usize]>) -> Option<usize> {
        let target_id = match target {
            Some(p) => self.widget_by_path(p).map(|w| w.id.clone()),
            None => None,
        };
        let mut w = self.remove_widget_at(path)?;
        let new_id = w.id.clone();
        let (ox, oy, ow, oh, kind) = match (&target_id, target) {
            (Some(id), Some(_)) => {
                let idx = self.find_index(id)?;
                let p = self.widget_path(idx)?;
                let parent = self.widget_by_path(&p)?;
                (parent.x, parent.y, parent.width, parent.height, container_kind(&parent.tag))
            }
            _ => (0.0, 0.0, self.width, self.height, None),
        };
        match kind {
            None | Some(ContainerKind::Absolute) => {
                let old = (w.x, w.y);
                clamp_widget_in_rect(&mut w, ox, oy, ow, oh);
                let (dx, dy) = (w.x - old.0, w.y - old.1);
                if dx != 0.0 || dy != 0.0 {
                    for c in &mut w.children {
                        Self::translate_subtree(c, dx, dy);
                    }
                }
            }
            _ => {}
        }
        let target_path = match target_id {
            Some(id) => self.find_index(&id).and_then(|idx| self.widget_path(idx)),
            None => None,
        };
        if !self.insert_child(target_path.as_deref(), w) {
            return None;
        }
        self.reflow_all();
        self.find_index(&new_id)
    }

    /// 按父子层级做命中测试：子组件优先于父容器，同层后绘制的优先。
    pub fn hit_test(&self, x: f32, y: f32) -> Option<usize> {
        fn rec(ws: &[Widget], counter: &mut usize, x: f32, y: f32) -> Option<usize> {
            for w in ws {
                let self_idx = *counter;
                *counter += 1;
                let inside = w.visible
                    && x >= w.x
                    && x <= w.right()
                    && y >= w.y
                    && y <= w.bottom();
                if inside {
                    if let Some(hit) = rec(&w.children, counter, x, y) {
                        return Some(hit);
                    }
                    return Some(self_idx);
                }
                if let Some(hit) = rec(&w.children, counter, x, y) {
                    return Some(hit);
                }
            }
            None
        }
        let mut counter = 0usize;
        rec(&self.widgets, &mut counter, x, y)
    }

    /// 兼容旧接口：按层级命中测试（无嵌套时与顶层逆序查找一致）。
    pub fn widget_at(&self, x: f32, y: f32) -> Option<usize> {
        self.hit_test(x, y)
    }

    /// 在整个组件树中按 id 查找前序扁平索引。
    pub fn find_index(&self, id: &str) -> Option<usize> {
        let paths = self.flat_paths();
        for (idx, path) in paths.iter().enumerate() {
            if self.widget_by_path(path).map(|w| w.id == id).unwrap_or(false) {
                return Some(idx);
            }
        }
        None
    }

    /// 修改文档级属性；返回是否发生变化。
    pub fn set_doc_property(&mut self, key: &str, value: &str) -> Result<bool, String> {
        let before = self.clone();
        match key {
            "rootTag" | "root" => {
                let tag = value.trim();
                let canonical = canonical_root_tag(tag)
                    .ok_or_else(|| format!("Unsupported root element: {tag}"))?;
                if !is_application_root(&canonical)
                    && container_kind(&canonical).is_none()
                    && !self.widgets.is_empty()
                {
                    return Err(format!("Root <{canonical}> does not support child components"));
                }
                self.root_tag = canonical;
                self.reflow_all();
            }
            "width" => {
                let v = value
                    .trim()
                    .parse::<f32>()
                    .map_err(|_| "Width must be a number".to_string())?;
                self.width = v.clamp(320.0, 1400.0).round();
                self.reflow_all();
                self.clamp_all();
                self.reflow_all();
            }
            "height" => {
                let v = value
                    .trim()
                    .parse::<f32>()
                    .map_err(|_| "Height must be a number".to_string())?;
                self.height = v.clamp(240.0, 1000.0).round();
                self.reflow_all();
                self.clamp_all();
                self.reflow_all();
            }
            "background" => {
                self.background = normalize_color_hex(value)
                    .ok_or_else(|| format!("Invalid background color: {value}"))?;
            }
            "gridSize" => {
                let v = value
                    .trim()
                    .parse::<f32>()
                    .map_err(|_| "Grid size must be a number".to_string())?;
                self.grid_size = v.clamp(2.0, 64.0).round();
            }
            "showGrid" => {
                self.show_grid = parse_bool(value)?;
            }
            "snapToGrid" => {
                self.snap_to_grid = parse_bool(value)?;
            }
            _ => return Err(format!("Unknown document property: {key}")),
        }
        Ok(self != &before)
    }

    pub fn mxml(&self) -> String {
        crate::mxml::serialize(self)
    }

    /// 当前选中组件的信息 JSON 片段（供右侧属性面板重建字段）。
    pub fn selected_json(&self, index: usize) -> String {
        let Some(w) = self.widget_by_index(index) else {
            return "null".into();
        };
        let entry = w.entry();
        let items: Vec<String> = w.items.iter().map(|s| json::quote(s)).collect();
        format!(
            concat!(
                "{{\"index\":{},\"id\":{},\"tag\":{},\"className\":{},\"label\":{},",
                "\"x\":{},\"y\":{},\"width\":{},\"height\":{},\"widthPercent\":{},\"heightPercent\":{},",
                "\"text\":{},\"textProp\":{},\"textLabel\":{},\"supportsText\":{},",
                "\"prompt\":{},\"promptProp\":{},\"promptLabel\":{},\"supportsPrompt\":{},",
                "\"fontSize\":{},\"supportsFontSize\":{},",
                "\"visible\":{},\"enabled\":{},",
                "\"items\":[{}],\"supportsItems\":{},\"itemsLabel\":{},",
                "\"selectedIndex\":{},\"supportsSelectedIndex\":{},",
                "\"selected\":{},\"supportsSelected\":{},",
                "\"value\":{},\"minimum\":{},\"maximum\":{},\"stepSize\":{},\"supportsRange\":{},",
                "\"color\":{},\"supportsColor\":{}}}"
            ),
            index,
            json::quote(&w.id),
            json::quote(&w.tag),
            json::quote(entry.map(|e| e.class_name).unwrap_or("")),
            json::quote(entry.map(|e| e.label).unwrap_or(&w.tag)),
            json::number_f32(w.x),
            json::number_f32(w.y),
            json::number_f32(w.width),
            json::number_f32(w.height),
            optional_percent(w.width_percent),
            optional_percent(w.height_percent),
            json::quote(&w.text),
            json::quote(entry.map(|e| e.text_prop).unwrap_or("")),
            json::quote(entry.map(|e| e.text_label).unwrap_or("Text")),
            json::bool_json(entry.map(|e| e.supports_text).unwrap_or(false)),
            json::quote(&w.prompt),
            json::quote(entry.map(|e| e.prompt_prop).unwrap_or("")),
            json::quote(entry.map(|e| e.prompt_label).unwrap_or("Prompt")),
            json::bool_json(entry.map(|e| e.supports_prompt).unwrap_or(false)),
            json::number_f32(w.font_size),
            json::bool_json(entry.map(|e| e.supports_font_size).unwrap_or(false)),
            json::bool_json(w.visible),
            json::bool_json(w.enabled),
            items.join(","),
            json::bool_json(entry.map(|e| e.supports_items).unwrap_or(false)),
            json::quote(entry.map(|e| e.items_label).unwrap_or("Items")),
            w.selected_index,
            json::bool_json(entry.map(|e| e.supports_selected_index).unwrap_or(false)),
            json::bool_json(w.selected),
            json::bool_json(entry.map(|e| e.supports_selected).unwrap_or(false)),
            json::number_f64(w.value),
            json::number_f64(w.minimum),
            json::number_f64(w.maximum),
            json::number_f64(w.step_size),
            json::bool_json(entry.map(|e| e.supports_range).unwrap_or(false)),
            json::quote(&w.color),
            json::bool_json(entry.map(|e| e.supports_color).unwrap_or(false)),
        )
    }
}

fn layout_children(w: &mut Widget, kind: ContainerKind) {
    let px = w.x;
    let py = w.y;
    match kind {
        ContainerKind::Absolute => {}
        ContainerKind::Stack => {
            for c in &mut w.children {
                c.x = px;
                c.y = py;
            }
        }
        ContainerKind::Panel => {
            let mut y = py + 24.0;
            for c in &mut w.children {
                if !c.visible {
                    continue;
                }
                c.x = px;
                c.y = y;
                y += c.height;
            }
        }
        ContainerKind::WindowShade => {
            let mut y = py + 22.0;
            for c in &mut w.children {
                if !c.visible {
                    continue;
                }
                c.x = px;
                c.y = y;
                y += c.height;
            }
        }
        ContainerKind::VBox => {
            let gap = 6.0;
            let mut y = py;
            for c in &mut w.children {
                if !c.visible {
                    continue;
                }
                c.x = px;
                c.y = y;
                y += c.height + gap;
            }
        }
        ContainerKind::HBox => {
            let gap = 8.0;
            let mut x = px;
            for c in &mut w.children {
                if !c.visible {
                    continue;
                }
                c.x = x;
                c.y = py;
                x += c.width + gap;
            }
        }
        ContainerKind::FormItem => {
            let label_h = if w.text.is_empty() {
                0.0
            } else {
                14.4
            };
            let mut y = py + label_h;
            for c in &mut w.children {
                if !c.visible {
                    continue;
                }
                c.x = px;
                c.y = y;
                y += c.height;
            }
        }
        ContainerKind::Tile => {
            let gap = 6.0;
            let visible: Vec<(usize, f32, f32)> = w
                .children
                .iter()
                .enumerate()
                .filter(|(_, c)| c.visible)
                .map(|(i, c)| (i, c.width, c.height))
                .collect();
            let cols = 2usize;
            let rows = (visible.len() + cols - 1) / cols;
            let mut col_w = [0.0f32; 2];
            let mut row_h = vec![0.0f32; rows];
            for (n, &(_, cw, ch)) in visible.iter().enumerate() {
                let r = n / cols;
                let col = n % cols;
                col_w[col] = col_w[col].max(cw);
                row_h[r] = row_h[r].max(ch);
            }
            let mut y = py;
            for r in 0..rows {
                let mut x = px;
                for col in 0..cols {
                    if let Some(&(idx, _, _)) = visible.get(r * cols + col) {
                        let c = &mut w.children[idx];
                        c.x = x;
                        c.y = y;
                        x += col_w[col] + gap;
                    }
                }
                y += row_h[r] + gap;
            }
        }
        ContainerKind::Flow => {
            let h_gap = 8.0;
            let v_gap = 6.0;
            let inner_w = w.width.max(0.0);
            let items: Vec<(usize, f32, f32)> = w
                .children
                .iter()
                .enumerate()
                .filter(|(_, c)| c.visible)
                .map(|(i, c)| (i, c.width, c.height))
                .collect();
            let mut rows: Vec<Vec<(usize, f32, f32)>> = Vec::new();
            let mut row_heights: Vec<f32> = Vec::new();
            let mut cur: Vec<(usize, f32, f32)> = Vec::new();
            let mut cur_h = 0.0f32;
            let mut cur_x = 0.0f32;
            for it in items {
                if !cur.is_empty() && cur_x + it.1 > inner_w {
                    rows.push(std::mem::take(&mut cur));
                    row_heights.push(cur_h);
                    cur_h = 0.0;
                    cur_x = 0.0;
                }
                cur_x += it.1 + h_gap;
                cur_h = cur_h.max(it.2);
                cur.push(it);
            }
            if !cur.is_empty() {
                rows.push(cur);
                row_heights.push(cur_h);
            }
            let mut y_local = 0.0f32;
            for (ri, row) in rows.iter().enumerate() {
                let mut x_local = 0.0f32;
                for &(idx, cw, _ch) in row {
                    let c = &mut w.children[idx];
                    c.x = px + x_local.floor();
                    c.y = py + y_local.floor();
                    x_local += cw + h_gap;
                }
                y_local += row_heights[ri] + v_gap;
            }
        }
    }
}

pub fn parse_bool(value: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(format!("Invalid boolean value: {value}")),
    }
}

/// 拆分属性面板里多行 Items 文本；单行带逗号时也兼容逗号分隔。
pub fn parse_items(value: &str) -> Vec<String> {
    let raw: Vec<&str> = if !value.contains('\n') && value.contains(',') {
        value.split(',').collect()
    } else {
        value.lines().collect()
    };
    raw.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// 规范化 `#rgb` / `#rrggbb` / `0xrrggbb` 为小写 `#rrggbb`。
pub fn normalize_color_hex(input: &str) -> Option<String> {
    let t = input.trim();
    let hex = if let Some(s) = t.strip_prefix('#') {
        s
    } else if let Some(s) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        s
    } else {
        return None;
    };
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let expanded = match hex.len() {
        3 => {
            let mut s = String::with_capacity(6);
            for ch in hex.chars() {
                s.push(ch);
                s.push(ch);
            }
            s
        }
        6 => hex.to_string(),
        _ => return None,
    };
    Some(format!("#{}", expanded.to_ascii_lowercase()))
}

/// 校验 MXML/设计器组件 id：字母或下划线开头，仅含 ASCII 字母数字、`_`、`-`。
pub fn is_valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// 颜色十六进制转 0xFFRRGGBB。
pub fn color_argb(hex: &str) -> Option<u32> {
    let norm = normalize_color_hex(hex)?;
    let v = u32::from_str_radix(&norm[1..], 16).ok()?;
    Some(0xFF00_0000 | v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_from_catalog_centers_snaps_and_clamps() {
        let mut doc = DesignerDoc::new_empty();
        let idx = doc
            .add_from_catalog("flexlib:CanvasButton", 100.0, 100.0)
            .unwrap();
        let w = &doc.widgets[idx];
        assert_eq!(w.id, "canvasButton1");
        assert_eq!((w.x, w.y), (32.0, 80.0));
        assert_eq!(w.width, 140.0);
        assert_eq!(w.height, 36.0);
        let idx2 = doc
            .add_from_catalog("flexlib:CanvasButton", 5.0, 5.0)
            .unwrap();
        let w2 = &doc.widgets[idx2];
        assert_eq!(w2.id, "canvasButton2");
        assert!(w2.x >= 0.0 && w2.y >= 0.0);
        assert!(doc.add_from_catalog("flexlib:NoSuch", 0.0, 0.0).is_err());
    }

    #[test]
    fn nested_tree_helpers_find_and_hit_test() {
        let mut doc = DesignerDoc::new_empty();
        let canvas_idx = doc.add_from_catalog("mx:Canvas", 200.0, 200.0).unwrap();
        let canvas_id = doc.widgets[canvas_idx].id.clone();
        let child_idx = doc
            .add_in_container("mx:Button", Some(&[canvas_idx]), 200.0, 200.0)
            .unwrap();
        assert_eq!(doc.widgets[0].children.len(), 1);
        assert_eq!(doc.flat_count(), 2);
        assert_eq!(child_idx, 1);
        let child_id = doc.widgets[0].children[0].id.clone();
        assert_eq!(doc.find_index(&child_id), Some(1));
        assert_eq!(doc.find_index(&canvas_id), Some(0));
        assert_eq!(doc.widget_path(1), Some(vec![0, 0]));
        let child = doc.widget_by_index(1).unwrap();
        let cx = child.x + child.width * 0.5;
        let cy = child.y + child.height * 0.5;
        assert_eq!(doc.hit_test(cx, cy), Some(1));
        assert_eq!(doc.drop_target_at(cx, cy), Some(vec![0]));
        // 画布空白处命中画布本身
        let canvas = &doc.widgets[0];
        assert_eq!(doc.hit_test(canvas.x + 2.0, canvas.y + 2.0), Some(0));
    }

    #[test]
    fn color_normalization_and_items_parsing() {
        assert_eq!(normalize_color_hex("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_color_hex("0x12FF00").as_deref(), Some("#12ff00"));
        assert!(normalize_color_hex("red").is_none());
        assert_eq!(parse_items("A\nB\n\n C "), vec!["A", "B", "C"]);
        assert_eq!(parse_items("A, B, C"), vec!["A", "B", "C"]);
    }

    #[test]
    fn demo_document_contains_flexlib_components() {
        let doc = DesignerDoc::new_demo();
        assert!(doc.widgets.iter().any(|w| w.tag == "flexlib:CanvasButton"));
        assert!(doc.widgets.iter().any(|w| w.tag == "flexlib:SuperTabNavigator"));
        assert!(!doc.mxml().is_empty());
    }
}
