//! `web/flex_designer.html` 使用的 C-ABI wasm 导出（`rf_designer_*`）。
//!
//! 设计器会话、组件目录 JSON、状态 JSON、MXML 文本与预览 RGBA 帧全部保存在
//! wasm 线性内存的 `thread_local` 缓冲里；JS 侧通过指针 + 长度读取并立即拷贝。

use crate::catalog::catalog_json;
use crate::model::is_application_root;
use crate::preview::render_preview;
use crate::session::Designer;
use std::cell::{Cell, RefCell};

thread_local! {
    static DESIGNER: RefCell<Designer> = RefCell::new(Designer::new_demo());
    static CATALOG_BUF: RefCell<String> = RefCell::new(String::new());
    static STATE_BUF: RefCell<String> = RefCell::new(String::new());
    static MXML_BUF: RefCell<String> = RefCell::new(String::new());
    static RUST_BUF: RefCell<String> = RefCell::new(String::new());
    static INPUT_BUF: RefCell<Vec<u8>> = RefCell::new(vec![0; 4096]);
    static FRAME_BUF: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    static FRAME_W: Cell<u32> = Cell::new(0);
    static FRAME_H: Cell<u32> = Cell::new(0);
}

unsafe fn raw_bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, len)
    }
}

unsafe fn raw_str<'a>(ptr: *const u8, len: usize) -> Result<&'a str, String> {
    std::str::from_utf8(raw_bytes(ptr, len)).map_err(|_| "Input is not valid UTF-8".to_string())
}

/// 预分配输入缓冲区并返回指针，JS 把 UTF-8 字符串写到这里供后续调用读取。
#[no_mangle]
pub extern "C" fn rf_designer_input_reserve(len: usize) -> *mut u8 {
    INPUT_BUF.with(|b| {
        let mut v = b.borrow_mut();
        if v.len() < len {
            v.resize(len, 0);
        }
        v.as_mut_ptr()
    })
}

/// JS 直接读当前文档宽高后自行决定是否重绘；此调用只返回缓冲区指针。
#[no_mangle]
pub extern "C" fn rf_designer_catalog_build() -> *const u8 {
    CATALOG_BUF.with(|b| {
        let mut s = b.borrow_mut();
        *s = catalog_json();
        s.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn rf_designer_catalog_len() -> usize {
    CATALOG_BUF.with(|b| b.borrow().len())
}

#[no_mangle]
pub extern "C" fn rf_designer_state_build() -> *const u8 {
    STATE_BUF.with(|b| {
        let mut s = b.borrow_mut();
        *s = DESIGNER.with(|d| d.borrow().state_json());
        s.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn rf_designer_state_len() -> usize {
    STATE_BUF.with(|b| b.borrow().len())
}

#[no_mangle]
pub extern "C" fn rf_designer_mxml_build() -> *const u8 {
    MXML_BUF.with(|b| {
        let mut s = b.borrow_mut();
        *s = DESIGNER.with(|d| d.borrow().mxml());
        s.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn rf_designer_mxml_len() -> usize {
    MXML_BUF.with(|b| b.borrow().len())
}

/// 由当前设计文档的 MXML 生成 typed_ui Rust 源码骨架。
#[no_mangle]
pub extern "C" fn rf_designer_rust_build() -> *const u8 {
    RUST_BUF.with(|b| {
        let mut s = b.borrow_mut();
        let (mxml, root_tag) = DESIGNER.with(|d| {
            let designer = d.borrow();
            (designer.mxml(), designer.doc.root_tag.clone())
        });
        let application_root = is_application_root(&root_tag);
        let options = rust_mxmlc::GenerateOptions {
            layout: rust_mxmlc::LayoutStrategy::Pixel,
            source_name: Some("Application.mxml".into()),
            include_warnings: true,
            // Non-Application roots are components and reuse the host application's types.
            component_state: if application_root {
                None
            } else {
                Some("crate::app::State".into())
            },
            component_message: if application_root {
                None
            } else {
                Some("crate::app::Message".into())
            },
        };
        *s = match rust_mxmlc::generate_from_mxml(&mxml, &options) {
            Ok(code) => code,
            Err(e) => format!("// rust-mxmlc generation failed: {e}\n"),
        };
        s.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn rf_designer_rust_len() -> usize {
    RUST_BUF.with(|b| b.borrow().len())
}

/// 重新渲染舞台预览帧（纯组件 + 网格），返回 1。
#[no_mangle]
pub extern "C" fn rf_designer_render() -> i32 {
    let frame = DESIGNER.with(|d| render_preview(&d.borrow().doc));
    FRAME_W.with(|w| w.set(frame.width));
    FRAME_H.with(|h| h.set(frame.height));
    FRAME_BUF.with(|b| {
        *b.borrow_mut() = frame.rgba;
    });
    1
}

#[no_mangle]
pub extern "C" fn rf_designer_frame_ptr() -> *const u8 {
    FRAME_BUF.with(|b| b.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn rf_designer_frame_len() -> usize {
    FRAME_BUF.with(|b| b.borrow().len())
}

#[no_mangle]
pub extern "C" fn rf_designer_frame_width() -> u32 {
    FRAME_W.with(|w| w.get())
}

#[no_mangle]
pub extern "C" fn rf_designer_frame_height() -> u32 {
    FRAME_H.with(|h| h.get())
}

#[no_mangle]
pub extern "C" fn rf_designer_new() -> i32 {
    DESIGNER.with(|d| d.borrow_mut().reset_demo());
    1
}

#[no_mangle]
pub extern "C" fn rf_designer_new_empty() -> i32 {
    DESIGNER.with(|d| d.borrow_mut().reset_empty());
    1
}

#[no_mangle]
pub extern "C" fn rf_designer_select(index: i32) -> i32 {
    DESIGNER.with(|d| {
        let changed = d.borrow_mut().select(if index < 0 { None } else { Some(index) });
        i32::from(changed)
    })
}

#[no_mangle]
pub extern "C" fn rf_designer_add_component(
    tag_ptr: *const u8,
    tag_len: usize,
    stage_x: f32,
    stage_y: f32,
) -> i32 {
    let Ok(tag) = (unsafe { raw_str(tag_ptr, tag_len) }) else {
        return 0;
    };
    DESIGNER.with(|d| i32::from(d.borrow_mut().add_component(tag, stage_x, stage_y)))
}

#[no_mangle]
pub extern "C" fn rf_designer_delete() -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().delete_selected()))
}

#[no_mangle]
pub extern "C" fn rf_designer_duplicate() -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().duplicate_selected()))
}

#[no_mangle]
pub extern "C" fn rf_designer_nudge(dx: f32, dy: f32) -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().nudge(dx, dy)))
}

#[no_mangle]
pub extern "C" fn rf_designer_undo() -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().undo()))
}

#[no_mangle]
pub extern "C" fn rf_designer_redo() -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().redo()))
}

