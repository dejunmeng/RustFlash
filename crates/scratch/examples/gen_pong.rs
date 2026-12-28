//! 生成内置示例 `web/samples/pong.sb2`（Pong）。
//!
//! 原下拉指向 `Legacy/Scratch/scratch-1.4.0.7.src/Projects/Games/4 Pong.sb`，
//! 但 `Legacy/` 被 gitignore、且 `tools/serve.mjs` 只服务 `web/`，新克隆下
//! 该路径恒 404/403。本示例用解释器自身的积木格式构造一个可玩的 Pong
//! （球 + 左右挡板），经 `ProjectIO::encode_project` 写成 `.sb2`，
//! 页面下拉改为指向 `samples/pong.sb2`，与仓库自包含。
//!
//! 运行：`cargo run -p rustflash-scratch --example gen_pong [输出路径]`
//! 默认输出：`<仓库根>/web/samples/pong.sb2`。

use rustflash_scratch::blocks::BlockIO;
use rustflash_scratch::flash::BitmapData;
use rustflash_scratch::interpreter::Interpreter;
use rustflash_scratch::json::Json;
use rustflash_scratch::project_io::ProjectIO;
use rustflash_scratch::scratch::{ScratchCostume, ScratchObj};
use std::path::PathBuf;

fn parse_stack(json: &str) -> rustflash_scratch::blocks::BlockRef {
    let j = Json::parse(json).expect("parse stack json");
    BlockIO::array_to_stack(j.as_array().expect("stack array"), false).expect("array_to_stack")
}

fn solid_bitmap(w: u32, h: u32, color: u32) -> BitmapData {
    let mut bmp = BitmapData::new(w, h);
    for p in &mut bmp.pixels {
        *p = color;
    }
    bmp
}

fn make_sprite(
    name: &str,
    w: u32,
    h: u32,
    color: u32,
    x: f64,
    y: f64,
    heading: f64,
    scripts: &[&str],
) -> rustflash_scratch::scratch::ObjRef {
    let sprite = ScratchObj::new_sprite(name);
    {
        let mut sp = sprite.borrow_mut();
        sp.costumes[0] = ScratchCostume::new_bitmap(
            name,
            solid_bitmap(w, h, color),
            w as f64 / 2.0,
            h as f64 / 2.0,
        );
        if let Some(sd) = sp.sprite.as_mut() {
            sd.scratch_x = x;
            sd.scratch_y = y;
            sd.set_direction(heading);
        }
        for s in scripts {
            sp.scripts.push(parse_stack(s));
        }
    }
    sprite
}

fn main() {
    let mut interp = Interpreter::new();

    let ball = make_sprite(
        "Ball",
        16,
        16,
        0xFFFF_0000,
        0.0,
        0.0,
        45.0,
        &[r#"[["whenGreenFlag"],["gotoX:y:",0,0],["heading:",45],["doForever",[["forward:",4],["bounceOffEdge"],["doIf",["touching:","PaddleLeft"],[["turnRight:",180],["changeXposBy:",10]]],["doIf",["touching:","PaddleRight"],[["turnRight:",180],["changeXposBy:",-10]]]]]]"#],
    );
    let left = make_sprite(
        "PaddleLeft",
        12,
        64,
        0xFF00_0000,
        -230.0,
        0.0,
        90.0,
        &[r#"[["whenGreenFlag"],["doForever",[["doIf",["keyPressed:","up arrow"],[["changeYposBy:",8]]],["doIf",["keyPressed:","down arrow"],[["changeYposBy:",-8]]]]]]"#],
    );
    let right = make_sprite(
        "PaddleRight",
        12,
        64,
        0xFF00_0000,
        230.0,
        0.0,
        90.0,
        &[r#"[["whenGreenFlag"],["doForever",[["doIf",["keyPressed:","w"],[["changeYposBy:",8]]],["doIf",["keyPressed:","s"],[["changeYposBy:",-8]]]]]]"#],
    );
    interp.obj_list.push(ball);
    interp.obj_list.push(left);
    interp.obj_list.push(right);

    // 自检：编码后解码回 Interpreter，绿旗跑几帧，球应离开原点。
    let zip = ProjectIO::new().encode_project(&mut interp);
    assert_eq!(&zip[0..2], b"PK", "encoded project must be a zip");
    let mut fresh = Interpreter::new();
    assert!(fresh.decode_project_from_zip(&zip), "decode generated pong");
    assert_eq!(fresh.obj_list.len(), 3, "Ball + two paddles");
    fresh.start_green_flags();
    for _ in 0..30 {
        fresh.step_runtime();
    }
    let ball_pos = {
        let sp = fresh
            .obj_list
            .iter()
            .find(|o| o.borrow().obj_name == "Ball")
            .expect("Ball sprite");
        let sp = sp.borrow();
        let sd = sp.sprite.as_ref().expect("Ball sprite display");
        (sd.scratch_x, sd.scratch_y)
    };
    println!("pong self-check: Ball after 30 steps at {ball_pos:?}");
    assert!(ball_pos != (0.0, 0.0), "ball should move after green flag");

    let out = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("../..");
        p.push("web/samples/pong.sb2");
        p
    });
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).expect("create samples dir");
    }
    std::fs::write(&out, &zip).expect("write pong.sb2");
    println!("wrote {} ({} bytes)", out.display(), zip.len());
}
