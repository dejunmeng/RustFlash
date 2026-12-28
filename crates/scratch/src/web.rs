//! wasm 导出：`web/scratch.html` 使用的 C-ABI（仅在 wasm32 编译）。
//!
//! 页面通过 `scratch.wasm` 实例化后调用 `rf_scratch_*` 函数，读取
//! `BitmapAsset` 当前状态/变换矩阵并绘制 canvas；同时读取 wasm 内存里的
//! 文本信息（NameUtil / ByteArrayAsset / FontAsset 演示）。

use crate::flash::{BitmapData, DisplayObjectSnapshot};
use crate::json::Json;
use crate::{BitmapAsset, ByteArrayAsset, FontAsset, NameUtil};
use std::cell::RefCell;

const BMP_W: u32 = 120;
const BMP_H: u32 = 60;

struct DemoState {
    asset: BitmapAsset,
    parent_rtl: bool,
    /// 0 = null, 1 = "ltr", 2 = "rtl"
    own_dir: u8,
    info_extra: String,
}

thread_local! {
    static STATE: RefCell<Option<DemoState>> = const { RefCell::new(None) };
    static INFO: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn with_state<R>(f: impl FnOnce(&mut DemoState) -> R) -> R {
    STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none() {
            *guard = Some(new_state());
        }
        f(guard.as_mut().unwrap())
    })
}

fn pane_ancestors(parent_rtl: bool) -> Vec<DisplayObjectSnapshot> {
    vec![
        DisplayObjectSnapshot {
            class_name: "mx.core::UIComponent".to_string(),
            name: Some("panel".to_string()),
            implements_layout_direction: true,
            layout_direction: Some(if parent_rtl { "rtl" } else { "ltr" }.to_string()),
            ..DisplayObjectSnapshot::default()
        },
        DisplayObjectSnapshot {
            class_name: "flash.display::Stage".to_string(),
            is_stage: true,
            ..DisplayObjectSnapshot::default()
        },
    ]
}

fn new_state() -> DemoState {
    NameUtil::reset_counter();
    let mut asset = BitmapAsset::new(
        Some(BitmapData::from_pixels(
            BMP_W,
            BMP_H,
            vec![0xFF00_0000 | 0x4F9BFF; (BMP_W * BMP_H) as usize],
        )),
        "auto",
        false,
    );
    asset.set_name(Some("scratchBitmap".to_string()));
    asset.set_ancestors(pane_ancestors(false));
    asset.set_x(110.0);
    asset.set_y(60.0);
    DemoState {
        asset,
        parent_rtl: false,
        own_dir: 1,
        info_extra: String::new(),
    }
}

fn dir_to_opt(dir: u8) -> Option<String> {
    match dir {
        1 => Some("ltr".to_string()),
        2 => Some("rtl".to_string()),
        _ => None,
    }
}

fn opt_to_dir(dir: Option<&str>) -> u8 {
    match dir {
        Some("ltr") => 1,
        Some("rtl") => 2,
        _ => 0,
    }
}

