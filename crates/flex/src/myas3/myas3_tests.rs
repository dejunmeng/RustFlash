//! myas3 移植行为测试：覆盖 linqas 查询链、data 跟踪、controls 状态机与 rpc 链式回调。

use super::controls::*;
use super::data::*;
use super::linqas::*;
use super::rpc::*;
use super::utils::*;
use super::Value;
use std::cell::RefCell;
use std::rc::Rc;

fn person(name: &str, age: i64, dept: &str) -> Value {
    Value::record([
        ("name", Value::string(name)),
        ("age", Value::int(age)),
        ("dept", Value::string(dept)),
    ])
}

fn people() -> Vec<Value> {
    vec![
        person("amy", 30, "eng"),
        person("bob", 25, "ops"),
        person("cid", 35, "eng"),
        person("dan", 22, "ops"),
    ]
}

// ---------- linqas ----------

#[test]
fn query_filter_and_select_property() {
    let result = Query::new(people())
        .filter(|v| v.get_property("age").as_number().unwrap_or(0.0) >= 30.0)
        .select(Selector::property("name"))
        .to_array();
    assert_eq!(result, vec![Value::string("amy"), Value::string("cid")]);
}

#[test]
fn query_select_multi_props_and_func() {
    let result = Query::new(people())
        .select(Selector::properties(vec!["name".into(), "dept".into()]))
        .to_array();
    assert_eq!(result.len(), 4);
    assert_eq!(result[0].get_property("name"), Value::string("amy"));
    assert_eq!(result[0].get_property("age"), Value::Null);

    let doubled = Query::new(vec![Value::int(1), Value::int(2)])
        .select(Selector::func(|v| Value::int(v.as_int().unwrap() * 2)))
        .to_array();
    assert_eq!(doubled, vec![Value::int(2), Value::int(4)]);
}

#[test]
fn query_order_by_field_and_desc() {
    let asc = Query::new(people())
        .order_by(SortKey::field("age"))
        .select(Selector::property("name"))
        .to_array();
    assert_eq!(
        asc,
        vec![
            Value::string("dan"),
            Value::string("bob"),
            Value::string("amy"),
            Value::string("cid")
        ]
    );
    let desc = Query::new(people())
        .order_by_desc(SortKey::field("age"))
        .select(Selector::property("name"))
        .to_array();
    assert_eq!(desc[0], Value::string("cid"));
    assert_eq!(desc[3], Value::string("dan"));
}

#[test]
fn query_aggregates() {
    assert_eq!(Query::new(people()).count_all(), 4);
    assert_eq!(
        Query::new(people()).count(Some(|v: &Value| v.get_property("dept") == Value::string("eng"))),
        2
    );
    assert_eq!(
        Query::new(people()).sum(Some(|v: &Value| v.get_property("age").clone())),
        112.0
    );
    assert_eq!(Query::new(vec![Value::int(1), Value::int(2), Value::int(3)]).sum_all(), 6.0);
    assert_eq!(Query::new(vec![Value::int(3), Value::int(1)]).min_all(), 1.0);
    assert_eq!(Query::new(vec![Value::int(3), Value::int(1)]).max_all(), 3.0);
    assert_eq!(Query::new(vec![Value::int(2), Value::int(4)]).avg_all(), 3.0);
    let total = Query::new(people()).aggregate(Value::int(0), |acc, e| {
        Value::int(acc.as_int().unwrap() + e.get_property("age").as_int().unwrap())
    });
    assert_eq!(total, Value::int(112));
}

#[test]
fn query_group_by_dept() {
    let groups = Query::new(people())
        .group_by(KeySelector::property("dept"))
        .to_array();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].get_property("key"), Value::string("eng"));
    assert_eq!(groups[0].get_property("elements").as_array().unwrap().len(), 2);
    assert_eq!(groups[1].get_property("key"), Value::string("ops"));
}

#[test]
fn query_single_semantics() {
    assert_eq!(Query::new(vec![Value::int(7)]).single(Value::Null).unwrap(), Value::int(7));
    assert_eq!(Query::new(vec![]).single(Value::int(-1)).unwrap(), Value::int(-1));
    assert_eq!(
        Query::new(vec![Value::int(1), Value::int(2)]).single(Value::Null),
        Err(SINGLE_MANY_ERROR.to_string())
    );
}

#[test]
fn query_clone_shares_chain() {
    let q = Query::new(people()).filter(|v| v.get_property("dept") == Value::string("eng"));
    assert_eq!(q.clone_query().to_array().len(), 2);
}

