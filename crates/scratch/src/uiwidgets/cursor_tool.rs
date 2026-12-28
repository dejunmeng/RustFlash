//! `uiwidgets/CursorTool.as` 的 Rust 移植：工具光标管理（静态全局状态）。
//!
//! 原版通过 `Resources.createBmp("xxxCursor")` 获取位图并用 `flash.ui.Mouse`
//! 隐藏系统光标、在 `app.stage` 上移动位图。资源缺失时用 24×24 占位尺寸
//! （记录资源名与透明位图），所有状态放在 `thread_local!` 中避免 wasm 非 Sync
//! 问题。`init(Scratch)` 的 Scratch 参数泛型化，不引入顶层 UI 依赖。

use std::cell::RefCell;

use crate::flash::BitmapData;

/// 工具名与资源名映射（`setTool` switch）。
pub fn cursor_resource_for_tool(tool: &str) -> Option<&'static str> {
    match tool {
        "copy" => Some("copyCursor"),
        "cut" => Some("cutCursor"),
        "grow" => Some("growCursor"),
        "shrink" => Some("shrinkCursor"),
        "help" => Some("helpCursor"),
        "draw" => Some("pencilCursor"),
        _ => None,
    }
}

/// 无资源文件的占位位图尺寸。
pub const PLACEHOLDER_CURSOR_SIZE: f64 = 24.0;

#[derive(Clone, Debug)]
pub struct ToolCursor {
    pub resource: String,
    pub bitmap_data: Option<BitmapData>,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub attached: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CursorToolData {
    pub tool: Option<String>,
    pub last_tool: Option<String>,
    pub app_attached: bool,
    pub listeners_attached: bool,
    pub current_cursor: Option<ToolCursor>,
    pub offset_x: i32,
    pub offset_y: i32,
    pub mouse_hidden: bool,
    pub app_mouse_x: f64,
    pub app_mouse_y: f64,
    pub resource_sizes: Vec<(String, f64, f64)>,
}

impl CursorToolData {
    fn resource_size(&self, name: &str) -> (f64, f64) {
        self.resource_sizes
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, w, h)| (*w, *h))
            .unwrap_or((PLACEHOLDER_CURSOR_SIZE, PLACEHOLDER_CURSOR_SIZE))
    }
}

thread_local! {
    static STATE: RefCell<CursorToolData> = RefCell::new(CursorToolData::default());
}

/// 对应 `uiwidgets.CursorTool` 静态方法集合。
pub struct CursorTool;

impl CursorTool {
    /// 测试用：重置全部静态状态。
    pub fn reset() {
        STATE.with(|s| *s.borrow_mut() = CursorToolData::default());
    }

