//! 类型化 Flex 应用的 Windows 原生窗口宿主（Win32 + D3D11，CPU 回退）。
//!
//! 应用层只需传入 `title` 回调、背景色、`State`、`update` 与 `view`；
//! 窗口创建、最大化、自适应 resize、D3D11/MSAA 呈现、CPU `StretchDIBits`
//! 回退与中文字体注册都封装在这里，与 Web 宿主共用 [`Runtime`]。

#![allow(non_snake_case)]

use super::d3d11_renderer::D3dRenderer;
use super::runtime::{RenderBackend, Runtime};
use super::{Element, TextKey};
use crate::core::Color;
use rustflash_render::gpu::GpuScene;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HICON = *mut c_void;
type HCURSOR = *mut c_void;
type HBRUSH = *mut c_void;
type HDC = *mut c_void;
type HMENU = *mut c_void;
type LPVOID = *mut c_void;
type UINT = u32;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type WNDPROC = Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>;

#[repr(C)]
struct WNDCLASSW {
    style: UINT,
    lpfnWndProc: WNDPROC,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: u32,
    pt: POINT,
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cbSize: u32,
    dwFlags: u32,
    hwndTrack: HWND,
    dwHoverTime: u32,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    fErase: i32,
    rcPaint: RECT,
    fRestore: i32,
    fIncUpdate: i32,
    rgbReserved: [u8; 32],
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [u32; 1],
}

