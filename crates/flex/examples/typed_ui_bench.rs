//! Micro-benchmark comparing three typed_ui update strategies for a large
//! static keyed tree (default 3000 rows, one dynamic row).
//!
//! Run with:
//! `cargo run -q --release -p rustflash-flex --example typed_ui_bench -- [rows]`
//!
//! 1. `direct_diff`: re-run `view()` and reconcile the declaration tree.
//! 2. `reactive`: `Program::bind` selector polling in reactive mode.
//! 3. `widgets`: generated-style no-diff `set_after_update` hook using
//!    `set_text_if_changed` on a retained NodeId handle.

use rustflash_flex::typed_ui::*;
use std::time::Instant;

#[derive(Default)]
struct State {
    count: usize,
}

enum Msg {
    Inc,
}

fn update(state: &mut State, message: Msg) {
    match message {
        Msg::Inc => state.count += 1,
    }
}

fn make_view(
    keys: Vec<&'static str>,
    labels: Vec<&'static str>,
) -> impl Fn(&State) -> Element<Msg> + 'static {
    move |state: &State| {
        let mut items = Vec::with_capacity(keys.len());
        for i in 0..keys.len() {
            if i == 0 {
                items.push(text(format!("count={}", state.count)).key(keys[i]));
            } else {
                items.push(text(labels[i]).key(keys[i]));
            }
        }
        column(items).background(rgb(255, 255, 255))
    }
}

fn measure(program: &mut Program<State, Msg>, iters: usize) -> f64 {
    for _ in 0..3 {
        program.send(Msg::Inc);
        let _ = program.take_repaint_region();
    }
    let start = Instant::now();
    for _ in 0..iters {
        program.send(Msg::Inc);
        let _ = program.take_repaint_region();
    }
    start.elapsed().as_secs_f64() * 1000.0 / iters as f64
}

fn main() {
    let rows: usize = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(3000);
    let keys: Vec<&'static str> = (0..rows)
        .map(|i| Box::leak(format!("row{i}").into_boxed_str()) as &'static str)
        .collect();
    let labels: Vec<&'static str> = (0..rows)
        .map(|i| Box::leak(format!("Label {i}").into_boxed_str()) as &'static str)
        .collect();
    let iters = 50;

    // 1. Full view() + declaration reconciliation.
    let mut direct = Program::new_sized(
        800.0,
        600.0,
        State::default(),
        update,
        make_view(keys.clone(), labels.clone()),
    );
    let direct_ms = measure(&mut direct, iters);

    // 2. Reactive selector polling (hand-written Program::bind path).
    let mut reactive = Program::new_sized(
        800.0,
        600.0,
        State::default(),
        update,
        make_view(keys.clone(), labels.clone()),
    );
    reactive.bind("row0", |state: &State| state.count, |root, id, value| {
        apply_text_property(root, id, &format!("count={}", value));
    });
    reactive.enable_reactive();
    let reactive_ms = measure(&mut reactive, iters);

    // 3. Generated no-diff Widgets handle + direct property update.
    let mut widgets = Program::new_sized(
        800.0,
        600.0,
        State::default(),
        update,
        make_view(keys, labels),
    );
    let row0 = widgets.node_by_key("row0").expect("row0 node");
    widgets.set_after_update(move |state, root, changed| {
        if set_text_if_changed(root, row0, &format!("count={}", state.count)) {
            changed.push(row0);
        }
    });
    let widgets_ms = measure(&mut widgets, iters);

    println!(
        "rows={rows} direct_diff={direct_ms:.4} ms/update reactive={reactive_ms:.4} ms/update widgets_no_diff={widgets_ms:.4} ms/update"
    );
}
