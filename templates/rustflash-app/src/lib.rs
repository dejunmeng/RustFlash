#![allow(non_snake_case)]

pub mod app;

#[cfg(windows)]
pub fn run_native() -> i32 {
    rustflash_flex::typed_ui::native::run_native(
        |_| "__APP_NAME__".to_string(),
        rustflash_flex::typed_ui::rgb(247, 249, 252),
        app::State::default(),
        app::update,
        app::view,
        |_, _| None,
    )
}

#[cfg(target_arch = "wasm32")]
rustflash_flex::flex_wasm_app! {
    state: app::State,
    message: app::Message,
    initial: app::State::default(),
    update: app::update,
    view: app::view,
    background: rustflash_flex::typed_ui::rgb(247, 249, 252),
    default_size: (800, 600),
    value: |_| 0,
    tick: |_, _| None,
}