#[link(name = "user32")]
extern "system" {
    fn SetProcessDPIAware() -> i32;
    fn SetProcessDpiAwarenessContext(context: *mut c_void) -> i32;
    fn GetDpiForWindow(hwnd: HWND) -> u32;
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        X: i32,
        Y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: LPVOID,
    ) -> HWND;
    fn ShowWindow(hwnd: HWND, nCmdShow: i32) -> i32;
    fn SetWindowPos(
        hwnd: HWND,
        hWndInsertAfter: HWND,
        X: i32,
        Y: i32,
        cx: i32,
        cy: i32,
        uFlags: u32,
    ) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn DefWindowProcW(hwnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn GetMessageW(
        lpMsg: *mut MSG,
        hWnd: HWND,
        wMsgFilterMin: UINT,
        wMsgFilterMax: UINT,
    ) -> i32;
    fn TranslateMessage(lpMsg: *const MSG) -> i32;
    fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    fn PostQuitMessage(nExitCode: i32);
    fn BeginPaint(hwnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, lpPaint: *const PAINTSTRUCT) -> i32;
    fn GetClientRect(hwnd: HWND, lpRect: *mut RECT) -> i32;
    fn ScreenToClient(hwnd: HWND, lpPoint: *mut POINT) -> i32;
    fn InvalidateRect(hwnd: HWND, lpRect: *const RECT, bErase: i32) -> i32;
    fn FillRect(hdc: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    fn SetWindowTextW(hwnd: HWND, lpString: *const u16) -> i32;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn ReleaseCapture() -> i32;
    fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> i32;
    fn GetKeyState(nVirtKey: i32) -> i16;
    fn SetTimer(hwnd: HWND, nIDEvent: usize, uElapse: u32, lpTimerFunc: *const c_void) -> usize;
    fn KillTimer(hwnd: HWND, nIDEvent: usize) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> HBRUSH;
    fn DeleteObject(ho: *mut c_void) -> i32;
    fn StretchDIBits(
        hdc: HDC,
        xDest: i32,
        yDest: i32,
        wDest: i32,
        hDest: i32,
        xSrc: i32,
        ySrc: i32,
        wSrc: i32,
        hSrc: i32,
        lpBits: *const c_void,
        lpBitsInfo: *const BITMAPINFO,
        iUsage: UINT,
        dwRop: u32,
    ) -> i32;
}

const CS_HREDRAW: UINT = 0x0002;
const CS_VREDRAW: UINT = 0x0001;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const SW_SHOWMAXIMIZED: i32 = 3;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: *mut c_void = -4isize as *mut c_void;
const CW_USEDEFAULT: i32 = -2147483648;
const WM_SIZE: UINT = 0x0005;
const WM_DPICHANGED: UINT = 0x02E0;
const WM_DESTROY: UINT = 0x0002;
const WM_TIMER: UINT = 0x0113;
const WM_PAINT: UINT = 0x000F;
const WM_ERASEBKGND: UINT = 0x0014;
const WM_LBUTTONDOWN: UINT = 0x0201;
const WM_LBUTTONUP: UINT = 0x0202;
const WM_MOUSEMOVE: UINT = 0x0200;
const WM_MOUSEWHEEL: UINT = 0x020A;
const WM_MOUSELEAVE: UINT = 0x02A3;
const MK_LBUTTON: WPARAM = 0x0001;
const TME_LEAVE: u32 = 0x0000_0002;
const WM_KEYDOWN: UINT = 0x0100;
const WM_CHAR: UINT = 0x0102;
const VK_BACK: i32 = 0x08;
const VK_TAB: i32 = 0x09;
const VK_RETURN: i32 = 0x0D;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_ESCAPE: i32 = 0x1B;
const VK_END: i32 = 0x23;
const VK_HOME: i32 = 0x24;
const VK_LEFT: i32 = 0x25;
const VK_UP: i32 = 0x26;
const VK_RIGHT: i32 = 0x27;
const VK_DOWN: i32 = 0x28;
const VK_DELETE: i32 = 0x2E;
const VK_A: i32 = 0x41;
const DIB_RGB_COLORS: UINT = 0;
const SRCCOPY: u32 = 0x00CC_0020;
const IDC_ARROW: *const u16 = 32512usize as *const u16; // MAKEINTRESOURCE(32512)
const BI_RGB: u32 = 0;

// Embedded external font SWF so native Flex apps are self-contained and can
// render Chinese labels through rustflash-render's vector font registry.
const SONGTI_FONT_SWF: &[u8] = include_bytes!("../../../../assets/fonts/宋体.swf");

/// 类型擦除后的应用宿主：窗口过程只依赖这一组操作。
trait AppHost {
    fn send(&mut self, message: Box<dyn std::any::Any>);
    /// 动画时钟：`true` 表示已投递消息并重绘，窗口过程据此失效重绘。
    fn tick(&mut self, dt: f32) -> bool;
    fn width(&self) -> usize;
    fn height(&self) -> usize;
    fn logical_width(&self) -> usize;
    fn logical_height(&self) -> usize;
    fn rgba(&self) -> &[u8];
    fn gpu(&self) -> &GpuScene;
    fn set_backend(&mut self, backend: RenderBackend);
    fn resize(&mut self, width: usize, height: usize, render_scale: usize);
    fn click(&mut self, x: f32, y: f32, shift: bool, ctrl: bool) -> bool;
    fn pointer_down(&mut self, x: f32, y: f32) -> bool;
    fn pointer_move(&mut self, x: f32, y: f32) -> bool;
    fn pointer_leave(&mut self) -> bool;
    fn wheel(&mut self, x: f32, y: f32, delta: f32) -> bool;
    fn text_key(&mut self, key: TextKey, shift: bool, ctrl: bool) -> bool;
    fn insert_text(&mut self, text: &str) -> bool;
    fn window_title(&self) -> String;
}

struct AppHostImpl<State, Message> {
    app: Runtime<State, Message>,
    title: Box<dyn Fn(&State) -> String>,
    tick: fn(&mut State, f32) -> Option<Message>,
}

impl<State: 'static, Message: 'static> AppHost for AppHostImpl<State, Message> {
    fn send(&mut self, message: Box<dyn std::any::Any>) {
        if let Ok(message) = message.downcast::<Message>() {
            self.app.send(*message);
        }
    }
    fn tick(&mut self, dt: f32) -> bool {
        let mut changed = false;
        if let Some(message) = (self.tick)(self.app.state_mut(), dt) {
            self.app.send(message);
            changed = true;
        }
        if self.app.tick_caret(dt) {
            changed = true;
        }
        changed
    }
    fn width(&self) -> usize {
        self.app.width()
    }
    fn height(&self) -> usize {
        self.app.height()
    }
    fn logical_width(&self) -> usize {
        self.app.logical_width()
    }
    fn logical_height(&self) -> usize {
        self.app.logical_height()
    }
    fn rgba(&self) -> &[u8] {
        self.app.rgba()
    }
    fn gpu(&self) -> &GpuScene {
        self.app.gpu()
    }
    fn set_backend(&mut self, backend: RenderBackend) {
        self.app.set_backend(backend);
    }
    fn resize(&mut self, width: usize, height: usize, render_scale: usize) {
        self.app.resize(width, height, render_scale);
    }
    fn click(&mut self, x: f32, y: f32, shift: bool, ctrl: bool) -> bool {
        self.app.pointer_up_with_modifiers(x, y, shift, ctrl)
    }
    fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        self.app.pointer_down(x, y)
    }
    fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        self.app.pointer_move(x, y)
    }
    fn pointer_leave(&mut self) -> bool {
        self.app.pointer_leave()
    }
    fn wheel(&mut self, x: f32, y: f32, delta: f32) -> bool {
        self.app.wheel(x, y, delta)
    }
    fn text_key(&mut self, key: TextKey, shift: bool, ctrl: bool) -> bool {
        self.app.text_key(key, shift, ctrl)
    }
    fn insert_text(&mut self, text: &str) -> bool {
        self.app.insert_text(text)
    }
    fn window_title(&self) -> String {
        (self.title)(self.app.state())
    }
}

