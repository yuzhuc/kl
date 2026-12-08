---
title: 快速開始
description: 從原始碼建置、執行並驗證 KL。
sidebar:
  order: 1
---

KL 是一個本機優先的 AI 編碼代理。Rust Core（`kl-core`）負責工作階段、模型呼叫、
工具、策略、沙箱和稽核；TUI 與 GUI 是透過共用 `Kl.Client` 協定程式庫連線 Core 的
C# 用戶端。

## 環境需求

- Rust stable，版本由 `rust-toolchain.toml` 固定
- .NET 10 SDK
- Python 3.11+，僅供開發指令碼使用
- Git

發行套件自帶執行階段。從原始碼建置需要 Rust 和 .NET。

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

- `--framework-dependent`：產生較小的版本，目標機器需要 .NET 10 Runtime。
- `--single-file`：將執行階段和相依性嵌入用戶端執行檔。
- `--skip-checks`：略過檢查，加快封裝循環。

## 執行 KL

TUI 提供診斷、聊天、一次性任務和審查指令：

```powershell
dotnet run --project tui/Kl.Tui -- doctor
dotnet run --project tui/Kl.Tui -- chat --workspace .
dotnet run --project tui/Kl.Tui -- run "fix the failing test" --workspace . --yes
dotnet run --project tui/Kl.Tui -- review --workspace .
```

原始碼建置完成後，啟動桌面 GUI：

```powershell
bin/run-gui.bat
```

關閉 GUI 視窗會隱藏到系統匣，本機 Core 繼續執行，其他用戶端可以重複使用；系統匣
結束操作會停止 Core。

## 元件檢查

```powershell
cargo check --workspace
cargo test --workspace --lib
dotnet build kl.sln
dotnet test kl.sln --no-build --no-restore -m:4
```

## 設定

KL 將本機狀態儲存在 `~/.kl/`：

- `config.toml`：模型供應商、模型、策略、沙箱和審查設定
- `credentials/<provider>.key`：由 Core 管理的 API 金鑰
- `sessions/`：Core 管理的工作階段和事件
- `gui/state.json`：GUI 版面和工作區狀態
- `mcp.toml`：啟用的 MCP 伺服器

元件建置時，可以用 `KL_CORE_PATH` 指向已建置的 `kl-core`，或將 Core 執行檔放在
`target/` 下。

## 下一步

- 閱讀[架構說明](/zh-tw/reference/architecture/)。
- 瞭解[安全模型](/zh-tw/reference/security/)。
- 查看儲存庫 `docs/` 中的協定、外掛和 GUI 文件。
