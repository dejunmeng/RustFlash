# RustFlash

> [English version](README.md)

RustFlash 是使用 Rust 编写的实验性 SWF 播放器、AVM 运行时和 WebAssembly 前端，同时包含一个 Rust-native 的 Flex/MX 组件实现。

项目不依赖 Adobe Flash Player 插件，也不使用 `wasm-bindgen`：Rust 通过原生 C ABI 导出接口，浏览器通过 `WebAssembly.instantiate()` 直接加载。前端提供 Canvas2D CPU 渲染和 WebGL2 GPU 渲染两条路径。

> **状态**：项目仍在建设中，不是 Adobe Flash Player 的完整兼容替代品。部分 SWF、ActionScript API、字体、音频和浏览器 API 的行为可能与官方播放器不一致。

## 功能概览

- SWF 解析、时间轴、显示列表和场景构建。
- AVM1 与 AVM2/ABC 运行时代码。
- CPU 光栅化、Dirty Rectangle 更新，以及 WebGL2 场景渲染。
- 图形、渐变、位图、混合模式和显示滤镜。
- 文本、EditText、键盘输入、IME 和剪贴板桥接。
- 外部 SWF 字体资源注册与按名称回退。
- PCM、MP3、流式音频和 Web Audio 播放。
- Loader、图片编解码以及 AVM2 相关运行时模块。
- Rust-native Flex/MX、类似 iced 的声明式 UI、Flexlib 示例和 Tweener。
- Scratch 2.0 运行时、积木编辑器、项目读写以及浏览器 WASM 演示。

## 截图

### SWF 播放器

以下为 RustFlash 网页播放器实际渲染的内置 SWF 动画：

| `c_speedy.swf` — 高速 30fps 动画 |
| --- |
| ![RustFlash 播放 c_speedy.swf](assets/screenshots/speedy.png) |

### Flex 示例

以下为 Rust-native Flex/MX 与 Flexlib 示例的实际页面：

| Flex HelloWorld | Flexlib MDI 窗口 | Flexlib AdvancedDataGrid |
| --- | --- | --- |
| ![Rust Flex HelloWorld](assets/screenshots/flex-hello.png) | ![Flexlib MDI 示例](assets/screenshots/flexlib-mdi.png) | ![Flexlib AdvancedDataGrid 示例](assets/screenshots/flexlib-datagrid.png) |

### Scratch 2.0 运行时与编辑器

Scratch crate 提供 Rust/WASM stage 播放器和基于积木的脚本编辑器，并附带 `.sb`、`.sb2` 示例项目：

| Scratch stage 播放器 — Pong | Scratch 脚本编辑器 — Pong |
| --- | --- |
| ![RustFlash Scratch stage 播放器](assets/screenshots/scratch.png) | ![RustFlash Scratch 脚本编辑器](assets/screenshots/scratch-editor.png) |

## 快速试用

仓库已经包含 `web/` 下的静态页面、示例 SWF、字体资源和预编译 WASM 文件，可以直接试用，无需先安装 Rust。

推荐通过本地 HTTP 服务打开，而不是直接双击 HTML：

```bash
python -m http.server 8000 --directory web
```

Windows 上如果 `python` 不可用，可以改用：

```powershell
py -m http.server 8000 --directory web
```

然后访问：

- `http://localhost:8000/` — SWF 播放器。
- `http://localhost:8000/FlexDemo.html` — Flex HelloWorld 示例。
- `http://localhost:8000/FlexDemos.html` — Flexlib 示例浏览器。
- `http://localhost:8000/scratch.html` — Scratch 2.0 stage 播放器。
- `http://localhost:8000/editor.html` — Scratch 脚本编辑器。

也可以使用 VS Code Live Server 等静态服务器。页面中的 `file://` 内嵌资源是离线回退方案，但 HTTP 方式更适合加载 WASM、示例和字体。

### SWF 播放器操作

- 在“示例”中选择内置 SWF，或点击“打开文件…”/将 `.swf` 拖入页面。
- `Space`：播放/暂停。
- `→`：单步前进一帧。
- `R`：重新播放。
- 支持鼠标点击、拖动、滚轮、文本编辑、IME 和 Trace 日志面板。
- 可以调整抗锯齿和四种缩放模式：Show All、No Border、Exact Fit、No Scale。
- 浏览器可能阻止自动播放声音；先点击页面或按键即可触发音频解锁。

常用 URL 参数：

| 参数 | 作用 |
| --- | --- |
| `?sample=c_test.swf` | 启动后加载指定内置示例 |
| `?gpu=0` | 强制使用 CPU Canvas2D 渲染 |
| `?gpu=1` | 强制尝试 WebGL2 渲染 |
| `?aa=0` | 默认关闭抗锯齿 |
| `?scale=0` 至 `?scale=3` | 设置初始缩放模式 |

Flex 页面使用 `?no-gpu` 强制 CPU 渲染；`FlexDemos.html?sample=0` 可以指定初始示例页。

## 开发环境

- Stable Rust（项目使用 Rust 2021 edition）。
- 构建 WebAssembly 时需要 `wasm32-unknown-unknown` target：

  ```bash
  rustup target add wasm32-unknown-unknown
  ```

