---
title: 快速開始
description: 從原始碼建置、執行並驗證 KL。
sidebar:
  order: 1
---

KL 是一個本機優先的 AI 編碼代理。Rust Core（`kl-core`）負責工作階段、模型呼叫、
工具、策略、沙箱和稽核；原生 Rust TUI 和正式 Tauri GUI（`gui/`）都使用
`kl-sdk` 存取同一個 Core。

## 環境需求

- Rust stable，版本由 `rust-toolchain.toml` 固定
- Node.js 22+，僅供建置 Tauri GUI
- Python 3.11+，僅供開發指令碼使用
- Git

發行套件自帶執行階段。從原始碼建置需要 Rust；建置 GUI 還需要 Node.js。

## 從原始碼建置

在儲存庫根目錄執行：

```powershell
python scripts/build.py
```

建置結果輸出到：

```text
bin/gui
bin/tui
```

常用選項：

- `--skip-checks`：略過檢查，加快封裝循環。

僅開發 GUI 時：

```powershell
cd gui
npm ci
npm test
npm run build
npm run tauri -- build --no-bundle
cargo test --manifest-path src-tauri/Cargo.toml
```

## 執行 KL

TUI 提供診斷、聊天、一次性任務和審查指令：

```powershell
cargo run -p kl-tui -- doctor
cargo run -p kl-tui -- chat --workspace .
cargo run -p kl-tui -- run "fix the failing test" --workspace . --yes
cargo run -p kl-tui -- review --workspace .
```

原始碼建置完成後，啟動桌面 GUI：

```powershell
bin/run-gui.bat
```

Tauri GUI 目前透過 stdio 連接本機 Core。舊版系統匣、背景 daemon 和登入啟動流程
保留在已刪除的 Avalonia 參考專案中，尚未移植到 `gui/`。

## 元件檢查

```powershell
cargo check --workspace
cargo build -p kl-sandbox --bins
cargo test --workspace
cargo test --manifest-path gui/src-tauri/Cargo.toml
(Set-Location gui; npm test; npm run build)
```

## 設定

KL 將 Core 管理的本機狀態儲存在 `~/.kl/`：

- `config.toml`：模型供應商、模型、策略、沙箱和審查設定
- `credentials/<provider>.key`：由 Core 管理的 API 金鑰
- `sessions/`：Core 管理的工作階段和事件
- `mcp.toml`：啟用的 MCP 伺服器

Tauri GUI 將介面狀態儲存在 Tauri 管理的平台 app-data 目錄。元件建置時，可以用
`KL_CORE_PATH` 指向已建置的 `kl-core`，或將 Core 執行檔放在 `target/` 下。

## 下一步

- 閱讀[架構說明](/zh-tw/reference/architecture/)。
- 瞭解[安全模型](/zh-tw/reference/security/)。
- 查看儲存庫 `docs/` 中的協定、外掛和 GUI 文件。
