//! Rust Flexlib Hello World：放置 Label 与点击计数 Button。
//!
//! 运行：
//!   cargo run -p rustflash-flex --example hello_world
//!   cargo run -p rustflash-flex --example hello_world -- --clicks 5 --out target/hello_world.ppm
//!
//! 该示例直接使用 `rustflash-flex` 的 Rust 组件（不经过 AVM2/MXML）构建界面，
//! 通过 `UiRoot::pointer_up` 模拟点击并触发 Button 注册的 `increment` 动作。

use rustflash_flex::core::{Color, DirtyFlags, Size, StyleValue, UiRoot};
use rustflash_flex::display::cpu::{paint_cpu_rgba, CpuTarget};
use rustflash_flex::mx::{Application, Button, Label};
use std::io::Write;
use std::path::PathBuf;

const WIDTH: usize = 360;
const HEIGHT: usize = 220;

fn main() {
    let mut click_count = 3usize;
    let mut out_path = PathBuf::from("target/hello_world.ppm");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--clicks" => {
                if let Some(v) = args.next().and_then(|s| s.parse::<usize>().ok()) {
                    click_count = v;
                }
            }
            "--out" => {
                if let Some(v) = args.next() {
                    out_path = PathBuf::from(v);
                }
            }
            _ => {}
        }
    }

    let mut root = UiRoot::new(WIDTH as f32, HEIGHT as f32);
    let app = root.mount(Some(Box::new(Application::new(WIDTH as f32, HEIGHT as f32))), None);
    {
        let n = root.tree.node_mut(app);
        n.background_color = Some(Color::from_rgb(245, 247, 250));
        n.background_alpha = 1.0;
    }

    let title = root.mount(
        Some(Box::new(Label::new("Hello World").font_size(24.0))),
        Some(app),
    );
    {
        let n = root.tree.node_mut(title);
        n.explicit = Size::new(240.0, 36.0);
        n.style_overrides.insert("fontSize".into(), StyleValue::Number(24.0));
    }

    let button = root.mount(
        Some(Box::new(Button::new("点击计数: 0").click_action("increment"))),
        Some(app),
    );
    {
        let n = root.tree.node_mut(button);
        n.explicit = Size::new(180.0, 34.0);
        n.style_overrides
            .insert("fontSize".into(), StyleValue::Number(14.0));
    }

    let counter = root.mount(
        Some(Box::new(Label::new("点击次数: 0").font_size(13.0))),
        Some(app),
    );
    {
        let n = root.tree.node_mut(counter);
        n.explicit = Size::new(200.0, 24.0);
        n.style_overrides.insert("fontSize".into(), StyleValue::Number(13.0));
    }

    let mut count = 0usize;
    root.add_action("increment", move |root| {
        count += 1;
        if let Some(btn) = root
            .component_mut(button)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<Button>())
        {
            btn.label = format!("点击计数: {count}");
        }
        if let Some(lbl) = root
            .component_mut(counter)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<Label>())
        {
            lbl.text = format!("点击次数: {count}");
        }
        root.tree.node_mut(button).dirty.insert(DirtyFlags::ALL);
        root.tree.node_mut(counter).dirty.insert(DirtyFlags::ALL);
    });

    root.validate();

    for i in 1..=click_count {
        let n = root.tree.node(button);
        let cx = n.pos.0 + n.actual.w * 0.5;
        let cy = n.pos.1 + n.actual.h * 0.5;
        let hit = root.pointer_up(cx, cy);
        assert_eq!(hit, Some(button), "点击应命中计数 Button");
        root.validate();
        let clicks = root
            .component(button)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Button>())
            .map(|b| b.clicks())
            .unwrap_or(0);
        println!("第 {i} 次点击 -> Button 文案已更新，累计点击 {clicks} 次");
    }

    // 渲染最终界面（CPU 光栅化），输出 PPM 便于直接查看 HelloWorld 画面。
    let target = CpuTarget::new(WIDTH, HEIGHT);
    let rgba = paint_cpu_rgba(&root.tree, app, &target);
    let mut ppm = Vec::with_capacity(WIDTH * HEIGHT * 3 + 32);
    ppm.extend_from_slice(format!("P6\n{WIDTH} {HEIGHT}\n255\n").as_bytes());
    for px in rgba.chunks_exact(4) {
        ppm.extend_from_slice(&px[0..3]);
    }
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::File::create(&out_path) {
        let _ = f.write_all(&ppm);
        println!("已渲染界面到 {}", out_path.display());
    }

    let final_clicks = root
        .component(button)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Button>())
        .map(|b| b.clicks())
        .unwrap_or(0);
    println!("Hello World! Button 累计点击次数：{final_clicks}");
}
