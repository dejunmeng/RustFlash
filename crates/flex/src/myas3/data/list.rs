//! 最小 `IList` 模型：`BindingModel` / `CollectionObserver` 的数据源。
//! 与 AS3 的 `ListCollectionView` 不同，变更不走事件总线，调用方拿到
//! [`CollectionChange`] 后显式交给观察者处理。

use crate::myas3::Value;
use std::collections::BTreeMap;

/// 集合变更（对应 `mx.events.CollectionEventKind`）。
#[derive(Clone, Debug, PartialEq)]
pub enum CollectionChange {
    Add { items: Vec<Value>, index: usize },
    Update { property_change: PropertyChange },
    Replace { index: usize, old: Value, new: Value },
    Remove { items: Vec<Value>, index: usize },
    Reset,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CollectionEventKind {
    Add,
    Update,
    Replace,
    Remove,
    Reset,
}

/// 属性变更（对应 `PropertyChangeEvent` 的 `source` / `property` / `oldValue`）。
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyChange {
    pub source: Value,
    pub property: String,
    pub old_value: Value,
    pub new_value: Value,
}

/// 一个列表项：`proxied` 标记是否已由 `CollectionObserver` 包装为代理
/// （AS3 中的 `ObjectProxy`），代理项的字段写会产生 `Update` 变更。
#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    pub value: Value,
    pub proxied: bool,
}

impl ListItem {
    pub fn new(value: Value) -> Self {
        Self {
            value,
            proxied: false,
        }
    }
    pub fn proxy(value: Value) -> Self {
        Self {
            value,
            proxied: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SimpleList {
    items: Vec<ListItem>,
}

impl SimpleList {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn from_values(values: Vec<Value>) -> Self {
        Self {
            items: values.into_iter().map(ListItem::new).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn get_item_at(&self, index: usize) -> Option<Value> {
        self.items.get(index).map(|item| item.value.clone())
    }
    pub fn get_item_index(&self, value: &Value) -> i32 {
        self.items
            .iter()
            .position(|item| &item.value == value)
            .map(|i| i as i32)
            .unwrap_or(-1)
    }
    pub fn items(&self) -> &[ListItem] {
        &self.items
    }

    pub fn add_item(&mut self, value: Value) -> CollectionChange {
        let index = self.items.len();
        self.items.push(ListItem::new(value.clone()));
        CollectionChange::Add {
            items: vec![value],
            index,
        }
    }

    pub fn add_item_at(&mut self, value: Value, index: usize) -> CollectionChange {
        let index = index.min(self.items.len());
        self.items.insert(index, ListItem::new(value.clone()));
        CollectionChange::Add {
            items: vec![value],
            index,
        }
    }

    pub fn remove_item_at(&mut self, index: usize) -> Option<CollectionChange> {
        if index >= self.items.len() {
            return None;
        }
        let removed = self.items.remove(index);
        Some(CollectionChange::Remove {
            items: vec![removed.value],
            index,
        })
    }

    pub fn set_item_at(&mut self, value: Value, index: usize) -> Option<CollectionChange> {
        let slot = self.items.get_mut(index)?;
        let old = std::mem::replace(&mut slot.value, value.clone());
        Some(CollectionChange::Replace {
            index,
            old,
            new: value,
        })
    }

    /// 向某项写字段：代理项产生 `Update` 变更（AS3 `ObjectProxy` 行为），
    /// 普通项直接写入并返回 `None`。
    pub fn set_property(&mut self, index: usize, property: &str, value: Value) -> Option<CollectionChange> {
        let item = self.items.get_mut(index)?;
        if !item.proxied {
            item.value.set_property(property, value);
            return None;
        }
        let old_value = item.value.get_property(property);
        item.value.set_property(property, value.clone());
        Some(CollectionChange::Update {
            property_change: PropertyChange {
                source: item.value.clone(),
                property: property.to_string(),
                old_value,
                new_value: value,
            },
        })
    }

    pub fn mark_proxied(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.proxied = true;
        }
    }

    pub fn clear(&mut self) -> CollectionChange {
        self.items.clear();
        CollectionChange::Reset
    }
}

/// 深度拷贝记录值（对应 `mx.utils.ObjectUtil.copy` 的简化版）。
pub fn deep_copy(value: &Value) -> Value {
    match value {
        Value::Record(map) => Value::Record(
            map.iter()
                .map(|(k, v)| (k.clone(), deep_copy(v)))
                .collect::<BTreeMap<_, _>>(),
        ),
        Value::Array(items) => Value::array(items.iter().map(deep_copy).collect()),
        other => other.clone(),
    }
}