//! `myas3.data.BindingModel`：绑定到一个列表的当前位置模型
//! （导航、插入、删除、新增事件），变更交给 [`CollectionObserver`] 跟踪。
//!
//! 与 AS3 的偏差：`filterFunction` / `filter` 在原版为空实现，保持 no-op；
//! `listControl` 在原版以 `null` 处理器挂监听（缺陷），本移植仅记录控件 id。

use super::collection_observer::CollectionObserver;
use super::list::SimpleList;
use super::object_trace::ObjectTrace;
use crate::myas3::Value;

pub struct BindingModel {
    list_control: Option<usize>,
    collection: SimpleList,
    observer: CollectionObserver,
    current_index: i32,
}

impl BindingModel {
    pub const CURRENT_ITEM_CHANGED: &'static str = "currentItemChanged";

    pub fn new() -> Self {
        Self {
            list_control: None,
            collection: SimpleList::new(),
            observer: CollectionObserver::new(),
            current_index: 0,
        }
    }

    pub fn set_list_control(&mut self, control: Option<usize>) {
        self.list_control = control;
    }
    pub fn list_control(&self) -> Option<usize> {
        self.list_control
    }

    pub fn set_source(&mut self, list: SimpleList) {
        self.collection = list;
        self.set_current_index(0);
        self.observer.reset(&mut self.collection);
    }

    pub fn source(&self) -> &SimpleList {
        &self.collection
    }
    pub fn source_mut(&mut self) -> &mut SimpleList {
        &mut self.collection
    }
    pub fn observer(&self) -> &CollectionObserver {
        &self.observer
    }

    pub fn insert(&mut self, value: Value, first: bool) -> usize {
        let change = if first {
            self.collection.add_item_at(value, 0)
        } else {
            self.collection.add_item(value)
        };
        self.observer.on_collection_change(&change);
        let index = if first {
            0
        } else {
            self.collection.len() - 1
        };
        self.set_current_index(index as i32);
        index
    }

    pub fn insert_new_at_first(&mut self, factory: impl FnOnce() -> Option<Value>) -> Option<Value> {
        self.insert_new(true, factory)
    }
    pub fn insert_new_at_last(&mut self, factory: impl FnOnce() -> Option<Value>) -> Option<Value> {
        self.insert_new(false, factory)
    }

    /// 对应 AS3 `insertNew`：先分发 `InsertingNewEvent`（`factory` 扮演监听者
    /// 设置 `newObject`），有对象且未取消时插入并返回当前项。
    pub fn insert_new(
        &mut self,
        first: bool,
        factory: impl FnOnce() -> Option<Value>,
    ) -> Option<Value> {
        let new_object = factory();
        match new_object {
            Some(obj) => {
                self.insert(obj, first);
                self.current_item()
            }
            None => None,
        }
    }

    pub fn remove(&mut self) {
        if self.collection.is_empty() {
            return;
        }
        if let Some(change) = self.collection.remove_item_at(self.current_index as usize) {
            self.observer.on_collection_change(&change);
        }
        let index = self.current_index.min(self.collection.len().saturating_sub(1) as i32);
        self.set_current_index(index);
    }

    pub fn apply_changes(&mut self) {
        self.observer.apply_changes();
    }
    pub fn discard_changes(&mut self) {
        self.observer.discard_changes();
    }

    pub fn current_is_inserted(&self) -> bool {
        self.current_item()
            .and_then(|item| self.trace_for(&item))
            .map(|t| t.kind == ObjectTrace::INSERT)
            .unwrap_or(false)
    }
    pub fn current_is_updated(&self) -> bool {
        self.current_item()
            .and_then(|item| self.trace_for(&item))
            .map(|t| t.kind == ObjectTrace::UPDATE)
            .unwrap_or(false)
    }

    pub fn current_item(&self) -> Option<Value> {
        if self.current_index < 0 {
            return None;
        }
        self.collection.get_item_at(self.current_index as usize)
    }
    pub fn set_current_item(&mut self, value: Value) {
        let index = self.collection.get_item_index(&value);
        self.set_current_index(index);
    }
    pub fn current_index(&self) -> i32 {
        self.current_index
    }

    pub fn move_first(&mut self) {
        if self.current_index > 0 {
            self.set_current_index(0);
        }
    }
    pub fn move_next(&mut self) {
        if (self.current_index as usize) < self.collection.len().saturating_sub(1) {
            self.set_current_index(self.current_index + 1);
        }
    }
    pub fn move_previous(&mut self) {
        if self.current_index > 0 {
            self.set_current_index(self.current_index - 1);
        }
    }
    pub fn move_last(&mut self) {
        if (self.current_index as usize) < self.collection.len().saturating_sub(1) {
            self.set_current_index(self.collection.len().saturating_sub(1) as i32);
        }
    }

    /// AS3 原版为空实现。
    pub fn set_filter_function(&mut self, _func: Option<fn(&Value) -> bool>) {}
    /// AS3 原版为空实现。
    pub fn filter(&mut self, _property: &str, _value: Value) {}

    fn trace_for(&self, data: &Value) -> Option<&ObjectTrace> {
        self.observer.traces().iter().find(|t| &t.data == data)
    }

    fn set_current_index(&mut self, index: i32) {
        if index >= 0 && (index as usize) < self.collection.len() {
            self.current_index = index;
            // AS3 在此分发 CURRENT_ITEM_CHANGED 事件；Rust 模型以返回值/状态体现。
        }
    }
}

impl Default for BindingModel {
    fn default() -> Self {
        Self::new()
    }
}