fn rebuild_info(state: &DemoState) {
    let a = &state.asset;
    let m = a.flex_bitmap().transform().matrix;
    let mut out = String::new();
    out.push_str(&format!(
        "name = {:?}\nclass = {}\nlayoutDirection = {:?}\nparent.layoutDirection = {}\nhasLayoutFeatures = {}\nmirror = {}\n",
        a.name(),
        a.class_name(),
        a.layout_direction(),
        if state.parent_rtl { "rtl" } else { "ltr" },
        a.has_layout_features(),
        a.layout_features().map(|lf| lf.mirror()).unwrap_or(false),
    ));
    if let Some(lf) = a.layout_features() {
        out.push_str(&format!(
            "layoutX = {:.1}, layoutY = {:.1}\nlayoutWidth = {:.1}\nlayoutScaleX = {:.3}, layoutScaleY = {:.3}\nlayoutRotationZ = {:.1}\n",
            lf.layout_x(),
            lf.layout_y(),
            lf.layout_width(),
            lf.layout_scale_x(),
            lf.layout_scale_y(),
            lf.layout_rotation_z(),
        ));
    }
    out.push_str(&format!(
        "x = {:.1}, y = {:.1}\nwidth() = {:.1}, height() = {:.1}\nmeasuredWidth = {:.1}, measuredHeight = {:.1}\n",
        a.x(),
        a.y(),
        a.width(),
        a.height(),
        a.measured_width(),
        a.measured_height(),
    ));
    out.push_str(&format!(
        "transform.matrix = (a={:.3}, b={:.3}, c={:.3}, d={:.3}, tx={:.1}, ty={:.1})\n",
        m.a, m.b, m.c, m.d, m.tx, m.ty
    ));
    out.push_str(&format!("displayObjectToString = {:?}\n", a.display_string()));
    let unique = NameUtil::create_unique_name(Some("mx.core::BitmapAsset"));
    out.push_str(&format!("NameUtil.createUniqueName = {:?}\n", unique));
    out.push_str(&format!(
        "NameUtil.getUnqualifiedClassName = {}\n",
        NameUtil::get_unqualified_class_name("mx.core::BitmapAsset")
    ));
    let mut bytes = ByteArrayAsset::from_slice(b"Scratch2");
    let len = bytes.length();
    bytes.set_position(len);
    bytes.write_byte(b'!');
    out.push_str(&format!(
        "ByteArrayAsset = {:?} (len {}, {})\n",
        bytes.to_utf8_string(),
        bytes.length(),
        ByteArrayAsset::VERSION
    ));
    let mut font = FontAsset::with_name("SimSun");
    font.set_registered(true);
    out.push_str(&format!(
        "FontAsset = {} (registered {}, {})\n",
        font.font_name(),
        font.registered(),
        FontAsset::VERSION
    ));
    if !state.info_extra.is_empty() {
        out.push_str(&state.info_extra);
    }
    INFO.with(|cell| {
        *cell.borrow_mut() = out.into_bytes();
    });
}

// ---------------- 状态操作 ----------------

#[no_mangle]
pub extern "C" fn rf_scratch_reset() {
    STATE.with(|cell| {
        *cell.borrow_mut() = Some(new_state());
    });
    with_state(|s| rebuild_info(s));
}

#[no_mangle]
pub extern "C" fn rf_scratch_toggle_parent() {
    with_state(|s| {
        s.parent_rtl = !s.parent_rtl;
        s.asset.set_ancestors(pane_ancestors(s.parent_rtl));
        // 显示树重新挂载 -> ADDED 事件（是否处理取决于 FlexVersion 监听注册）。
        s.asset.dispatch_added();
        rebuild_info(s);
    });
}

#[no_mangle]
pub extern "C" fn rf_scratch_cycle_own_direction() {
    with_state(|s| {
        s.own_dir = match s.own_dir {
            1 => 2,
            2 => 0,
            _ => 1,
        };
        s.asset
            .set_layout_direction(dir_to_opt(s.own_dir));
        rebuild_info(s);
    });
}

#[no_mangle]
pub extern "C" fn rf_scratch_dispatch_added() {
    with_state(|s| {
        s.asset.dispatch_added();
        rebuild_info(s);
    });
}

/// 设 `setActualSize(width, height)`（按位图原始尺寸的比例由页面传入目标像素）。
#[no_mangle]
pub extern "C" fn rf_scratch_set_actual_size(width: f64, height: f64) {
    with_state(|s| {
        s.asset.set_actual_size(width, height);
        rebuild_info(s);
    });
}

#[no_mangle]
pub extern "C" fn rf_scratch_set_scale(scale: f64) {
    with_state(|s| {
        let w = s.asset.measured_width() * scale;
        let h = s.asset.measured_height() * scale;
        s.asset.set_actual_size(w, h);
        rebuild_info(s);
    });
}

#[no_mangle]
pub extern "C" fn rf_scratch_rotate(deg: f64) {
    with_state(|s| {
        s.asset.set_rotation(deg);
        rebuild_info(s);
    });
}

// ---------------- 查询 ----------------

#[no_mangle]
pub extern "C" fn rf_scratch_has_features() -> i32 {
    with_state(|s| s.asset.has_layout_features() as i32)
}

#[no_mangle]
pub extern "C" fn rf_scratch_mirror() -> i32 {
    with_state(|s| {
        s.asset
            .layout_features()
            .map(|lf| lf.mirror() as i32)
            .unwrap_or(0)
    })
}

#[no_mangle]
pub extern "C" fn rf_scratch_parent_rtl() -> i32 {
    with_state(|s| s.parent_rtl as i32)
}

#[no_mangle]
pub extern "C" fn rf_scratch_own_dir() -> i32 {
    with_state(|s| s.own_dir as i32)
}

#[no_mangle]
pub extern "C" fn rf_scratch_actual_dir() -> i32 {
    with_state(|s| opt_to_dir(s.asset.layout_direction()) as i32)
}

