//! flexlib.mdi.managers.MDIManager：MDI 窗口集合管理、焦点层叠、拖动/缩放、
//! 吸附、平铺、层叠与最小化托盘布局。

use crate::flexlib::containers::mdi::{MDIWindow, MDIWindowHit};
use crate::flexlib::mdi::containers::MDIResizeHandle;
use crate::flexlib::mdi::effect_classes::MDIGroupEffectItem;

/// 一次进行中的窗口拖动/缩放会话。
#[derive(Clone, Debug)]
pub struct MDIDragSession {
    /// 窗口在 `MDIManager::window_list` 中的稳定索引。
    pub window: usize,
    /// `None` 表示标题栏拖动；`Some(handle)` 表示缩放手柄（[`MDIResizeHandle`] 常量）。
    pub handle: Option<&'static str>,
    /// 按下时的画布指针坐标。
    pub start_pointer: (f32, f32),
    /// 拖动开始时指针相对窗口左上角的偏移（标题栏拖动使用）。
    pub grab_offset: (f32, f32),
    /// 按下时的窗口矩形 `(x, y, width, height)`。
    pub original_rect: (f32, f32, f32, f32),
}

/// MDI 窗口管理器（无显示列表依赖，便于直接驱动 `UiRoot`/测试）。
#[derive(Clone, Debug)]
pub struct MDIManager {
    pub container_width: f32,
    pub container_height: f32,
    pub window_list: Vec<MDIWindow>,
    /// 窗口索引按从底到顶的层叠顺序排列（末尾最上层）。
    pub z_order: Vec<usize>,
    /// 当前拥有焦点的窗口索引。
    pub active: Option<usize>,
    pub tile_minimize: bool,
    pub tile_minimize_width: f32,
    pub show_minimized_tiles: bool,
    pub snap_distance: f32,
    pub tile_padding: f32,
    pub min_tile_padding: f32,
    pub enforce_boundaries: bool,
    /// 当前效果描述符的名称与时长（Legacy `effects: IMDIEffectsDescriptor`，
    /// Rust 侧以名称/时长记录，实际计划由描述符类型生成）。
    pub effects_name: String,
    pub effects_duration: f32,
}

impl Default for MDIManager {
    fn default() -> Self {
        Self::new(800.0, 600.0)
    }
}

impl MDIManager {
    pub const CONTEXT_MENU_LABEL_TILE: &'static str = "Tile";
    pub const CONTEXT_MENU_LABEL_TILE_FILL: &'static str = "Tile + Fill";
    pub const CONTEXT_MENU_LABEL_CASCADE: &'static str = "Cascade";
    pub const CONTEXT_MENU_LABEL_SHOW_ALL: &'static str = "Show All Windows";

    pub fn new(container_width: f32, container_height: f32) -> Self {
        Self {
            container_width: container_width.max(1.0),
            container_height: container_height.max(1.0),
            window_list: Vec::new(),
            z_order: Vec::new(),
            active: None,
            tile_minimize: true,
            tile_minimize_width: 200.0,
            show_minimized_tiles: false,
            snap_distance: 0.0,
            tile_padding: 8.0,
            min_tile_padding: 5.0,
            enforce_boundaries: true,
            effects_name: "MDIEffectsDescriptorBase".to_string(),
            effects_duration: 10.0,
        }
    }