- 浏览器需要支持 WebAssembly；GPU 路径需要 WebGL2，否则会自动回退到 Canvas2D。

## 构建与测试

### Native 工作区

在仓库根目录执行：

```bash
cargo build --workspace
cargo test --workspace
```

可以单独运行某个 crate 的测试：

```bash
cargo test -p rustflash-render
cargo test -p rustflash-avm2
cargo test -p rustflash-flex
```

部分被标记为 `ignored` 的测试依赖外部语料或 Legacy 资源，默认测试不会运行它们。

Flex 的命令行示例：

```bash
cargo run -p rustflash-flex --example hello_world
cargo run -p rustflash-flex --example hello_world -- --clicks 5 --out target/hello_world.ppm
cargo run -p rustflash-flex --example tweener_demo
```

### 重新构建 SWF 播放器 WASM

下面是 Windows PowerShell 示例；Git Bash、Linux 和 macOS 可以将 `Copy-Item` 换成 `cp`：

```powershell
cargo build --release -p rustflash-player --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_player.wasm web\rustflash.wasm
```

### 重新构建 Flex WASM

```powershell
cargo build --release -p rustflash-flex-hello --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_hello.wasm web\flex_hello.wasm

cargo build --release -p rustflash-flex-demos --target wasm32-unknown-unknown
Copy-Item target\wasm32-unknown-unknown\release\rustflash_flex_demos.wasm web\flex_demos.wasm
```

修改 Rust 源码后，需要重新构建并替换对应的 `web/*.wasm` 文件，前端才会使用新版本。

## 目录结构

```text
.
├── Cargo.toml                 # Cargo workspace 和根 facade crate
├── src/lib.rs                 # 重导出工作区各 crate
├── crates/
│   ├── render/                # SWF解析、显示列表、CPU/GPU渲染、字体和声音
│   ├── avm1/                  # AVM1 运行时
│   ├── avm2/                  # AVM2/ABC 运行时及相关编解码模块
│   ├── player/                # 播放器编排与 rf_* WebAssembly C ABI
│   ├── flex/                  # Rust-native Flex/MX、Flexlib、Tweener 等
│   ├── flex-hello/            # Flex HelloWorld WASM 示例
│   └── flex-demos/            # Flexlib Demos WASM 示例
├── web/
│   ├── index.html             # SWF 播放器页面
│   ├── app.js                 # 播放器前端、渲染和输入/音频桥接
│   ├── FlexDemo.html          # Flex HelloWorld 页面
│   ├── FlexDemos.html         # Flexlib Demos 页面
│   ├── samples/               # 内置 SWF 示例
│   ├── fonts/                 # 外部字体 SWF 资源
│   └── *.wasm                 # 预编译 WebAssembly 构建产物
├── assets/                    # 其他资源
├── licenses/                  # 上游第三方许可证文本
├── LICENSE                    # MIT / Apache-2.0 双许可
├── THIRD_PARTY_NOTICES.md     # 第三方版权与许可通知
└── .gitignore                 # 构建产物和外部参考目录忽略规则
```

`.gitignore` 中排除了 `/Legacy/`、`/tools/` 和 `/.tools/` 等外部参考目录；它们不是该仓库的源码组成部分。

## 兼容性说明

- 这是 clean-room Rust 实现，而不是对 Adobe Flash Player 二进制的封装。
- AVM1/AVM2、Stage3D/AGAL、字体、Loader 和媒体格式都属于持续完善的功能模块，不能保证所有历史 SWF 都能完整运行。
- 当前嵌套 Loader 的实现将 AVM1 子 SWF 内容视为不支持，该路径主要面向 AVM2 内容。
- 外部字体需要是包含可用矢量轮廓的 SWF 资源；浏览器音频自动播放策略也会影响声音播放。
- 建议以仓库内示例、单元测试和实际运行结果作为兼容性参考。

## GitHub Pages

如果打算直接部署 `web/` 目录，可以在 GitHub 仓库中依次打开：

**Settings → Pages → Build and deployment → Deploy from a branch**

选择对应分支，并将文件夹设置为 `/web`。部署完成后，`index.html`、`FlexDemo.html` 和 `FlexDemos.html` 都可以作为静态页面访问。

## 致谢与第三方通知

RustFlash 感谢 [Ruffle](https://github.com/ruffle-rs/ruffle) 项目在 SWF/AVM 方面的参考实现、[Flexlib](https://github.com/flex-users/flexlib) 项目提供的 Flex 组件与示例，以及 [Scratch 开源项目](https://github.com/LLK)（尤其是 [Scratch 2.0/Flash](https://github.com/LLK/scratch-flash) 和 [Scratch 1.4 源码发布](http://info.scratch.mit.edu/Source_Code)）提供的 Scratch 运行时/编辑器移植参考与素材。

Ruffle 采用 **MIT OR Apache License 2.0** 双许可，Flexlib 采用 **MIT License**。其版权与许可通知见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)，上游完整许可证文本见 [`licenses/`](licenses/)。Scratch 源码和示例项目保留其各自的上游许可证。

## License

项目代码按 **MIT** 或 **Apache License 2.0** 双许可提供，详见 [`LICENSE`](LICENSE) 和 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。涉及第三方 SWF、字体或其他资源时，请另外确认其授权。