#[no_mangle]
pub extern "C" fn rf_designer_set_property(
    key_ptr: *const u8,
    key_len: usize,
    val_ptr: *const u8,
    val_len: usize,
) -> i32 {
    let Ok(key) = (unsafe { raw_str(key_ptr, key_len) }) else {
        return 0;
    };
    let Ok(val) = (unsafe { raw_str(val_ptr, val_len) }) else {
        return 0;
    };
    DESIGNER.with(|d| i32::from(d.borrow_mut().set_property(key, val)))
}

#[no_mangle]
pub extern "C" fn rf_designer_set_doc_property(
    key_ptr: *const u8,
    key_len: usize,
    val_ptr: *const u8,
    val_len: usize,
) -> i32 {
    let Ok(key) = (unsafe { raw_str(key_ptr, key_len) }) else {
        return 0;
    };
    let Ok(val) = (unsafe { raw_str(val_ptr, val_len) }) else {
        return 0;
    };
    DESIGNER.with(|d| i32::from(d.borrow_mut().set_doc_property(key, val)))
}

#[no_mangle]
pub extern "C" fn rf_designer_apply_mxml(ptr: *const u8, len: usize) -> i32 {
    let Ok(src) = (unsafe { raw_str(ptr, len) }) else {
        return 0;
    };
    DESIGNER.with(|d| i32::from(d.borrow_mut().apply_mxml(src)))
}

#[no_mangle]
pub extern "C" fn rf_designer_clear_error() -> i32 {
    DESIGNER.with(|d| d.borrow_mut().clear_error());
    1
}

#[no_mangle]
pub extern "C" fn rf_designer_pointer_down(x: f32, y: f32) -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().pointer_down(x, y)))
}

#[no_mangle]
pub extern "C" fn rf_designer_pointer_move(x: f32, y: f32) -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().pointer_move(x, y)))
}

#[no_mangle]
pub extern "C" fn rf_designer_pointer_up(x: f32, y: f32) -> i32 {
    DESIGNER.with(|d| i32::from(d.borrow_mut().pointer_up(x, y)))
}

