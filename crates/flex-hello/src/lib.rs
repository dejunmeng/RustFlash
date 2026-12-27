//! Minimal Rust Flex HelloWorld application (typed declarative API).
//!
//! Only application logic lives here: state, message, update and view.
//! The base library (`rustflash_flex::typed_ui`) provides `Program`/`Runtime`,
//! the wasm `rf_flex_*` ABI, CPU/GPU painting and the native Windows shell.

use rustflash_flex::typed_ui::{button, column, rgb, text, Align, Element, Length};

#[derive(Clone, Copy, Debug, Default)]
struct HelloState {
    count: usize,
}

#[derive(Clone, Copy, Debug)]
enum Message {
    Increment,
    /// 宿主动画时钟（本应用无动画，忽略）。
    Tick,
}

fn update(state: &mut HelloState, message: Message) {
    match message {
        Message::Increment => state.count += 1,
        Message::Tick => {}
    }
}

fn view(state: &HelloState) -> Element<Message> {
    let bg = rgb(245, 247, 250);
    column![
        text("Hello World")
            .font_size(24.0)
            .height(36.0)
            .width(Length::Fill)
            .max_width(360.0),
        button(format!("点击计数: {}", state.count))
            .font_size(14.0)
            .height(34.0)
            .width(Length::Fill)
            .max_width(260.0)
            .on_press(Message::Increment),
        text(format!("点击次数: {}", state.count))
            .font_size(13.0)
            .height(24.0)
            .width(Length::Fill)
            .max_width(320.0),
    ]
    .padding(24.0)
    .spacing(6.0)
    .align_x(Align::Center)
    .align_y(Align::Center)
    .width(Length::Fill)
    .height(Length::Fill)
    .background(bg)
}

/// 原生 Windows 入口：交给基础类库的窗口/D3D11 宿主运行本应用。
#[cfg(windows)]
pub fn run_native() -> i32 {
    rustflash_flex::typed_ui::native::run_native(
        |state| format!("Rust Flexlib HelloWorld — 点击计数 {} 次", state.count),
        rgb(245, 247, 250),
        HelloState::default(),
        update,
        view,
        |_state, _dt| None,
    )
}

#[cfg(target_arch = "wasm32")]
rustflash_flex::flex_wasm_app! {
    state: HelloState,
    message: Message,
    initial: HelloState { count: 0 },
    update: update,
    view: view,
    background: rgb(245, 247, 250),
    default_size: (360, 220),
    value: |state| state.count as i32,
    tick: |_state, _dt| None,
}
