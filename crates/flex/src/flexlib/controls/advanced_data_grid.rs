//! `AdvancedDataGrid`：在现有 DataGrid 的排序/格式化基础上补充 AdvancedDataGrid
//! 的多行/多单元格选择、树形层级、分组列头、过滤、分页和汇总行。
//!
//! 选择中的 `row_index` 是当前显示行号（与 Flex 的 selectedCells 一致），
//! 数据行同时保留 `source_row`，排序或分页后仍可回溯原始数据。

use super::data_grid::{
    format_cell_value, sorted_indices_for_rows, DataGridColumn, DataRow, GROUP_HEADER_TEXT_FIELD,
};
use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size, StyleValue,
};
use std::collections::BTreeSet;

pub const FOOTER_TEXT_FIELD: &str = "__flex_footer_text";
pub const TREE_INDENT: Px = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvancedSelectionMode {
    SingleRow,
    MultipleRows,
    MultipleCells,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AdvancedCellIndex {
    pub row_index: usize,
    pub column_index: usize,
}

impl AdvancedCellIndex {
    pub fn new(row_index: usize, column_index: usize) -> Self {
        Self { row_index, column_index }
    }
}

/// 一组列头，例如“详细信息”横跨 Time / Magnitude 两列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdvancedColumnGroup {
    pub header_text: String,
    pub start_column: usize,
    pub column_span: usize,
}

impl AdvancedColumnGroup {
    pub fn new(header_text: impl Into<String>, start_column: usize, column_span: usize) -> Self {
        Self { header_text: header_text.into(), start_column, column_span: column_span.max(1) }
    }
}

/// CNBlogs 示例中的自定义复杂表头：斜线分隔左下、中间和右上的三个标签。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdvancedComplexHeader {
    pub column: usize,
    pub left_text: String,
    pub middle_text: String,
    pub right_text: String,
}

impl AdvancedComplexHeader {
    pub fn new(
        column: usize,
        left_text: impl Into<String>,
        middle_text: impl Into<String>,
        right_text: impl Into<String>,
    ) -> Self {
        Self {
            column,
            left_text: left_text.into(),
            middle_text: middle_text.into(),
            right_text: right_text.into(),
        }
    }
}

#[derive(Clone, Debug)]
enum AdvancedHeaderKind {
    Group(AdvancedColumnGroup),
    Column(usize),
    Complex(AdvancedComplexHeader),
}

#[derive(Clone, Debug)]
struct AdvancedHeaderNode {
    kind: AdvancedHeaderKind,
    x: Px,
    y: Px,
    w: Px,
    h: Px,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvancedRowKind {
    Data,
    GroupHeader,
    Footer,
}

/// 显示序列中的一行。Footer 使用 footer_index，Data/GroupHeader 使用 source_row。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdvancedDisplayRow {
    pub source_row: Option<usize>,
    pub depth: usize,
    pub kind: AdvancedRowKind,
    pub footer_index: Option<usize>,
}

impl AdvancedDisplayRow {
    fn data(source_row: usize, depth: usize, group_header: bool) -> Self {
        Self {
            source_row: Some(source_row),
            depth,
            kind: if group_header { AdvancedRowKind::GroupHeader } else { AdvancedRowKind::Data },
            footer_index: None,
        }
    }

    fn footer(footer_index: usize) -> Self {
        Self { source_row: None, depth: 0, kind: AdvancedRowKind::Footer, footer_index: Some(footer_index) }
    }
}

#[derive(Clone, Debug)]
pub struct AdvancedDataGrid {
    pub columns: Vec<DataGridColumn>,
    pub rows: Vec<DataRow>,
    /// 主选行（原始数据下标），便于与现有 DataGrid Demo/state 集成。
    pub selected_row: Option<usize>,
    /// 当前 selectedCells；row_index 是显示行号，column_index 是列号。
    pub selected_cells: Vec<AdvancedCellIndex>,
    /// 鼠标悬停的显示行；用于 CNBlogs 的 rollOverColor，不影响 selectedCells。
    pub rollover_row: Option<usize>,
    pub selection_mode: AdvancedSelectionMode,
    pub allow_multiple_selection: bool,
    pub sort_column: Option<usize>,
    pub sort_descending: bool,
    pub header_height: Px,
    pub row_height: Px,
    pub col_width: Px,
    pub clicks: usize,
    /// 非空时额外显示一层分组列头。
    pub column_groups: Vec<AdvancedColumnGroup>,
    /// 需要横跨两行表头并绘制斜线的自定义列头。
    pub complex_headers: Vec<AdvancedComplexHeader>,
    /// CNBlogs 黑边网格 / 白色表头样式。
    pub article_style: bool,
    /// 每个源行的父行；空数组表示平面数据。父行必须是同一 rows 数组的下标。
    pub parent_rows: Vec<Option<usize>>,
    /// 折叠的源行；默认全部展开。
    pub collapsed_rows: Vec<usize>,
    /// 源行下标；这些行占满整行，不再创建普通单元格。
    pub group_header_rows: Vec<usize>,
    /// 附加的汇总行，始终显示在当前页之后，可跨整行渲染。
    pub footer_rows: Vec<DataRow>,
    /// 可选字段过滤；None 表示在所有字段中匹配。
    pub filter_field: Option<String>,
    pub filter_text: String,
    pub page_size: Option<usize>,
    pub page_index: usize,
    /// 保留调用方准备好的顺序（例如虚拟滚动）。
    pub preserve_row_order: bool,
    selection_anchor: Option<AdvancedCellIndex>,
}

impl AdvancedDataGrid {
    pub fn new() -> Self {
        Self {
            columns: Vec::new(),
            rows: Vec::new(),
            selected_row: None,
            selected_cells: Vec::new(),
            rollover_row: None,
            selection_mode: AdvancedSelectionMode::SingleRow,
            allow_multiple_selection: true,
            sort_column: None,
            sort_descending: false,
            header_height: super::data_grid::HEADER_HEIGHT,
            row_height: super::data_grid::ROW_HEIGHT,
            col_width: super::data_grid::DEFAULT_COL_WIDTH,
            clicks: 0,
            column_groups: Vec::new(),
            complex_headers: Vec::new(),
            article_style: false,
            parent_rows: Vec::new(),
            collapsed_rows: Vec::new(),
            group_header_rows: Vec::new(),
            footer_rows: Vec::new(),
            filter_field: None,
            filter_text: String::new(),
            page_size: None,
            page_index: 0,
            preserve_row_order: false,
            selection_anchor: None,
        }
    }

