//! `myas3.controls.TreeCheckBoxRenderer` + `TreeCheckBoxChangeEvent`：
//! 带复选框的树项渲染器模型。复选框状态读写数据项的 `selectedField`
//! 字段（缺省 `"selected"`），变更时分发 `treeCheckBoxChange` 事件。

use crate::myas3::Value;

pub struct TreeCheckBoxChangeEvent {
    pub data_item: Value,
    pub check_box_selected: bool,
    pub bubbles: bool,
    pub cancelable: bool,
}

impl TreeCheckBoxChangeEvent {
    pub const TREE_CHECKBOX_CHANGE: &'static str = "treeCheckBoxChange";

    pub fn new(data_item: Value, check_box_selected: bool, bubbles: bool, cancelable: bool) -> Self {
        Self {
            data_item,
            check_box_selected,
            bubbles,
            cancelable,
        }
    }
    pub fn event_type(&self) -> &'static str {
        Self::TREE_CHECKBOX_CHANGE
    }
}

#[derive(Clone, Debug)]
pub struct TreeCheckBoxRenderer {
    selected_field: String,
    check_box_selected: bool,
}

impl TreeCheckBoxRenderer {
    pub fn new() -> Self {
        Self {
            selected_field: "selected".to_string(),
            check_box_selected: false,
        }
    }
    pub fn selected_field(&self) -> &str {
        &self.selected_field
    }
    pub fn set_selected_field(&mut self, field: impl Into<String>) {
        self.selected_field = field.into();
    }
    pub fn check_box_selected(&self) -> bool {
        self.check_box_selected
    }

    /// 对应 AS3 `commitProperties`：从数据项初始化复选框（字段未定义时为 `false`）。
    pub fn commit_properties(&mut self, data: Option<&Value>) -> bool {
        self.check_box_selected = match data {
            Some(data) => {
                let value = data.get_property(&self.selected_field);
                if value.is_null() {
                    false
                } else {
                    value.is_truthy()
                }
            }
            None => false,
        };
        self.check_box_selected
    }

    /// 对应 AS3 `changeHandler`：字段已定义时把选中状态写回数据项，
    /// 并返回分发的变更事件。
    pub fn change_handler(&mut self, data: &mut Value, selected: bool) -> TreeCheckBoxChangeEvent {
        self.check_box_selected = selected;
        if !data.get_property(&self.selected_field).is_null() {
            data.set_property(&self.selected_field, Value::boolean(selected));
        }
        TreeCheckBoxChangeEvent::new(data.clone(), selected, true, false)
    }
}

impl Default for TreeCheckBoxRenderer {
    fn default() -> Self {
        Self::new()
    }
}