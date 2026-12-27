//! `myas3.controls.DataGridExtender`：为 DataGrid 扩展 Enter 键编辑导航
//! （按 Enter 替代 Tab 切换编辑项，越过最后一行时可回调创建新项）。
//!
//! 渲染层使用 `mx.controls.DataGrid`；本模型保存编辑位置并计算下一個位置，
//! 与 AS3 的 `grid_keydown` 逻辑一致（无编辑位置时从 (0,0) 开始）。

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridPosition {
    pub column_index: usize,
    pub row_index: usize,
}

pub struct DataGridExtender {
    edited: Option<GridPosition>,
    column_count: usize,
    row_count: usize,
    use_enter_key: bool,
    new_item: Option<Box<dyn FnMut() -> bool>>,
}

impl DataGridExtender {
    pub fn new(column_count: usize, row_count: usize) -> Self {
        Self {
            edited: None,
            column_count,
            row_count,
            use_enter_key: false,
            new_item: None,
        }
    }

    pub fn column_count(&self) -> usize {
        self.column_count
    }
    pub fn set_column_count(&mut self, value: usize) {
        self.column_count = value;
    }
    pub fn row_count(&self) -> usize {
        self.row_count
    }
    pub fn set_row_count(&mut self, value: usize) {
        self.row_count = value;
    }

    pub fn use_enter_key(&self) -> bool {
        self.use_enter_key
    }
    pub fn set_use_enter_key(&mut self, value: bool) {
        self.use_enter_key = value;
    }

    pub fn edited_position(&self) -> Option<GridPosition> {
        self.edited
    }
    pub fn set_edited_position(&mut self, position: Option<GridPosition>) {
        self.edited = position;
    }

    /// 设置新项创建回调：返回 `true` 表示已创建新项（调用方应刷新列表）。
    pub fn set_new_item_func(&mut self, f: impl FnMut() -> bool + 'static) {
        self.new_item = Some(Box::new(f));
    }

    /// 处理一次 Enter 键：返回 `true` 表示编辑位置已推进（需要刷新列表时
    /// 由回调返回值决定；见 `new_item`）。`useEnterKey` 关闭时不处理。
    pub fn handle_enter_key(&mut self) -> bool {
        if !self.use_enter_key {
            return false;
        }
        let mut pos = self.edited.unwrap_or(GridPosition {
            column_index: 0,
            row_index: 0,
        });
        if self.edited.is_some() {
            pos.column_index += 1;
            if pos.column_index > self.column_count.saturating_sub(1) {
                pos.column_index = 0;
                pos.row_index += 1;
            }
        }
        if pos.row_index >= self.row_count {
            let created = match &mut self.new_item {
                Some(f) => f(),
                None => false,
            };
            if !created {
                pos.row_index = 0;
            }
        }
        self.edited = Some(pos);
        true
    }

    /// 纯函数版：给定当前编辑位置与网格尺寸，计算下一个位置
    /// （不处理越界创建新项的回调）。
    pub fn next_position(
        current: Option<GridPosition>,
        column_count: usize,
        _row_count: usize,
    ) -> GridPosition {
        match current {
            None => GridPosition {
                column_index: 0,
                row_index: 0,
            },
            Some(mut pos) => {
                pos.column_index += 1;
                if pos.column_index > column_count.saturating_sub(1) {
                    pos.column_index = 0;
                    pos.row_index += 1;
                }
                pos
            }
        }
    }
}