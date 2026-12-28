# RustFlash

> [中文版本](README.zh.md)

RustFlash is an experimental SWF player, AVM runtime, and WebAssembly front end written in Rust. It also includes a Rust-native Flex/MX component implementation.

The project does not require the Adobe Flash Player plugin and does not use `wasm-bindgen`: Rust exposes a native C ABI, and the browser loads the module through `WebAssembly.instantiate()`. The front end provides both Canvas2D CPU rendering and WebGL2 GPU rendering.

> **Status:** This project is still under development and is not a fully compatible replacement for Adobe Flash Player. Some SWFs, ActionScript APIs, fonts, audio formats, and browser APIs may behave differently from the official player.

## Features

- SWF parsing, timelines, display lists, and scene construction.
- AVM1 and AVM2/ABC runtime code.
- CPU rasterization, dirty-rectangle updates, and WebGL2 scene rendering.
- Graphics, gradients, bitmaps, blend modes, and display filters.
- Text, EditText, keyboard input, IME, and clipboard bridge support.
- External SWF font registration and name-based fallback.
- PCM, MP3, streaming audio, and Web Audio playback.
- Loaders, image codecs, and AVM2-related runtime modules.
- Rust-native Flex/MX, an iced-style declarative UI, Flexlib demos, and Tweener.
- Scratch 2.0 runtime, block editor, project I/O, and browser WASM demos.

## Screenshots

### SWF player

Bundled SWF animation rendered by the RustFlash web player:

| `c_speedy.swf` — high-speed 30 fps animation |
| --- |
| ![RustFlash playing c_speedy.swf](assets/screenshots/speedy.png) |

### Flex demos

The Rust-native Flex/MX implementation and Flexlib examples:

| Flex HelloWorld | Flexlib MDI windows | Flexlib AdvancedDataGrid |
| --- | --- | --- |
| ![Rust Flex HelloWorld](assets/screenshots/flex-hello.png) | ![Flexlib MDI demo](assets/screenshots/flexlib-mdi.png) | ![Flexlib AdvancedDataGrid demo](assets/screenshots/flexlib-datagrid.png) |

### Scratch 2.0 runtime and editor

The Scratch crate includes a Rust/WASM stage player and a block-based script editor, with bundled `.sb` and `.sb2` projects:

| Scratch stage player — Pong | Scratch script editor — Pong |
| --- | --- |
| ![RustFlash Scratch stage player](assets/screenshots/scratch.png) | ![RustFlash Scratch script editor](assets/screenshots/scratch-editor.png) |

## Quick start

The repository already includes static pages, sample SWFs, font assets, and prebuilt WASM files under `web/`, so you can try the project without installing Rust.

Serving the files over HTTP is recommended instead of opening the HTML files directly:

```bash
python -m http.server 8000 --directory web
```

On Windows, if `python` is not available, use:

```powershell
py -m http.server 8000 --directory web
```

Then open:

- `http://localhost:8000/` — SWF player.
- `http://localhost:8000/FlexDemo.html` — Flex HelloWorld example.
- `http://localhost:8000/FlexDemos.html` — Flexlib demo browser.
- `http://localhost:8000/scratch.html` — Scratch 2.0 stage player.
- `http://localhost:8000/editor.html` — Scratch script editor.

You can also use a static server such as VS Code Live Server. The `file://` embedded assets provide an offline fallback, but HTTP is more reliable for loading WASM, samples, and fonts.

### SWF player controls

- Choose a bundled sample from the **Samples** menu, or click **Open file…** / drag a `.swf` file onto the page.
- `Space`: play/pause.
- `→`: advance one frame.
- `R`: restart playback.
- Mouse clicking, dragging, scrolling, text editing, IME, and the Trace log panel are supported.
- Antialiasing and four scale modes are available: Show All, No Border, Exact Fit, and No Scale.
- Browsers may block automatic audio playback; click the page or press a key to unlock audio.

Common URL parameters:

| Parameter | Purpose |
| --- | --- |
| `?sample=c_test.swf` | Load a bundled sample at startup |
| `?gpu=0` | Force CPU Canvas2D rendering |
| `?gpu=1` | Force an attempt to use WebGL2 rendering |
| `?aa=0` | Disable antialiasing by default |
| `?scale=0` through `?scale=3` | Set the initial scale mode |

Flex pages support `?no-gpu` to force CPU rendering; `FlexDemos.html?sample=0` selects the initial demo page.

## Development requirements

- Stable Rust (the project uses the Rust 2021 edition).
- For WebAssembly builds, install the `wasm32-unknown-unknown` target:

  ```bash
  rustup target add wasm32-unknown-unknown
  ```

