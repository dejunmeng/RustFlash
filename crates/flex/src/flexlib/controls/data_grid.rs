//! flexlib.controls.{DataGrid, DataGridColumn}：数据表格（Legacy AdvancedDataGrid
//! 的 `com.theriabook.controls.DataGrid` 核心）：列定义、数据提供者、按列排序、
//! 行选择与列级格式化（`formatString`，如 `#,##0.00` / `$#,##0` / `0.0%` 以及
//! Legacy 的 `money` / `phone` / `ssn` / `zip` / `shortdate`）。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};
use std::collections::BTreeMap;

pub const HEADER_HEIGHT: Px = 22.0;
pub const ROW_HEIGHT: Px = 20.0;
pub const DEFAULT_COL_WIDTH: Px = 90.0;
/// 分组标题行在 `DataRow` 中保存的显示文本键。
pub const GROUP_HEADER_TEXT_FIELD: &str = "__flex_group_header_text";

/// 一行数据：字段名 → 原始文本（数字列存未格式化的数字串）。
pub type DataRow = BTreeMap<String, String>;
/// 明确的 FlexDataGrid 名称别名，便于与 mx.controls.DataGrid 区分。
pub type FlexDataGrid = DataGrid;
pub type FlexDataGridColumn = DataGridColumn;

