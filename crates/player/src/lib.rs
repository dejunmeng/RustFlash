//! RustFlash player crate: player orchestration and WebAssembly C ABI.
pub use rustflash_render::{bitmap, builtin, display, filter_engine, fonts, geom, gpu, raster, shapes, sound, stroker, swf, textedit};
pub use rustflash_avm1::avm1;
pub use rustflash_avm2::{abc, avm2, avm2_jpegxr, avm2_png_codec};
pub mod player;

use player::Player;
use std::alloc::{alloc, dealloc, Layout};

static mut PLAYER: Option<Player> = None;
static mut LOG_BUF: Vec<u8> = Vec::new();
static mut SOUND_BUF: Vec<u8> = Vec::new();
static mut FONT_BUF: Vec<u8> = Vec::new();

#[allow(static_mut_refs)]
fn sound_slot() -> &'static mut Vec<u8> {
    unsafe { &mut *std::ptr::addr_of_mut!(SOUND_BUF) }
}

#[allow(static_mut_refs)]
fn font_buf_slot() -> &'static mut Vec<u8> {
    unsafe { &mut *std::ptr::addr_of_mut!(FONT_BUF) }
}

#[allow(static_mut_refs)]
fn player_slot() -> &'static mut Option<Player> {
    unsafe { &mut *std::ptr::addr_of_mut!(PLAYER) }
}

#[allow(static_mut_refs)]
fn log_slot() -> &'static mut Vec<u8> {
    unsafe { &mut *std::ptr::addr_of_mut!(LOG_BUF) }
}

/// Allocate `size` bytes of linear memory for passing data from JS.
#[no_mangle]
pub extern "C" fn rf_alloc(size: usize) -> *mut u8 {
    let size = size.max(1);
    unsafe {
        let layout = Layout::from_size_align_unchecked(size, 1);
        alloc(layout)
    }
}

#[no_mangle]
pub extern "C" fn rf_free(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    unsafe {
        let layout = Layout::from_size_align_unchecked(size, 1);
        dealloc(ptr, layout);
    }
}

/// Load a SWF from memory. Returns 0 on success, negative on error.
/// Error text can be fetched with rf_last_error().
#[no_mangle]
pub extern "C" fn rf_load(data: *const u8, len: usize, width: i32, height: i32, antialias: i32, scale_mode: i32) -> i32 {
    if data.is_null() || len == 0 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    *player_slot() = None;
    // Each movie gets a fresh list of requested device-font names.
    fonts::reset_requests();
    match Player::load(bytes, width.max(1) as usize, height.max(1) as usize, antialias != 0, (scale_mode.max(0) as u8).min(3)) {
        Ok(p) => {
            *player_slot() = Some(p);
            0
        }
        Err(e) => {
            let mut msg = e.into_bytes();
            msg.push(0);
            *log_slot() = msg;
            -2
        }
    }
}

/// Unload the current movie.
#[no_mangle]
pub extern "C" fn rf_unload() {
    *player_slot() = None;
}

/// Whether the loaded movie runs on AVM2 (AS3). AVM2 display lists are
/// composited by the CPU framebuffer path, so the web front-end falls back
/// from WebGL to Canvas2D for these movies.
#[no_mangle]
pub extern "C" fn rf_has_avm2() -> i32 {
    match player_slot().as_ref() {
        Some(p) if p.avm2.is_some() => 1,
        _ => 0,
    }
}

/// Last load error message (UTF-8, NUL terminated).
#[no_mangle]
pub extern "C" fn rf_last_error_ptr() -> *const u8 {
    log_slot().as_ptr()
}

#[no_mangle]
pub extern "C" fn rf_last_error_len() -> usize {
    let v = log_slot();
    v.len().saturating_sub(1)
}

/// Advance the player clock. Returns 1 if a new frame was rendered.
#[no_mangle]
pub extern "C" fn rf_tick(now_ms: f64) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.tick(now_ms) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Advance exactly one frame (regardless of clock) and render. Returns 1 if rendered.
#[no_mangle]
pub extern "C" fn rf_step() -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            p.advance();
            p.render();
            1
        }
        None => 0,
    }
}