    pub fn with_columns(mut self, columns: Vec<DataGridColumn>) -> Self {
        self.columns = columns;
        self
    }

    pub fn with_data(mut self, rows: Vec<DataRow>) -> Self {
        self.rows = rows;
        self.parent_rows.clear();
        self.collapsed_rows.clear();
        self.group_header_rows.clear();
        self.selected_cells.clear();
        self.rollover_row = None;
        self.selected_row = None;
        self.selection_anchor = None;
        self.page_index = 0;
        self
    }

    pub fn with_selection_mode(mut self, mode: AdvancedSelectionMode) -> Self {
        self.selection_mode = mode;
        self.clear_selection();
        self
    }

    pub fn with_column_groups(mut self, groups: Vec<AdvancedColumnGroup>) -> Self {
        self.column_groups = groups;
        self
    }

    pub fn with_complex_header(
        mut self,
        column: usize,
        left_text: impl Into<String>,
        middle_text: impl Into<String>,
        right_text: impl Into<String>,
    ) -> Self {
        self.complex_headers.retain(|header| header.column != column);
        self.complex_headers.push(AdvancedComplexHeader::new(
            column,
            left_text,
            middle_text,
            right_text,
        ));
        self
    }

    pub fn with_article_style(mut self, enabled: bool) -> Self {
        self.article_style = enabled;
        self
    }

    pub fn with_hierarchy(mut self, parent_rows: Vec<Option<usize>>, collapsed_rows: Vec<usize>) -> Self {
        self.parent_rows = parent_rows;
        self.collapsed_rows = collapsed_rows;
        self.page_index = 0;
        self.rollover_row = None;
        self
    }

    pub fn with_group_header_rows(mut self, rows: Vec<usize>) -> Self {
        self.group_header_rows = rows;
        self
    }

    pub fn with_footer_rows(mut self, rows: Vec<DataRow>) -> Self {
        self.footer_rows = rows;
        self
    }

    pub fn with_filter(mut self, field: Option<String>, text: impl Into<String>) -> Self {
        self.filter_field = field;
        self.filter_text = text.into();
        self.page_index = 0;
        self.rollover_row = None;
        self.clear_selection();
        self
    }

    pub fn with_page_size(mut self, page_size: Option<usize>) -> Self {
        self.page_size = page_size.filter(|n| *n > 0);
        self.page_index = 0;
        self.rollover_row = None;
        self
    }

    pub fn with_preserved_row_order(mut self, preserved: bool) -> Self {
        self.preserve_row_order = preserved;
        self
    }

    pub fn col_width(&self, i: usize) -> Px {
        self.columns
            .get(i)
            .map(|c| if c.width.is_finite() && c.width > 0.0 { c.width } else { self.col_width })
            .unwrap_or(self.col_width)
    }

    pub fn col_x(&self, i: usize) -> Px {
        (0..i.min(self.columns.len())).map(|k| self.col_width(k)).sum()
    }

    pub fn total_width(&self) -> Px {
        (0..self.columns.len()).map(|i| self.col_width(i)).sum()
    }

    pub fn column_at_x(&self, x: Px) -> Option<usize> {
        let mut acc = 0.0;
        for i in 0..self.columns.len() {
            let w = self.col_width(i).max(1.0);
            if x >= acc && x < acc + w {
                return Some(i);
            }
            acc += w;
        }
        None
    }

    pub fn header_total_height(&self) -> Px {
        self.header_height
            * if self.column_groups.is_empty() && self.complex_headers.is_empty() {
                1.0
            } else {
                2.0
            }
    }

    fn secondary_header_y(&self) -> Px {
        if self.column_groups.is_empty() && self.complex_headers.is_empty() {
            0.0
        } else {
            self.header_height
        }
    }

    /// 统一生成表头节点，创建和更新显示列表必须使用同一顺序。
    fn header_nodes(&self) -> Vec<AdvancedHeaderNode> {
        let mut nodes = Vec::new();
        for group in &self.column_groups {
            let start = group.start_column.min(self.columns.len());
            let end = (start + group.column_span).min(self.columns.len());
            nodes.push(AdvancedHeaderNode {
                kind: AdvancedHeaderKind::Group(group.clone()),
                x: self.col_x(start),
                y: 0.0,
                w: (start..end).map(|i| self.col_width(i)).sum(),
                h: self.header_height,
            });
        }
        let secondary_y = self.secondary_header_y();
        for i in 0..self.columns.len() {
            if let Some(complex) = self.complex_headers.iter().find(|header| header.column == i) {
                nodes.push(AdvancedHeaderNode {
                    kind: AdvancedHeaderKind::Complex(complex.clone()),
                    x: self.col_x(i),
                    y: 0.0,
                    w: self.col_width(i),
                    h: self.header_total_height(),
                });
            } else {
                nodes.push(AdvancedHeaderNode {
                    kind: AdvancedHeaderKind::Column(i),
                    x: self.col_x(i),
                    y: secondary_y,
                    w: self.col_width(i),
                    h: self.header_height,
                });
            }
        }
        nodes
    }

    pub fn sort_by(&mut self, col: usize) {
        if col >= self.columns.len() || !self.columns[col].sortable {
            return;
        }
        if self.sort_column == Some(col) {
            self.sort_descending = !self.sort_descending;
        } else {
            self.sort_column = Some(col);
            self.sort_descending = false;
        }
        self.page_index = 0;
        self.rollover_row = None;
    }