/// 0=a, 1=b, 2=c, 3=d, 4=tx, 5=ty
#[no_mangle]
pub extern "C" fn rf_scratch_matrix(index: i32) -> f64 {
    with_state(|s| {
        let m = s.asset.flex_bitmap().transform().matrix;
        match index {
            0 => m.a,
            1 => m.b,
            2 => m.c,
            3 => m.d,
            4 => m.tx,
            5 => m.ty,
            _ => 0.0,
        }
    })
}

#[no_mangle]
pub extern "C" fn rf_scratch_width() -> f64 {
    with_state(|s| s.asset.width())
}

#[no_mangle]
pub extern "C" fn rf_scratch_height() -> f64 {
    with_state(|s| s.asset.height())
}

#[no_mangle]
pub extern "C" fn rf_scratch_bmp_width() -> f64 {
    BMP_W as f64
}

#[no_mangle]
pub extern "C" fn rf_scratch_bmp_height() -> f64 {
    BMP_H as f64
}

#[no_mangle]
pub extern "C" fn rf_scratch_set_x(x: f64) {
    with_state(|s| {
        s.asset.set_x(x);
        rebuild_info(s);
    });
}

#[no_mangle]
pub extern "C" fn rf_scratch_set_y(y: f64) {
    with_state(|s| {
        s.asset.set_y(y);
        rebuild_info(s);
    });
}

/// 重新生成信息文本并返回缓冲区指针。
#[no_mangle]
pub extern "C" fn rf_scratch_info_build() -> *const u8 {
    with_state(|s| rebuild_info(s));
    INFO.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_scratch_info_len() -> usize {
    INFO.with(|cell| cell.borrow().len())
}

// ============================================================================
// Scratch 2.0 应用（ScratchApp）WASM 导出：供 web/scratch.html 在浏览器中
// 加载 .sb/.sb2、点击绿旗/停止、键盘鼠标交互并显示软件光栅化的舞台画面。
// ============================================================================

use crate::app::ScratchApp;
use crate::editor::{EditorState, EDITOR_H, EDITOR_W};
use crate::render;
use crate::scratch::obj::STAGE_H as APP_STAGE_H;
use crate::scratch::obj::STAGE_W as APP_STAGE_W;

struct AppState {
    app: ScratchApp,
    /// 最新一帧 480×360 RGBA 字节。
    frame: Vec<u8>,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
    static APP_PROJECT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static APP_INFO: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static APP_EXPORT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static EDITOR: RefCell<Option<EditorState>> = const { RefCell::new(None) };
    static APP_EDITOR_FRAME: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static APP_EDITOR_STATUS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// 正在拖拽的滑杆 watcher 索引。
    static APP_WATCHER_DRAG: RefCell<Option<usize>> = const { RefCell::new(None) };
    /// 供浏览器音频层轮询的 `SoundEvent` JSON。
    static APP_AUDIO_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn clear_watcher_drag() {
    APP_WATCHER_DRAG.with(|c| *c.borrow_mut() = None);
}

fn clear_audio_events(st: &mut AppState) {
    st.app.interp.sound_events.clear();
}

/// 若脚本编辑器已初始化，在项目新建/加载后同步其视图与调色板。
fn sync_editor_if_present(app: &mut ScratchApp) {
    EDITOR.with(|cell| {
        if let Some(ed) = cell.borrow_mut().as_mut() {
            ed.sync_project(app);
        }
    });
}

fn render_app_frame(state: &mut AppState) {
    let bmp = render::render_stage_bitmap(&state.app.interp);
    let n = (bmp.width * bmp.height) as usize;
    let bytes = n * 4;
    if state.frame.len() != bytes {
        state.frame.resize(bytes, 0);
    }
    // 复用帧缓冲，避免每帧重新分配并 push 691KB。
    for (dst, &p) in state.frame.chunks_exact_mut(4).zip(bmp.pixels.iter().take(n)) {
        let a = ((p >> 24) & 0xFF) as u8;
        dst[0] = ((p >> 16) & 0xFF) as u8;
        dst[1] = ((p >> 8) & 0xFF) as u8;
        dst[2] = (p & 0xFF) as u8;
        // 舞台位图为不透明底（无 alpha 的像素按不透明显示）。
        dst[3] = if a == 0 { 255 } else { a };
    }
}

fn ensure_app_state() {
    APP.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none() {
            let mut app = ScratchApp::with_stage_size(APP_STAGE_W as i32, APP_STAGE_H as i32);
            app.embed_mode = false;
            app.player_only_mode = false;
            app.fix_layout();
            let mut st = AppState {
                app,
                frame: Vec::new(),
            };
            render_app_frame(&mut st);
            *guard = Some(st);
        }
    });
}