struct UiState {
    app: Box<dyn AppHost>,
    bg: HBRUSH,
    gpu: Option<D3dRenderer>,
    renderer_label: String,
    /// Left-button drag moves are coalesced to the existing 16 ms timer.
    pending_move: Option<(f32, f32)>,
}

static mut STATE: Option<UiState> = None;

#[allow(static_mut_refs)]
fn state_slot() -> &'static mut Option<UiState> {
    unsafe { &mut *std::ptr::addr_of_mut!(STATE) }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn colorref(c: Color) -> u32 {
    ((c.blue() as u32) << 16) | ((c.green() as u32) << 8) | c.red() as u32
}

unsafe fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    GetClientRect(hwnd, &mut rc);
    ((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1))
}

unsafe fn update_title(hwnd: HWND, st: &UiState) {
    let title = wide(&format!("{} — {}", st.app.window_title(), st.renderer_label));
    SetWindowTextW(hwnd, title.as_ptr());
}

fn layout_for_dpi(cw: i32, ch: i32, dpi: u32) -> (i32, i32, usize) {
    let dpi = dpi.max(96);
    let scale = dpi as f32 / 96.0;
    // Runtime uses an integer render scale. Ceil it and let the host stretch
    // the complete framebuffer to the physical client area. This preserves
    // the logical size at fractional DPI settings such as 125% and 150%.
    let render_scale = scale.ceil().max(1.0) as usize;
    let logical_width = (cw as f32 / scale).round().max(1.0) as i32;
    let logical_height = (ch as f32 / scale).round().max(1.0) as i32;
    (logical_width, logical_height, render_scale)
}

unsafe fn window_layout(hwnd: HWND) -> (i32, i32, usize) {
    let (cw, ch) = client_size(hwnd);
    layout_for_dpi(cw, ch, GetDpiForWindow(hwnd))
}

#[cfg(test)]
mod dpi_tests {
    use super::layout_for_dpi;