    /// 测试用：覆盖某个光标资源的占位尺寸。
    pub fn set_resource_size(name: &str, width: f64, height: f64) {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if let Some(e) = st.resource_sizes.iter_mut().find(|(n, _, _)| n == name) {
                e.1 = width;
                e.2 = height;
            } else {
                st.resource_sizes
                    .push((name.to_string(), width, height));
            }
        });
    }

    pub fn tool() -> Option<String> {
        STATE.with(|s| s.borrow().tool.clone())
    }

    pub fn last_tool() -> Option<String> {
        STATE.with(|s| s.borrow().last_tool.clone())
    }

    pub fn current_cursor() -> Option<ToolCursor> {
        STATE.with(|s| s.borrow().current_cursor.clone())
    }

    pub fn offset_x() -> i32 {
        STATE.with(|s| s.borrow().offset_x)
    }
    pub fn offset_y() -> i32 {
        STATE.with(|s| s.borrow().offset_y)
    }

    pub fn mouse_hidden() -> bool {
        STATE.with(|s| s.borrow().mouse_hidden)
    }

    pub fn app_attached() -> bool {
        STATE.with(|s| s.borrow().app_attached)
    }

    pub fn listeners_attached() -> bool {
        STATE.with(|s| s.borrow().listeners_attached)
    }

    fn hide_cursor_locked(st: &mut CursorToolData) {
        if let Some(c) = st.current_cursor.as_mut() {
            if c.attached {
                c.attached = false;
            }
        }
        st.current_cursor = None;
        // Mouse.show()
        st.mouse_hidden = false;
    }

    /// 对应 `hideCursor()`。
    pub fn hide_cursor() {
        STATE.with(|s| Self::hide_cursor_locked(&mut s.borrow_mut()));
    }

    fn show_cursor_locked(st: &mut CursorToolData, resource: &str, ox: i32, oy: i32) {
        let (w, h) = st.resource_size(resource);
        // showCursor(param1, param2=999, param3=999):
        // offset = param <= bitmap.width ? param : bitmap.width / 2
        let offset_x = if (ox as f64) <= w { ox } else { (w / 2.0) as i32 };
        let offset_y = if (oy as f64) <= h { oy } else { (h / 2.0) as i32 };
        let bmp = BitmapData::new(w as u32, h as u32);
        st.current_cursor = Some(ToolCursor {
            resource: resource.to_string(),
            bitmap_data: Some(bmp),
            width: w,
            height: h,
            x: st.app_mouse_x - offset_x as f64,
            y: st.app_mouse_y - offset_y as f64,
            attached: st.app_attached,
        });
        st.offset_x = offset_x;
        st.offset_y = offset_y;
        // Mouse.hide()
        st.mouse_hidden = true;
    }

    /// 对应 `setTool(param1:String)`（`None` 对应 AS3 null）。
    pub fn set_tool(param: Option<&str>) {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            Self::hide_cursor_locked(&mut st);
            st.last_tool = st.tool.clone();
            st.tool = param.map(|p| p.to_string());
            if param.is_none() {
                return;
            }
            let p = param.unwrap();
            if let Some(resource) = cursor_resource_for_tool(p) {
                Self::show_cursor_locked(&mut st, resource, 999, 999);
            } else {
                st.tool = None;
            }
            // mouseMove(null)：用保存的 app 鼠标位置更新光标
            let mx = st.app_mouse_x;
            let my = st.app_mouse_y;
            let ox = st.offset_x as f64;
            let oy = st.offset_y as f64;
            if st.current_cursor.is_some() {
                st.mouse_hidden = true;
                if let Some(c) = st.current_cursor.as_mut() {
                    c.x = mx - ox;
                    c.y = my - oy;
                }
            }
        });
    }

    /// 对应 `init(app)`：记录 app 并注册 stage 的 MOUSE_MOVE/MOUSE_LEAVE 监听。
    pub fn init<T: ?Sized>(_app: &T) {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.app_attached = true;
            st.listeners_attached = true;
            if let Some(c) = st.current_cursor.as_mut() {
                c.attached = true;
            }
        });
    }

    /// 对应 `mouseMove(event)`：更新光标位置（`app.mouseX/Y`）。
    pub fn mouse_move(mouse_x: f64, mouse_y: f64) {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.app_mouse_x = mouse_x;
            st.app_mouse_y = mouse_y;
            if st.current_cursor.is_some() {
                st.mouse_hidden = true;
                let ox = st.offset_x as f64;
                let oy = st.offset_y as f64;
                if let Some(c) = st.current_cursor.as_mut() {
                    c.x = mouse_x - ox;
                    c.y = mouse_y - oy;
                }
            }
        });
    }

    /// 对应 `mouseLeave(event)`：重新显示系统光标。
    pub fn mouse_leave() {
        STATE.with(|s| {
            s.borrow_mut().mouse_hidden = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 全局状态测试串行化：Rust 测试线程各自有 thread_local，互不干扰。
    #[test]
    fn set_tool_mapping_offsets_move_and_leave() {
        CursorTool::reset();
        CursorTool::set_resource_size("pencilCursor", 16.0, 16.0);
        assert_eq!(cursor_resource_for_tool("draw"), Some("pencilCursor"));
        assert_eq!(cursor_resource_for_tool("nope"), None);
        let dummy = 1u32;
        CursorTool::init(&dummy);
        assert!(CursorTool::app_attached());
        assert!(CursorTool::listeners_attached());
        CursorTool::mouse_move(100.0, 50.0);

        CursorTool::set_tool(Some("draw"));
        assert_eq!(CursorTool::tool().as_deref(), Some("draw"));
        assert_eq!(CursorTool::last_tool(), None);
        assert!(CursorTool::mouse_hidden());
        let cur = CursorTool::current_cursor().unwrap();
        assert_eq!(cur.resource, "pencilCursor");
        assert_eq!((cur.width, cur.height), (16.0, 16.0));
        assert_eq!((CursorTool::offset_x(), CursorTool::offset_y()), (8, 8));
        assert!(cur.bitmap_data.is_some());
        // showCursor 后 mouseMove(null) 已按 app 鼠标定位：100-8, 50-8
        assert_eq!((cur.x, cur.y), (92.0, 42.0));
        assert!(cur.attached);

        CursorTool::mouse_move(30.0, 40.0);
        let cur = CursorTool::current_cursor().unwrap();
        assert_eq!((cur.x, cur.y), (22.0, 32.0));

        // 切换 tool：lastTool 更新，旧光标移除
        CursorTool::set_tool(Some("copy"));
        assert_eq!(CursorTool::tool().as_deref(), Some("copy"));
        assert_eq!(CursorTool::last_tool().as_deref(), Some("draw"));
        let cur = CursorTool::current_cursor().unwrap();
        assert_eq!(cur.resource, "copyCursor");
        // 占位 24x24 -> offset 12
        assert_eq!((CursorTool::offset_x(), CursorTool::offset_y()), (12, 12));
        assert_eq!((cur.x, cur.y), (18.0, 28.0));

        // 未知工具：tool=null，无当前光标，鼠标显示
        CursorTool::set_tool(Some("bogus"));
        assert_eq!(CursorTool::tool(), None);
        assert_eq!(CursorTool::last_tool().as_deref(), Some("copy"));
        assert!(CursorTool::current_cursor().is_none());
        assert!(!CursorTool::mouse_hidden());

        // null 工具
        CursorTool::set_tool(Some("help"));
        CursorTool::set_tool(None);
        assert_eq!(CursorTool::tool(), None);
        assert_eq!(CursorTool::last_tool().as_deref(), Some("help"));
        assert!(CursorTool::current_cursor().is_none());
        assert!(!CursorTool::mouse_hidden());

        // 明文指定偏移（<= 位图尺寸时使用指定值）
        CursorTool::set_tool(Some("grow"));
        let cur = CursorTool::current_cursor().unwrap();
        assert_eq!(cur.resource, "growCursor");
        // mouseLeave
        CursorTool::mouse_leave();
        assert!(!CursorTool::mouse_hidden());
        assert!(CursorTool::current_cursor().is_some());
    }
}
