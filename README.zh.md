# RustFlash

**用 Rust 从零重写 Flash、Flex/MX、MXML 与 Scratch，并直接运行在浏览器 WebAssembly 中。**

> [English version](README.md)

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-WASM-654FF0?logo=webassembly&logoColor=white)](https://webassembly.org/)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE)
[![Status](https://img.shields.io/badge/status-active%20development-yellow.svg)](#状态与限制)

RustFlash 是 Flash 生态的 clean-room Rust 重写项目。它**不是**对 Adobe Flash Player 的封装：项目自带 SWF 解析器、AVM1/AVM2 运行时、CPU/GPU 渲染栈、Rust-native Flex/MX/Spark UI 组件库、MXML 编译器与可视化设计器，以及 Scratch 2.0 运行时和积木编辑器，全部组织在同一个 Cargo workspace 中。

项目既可以作为浏览器 WebAssembly 应用运行（不使用 `wasm-bindgen`，仅通过小型 C ABI 与 `WebAssembly.instantiate()` 加载），也可以作为原生 Rust/Windows 应用运行，并支持 Direct3D 11 或 CPU 渲染。

## 项目特点

- **一个 workspace，四套运行时。** 支持 AVM1/AVM2 的 SWF 播放器、Rust-native Flex/MX/Spark 组件栈、MXML 转 Rust 工具链，以及 Scratch 2.0 运行时/编辑器共享同一套核心 crate。
- **不依赖 `wasm-bindgen`。** 浏览器前端通过精简的 `rf_*` C ABI 与 Rust 通信，WASM 产物更轻量，也可离线内嵌到 `file://` 页面中运行。
- **CPU/GPU 双渲染路径。** Canvas2D CPU 光栅化与脏矩形局部刷新、WebGL2 场景渲染，以及 Windows 原生 Direct3D 11 渲染器（不可用时自动回退 CPU）。
- **Flex/MX 不是模拟出来的。** `mx.*`、`spark.*`、Flexlib、Tweener 和类型化声明式 UI API（`typed_ui`）均由 Rust 原生实现，无需 ActionScript 运行时即可布局与绘制组件。
- **完整的 MXML 工具链。** 共享组件目录、`rust-mxmlc` 源码生成器（`MXML → IR → typed_ui`）、细粒度 no-diff 更新、网页可视化设计器、项目 API 服务器，以及 `node templates/new-rustflash-app.mjs` 项目脚手架。
- **内置 VS Code MXML 可视化设计器。** 支持 50 个 FlexLib/MX 组件工具箱、拖拽布局、嵌套容器、属性面板、MXML/生成 Rust 双标签页、`.mxml` 文本双向同步与一键同步 Rust 代码，扩展位于 [`extensions/vscode-flexui`](extensions/vscode-flexui/README.md)。
- **浏览器中的 Scratch 2.0。** Rust/WASM stage 播放器和积木式脚本编辑器，支持 `.sb`/`.sb2` 项目读写。
- **覆盖面广的 Flash 兼容实现。** 混合模式、显示滤镜、EditText/IME、外部 SWF 字体、PCM/MP3/流式音频、Loader、图片编解码和 AVM2/ABC 模块。

## VS Code FlexUI / MXML 设计器（已内置）

仓库内置了一个完整的 VS Code 扩展 [`extensions/vscode-flexui`](extensions/vscode-flexui/README.md)，而不只是网页版演示：

- 默认使用可视化设计器打开 `.mxml` 文件，提供类似 WinForms 的设计画布。
- 内置 50 个 FlexLib + MX 组件工具箱，支持分组折叠、拖拽添加、嵌套容器布局和文档大纲树。
- 支持选中控制点、属性面板、生成的 **MXML** 标签页，以及由 `rust-mxmlc` 生成的 **Rust** typed_ui 骨架（可一键复制 Rust）。
- 双向同步：可视化修改会更新底层 `.mxml` 文档，手动编辑文本也会同步回设计器。
- 提供命令 **RustFlash: Open in FlexUI Visual Designer** 和 **RustFlash: Open MXML as Text**，可从资源管理器右键菜单、编辑器标题栏菜单和命令面板调用。
- SyncCode 操作会在 `.mxml` 同目录生成对应的 typed_ui Rust `.rs` 文件。

本地体验：

```bash
# 以扩展开发模式启动 VS Code
code --extensionDevelopmentPath=extensions/vscode-flexui

# 在 Extension Development Host 中打开 extensions/vscode-flexui/test/Demo.mxml
# 运行扩展测试
node --test extensions/vscode-flexui/test/*.test.js

# 修改 web/flex_designer.html 后重新生成扩展内嵌设计器资源
node extensions/vscode-flexui/scripts/build-media.mjs
```

## 预览

| SWF 播放器 | Flex HelloWorld | Flexlib AdvancedDataGrid |
| --- | --- | --- |
| ![RustFlash 播放 SWF](assets/screenshots/speedy.png) | ![Rust Flex HelloWorld](assets/screenshots/flex-hello.png) | ![Flexlib AdvancedDataGrid 示例](assets/screenshots/flexlib-datagrid.png) |

| Scratch 2.0 stage 播放器 | Scratch 积木编辑器 | Flexlib MDI 窗口 |
| --- | --- | --- |
| ![RustFlash Scratch stage 播放器](assets/screenshots/scratch.png) | ![RustFlash Scratch 脚本编辑器](assets/screenshots/scratch-editor.png) | ![Flexlib MDI 示例](assets/screenshots/flexlib-mdi.png) |

## 功能概览

| 模块 | 包含内容 |
| --- | --- |
| **SWF 播放器** | SWF 解析、时间轴、显示列表、场景、按钮、Sprite、形状、Morph 形状、文本、位图、视频流解析 |
| **ActionScript** | AVM1 解释器、AVM2/ABC 运行时模块、Stage3D/AGAL、媒体 Loader |
| **渲染** | CPU 扫描线光栅化与脏矩形、WebGL2 `GpuScene`、Canvas2D/WebGL2/原生 D3D11 后端、渐变、位图填充、混合模式、8 类显示滤镜 |
| **文本与字体** | 静态/动态 EditText、键盘/IME/剪贴板输入、矢量字体轮廓、外部 SWF 字体注册与缺字回退 |
| **音频与媒体** | PCM、ADPCM、MP3、流式 MP3、Web Audio 桥接、JPEG/PNG 等图片编解码 |
| **Flex/MX/Spark** | Rust-native MX 与 Spark 组件、Flexlib 移植、容器、控件、图表、MDI、校验器/格式化器/特效、Tweener、声明式 `typed_ui` |
| **MXML 工具链** | 运行时 MXML 解析器、`rust-mxmlc` 编译器（生成可编译 `typed_ui` Rust）、共享 50 组件目录、可视化设计器页面、VS Code 扩展、SQLite 项目服务器、应用模板生成器 |
| **Scratch 2.0** | Rust/WASM stage 播放器、积木编辑器、`.sb`/`.sb2` 项目读写、Scratch SVG/位图/声音资源 |
| **运行平台** | 浏览器 WASM、Windows 原生 GUI（`flex_hello`）、无头 CLI/示例 |

## 60 秒快速试用

仓库已经在 `web/` 下包含预编译 WASM 和示例资源，无需安装 Rust 即可体验浏览器演示。

```bash
python -m http.server 8000 --directory web
```

Windows 上没有 `python` 时：

```powershell
py -m http.server 8000 --directory web
```

然后打开：

| 页面 | 可以体验什么 |
| --- | --- |
| `http://localhost:8000/` | SWF 播放器 — 选择内置示例或拖入 `.swf` |
| `http://localhost:8000/FlexDemo.html` | Rust-native Flex HelloWorld |
| `http://localhost:8000/FlexDemos.html` | Flexlib 示例浏览器（`?sample=0` 指定初始页） |
| `http://localhost:8000/flex_designer.html` | FlexUI/MXML 可视化设计器 |
| `http://localhost:8000/scratch.html` | Scratch 2.0 stage 播放器 |
| `http://localhost:8000/editor.html` | Scratch 积木编辑器 |

也可以使用 VS Code Live Server 或任意静态服务器。`file://` 内嵌资源提供离线回退，但加载 WASM、示例和字体时推荐使用 HTTP。

### SWF 播放器操作

- 在“示例”中选择内置 SWF，或点击“打开文件…”/将 `.swf` 拖入页面。
- `Space`：播放/暂停。`→`：单步前进一帧。`R`：重新播放。
- 支持鼠标点击、拖动、滚轮、文本编辑、IME 和 Trace 日志面板。
- 可以调整抗锯齿和四种缩放模式：Show All、No Border、Exact Fit、No Scale。
- 浏览器可能阻止自动播放声音；先点击页面或按键即可解锁音频。

常用 URL 参数：

| 参数 | 作用 |
| --- | --- |
| `?sample=c_test.swf` | 启动后加载指定内置示例 |
| `?gpu=0` | 强制使用 CPU Canvas2D 渲染 |
| `?gpu=1` | 强制使用 WebGL2 渲染 |
| `?aa=0` | 默认关闭抗锯齿 |
| `?scale=0` – `?scale=3` | 设置初始缩放模式 |

Flex 页面使用 `?no-gpu` 强制 CPU 渲染；`FlexDemos.html?sample=0` 可指定初始示例页。

## MXML 与 FlexUI 工作流

RustFlash 把 MXML 作为 Rust UI 的一等源码格式：

```bash
# 1. 从 MXML 生成 typed_ui Rust 源码（建议提交生成结果）
cargo run -p rust-mxmlc -- gen ui.mxml -o src/ui_gen.rs

# 2. 启动设计器 API/静态服务器（SQLite 项目存储）
node server/index.mjs 8123
# 打开 http://127.0.0.1:8123/web/flex_designer.html

# 3. 创建新的独立 RustFlash 应用
node templates/new-rustflash-app.mjs MyApp
```

运行时 `load_mxml` 解析器、`rust-mxmlc` 和可视化设计器共享同一份组件目录。VS Code 扩展（`extensions/vscode-flexui`）可以在可视化设计器中打开 `.mxml` 文件，并与文本编辑器双向同步。

## 构建与测试

环境要求：Stable Rust（2021 edition）；构建 WASM 时还需要：

```bash
rustup target add wasm32-unknown-unknown
```

Native 工作区：

```bash
cargo build --workspace
cargo test --workspace
```

单独运行某个 crate 的测试：

```bash
cargo test -p rustflash-render
cargo test -p rustflash-avm2
cargo test -p rustflash-flex
cargo test -p rust-mxmlc
cargo test -p rustflash-flex-designer
```

部分标记为 `ignored` 的测试依赖外部语料或 Legacy 资源，默认不会运行。

Flex 命令行示例：

```bash
cargo run -p rustflash-flex --example hello_world
cargo run -p rustflash-flex --example tweener_demo
```

### 重新构建 WASM 产物

以下是 Windows PowerShell 示例（Git Bash/Linux/macOS 使用 `cp`）：

```powershell
# SWF 播放器
cargo build --release -p rustflash-player --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_player.wasm web\rustflash.wasm

# Flex HelloWorld
cargo build --release -p rustflash-flex-hello --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_hello.wasm web\flex_hello.wasm

# Flexlib 示例
cargo build --release -p rustflash-flex-demos --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_demos.wasm web\flex_demos.wasm
```

修改 Rust 源码后，需要重新构建并替换对应的 `web/*.wasm` 文件。

## 目录结构

```text
.
├── Cargo.toml                 # Cargo workspace 和根 facade crate
├── src/lib.rs                 # 重导出工作区各 crate
├── crates/
│   ├── render/                # SWF 解析、显示列表、CPU/GPU 渲染、字体、音频
│   ├── avm1/                  # AVM1 运行时
│   ├── avm2/                  # AVM2/ABC 运行时及编解码模块
│   ├── player/                # 播放器编排与 rf_* WebAssembly C ABI
│   ├── flex/                  # Rust-native MX/Spark/Flexlib、typed_ui、MXML 运行时、Tweener
│   ├── flex-designer/         # MXML/FlexUI 可视化设计器 WASM 后端
│   ├── rust-mxmlc/            # MXML → IR → typed_ui Rust 源码生成器
│   ├── flex-hello/            # Flex HelloWorld WASM 示例
│   ├── flex-demos/            # Flexlib 示例 WASM
│   └── scratch/               # Scratch 2.0 运行时、编辑器、项目读写与 SVG 工具
├── web/                       # 静态页面、预编译 WASM、示例和字体
├── server/                    # FlexUI Designer 项目 API/静态服务器（SQLite）
├── extensions/vscode-flexui/  # VS Code 可视化编辑器扩展
├── templates/                 # `new-rustflash-app` 项目生成器与模板
├── docs/flexlib/checklists/   # 组件实现清单
├── assets/                    # 截图与内置资源
├── licenses/                  # 上游第三方许可证文本
├── LICENSE                    # MIT / Apache-2.0 双许可
├── THIRD_PARTY_NOTICES.md     # 第三方版权与许可通知
└── .gitignore
```

`.gitignore` 中排除了 `/Legacy/`、`/tools/` 和 `/.tools/` 等外部参考目录；它们不是该仓库的源码组成部分。

## 状态与限制

- 项目仍在持续开发中，**不是** Adobe Flash Player 的完整替代品。
- AVM1/AVM2、Stage3D/AGAL、字体、Loader 和媒体格式都在持续完善，不能保证所有历史 SWF 都表现一致。
- 当前嵌套 Loader 路径不支持 AVM1 子 SWF 内容，主要面向 AVM2 内容。
- 外部字体需要是包含可用矢量轮廓的 SWF 资源；浏览器自动播放策略也会影响声音播放。
- 建议以仓库内示例、单元测试和实际运行结果作为兼容性参考。

## GitHub Pages

如果要部署静态演示，可以在 GitHub 仓库中打开 **Settings → Pages → Build and deployment → Deploy from a branch**，选择 `/web` 目录。部署完成后，`index.html`、`FlexDemo.html`、`FlexDemos.html`、`flex_designer.html`、`scratch.html` 和 `editor.html` 都可以作为静态页面访问。

## 致谢与第三方通知

RustFlash 感谢 [Ruffle](https://github.com/ruffle-rs/ruffle) 项目在 SWF/AVM 方面的参考实现、[Flexlib](https://github.com/flex-users/flexlib) 项目提供的 Flex 组件与示例，以及 [Scratch 开源项目](https://github.com/LLK)（尤其是 [Scratch 2.0/Flash](https://github.com/LLK/scratch-flash) 和 [Scratch 1.4 源码发布](http://info.scratch.mit.edu/Source_Code)）提供的 Scratch 运行时/编辑器移植参考与素材。

Ruffle 采用 **MIT OR Apache License 2.0** 双许可，Flexlib 采用 **MIT License**。其版权与许可通知见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)，上游完整许可证文本见 [`licenses/`](licenses/)。Scratch 源码和示例项目保留其各自的上游许可证。

## License

项目代码按 **MIT** 或 **Apache License 2.0** 双许可提供，详见 [`LICENSE`](LICENSE) 和 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。涉及第三方 SWF、字体或其他资源时，请另外确认其授权。