    /// Legacy `MDIManager.global`：进程级默认管理器单例。
    pub fn global() -> &'static MDIManager {
        static GLOBAL: std::sync::OnceLock<MDIManager> = std::sync::OnceLock::new();
        GLOBAL.get_or_init(|| MDIManager::new(800.0, 600.0))
    }

    /// 设置效果描述符（记录名称与时长）。
    pub fn set_effects(&mut self, name: impl Into<String>, duration: f32) {
        self.effects_name = name.into();
        self.effects_duration = duration;
    }

    /// Legacy `position(window)`：按窗口序号阶梯排布（与 `add` 的默认位置一致）。
    pub fn position(&mut self, index: usize) {
        if let Some(w) = self.window_list.get_mut(index) {
            let px = index as f32 * 30.0;
            let py = index as f32 * 30.0;
            w.x = if px + w.width > self.container_width { 40.0 } else { px };
            w.y = if py + w.height > self.container_height { 40.0 } else { py };
        }
    }

    /// Legacy `addContextMenu(window, contextMenu)`：为窗口附加管理器上下文菜单。
    pub fn add_context_menu(&mut self, index: usize) -> Vec<&'static str> {
        if index < self.window_list.len() {
            self.context_menu_items()
        } else {
            Vec::new()
        }
    }

    /// Legacy `addContextMenu`：管理器级上下文菜单项（平铺/层叠/显示全部）。
    pub fn context_menu_items(&self) -> Vec<&'static str> {
        vec![
            Self::CONTEXT_MENU_LABEL_TILE,
            Self::CONTEXT_MENU_LABEL_TILE_FILL,
            Self::CONTEXT_MENU_LABEL_CASCADE,
            Self::CONTEXT_MENU_LABEL_SHOW_ALL,
        ]
    }

    /// Legacy `executeDefaultBehavior`：按管理器事件类型执行默认布局动作。
    /// 返回受影响的窗口索引（tile/cascade 为全部打开窗口，showAll 为最小化窗口）。
    pub fn execute_default_behavior(&mut self, event_type: &str) -> Vec<usize> {
        use crate::flexlib::mdi::events::MDIManagerEvent;
        match event_type {
            MDIManagerEvent::TILE => {
                let open = self.get_open_window_list();
                self.tile(false, 0.0);
                open
            }
            MDIManagerEvent::CASCADE => {
                let open = self.get_open_window_list();
                self.cascade();
                open
            }
            _ if event_type == Self::CONTEXT_MENU_LABEL_SHOW_ALL
                || event_type == "showAll" =>
            {
                let minimized: Vec<usize> = self
                    .window_list
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| w.minimized)
                    .map(|(i, _)| i)
                    .collect();
                self.show_all_windows();
                minimized
            }
            _ => Vec::new(),
        }
    }

    /// 调整容器尺寸；开启边界约束时同步夹紧窗口并重排最小化托盘。
    pub fn resize_container(self, container_width: f32, container_height: f32) -> Self {
        let mut m = self;
        m.container_width = container_width.max(1.0);
        m.container_height = container_height.max(1.0);
        if m.enforce_boundaries {
            let (cw, ch) = (m.container_width, m.container_height);
            for w in &mut m.window_list {
                if w.minimized {
                    continue;
                }
                if w.x + w.width > cw {
                    w.x = (cw - w.width).max(0.0);
                }
                if w.y + w.height > ch {
                    w.y = (ch - w.height).max(0.0);
                }
            }
        }
        m.retile_minimized();
        m
    }

    fn sync_focus(&mut self) {
        let active = self.active;
        for (i, w) in self.window_list.iter_mut().enumerate() {
            w.has_focus = Some(i) == active;
        }
    }

    /// 把窗口放入管理器但不改变其位置（对应 MXML 中已指定 x/y 的窗口）。
    pub fn adopt(&mut self, mut window: MDIWindow) -> usize {
        let idx = self.window_list.len();
        window.has_focus = true;
        self.window_list.push(window);
        self.z_order.push(idx);
        self.active = Some(idx);
        self.sync_focus();
        idx
    }

    /// 添加窗口：默认位置按窗口数量阶梯排布（`count * 30`），超出容器则放到 (40, 40)，
    /// 并把新窗口置于最前（对应 Legacy `MDIManager.add/position/bringToFront`）。
    pub fn add(&mut self, mut window: MDIWindow) -> usize {
        let idx = self.window_list.len();
        let px = idx as f32 * 30.0;
        let py = idx as f32 * 30.0;
        window.x = if px + window.width > self.container_width { 40.0 } else { px };
        window.y = if py + window.height > self.container_height { 40.0 } else { py };
        window.minimized = false;
        window.maximized = false;
        window.show_controls = true;
        window.has_focus = true;
        self.window_list.push(window);
        self.z_order.push(idx);
        self.active = Some(idx);
        self.sync_focus();
        idx
    }

    /// 添加并居中（Legacy `addCenter`：add 后居中）。
    pub fn add_center(&mut self, window: MDIWindow) -> usize {
        let idx = self.add(window);
        self.center(idx);
        idx
    }

    pub fn manage(&mut self, window: MDIWindow) {
        if !self.window_list.iter().any(|w| w.title == window.title) {
            let idx = self.window_list.len();
            self.window_list.push(window);
            self.z_order.push(idx);
            if self.active.is_none() {
                self.active = Some(idx);
                self.sync_focus();
            }
        }
    }

    pub fn center(&mut self, index: usize) {
        let (cx, cy) = (self.container_width, self.container_height);
        if let Some(w) = self.window_list.get_mut(index) {
            w.x = (cx / 2.0 - w.width).max(0.0);
            w.y = (cy / 2.0 - w.height).max(0.0);
        }
    }

    pub fn abs_pos(&mut self, index: usize, x: f32, y: f32) {
        if let Some(w) = self.window_list.get_mut(index) {
            w.x = x;
            w.y = y;
        }
    }

    /// 把指定窗口置前（层叠顺序末尾）并设置焦点。
    pub fn bring_to_front(&mut self, index: usize) -> bool {
        if index >= self.window_list.len() {
            return false;
        }
        self.z_order.retain(|&i| i != index);
        self.z_order.push(index);
        self.active = Some(index);
        self.sync_focus();
        true
    }

    /// 当前活动窗口索引（合法时）。
    pub fn active_window(&self) -> Option<usize> {
        self.active.filter(|&i| i < self.window_list.len())
    }

    /// 按从底到顶的层叠顺序返回窗口索引。
    pub fn z_order(&self) -> &[usize] {
        &self.z_order
    }

    pub fn remove(&mut self, index: usize) -> Option<MDIWindow> {
        if index >= self.window_list.len() {
            return None;
        }
        let removed = self.window_list.remove(index);
        self.z_order.retain(|&i| i != index);
        for z in &mut self.z_order {
            if *z > index {
                *z -= 1;
            }
        }
        self.active = self.z_order.last().copied();
        self.sync_focus();
        self.retile_minimized();
        Some(removed)
    }

    pub fn remove_all(&mut self) {
        self.window_list.clear();
        self.z_order.clear();
        self.active = None;
    }

    /// 未最小化的窗口索引列表（按当前顺序）。
    pub fn get_open_window_list(&self) -> Vec<usize> {
        self.window_list
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.minimized)
            .map(|(i, _)| i)
            .collect()
    }

    /// 是否存在窗口正在被拖动或缩放。
    pub fn is_interacting(&self) -> bool {
        self.window_list.iter().any(|w| w.dragging || w.resizing)
    }

    /// 画布坐标命中测试：从最上层窗口向下查找，返回 `(窗口索引, 命中区域)`。
    /// 若命中窗口未激活，不在这里改变焦点（由调用方决定事件顺序）。
    pub fn hit_test(&self, x: f32, y: f32) -> Option<(usize, MDIWindowHit)> {
        for &idx in self.z_order.iter().rev() {
            let Some(w) = self.window_list.get(idx) else {
                continue;
            };
            let hit = w.hit_test(x - w.x, y - w.y);
            if hit != MDIWindowHit::Outside {
                return Some((idx, hit));
            }
        }
        None
    }

    /// 标题栏/窗口区域拖动（对应 Legacy `onTitleBarPress` + `onWindowMove`）。
    pub fn drag_window(
        &mut self,
        index: usize,
        session: &MDIDragSession,
        pointer_x: f32,
        pointer_y: f32,
    ) {
        let (cw, ch, enforce) = (
            self.container_width,
            self.container_height,
            self.enforce_boundaries,
        );
        if let Some(w) = self.window_list.get_mut(index) {
            if w.minimized || w.maximized || !w.draggable {
                return;
            }
            w.drag_to(
                pointer_x,
                pointer_y,
                session.grab_offset.0,
                session.grab_offset.1,
                cw,
                ch,
                enforce,
            );
        }
        self.snap_window(index, None);
    }

    /// 缩放手柄拖动（对应 Legacy `onResizeButtonPress` + `updateWindowSize`）。
    pub fn resize_window_with(
        &mut self,
        index: usize,
        session: &MDIDragSession,
        pointer_x: f32,
        pointer_y: f32,
    ) {
        let Some(handle) = session.handle else { return };
        let (cw, ch) = (self.container_width, self.container_height);
        if let Some(w) = self.window_list.get_mut(index) {
            if w.minimized || w.maximized || !w.resizable {
                return;
            }
            let dx = pointer_x - session.start_pointer.0;
            let dy = pointer_y - session.start_pointer.1;
            w.resize_from(
                handle,
                session.original_rect,
                dx,
                dy,
                pointer_x,
                pointer_y,
                cw,
                ch,
            );
        }
        self.snap_window(index, Some(handle));
    }

    fn calculate_snap_distance(edge1: f32, edge2: f32, current: f32, snap: f32) -> f32 {
        let gap = edge1 - edge2;
        if gap > -snap && gap < snap && (current.is_nan() || gap.abs() < current.abs()) {
            gap
        } else {
            current
        }
    }

    fn padded_bounds(w: &MDIWindow, tile_padding: f32, snap: f32) -> (f32, f32, f32, f32) {
        (
            w.x - tile_padding - snap / 2.0,
            w.y - tile_padding - snap / 2.0,
            w.width + tile_padding + snap,
            w.height + tile_padding + snap,
        )
    }

    /// 吸附：拖动或缩放窗口时，把最近的边对齐到其他窗口的边或边距
    /// （对应 Legacy `snapWindow`，要求 `snap_distance > 1`）。
    pub fn snap_window(&mut self, index: usize, handle: Option<&'static str>) {
        if self.snap_distance <= 1.0 {
            return;
        }
        let Some(drag) = self.window_list.get(index).cloned() else {
            return;
        };
        let pad = self.tile_padding;
        let snap = self.snap_distance;
        let (dx0, dy0, dw, dh) = Self::padded_bounds(&drag, pad, snap);
        let mut x_dist = f32::NAN;
        let mut y_dist = f32::NAN;
        for (j, other) in self.window_list.iter().enumerate() {
            if j == index {
                continue;
            }
            let (ox, oy, ow, oh) = Self::padded_bounds(other, pad, snap);
            let intersects = dx0 < ox + ow && ox < dx0 + dw && dy0 < oy + oh && oy < dy0 + dh;
            if !intersects {
                continue;
            }
            if handle.is_none() || handle.is_some_and(MDIResizeHandle::is_left) {
                x_dist = Self::calculate_snap_distance(
                    drag.x,
                    other.x + other.width + pad,
                    x_dist,
                    snap,
                );
                x_dist = Self::calculate_snap_distance(drag.x, other.x, x_dist, snap);
            }
            if handle.is_none() || handle.is_some_and(MDIResizeHandle::is_right) {
                x_dist = Self::calculate_snap_distance(
                    drag.x + drag.width,
                    other.x - pad,
                    x_dist,
                    snap,
                );
                x_dist = Self::calculate_snap_distance(
                    drag.x + drag.width,
                    other.x + other.width,
                    x_dist,
                    snap,
                );
            }
            if handle.is_none() || handle.is_some_and(MDIResizeHandle::is_top) {
                y_dist = Self::calculate_snap_distance(
                    drag.y,
                    other.y + other.height + pad,
                    y_dist,
                    snap,
                );
                y_dist = Self::calculate_snap_distance(drag.y, other.y, y_dist, snap);
            }
            if handle.is_none() || handle.is_some_and(MDIResizeHandle::is_bottom) {
                y_dist = Self::calculate_snap_distance(
                    drag.y + drag.height,
                    other.y - pad,
                    y_dist,
                    snap,
                );
                y_dist = Self::calculate_snap_distance(
                    drag.y + drag.height,
                    other.y + other.height,
                    y_dist,
                    snap,
                );
            }
        }
        let x_changed = !x_dist.is_nan();
        let y_changed = !y_dist.is_nan();
        let Some(w) = self.window_list.get_mut(index) else {
            return;
        };
        match handle {
            Some(MDIResizeHandle::LEFT) => {
                if x_changed {
                    w.x -= x_dist;
                    w.width += x_dist;
                }
            }
            Some(MDIResizeHandle::RIGHT) => {
                if x_changed {
                    w.width -= x_dist;
                }
            }
            Some(MDIResizeHandle::TOP) => {
                if y_changed {
                    w.y -= y_dist;
                    w.height += y_dist;
                }
            }
            Some(MDIResizeHandle::BOTTOM) => {
                if y_changed {
                    w.height -= y_dist;
                }
            }
            Some(MDIResizeHandle::TOP_LEFT) => {
                if x_changed {
                    w.x -= x_dist;
                    w.width += x_dist;
                }
                if y_changed {
                    w.y -= y_dist;
                    w.height += y_dist;
                }
            }
            Some(MDIResizeHandle::TOP_RIGHT) => {
                if x_changed {
                    w.width -= x_dist;
                }
                if y_changed {
                    w.y -= y_dist;
                    w.height += y_dist;
                }
            }
            Some(MDIResizeHandle::BOTTOM_LEFT) => {
                if x_changed {
                    w.x -= x_dist;
                    w.width += x_dist;
                }
                if y_changed {
                    w.height -= y_dist;
                }
            }
            Some(MDIResizeHandle::BOTTOM_RIGHT) => {
                if y_changed {
                    w.height -= y_dist;
                }
                if x_changed {
                    w.width -= x_dist;
                }
            }
            _ => {
                if x_changed {
                    w.x -= x_dist;
                }
                if y_changed {
                    w.y -= y_dist;
                }
            }
        }
    }

    /// 按容器 60% 尺寸调整窗口（只放大不缩小），对应旧版 `resize(window)`。
    pub fn resize(&mut self, index: usize) {
        self.resize_window(index);
    }

    pub fn resize_window(&mut self, index: usize) {
        let w = self.container_width * 0.6;
        let h = self.container_height * 0.6;
        if let Some(win) = self.window_list.get_mut(index) {
            if w > win.width {
                win.width = w;
            }
            if h > win.height {
                win.height = h;
            }
        }
    }

    /// 计算平铺布局项（对应 `tile` 的 effectItems 计算部分）。
    pub fn tile_items(&self, fill_available_space: bool, gap: f32) -> Vec<MDIGroupEffectItem> {
        let open = self.get_open_window_list();
        let n = open.len();
        if n == 0 {
            return Vec::new();
        }
        if n == 1 {
            let mut item = MDIGroupEffectItem::new(self.window_list[open[0]].clone());
            item.width_from = item.window.width;
            item.height_from = item.window.height;
            item.move_to = (0.0, 0.0);
            item.width_to = self.container_width;
            item.height_to = self.container_height;
            return vec![item];
        }
        let sqrt = (n as f64).sqrt().round() as usize;
        let num_cols = ((n + sqrt.saturating_sub(1)) / sqrt.max(1)).max(1);
        let num_rows = (n + num_cols - 1) / num_cols;
        let avail_width = self.container_width;
        let avail_height = self.container_height;
        let target_width = avail_width / num_cols as f32
            - (gap * (num_cols.saturating_sub(1)) as f32) / num_cols as f32;
        let target_height = avail_height / num_rows as f32
            - (gap * (num_rows.saturating_sub(1)) as f32) / num_rows as f32;
        let mut items = Vec::with_capacity(n);
        for (i, &idx) in open.iter().enumerate() {
            let mut item = MDIGroupEffectItem::new(self.window_list[idx].clone());
            item.width_from = item.window.width;
            item.height_from = item.window.height;
            item.width_to = target_width;
            item.height_to = target_height;
            let row = i / num_cols;
            let col = i % num_cols;
            item.move_to = (
                col as f32 * target_width + gap * col as f32,
                row as f32 * target_height + gap * row as f32,
            );
            items.push(item);
        }
        if fill_available_space && n > num_cols {
            let orphans = n % num_cols;
            if orphans > 0 {
                let orphan_width = avail_width / orphans as f32
                    - (gap * (orphans.saturating_sub(1)) as f32) / orphans as f32;
                for (k, item) in items[n - orphans..].iter_mut().enumerate() {
                    item.width_to = orphan_width;
                    item.move_to.0 = k as f32 * orphan_width + gap * k as f32;
                }
            }
        }
        items
    }

    /// 平铺所有未最小化窗口；单窗口时最大化，多窗口时按网格排列。
    pub fn tile(&mut self, fill_available_space: bool, gap: f32) -> Vec<MDIGroupEffectItem> {
        let open = self.get_open_window_list();
        let (cw, ch) = (self.container_width, self.container_height);
        if open.len() == 1 {
            let idx = open[0];
            self.window_list[idx].maximize_restore(cw, ch);
            let mut item = MDIGroupEffectItem::new(self.window_list[idx].clone());
            let (x, y, w, h) = self.window_list[idx].rect();
            item.move_to = (x, y);
            item.width_to = w;
            item.height_to = h;
            self.bring_to_front(idx);
            return vec![item];
        }
        let items = self.tile_items(fill_available_space, gap);
        for (k, item) in items.iter().enumerate() {
            let idx = open[k];
            if let Some(w) = self.window_list.get_mut(idx) {
                w.x = item.move_to.0;
                w.y = item.move_to.1;
                w.width = item.width_to;
                w.height = item.height_to;
                w.maximized = item.width_to == self.container_width
                    && item.height_to == self.container_height;
                w.minimized = false;
                w.dragging = false;
                w.resizing = false;
                w.show_controls = true;
            }
            self.bring_to_front(idx);
        }
        items
    }

    /// 层叠布局：每个窗口宽高为容器一半，按 40/20 阶梯偏移。
    pub fn cascade_items(&self) -> Vec<MDIGroupEffectItem> {
        let mut items = Vec::new();
        let mut x_index = 0i32;
        let mut y_index = -1i32;
        let width_to = self.container_width * 0.5;
        let height_to = self.container_height * 0.5;
        for idx in self.get_open_window_list() {
            let win = &self.window_list[idx];
            let mut item = MDIGroupEffectItem::new(win.clone());
            item.width_from = win.width;
            item.height_from = win.height;
            item.width_to = width_to;
            item.height_to = height_to;
            if (y_index * 40) as f32 + item.height_to + 25.0 >= self.container_height {
                y_index = 0;
                x_index += 1;
            } else {
                y_index += 1;
            }
            item.move_to = (
                (x_index * 40 + y_index * 20) as f32,
                (y_index * 40) as f32,
            );
            items.push(item);
        }
        items
    }

    pub fn cascade(&mut self) -> Vec<MDIGroupEffectItem> {
        let items = self.cascade_items();
        let open = self.get_open_window_list();
        for (item, &idx) in items.iter().zip(open.iter()) {
            if let Some(w) = self.window_list.get_mut(idx) {
                w.x = item.move_to.0;
                w.y = item.move_to.1;
                w.width = item.width_to;
                w.height = item.height_to;
                w.maximized = false;
            }
            self.bring_to_front(idx);
        }
        items
    }

    /// 显示所有窗口：恢复最小化窗口并置于最前。
    pub fn show_all_windows(&mut self) {
        let (cw, ch) = (self.container_width, self.container_height);
        let minimized: Vec<usize> = self
            .window_list
            .iter()
            .enumerate()
            .filter(|(_, w)| w.minimized)
            .map(|(i, _)| i)
            .collect();
        for idx in minimized {
            if let Some(w) = self.window_list.get_mut(idx) {
                w.un_minimize_in(cw, ch);
            }
            self.bring_to_front(idx);
        }
    }

    pub fn min_tiles_per_row(&self) -> usize {
        let pitch = self.tile_minimize_width + self.tile_padding;
        ((self.container_width / pitch.max(1.0)).floor() as usize).max(1)
    }

    fn left_offset_position(
        tile_index: usize,
        max_tiles: usize,
        min_win_width: f32,
        padding: f32,
    ) -> f32 {
        let tile_mod_pos = tile_index % max_tiles.max(1);
        if tile_mod_pos == 0 {
            padding
        } else {
            tile_mod_pos as f32 * min_win_width + (tile_mod_pos as f32 + 1.0) * padding
        }
    }

    fn bottom_tile_position(
        tile_index: usize,
        max_tiles: usize,
        min_win_height: f32,
        padding: f32,
    ) -> f32 {
        let num_rows = tile_index / max_tiles.max(1);
        if num_rows == 0 {
            min_win_height + padding
        } else {
            (num_rows as f32 + 1.0) * min_win_height + (num_rows as f32 + 1.0) * padding
        }
    }

    /// 按 Legacy `reTileWindows` 将最小化窗口排到容器底部（从左到右、从下到上）。
    pub fn retile_minimized(&mut self) {
        let ch = self.container_height;
        let max_tiles = self.min_tiles_per_row();
        let tile_w = self.tile_minimize_width;
        let pad = self.min_tile_padding;
        let mut tile_index = 0usize;
        for w in &mut self.window_list {
            if !w.minimized {
                continue;
            }
            let x = Self::left_offset_position(tile_index, max_tiles, tile_w, pad);
            let bh = Self::bottom_tile_position(tile_index, max_tiles, w.minimize_height(), pad);
            w.x = x;
            w.y = ch - bh;
            w.width = w.min_width;
            w.height = w.minimize_height();
            tile_index += 1;
        }
    }

    /// 最小化窗口并排入底部托盘。
    pub fn minimize_window(&mut self, index: usize) {
        if let Some(w) = self.window_list.get_mut(index) {
            w.minimize();
        }
        self.retile_minimized();
    }

    /// 最大化 / 还原窗口。
    pub fn maximize_restore_window(&mut self, index: usize) {
        let (cw, ch) = (self.container_width, self.container_height);
        if let Some(w) = self.window_list.get_mut(index) {
            w.maximize_restore(cw, ch);
        }
    }

    /// 还原最小化/最大化窗口。
    pub fn restore_window(&mut self, index: usize) {
        let (cw, ch) = (self.container_width, self.container_height);
        if let Some(w) = self.window_list.get_mut(index) {
            if w.minimized {
                w.un_minimize_in(cw, ch);
            } else {
                w.restore();
            }
        }
        self.retile_minimized();
    }
}
