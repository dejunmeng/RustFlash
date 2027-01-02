# RustFlash App Templates

## Quick create

From any directory, run:

```powershell
node C:/MY/RustFlash/templates/new-rustflash-app.mjs MyApp
```

The default destination is `./MyApp`. To create it under the usual apps folder:

```powershell
cd C:/My/RustFlashApps
node C:/MY/RustFlash/templates/new-rustflash-app.mjs MyApp
```

An explicit destination is also supported:

```powershell
node C:/MY/RustFlash/templates/new-rustflash-app.mjs MyApp D:/Apps/MyApp
```

After creation:

```powershell
cargo build --release
node build-wasm.mjs
```

The generator does not require `cargo-generate`. App names may contain letters,
digits, underscores, and hyphens; hyphens are converted to underscores for the
Rust library crate name. The destination must not already exist.