/// Step backwards / seek: restart from frame 0 then step `n` frames.
#[no_mangle]
pub extern "C" fn rf_seek(frame: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            p.restart();
            let n = frame.max(0);
            for _ in 0..n {
                p.advance();
            }
            p.render();
            p.root_frame()
        }
        None => -1,
    }
}

/// Force a re-render (e.g. after resize / quality / scale change).
#[no_mangle]
pub extern "C" fn rf_render() {
    if let Some(p) = player_slot().as_mut() {
        p.render();
    }
}

#[no_mangle]
pub extern "C" fn rf_resize(width: i32, height: i32) {
    if let Some(p) = player_slot().as_mut() {
        p.resize(width.max(1) as usize, height.max(1) as usize);
    }
}

#[no_mangle]
pub extern "C" fn rf_set_quality(antialias: i32) {
    if let Some(p) = player_slot().as_mut() {
        p.set_quality(antialias != 0);
    }
}

#[no_mangle]
pub extern "C" fn rf_set_scale_mode(mode: i32) {
    if let Some(p) = player_slot().as_mut() {
        p.set_scale_mode(mode as u8);
    }
}

#[no_mangle]
pub extern "C" fn rf_restart() {
    if let Some(p) = player_slot().as_mut() {
        p.restart();
    }
}

#[no_mangle]
pub extern "C" fn rf_set_playing(playing: i32) {
    if let Some(p) = player_slot().as_mut() {
        p.playing = playing != 0;
    }
}