    #[test]
    fn fractional_dpi_preserves_logical_viewport() {
        assert_eq!(layout_for_dpi(1920, 1080, 96), (1920, 1080, 1));
        assert_eq!(layout_for_dpi(1200, 750, 120), (960, 600, 2));
        assert_eq!(layout_for_dpi(1440, 900, 144), (960, 600, 2));
        assert_eq!(layout_for_dpi(1680, 1050, 168), (960, 600, 2));
        assert_eq!(layout_for_dpi(3840, 2160, 192), (1920, 1080, 2));
        assert_eq!(layout_for_dpi(0, 0, 0), (1, 1, 1));
    }
}

unsafe fn ensure_window_layout(hwnd: HWND, st: &mut UiState) {
    let (width, height, render_scale) = window_layout(hwnd);
    st.app.resize(width as usize, height as usize, render_scale);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let (cw, ch) = client_size(hwnd);
    if let Some(st) = state_slot().as_mut() {
        ensure_window_layout(hwnd, st);
        let mut gpu_done = false;
        if st.gpu.is_some() {
            let result = {
                let scene = st.app.gpu();
                st.gpu.as_mut().unwrap().render_to(scene, cw as u32, ch as u32)
            };
            if result.is_ok() {
                gpu_done = true;
            } else {
                // Hardware present/resize failed: drop GPU and repaint CPU.
                st.gpu = None;
                st.app.set_backend(RenderBackend::Cpu);
                st.renderer_label = "CPU 回退（GPU 渲染失败）".to_string();
                update_title(hwnd, st);
            }
        }
        if !gpu_done {
            let rc = RECT { left: 0, top: 0, right: cw, bottom: ch };
            FillRect(hdc, &rc, st.bg);
            let fw = st.app.width() as i32;
            let fh = st.app.height() as i32;
            if fw > 0 && fh > 0 {
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: fw,
                        biHeight: -fh, // top-down RGBA buffer
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        biSizeImage: 0,
                        biXPelsPerMeter: 0,
                        biYPelsPerMeter: 0,
                        biClrUsed: 0,
                        biClrImportant: 0,
                    },
                    bmiColors: [0],
                };
                // The framebuffer can be larger than the physical client area
                // for fractional DPI. Stretch the complete buffer to the window.
                StretchDIBits(
                    hdc,
                    0,
                    0,
                    cw,
                    ch,
                    0,
                    0,
                    fw,
                    fh,
                    st.app.rgba().as_ptr() as *const c_void,
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
        }
    }
    EndPaint(hwnd, &ps);
}

unsafe fn client_to_logical(hwnd: HWND, x: i32, y: i32) -> (f32, f32) {
    let (cw, ch) = client_size(hwnd);
    if let Some(st) = state_slot().as_mut() {
        ensure_window_layout(hwnd, st);
        let fw = st.app.logical_width() as f32;
        let fh = st.app.logical_height() as f32;
        (x as f32 * fw / cw.max(1) as f32, y as f32 * fh / ch.max(1) as f32)
    } else {
        (x as f32, y as f32)
    }
}