fn with_app_state<R>(f: impl FnOnce(&mut AppState) -> R) -> R {
    ensure_app_state();
    APP.with(|cell| {
        let mut guard = cell.borrow_mut();
        f(guard.as_mut().unwrap())
    })
}

fn build_app_info(app: &ScratchApp) -> String {
    let mut out = String::new();
    out.push_str("Scratch 2.0 Runtime (Rust / WASM)\n");
    out.push_str(&format!("version = {}\n", app.version_string));
    out.push_str(&format!("projectName = {:?}\n", app.project_name()));
    out.push_str(&format!("editMode = {}\n", app.edit_mode));
    out.push_str(&format!("turboMode = {}\n", app.interp.turbo_mode));
    out.push_str(&format!("threadCount = {}\n", app.interp.thread_count()));
    out.push_str(&format!("clones = {}\n", app.interp.clone_count));
    out.push_str(&format!("watchers = {}\n", app.interp.watchers.len()));
    let sprites = app.interp.sprites();
    out.push_str(&format!("sprites = {}\n", sprites.len()));
    let mut all = sprites;
    all.push(app.stage_pane.clone());
    for obj in all {
        let ob = obj.borrow();
        let kind = if ob.is_stage { "Stage" } else if ob.is_clone { "Clone" } else { "Sprite" };
        let costume = ob
            .current_costume()
            .map(|c| format!("{} ({}×{})", c.costume_name, c.width(), c.height()))
            .unwrap_or_else(|| "(none)".to_string());
        let base = format!(
            "[{}] name = {:?} visible = {} costume = {} scripts = {} sounds = {}",
            kind,
            ob.obj_name,
            ob.visible,
            costume,
            ob.scripts.len(),
            ob.sounds.len()
        );
        out.push_str(&base);
        if let Some(sp) = ob.sprite.as_ref() {
            out.push_str(&format!(
                "\n    scratchX = {:.1}, scratchY = {:.1}, direction = {:.1}, scale = {:.2}, rotationStyle = {}, draggable = {}",
                sp.scratch_x,
                sp.scratch_y,
                sp.direction,
                sp.scale_x,
                sp.rotation_style,
                sp.is_draggable
            ));
        }
        if ob.is_stage {
            if let Some(st) = ob.stage.as_ref() {
                out.push_str(&format!(
                    "\n    tempo = {:.1} bpm, penActivity = {}",
                    st.tempo_bpm, st.pen_activity
                ));
            }
        }
        out.push('\n');
    }
    if let Some(err) = app.stage_part.project_title.contents().strip_prefix("ERROR:") {
        out.push_str(&format!("projectTitleError = {}\n", err));
    }
    out
}

/// 重置为空白舞台（对应 `ScratchApp::install_empty_project`）。
#[no_mangle]
pub extern "C" fn rf_app_new() -> i32 {
    with_app_state(|st| {
        st.app.install_empty_project();
        clear_watcher_drag();
        clear_audio_events(st);
        st.app.fix_layout();
        sync_editor_if_present(&mut st.app);
        render_app_frame(st);
        0
    })
}

/// 新建默认项目（舞台 + `Sprite1`）。
#[no_mangle]
pub extern "C" fn rf_app_new_project() -> i32 {
    with_app_state(|st| {
        st.app.install_new_project();
        clear_watcher_drag();
        clear_audio_events(st);
        st.app.set_project_name("Untitled".to_string());
        st.app.fix_layout();
        sync_editor_if_present(&mut st.app);
        render_app_frame(st);
        0
    })
}

/// 为准备写入项目文件分配 wasm 内存，返回可写指针。
#[no_mangle]
pub extern "C" fn rf_app_prepare_buffer(len: usize) -> *mut u8 {
    let mut buf = vec![0u8; len];
    let ptr = buf.as_mut_ptr();
    APP_PROJECT_BUF.with(|cell| {
        *cell.borrow_mut() = buf;
    });
    ptr
}