pub fn row_of(pairs: &[(&str, &str)]) -> DataRow {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[derive(Clone, Debug)]
pub struct DataGridColumn {
    pub header_text: String,
    pub data_field: String,
    /// 列宽；NaN 表示使用默认列宽。
    pub width: Px,
    pub sortable: bool,
    /// Legacy `formatString` / `formatData` 的常用格式。
    pub format_string: Option<String>,
}

impl DataGridColumn {
    pub fn new(header_text: impl Into<String>, data_field: impl Into<String>) -> Self {
        Self {
            header_text: header_text.into(),
            data_field: data_field.into(),
            width: f32::NAN,
            sortable: true,
            format_string: None,
        }
    }
    pub fn with_width(mut self, w: Px) -> Self {
        self.width = w;
        self
    }
    pub fn with_format(mut self, fmt: impl Into<String>) -> Self {
        self.format_string = Some(fmt.into());
        self
    }
    pub fn without_sort(mut self) -> Self {
        self.sortable = false;
        self
    }
}

impl Default for DataGridColumn {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl Component for DataGridColumn {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.DataGridColumn"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.header_text.clone();
        n.button_mode = self.sortable;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.header_text.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(
            if self.width.is_finite() { self.width } else { DEFAULT_COL_WIDTH },
            HEADER_HEIGHT,
        )
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[derive(Clone, Debug)]
pub struct DataGrid {
    pub columns: Vec<DataGridColumn>,
    pub rows: Vec<DataRow>,
    /// 选中行（数据提供者的原始行下标，排序不改变其含义）。
    pub selected_row: Option<usize>,
    pub sort_column: Option<usize>,
    pub sort_descending: bool,
    pub header_height: Px,
    pub row_height: Px,
    pub col_width: Px,
    pub clicks: usize,
    /// 已按分组/过滤/排序准备好的显示行；为 true 时保留 `rows` 顺序。
    /// Demo 的大数据虚拟窗口使用此选项，并通过 `sort_column` 仅显示排序箭头。
    pub preserve_row_order: bool,
    /// These display rows are group headers and occupy one full-width row.
    pub group_header_rows: Vec<usize>,
}

impl DataGrid {
    pub fn new() -> Self {
        Self {
            columns: Vec::new(),
            rows: Vec::new(),
            selected_row: None,
            sort_column: None,
            sort_descending: false,
            header_height: HEADER_HEIGHT,
            row_height: ROW_HEIGHT,
            col_width: DEFAULT_COL_WIDTH,
            clicks: 0,
            preserve_row_order: false,
            group_header_rows: Vec::new(),
        }
    }
    pub fn with_columns(mut self, columns: Vec<DataGridColumn>) -> Self {
        self.columns = columns;
        self
    }
    pub fn with_data(mut self, rows: Vec<DataRow>) -> Self {
        self.rows = rows;
        self
    }
    /// 保留调用方已经准备好的显示顺序（例如虚拟滚动窗口）。
    pub fn with_preserved_row_order(mut self, preserved: bool) -> Self {
        self.preserve_row_order = preserved;
        self
    }
    /// 标记全宽分组标题行；这些行不创建普通数据单元格。
    pub fn with_group_header_rows(mut self, rows: Vec<usize>) -> Self {
        self.group_header_rows = rows;
        self
    }
    pub fn is_group_header(&self, display_row: usize) -> bool {
        self.group_header_rows.contains(&display_row)
    }
    pub fn col_width(&self, i: usize) -> Px {
        self.columns
            .get(i)
            .map(|c| if c.width.is_finite() && c.width > 0.0 { c.width } else { self.col_width })
            .unwrap_or(self.col_width)
    }
    /// 列起始 x（按列宽累加）。
    pub fn col_x(&self, i: usize) -> Px {
        (0..i.min(self.columns.len())).map(|k| self.col_width(k)).sum()
    }
    pub fn total_width(&self) -> Px {
        (0..self.columns.len()).map(|i| self.col_width(i)).sum()
    }
    /// 根据网格局部 x 定位列；列宽最小为 1，避免零宽列无法点击。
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
    /// 行 Under y 的显示行号（不含表头）。
    pub fn display_row_at_y(&self, y: Px) -> Option<usize> {
        if y < self.header_height {
            return None;
        }
        let r = ((y - self.header_height) / self.row_height.max(1.0)).floor() as usize;
        (r < self.rows.len()).then_some(r)
    }
    /// 点击处理：表头排序、身体选中。返回是否处理。
    pub fn click_at(&mut self, x: Px, y: Px) -> bool {
        self.clicks += 1;
        if y < self.header_height {
            if let Some(col) = self.column_at_x(x) {
                if self.columns[col].sortable {
                    self.sort_by(col);
                    return true;
                }
            }
            return false;
        }
        if let Some(display_row) = self.display_row_at_y(y) {
            if self.is_group_header(display_row) {
                return false;
            }
            let order = self.sorted_indices();
            if let Some(&source) = order.get(display_row) {
                self.selected_row = Some(source);
                return true;
            }
        }
        false
    }
    /// 点击指定列表头：同列再点在升/降序间切换。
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
    }
    /// 显示顺序下的原始行下标。
    pub fn sorted_indices(&self) -> Vec<usize> {
        if self.preserve_row_order || !self.group_header_rows.is_empty() {
            return (0..self.rows.len()).collect();
        }
        match self.sort_column.filter(|&c| c < self.columns.len()) {
            Some(col) => sorted_indices_for_rows(
                &self.rows,
                &self.columns[col].data_field,
                self.sort_descending,
            ),
            None => (0..self.rows.len()).collect(),
        }
    }
    /// Legacy 风格的显示顺序访问别名。
    pub fn sorted_row_indices(&self) -> Vec<usize> {
        self.sorted_indices()
    }
    /// 按原始数据行下标读取并格式化单元格，避免每次调用都重新排序。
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
    /// 当前显示第 `display_row` 行的第 `col` 列文本（应用 formatString）。
    pub fn cell_text(&self, display_row: usize, col: usize) -> String {
        let order = self.sorted_indices();
        let Some(&source) = order.get(display_row) else { return String::new() };
        self.cell_text_for_source(source, col)
    }
    pub fn select(&mut self, source_row: usize) -> bool {
        if source_row < self.rows.len() {
            self.selected_row = Some(source_row);
            true
        } else {
            false
        }
    }
    pub fn select_next(&mut self) {
        if self.rows.is_empty() {
            self.selected_row = None;
            return;
        }
        let order: Vec<usize> = self
            .sorted_indices()
            .into_iter()
            .filter(|&row| !self.is_group_header(row))
            .collect();
        if order.is_empty() {
            self.selected_row = None;
            return;
        }
        self.selected_row = Some(match self.selected_row {
            Some(cur) => {
                let pos = order.iter().position(|&r| r == cur).unwrap_or(0);
                order[(pos + 1) % order.len()]
            }
            None => order[0],
        });
    }
    pub fn measure_grid(&self) -> Size {
        Size::new(
            self.total_width().max(60.0),
            self.header_height + self.rows.len() as Px * self.row_height,
        )
    }
}

impl Default for DataGrid {
    fn default() -> Self {
        Self::new()
    }
}

/// 数值感知比较：两边都可解析为数时按数值比，否则按字符串比。
fn compare_cells(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        _ => a.cmp(b),
    }
}

/// 对一组数据行按字段生成显示顺序，供大数据量 Demo 在不复制整个数据集时复用。
/// 数值字段按数值比较，其他字段按字符串比较；相同值保持原顺序。
pub fn sorted_indices_for_rows(
    rows: &[DataRow],
    data_field: &str,
    descending: bool,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| {
        let av = rows[a].get(data_field).map(String::as_str).unwrap_or("");
        let bv = rows[b].get(data_field).map(String::as_str).unwrap_or("");
        let ord = compare_cells(av, bv);
        if descending { ord.reverse() } else { ord }
    });
    order
}