    fn matches_filter(&self, row: &DataRow) -> bool {
        if self.filter_text.is_empty() {
            return true;
        }
        let needle = self.filter_text.to_lowercase();
        match &self.filter_field {
            Some(field) => row.get(field).is_some_and(|v| v.to_lowercase().contains(&needle)),
            None => row.values().any(|v| v.to_lowercase().contains(&needle)),
        }
    }

    /// 过滤并排序后的源行；分页和树形折叠在后续步骤处理。
    fn filtered_sorted_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.rows.len()).filter(|&i| self.matches_filter(&self.rows[i])).collect();
        if self.preserve_row_order {
            return indices;
        }
        if let Some(col) = self.sort_column.filter(|&c| c < self.columns.len()) {
            let allowed: BTreeSet<usize> = indices.iter().copied().collect();
            let mut sorted = sorted_indices_for_rows(
                &self.rows,
                &self.columns[col].data_field,
                self.sort_descending,
            );
            sorted.retain(|i| allowed.contains(i));
            indices = sorted;
        }
        indices
    }

    fn data_display_rows(&self) -> Vec<AdvancedDisplayRow> {
        let order = self.filtered_sorted_indices();
        if self.parent_rows.is_empty() {
            return order
                .into_iter()
                .map(|i| AdvancedDisplayRow::data(i, 0, self.group_header_rows.contains(&i)))
                .collect();
        }

        let allowed: BTreeSet<usize> = order.iter().copied().collect();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); self.rows.len()];
        let mut roots = Vec::new();
        for &source in &order {
            let parent = self.parent_rows.get(source).copied().flatten();
            if let Some(parent) = parent.filter(|p| *p < self.rows.len() && *p != source && allowed.contains(p)) {
                children[parent].push(source);
            } else {
                roots.push(source);
            }
        }
        let mut out = Vec::new();
        let mut visited = BTreeSet::new();
        for root in roots {
            self.append_hierarchy_row(root, 0, &children, &mut visited, &mut out);
        }
        // 保护不完整/循环的父关系数据：仍显示未访问节点，而不是静默丢行。
        for &source in &order {
            if !visited.contains(&source) {
                self.append_hierarchy_row(source, 0, &children, &mut visited, &mut out);
            }
        }
        out
    }

    fn append_hierarchy_row(
        &self,
        source: usize,
        depth: usize,
        children: &[Vec<usize>],
        visited: &mut BTreeSet<usize>,
        out: &mut Vec<AdvancedDisplayRow>,
    ) {
        if !visited.insert(source) {
            return;
        }
        out.push(AdvancedDisplayRow::data(source, depth, self.group_header_rows.contains(&source)));
        if self.collapsed_rows.contains(&source) {
            // 折叠子节点仍属于当前层级，不能被末尾的“未访问节点”兜底显示。
            for &child in &children[source] {
                self.mark_hierarchy_reachable(child, children, visited);
            }
            return;
        }
        for &child in &children[source] {
            self.append_hierarchy_row(child, depth + 1, children, visited, out);
        }
    }

    fn mark_hierarchy_reachable(&self, source: usize, children: &[Vec<usize>], visited: &mut BTreeSet<usize>) {
        if !visited.insert(source) {
            return;
        }
        for &child in &children[source] {
            self.mark_hierarchy_reachable(child, children, visited);
        }
    }

    fn unpaged_data_rows(&self) -> Vec<AdvancedDisplayRow> {
        self.data_display_rows()
    }

    pub fn page_count(&self) -> usize {
        let n = self.unpaged_data_rows().len();
        match self.page_size {
            Some(size) if size > 0 => n.div_ceil(size),
            _ => 1,
        }
    }

    /// 当前页数据行 + 始终显示的汇总行。
    pub fn display_rows(&self) -> Vec<AdvancedDisplayRow> {
        let mut entries = self.unpaged_data_rows();
        if let Some(size) = self.page_size.filter(|n| *n > 0) {
            let max_page = entries.len().div_ceil(size).saturating_sub(1);
            let page = self.page_index.min(max_page);
            let start = (page * size).min(entries.len());
            let end = (start + size).min(entries.len());
            entries = entries[start..end].to_vec();
        }
        entries.extend((0..self.footer_rows.len()).map(AdvancedDisplayRow::footer));
        entries
    }

    pub fn set_page(&mut self, page: usize) -> bool {
        let next = page.min(self.page_count().saturating_sub(1));
        if next == self.page_index {
            return false;
        }
        self.page_index = next;
        self.rollover_row = None;
        self.clear_selection();
        true
    }

    pub fn next_page(&mut self) -> bool {
        self.set_page(self.page_index + 1)
    }

    pub fn previous_page(&mut self) -> bool {
        self.page_index.checked_sub(1).map(|p| self.set_page(p)).unwrap_or(false)
    }

    pub fn set_filter(&mut self, field: Option<String>, text: impl Into<String>) {
        self.filter_field = field;
        self.filter_text = text.into();
        self.page_index = 0;
        self.rollover_row = None;
        self.clear_selection();
    }

    pub fn toggle_row(&mut self, source_row: usize) -> bool {
        if source_row >= self.rows.len() {
            return false;
        }
        if let Some(pos) = self.collapsed_rows.iter().position(|&r| r == source_row) {
            self.collapsed_rows.remove(pos);
        } else {
            self.collapsed_rows.push(source_row);
        }
        self.rollover_row = None;
        self.clear_selection();
        true
    }

    pub fn has_children(&self, source_row: usize) -> bool {
        self.parent_rows.iter().enumerate().any(|(i, parent)| *parent == Some(source_row) && i < self.rows.len())
    }

    pub fn row_depth(&self, source_row: usize) -> usize {
        fn depth(grid: &AdvancedDataGrid, source: usize, visiting: &mut BTreeSet<usize>) -> usize {
            if !visiting.insert(source) {
                return 0;
            }
            let result = grid.parent_rows.get(source).copied().flatten().map_or(0, |parent| {
                if parent >= grid.rows.len() || parent == source {
                    0
                } else {
                    1 + depth(grid, parent, visiting)
                }
            });
            visiting.remove(&source);
            result
        }
        depth(self, source_row.min(self.rows.len().saturating_sub(1)), &mut BTreeSet::new())
    }

    pub fn cell_text_for_source(&self, source_row: usize, col: usize) -> String {
        let Some(column) = self.columns.get(col) else { return String::new() };
        let Some(raw) = self.rows.get(source_row).and_then(|r| r.get(&column.data_field)) else {
            return String::new();
        };
        match &column.format_string {
            Some(fmt) if !fmt.is_empty() => format_cell_value(raw, fmt),
            _ => raw.clone(),
        }
    }

    pub fn cell_text(&self, display_row: usize, col: usize) -> String {
        let Some(entry) = self.display_rows().get(display_row).copied() else { return String::new() };
        let Some(source) = entry.source_row else { return String::new() };
        self.cell_text_for_source(source, col)
    }

    pub fn footer_text(&self, display_row: usize) -> String {
        let Some(entry) = self.display_rows().get(display_row).copied() else { return String::new() };
        let Some(index) = entry.footer_index else { return String::new() };
        self.footer_rows.get(index).and_then(|r| r.get(FOOTER_TEXT_FIELD)).cloned().unwrap_or_default()
    }

    fn row_selection(&self, row: usize) -> Vec<AdvancedCellIndex> {
        (0..self.columns.len()).map(|col| AdvancedCellIndex::new(row, col)).collect()
    }

    fn replace_row_selection(&mut self, rows: impl IntoIterator<Item = usize>) {
        let mut cells = Vec::new();
        for row in rows {
            cells.extend(self.row_selection(row));
        }
        cells.sort();
        cells.dedup();
        self.selected_cells = cells;
    }

    fn toggle_row_selection(&mut self, row: usize) {
        let selected = self.selected_cells.iter().any(|c| c.row_index == row);
        if selected {
            self.selected_cells.retain(|c| c.row_index != row);
        } else {
            self.selected_cells.extend(self.row_selection(row));
            self.selected_cells.sort();
            self.selected_cells.dedup();
        }
    }

    /// 按显示行/列选择单元格，支持 Shift 连续选择和 Ctrl 非连续选择。
    pub fn select_cell_at(&mut self, display_row: usize, col: usize, shift: bool, ctrl: bool) -> bool {
        let entries = self.display_rows();
        let Some(entry) = entries.get(display_row).copied() else { return false };
        if entry.kind != AdvancedRowKind::Data || col >= self.columns.len() {
            return false;
        }
        let Some(source) = entry.source_row else { return false };
        let target = AdvancedCellIndex::new(display_row, col);
        let anchor = self.selection_anchor.unwrap_or(target);
        let multiple = self.allow_multiple_selection;
        match self.selection_mode {
            AdvancedSelectionMode::SingleRow if !multiple => {
                self.selected_cells = self.row_selection(display_row);
                self.selection_anchor = Some(target);
            }
            AdvancedSelectionMode::SingleRow => {
                self.selected_cells = self.row_selection(display_row);
                self.selection_anchor = Some(AdvancedCellIndex::new(display_row, 0));
            }
            AdvancedSelectionMode::MultipleRows => {
                if ctrl && multiple {
                    self.toggle_row_selection(display_row);
                    self.selection_anchor = Some(AdvancedCellIndex::new(display_row, 0));
                } else if shift && multiple {
                    let a = anchor.row_index.min(display_row);
                    let b = anchor.row_index.max(display_row);
                    self.replace_row_selection(a..=b);
                    // Shift 连续选择始终从原始 anchor 扩展，不把上一次点击作为新 anchor。
                } else {
                    self.selected_cells = self.row_selection(display_row);
                    self.selection_anchor = Some(AdvancedCellIndex::new(display_row, 0));
                }
            }
            AdvancedSelectionMode::MultipleCells => {
                if ctrl && multiple {
                    if let Some(pos) = self.selected_cells.iter().position(|&c| c == target) {
                        self.selected_cells.remove(pos);
                    } else {
                        self.selected_cells.push(target);
                        self.selected_cells.sort();
                    }
                    self.selection_anchor = Some(target);
                } else if shift && multiple {
                    let r0 = anchor.row_index.min(display_row);
                    let r1 = anchor.row_index.max(display_row);
                    let c0 = anchor.column_index.min(col);
                    let c1 = anchor.column_index.max(col);
                    self.selected_cells = (r0..=r1)
                        .flat_map(|r| (c0..=c1).map(move |c| AdvancedCellIndex::new(r, c)))
                        .collect();
                    // 保持 anchor，连续多次 Shift 点击仍可扩展原矩形区域。
                } else {
                    self.selected_cells = vec![target];
                    self.selection_anchor = Some(target);
                }
            }
        }
        self.selected_row = if self.selected_cells.is_empty() { None } else { Some(source) };
        true
    }

    pub fn select_row(&mut self, display_row: usize, shift: bool, ctrl: bool) -> bool {
        self.select_cell_at(display_row, 0, shift, ctrl)
    }

    /// 选择当前页所有数据行；MultipleCells 选择所有可见单元格。
    pub fn select_all(&mut self) -> bool {
        let rows: Vec<usize> = self
            .display_rows()
            .into_iter()
            .enumerate()
            .filter(|(_, e)| e.kind == AdvancedRowKind::Data)
            .map(|(i, _)| i)
            .collect();
        if rows.is_empty() {
            self.clear_selection();
            return false;
        }
        let first_row = rows.first().copied();
        let multiple = self.allow_multiple_selection && self.selection_mode != AdvancedSelectionMode::SingleRow;
        if !multiple {
            let row = rows[0];
            self.selected_cells = self.row_selection(row);
            self.selection_anchor = Some(AdvancedCellIndex::new(row, 0));
        } else {
            match self.selection_mode {
                AdvancedSelectionMode::MultipleCells => {
                    self.selected_cells = rows
                        .into_iter()
                        .flat_map(|r| self.row_selection(r))
                        .collect();
                }
                _ => self.replace_row_selection(rows),
            }
            self.selection_anchor = first_row.map(|r| AdvancedCellIndex::new(r, 0));
        }
        self.selected_row = first_row.and_then(|row| self.display_rows().get(row).and_then(|e| e.source_row));
        true
    }

    pub fn clear_selection(&mut self) {
        self.selected_cells.clear();
        self.selected_row = None;
        self.selection_anchor = None;
    }

    pub fn selected_row_indices(&self) -> BTreeSet<usize> {
        self.selected_cells.iter().map(|c| c.row_index).collect()
    }

    pub fn selected_cell_texts(&self) -> Vec<String> {
        let entries = self.display_rows();
        let mut out = Vec::new();
        for cell in &self.selected_cells {
            let Some(entry) = entries.get(cell.row_index) else { continue };
            if entry.kind != AdvancedRowKind::Data || cell.column_index >= self.columns.len() {
                continue;
            }
            if let Some(source) = entry.source_row {
                out.push(self.cell_text_for_source(source, cell.column_index));
            }
        }
        out
    }

    /// 兼容现有 DataGrid 的源行选择接口。
    pub fn select(&mut self, source_row: usize) -> bool {
        let Some((display_row, _)) = self
            .display_rows()
            .into_iter()
            .enumerate()
            .find(|(_, e)| e.source_row == Some(source_row) && e.kind == AdvancedRowKind::Data)
        else {
            return false;
        };
        self.select_row(display_row, false, false)
    }

    pub fn select_next(&mut self) {
        let rows: Vec<usize> = self
            .display_rows()
            .into_iter()
            .enumerate()
            .filter(|(_, e)| e.kind == AdvancedRowKind::Data)
            .map(|(i, _)| i)
            .collect();
        if rows.is_empty() {
            self.clear_selection();
            return;
        }
        let current = self.selected_row_indices().into_iter().next();
        let next = current
            .and_then(|cur| rows.iter().position(|&r| r == cur).map(|p| (p + 1) % rows.len()))
            .map(|p| rows[p])
            .unwrap_or(rows[0]);
        self.select_row(next, false, false);
    }

    pub fn display_row_at_y(&self, y: Px) -> Option<usize> {
        let header = self.header_total_height();
        if y < header {
            return None;
        }
        let row = ((y - header) / self.row_height.max(1.0)).floor() as usize;
        (row < self.display_rows().len()).then_some(row)
    }

    /// 返回指针所在的数据行；表头、分组标题、汇总行和网格外不参与 rollOverColor。
    pub fn rollover_row_at(&self, x: Px, y: Px) -> Option<usize> {
        if x < 0.0 || x >= self.total_width() || y < self.header_total_height() {
            return None;
        }
        let row = self.display_row_at_y(y)?;
        (self.display_rows().get(row)?.kind == AdvancedRowKind::Data).then_some(row)
    }

    /// 更新悬停行，并忽略已经失效的行号。返回是否发生变化。
    pub fn set_rollover_row(&mut self, row: Option<usize>) -> bool {
        let next = match row {
            Some(row) if self.display_rows().get(row).is_some_and(|entry| entry.kind == AdvancedRowKind::Data) => Some(row),
            Some(_) => return false,
            None => None,
        };
        if self.rollover_row == next {
            return false;
        }
        self.rollover_row = next;
        true
    }

    fn tree_toggle_at(&self, x: Px, display_row: usize) -> Option<usize> {
        let entry = self.display_rows().get(display_row).copied()?;
        if entry.kind != AdvancedRowKind::Data {
            return None;
        }
        let source = entry.source_row?;
        if !self.has_children(source) {
            return None;
        }
        let triangle_x = 4.0 + entry.depth as Px * TREE_INDENT;
        (x >= triangle_x && x < triangle_x + 12.0).then_some(source)
    }

    pub fn click_at_with_modifiers(&mut self, x: Px, y: Px, shift: bool, ctrl: bool) -> bool {
        self.clicks += 1;
        let header = self.header_total_height();
        if y < header {
            // 分组列头和自定义复杂表头不触发排序；只有普通第二行列头可排序。
            if y < self.secondary_header_y() {
                return false;
            }
            if let Some(col) = self.column_at_x(x) {
                if self.complex_headers.iter().any(|header| header.column == col) {
                    return false;
                }
                if self.columns[col].sortable {
                    self.sort_by(col);
                    return true;
                }
            }
            return false;
        }
        let Some(display_row) = self.display_row_at_y(y) else { return false };
        if let Some(source) = self.tree_toggle_at(x, display_row) {
            return self.toggle_row(source);
        }
        let Some(col) = self.column_at_x(x) else { return false };
        self.select_cell_at(display_row, col, shift, ctrl)
    }

    pub fn click_at(&mut self, x: Px, y: Px) -> bool {
        self.click_at_with_modifiers(x, y, false, false)
    }

    pub fn measure_grid(&self) -> Size {
        Size::new(
            self.total_width().max(60.0),
            self.header_total_height() + self.display_rows().len() as Px * self.row_height,
        )
    }

    fn add_full_width_row(&self, ctx: &mut BuildCtx, id: NodeId, text: String, y: Px, footer: bool) {
        let child = ctx.tree.add_node("flexlib.controls.DataGridColumn");
        let n = ctx.tree.node_mut(child);
        n.text = text;
        n.explicit = Size::new(self.total_width(), self.row_height);
        n.measured = n.explicit;
        n.actual = n.explicit;
        n.pos = (0.0, y);
        n.button_mode = false;
        n.mouse_children = false;
        n.tab_enabled = false;
        n.style_overrides.insert(if footer { "footerRow" } else { "groupHeader" }.into(), StyleValue::Bool(true));
        n.style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
        ctx.tree.add_child(id, child);
    }
}