/// 从 `rf_app_prepare_buffer` 填充的缓冲区加载 `.sb` / `.sb2` 项目。
#[no_mangle]
pub extern "C" fn rf_app_load_project_buffer(len: usize) -> i32 {
    let data = APP_PROJECT_BUF.with(|cell| {
        let buf = cell.borrow();
        if len == 0 || len > buf.len() {
            return Vec::new();
        }
        buf[..len].to_vec()
    });
    if data.is_empty() {
        return 0;
    }
    with_app_state(|st| {
        st.app.stop_all();
        clear_watcher_drag();
        clear_audio_events(st);
        let ok = st.app.install_project_from_data(&data);
        if ok {
            st.app.fix_layout();
        }
        sync_editor_if_present(&mut st.app);
        render_app_frame(st);
        if ok { 1 } else { 0 }
    })
}

/// 直接按 wasm 内存指针加载项目字节（等价于 JS 抄入临时缓冲区）。
#[no_mangle]
pub extern "C" fn rf_app_load_project(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() || len == 0 {
        return 0;
    }
    let data = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
    with_app_state(|st| {
        st.app.stop_all();
        clear_watcher_drag();
        clear_audio_events(st);
        let ok = st.app.install_project_from_data(&data);
        if ok {
            st.app.fix_layout();
        }
        sync_editor_if_present(&mut st.app);
        render_app_frame(st);
        if ok { 1 } else { 0 }
    })
}

/// 点击绿旗：停止全部线程并启动所有 `whenGreenFlag` 脚本。
#[no_mangle]
pub extern "C" fn rf_app_green_flag() {
    with_app_state(|st| {
        st.app.stage_part.hide_play_button();
        clear_watcher_drag();
        clear_audio_events(st);
        st.app.start_green_flags();
        st.app.stage_part.thread_started();
        render_app_frame(st);
    });
}

/// 点击停止按钮：停止全部线程并删除克隆。
#[no_mangle]
pub extern "C" fn rf_app_stop_all() {
    with_app_state(|st| {
        st.app.stop_all();
        clear_watcher_drag();
        clear_audio_events(st);
        st.app.stage_part.thread_count = 0;
        st.app.stage_part.run_button.turn_off();
        st.app.stage_part.stop_button.turn_on();
        render_app_frame(st);
    });
}

/// 推进一帧（毫秒）：执行运行时步进并更新软件渲染画面。
#[no_mangle]
pub extern "C" fn rf_app_step(delta_ms: f64) {
    with_app_state(|st| {
        st.app.step(delta_ms);
        render_app_frame(st);
    });
}

/// 仅重绘当前舞台画面。
#[no_mangle]
pub extern "C" fn rf_app_render() {
    with_app_state(|st| render_app_frame(st));
}