/// Legacy `formatString` 的常用子集：
/// - `#,##0.00`：千分位 + 2 位小数；`0.00`：2 位小数；`#,##0`：千分位整数
/// - `$#,##0`：货币前缀；`0.0%` / `0.00%`：百分比
/// - `money` / `phone` / `ssn` / `zip` / `shortdate`：AdvancedDataGrid 的命名格式
/// 无法解析为数字时原样返回。
pub fn format_cell_value(raw: &str, fmt: &str) -> String {
    if fmt.is_empty() {
        return raw.to_string();
    }
    match fmt.to_ascii_lowercase().as_str() {
        "money" => return format_cell_value(raw, "$#,##0.00"),
        "phone" => return format_mask(raw, "(###) ###-####"),
        "ssn" => return format_mask(raw, "###-##-####"),
        "zip" => return format_mask(raw, "#####"),
        "shortdate" => return format_short_date(raw),
        _ => {}
    }
    // FormattingManager 将含字面分隔符的 # 模式视为 SwitchSymbolFormatter 掩码；
    // 带小数点/千分位逗号的模式则按数字格式处理。
    if fmt.contains('#')
        && !fmt.contains('.')
        && !fmt.contains(',')
        && fmt.chars().any(|c| matches!(c, '-' | '(' | ')' | ' '))
    {
        return format_mask(raw, fmt);
    }

    let chars: Vec<char> = fmt.chars().collect();
    let first_digit = chars.iter().position(|&c| c == '#' || c == '0' || c == '.');
    let Some(fd) = first_digit else { return raw.to_string() };
    let last_digit = chars.iter().rposition(|&c| c == '#' || c == '0').unwrap_or(fd);
    let prefix: String = chars[..fd].iter().collect();
    let core: String = chars[fd..=last_digit].iter().collect();
    let mut suffix: String = chars[last_digit + 1..].iter().collect();
    let decimals = core
        .split('.')
        .nth(1)
        .map(|s| s.chars().filter(|&c| c == '0' || c == '#').count())
        .unwrap_or(0);
    let grouping = core.split('.').next().is_some_and(|s| s.contains(','));
    let percent = core.contains('%') || suffix.contains('%');
    let Ok(mut v) = raw.trim().parse::<f64>() else { return raw.to_string() };
    if percent {
        v *= 100.0;
        if !suffix.contains('%') {
            suffix.push('%');
        }
    }
    let negative = v.is_sign_negative() && v != 0.0;
    v = v.abs();
    let body = format!("{v:.decimals$}");
    let body = if grouping { group_thousands(&body) } else { body };
    if negative {
        if prefix.is_empty() {
            format!("-{body}{suffix}")
        } else {
            format!("-{prefix}{body}{suffix}")
        }
    } else {
        format!("{prefix}{body}{suffix}")
    }
}

