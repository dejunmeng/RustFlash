//! WebAssembly C-ABI 导出层：把类型化应用封装成 `rf_flex_*` 接口。
//!
//! 应用无需手写外部函数、帧缓冲、GPU scene 访问或字体注册，只需声明
//! `State` / `Message` / `update` / `view` 后调用 [`flex_wasm_app!`] 宏。

/// 为类型化 Flex 应用生成标准 wasm C-ABI（CPU RGBA、GPU `GpuScene`、点击、resize、字体注册）。
///
/// ```ignore
/// rustflash_flex::flex_wasm_app! {
///     state: HelloState,
///     message: Message,
///     initial: HelloState { count: 0 },
///     update: update,
///     view: view,
///     background: rgb(245, 247, 250),
///     default_size: (360, 220),
///     value: |state| state.count as i32,
///     tick: |_state, _dt| None,
/// }
/// ```
///
/// 导出符号：`rf_flex_init`、`rf_flex_resize`、`rf_flex_width/height`、
/// `rf_flex_ptr/len`、`rf_flex_click/value`、`rf_flex_pointer_*`、`rf_flex_wheel`、
/// `rf_flex_tick`（周期动画时钟）、`rf_flex_alloc/free`、`rf_flex_register_font`
/// 以及 `rf_flex_gpu_*` 场景访问接口。
#[macro_export]
macro_rules! flex_wasm_app {
    (
        state: $state:ty,
        message: $message:ty,
        initial: $initial:expr,
        update: $update:expr,
        view: $view:expr,
        background: $background:expr,
        default_size: ($default_w:expr, $default_h:expr),
        value: $value:expr,
        tick: $tick:expr $(,)?
    ) => {
        static mut __RF_APP: ::std::option::Option<$crate::typed_ui::Runtime<$state, $message>> =
            ::std::option::Option::None;

        #[allow(static_mut_refs, non_snake_case)]
        fn __rf_app_slot() -> &'static mut ::std::option::Option<$crate::typed_ui::Runtime<$state, $message>> {
            unsafe { &mut *::std::ptr::addr_of_mut!(__RF_APP) }
        }

        #[allow(non_snake_case)]
        fn __rf_app_value(state: &$state) -> i32 {
            let value: fn(&$state) -> i32 = $value;
            value(state)
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_init() -> i32 {
            let app: $crate::typed_ui::Runtime<$state, $message> = $crate::typed_ui::Runtime::new(
                $default_w, $default_h, $background, $initial, $update, $view,
            );
            *__rf_app_slot() = ::std::option::Option::Some(app);
            0
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_resize(width: i32, height: i32, scale: i32) -> i32 {
            let w = width.max(1) as usize;
            let h = height.max(1) as usize;
            let s = scale.max(1) as usize;
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.resize(w, h, s),
                ::std::option::Option::None => {
                    let mut app: $crate::typed_ui::Runtime<$state, $message> = $crate::typed_ui::Runtime::new(
                        w, h, $background, $initial, $update, $view,
                    );
                    app.resize(w, h, s);
                    *__rf_app_slot() = ::std::option::Option::Some(app);
                }
            }
            0
        }

        /// 周期性动画时钟：宿主（JS `requestAnimationFrame`）每帧调用。
        /// `$tick(state, dt_ms)` 可读取应用状态决定是否需要动画消息：
        /// 返回 `Some(msg)` 时投递消息并重绘（返回 1，宿主据此刷新画面），
        /// 返回 `None` 时跳过重建/重绘（返回 0），避免空闲页面每帧全量重绘。
        #[no_mangle]
        pub extern "C" fn rf_flex_tick(dt_ms: f32) -> i32 {
            let tick: fn(&mut $state, f32) -> ::std::option::Option<$message> = $tick;
            if let ::std::option::Option::Some(app) = __rf_app_slot().as_mut() {
                let mut changed = false;
                if let ::std::option::Option::Some(msg) = tick(app.state_mut(), dt_ms) {
                    app.send(msg);
                    changed = true;
                }
                if app.tick_caret(dt_ms) {
                    changed = true;
                }
                return changed as i32;
            }
            0
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_width() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.width() as i32,
                ::std::option::Option::None => ($default_w) as i32,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_height() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.height() as i32,
                ::std::option::Option::None => ($default_h) as i32,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.rgba().as_ptr(),
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_len() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.rgba().len(),
                ::std::option::Option::None => 0,
            }
        }

        /// Select the active renderer: 0=CPU, 1=GPU, 2=both. Hosts call this
        /// after renderer detection so normal updates do not build both outputs.
        #[no_mangle]
        pub extern "C" fn rf_flex_set_backend(backend: i32) {
            if let ::std::option::Option::Some(app) = __rf_app_slot().as_mut() {
                let backend = match backend {
                    0 => $crate::typed_ui::RenderBackend::Cpu,
                    1 => $crate::typed_ui::RenderBackend::Gpu,
                    2 => $crate::typed_ui::RenderBackend::Both,
                    _ => return,
                };
                app.set_backend(backend);
            }
        }

        /// 切换 CPU 后端的抗锯齿质量：1=抗锯齿（默认），0=快速无 AA。
        /// 宿主在指针拖动期间设为 0、抬起后恢复 1，可显著降低软件光栅成本。
        #[no_mangle]
        pub extern "C" fn rf_flex_set_antialias(enabled: i32) {
            if let ::std::option::Option::Some(app) = __rf_app_slot().as_mut() {
                app.set_cpu_antialias(enabled != 0);
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_frame_id() -> u64 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.frame_id(),
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_dirty_valid() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.dirty_rect().is_some() as i32,
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_dirty_x0() -> i32 {
            match __rf_app_slot().as_ref().and_then(|app| app.dirty_rect()) {
                ::std::option::Option::Some(r) => r.xmin,
                ::std::option::Option::None => 0,
            }
        }
        #[no_mangle]
        pub extern "C" fn rf_flex_dirty_y0() -> i32 {
            match __rf_app_slot().as_ref().and_then(|app| app.dirty_rect()) {
                ::std::option::Option::Some(r) => r.ymin,
                ::std::option::Option::None => 0,
            }
        }
        #[no_mangle]
        pub extern "C" fn rf_flex_dirty_x1() -> i32 {
            match __rf_app_slot().as_ref().and_then(|app| app.dirty_rect()) {
                ::std::option::Option::Some(r) => r.xmax,
                ::std::option::Option::None => 0,
            }
        }
        #[no_mangle]
        pub extern "C" fn rf_flex_dirty_y1() -> i32 {
            match __rf_app_slot().as_ref().and_then(|app| app.dirty_rect()) {
                ::std::option::Option::Some(r) => r.ymax,
                ::std::option::Option::None => 0,
            }
        }

        /// 在逻辑坐标 `(x, y)` 处点击，返回应用 `value` 回调的当前值。
        #[no_mangle]
        pub extern "C" fn rf_flex_click(x: f32, y: f32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => {
                    app.pointer_up(x, y);
                    __rf_app_value(app.state())
                }
                ::std::option::Option::None => 0,
            }
        }

        /// 带 Shift/Ctrl 修饰键的点击入口。
        #[no_mangle]
        pub extern "C" fn rf_flex_click_mod(x: f32, y: f32, shift: i32, ctrl: i32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => {
                    app.pointer_up_with_modifiers(x, y, shift != 0, ctrl != 0);
                    __rf_app_value(app.state())
                }
                ::std::option::Option::None => 0,
            }
        }

        /// 返回应用 `value` 回调对当前 state 计算的值（如点击计数）。
        #[no_mangle]
        pub extern "C" fn rf_flex_value() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => {
                    __rf_app_value(app.state())
                }
                ::std::option::Option::None => 0,
            }
        }

        /// 指针按下（返回是否开始拖动并产生变化）。
        #[no_mangle]
        pub extern "C" fn rf_flex_pointer_down(x: f32, y: f32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.pointer_down(x, y) as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 带 Shift/Ctrl 修饰键的指针按下入口。
        #[no_mangle]
        pub extern "C" fn rf_flex_pointer_down_mod(x: f32, y: f32, shift: i32, ctrl: i32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => {
                    app.pointer_down_with_modifiers(x, y, shift != 0, ctrl != 0) as i32
                }
                ::std::option::Option::None => 0,
            }
        }

        /// 指针移动（拖动或悬停状态返回是否更新）。
        #[no_mangle]
        pub extern "C" fn rf_flex_pointer_move(x: f32, y: f32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.pointer_move(x, y) as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 带 Shift/Ctrl 修饰键的指针移动入口。
        #[no_mangle]
        pub extern "C" fn rf_flex_pointer_move_mod(x: f32, y: f32, shift: i32, ctrl: i32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => {
                    app.pointer_move_with_modifiers(x, y, shift != 0, ctrl != 0) as i32
                }
                ::std::option::Option::None => 0,
            }
        }

        /// 指针离开视口，清除悬停高亮而不中断拖拽。
        #[no_mangle]
        pub extern "C" fn rf_flex_pointer_leave() -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.pointer_leave() as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 鼠标滚轮：`delta` 为滚轮行数，正值向下滚动；返回是否被控件消费。
        #[no_mangle]
        pub extern "C" fn rf_flex_wheel(x: f32, y: f32, delta: f32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.wheel(x, y, delta) as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 指针抬起（返回是否触发点击/结束拖动）。
        #[no_mangle]
        pub extern "C" fn rf_flex_pointer_up(x: f32, y: f32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.pointer_up(x, y) as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 带 Shift/Ctrl 修饰键的指针抬起入口。
        #[no_mangle]
        pub extern "C" fn rf_flex_pointer_up_mod(x: f32, y: f32, shift: i32, ctrl: i32) -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => {
                    app.pointer_up_with_modifiers(x, y, shift != 0, ctrl != 0) as i32
                }
                ::std::option::Option::None => 0,
            }
        }

        /// 是否有文本输入框获得焦点。
        #[no_mangle]
        pub extern "C" fn rf_flex_has_input_focus() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.focused_input().is_some() as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 当前焦点输入框是否多行（1 多行 / 0 单行或无焦点）。
        #[no_mangle]
        pub extern "C" fn rf_flex_focused_multiline() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.focused_multiline().unwrap_or(false) as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 当前焦点输入框文本（UTF-8）指针；无焦点返回空指针。
        #[no_mangle]
        pub extern "C" fn rf_flex_focused_text_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => match app.focused_text() {
                    ::std::option::Option::Some(t) => t.as_ptr(),
                    ::std::option::Option::None => ::std::ptr::null(),
                },
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        /// 当前焦点输入框文本 UTF-8 字节数。
        #[no_mangle]
        pub extern "C" fn rf_flex_focused_text_len() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.focused_text().map(|t| t.len()).unwrap_or(0),
                ::std::option::Option::None => 0,
            }
        }

        /// 光标位置（char 索引）。
        #[no_mangle]
        pub extern "C" fn rf_flex_focused_caret() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.focused_caret().map(|c| c as i32).unwrap_or(-1),
                ::std::option::Option::None => -1,
            }
        }

        /// 选区锚点（char 索引）。
        #[no_mangle]
        pub extern "C" fn rf_flex_focused_anchor() -> i32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.focused_selection().map(|(s, _e)| s as i32).unwrap_or(-1),
                ::std::option::Option::None => -1,
            }
        }

        /// 向焦点输入框插入 UTF-8 文本。
        #[no_mangle]
        pub extern "C" fn rf_flex_input_insert(ptr: *const u8, len: usize) -> i32 {
            if ptr.is_null() || len == 0 {
                return 0;
            }
            let bytes = unsafe { ::std::slice::from_raw_parts(ptr, len) };
            let text = ::std::string::String::from_utf8_lossy(bytes);
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.insert_text(&text) as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 同步焦点输入框全文（UTF-8）与选区（char 索引）。
        #[no_mangle]
        pub extern "C" fn rf_flex_set_input_text(
            ptr: *const u8,
            len: usize,
            caret: i32,
            anchor: i32,
        ) -> i32 {
            let text = if ptr.is_null() || len == 0 {
                ::std::string::String::new()
            } else {
                let bytes = unsafe { ::std::slice::from_raw_parts(ptr, len) };
                ::std::string::String::from_utf8_lossy(bytes).into_owned()
            };
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => {
                    app.set_focused_text(&text, caret.max(0) as usize, anchor.max(0) as usize) as i32
                }
                ::std::option::Option::None => 0,
            }
        }

        /// 处理编辑按键：0 Backspace 1 Delete 2 Left 3 Right 4 Up 5 Down 6 Home 7 End
        /// 8 Enter 9 Tab 10 Escape 11 SelectAll。
        #[no_mangle]
        pub extern "C" fn rf_flex_text_key(code: i32, shift: i32, ctrl: i32) -> i32 {
            let Some(key) = $crate::typed_ui::TextKey::from_code(code) else { return 0 };
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.text_key(key, shift != 0, ctrl != 0) as i32,
                ::std::option::Option::None => 0,
            }
        }

        /// 当前选中文本（UTF-8）指针；无选区返回空指针。
        #[no_mangle]
        pub extern "C" fn rf_flex_selection_ptr() -> *const u8 {
            static mut BUF: ::std::option::Option<::std::string::String> = ::std::option::Option::None;
            let sel = match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.selection_text(),
                ::std::option::Option::None => ::std::option::Option::None,
            };
            match sel {
                ::std::option::Option::Some(s) => {
                    unsafe {
                        let slot = &mut *::std::ptr::addr_of_mut!(BUF);
                        *slot = ::std::option::Option::Some(s);
                        slot.as_ref().unwrap().as_ptr()
                    }
                }
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        /// 当前选中文本 UTF-8 字节数。
        #[no_mangle]
        pub extern "C" fn rf_flex_selection_len() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.selection_text().map(|s| s.len()).unwrap_or(0),
                ::std::option::Option::None => 0,
            }
        }

        /// 剪切当前选中文本（返回是否变化）。
        #[no_mangle]
        pub extern "C" fn rf_flex_cut_selection() -> i32 {
            match __rf_app_slot().as_mut() {
                ::std::option::Option::Some(app) => app.cut_selection().is_some() as i32,
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_alloc(len: usize) -> *mut u8 {
            if len == 0 {
                return ::std::ptr::null_mut();
            }
            unsafe { ::std::alloc::alloc(::std::alloc::Layout::from_size_align_unchecked(len, 1)) }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_free(ptr: *mut u8, len: usize) {
            if ptr.is_null() || len == 0 {
                return;
            }
            unsafe {
                ::std::alloc::dealloc(ptr, ::std::alloc::Layout::from_size_align_unchecked(len, 1));
            }
        }

        /// 注册外部矢量字体 SWF（如 `华文仿宋.swf`），返回找到的轮廓字体数。
        #[no_mangle]
        pub extern "C" fn rf_flex_register_font(
            name_ptr: *const u8,
            name_len: usize,
            data_ptr: *const u8,
            data_len: usize,
        ) -> i32 {
            if data_ptr.is_null() || data_len == 0 {
                return -1;
            }
            let name = if name_ptr.is_null() || name_len == 0 {
                ::std::string::String::new()
            } else {
                let bytes = unsafe { ::std::slice::from_raw_parts(name_ptr, name_len) };
                ::std::string::String::from_utf8_lossy(bytes).into_owned()
            };
            let data = unsafe { ::std::slice::from_raw_parts(data_ptr, data_len) };
            let n = $crate::typed_ui::register_font_swf(&name, data);
            if n >= 0 {
                if let ::std::option::Option::Some(app) = __rf_app_slot().as_mut() {
                    app.repaint();
                }
            }
            n
        }

        // -------------------------------------------------------------------
        // GPU scene ABI (WebGL2 in FlexDemo.html; same command stream as the SWF player)
        // -------------------------------------------------------------------

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_scene_id() -> u32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().scene_id,
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_bg() -> u32 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().bg,
                ::std::option::Option::None => ($background).to_argb(),
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_vertices_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().vertices.as_ptr() as *const u8,
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_vertex_count() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().vertices.len(),
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_indices_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().indices.as_ptr() as *const u8,
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_index_count() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().indices.len(),
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_commands_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().commands.as_ptr() as *const u8,
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_command_count() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().commands.len(),
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_grad_count() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().grad_count,
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_grad_params_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().grad_params.as_ptr() as *const u8,
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_ramps_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().ramps.as_ptr() as *const u8,
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_bitmap_count() -> usize {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().bitmap_count,
                ::std::option::Option::None => 0,
            }
        }

        #[no_mangle]
        pub extern "C" fn rf_flex_gpu_bitmaps_ptr() -> *const u8 {
            match __rf_app_slot().as_ref() {
                ::std::option::Option::Some(app) => app.gpu().bitmaps.as_ptr() as *const u8,
                ::std::option::Option::None => ::std::ptr::null(),
            }
        }
    };
}
