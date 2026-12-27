//! `myas3.data`：数据绑定与变更跟踪（`BindingModel` / `CollectionObserver` /
//! `ObjectTrace` / `InsertingNewEvent`），数据源为最小 `IList` 模型。

pub mod binding_model;
pub mod collection_observer;
pub mod inserting_new_event;
pub mod list;
pub mod object_trace;

pub use binding_model::BindingModel;
pub use collection_observer::CollectionObserver;
pub use inserting_new_event::InsertingNewEvent;
pub use list::{deep_copy, CollectionChange, CollectionEventKind, ListItem, PropertyChange, SimpleList};
pub use object_trace::ObjectTrace;