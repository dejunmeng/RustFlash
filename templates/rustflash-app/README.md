# __APP_NAME__

RustFlash application template with native Windows and WebAssembly outputs.

## Build

```powershell
cargo build --release
node build-wasm.mjs
```

- Native executable: `target/release/__APP_NAME__.exe`
- WebAssembly: `__APP_NAME__.wasm`
- Web page: `__APP_NAME__.html`
- Offline fallback: `__APP_NAME___embed.js`

Edit `src/app.mxml` and `src/app.rs` to customize the application.
