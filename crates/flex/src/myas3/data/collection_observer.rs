//! `myas3.data.CollectionObserver`：跟踪集合的增/改/删，生成
//! [`ObjectTrace`] 列表；`reset` 时把各项包装为代理（`proxied` 标记），
//! 使后续字段写被记录为 `UPDATE`。
//!
//! 与 AS3 的偏差：`discardChanges` 在原版为空实现；本移植保持同样的
//! 「不恢复数据」语义（仅保留跟踪记录不动），`applyChanges` 清空跟踪记录。

use super::list::{CollectionChange, PropertyChange, SimpleList};
use super::object_trace::ObjectTrace;
use crate::myas3::Value;

pub struct CollectionObserver {
    traces: Vec<ObjectTrace>,
    disabled: bool,
}

impl CollectionObserver {
    pub fn new() -> Self {
        Self {
            traces: Vec::new(),
            disabled: false,
        }
    }

    pub fn traces(&self) -> &[ObjectTrace] {
        &self.traces
    }
    /// 对应 AS3 的 `CollectionTrace`（跟踪记录列表）。
    pub fn collection_trace(&self) -> &[ObjectTrace] {
        &self.traces
    }
    pub fn changed_count(&self) -> usize {
        self.traces.len()
    }
    pub fn disabled(&self) -> bool {
        self.disabled
    }
    pub fn set_disabled(&mut self, value: bool) {
        self.disabled = value;
    }

    /// 绑定到新列表：解绑旧列表、把所有项包装为代理、清空跟踪记录。
    pub fn reset(&mut self, list: &mut SimpleList) {
        self.disabled = true;
        for i in 0..list.len() {
            list.mark_proxied(i);
        }
        self.traces.clear();
        self.disabled = false;
    }

    pub fn apply_changes(&mut self) {
        self.traces.clear();
    }

    /// AS3 原版为空实现：保留跟踪记录，不恢复数据。
    pub fn discard_changes(&mut self) {}

    /// 处理一次集合变更（`disabled` 时忽略，与 AS3 一致）。
    pub fn on_collection_change(&mut self, change: &CollectionChange) {
        if self.disabled {
            return;
        }
        match change {
            CollectionChange::Add { items, .. } => self.trace_added_items(items),
            CollectionChange::Update { property_change } => {
                self.trace_updated_items(std::slice::from_ref(property_change));
            }
            CollectionChange::Replace { .. } => {
                panic!("无法跟踪项替换");
            }
            CollectionChange::Remove { items, .. } => self.trace_removed_items(items),
            CollectionChange::Reset => {
                panic!("无法跟踪清空集合");
            }
        }
    }

    fn trace_added_items(&mut self, items: &[Value]) {
        for item in items {
            self.traces.push(ObjectTrace::insert(item.clone()));
        }
    }

    fn trace_updated_items(&mut self, changes: &[PropertyChange]) {
        for change in changes {
            if let Some(trace) = self.find_obj_trace(&change.source) {
                if trace.kind == ObjectTrace::DELETE {
                    trace.kind = ObjectTrace::UPDATE;
                }
            } else {
                let mut old_obj = super::list::deep_copy(&change.source);
                old_obj.set_property(&change.property, change.old_value.clone());
                self.traces.push(ObjectTrace::update(
                    change.source.clone(),
                    old_obj,
                ));
            }
        }
    }

    fn trace_removed_items(&mut self, items: &[Value]) {
        for item in items {
            if let Some(trace) = self.find_obj_trace(item) {
                if trace.kind == ObjectTrace::INSERT {
                    // 刚插入又删除：直接撤销该跟踪记录
                    self.traces.retain(|t| t.data != *item || t.kind != ObjectTrace::INSERT);
                } else {
                    trace.kind = ObjectTrace::DELETE;
                }
            } else {
                self.traces.push(ObjectTrace::delete(item.clone()));
            }
        }
    }

    pub fn find_obj_trace(&mut self, data: &Value) -> Option<&mut ObjectTrace> {
        self.traces.iter_mut().find(|t| &t.data == data)
    }
}

impl Default for CollectionObserver {
    fn default() -> Self {
        Self::new()
    }
}