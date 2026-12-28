//! `ListWatcher.as` 的 Rust 移植（列表监视器的数据/布局辅助层）。
//!
//! 本 crate 的列表数据模型是 `scratch::obj::ListData`；原版 `ListWatcher`
//! 同时承载数据与显示对象。这里通过类型别名与补充 inherent impl 提供
//! 原版的 `setWidthHeight` / `fixLayout` / 标题/元素计数/滚动索引等行为。

use crate::scratch::obj::ListData;
use crate::value::Value;
use crate::watchers::{approx_text_height, approx_text_width, WatcherFrame};

/// 对应 `ListWatcher.fixLayout` 的关键几何结果。
#[derive(Clone, Debug, PartialEq)]
pub struct ListWatcherLayout {
    pub title_x: f64,
    pub title_y: f64,
    pub element_count_x: f64,
    pub element_count_y: f64,
    pub cell_pane_x: f64,
    pub cell_pane_y: f64,
    pub mask_w: f64,
    pub mask_h: f64,
    pub scrollbar_x: f64,
    pub scrollbar_y: f64,
    pub add_item_x: f64,
    pub add_item_y: f64,
}

/// 原版 `ListWatcher` 的类型别名（数据部分见 `ListData`）。
pub type ListWatcher = ListData;

/// 原版 `ListWatcher.SCROLLBAR_W`。
pub const SCROLLBAR_W: i32 = 10;

impl ListData {
    /// 按原版构造器默认值创建（`ListWatcher(name, contents, target)`）。
    pub fn new_watcher(name: &str, contents: Vec<Value>, target_name: Option<String>) -> Self {
        let mut l = ListData::new(name, contents);
        l.visible = true;
        l.target_name = target_name;
        l.width = 100.0;
        l.height = 200.0;
        l
    }

    /// 对应 `setWidthHeight(param1:int, param2:int)`（参数截断为 int）。
    pub fn set_width_height(&mut self, width: i32, height: i32) {
        self.width = width as f64;
        self.height = height as f64;
    }

    /// 创建列表监视器时使用的框尺寸（原版构造固定先 50x100 再 100x200）。
    pub fn frame(&self) -> WatcherFrame {
        let mut f = WatcherFrame::new(9736593, 12698823, 14, false, 2);
        f.min_width = 60;
        f.min_height = 60;
        f.set_width_height(self.width as i32, self.height as i32);
        f
    }

    /// 对应 `updateTitle`：返回标题文本（不修改 UI 状态）。
    pub fn title_text(&self, target_is_stage: bool) -> String {
        let owner = self.target_name.as_deref().unwrap_or("");
        if self.target_name.is_none() || target_is_stage {
            self.list_name.clone()
        } else {
            format!("{} {}", owner, self.list_name)
        }
    }

    /// 对应 `updateElementCount`。
    pub fn element_count_text(&self) -> String {
        format!("length: {}", self.contents.len())
    }

    /// 列表标题文本宽度（12 号粗体 + 5，对应 `createTextField`）。
    pub fn title_width(&self, target_is_stage: bool) -> i32 {
        approx_text_width(&self.title_text(target_is_stage), 12, true) + 5
    }

    pub fn title_height(&self) -> i32 {
        approx_text_height(12) + 5
    }

    /// 标题在框内的 x 坐标：`floor((frame.w - title.width) / 2)`。
    pub fn title_x(&self, target_is_stage: bool) -> f64 {
        ((self.width as i32 - self.title_width(target_is_stage)) as f64 / 2.0).floor()
    }

    pub fn element_count_width(&self) -> i32 {
        approx_text_width(&self.element_count_text(), 11, false) + 5
    }

    pub fn element_count_height(&self) -> i32 {
        approx_text_height(11) + 5
    }

    pub fn element_count_x(&self) -> f64 {
        ((self.width as i32 - self.element_count_width()) as f64 / 2.0).floor()
    }

    pub fn element_count_y(&self) -> f64 {
        self.height - self.element_count_height() as f64 + 1.0
    }

    /// 对应 `fixLayout` 的关键几何结果。
    pub fn layout(&self, target_is_stage: bool) -> ListWatcherLayout {
        let w = self.width as i32;
        let h = self.height as i32;
        ListWatcherLayout {
            title_x: self.title_x(target_is_stage),
            title_y: 2.0,
            element_count_x: self.element_count_x(),
            element_count_y: self.element_count_y(),
            cell_pane_x: 1.0,
            cell_pane_y: 22.0,
            mask_w: (w - 17) as f64,
            mask_h: (h - 42) as f64,
            scrollbar_x: (w - SCROLLBAR_W - 2) as f64,
            scrollbar_y: 20.0,
            add_item_x: 2.0,
            add_item_y: (h - 2) as f64,
        }
    }

    /// 对应 `scrollToIndex(param1:int)` 后得到的 `firstVisibleIndex`。
    pub fn first_visible_index_after_scroll(&self, index: i32) -> i32 {
        let n = self.contents.len();
        if n == 0 {
            // AS3: contents.length == 0 -> length-1 = -1; fraction = param1 / -1。
            let frac = if index == 0 { 0.0 } else { (index as f64) / -1.0 };
            return scroll_fraction_index(self, frac);
        }
        let frac = index as f64 / (n as f64 - 1.0);
        scroll_fraction_index(self, frac)
    }

    /// 对应 `scrollToFraction(param1)` 更新后的 `firstVisibleIndex`。
    pub fn first_visible_index_after_fraction(&self, fraction: f64) -> i32 {
        scroll_fraction_index(self, fraction)
    }

    /// 对应 `addItem`：插入 `"***"` 的位置（`insertionIndex` 为负时取末尾）。
    pub fn add_item_insert_index(&self, insertion_index: i32) -> usize {
        let idx = if insertion_index < 0 {
            self.contents.len()
        } else {
            insertion_index as usize
        };
        idx.min(self.contents.len())
    }

    /// 对应 `exportList` 的文本（原版跳过 FileReference 保存对话框）。
    pub fn export_list_text(&self) -> String {
        let mut out = String::new();
        for v in &self.contents {
            out.push_str(&v.to_string_value());
            out.push('\n');
        }
        if !out.is_empty() {
            out.pop();
        }
        out
    }

    /// 对应 `importList` 的文本分割规则（含换行用 `\n`，否则用 `\r`）。
    pub fn import_list_from_text(text: &str) -> Vec<Value> {
        let sep = if text.contains('\n') { '\n' } else { '\r' };
        text.split(sep)
            .map(|s| Value::String(s.to_string()))
            .collect()
    }

    /// 原版 `ListWatcher.step` 的 `ensureVisible` 结果：活动项不在可见区时
    /// 把 `firstVisibleIndex` 设为活动项下标。
    pub fn ensure_visible_index(
        &self,
        first_visible_index: i32,
        visible_count: usize,
        last_active_index: i32,
    ) -> i32 {
        if self.contents.is_empty() {
            return first_visible_index;
        }
        let active = last_active_index.max(0).min(self.contents.len() as i32 - 1);
        let first = first_visible_index;
        if first <= active && active < first + visible_count as i32 {
            return first;
        }
        active
    }
}

fn scroll_fraction_index(l: &ListData, fraction: f64) -> i32 {
    let n = l.contents.len() as f64;
    let f = fraction * n;
    let idx = f.floor();
    if n <= 0.0 {
        // Math.max(0, Math.min(idx, contents.length - 1)):
        // 空列表时上界是 -1，Math.max(0, -1) = 0。
        return 0;
    }
    idx.max(0.0).min(n - 1.0) as i32
}