impl Default for AdvancedDataGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for AdvancedDataGrid {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.AdvancedDataGrid"
    }

    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
        for header in self.header_nodes() {
            let child = ctx.tree.add_node("flexlib.controls.DataGridColumn");
            let n = ctx.tree.node_mut(child);
            n.text = match &header.kind {
                AdvancedHeaderKind::Group(group) => group.header_text.clone(),
                AdvancedHeaderKind::Column(i) => self.columns[*i].header_text.clone(),
                AdvancedHeaderKind::Complex(_) => String::new(),
            };
            n.explicit = Size::new(header.w, header.h);
            n.measured = n.explicit;
            n.actual = n.explicit;
            n.pos = (header.x, header.y);
            n.button_mode = false;
            n.mouse_children = false;
            n.tab_enabled = false;
            match &header.kind {
                AdvancedHeaderKind::Group(_) => {
                    n.style_overrides.insert("columnGroupHeader".into(), StyleValue::Bool(true));
                    n.style_overrides.insert("complexHeader".into(), StyleValue::Bool(false));
                }
                AdvancedHeaderKind::Complex(complex) => {
                    n.style_overrides.insert("columnGroupHeader".into(), StyleValue::Bool(false));
                    n.style_overrides.insert("complexHeader".into(), StyleValue::Bool(true));
                    n.style_overrides.insert("complexHeaderLeft".into(), StyleValue::Str(complex.left_text.clone()));
                    n.style_overrides.insert("complexHeaderMiddle".into(), StyleValue::Str(complex.middle_text.clone()));
                    n.style_overrides.insert("complexHeaderRight".into(), StyleValue::Str(complex.right_text.clone()));
                }
                AdvancedHeaderKind::Column(_) => {
                    n.style_overrides.insert("columnGroupHeader".into(), StyleValue::Bool(false));
                    n.style_overrides.insert("complexHeader".into(), StyleValue::Bool(false));
                }
            }
            n.style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
            ctx.tree.add_child(id, child);
        }
        let header = self.header_total_height();
        for (display_row, entry) in self.display_rows().into_iter().enumerate() {
            let y = header + display_row as Px * self.row_height;
            match entry.kind {
                AdvancedRowKind::Data => {
                    let source = entry.source_row.unwrap();
                    for ci in 0..self.columns.len() {
                        let child = ctx.tree.add_node("flexlib.controls.DataGridCell");
                        let cn = ctx.tree.node_mut(child);
                        cn.text = self.cell_text_for_source(source, ci);
                        cn.explicit = Size::new(self.col_width(ci), self.row_height);
                        cn.measured = cn.explicit;
                        cn.actual = cn.explicit;
                        cn.pos = (self.col_x(ci), y);
                        cn.button_mode = false;
                        cn.mouse_children = false;
                        cn.tab_enabled = false;
                        cn.style_overrides.insert("rowIndex".into(), StyleValue::Number(display_row as Px));
                        cn.style_overrides.insert("sourceRowIndex".into(), StyleValue::Number(source as Px));
                        cn.style_overrides.insert("colIndex".into(), StyleValue::Number(ci as Px));
                        cn.style_overrides.insert("treeDepth".into(), StyleValue::Number(entry.depth as Px));
                        cn.style_overrides.insert("treeExpanded".into(), StyleValue::Bool(!self.collapsed_rows.contains(&source)));
                        cn.style_overrides.insert("treeHasChildren".into(), StyleValue::Bool(self.has_children(source)));
                        cn.style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
                        cn.style_overrides.insert("rollover".into(), StyleValue::Bool(self.rollover_row == Some(display_row)));
                        ctx.tree.add_child(id, child);
                    }
                }
                AdvancedRowKind::GroupHeader => {
                    let source = entry.source_row.unwrap();
                    let text = self.rows[source].get(GROUP_HEADER_TEXT_FIELD).cloned().unwrap_or_default();
                    self.add_full_width_row(ctx, id, text, y, false);
                }
                AdvancedRowKind::Footer => {
                    let index = entry.footer_index.unwrap();
                    let text = self.footer_rows[index].get(FOOTER_TEXT_FIELD).cloned().unwrap_or_default();
                    self.add_full_width_row(ctx, id, text, y, true);
                }
            }
        }
    }

    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_grid()
    }

    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let kids = ctx.tree.node(id).children.clone();
        ctx.tree.node_mut(id).style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
        let col_n = self.columns.len();
        let headers = self.header_nodes();
        for (i, header) in headers.iter().enumerate() {
            let Some(&child) = kids.get(i) else { continue };
            let n = ctx.tree.node_mut(child);
            n.pos = (header.x, header.y);
            n.actual = Size::new(header.w, header.h);
            match &header.kind {
                AdvancedHeaderKind::Group(group) => {
                    n.text = group.header_text.clone();
                    n.style_overrides.insert("columnGroupHeader".into(), StyleValue::Bool(true));
                    n.style_overrides.insert("complexHeader".into(), StyleValue::Bool(false));
                    n.style_overrides.insert("sortArrow".into(), StyleValue::Number(0.0));
                }
                AdvancedHeaderKind::Column(column) => {
                    n.text = self.columns[*column].header_text.clone();
                    n.style_overrides.insert("columnGroupHeader".into(), StyleValue::Bool(false));
                    n.style_overrides.insert("complexHeader".into(), StyleValue::Bool(false));
                    let arrow = match self.sort_column {
                        Some(sc) if sc == *column => if self.sort_descending { -1.0 } else { 1.0 },
                        _ => 0.0,
                    };
                    n.style_overrides.insert("sortArrow".into(), StyleValue::Number(arrow));
                }
                AdvancedHeaderKind::Complex(complex) => {
                    n.text.clear();
                    n.style_overrides.insert("columnGroupHeader".into(), StyleValue::Bool(false));
                    n.style_overrides.insert("complexHeader".into(), StyleValue::Bool(true));
                    n.style_overrides.insert("complexHeaderLeft".into(), StyleValue::Str(complex.left_text.clone()));
                    n.style_overrides.insert("complexHeaderMiddle".into(), StyleValue::Str(complex.middle_text.clone()));
                    n.style_overrides.insert("complexHeaderRight".into(), StyleValue::Str(complex.right_text.clone()));
                    n.style_overrides.insert("sortArrow".into(), StyleValue::Number(0.0));
                }
            }
            n.style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
        }
        let header = self.header_total_height();
        let mut kid_index = headers.len();
        for (display_row, entry) in self.display_rows().into_iter().enumerate() {
            let y = header + display_row as Px * self.row_height;
            match entry.kind {
                AdvancedRowKind::Data => {
                    let source = entry.source_row.unwrap();
                    for ci in 0..col_n {
                        let Some(&child) = kids.get(kid_index + ci) else { continue };
                        let n = ctx.tree.node_mut(child);
                        n.pos = (self.col_x(ci), y);
                        n.actual = Size::new(self.col_width(ci), self.row_height);
                        n.selected = self.selected_cells.contains(&AdvancedCellIndex::new(display_row, ci));
                        n.text = self.cell_text_for_source(source, ci);
                        n.style_overrides.insert("rowIndex".into(), StyleValue::Number(display_row as Px));
                        n.style_overrides.insert("sourceRowIndex".into(), StyleValue::Number(source as Px));
                        n.style_overrides.insert("colIndex".into(), StyleValue::Number(ci as Px));
                        n.style_overrides.insert("treeDepth".into(), StyleValue::Number(entry.depth as Px));
                        n.style_overrides.insert("treeExpanded".into(), StyleValue::Bool(!self.collapsed_rows.contains(&source)));
                        n.style_overrides.insert("treeHasChildren".into(), StyleValue::Bool(self.has_children(source)));
                        n.style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
                        n.style_overrides.insert("rollover".into(), StyleValue::Bool(self.rollover_row == Some(display_row)));
                    }
                    kid_index += col_n;
                }
                AdvancedRowKind::GroupHeader | AdvancedRowKind::Footer => {
                    let Some(&child) = kids.get(kid_index) else { continue };
                    let n = ctx.tree.node_mut(child);
                    n.pos = (0.0, y);
                    n.actual = Size::new(self.total_width(), self.row_height);
                    n.selected = false;
                    n.style_overrides.insert("articleStyle".into(), StyleValue::Bool(self.article_style));
                    n.style_overrides.insert("groupHeader".into(), StyleValue::Bool(entry.kind == AdvancedRowKind::GroupHeader));
                    n.style_overrides.insert("footerRow".into(), StyleValue::Bool(entry.kind == AdvancedRowKind::Footer));
                    n.text = match entry.kind {
                        AdvancedRowKind::GroupHeader => {
                            let source = entry.source_row.unwrap();
                            self.rows[source].get(GROUP_HEADER_TEXT_FIELD).cloned().unwrap_or_default()
                        }
                        AdvancedRowKind::Footer => {
                            let index = entry.footer_index.unwrap();
                            self.footer_rows[index].get(FOOTER_TEXT_FIELD).cloned().unwrap_or_default()
                        }
                        AdvancedRowKind::Data => unreachable!(),
                    };
                    kid_index += 1;
                }
            }
        }
    }

    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click
            && self.click_at_with_modifiers(ev.local_x, ev.local_y, ev.shift, ev.ctrl)
        {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;
    use super::super::data_grid::row_of;

    fn grid() -> AdvancedDataGrid {
        AdvancedDataGrid::new()
            .with_columns(vec![
                DataGridColumn::new("姓名", "name").with_width(100.0),
                DataGridColumn::new("部门", "department").with_width(110.0),
                DataGridColumn::new("薪资", "salary").with_width(120.0).with_format("$#,##0"),
            ])
            .with_data(vec![
                row_of(&[("name", "Alice"), ("department", "研发"), ("salary", "85000")]),
                row_of(&[("name", "Bob"), ("department", "市场"), ("salary", "42000")]),
                row_of(&[("name", "Carol"), ("department", "研发"), ("salary", "123456")]),
                row_of(&[("name", "Dan"), ("department", "财务"), ("salary", "55000")]),
            ])
    }

    #[test]
    fn selection_modes_support_shift_and_ctrl() {
        let mut g = grid().with_selection_mode(AdvancedSelectionMode::MultipleRows);
        assert!(g.select_row(0, false, false));
        assert!(g.select_row(2, true, false));
        assert_eq!(g.selected_row_indices(), BTreeSet::from([0, 1, 2]));
        assert!(g.select_row(3, false, true));
        assert_eq!(g.selected_row_indices(), BTreeSet::from([0, 1, 2, 3]));
        assert!(g.select_row(1, false, true));
        assert_eq!(g.selected_row_indices(), BTreeSet::from([0, 2, 3]));

        let mut cells = grid().with_selection_mode(AdvancedSelectionMode::MultipleCells);
        assert!(cells.select_cell_at(0, 0, false, false));
        assert!(cells.select_cell_at(1, 1, true, false));
        assert_eq!(cells.selected_cells.len(), 4);
        assert!(cells.select_cell_at(3, 2, false, true));
        assert!(cells.selected_cells.contains(&AdvancedCellIndex::new(3, 2)));
        assert_eq!(cells.selected_cell_texts().len(), 5);

        let mut repeated = grid().with_selection_mode(AdvancedSelectionMode::MultipleCells);
        repeated.select_cell_at(0, 0, false, false);
        repeated.select_cell_at(1, 1, true, false);
        repeated.select_cell_at(2, 2, true, false);
        assert_eq!(repeated.selected_cells.len(), 9, "Shift should extend from the original anchor");
    }

    #[test]
    fn hierarchy_filter_page_and_footer_form_display_rows() {
        let mut g = grid()
            .with_hierarchy(vec![None, Some(0), Some(0), None], vec![])
            .with_filter(Some("department".into()), "研发")
            .with_page_size(Some(1))
            .with_footer_rows(vec![row_of(&[(FOOTER_TEXT_FIELD, "合计：3 行")])]);
        // 过滤后只剩 Alice/Carol，父子关系被过滤保留为根节点。
        let rows = g.display_rows();
        assert_eq!(rows.len(), 2, "one data row plus footer: {rows:?}");
        assert_eq!(rows[0].kind, AdvancedRowKind::Data);
        assert_eq!(rows[1].kind, AdvancedRowKind::Footer);
        assert_eq!(g.footer_text(1), "合计：3 行");
        assert_eq!(g.page_count(), 2);
        assert!(g.next_page());
        assert_eq!(g.display_rows()[0].source_row, Some(2));

        let mut tree = grid().with_hierarchy(vec![None, Some(0), Some(0), None], vec![0]);
        let visible = tree.display_rows();
        assert_eq!(visible.iter().map(|r| r.source_row).collect::<Vec<_>>(), vec![Some(0), Some(3)]);
        assert!(tree.toggle_row(0));
        assert_eq!(tree.display_rows().iter().map(|r| r.source_row).collect::<Vec<_>>(), vec![Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!(tree.row_depth(1), 1);
    }

    #[test]
    fn grouped_headers_and_full_width_footer_render() {
        let g = grid()
            .with_column_groups(vec![AdvancedColumnGroup::new("信息", 0, 2), AdvancedColumnGroup::new("统计", 2, 1)])
            .with_footer_rows(vec![row_of(&[(FOOTER_TEXT_FIELD, "合計")])]);
        let mut root = UiRoot::new(400.0, 250.0);
        let id = root.mount(Some(Box::new(g)), None);
        root.tree.node_mut(id).explicit = Size::new(330.0, 150.0);
        root.validate();
        let children = root.tree.node(id).children.clone();
        assert_eq!(children.len(), 2 + 3 + 4 * 3 + 1);
        assert_eq!(root.tree.node(children[0]).text, "信息");
        assert_eq!(root.tree.node(children[2]).pos.1, 22.0);
        let footer = children.last().unwrap();
        assert_eq!(root.tree.node(*footer).text, "合計");
        assert_eq!(root.tree.node(*footer).actual.w, 330.0);
    }

    #[test]
    fn rollover_row_marks_only_the_hovered_data_cells() {
        let mut g = grid().with_article_style(true);
        assert_eq!(g.rollover_row_at(20.0, 10.0), None, "header is not a data row");
        assert_eq!(g.rollover_row_at(20.0, 32.0), Some(0));
        assert_eq!(g.rollover_row_at(1000.0, 32.0), None);
        assert!(g.set_rollover_row(Some(0)));
        assert!(!g.set_rollover_row(Some(0)));
        assert!(!g.set_rollover_row(Some(99)), "invalid rows are ignored");
        assert_eq!(g.rollover_row, Some(0));

        let mut root = UiRoot::new(400.0, 250.0);
        let id = root.mount(Some(Box::new(g)), None);
        root.tree.node_mut(id).explicit = Size::new(330.0, 200.0);
        root.validate();
        let mut saw_cell = false;
        for child in root.tree.node(id).children.clone() {
            let node = root.tree.node(child);
            if node.class_name != "flexlib.controls.DataGridCell" {
                continue;
            }
            saw_cell = true;
            let row = node.get_style_value("rowIndex").and_then(|v| v.as_f32()).unwrap() as usize;
            assert_eq!(
                node.get_style_value("rollover").and_then(|v| v.as_bool()),
                Some(row == 0)
            );
        }
        assert!(saw_cell);
    }

    #[test]
    fn complex_headers_span_two_rows_and_article_style_marks_nodes() {
        let mut g = grid()
            .with_column_groups(vec![AdvancedColumnGroup::new("详细信息", 1, 2)])
            .with_complex_header(0, "分类", "内容", "详细")
            .with_article_style(true);
        assert_eq!(g.header_total_height(), 44.0);
        let nodes = g.header_nodes();
        let complex = nodes.iter().find(|node| matches!(node.kind, AdvancedHeaderKind::Complex(_))).expect("complex header");
        assert_eq!((complex.x, complex.y, complex.w, complex.h), (0.0, 0.0, 100.0, 44.0));
        let ordinary = nodes.iter().find(|node| matches!(node.kind, AdvancedHeaderKind::Column(1))).expect("ordinary header");
        assert_eq!(ordinary.y, 22.0);

        let mut root = UiRoot::new(400.0, 250.0);
        let id = root.mount(Some(Box::new(g.clone())), None);
        root.tree.node_mut(id).explicit = Size::new(330.0, 200.0);
        root.validate();
        let children = root.tree.node(id).children.clone();
        let complex_child = children.iter().copied().find(|&child| {
            root.tree.node(child).get_style_value("complexHeader").and_then(|v| v.as_bool()) == Some(true)
        }).expect("complex header node");
        let complex_node = root.tree.node(complex_child);
        assert_eq!(complex_node.actual.h, 44.0);
        assert_eq!(complex_node.get_style_value("complexHeaderLeft").and_then(|v| v.as_str()), Some("分类"));
        assert_eq!(complex_node.get_style_value("complexHeaderMiddle").and_then(|v| v.as_str()), Some("内容"));
        assert_eq!(complex_node.get_style_value("complexHeaderRight").and_then(|v| v.as_str()), Some("详细"));
        assert!(root.tree.node(id).get_style_value("articleStyle").and_then(|v| v.as_bool()) == Some(true));
        assert!(children.iter().any(|&child| {
            root.tree.node(child).class_name == "flexlib.controls.DataGridCell"
                && root.tree.node(child).get_style_value("articleStyle").and_then(|v| v.as_bool()) == Some(true)
        }));

        // 复杂表头两种行都不排序；普通第二行列头仍可排序。
        assert!(!g.click_at(10.0, 10.0));
        assert!(!g.click_at(10.0, 30.0));
        assert_eq!(g.sort_column, None);
        assert!(g.click_at(110.0, 30.0));
        assert_eq!(g.sort_column, Some(1));

        // 关闭文章样式后，已挂载的子节点也不能保留 true 覆盖值。
        root.component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<AdvancedDataGrid>())
            .expect("mounted AdvancedDataGrid")
            .article_style = false;
        root.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        root.validate();
        assert_eq!(root.tree.node(id).get_style_value("articleStyle").and_then(|v| v.as_bool()), Some(false));
        assert!(children.iter().all(|&child| {
            root.tree.node(child).get_style_value("articleStyle").and_then(|v| v.as_bool()) != Some(true)
        }));
    }
}
