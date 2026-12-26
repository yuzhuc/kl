# KL Tauri GUI

Official desktop client for KL, built with Tauri 3, React and Vite. Its Rust
backend in `src-tauri/` connects to `kl-core` through the Rust `kl-sdk` crate in
`../sdk/`; session state, provider calls, tools, policy, sandboxing and audit
remain inside Core.

The app runs on Tauri 3's bundled Chromium Embedded Framework runtime
(`tauri-runtime-cef`) instead of the system WebView. The main UI and the
embedded browser tab are separate CEF webviews; the browser child uses Alloy
style so Chromium's Chrome command bindings do not take over app shortcuts.

## Development

Rust 1.95+ (edition 2024), Node.js 22+, CMake, Ninja and a C++ toolchain are
required. On Windows, build from a Visual Studio Developer PowerShell so
`cl.exe`, CMake and Ninja are available to the CEF wrapper build. The first
Cargo build downloads the pinned CEF binary distribution (several hundred MB)
into `$CEF_PATH` when set, otherwise the per-user cache (`tauri-cef`).

```powershell
npm ci
npm test
npm run build
npm run dev          # Vite frontend on port 1420
npm run tauri -- dev
```

Run the Tauri backend tests separately because `src-tauri/` is its own Cargo
workspace:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
```

Set `CEF_PATH` to keep the CEF cache inside the workspace or a shared folder.
It may point either at the cache root (`<root>\<version>\cef_windows_x86_64`)
or directly at the extracted `cef_windows_x86_64` directory:

```powershell
$env:CEF_PATH = "D:\kl\gui\.cef"
```

For diagnostics, set `KL_GUI_CEF_DEBUG_PORT` to a port >= 1024 before launch to
opt into Chromium DevTools Protocol on localhost; it is disabled by default.
`KL_HOME` and `KL_GUI_CEF_CACHE` override the KL profile and CEF profile paths
when running against an isolated test profile:

```powershell
$env:KL_HOME = "D:\kl\tmp-npm\parity-home"
$env:KL_GUI_CEF_CACHE = "D:\kl\tmp-npm\cef-profile"
$env:KL_GUI_CEF_DEBUG_PORT = "9235"
.\src-tauri\target\release\kl-gui-tauri.exe
```

## Build

```powershell
npm run tauri -- build --no-bundle
```

`scripts/build.py` and `scripts/package.py --gui` prepare the
`src-tauri/binaries/kl-core-<target>` sidecar, build this app, stage the CEF
runtime next to the Tauri executable on Windows/Linux (or inside `kl.app` on
macOS), and stage `kl-core` and `kl-sandbox-runner`.

The legacy Avalonia client in `../gui/` is kept as a reference project and is
not part of the official build.
