//! `Specs.as` 的 Rust 移植：积木/类别元数据与默认参数。

use std::cell::RefCell;
use std::collections::HashMap;

use crate::value::Value;

pub const GET_VAR: &str = "readVariable";
pub const SET_VAR: &str = "setVar:to:";
pub const CHANGE_VAR: &str = "changeVar:by:";
pub const GET_LIST: &str = "contentsOfList:";
pub const CALL: &str = "call";
pub const PROCEDURE_DEF: &str = "procDef";
pub const GET_PARAM: &str = "getParam";

pub const MOTION_CATEGORY: i32 = 1;
pub const EVENTS_CATEGORY: i32 = 5;
pub const CONTROL_CATEGORY: i32 = 6;
pub const DATA_CATEGORY: i32 = 9;
pub const MY_BLOCKS_CATEGORY: i32 = 10;
pub const LIST_CATEGORY: i32 = 12;
pub const SENSOR_CATEGORY: i32 = 20;
pub const WEDO_CATEGORY: i32 = 21;
pub const MIDI_CATEGORY: i32 = 30;

pub const VARIABLE_COLOR: i32 = 15233051;
pub const LIST_COLOR: i32 = 13717270;
pub const PROCEDURE_COLOR: i32 = 5447321;
pub const PARAMETER_COLOR: i32 = 5851057;
pub const EXTENSIONS_COLOR: i32 = 6034539;
const UNDEFINED_COLOR: i32 = 13903912;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: i32,
    pub name: &'static str,
    pub color: i32,
}

pub const CATEGORIES: &[Category] = &[
    Category { id: 0, name: "undefined", color: 13903912 },
    Category { id: 1, name: "Motion", color: 4877524 },
    Category { id: 2, name: "Looks", color: 9394398 },
    Category { id: 3, name: "Sound", color: 13585113 },
    Category { id: 4, name: "Pen", color: 33688 },
    Category { id: 5, name: "Events", color: 13992192 },
    Category { id: 6, name: "Control", color: 14918945 },
    Category { id: 7, name: "Sensing", color: 300252 },
    Category { id: 8, name: "Operators", color: 6472211 },
    Category { id: 9, name: "Data", color: VARIABLE_COLOR },
    Category { id: 10, name: "More Blocks", color: PROCEDURE_COLOR },
    Category { id: 11, name: "Parameter", color: PARAMETER_COLOR },
    Category { id: 12, name: "List", color: LIST_COLOR },
    Category { id: 20, name: "Exension", color: EXTENSIONS_COLOR },
    Category { id: 21, name: "Exension", color: EXTENSIONS_COLOR },
    Category { id: 30, name: "Exension", color: EXTENSIONS_COLOR },
];

#[derive(Clone, Debug, PartialEq)]
pub enum SpecDefault {
    Str(String),
    Num(f64),
    Bool(bool),
}

impl SpecDefault {
    pub fn to_value(&self) -> Value {
        match self {
            SpecDefault::Str(s) => Value::String(s.clone()),
            SpecDefault::Num(n) => Value::Number(*n),
            SpecDefault::Bool(b) => Value::Bool(*b),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandSpec {
    pub spec: String,
    pub kind: String,
    pub category: i32,
    pub op: String,
    pub defaults: Vec<SpecDefault>,
    pub separator: bool,
}

impl CommandSpec {
    pub fn separator(spec: &str) -> Self {
        Self {
            spec: spec.to_string(),
            kind: String::new(),
            category: 0,
            op: String::new(),
            defaults: Vec::new(),
            separator: true,
        }
    }
}

thread_local! {
    /// 对应 `Specs.categories[i][2]` 运行时可写覆盖（`BlockColorEditor.apply`）。
    static CATEGORY_COLOR_OVERRIDES: RefCell<HashMap<i32, i32>> =
        RefCell::new(HashMap::new());
    static VARIABLE_COLOR_OVERRIDE: RefCell<Option<i32>> = const { RefCell::new(None) };
    static LIST_COLOR_OVERRIDE: RefCell<Option<i32>> = const { RefCell::new(None) };
    static PROCEDURE_COLOR_OVERRIDE: RefCell<Option<i32>> = const { RefCell::new(None) };
    static PARAMETER_COLOR_OVERRIDE: RefCell<Option<i32>> = const { RefCell::new(None) };
    static EXTENSIONS_COLOR_OVERRIDE: RefCell<Option<i32>> = const { RefCell::new(None) };
}

/// 对应 `Specs.categories` 运行期可写颜色（通过 `BlockColorEditor` 修改）。
pub fn runtime_variable_color() -> i32 {
    VARIABLE_COLOR_OVERRIDE.with(|c| c.borrow().unwrap_or(VARIABLE_COLOR))
}
pub fn runtime_list_color() -> i32 {
    LIST_COLOR_OVERRIDE.with(|c| c.borrow().unwrap_or(LIST_COLOR))
}
pub fn runtime_procedure_color() -> i32 {
    PROCEDURE_COLOR_OVERRIDE.with(|c| c.borrow().unwrap_or(PROCEDURE_COLOR))
}
pub fn runtime_parameter_color() -> i32 {
    PARAMETER_COLOR_OVERRIDE.with(|c| c.borrow().unwrap_or(PARAMETER_COLOR))
}
pub fn runtime_extensions_color() -> i32 {
    EXTENSIONS_COLOR_OVERRIDE.with(|c| c.borrow().unwrap_or(EXTENSIONS_COLOR))
}

/// 对应 `BlockColorEditor.setCategoryColor`：
/// 遍历 `Specs.categories` 把名称匹配的类别颜色写为 `color`，并处理特殊名称
/// `Data`/`List`/`More Blocks`/`Parameter`/`Exension` 对 `Specs.*Color` 的更新。
pub fn set_category_color(name: &str, color: i32) {
    for cat in CATEGORIES {
        if cat.name == name {
            CATEGORY_COLOR_OVERRIDES.with(|c| {
                c.borrow_mut().insert(cat.id, color);
            });
        }
        match name {
            "Data" => VARIABLE_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = Some(color)),
            "List" => LIST_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = Some(color)),
            "More Blocks" => PROCEDURE_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = Some(color)),
            "Parameter" => PARAMETER_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = Some(color)),
            "Exension" => EXTENSIONS_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = Some(color)),
            _ => {}
        }
    }
}