unsafe fn with_repaint(hwnd: HWND, changed: bool) {
    if changed {
        if let Some(st) = state_slot().as_mut() {
            update_title(hwnd, st);
        }
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn flush_pending_move(st: &mut UiState) -> bool {
    if let Some((x, y)) = st.pending_move.take() {
        st.app.pointer_move(x, y)
    } else {
        false
    }
}

unsafe fn mouse_client(hwnd: HWND, x: i32, y: i32, stage: u8, wparam: WPARAM) {
    let (lx, ly) = client_to_logical(hwnd, x, y);
    if stage != 1 {
        if let Some(st) = state_slot().as_mut() {
            let changed = flush_pending_move(st);
            with_repaint(hwnd, changed);
        }
    }
    if let Some(st) = state_slot().as_mut() {
        let shift = (wparam & 0x0004) != 0; // MK_SHIFT
        let ctrl = (wparam & 0x0008) != 0;  // MK_CONTROL
        let changed = match stage {
            0 => st.app.pointer_down(lx, ly),
            1 if wparam & MK_LBUTTON != 0 => {
                st.pending_move = Some((lx, ly));
                false
            }
            1 => st.app.pointer_move(lx, ly),
            _ => st.app.click(lx, ly, shift, ctrl),
        };
        with_repaint(hwnd, changed);
    }
}

static mut PENDING_HIGH: u16 = 0;

unsafe fn key_event(hwnd: HWND, vk: i32) {
    let shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
    let ctrl = (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
    let key = match vk {
        VK_LEFT => Some(TextKey::Left),
        VK_RIGHT => Some(TextKey::Right),
        VK_UP => Some(TextKey::Up),
        VK_DOWN => Some(TextKey::Down),
        VK_HOME => Some(TextKey::Home),
        VK_END => Some(TextKey::End),
        VK_DELETE => Some(TextKey::Delete),
        VK_ESCAPE => Some(TextKey::Escape),
        VK_A if ctrl => Some(TextKey::SelectAll),
        _ => None,
    };
    if let Some(key) = key {
        if let Some(st) = state_slot().as_mut() {
            let changed = st.app.text_key(key, shift, ctrl);
            with_repaint(hwnd, changed);
        }
    }
}

unsafe fn char_event(hwnd: HWND, code: u32) {
    let shift = (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0;
    if code == VK_BACK as u32 {
        if let Some(st) = state_slot().as_mut() {
            let changed = st.app.text_key(TextKey::Backspace, shift, false);
            with_repaint(hwnd, changed);
        }
        return;
    }
    if code == VK_RETURN as u32 || code == 10 {
        if let Some(st) = state_slot().as_mut() {
            let changed = st.app.text_key(TextKey::Enter, shift, false);
            with_repaint(hwnd, changed);
        }
        return;
    }
    if code == VK_TAB as u32 {
        if let Some(st) = state_slot().as_mut() {
            let changed = st.app.text_key(TextKey::Tab, shift, false);
            with_repaint(hwnd, changed);
        }
        return;
    }
    if code < 0x20 {
        return;
    }
    let mut buf = [0u16; 2];
    let slice: &[u16] = if (0xD800..0xDC00).contains(&code) {
        PENDING_HIGH = code as u16;
        return;
    } else if (0xDC00..0xE000).contains(&code) && PENDING_HIGH != 0 {
        let hi = PENDING_HIGH;
        PENDING_HIGH = 0;
        buf[0] = hi;
        buf[1] = code as u16;
        &buf[..2]
    } else {
        PENDING_HIGH = 0;
        buf[0] = code as u16;
        &buf[..1]
    };
    let text = String::from_utf16_lossy(slice);
    if let Some(st) = state_slot().as_mut() {
        let changed = st.app.insert_text(&text);
        with_repaint(hwnd, changed);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DPICHANGED => {
            let suggested = std::ptr::read_unaligned(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                (suggested.right - suggested.left).max(1),
                (suggested.bottom - suggested.top).max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if let Some(st) = state_slot().as_mut() {
                ensure_window_layout(hwnd, st);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_SIZE => {
            if let Some(st) = state_slot().as_mut() {
                ensure_window_layout(hwnd, st);
            }
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            SetCapture(hwnd);
            mouse_client(hwnd, x, y, 0, wparam);
            0
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            mouse_client(hwnd, x, y, 1, wparam);
            0
        }
        WM_MOUSEWHEEL => {
            // WM_MOUSEWHEEL 的 lParam 是屏幕坐标；Windows 的正向滚轮
            // 表示向上，转换为与浏览器 deltaY 一致的“正值向下”行数。
            let mut point = POINT {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut point);
            let (lx, ly) = client_to_logical(hwnd, point.x, point.y);
            let wheel_delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
            let delta = -(wheel_delta as f32) / 120.0;
            let mut handled = false;
            if let Some(st) = state_slot().as_mut() {
                handled = st.app.wheel(lx, ly, delta);
                with_repaint(hwnd, handled);
            }
            if handled { 0 } else { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSELEAVE => {
            if let Some(st) = state_slot().as_mut() {
                let moved = flush_pending_move(st);
                let left = st.app.pointer_leave();
                with_repaint(hwnd, moved || left);
            }
            0
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            mouse_client(hwnd, x, y, 2, wparam);
            ReleaseCapture();
            0
        }
        WM_KEYDOWN => {
            key_event(hwnd, wparam as i32);
            0
        }
        WM_CHAR => {
            char_event(hwnd, wparam as u32);
            0
        }
        WM_TIMER => {
            if let Some(st) = state_slot().as_mut() {
                let mut changed = flush_pending_move(st);
                if st.app.tick(16.0) {
                    changed = true;
                }
                with_repaint(hwnd, changed);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 启动原生 Windows 窗口运行类型化 Flex 应用，返回进程退出码。
///
/// - `title(&State) -> String`：基础窗口标题（宿主自动追加当前渲染器标签）
/// - `background`：应用背景色（也用作窗口/CPU 回退底色）
/// - `State` / `update` / `view`：与 Web 端完全一致的 iced 风格应用逻辑
///
/// 默认使用 Direct3D 11 硬件呈现（离屏 MSAA 8×/4× resolve），D3D11 不可用
/// 或命令行传入 `--no-gpu` 时回退到 CPU `StretchDIBits`。
pub fn run_native<State, Message>(
    title: impl Fn(&State) -> String + 'static,
    background: Color,
    state: State,
    update: impl FnMut(&mut State, Message) + 'static,
    view: impl Fn(&State) -> Element<Message> + 'static,
    tick: fn(&mut State, f32) -> Option<Message>,
) -> i32
where
    State: 'static,
    Message: 'static,
{
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDPIAware();
        }
        let no_gpu = std::env::args().any(|a| a == "--no-gpu");

        // Register the embedded CJK vector font before building the UI so the
        // very first paint already shows Chinese labels. Demo 仅注册宋体。
        let _ = rustflash_render::fonts::register_font_swf("宋体", SONGTI_FONT_SWF);

        let hinst = GetModuleHandleW(null());
        let class_name = wide("RustFlexWindow");
        let startup_title = wide("Rust Flex");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            startup_title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1100,
            760,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        if hwnd.is_null() {
            return 1;
        }

        let (cw, ch) = client_size(hwnd);
        let (logical_width, logical_height, render_scale) = window_layout(hwnd);
        let mut host = AppHostImpl {
            app: Runtime::new(logical_width as usize, logical_height as usize, background, state, update, view),
            title: Box::new(title),
            tick,
        };
        host.app.resize(logical_width as usize, logical_height as usize, render_scale);
        let (gpu, renderer_label) = if no_gpu {
            (None, "CPU 回退（--no-gpu）".to_string())
        } else {
            match D3dRenderer::new(hwnd, cw as u32, ch as u32) {
                Ok(renderer) => (Some(renderer), "D3D11 GPU".to_string()),
                Err(_) => (None, "CPU 回退（D3D11 不可用）".to_string()),
            }
        };
        host.app.set_backend(if gpu.is_some() { RenderBackend::Gpu } else { RenderBackend::Cpu });
        let bg = CreateSolidBrush(colorref(background));
        let st = UiState {
            app: Box::new(host),
            bg,
            gpu,
            renderer_label,
            pending_move: None,
        };
        update_title(hwnd, &st);
        *state_slot() = Some(st);

        // Fill the desktop work area by default; resizing reflows the app.
        ShowWindow(hwnd, SW_SHOWMAXIMIZED);
        UpdateWindow(hwnd);
        // 动画时钟：约 60fps 投递 tick 消息（返回 None 时不重绘）。
        SetTimer(hwnd, 1, 16, std::ptr::null());

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if let Some(st) = state_slot().take() {
            DeleteObject(st.bg);
        }
        0
    }
}