/// SwitchSymbolFormatter 风格的 `#` 数字占位符掩码。
fn format_mask(raw: &str, mask: &str) -> String {
    let digits: Vec<char> = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return raw.to_string();
    }
    let mut next = 0;
    let mut out = String::new();
    for c in mask.chars() {
        if c == '#' {
            if let Some(&digit) = digits.get(next) {
                out.push(digit);
                next += 1;
            } else {
                out.push('#');
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn format_short_date(raw: &str) -> String {
    let bytes = raw.as_bytes();
    if raw.is_ascii()
        && bytes.len() == 10
        && (bytes[4] == b'-' || bytes[4] == b'/')
        && (bytes[7] == b'-' || bytes[7] == b'/')
    {
        format!("{}/{}/{}", &raw[5..7], &raw[8..10], &raw[0..4])
    } else {
        raw.to_string()
    }
}

fn group_thousands(body: &str) -> String {
    let (int_part, rest) = body.split_once('.').map(|(a, b)| (a, Some(b))).unwrap_or((body, None));
    let mut out = String::new();
    for (i, c) in int_part.chars().enumerate() {
        if i > 0 && (int_part.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    match rest {
        Some(frac) => format!("{out}.{frac}"),
        None => out,
    }
}

impl Component for DataGrid {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.DataGrid"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        // 网格本身是点击目标；子节点仅负责绘制，避免子节点吞掉排序/选择事件。
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        for (i, col) in self.columns.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.DataGridColumn");
            let cn = ctx.tree.node_mut(child);
            cn.text = col.header_text.clone();
            cn.explicit = Size::new(self.col_width(i), self.header_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = false;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
        // 数据单元格节点（显示顺序 × 列）；分组标题只占一行、全宽显示。
        let order = self.sorted_indices();
        for (display_row, &source) in order.iter().enumerate() {
            if self.is_group_header(display_row) {
                let child = ctx.tree.add_node("flexlib.controls.DataGridColumn");
                let cn = ctx.tree.node_mut(child);
                cn.text = self.rows[display_row]
                    .get(GROUP_HEADER_TEXT_FIELD)
                    .cloned()
                    .unwrap_or_default();
                cn.explicit = Size::new(self.total_width(), self.row_height);
                cn.measured = cn.explicit;
                cn.actual = cn.explicit;
                cn.button_mode = false;
                cn.mouse_children = false;
                cn.tab_enabled = false;
                cn.style_overrides.insert("groupHeader".into(), crate::core::StyleValue::Bool(true));
                ctx.tree.add_child(id, child);
                continue;
            }
            for ci in 0..self.columns.len() {
                let child = ctx.tree.add_node("flexlib.controls.DataGridCell");
                let cn = ctx.tree.node_mut(child);
                cn.text = self.cell_text_for_source(source, ci);
                cn.explicit = Size::new(self.col_width(ci), self.row_height);
                cn.measured = cn.explicit;
                cn.actual = cn.explicit;
                cn.button_mode = false;
                cn.mouse_children = false;
                cn.tab_enabled = false;
                cn.style_overrides.insert("rowIndex".into(), crate::core::StyleValue::Number(source as Px));
                cn.style_overrides.insert("colIndex".into(), crate::core::StyleValue::Number(ci as Px));
                ctx.tree.add_child(id, child);
            }
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_grid()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let col_n = self.columns.len();
        let kids = ctx.tree.node(id).children.clone();
        // 表头位置与排序箭头样式
        for (i, &c) in kids.iter().take(col_n).enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (self.col_x(i), 0.0);
            n.actual = Size::new(self.col_width(i), self.header_height);
            let arrow = match self.sort_column {
                Some(sc) if sc == i => if self.sort_descending { -1.0 } else { 1.0 },
                _ => 0.0,
            };
            n.style_overrides.insert("sortArrow".into(), crate::core::StyleValue::Number(arrow));
        }
        // 单元格位置、文本与选中高亮；分组标题与数据行使用不同数量的子节点。
        let order = self.sorted_indices();
        let mut kid_index = col_n;
        for (dr, &source) in order.iter().enumerate() {
            let y = self.header_height + dr as Px * self.row_height;
            if self.is_group_header(dr) {
                let Some(&c) = kids.get(kid_index) else { continue };
                let n = ctx.tree.node_mut(c);
                n.pos = (0.0, y);
                n.actual = Size::new(self.total_width(), self.row_height);
                n.selected = false;
                n.text = self.rows[dr]
                    .get(GROUP_HEADER_TEXT_FIELD)
                    .cloned()
                    .unwrap_or_default();
                kid_index += 1;
                continue;
            }
            for ci in 0..col_n {
                let idx = kid_index + ci;
                let Some(&c) = kids.get(idx) else { continue };
                let n = ctx.tree.node_mut(c);
                n.pos = (self.col_x(ci), y);
                n.actual = Size::new(self.col_width(ci), self.row_height);
                n.selected = self.selected_row == Some(source);
                n.text = self.cell_text_for_source(source, ci);
                n.style_overrides.insert("rowIndex".into(), crate::core::StyleValue::Number(source as Px));
                n.style_overrides.insert("colIndex".into(), crate::core::StyleValue::Number(ci as Px));
            }
            kid_index += col_n;
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click && self.click_at(ev.local_x, ev.local_y) {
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

    fn grid() -> DataGrid {
        DataGrid::new()
            .with_columns(vec![
                DataGridColumn::new("姓名", "name").with_width(100.0),
                DataGridColumn::new("薪资", "salary").with_width(110.0).with_format("$#,##0"),
                DataGridColumn::new("占比", "ratio").with_width(80.0).with_format("0.0%"),
            ])
            .with_data(vec![
                row_of(&[("name", "Alice"), ("salary", "85000"), ("ratio", "0.256")]),
                row_of(&[("name", "Bob"), ("salary", "42000"), ("ratio", "0.126")]),
                row_of(&[("name", "Carol"), ("salary", "123456"), ("ratio", "0.37")]),
            ])
    }

    #[test]
    fn format_strings_cover_legacy_cases() {
        assert_eq!(format_cell_value("1234.5", "#,##0.00"), "1,234.50");
        assert_eq!(format_cell_value("85000", "$#,##0"), "$85,000");
        assert_eq!(format_cell_value("123456", "$#,##0"), "$123,456");
        assert_eq!(format_cell_value("0.256", "0.0%"), "25.6%");
        assert_eq!(format_cell_value("0.375", "0.00%"), "37.50%");
        assert_eq!(format_cell_value("42", "0"), "42");
        assert_eq!(format_cell_value("-1234.5", "#,##0.00"), "-1,234.50");
        assert_eq!(format_cell_value("-1234.5", "$#,##0.00"), "-$1,234.50");
        assert_eq!(format_cell_value("85000", "money"), "$85,000.00");
        assert_eq!(format_cell_value("5551234567", "phone"), "(555) 123-4567");
        assert_eq!(format_cell_value("123456789", "ssn"), "123-45-6789");
        assert_eq!(format_cell_value("123456789", "###-##-####"), "123-45-6789");
        assert_eq!(format_cell_value("5551234567", "(###) ###-####"), "(555) 123-4567");
        assert_eq!(format_cell_value("12345", "zip"), "12345");
        assert_eq!(format_cell_value("1980-02-03", "shortdate"), "02/03/1980");
        assert_eq!(format_cell_value("abc", "#,##0.00"), "abc");
        assert_eq!(format_cell_value("1234", ""), "1234");
    }

    #[test]
    fn sorting_toggles_and_orders_numerically() {
        let mut g = grid();
        assert_eq!(g.sorted_indices(), vec![0, 1, 2]);
        g.sort_by(1); // 薪资升序
        assert_eq!(g.sorted_indices(), vec![1, 0, 2]);
        assert!(!g.sort_descending);
        g.sort_by(1); // 再点切换降序
        assert!(g.sort_descending);
        assert_eq!(g.sorted_indices(), vec![2, 0, 1]);
        assert_eq!(g.cell_text(0, 1), "$123,456");
        assert_eq!(g.cell_text(2, 1), "$42,000");
        // 名称列按字符串排
        g.sort_by(0);
        assert_eq!(g.sorted_indices(), vec![0, 1, 2]);
    }

    #[test]
    fn click_header_sorts_and_body_selects_source_row() {
        let mut g = grid();
        assert!(g.click_at(150.0, 10.0));
        assert_eq!(g.sort_column, Some(1));
        // 身体第二显示行 → 源行 0（升序后顺序 1,0,2）
        assert!(g.click_at(50.0, g.header_height + 25.0));
        assert_eq!(g.selected_row, Some(0));
        // 点击不可排序列的表头不处理
        let mut g2 = grid();
        g2.columns[0].sortable = false;
        assert!(!g2.click_at(50.0, 10.0));
    }

    #[test]
    fn measure_and_select_next_follow_display_order() {
        let mut g = grid();
        let s = g.measure_grid();
        assert_eq!(s.w, 290.0);
        assert_eq!(s.h, 22.0 + 3.0 * 20.0);
        g.sort_by(1);
        g.select_next();
        assert_eq!(g.selected_row, Some(1)); // 升序第一显示行是源行 1
        g.select_next();
        assert_eq!(g.selected_row, Some(0));
    }

    #[test]
    fn group_headers_preserve_order_and_do_not_create_cells() {
        let mut rows = grid().rows;
        let mut group = DataRow::new();
        group.insert(GROUP_HEADER_TEXT_FIELD.to_string(), "20s · 3 行".to_string());
        rows.insert(0, group);
        let mut grouped = DataGrid::new()
            .with_columns(grid().columns)
            .with_data(rows)
            .with_preserved_row_order(true)
            .with_group_header_rows(vec![0]);
        grouped.sort_column = Some(1);
        assert_eq!(grouped.sorted_indices(), vec![0, 1, 2, 3]);
        assert!(!grouped.click_at(50.0, grouped.header_height + 5.0));
        assert!(grouped.click_at(50.0, grouped.header_height + 25.0));
        assert_eq!(grouped.selected_row, Some(1));

        let mut root = UiRoot::new(400.0, 200.0);
        let id = root.mount(Some(Box::new(grouped)), None);
        root.tree.node_mut(id).explicit = Size::new(290.0, 102.0);
        root.validate();
        let children = root.tree.node(id).children.clone();
        assert_eq!(children.len(), 3 + 1 + 3 * 3);
        assert_eq!(root.tree.node(children[3]).text, "20s · 3 行");
        assert_eq!(root.tree.node(children[3]).pos.1, 22.0);
        assert_eq!(root.tree.node(children[4]).pos.1, 42.0);
    }

    #[test]
    fn ui_root_routes_child_paint_nodes_to_grid_events() {
        let mut root = UiRoot::new(400.0, 200.0);
        let id = root.mount(Some(Box::new(grid())), None);
        root.tree.node_mut(id).explicit = Size::new(290.0, 82.0);
        root.validate();
        assert_eq!(root.pointer_up(150.0, 10.0), Some(id));
        let grid = root.component(id).unwrap().as_any().unwrap().downcast_ref::<DataGrid>().unwrap();
        assert_eq!(grid.sort_column, Some(1));
        assert_eq!(root.pointer_up(50.0, 47.0), Some(id));
        let grid = root.component(id).unwrap().as_any().unwrap().downcast_ref::<DataGrid>().unwrap();
        assert_eq!(grid.selected_row, Some(0));
    }
}