/// 拖放组件：坐标是舞台坐标，组件居中于落点（与 `rf_designer_add_component` 相同）。
#[no_mangle]
pub extern "C" fn rf_designer_drop_component(
    tag_ptr: *const u8,
    tag_len: usize,
    stage_x: f32,
    stage_y: f32,
) -> i32 {
    let Ok(tag) = (unsafe { raw_str(tag_ptr, tag_len) }) else {
        return 0;
    };
    DESIGNER.with(|d| i32::from(d.borrow_mut().drop_component(tag, stage_x, stage_y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_smoke() {
        rf_designer_new();
        let ptr = rf_designer_catalog_build();
        let len = rf_designer_catalog_len();
        assert!(len > 100);
        let cat = unsafe { raw_str(ptr, len) }.unwrap();
        assert!(cat.contains("flexlib:CanvasButton"));
        let ptr = rf_designer_state_build();
        let len = rf_designer_state_len();
        let state = unsafe { raw_str(ptr, len) }.unwrap();
        assert!(state.contains("\"widgets\""));
        let ptr = rf_designer_mxml_build();
        let len = rf_designer_mxml_len();
        let mxml = unsafe { raw_str(ptr, len) }.unwrap();
        assert!(mxml.contains("<mx:Application"));
        let ptr = rf_designer_rust_build();
        let len = rf_designer_rust_len();
        let rust = unsafe { raw_str(ptr, len) }.unwrap();
        assert!(rust.contains("use rustflash_flex::typed_ui::*;"));
        assert!(rust.contains("pub fn view("));
        assert!(rust.contains("CanvasButton"));
        assert_eq!(rf_designer_render(), 1);
        assert!(rf_designer_frame_len() > 0);
        assert_eq!(rf_designer_frame_width(), 800);
        assert_eq!(rf_designer_frame_height(), 600);
        // 输入缓冲 + 属性编辑
        let buf = rf_designer_input_reserve(16);
        let src = b"label";
        unsafe {
            std::ptr::copy_nonoverlapping(src.as_ptr(), buf, src.len());
            std::ptr::copy_nonoverlapping(b"Hello".as_ptr(), buf.add(src.len()), 5);
        }
        // 选中 demo 的 canvasButton1 再改名
        let state = unsafe { raw_str(rf_designer_state_build(), rf_designer_state_len()) }.unwrap();
        assert!(state.contains("canvasButton1"));
        let _ = rf_designer_select(1);
        let ok = rf_designer_set_property(buf, src.len(), unsafe { buf.add(src.len()) }, 5);
        assert_eq!(ok, 1);
    }

    #[test]
    fn non_application_root_generates_component_view() {
        let mxml = r##"<mx:Panel xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200" title="Settings">
  <mx:Button id="ok" x="20" y="30" width="100" height="30" label="OK"/>
</mx:Panel>"##;
        let bytes = mxml.as_bytes();
        let buf = rf_designer_input_reserve(bytes.len());
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        }
        assert_eq!(rf_designer_apply_mxml(bytes.as_ptr(), bytes.len()), 1);
        let ptr = rf_designer_rust_build();
        let len = rf_designer_rust_len();
        let rust = unsafe { raw_str(ptr, len) }.unwrap();
        assert!(rust.contains("use crate::app::State;"), "rust: {rust}");
        assert!(rust.contains("use crate::app::Message;"), "rust: {rust}");
        assert!(rust.contains("pub fn view"), "rust: {rust}");
        assert!(!rust.contains("pub struct State"), "rust: {rust}");
    }

    #[test]
    fn rust_tab_includes_mx_rust_blocks() {
        let mxml = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Rust><![CDATA[
    pub fn on_click(state: &mut State) { state.count += 1.0; }
  ]]></mx:Rust>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Label id="lbl" x="12" y="12" width="120" height="24" text="Count: {count}"/>
    <mx:Button id="btn" x="12" y="44" width="100" height="30" label="+1" click="on_click"/>
  </mx:Canvas>
</mx:Application>"##;
        let bytes = mxml.as_bytes();
        let buf = rf_designer_input_reserve(bytes.len());
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        }
        assert_eq!(rf_designer_apply_mxml(bytes.as_ptr(), bytes.len()), 1);
        let ptr = rf_designer_rust_build();
        let len = rf_designer_rust_len();
        let rust = unsafe { raw_str(ptr, len) }.unwrap();
        assert!(rust.contains("pub count: f64"), "rust: {rust}");
        assert!(rust.contains("pub fn on_click(state: &mut State)"), "rust: {rust}");
        assert!(rust.contains("state.count += 1.0;"), "rust: {rust}");
        assert!(rust.contains("Message::OnClick => on_click(state)"), "rust: {rust}");
    }
}
