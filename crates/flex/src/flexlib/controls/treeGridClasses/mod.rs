//! flexlib.controls.treeGridClasses：最小结构与渲染器。

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeGridItemRenderer {
    pub text: String,
    pub selected: bool,
    pub clicks: usize,
}

impl TreeGridItemRenderer {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), selected: false, clicks: 0 }
    }
    pub fn click(&mut self) {
        self.clicks += 1;
        self.selected = !self.selected;
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeGridListData {
    pub row: usize,
    pub column: usize,
    pub text: String,
    pub data_field: String,
    pub column_index: usize,
    pub uid: String,
    pub owner: String,
    pub depth: i32,
    pub disclosure_icon: Option<String>,
    pub has_children: bool,
    pub has_sibling: bool,
    pub icon: Option<String>,
    pub indent: i32,
    pub indentation_gap: i32,
    pub trunk: String,
    pub trunk_offset_top: f32,
    pub trunk_offset_bottom: f32,
    pub item: Option<String>,
}

impl TreeGridListData {
    pub fn new(row: usize, column: usize) -> Self {
        Self { row, column, ..Default::default() }
    }
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }
    pub fn with_depth(mut self, depth: i32) -> Self {
        self.depth = depth;
        self
    }
}
