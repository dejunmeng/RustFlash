#![allow(non_snake_case)]

fn main() {
    #[cfg(windows)]
    std::process::exit(__CRATE_NAME__::run_native());

    #[cfg(not(windows))]
    eprintln!("This example currently targets native Windows.");
}