#[no_mangle]
pub extern "C" fn rf_is_playing() -> i32 {
    match player_slot().as_ref() {
        Some(p) => {
            if p.playing {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Root timeline currently playing (false when stopped by ActionStop or at end).
#[no_mangle]
pub extern "C" fn rf_timeline_playing() -> i32 {
    match player_slot().as_ref() {
        Some(p) => {
            if p.root_is_playing() {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_mouse_move(x: i32, y: i32, pressed: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.mouse_move(x, y, pressed != 0) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_mouse_button(x: i32, y: i32, down: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.mouse_press(x, y, down != 0) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Fractional-position mouse move (stage coordinates), used by the browser
/// bridge so AVM2 hit tests/events see sub-pixel-accurate coordinates.
#[no_mangle]
pub extern "C" fn rf_mouse_move_precise(x: f64, y: f64, pressed: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.mouse_move_precise(x, y, pressed != 0) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Mouse button with Flash button numbering (0 left, 1 middle, 2 right) and
/// an optional click index (0 = single click, 1 = double click, <0 = none).
#[no_mangle]
pub extern "C" fn rf_mouse_button_ex(
    x: f64,
    y: f64,
    down: i32,
    button: i32,
    click_index: i32,
) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            let button = button.clamp(0, 2) as u8;
            let click_index = if click_index >= 0 {
                Some(click_index as u32)
            } else {
                None
            };
            if p.mouse_press_button_index_precise(x, y, down != 0, button, click_index) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Mouse wheel: `lines` is the Flash line delta (positive = scroll up),
/// `pixels` is used when `lines` is 0.
#[no_mangle]
pub extern "C" fn rf_mouse_wheel(lines: f64, pixels: f64) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.mouse_wheel(lines, pixels) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

fn key_location(location: i32) -> u32 {
    location.clamp(0, 3) as u32
}

/// AVM2 keyboard event. `key_code` is Flash's key code and `char_code` is
/// the character code for printable keys (0 otherwise). Returns 1 when the
/// movie handled the event (so the page should not apply its own shortcut).
#[no_mangle]
pub extern "C" fn rf_key_down(key_code: i32, char_code: i32, location: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => i32::from(p.key_down(key_code, char_code, key_location(location))),
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_key_up(key_code: i32, char_code: i32, location: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => i32::from(p.key_up(key_code, char_code, key_location(location))),
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_text_input(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() || len == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return 0;
    };
    match player_slot().as_mut() {
        Some(p) => i32::from(p.text_input(text)),
        None => 0,
    }
}

/// AVM2 TextField editing control (`SelectAll`, `MoveLeft`, `Copy`, `Cut`,
/// `Paste`, `Backspace`, `Delete`, `Enter`, ...).
#[no_mangle]
pub extern "C" fn rf_text_control(code_ptr: *const u8, code_len: usize) -> i32 {
    if code_ptr.is_null() || code_len == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(code_ptr, code_len) };
    let Ok(code) = std::str::from_utf8(bytes) else {
        return 0;
    };
    match player_slot().as_mut() {
        Some(p) => i32::from(p.text_control(code)),
        None => 0,
    }
}

/// Replace the host clipboard text used by AVM2 TextField Cut/Copy/Paste.
#[no_mangle]
pub extern "C" fn rf_set_clipboard_text(ptr: *const u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    if let Ok(text) = std::str::from_utf8(bytes) {
        if let Some(p) = player_slot().as_mut() {
            p.set_clipboard_text(text);
        }
    }
}

#[no_mangle]
pub extern "C" fn rf_focus_lost() -> i32 {
    match player_slot().as_mut() {
        Some(p) => i32::from(p.focus_lost()),
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_focus_gained() -> i32 {
    match player_slot().as_mut() {
        Some(p) => i32::from(p.focus_gained()),
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_hit_test(x: i32, y: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => match p.hit_test(x, y) {
            Some(_) => 1,
            None => 0,
        },
        None => 0,
    }
}

/// Pointer to the RGBA framebuffer (width*height*4 bytes).
#[no_mangle]
pub extern "C" fn rf_fb_ptr() -> *const u8 {
    match player_slot().as_ref() {
        Some(p) => p.rgba.as_ptr(),
        None => std::ptr::null(),
    }
}

#[no_mangle]
pub extern "C" fn rf_fb_len() -> usize {
    match player_slot().as_ref() {
        Some(p) => p.rgba.len(),
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_width() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.display.view_w as i32,
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_height() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.display.view_h as i32,
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_fps() -> f32 {
    match player_slot().as_ref() {
        Some(p) => p.frame_rate,
        None => 0.0,
    }
}

#[no_mangle]
pub extern "C" fn rf_frame_count() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.num_frames as i32,
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_current_frame() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.root_frame(),
        None => -1,
    }
}

#[no_mangle]
pub extern "C" fn rf_movie_width() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.display.frame.xmax - p.display.frame.xmin,
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_movie_height() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.display.frame.ymax - p.display.frame.ymin,
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_background() -> u32 {
    match player_slot().as_ref() {
        Some(p) => p.display.bg,
        None => 0,
    }
}

/// Number of objects in the display-list arena (diagnostics).
#[no_mangle]
pub extern "C" fn rf_object_count() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.display.objects.iter().filter(|o| o.alive).count() as i32,
        None => 0,
    }
}

/// Number of dirty pixel rectangles from the most recent render.
#[no_mangle]
pub extern "C" fn rf_dirty_count() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.dirty_px.len() as i32,
        None => 0,
    }
}

/// Pointer to flattened dirty rectangles [x0,y0,x1,y1,...] (i32, pixel coords).
#[no_mangle]
pub extern "C" fn rf_dirty_rects_ptr() -> *const i32 {
    match player_slot().as_ref() {
        Some(p) => p.dirty_raw.as_ptr(),
        None => std::ptr::null(),
    }
}

/// Drain trace() log output; the returned buffer stays valid until the next call.
#[no_mangle]
pub extern "C" fn rf_drain_logs() -> *const u8 {
    let s = match player_slot().as_mut() {
        Some(p) => p.drain_logs(),
        None => String::new(),
    };
    let buf = log_slot();
    buf.clear();
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    buf.as_ptr()
}

#[no_mangle]
pub extern "C" fn rf_log_len() -> usize {
    let buf = log_slot();
    buf.len().saturating_sub(1)
}

#[no_mangle]
pub extern "C" fn rf_debug_clip(x0: i32, y0: i32, x1: i32, y1: i32) {
    if let Some(p) = player_slot().as_mut() {
        p.debug_render_clip(x0, y0, x1, y1);
    }
}

// ----------------------------------------------------------------------
// External font resources ABI
// ----------------------------------------------------------------------

fn refresh_after_font_change() {
    if let Some(p) = player_slot().as_mut() {
        p.display.invalidate_all_caches();
        p.display.force_full = true;
        p.render();
    }
}

/// Register an external font SWF resource. `name` is the resource/file stem
/// (e.g. `华文仿宋` for `华文仿宋.swf`); the font descriptor name inside the
/// SWF (e.g. `STFangsong`) is registered as an alias as well. Returns the
/// number of outline fonts registered, or -1 on failure (see rf_last_error).
#[no_mangle]
pub extern "C" fn rf_register_font(name_ptr: *const u8, name_len: usize, data_ptr: *const u8, data_len: usize) -> i32 {
    if data_ptr.is_null() || data_len == 0 {
        set_log_string("字体资源为空");
        return -1;
    }
    let name = if name_ptr.is_null() || name_len == 0 {
        String::new()
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(name_ptr, name_len) };
        String::from_utf8_lossy(bytes).into_owned()
    };
    let data = unsafe { std::slice::from_raw_parts(data_ptr, data_len) };
    match fonts::register_font_swf(&name, data) {
        Ok(n) => {
            refresh_after_font_change();
            n as i32
        }
        Err(e) => {
            set_log_string(&format!("字体注册失败: {e}"));
            -1
        }
    }
}

/// Remove all registered external font resources and repaint.
#[no_mangle]
pub extern "C" fn rf_clear_fonts() {
    fonts::clear_fonts();
    refresh_after_font_change();
}

/// Number of distinct external outline fonts currently registered.
#[no_mangle]
pub extern "C" fn rf_font_count() -> i32 {
    fonts::registered_font_count() as i32
}

/// Newline-separated device-font names requested by the current movie (unique,
/// UTF-8). Used by the host to look for same-named `.swf` font resources.
#[no_mangle]
pub extern "C" fn rf_font_requests_ptr() -> *const u8 {
    let s = fonts::requested_fonts().join("\n");
    let buf = font_buf_slot();
    buf.clear();
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    buf.as_ptr()
}

#[no_mangle]
pub extern "C" fn rf_font_requests_len() -> usize {
    font_buf_slot().len().saturating_sub(1)
}

// ----------------------------------------------------------------------
// EditText input ABI
// ----------------------------------------------------------------------
fn set_log_string(s: &str) {
    let buf = log_slot();
    buf.clear();
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

#[no_mangle]
pub extern "C" fn rf_edit_key(code: i32, ctrl: i32, shift: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.edit_key(code, ctrl != 0, shift != 0) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Insert UTF-8 text into the focused EditText field.
#[no_mangle]
pub extern "C" fn rf_edit_insert(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() || len == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let s = String::from_utf8_lossy(bytes);
    match player_slot().as_mut() {
        Some(p) => {
            if p.edit_insert(&s) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_edit_copy() -> *const u8 {
    let s = player_slot().as_mut().and_then(|p| p.edit_copy()).unwrap_or_default();
    set_log_string(&s);
    log_slot().as_ptr()
}

#[no_mangle]
pub extern "C" fn rf_edit_cut() -> *const u8 {
    let s = player_slot().as_mut().and_then(|p| p.edit_cut()).unwrap_or_default();
    set_log_string(&s);
    log_slot().as_ptr()
}

#[no_mangle]
pub extern "C" fn rf_edit_clip_len() -> usize {
    log_slot().len().saturating_sub(1)
}

#[no_mangle]
pub extern "C" fn rf_edit_focused() -> i32 {
    match player_slot().as_ref() {
        Some(p) => {
            if p.edit_focused() {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Current text of the focused EditText field (UTF-8).
#[no_mangle]
pub extern "C" fn rf_edit_text_ptr() -> *const u8 {
    let s = player_slot().as_ref().and_then(|p| p.edit_focused_text()).unwrap_or_default();
    set_log_string(&s);
    log_slot().as_ptr()
}

#[no_mangle]
pub extern "C" fn rf_edit_text_len() -> usize {
    log_slot().len().saturating_sub(1)
}

/// Remove EditText focus/selection and stop the caret (the host moves focus
/// to an HTML control such as a dropdown). Returns 1 if a field was focused.
#[no_mangle]
pub extern "C" fn rf_edit_blur() -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.edit_blur() {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// 1 when the focused EditText has the Multiline flag set.
#[no_mangle]
pub extern "C" fn rf_edit_multiline() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.edit_focused_multiline() as i32,
        None => 0,
    }
}

/// 1 when the focused EditText has the ReadOnly flag set.
#[no_mangle]
pub extern "C" fn rf_edit_readonly() -> i32 {
    match player_slot().as_ref() {
        Some(p) => p.edit_focused_read_only() as i32,
        None => 1,
    }
}

// ----------------------------------------------------------------------
// Sound ABI
// ----------------------------------------------------------------------
/// Drain queued sound commands as a JSON array; buffer valid until next call.
#[no_mangle]
pub extern "C" fn rf_drain_sounds() -> *const u8 {
    let s = match player_slot().as_mut() {
        Some(p) => p.drain_sound_events_json(),
        None => String::from("[]"),
    };
    let buf = sound_slot();
    buf.clear();
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    buf.as_ptr()
}

#[no_mangle]
pub extern "C" fn rf_sounds_len() -> usize {
    sound_slot().len().saturating_sub(1)
}

/// Decode (if needed) the DefineSound character `id`. Returns 1 on success.
#[no_mangle]
pub extern "C" fn rf_sound_prepare(id: i32) -> i32 {
    match player_slot().as_mut() {
        Some(p) => {
            if p.prepare_sound(id as u16) {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn rf_sound_ptr(id: i32) -> *const u8 {
    if let Some(p) = player_slot().as_mut() {
        p.prepare_sound(id as u16);
        if let Some(d) = p.sound_entry(id as u16) {
            return d.data.as_ptr();
        }
    }
    std::ptr::null()
}

#[no_mangle]
pub extern "C" fn rf_sound_len(id: i32) -> usize {
    player_slot().as_ref().and_then(|p| p.sound_entry(id as u16)).map(|d| d.data.len()).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_sound_kind(id: i32) -> i32 {
    player_slot().as_ref().and_then(|p| p.sound_entry(id as u16)).map(|d| d.kind).unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn rf_sound_rate(id: i32) -> i32 {
    player_slot().as_ref().and_then(|p| p.sound_entry(id as u16)).map(|d| d.rate as i32).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_sound_channels(id: i32) -> i32 {
    player_slot().as_ref().and_then(|p| p.sound_entry(id as u16)).map(|d| d.channels as i32).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_sound_delay(id: i32) -> i32 {
    player_slot().as_ref().and_then(|p| p.sound_entry(id as u16)).map(|d| d.delay as i32).unwrap_or(0)
}

// ----------------------------------------------------------------------
// Streaming sound ABI (SoundStreamHead / SoundStreamBlock accumulation)
// ----------------------------------------------------------------------

/// Accumulation epoch; changes whenever the stream buffer restarts
/// (new head tag, movie loop, restart/seek). Consumers rebuild on change.
#[no_mangle]
pub extern "C" fn rf_stream_epoch() -> i32 {
    player_slot().as_ref().map(|p| p.display.stream.epoch as i32).unwrap_or(-1)
}

/// Pointer to the accumulated MP3 stream bytes (4-byte block headers stripped);
/// valid until the next wasm call that mutates the buffer. Null when empty.
#[no_mangle]
pub extern "C" fn rf_stream_ptr() -> *const u8 {
    match player_slot().as_ref() {
        Some(p) if !p.display.stream.buf.is_empty() => p.display.stream.buf.as_ptr(),
        _ => std::ptr::null(),
    }
}

/// Number of accumulated MP3 stream bytes.
#[no_mangle]
pub extern "C" fn rf_stream_len() -> usize {
    player_slot().as_ref().map(|p| p.display.stream.buf.len()).unwrap_or(0)
}

/// Nominal sample rate (Hz) of the stream; 0 when no head has been seen.
#[no_mangle]
pub extern "C" fn rf_stream_rate() -> i32 {
    player_slot()
        .as_ref()
        .filter(|p| p.display.stream.head_seen)
        .map(|p| p.display.stream.rate_hz() as i32)
        .unwrap_or(0)
}

/// Samples per timeline frame (SoundStreamHead sample count).
#[no_mangle]
pub extern "C" fn rf_stream_spf() -> i32 {
    player_slot().as_ref().map(|p| p.display.stream.sample_count as i32).unwrap_or(0)
}

/// Timeline frame (same basis as rf_current_frame) at which the first payload
/// byte arrived; -1 when nothing has been accumulated yet.
#[no_mangle]
pub extern "C" fn rf_stream_start() -> i32 {
    player_slot().as_ref().map(|p| p.display.stream.start_frame).unwrap_or(-1)
}

/// 1 when an MP3 stream is being collected.
#[no_mangle]
pub extern "C" fn rf_stream_active() -> i32 {
    player_slot().as_ref().map(|p| if p.display.stream.active() { 1 } else { 0 }).unwrap_or(0)
}

/// Number of non-empty stream blocks accumulated.
#[no_mangle]
pub extern "C" fn rf_stream_blocks() -> i32 {
    player_slot().as_ref().map(|p| p.display.stream.blocks as i32).unwrap_or(0)
}

/// Total sample count declared by the accumulated block headers.
#[no_mangle]
pub extern "C" fn rf_stream_samples() -> i64 {
    player_slot().as_ref().map(|p| p.display.stream.samples as i64).unwrap_or(0)
}

// ----------------------------------------------------------------------
// GPU (WebGL2) renderer ABI
// ----------------------------------------------------------------------

/// Select the renderer: 1 = GPU scene builder (WebGL2 front-end), 0 = CPU
/// scanline rasterizer. Takes effect for existing players immediately and for
/// subsequently loaded movies.
#[no_mangle]
pub extern "C" fn rf_set_gpu_mode(mode: i32) {
    let on = mode != 0;
    player::set_gpu_enabled(on);
    if let Some(p) = player_slot().as_mut() {
        p.set_gpu_mode(on);
    }
}

/// Whether the player is currently using the GPU scene builder.
#[no_mangle]
pub extern "C" fn rf_gpu_active() -> i32 {
    match player_slot().as_ref() {
        Some(p) => {
            if p.gpu {
                1
            } else {
                0
            }
        }
        None => 0,
    }
}

/// Incremented every time the scene buffers are rebuilt.
#[no_mangle]
pub extern "C" fn rf_gpu_scene_id() -> u32 {
    player_slot().as_ref().map(|p| p.gpu_scene.scene_id).unwrap_or(0)
}

/// Background color as 0xAARRGGBB.
#[no_mangle]
pub extern "C" fn rf_gpu_bg() -> u32 {
    player_slot().as_ref().map(|p| p.gpu_scene.bg).unwrap_or(0xFF00_0000)
}

#[no_mangle]
pub extern "C" fn rf_gpu_vertices_ptr() -> *const u8 {
    player_slot()
        .as_ref()
        .map(|p| p.gpu_scene.vertices.as_ptr() as *const u8)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn rf_gpu_vertex_count() -> usize {
    player_slot().as_ref().map(|p| p.gpu_scene.vertices.len()).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_gpu_indices_ptr() -> *const u8 {
    player_slot()
        .as_ref()
        .map(|p| p.gpu_scene.indices.as_ptr() as *const u8)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn rf_gpu_index_count() -> usize {
    player_slot().as_ref().map(|p| p.gpu_scene.indices.len()).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_gpu_commands_ptr() -> *const u8 {
    player_slot()
        .as_ref()
        .map(|p| p.gpu_scene.commands.as_ptr() as *const u8)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn rf_gpu_command_count() -> usize {
    player_slot().as_ref().map(|p| p.gpu_scene.commands.len()).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_gpu_grad_params_ptr() -> *const u8 {
    player_slot()
        .as_ref()
        .map(|p| p.gpu_scene.grad_params.as_ptr() as *const u8)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn rf_gpu_ramps_ptr() -> *const u8 {
    player_slot()
        .as_ref()
        .map(|p| p.gpu_scene.ramps.as_ptr() as *const u8)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn rf_gpu_grad_count() -> usize {
    player_slot().as_ref().map(|p| p.gpu_scene.grad_count).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_gpu_bitmaps_ptr() -> *const u8 {
    player_slot()
        .as_ref()
        .map(|p| p.gpu_scene.bitmaps.as_ptr() as *const u8)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn rf_gpu_bitmap_count() -> usize {
    player_slot().as_ref().map(|p| p.gpu_scene.bitmap_count).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn rf_gpu_layers_ptr() -> *const u8 {
    player_slot()
        .as_ref()
        .map(|p| p.gpu_scene.layers.as_ptr() as *const u8)
        .unwrap_or(std::ptr::null())
}

#[no_mangle]
pub extern "C" fn rf_gpu_layer_count() -> usize {
    player_slot().as_ref().map(|p| p.gpu_scene.layer_count).unwrap_or(0)
}

/// Debug: dump cached edges of object `idx` (one per line).
#[no_mangle]
pub extern "C" fn rf_dbg_edges(idx: i32) -> *const u8 {
    let mut s = String::new();
    if let Some(p) = player_slot().as_ref() {
        let d = &p.display;
        if let Some(o) = d.objects.get(idx as usize) {
            if let Some(c) = &o.cache {
                for (i, cdef) in c.colors.iter().enumerate() {
                    s.push_str(&format!("color {} type={} order={} argb={:08x} c1={} c2={} ctrl={}\n", i, cdef.color_type, cdef.order, cdef.argb, cdef.pat1, cdef.pat2, cdef.pat1 as i32));
                }
                for e in &c.edges {
                    s.push_str(&format!(
                        "edge a1=({},{}) ctrl=({},{}) a2=({},{}) line={} rule={} dir={} c1={:?} c2={:?} ct={}\n",
                        e.a1.x, e.a1.y, e.ctrl.x, e.ctrl.y, e.a2.x, e.a2.y, e.is_line as u8, e.fill_rule, e.dir, e.color1, e.color2, e.contour
                    ));
                }
            }
        }
    }
    let buf = log_slot();
    buf.clear();
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    buf.as_ptr()
}
#[no_mangle]
pub extern "C" fn rf_dump_objects() -> *const u8 {
    let mut s = String::new();
    if let Some(p) = player_slot().as_ref() {
        let d = &p.display;
        for (i, o) in d.objects.iter().enumerate() {
            if !o.alive {
                continue;
            }
            let kind = match &o.character {
                Some(c) => match &**c {
                    crate::swf::Character::Shape(_) => "shape",
                    crate::swf::Character::Button(_) => "button",
                    crate::swf::Character::Sprite(_) => "sprite",
                    crate::swf::Character::EditText(d) => { if d.read_only { "edit(ro)" } else { "edit" } },
                    crate::swf::Character::Text(_) => "text",
                    _ => "other",
                },
                None => "root",
            };
            let ec = o.cache.as_ref().map(|c| c.edges.len()).unwrap_or(0);
            let ed = match o.edit.as_ref() { Some(e) => format!(" edit len={} sel={}..{} focus={} cur={}", e.text.len(), e.sel_start, e.sel_end, d.focus_edit == Some(i), d.cursor_on), None => String::new() };
            s.push_str(&format!(
                "obj {} parent={:?} depth={} clip={} {} bounds=({},{},{},{}) edges={} state={} vis={}\n",
                i, o.parent, o.depth, o.clip_depth, kind,
                o.dev_bounds.xmin, o.dev_bounds.ymin, o.dev_bounds.xmax, o.dev_bounds.ymax,
                ec, o.state, o.visible
            ));
            s.push_str(&ed);
            s.push('\n');
        }
        s.push_str(&format!("dirty={:?}\n", d.dirty_rects.iter().map(|r| (r.xmin, r.ymin, r.xmax, r.ymax)).collect::<Vec<_>>()));
    }
    let buf = log_slot();
    buf.clear();
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    buf.as_ptr()
}