- A browser with WebAssembly support. WebGL2 is needed for the GPU path; otherwise the front end falls back to Canvas2D.

## Build and test

### Native workspace

Run these commands from the repository root:

```bash
cargo build --workspace
cargo test --workspace
```

You can run tests for an individual crate:

```bash
cargo test -p rustflash-render
cargo test -p rustflash-avm2
cargo test -p rustflash-flex
```

Some tests marked `ignored` require external corpora or Legacy assets and are not run by default.

Flex command-line examples:

```bash
cargo run -p rustflash-flex --example hello_world
cargo run -p rustflash-flex --example hello_world -- --clicks 5 --out target/hello_world.ppm
cargo run -p rustflash-flex --example tweener_demo
```

### Rebuilding the SWF player WASM

The following is a Windows PowerShell example. On Git Bash, Linux, and macOS, replace `Copy-Item` with `cp`:

```powershell
cargo build --release -p rustflash-player --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_player.wasm web\rustflash.wasm
```

### Rebuilding Flex WASM

```powershell
cargo build --release -p rustflash-flex-hello --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_hello.wasm web\flex_hello.wasm

cargo build --release -p rustflash-flex-demos --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_demos.wasm web\flex_demos.wasm
```

After changing Rust sources, rebuild and replace the corresponding `web/*.wasm` files so the front end uses the new build.

## Repository structure

```text
.
├── Cargo.toml                 # Cargo workspace and root façade crate
├── src/lib.rs                 # Re-exports workspace crates
├── crates/
│   ├── render/                # SWF parsing, display lists, CPU/GPU rendering, fonts, and sound
│   ├── avm1/                  # AVM1 runtime
│   ├── avm2/                  # AVM2/ABC runtime and related codec modules
│   ├── player/                # Player orchestration and rf_* WebAssembly C ABI
│   ├── flex/                  # Rust-native Flex/MX, Flexlib, Tweener, and more
│   ├── flex-hello/            # Flex HelloWorld WASM example
│   └── flex-demos/            # Flexlib Demos WASM example
├── web/
│   ├── index.html             # SWF player page
│   ├── app.js                 # Player front end, rendering, input, and audio bridge
│   ├── FlexDemo.html          # Flex HelloWorld page
│   ├── FlexDemos.html         # Flexlib Demos page
│   ├── samples/               # Bundled SWF samples
│   ├── fonts/                 # External font SWF assets
│   └── *.wasm                 # Prebuilt WebAssembly artifacts
├── assets/                    # Other assets
├── licenses/                  # Upstream third-party license texts
├── LICENSE                    # MIT / Apache-2.0 dual license
├── THIRD_PARTY_NOTICES.md     # Third-party copyright and license notices
└── .gitignore                 # Ignores build artifacts and external reference directories
```

`.gitignore` excludes `/Legacy/`, `/tools/`, and `/.tools/`. These external reference directories are not part of this repository's source code.

## Compatibility notes

- This is a clean-room Rust implementation, not a wrapper around Adobe Flash Player binaries.
- AVM1/AVM2, Stage3D/AGAL, fonts, loaders, and media formats are continuously developed modules. Complete playback of every historical SWF is not guaranteed.
- The current nested loader path does not support AVM1 child SWF content and primarily targets AVM2 content.
- External fonts must be SWF resources containing usable vector outlines. Browser autoplay policies can affect audio playback.
- Use the bundled examples, unit tests, and actual runtime behavior as compatibility references.

## GitHub Pages

To deploy the `web/` directory directly, open **Settings → Pages → Build and deployment → Deploy from a branch** in the GitHub repository. Select the appropriate branch and set the folder to `/web`. After deployment, `index.html`, `FlexDemo.html`, and `FlexDemos.html` will be available as static pages.

## Acknowledgments and third-party notices

RustFlash thanks the [Ruffle](https://github.com/ruffle-rs/ruffle) project for its SWF/AVM reference implementation, the [Flexlib](https://github.com/flex-users/flexlib) project for its Flex components and examples, and the [Scratch open-source projects](https://github.com/LLK) — especially [Scratch 2.0/Flash](https://github.com/LLK/scratch-flash) and the [Scratch 1.4 source-code release](http://info.scratch.mit.edu/Source_Code) — for the Scratch runtime/editor port and reference materials.

Ruffle is available under **MIT OR Apache License 2.0**, and Flexlib is available under the **MIT License**. Their copyright and license notices are preserved in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md), with the upstream license texts in [`licenses/`](licenses/). Scratch source code and sample projects retain their respective upstream licenses.

## License

Project code is available under either the **MIT License** or **Apache License 2.0**. See [`LICENSE`](LICENSE) and [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). Please separately verify the licenses for third-party SWFs, fonts, and other assets.