/// 重置所有运行期类别颜色覆盖（测试/重新加载工程用）。
pub fn reset_category_colors() {
    CATEGORY_COLOR_OVERRIDES.with(|c| c.borrow_mut().clear());
    VARIABLE_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = None);
    LIST_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = None);
    PROCEDURE_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = None);
    PARAMETER_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = None);
    EXTENSIONS_COLOR_OVERRIDE.with(|c| *c.borrow_mut() = None);
}

/// 类别 id 的有效颜色（含运行期覆盖）。
pub fn category_color(category: i32) -> i32 {
    let c = if category > 100 { category - 100 } else { category };
    if let Some(v) = CATEGORY_COLOR_OVERRIDES.with(|m| m.borrow().get(&c).copied()) {
        return v;
    }
    match c {
        9 => runtime_variable_color(),
        10 => runtime_procedure_color(),
        11 => runtime_parameter_color(),
        12 => runtime_list_color(),
        20 | 21 | 30 => runtime_extensions_color(),
        _ => CATEGORIES
            .iter()
            .find(|cat| cat.id == c)
            .map(|cat| cat.color)
            .unwrap_or(UNDEFINED_COLOR),
    }
}

/// 原版 `Specs.categories` 的类别颜色（`>100` 归并到主类别）。
pub fn block_color(category: i32) -> i32 {
    category_color(category)
}

pub fn entry_for_category(name: &str) -> (i32, &str, i32) {
    match CATEGORIES.iter().find(|cat| cat.name == name) {
        Some(cat) => (cat.id, cat.name, category_color(cat.id)),
        None => (1, name, 16711680),
    }
}

pub fn name_for_category(category: i32) -> &'static str {
    let c = if category > 100 { category - 100 } else { category };
    CATEGORIES
        .iter()
        .find(|cat| cat.id == c)
        .map(|cat| cat.name)
        .unwrap_or("Unknown")
}

/// 全部 `Specs.commands`（按原顺序；查找 op 时取第一条，与原版一致）。
pub fn commands() -> Vec<CommandSpec> {
    super::specs_data::command_specs()
}

pub fn spec_for_op(op: &str) -> Option<CommandSpec> {
    if op == "\\" {
        // BlockIO 对反斜杠取模 op 的兼容处理
        return spec_for_op("%");
    }
    super::specs_data::command_specs()
        .into_iter()
        .find(|c| !c.separator && c.op == op)
}

/// 解析 spec 中的 `%x.menu` 参数占位符，返回 (类型字符, 菜单名)。
pub fn parse_spec_args(spec: &str) -> Vec<(char, String)> {
    let mut out = Vec::new();
    let chars: Vec<char> = spec.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && i + 1 < chars.len() && "bcdmns".contains(chars[i + 1]) {
            let kind = chars[i + 1];
            i += 2;
            let mut menu = String::new();
            if i < chars.len() && chars[i] == '.' {
                i += 1;
                let start = i;
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || chars[i] == '_')
                {
                    i += 1;
                }
                menu = chars[start..i].iter().collect();
            }
            out.push((kind, menu));
        } else {
            i += 1;
        }
    }
    out
}

/// `Specs.IconNamed` 的图标名列表（无位图资源时由 UI 层绘制）。
pub const ICON_NAMES: &[&str] = &["greenFlag", "stop", "turnLeft", "turnRight"];
