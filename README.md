# RustFlash

**Flash, Flex/MX, MXML, and Scratch — reimplemented from scratch in Rust and shipped to the browser as WebAssembly.**

> [中文版本](README.zh.md)

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-WASM-654FF0?logo=webassembly&logoColor=white)](https://webassembly.org/)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE)
[![Status](https://img.shields.io/badge/status-active%20development-yellow.svg)](#status-and-limitations)

RustFlash is a clean-room Rust reimplementation of the Flash ecosystem. It is **not** a wrapper around Adobe Flash Player: it contains its own SWF parser, AVM1/AVM2 runtimes, CPU/GPU rendering stack, Rust-native Flex/MX/Spark UI toolkit, MXML compiler and visual designer, plus a Scratch 2.0 runtime and block editor — all in one Cargo workspace.

It runs both as a browser WebAssembly application (no `wasm-bindgen`, just a small C ABI loaded with `WebAssembly.instantiate()`) and as native Rust/Windows applications with Direct3D 11 or CPU rendering.

## Why RustFlash stands out

- **One workspace, four runtimes.** A SWF player with AVM1/AVM2, a Rust-native Flex/MX/Spark component stack, an MXML-to-Rust toolchain, and a Scratch 2.0 runtime/editor share the same core crates.
- **No `wasm-bindgen` dependency.** The browser front end talks to Rust through a compact `rf_*` C ABI, so WASM builds stay lean and can be embedded for offline `file://` use.
- **Dual CPU/GPU rendering.** Canvas2D CPU rasterization with dirty-rectangle updates, WebGL2 scene rendering, and a native Windows D3D11 renderer (with CPU fallback).
- **Flex/MX built in Rust, not emulated.** Rust-native `mx.*`, `spark.*`, Flexlib, Tweener, and a typed declarative UI API (`typed_ui`) — no ActionScript runtime required to lay out and paint components.
- **A real MXML toolchain.** Shared component catalog, `rust-mxmlc` source generator (`MXML → IR → typed_ui`), fine-grained no-diff updates, web visual designer, project API server, and `node templates/new-rustflash-app.mjs` app scaffolding.
- **VS Code MXML visual designer included.** Drag-and-drop 50 FlexLib/MX components, nested containers, property inspector, MXML and generated Rust tabs, bidirectional `.mxml`/text-editor sync, and one-click Rust code sync — bundled in [`extensions/vscode-flexui`](extensions/vscode-flexui/README.md).
- **Scratch 2.0 in the browser.** Rust/WASM stage player and block-based script editor with `.sb`/`.sb2` project I/O.
- **Broad Flash compatibility work.** Blend modes, display filters, EditText/IME, external SWF fonts, PCM/MP3/streaming audio, loaders, image codecs, and AVM2/ABC modules.

## VS Code FlexUI / MXML Designer (included)

The repository ships a complete VS Code extension in [`extensions/vscode-flexui`](extensions/vscode-flexui/README.md), not just a web demo:

- Opens `.mxml` files in a visual designer by default (WinForms-like designer surface).
- Toolbox with 50 FlexLib + MX components, collapsible groups, drag/drop, nested container layouts, and an indented document outline tree.
- Selection handles, property inspector, generated **MXML** tab, and generated **Rust** tab (`rust-mxmlc` typed_ui skeleton with Copy Rust).
- Bidirectional sync: visual edits update the backing `.mxml` document; manual text edits update the visual designer.
- Commands: **RustFlash: Open in FlexUI Visual Designer** and **RustFlash: Open MXML as Text**, available from Explorer context menu, editor title menu, and Command Palette.
- SyncCode action writes the generated typed_ui Rust `.rs` file beside the `.mxml` file.

Try it locally:

```bash
# Launch VS Code with the bundled extension
code --extensionDevelopmentPath=extensions/vscode-flexui

# Open extensions/vscode-flexui/test/Demo.mxml in the Extension Development Host
# Run extension tests
node --test extensions/vscode-flexui/test/*.test.js

# Rebuild embedded designer media after editing web/flex_designer.html
node extensions/vscode-flexui/scripts/build-media.mjs
```

## Preview

| SWF player | Flex HelloWorld | Flexlib AdvancedDataGrid |
| --- | --- | --- |
| ![RustFlash playing a SWF](assets/screenshots/speedy.png) | ![Rust Flex HelloWorld](assets/screenshots/flex-hello.png) | ![Flexlib AdvancedDataGrid demo](assets/screenshots/flexlib-datagrid.png) |

| Scratch 2.0 stage player | Scratch block editor | Flexlib MDI windows |
| --- | --- | --- |
| ![RustFlash Scratch stage player](assets/screenshots/scratch.png) | ![RustFlash Scratch script editor](assets/screenshots/scratch-editor.png) | ![Flexlib MDI demo](assets/screenshots/flexlib-mdi.png) |

## Feature overview

| Area | What is included |
| --- | --- |
| **SWF player** | SWF parsing, timelines, display lists, scenes, buttons, sprites, shapes, morph shapes, text, bitmaps, video-stream parsing |
| **ActionScript** | AVM1 interpreter and AVM2/ABC runtime modules, Stage3D/AGAL and media loaders |
| **Rendering** | CPU scanline rasterizer with dirty rectangles, WebGL2 `GpuScene` path, Canvas2D/WebGL2/native D3D11 backends, gradients, bitmap fills, blend modes, 8 display filter types |
| **Text & fonts** | Static/dynamic EditText, keyboard/IME/clipboard input, vector font outlines, external SWF font registration and fallback |
| **Audio & media** | PCM, ADPCM, MP3, streaming MP3 playback, Web Audio bridge, image/JPEG/PNG codecs |
| **Flex/MX/Spark** | Rust-native MX + Spark components, Flexlib port, containers, controls, charts, MDI, validators/formatters/effects, Tweener, declarative `typed_ui` |
| **MXML tooling** | Runtime MXML parser, `rust-mxmlc` compiler to compilable `typed_ui` Rust, shared 50-component catalog, visual designer page, VS Code extension, project server with SQLite storage, app template generator |
| **Scratch 2.0** | Rust/WASM stage player, block editor, `.sb`/`.sb2` project I/O, Scratch SVG/bitmap/sound assets |
| **Platforms** | Browser WASM, native Windows GUI (`flex_hello`), headless CLI/examples |

## Try it in 60 seconds

The repository ships prebuilt WebAssembly and sample assets under `web/` — you do not need Rust to try the browser demos.

```bash
python -m http.server 8000 --directory web
```

On Windows without `python`:

```powershell
py -m http.server 8000 --directory web
```

Then open:

| Page | What to try |
| --- | --- |
| `http://localhost:8000/` | SWF player — pick a sample or drop in a `.swf` |
| `http://localhost:8000/FlexDemo.html` | Rust-native Flex HelloWorld |
| `http://localhost:8000/FlexDemos.html` | Flexlib demo browser (`?sample=0` selects a page) |
| `http://localhost:8000/flex_designer.html` | Visual FlexUI/MXML designer |
| `http://localhost:8000/scratch.html` | Scratch 2.0 stage player |
| `http://localhost:8000/editor.html` | Scratch block editor |

You can also use VS Code Live Server or any static file server. `file://` embedded assets provide an offline fallback, but HTTP is recommended for loading WASM, samples, and fonts.

### SWF player controls

- Pick a sample from the **Samples** menu, or click **Open file…** / drop a `.swf` onto the page.
- `Space`: play/pause. `→`: advance one frame. `R`: restart.
- Mouse clicks, dragging, scrolling, text editing, IME, and the Trace log panel are supported.
- Antialiasing and four scale modes are available: Show All, No Border, Exact Fit, No Scale.
- Browsers may block autoplay audio; click the page or press a key to unlock audio.

Common URL parameters:

| Parameter | Purpose |
| --- | --- |
| `?sample=c_test.swf` | Load a bundled sample at startup |
| `?gpu=0` | Force CPU Canvas2D rendering |
| `?gpu=1` | Force WebGL2 rendering |
| `?aa=0` | Disable antialiasing by default |
| `?scale=0` – `?scale=3` | Set the initial scale mode |

Flex pages accept `?no-gpu` to force CPU rendering; `FlexDemos.html?sample=0` selects the initial demo page.

## MXML and FlexUI workflow

RustFlash treats MXML as a first-class source format for Rust UIs:

```bash
# 1. Generate typed_ui Rust from an MXML file (commit the generated source)
cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs

# 2. Start the designer API/static server (SQLite-backed projects)
node server/index.mjs 8123
# open http://127.0.0.1:8123/web/flex_designer.html

# 3. Scaffold a new standalone RustFlash application
node templates/new-rustflash-app.mjs MyApp
```

The runtime `load_mxml` parser, `rust-mxmlc`, and the visual designer all share the same component catalog. The VS Code extension (`extensions/vscode-flexui`) opens `.mxml` files in the visual designer and synchronizes edits with the text document.

## Build and test

Requirements: stable Rust (2021 edition), and for WASM builds:

```bash
rustup target add wasm32-unknown-unknown
```

Native workspace:

```bash
cargo build --workspace
cargo test --workspace
```

Run tests for individual crates:

```bash
cargo test -p rustflash-render
cargo test -p rustflash-avm2
cargo test -p rustflash-flex
cargo test -p rust-mxmlc
cargo test -p rustflash-flex-designer
```

Some tests marked `ignored` depend on external corpora or Legacy assets and are not run by default.

Flex command-line examples:

```bash
cargo run -p rustflash-flex --example hello_world
cargo run -p rustflash-flex --example tweener_demo
```

### Rebuilding WASM artifacts

Windows PowerShell examples (use `cp` on Git Bash/Linux/macOS):

```powershell
# SWF player
cargo build --release -p rustflash-player --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_player.wasm web\rustflash.wasm

# Flex HelloWorld
cargo build --release -p rustflash-flex-hello --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_hello.wasm web\flex_hello.wasm

# Flexlib demos
cargo build --release -p rustflash-flex-demos --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_demos.wasm web\flex_demos.wasm
```

After changing Rust sources, rebuild and replace the matching `web/*.wasm` files.

## Repository layout

```text
.
├── Cargo.toml                 # Cargo workspace and root façade crate
├── src/lib.rs                 # Re-exports workspace crates
├── crates/
│   ├── render/                # SWF parsing, display lists, CPU/GPU rendering, fonts, audio
│   ├── avm1/                  # AVM1 runtime
│   ├── avm2/                  # AVM2/ABC runtime and codec modules
│   ├── player/                # Player orchestration and rf_* WebAssembly C ABI
│   ├── flex/                  # Rust-native MX/Spark/Flexlib, typed_ui, MXML runtime, Tweener
│   ├── flex-designer/         # Visual MXML/FlexUI designer WASM backend
│   ├── rust-mxmlc/            # MXML → IR → typed_ui Rust source generator
│   ├── flex-hello/            # Flex HelloWorld WASM example
│   ├── flex-demos/            # Flexlib demos WASM example
│   └── scratch/               # Scratch 2.0 runtime, editor, project I/O and SVG tools
├── web/                       # Static pages, prebuilt WASM, samples and fonts
├── server/                    # FlexUI Designer project API/static server (SQLite)
├── extensions/vscode-flexui/  # VS Code visual editor extension
├── templates/                 # `new-rustflash-app` project generator and template
├── docs/flexlib/checklists/   # Component implementation checklists
├── assets/                    # Screenshots and bundled assets
├── licenses/                  # Upstream third-party license texts
├── LICENSE                    # MIT / Apache-2.0 dual license
├── THIRD_PARTY_NOTICES.md     # Third-party notices
└── .gitignore
```

`.gitignore` excludes `/Legacy/`, `/tools/`, and `/.tools/`; these external reference directories are not part of the repository source.

## Status and limitations

- This project is still under active development and is **not** a complete drop-in replacement for Adobe Flash Player.
- AVM1/AVM2, Stage3D/AGAL, fonts, loaders, and media formats are continuously developed; not every historical SWF will play identically.
- The nested loader path does not support AVM1 child SWF content and primarily targets AVM2 content.
- External fonts must be SWF resources with usable vector outlines; browser autoplay policies can affect audio.
- Use the bundled examples, unit tests, and actual runtime behavior as compatibility references.

## GitHub Pages

To deploy the static demos, open **Settings → Pages → Build and deployment → Deploy from a branch** and select the `/web` folder. After deployment, `index.html`, `FlexDemo.html`, `FlexDemos.html`, `flex_designer.html`, `scratch.html`, and `editor.html` are available as static pages.

## Acknowledgments and third-party notices

RustFlash thanks the [Ruffle](https://github.com/ruffle-rs/ruffle) project for its SWF/AVM reference implementation, the [Flexlib](https://github.com/flex-users/flexlib) project for its Flex components and examples, and the [Scratch open-source projects](https://github.com/LLK) — especially [Scratch 2.0/Flash](https://github.com/LLK/scratch-flash) and the [Scratch 1.4 source-code release](http://info.scratch.mit.edu/Source_Code) — for the Scratch runtime/editor port and reference materials.

Ruffle is available under **MIT OR Apache License 2.0**, and Flexlib is available under the **MIT License**. Their copyright and license notices are preserved in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md), with the upstream license texts in [`licenses/`](licenses/). Scratch source code and sample projects retain their respective upstream licenses.

## License

Project code is available under either the **MIT License** or **Apache License 2.0**. See [`LICENSE`](LICENSE) and [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). Please separately verify the licenses for third-party SWFs, fonts, and other assets.
