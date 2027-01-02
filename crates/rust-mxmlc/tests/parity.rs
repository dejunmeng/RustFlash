//! 双后端一致性测试：同一份 MXML 分别走
//! 1) `rustflash_flex::markup::load_mxml` 运行时解析；
//! 2) `rust-mxmlc` 生成的 typed_ui 源码（`support/generated_parity.rs`，已提交）。
//!
//! 断言：生成源码与当前生成器输出逐字一致（防止手改/漂移），并在渲染后比较
//! 节点属性（类名、位置、尺寸、文本）与逐像素 RGBA 结果。

mod generated_parity {
    include!("support/generated_parity.rs");
}

use rust_mxmlc::{generate_from_mxml, GenerateOptions, LayoutStrategy};
use rustflash_flex::core::NodeId;
use rustflash_flex::display::cpu::{paint_cpu_rgba, CpuTarget};
use rustflash_flex::markup::load_mxml;

const MXML: &str = include_str!("fixtures/parity.mxml");
const W: f32 = 320.0;
const H: f32 = 200.0;

#[derive(Clone, Debug, PartialEq)]
struct Snap {
    class_name: String,
    pos: (f32, f32),
    actual: (f32, f32),
    explicit: (f32, f32),
    percent: (f32, f32),
    visible: bool,
    selected: bool,
    text: String,
}

fn norm(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v }
}

fn snap_tree(tree: &rustflash_flex::core::Tree, root: NodeId) -> Vec<Snap> {
    let mut out = Vec::new();
    // 深度优先，忽略 key 差异（运行时 MXML 不设置 key，typed_ui 用 id 设置稳定 key）。
    // 跳过顶层 Application 包装节点的 explicit 差异（typed_ui Program 负责根尺寸），
    // 从它下面的 Canvas 画布开始比较。
    let mut stack: Vec<NodeId> = tree
        .node(root)
        .children
        .iter()
        .rev()
        .copied()
        .collect();
    while let Some(id) = stack.pop() {
        let n = tree.node(id);
        out.push(Snap {
            class_name: n.class_name.to_string(),
            pos: (norm(n.pos.0), norm(n.pos.1)),
            actual: (norm(n.actual.w), norm(n.actual.h)),
            explicit: (norm(n.explicit.w), norm(n.explicit.h)),
            percent: (norm(n.percent.w), norm(n.percent.h)),
            visible: n.visible,
            selected: n.selected,
            text: n.text.clone(),
        });
        for child in n.children.iter().rev() {
            stack.push(*child);
        }
    }
    out
}

fn render_runtime() -> (Vec<u8>, Vec<Snap>) {
    let mut app = load_mxml(MXML, W, H).expect("load_mxml");
    app.root.validate();
    let snaps = snap_tree(&app.root.tree, app.root_id);
    let target = CpuTarget::new(W as usize, H as usize);
    let rgba = paint_cpu_rgba(&app.root.tree, app.root_id, &target);
    (rgba, snaps)
}

fn render_generated() -> (Vec<u8>, Vec<Snap>) {
    let mut program = generated_parity::program();
    program.root_mut().validate();
    let snaps = snap_tree(&program.root().tree, program.root_id());
    let target = CpuTarget::new(W as usize, H as usize);
    let rgba = paint_cpu_rgba(&program.root().tree, program.root_id(), &target);
    (rgba, snaps)
}

#[test]
fn generated_file_is_up_to_date() {
    let options = GenerateOptions {
        layout: LayoutStrategy::Pixel,
        source_name: Some("parity.mxml".into()),
        include_warnings: true,
        ..Default::default()
    };
    let fresh = generate_from_mxml(MXML, &options).expect("generate");
    let committed = include_str!("support/generated_parity.rs");
    assert_eq!(
        fresh, committed,
        "support/generated_parity.rs is stale; regenerate with:\n  cargo run -p rust-mxmlc -- gen crates/rust-mxmlc/tests/fixtures/parity.mxml -o crates/rust-mxmlc/tests/support/generated_parity.rs"
    );
}

#[test]
fn runtime_and_generated_nodes_match() {
    let (_, runtime_snaps) = render_runtime();
    let (_, generated_snaps) = render_generated();
    assert_eq!(
        runtime_snaps.len(),
        generated_snaps.len(),
        "node count differs:\nruntime={:#?}\ngenerated={:#?}",
        runtime_snaps,
        generated_snaps
    );
    for (i, (r, g)) in runtime_snaps.iter().zip(generated_snaps.iter()).enumerate() {
        assert_eq!(r, g, "node {i} differs");
    }
}

#[test]
fn runtime_and_generated_pixels_match() {
    let (runtime, _) = render_runtime();
    let (generated, _) = render_generated();
    assert_eq!(runtime.len(), generated.len());
    if runtime != generated {
        let mut diffs = 0usize;
        let mut first = None;
        for (i, (a, b)) in runtime.chunks_exact(4).zip(generated.chunks_exact(4)).enumerate() {
            if a != b {
                diffs += 1;
                if first.is_none() {
                    let x = (i as u32) % W as u32;
                    let y = (i as u32) / W as u32;
                    first = Some((x, y, a.to_vec(), b.to_vec()));
                }
            }
        }
        panic!(
            "pixel mismatch: {diffs} pixels differ; first at {:?}",
            first
        );
    }
}

#[test]
fn flow_layout_generation_is_stable() {
    let options = GenerateOptions {
        layout: LayoutStrategy::Flow,
        source_name: Some("parity.mxml".into()),
        include_warnings: true,
        ..Default::default()
    };
    let code = generate_from_mxml(MXML, &options).expect("generate flow");
    // parity.mxml 是设计器画布文档：Canvas 仍是绝对定位容器，但策略标注为 flow。
    assert!(code.contains("Layout strategy: flow-layout"));
    assert!(code.contains("canvas(vec!["));
    assert!(code.contains(".position(16.0, 12.0)"));
}