// ---------- data ----------

#[test]
fn binding_model_navigation_and_insert() {
    let mut model = BindingModel::new();
    model.set_source(SimpleList::from_values(vec![Value::int(1), Value::int(2)]));
    assert_eq!(model.current_item(), Some(Value::int(1)));
    model.move_next();
    assert_eq!(model.current_item(), Some(Value::int(2)));
    model.move_next(); // 末尾不越界
    assert_eq!(model.current_item(), Some(Value::int(2)));
    model.move_first();
    model.insert(Value::int(0), true);
    assert_eq!(model.current_item(), Some(Value::int(0)));
    assert!(model.current_is_inserted());
    model.remove();
    assert_eq!(model.current_item(), Some(Value::int(1)));
}

#[test]
fn binding_model_insert_new_uses_factory() {
    let mut model = BindingModel::new();
    model.set_source(SimpleList::new());
    let made = model.insert_new_at_first(|| Some(Value::string("new")));
    assert_eq!(made, Some(Value::string("new")));
    assert_eq!(model.insert_new_at_last(|| None), None);
}

#[test]
fn collection_observer_tracks_add_update_remove() {
    let mut list = SimpleList::from_values(vec![person("amy", 30, "eng")]);
    let mut observer = CollectionObserver::new();
    observer.reset(&mut list);

    let change = list.add_item(person("bob", 25, "ops"));
    observer.on_collection_change(&change);
    assert_eq!(observer.changed_count(), 1);
    assert_eq!(observer.traces()[0].kind, ObjectTrace::INSERT);

    // 代理项字段写产生 UPDATE（旧值快照保留）
    let change = list
        .set_property(0, "age", Value::int(31))
        .expect("proxied item should emit update");
    observer.on_collection_change(&change);
    assert_eq!(observer.changed_count(), 2);
    assert_eq!(observer.traces()[1].kind, ObjectTrace::UPDATE);
    assert_eq!(
        observer.traces()[1].old.as_ref().unwrap().get_property("age"),
        Value::int(30)
    );

    // 插入后立即删除：跟踪记录被撤销
    let change = list.remove_item_at(1).unwrap();
    observer.on_collection_change(&change);
    assert_eq!(observer.changed_count(), 1);

    observer.apply_changes();
    assert!(observer.traces().is_empty());
}

// ---------- controls ----------

#[test]
fn watermark_text_input_focus_cycle() {
    let mut input = WatermarkTextInput::new();
    input.set_watermark_text("搜索...");
    assert_eq!(input.displayed_text(), "搜索...");
    assert_eq!(input.text(), ""); // getter 隐藏水印
    assert_eq!(input.color(), 0x808080);

    input.focus_in();
    assert_eq!(input.displayed_text(), "");
    input.set_text("rust");
    assert_eq!(input.text(), "rust");
    input.focus_out();
    assert_eq!(input.text(), "rust");

    input.set_text("");
    assert_eq!(input.displayed_text(), "搜索...");
    assert!(input.is_showing_watermark());
}

#[test]
fn data_grid_extender_enter_navigation() {
    let mut extender = DataGridExtender::new(3, 2);
    assert!(!extender.handle_enter_key()); // useEnterKey 未开
    extender.set_use_enter_key(true);
    assert!(extender.handle_enter_key());
    assert_eq!(extender.edited_position(), Some(GridPosition { column_index: 0, row_index: 0 }));
    extender.handle_enter_key();
    assert_eq!(extender.edited_position(), Some(GridPosition { column_index: 1, row_index: 0 }));
    extender.handle_enter_key();
    extender.handle_enter_key(); // (3,0) 换行 -> (0,1)
    assert_eq!(extender.edited_position(), Some(GridPosition { column_index: 0, row_index: 1 }));
    extender.handle_enter_key();
    extender.handle_enter_key();
    extender.handle_enter_key(); // 越过最后一行，无新项回调 -> 回到第 0 行
    assert_eq!(extender.edited_position(), Some(GridPosition { column_index: 0, row_index: 0 }));
}

#[test]
fn data_grid_extender_new_item_callback_keeps_row() {
    let mut extender = DataGridExtender::new(1, 1);
    extender.set_use_enter_key(true);
    extender.set_edited_position(Some(GridPosition { column_index: 0, row_index: 0 }));
    extender.set_new_item_func(|| true);
    assert!(extender.handle_enter_key());
    assert_eq!(extender.edited_position(), Some(GridPosition { column_index: 0, row_index: 1 }));
}

