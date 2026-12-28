//! `interpreter/Variable.as` 的 Rust 移植；实际定义在 `scratch::obj::Variable`。
//!
//! 原版 `Variable` 只含 `name/value/watcher/isPersistent`，这里重导出以便按
//! AS3 目录结构引用。

pub use crate::scratch::obj::Variable;
pub use crate::value::Value;

impl Variable {
    pub fn new_number(name: &str, value: f64) -> Self {
        Variable::new(name, Value::Number(value))
    }
}