#[no_mangle]
pub extern "C" fn rf_app_frame_ptr() -> *const u8 {
    with_app_state(|st| st.frame.as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_app_frame_len() -> usize {
    with_app_state(|st| st.frame.len())
}

#[no_mangle]
pub extern "C" fn rf_app_stage_width() -> i32 {
    APP_STAGE_W as i32
}

#[no_mangle]
pub extern "C" fn rf_app_stage_height() -> i32 {
    APP_STAGE_H as i32
}

#[no_mangle]
pub extern "C" fn rf_app_thread_count() -> i32 {
    with_app_state(|st| st.app.interp.thread_count() as i32)
}

#[no_mangle]
pub extern "C" fn rf_app_turbo() -> i32 {
    with_app_state(|st| st.app.interp.turbo_mode as i32)
}

#[no_mangle]
pub extern "C" fn rf_app_toggle_turbo() -> i32 {
    with_app_state(|st| {
        st.app.toggle_turbo_mode();
        st.app.interp.turbo_mode as i32
    })
}

#[no_mangle]
pub extern "C" fn rf_app_key_down(char_code: i32, key_code: i32) {
    with_app_state(|st| {
        st.app.key_down(char_code, key_code);
        st.app.stage_part.thread_count = st.app.interp.thread_count();
    });
}

#[no_mangle]
pub extern "C" fn rf_app_key_up(char_code: i32, key_code: i32) {
    with_app_state(|st| {
        st.app.key_up(char_code, key_code);
    });
}

#[no_mangle]
pub extern "C" fn rf_app_mouse_move(stage_x: f64, stage_y: f64) {
    with_app_state(|st| {
        st.app.set_stage_mouse_position(stage_x, stage_y);
        let drag = APP_WATCHER_DRAG.with(|c| *c.borrow());
        if let Some(idx) = drag {
            st.app.interp.watcher_drag_move(idx, stage_x);
            render_app_frame(st);
        }
    });
}

/// 舞台坐标鼠标按下：优先命中 Watcher（滑杆），否则触发顶层可见精灵的
/// `whenClicked` 并更新鼠标状态。返回 1 表示命中精灵（JS 侧可步进线程）。
#[no_mangle]
pub extern "C" fn rf_app_mouse_down(stage_x: f64, stage_y: f64) -> i32 {
    with_app_state(|st| {
        st.app.set_stage_mouse_position(stage_x, stage_y);
        // 原版 Watcher 在舞台覆盖层上，优先于精灵接收鼠标事件。
        if let Some(idx) = st.app.interp.watcher_hit_test(stage_x, stage_y) {
            st.app.interp.mouse_down = false;
            if st.app.interp.watcher_drag_begin(idx, stage_y) {
                APP_WATCHER_DRAG.with(|c| *c.borrow_mut() = Some(idx));
            }
            render_app_frame(st);
            return 0;
        }
        st.app.interp.mouse_down = true;
        let hit = st
            .app
            .interp
            .obj_list
            .iter()
            .rev()
            .find(|o| {
                let ob = o.borrow();
                ob.visible && render::sprite_pixel_at(&ob, stage_x, stage_y).is_some()
            })
            .cloned();
        if let Some(h) = hit {
            st.app.interp.start_clicked_hats(&h);
            1
        } else {
            0
        }
    })
}

fn app_mouse_up_impl(st: &mut AppState, stage_x: f64, stage_y: f64) {
    st.app.set_stage_mouse_position(stage_x, stage_y);
    let drag = APP_WATCHER_DRAG.with(|c| c.borrow_mut().take());
    if let Some(idx) = drag {
        st.app.interp.watcher_drag_end(idx, stage_x);
        st.app.interp.mouse_down = false;
        render_app_frame(st);
        return;
    }
    st.app.interp.mouse_down = false;
}

#[no_mangle]
pub extern "C" fn rf_app_mouse_up() {
    with_app_state(|st| {
        let (x, y) = (
            st.app.stage_part.stage_mouse_x,
            st.app.stage_part.stage_mouse_y,
        );
        app_mouse_up_impl(st, x, y);
    });
}

/// 带释放坐标的鼠标抬起（滑杆拖拽结束时更新位置更准确）。
#[no_mangle]
pub extern "C" fn rf_app_mouse_up_at(stage_x: f64, stage_y: f64) {
    with_app_state(|st| app_mouse_up_impl(st, stage_x, stage_y));
}

#[no_mangle]
pub extern "C" fn rf_app_mouse_is_down() -> i32 {
    with_app_state(|st| st.app.interp.mouse_down as i32)
}

/// 生成状态文本并返回缓冲区指针。
#[no_mangle]
pub extern "C" fn rf_app_info_build() -> *const u8 {
    let text = APP.with(|cell| {
        let guard = cell.borrow();
        guard
            .as_ref()
            .map(|st| build_app_info(&st.app))
            .unwrap_or_else(|| "Scratch 2.0 Runtime (not initialized)\n".to_string())
    });
    APP_INFO.with(|cell| {
        *cell.borrow_mut() = text.into_bytes();
    });
    APP_INFO.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_app_info_len() -> usize {
    APP_INFO.with(|cell| cell.borrow().len())
}

/// 取出并清空自上次轮询以来的音频事件（JSON 数组），供页面 Web Audio 层播放。
#[no_mangle]
pub extern "C" fn rf_app_audio_poll_build() -> *const u8 {
    let text = with_app_state(|st| {
        let events = std::mem::take(&mut st.app.interp.sound_events);
        let mut arr: Vec<Json> = Vec::with_capacity(events.len());
        for e in events {
            let mut o = Json::object();
            o.set("kind", Json::String(e.kind));
            o.set("soundName", Json::String(e.sound_name));
            o.set("target", Json::String(e.target));
            o.set("startMs", Json::Number(e.start_ms));
            o.set("durationMs", Json::Number(e.duration_ms));
            o.set("volume", Json::Number(e.volume));
            o.set("instrument", Json::Number(e.instrument as f64));
            o.set("note", Json::Number(e.note));
            o.set("drum", Json::Number(e.drum as f64));
            arr.push(o);
        }
        Json::Array(arr).stringify()
    });
    APP_AUDIO_BUF.with(|cell| {
        *cell.borrow_mut() = text.into_bytes();
    });
    APP_AUDIO_BUF.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_app_audio_poll_len() -> usize {
    APP_AUDIO_BUF.with(|cell| cell.borrow().len())
}

/// 导出当前项目 `.sb2` ZIP 到缓冲区，返回字节长度（0 表示失败）。
#[no_mangle]
pub extern "C" fn rf_app_save_export() -> i32 {
    with_app_state(|st| {
        // 编辑器视图中的脚本可能尚未写回对象；导出前先提交。
        if EDITOR.with(|cell| cell.borrow().is_some()) {
            st.app.scripts_part.scripts_pane.save_scripts(true);
        }
        let data = crate::project_io::ProjectIO::new().encode_project(&mut st.app.interp);
        let n = data.len();
        APP_EXPORT_BUF.with(|cell| {
            *cell.borrow_mut() = data;
        });
        n as i32
    })
}

#[no_mangle]
pub extern "C" fn rf_app_export_ptr() -> *const u8 {
    APP_EXPORT_BUF.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_app_export_len() -> usize {
    APP_EXPORT_BUF.with(|cell| cell.borrow().len())
}


// ============================================================================
// 可视化脚本编辑器 WASM 导出（web/editor.html 使用）
// ============================================================================

fn argb_to_rgba(bmp: &BitmapData, out: &mut Vec<u8>) {
    let n = (bmp.width * bmp.height) as usize;
    let bytes = n * 4;
    if out.len() != bytes {
        out.resize(bytes, 0);
    }
    for (dst, &p) in out.chunks_exact_mut(4).zip(bmp.pixels.iter().take(n)) {
        let a = ((p >> 24) & 0xFF) as u8;
        dst[0] = ((p >> 16) & 0xFF) as u8;
        dst[1] = ((p >> 8) & 0xFF) as u8;
        dst[2] = (p & 0xFF) as u8;
        dst[3] = if a == 0 { 255 } else { a };
    }
}

fn render_editor_into(app: &mut ScratchApp) {
    EDITOR.with(|cell| {
        let mut guard = cell.borrow_mut();
        let ed = guard.get_or_insert_with(EditorState::new);
        let bmp = ed.render(app);
        APP_EDITOR_FRAME.with(|frame| {
            argb_to_rgba(bmp, &mut frame.borrow_mut());
        });
    });
}

fn editor_status_string(app: &ScratchApp, ed: &EditorState) -> String {
    let obj = app
        .viewed_obj()
        .map(|o| o.borrow().obj_name.clone())
        .unwrap_or_else(|| "-".to_string());
    let cat_name = crate::specs::name_for_category(ed.category);
    let stacks = app.scripts_part.scripts_pane.stacks.len();
    let blocks_in_pane: usize = app
        .scripts_part
        .scripts_pane
        .stacks
        .iter()
        .map(|s| {
            let mut n = 0usize;
            crate::blocks::block::walk_blocks(s, &mut |_| n += 1);
            n
        })
        .sum();
    let viewed_scripts = app
        .viewed_obj()
        .map(|o| o.borrow().scripts.len())
        .unwrap_or(0);
    format!(
        "viewed={} category={}({}) palette={} paletteBlocks={} paneStacks={} paneBlocks={} viewedScripts={} drag={}\n{}\n",
        obj,
        ed.category,
        cat_name,
        ed.entries.len(),
        ed.palette_blocks().len(),
        stacks,
        blocks_in_pane,
        viewed_scripts,
        if ed.drag_active() { 1 } else { 0 },
        ed.status
    )
}

/// 初始化编辑器状态并同步当前项目。
#[no_mangle]
pub extern "C" fn rf_app_editor_init() -> i32 {
    with_app_state(|st| {
        EDITOR.with(|cell| {
            let mut guard = cell.borrow_mut();
            let ed = guard.get_or_insert_with(EditorState::new);
            ed.sync_project(&mut st.app);
        });
        render_editor_into(&mut st.app);
        1
    })
}

/// 重绘编辑器整帧（1200×720），并返回 1。
#[no_mangle]
pub extern "C" fn rf_app_editor_render() -> i32 {
    with_app_state(|st| {
        render_editor_into(&mut st.app);
        1
    })
}

#[no_mangle]
pub extern "C" fn rf_app_editor_frame_ptr() -> *const u8 {
    APP_EDITOR_FRAME.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_app_editor_frame_len() -> usize {
    APP_EDITOR_FRAME.with(|cell| cell.borrow().len())
}

#[no_mangle]
pub extern "C" fn rf_app_editor_width() -> i32 {
    EDITOR_W as i32
}

#[no_mangle]
pub extern "C" fn rf_app_editor_height() -> i32 {
    EDITOR_H as i32
}

/// 画布坐标鼠标按下。返回 1 表示需要启动/继续运行时步进循环。
#[no_mangle]
pub extern "C" fn rf_app_editor_mouse_down(x: f64, y: f64) -> i32 {
    with_app_state(|st| {
        EDITOR.with(|cell| {
            let mut guard = cell.borrow_mut();
            let ed = guard.get_or_insert_with(EditorState::new);
            ed.mouse_down(&mut st.app, x, y)
        })
    })
}

#[no_mangle]
pub extern "C" fn rf_app_editor_mouse_move(x: f64, y: f64) {
    with_app_state(|st| {
        EDITOR.with(|cell| {
            let mut guard = cell.borrow_mut();
            if let Some(ed) = guard.as_mut() {
                ed.mouse_move(&mut st.app, x, y);
            }
        });
    });
}

/// 画布坐标鼠标松开；返回 1 表示脚本发生变化。
#[no_mangle]
pub extern "C" fn rf_app_editor_mouse_up(x: f64, y: f64) -> i32 {
    with_app_state(|st| {
        EDITOR.with(|cell| {
            let mut guard = cell.borrow_mut();
            if let Some(ed) = guard.as_mut() {
                ed.mouse_up(&mut st.app, x, y)
            } else {
                0
            }
        })
    })
}

#[no_mangle]
pub extern "C" fn rf_app_editor_wheel(delta_y: f64) {
    with_app_state(|st| {
        // 上一次鼠标位置未单独保存，轮子事件由页面传坐标的变体处理；
        // 这里保留无坐标版本，默认滚动调色板（如需脚本区滚动用带坐标版本）。
        EDITOR.with(|cell| {
            let mut guard = cell.borrow_mut();
            if let Some(ed) = guard.as_mut() {
                // 无坐标版本默认滚动调色板；页面使用带坐标的 rf_app_editor_wheel_at。
                let max = (ed
                    .entries
                    .iter()
                    .map(|e| e.y + e.h)
                    .fold(0.0f64, f64::max)
                    + 8.0
                    - ed.palette_view_h(&st.app))
                .max(0.0);
                ed.palette_scroll = (ed.palette_scroll + delta_y).clamp(0.0, max);
            }
        });
    });
}

#[no_mangle]
pub extern "C" fn rf_app_editor_wheel_at(x: f64, y: f64, delta_y: f64) {
    with_app_state(|st| {
        EDITOR.with(|cell| {
            let mut guard = cell.borrow_mut();
            if let Some(ed) = guard.as_mut() {
                ed.wheel(&st.app, x, y, delta_y);
            }
        });
    });
}

#[no_mangle]
pub extern "C" fn rf_app_editor_drag_active() -> i32 {
    EDITOR.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|ed| ed.drag_active() as i32)
            .unwrap_or(0)
    })
}

#[no_mangle]
pub extern "C" fn rf_app_editor_palette_count() -> i32 {
    EDITOR.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|ed| ed.entries.len() as i32)
            .unwrap_or(0)
    })
}

#[no_mangle]
pub extern "C" fn rf_app_editor_script_count() -> i32 {
    with_app_state(|st| st.app.scripts_part.scripts_pane.stacks.len() as i32)
}

#[no_mangle]
pub extern "C" fn rf_app_editor_select_category(cat: i32) -> i32 {
    with_app_state(|st| {
        EDITOR.with(|cell| {
            let mut guard = cell.borrow_mut();
            if let Some(ed) = guard.as_mut() {
                ed.select_category(&mut st.app, cat);
                1
            } else {
                0
            }
        })
    })
}

/// 生成编辑器状态文本并返回缓冲区指针。
#[no_mangle]
pub extern "C" fn rf_app_editor_status_build() -> *const u8 {
    with_app_state(|st| {
        let text = EDITOR.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|ed| editor_status_string(&st.app, ed))
                .unwrap_or_else(|| "Editor not initialized\n".to_string())
        });
        APP_EDITOR_STATUS.with(|cell| {
            *cell.borrow_mut() = text.into_bytes();
        });
    });
    APP_EDITOR_STATUS.with(|cell| cell.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_app_editor_status_len() -> usize {
    APP_EDITOR_STATUS.with(|cell| cell.borrow().len())
}
