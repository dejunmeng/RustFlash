//! 编译检查：由 `fixtures/all_catalog.mxml` 生成的源码覆盖共享目录全部 51 个组件，
//! 必须与 `rustflash-flex` 的 typed_ui/custom 构造器保持可编译，并能创建 Program。

mod generated_all_catalog {
    include!("support/generated_all_catalog.rs");
}

#[test]
fn all_catalog_generated_program_builds() {
    let program = generated_all_catalog::program();
    assert!(program.root().tree.len() > 50);
}

mod generated_events {
    include!("support/generated_events.rs");
}

#[test]
fn bindings_and_events_generated_program_builds() {
    let program = generated_events::program();
    assert!(program.has_after_update(), "covered bindings use the no-diff widget path");
    assert!(program.root().tree.len() > 5);
    let mut state = generated_events::State::default();
    assert_eq!(state.count, 0.0);
    assert_eq!(state.name, "");
    assert!(!state.enabled);

    // <mx:Rust> handlers are included verbatim and wired into update().
    generated_events::update(&mut state, generated_events::Message::OnClick);
    assert_eq!(state.count, 1.0);
    generated_events::update(&mut state, generated_events::Message::OnClick);
    assert_eq!(state.count, 2.0);
    generated_events::update(
        &mut state,
        generated_events::Message::OnNameChanged("Ada".to_string()),
    );
    assert_eq!(state.name, "Ada");
    generated_events::update(&mut state, generated_events::Message::OnToggle);
    assert!(state.enabled);
    generated_events::update(&mut state, generated_events::Message::OnPick(2usize));
    assert_eq!(state.picked, 2.0);
    generated_events::update(&mut state, generated_events::Message::OnNumber(3.5));
    assert_eq!(state.amount, 3.5);
    generated_events::update(
        &mut state,
        generated_events::Message::OnColorPick(rustflash_flex::core::Color::default()),
    );
}

#[test]
fn generated_no_diff_widgets_update_only_changed_nodes() {
    let mut program = generated_events::program();
    let label_id = program.node_by_key("countLabel").expect("countLabel");
    let input_id = program.node_by_key("nameInput").expect("nameInput");
    assert_eq!(program.root().tree.node(label_id).text, "Count: 0");
    let _ = program.take_repaint_region();

    program.send(generated_events::Message::OnClick);
    assert_eq!(program.state().count, 1.0);
    assert_eq!(program.root().tree.node(label_id).text, "Count: 1");
    assert!(program.take_repaint_region().is_some(), "bound label repaints");

    program.send(generated_events::Message::OnNameChanged("Ada".to_string()));
    assert_eq!(program.state().name, "Ada");
    assert_eq!(program.root().tree.node(input_id).text, "Ada");
    assert!(program.take_repaint_region().is_some(), "bound input repaints");

    let _ = program.take_repaint_region();
    program.send(generated_events::Message::OnToggle);
    assert!(program.state().enabled);
    assert!(
        program.take_repaint_region().is_none(),
        "state fields without bindings do not dirty the tree"
    );

    // Keyed handles remain valid after a resize rebuild.
    program.resize(640.0, 420.0);
    program.send(generated_events::Message::OnClick);
    assert_eq!(program.root().tree.node(label_id).text, "Count: 2");
}

mod generated_script {
    include!("support/generated_script.rs");
}

#[test]
fn rust_script_handlers_and_helpers_run() {
    let program = generated_script::program();
    assert!(
        !program.has_after_update(),
        "unsupported dataProvider binding falls back to Program reconciliation"
    );
    assert!(program.root().tree.len() > 4);
    let mut state = generated_script::State::default();
    assert_eq!(state.label, "");
    assert_eq!(state.count, 0.0);
    assert!(state.items.is_empty());
    assert_eq!(generated_script::helper_add(1.0, 2.0), 3.0);

    state.label = "Hi".to_string();
    state.count = 2.0;
    state.items = vec!["A".to_string(), "B".to_string()];

    generated_script::update(&mut state, generated_script::Message::OnClick);
    assert_eq!(state.count, 4.0);
    assert_eq!(state.label, "HI");
    assert_eq!(state.items.len(), 3);
    assert_eq!(state.items[2], "C");

    generated_script::update(
        &mut state,
        generated_script::Message::OnInput("Z".to_string()),
    );
    assert_eq!(state.label, "HI:Z");

    generated_script::update(&mut state, generated_script::Message::OnDone);
}