#[test]
fn tree_check_box_renderer_round_trip() {
    let mut renderer = TreeCheckBoxRenderer::new();
    let mut data = Value::record([("selected", Value::boolean(false))]);
    assert!(!renderer.commit_properties(Some(&data)));
    let event = renderer.change_handler(&mut data, true);
    assert_eq!(event.event_type(), TreeCheckBoxChangeEvent::TREE_CHECKBOX_CHANGE);
    assert!(event.bubbles);
    assert_eq!(data.get_property("selected"), Value::boolean(true));
    assert!(renderer.commit_properties(Some(&data)));

    // 字段未定义时不写回
    let mut plain = Value::record([("name", Value::string("x"))]);
    renderer.change_handler(&mut plain, true);
    assert_eq!(plain.get_property("selected"), Value::Null);
}

#[test]
fn icon_button_icon_syncs_on_part_added() {
    let mut button = IconButton::new();
    button.set_icon(Some("icons/check.png".into()));
    assert_eq!(button.icon_element_source(), None); // 部件未创建
    button.part_added("iconElement");
    assert_eq!(button.icon_element_source(), Some("icons/check.png"));
    button.set_icon(Some("icons/x.png".into()));
    assert_eq!(button.icon_element_source(), Some("icons/x.png"));
    assert_eq!(IconButtonSkin::default().states, vec!["up", "over", "down", "disabled"]);
}

#[test]
fn rpc_progress_pending_counter() {
    let mut progress = RpcProgress::new();
    progress.show();
    progress.show();
    assert!(!progress.show_later() || progress.is_showing());
    progress.hide();
    assert_eq!(progress.pending_calls(), 1);
    assert!(progress.is_showing());
    progress.hide();
    assert_eq!(progress.pending_calls(), 0);
    assert!(!progress.is_showing());
    progress.set_delay(-1);
    assert_eq!(progress.delay_ms(), 200);
}

// ---------- rpc ----------

struct FakeOperation {
    name: &'static str,
    service: &'static str,
    last_args: Rc<RefCell<Vec<Value>>>,
}

impl AbstractOperation for FakeOperation {
    fn name(&self) -> &str {
        self.name
    }
    fn service_name(&self) -> &str {
        self.service
    }
    fn send(&self, args: Vec<Value>) -> AsyncToken {
        *self.last_args.borrow_mut() = args;
        AsyncToken::new()
    }
}

#[test]
fn ez_remote_object_call_returns_method_context() {
    let last_args = Rc::new(RefCell::new(Vec::new()));
    let mut remote = EZRemoteObject::new(Some("userService".into()));
    remote.register_operation(FakeOperation {
        name: "getUser",
        service: "userService",
        last_args: Rc::clone(&last_args),
    });
    assert!(remote.call_property("missing", vec![]).is_none());

    let seen: Rc<RefCell<Vec<(Value, Option<Value>)>>> = Rc::new(RefCell::new(Vec::new()));
    let seen2 = Rc::clone(&seen);
    let target = dyn_object(vec![("user", Value::Null)]);
    remote
        .call_property("getUser", vec![Value::int(42)])
        .unwrap()
        .marker(Value::string("req-1"))
        .set_result(Rc::clone(&target), "user")
        .result(move |result, marker| {
            seen2.borrow_mut().push((result, marker));
        })
        .complete(Value::string("amy"));
    assert_eq!(*last_args.borrow(), vec![Value::int(42)]);
    assert_eq!(
        seen.borrow().as_slice(),
        [(Value::string("amy"), Some(Value::string("req-1")))]
    );
    assert_eq!(target.borrow().get("user"), Some(&Value::string("amy")));
}

#[test]
fn method_context_fault_dispatches_with_marker() {
    let seen: Rc<RefCell<Option<(Value, Option<Value>)>>> = Rc::new(RefCell::new(None));
    let seen2 = Rc::clone(&seen);
    MethodContext::new("op".into(), "svc".into(), AsyncToken::new())
        .marker(Value::int(9))
        .fault(move |fault, marker| {
            *seen2.borrow_mut() = Some((fault, marker));
        })
        .fail(Value::string("boom"));
    assert_eq!(
        *seen.borrow(),
        Some((Value::string("boom"), Some(Value::int(9))))
    );
}

// ---------- utils ----------

#[test]
fn int_range_set_integration() {
    let mut set = IntRangeSet::new("1-3, 7").unwrap();
    set.add_value(4);
    assert_eq!(set.to_string(), "1-4,7");
    set.sub_range(IntRange::new(2, 3));
    assert_eq!(set.to_string(), "1,4,7");
}