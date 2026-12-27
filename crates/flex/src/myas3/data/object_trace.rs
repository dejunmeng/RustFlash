//! `myas3.data.ObjectTrace`：集合中一条增/改/删的跟踪记录。

use crate::myas3::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectTrace {
    pub kind: i32,
    pub data: Value,
    pub old: Option<Value>,
}

impl ObjectTrace {
    pub fn new(kind: i32, data: Value, old: Option<Value>) -> Self {
        Self { kind, data, old }
    }
    pub fn insert(data: Value) -> Self {
        Self::new(ObjectTrace::INSERT, data, None)
    }
    pub fn update(data: Value, old: Value) -> Self {
        Self::new(ObjectTrace::UPDATE, data, Some(old))
    }
    pub fn delete(data: Value) -> Self {
        Self::new(ObjectTrace::DELETE, data.clone(), Some(data))
    }

    pub fn equals(&self, other: &ObjectTrace) -> bool {
        if self.kind != other.kind {
            return false;
        }
        match (&self.old, &other.old) {
            (None, None) => self.data == other.data,
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    pub const INSERT: i32 = 1;
    pub const UPDATE: i32 = 2;
    pub const DELETE: i32 = 3;
}