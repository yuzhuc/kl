---
title: 部署
description: 建置並驗證 KL 發行套件，以及透過 TCP 或 TLS 執行遠端 Core。
sidebar:
  order: 2
---

KL 可以桌面發行套件、多個用戶端共用的本機 Core，或透過 TCP/TLS 存取的遠端
Core 執行。選擇哪種模式，取決於工具和模型呼叫應該在什麼地方執行。

## 部署模式

| 模式 | 適用場景 | Core 位置 |
|---|---|---|
| 桌面發行套件 | 單一使用者工作站 | 與 TUI/GUI 執行檔放在一起 |
| 本機 Core | 多個本機用戶端共用工作階段 | 背景本機程序 |
| 遠端 Core | 共用建置機或伺服器 | 用戶端透過 TCP 或 TLS 存取 |

無論使用哪種模式，Rust Core 都負責執行工具、呼叫模型和實作策略。用戶端不會
取得模型 API 金鑰，也不會直接執行工具。

## 發行矩陣

目前發行流程支援：

| RID | Rust target | 包含 GUI |
|---|---|---|
| `win-x64` | `x86_64-pc-windows-msvc` | 是 |
| `win-arm64` | `aarch64-pc-windows-msvc` | 是 |
| `linux-x64` | `x86_64-unknown-linux-musl` | 否 |
| `linux-arm64` | `aarch64-unknown-linux-musl` | 否 |
| `osx-arm64` | `aarch64-apple-darwin` | 是 |

Linux 發行套件目前只包含 TUI 和 Core。新增或移除 RID 需要先寫架構決策記錄。

## 建置發行套件

Windows x64，包含 GUI：

```powershell
python scripts/package.py --self-contained --gui --rid win-x64 --rust-target x86_64-pc-windows-msvc
python scripts/verify_package.py --gui --rid win-x64
```

在 Linux 建置機上建置 Linux x64：

```bash
python scripts/package.py --self-contained --rid linux-x64 \
  --rust-target x86_64-unknown-linux-musl --zig
python scripts/verify_package.py --rid linux-x64
```

macOS arm64：

```bash
python scripts/package.py --self-contained --gui --rid osx-arm64 --rust-target aarch64-apple-darwin
python scripts/verify_package.py --gui --rid osx-arm64
```

輸出位置：

```text
bin/<rid>/
bin/kl-<rid>.zip        # Windows
bin/kl-<rid>.tar.gz     # Linux 和 macOS
```

發行套件包含 C# 用戶端、`kl-core`、`kl-sandbox-runner`，使用
`--self-contained` 時還包含 .NET 執行階段。包含 GUI 時，GUI 位於 `gui/`。

如果只需要目前主機上的快速部署，可以執行 `python scripts/build.py`，輸出到
`bin/gui` 和 `bin/tui`。它不會產生發行封存檔。

## 執行本機建置

`python scripts/build.py` 會產生目前主機的啟動器：

Windows：

```powershell
bin\run-gui.bat
bin\run-tui.bat
```

Linux 或 macOS：

```bash
bin/run-gui.sh
bin/run-tui.sh
```

## 執行發行封存檔

解壓縮 `scripts/package.py` 產生的封存檔。

- TUI：Windows 執行 `kl.exe`，Linux/macOS 執行 `./kl`。
- GUI：發行套件包含 GUI 時，Windows 執行 `gui\kl.exe`，macOS 執行 `./gui/kl`。



## 部署遠端 Core

在伺服器上使用獨立的 KL home，並避免把權杖寫進 Shell 歷史：

```bash
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --config /srv/kl-home/config.toml
```

監聽非回送位址時必須提供 `--token`。同一個 home 目錄只能執行一個 Core。

### 啟用 TLS

產生憑證和私鑰：

```bash
python scripts/make-tls-cert.py --out-dir tls
```

使用 TLS 啟動：

```bash
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --tls-cert tls/cert.pem \
  --tls-key tls/key.pem
```

Core 會輸出憑證指紋，並將 `tls://host:port` 端點寫入 `server.json`。用戶端固定
驗證 SHA-256 指紋，不驗證 CA 鏈。請透過獨立管道分發指紋；重新產生憑證後必須更新
所有用戶端。

### 設定用戶端

所有基於 `Kl.Client` 的用戶端都支援：

```bash
export KL_CORE_ENDPOINT="tls://build-box:8787"
export KL_CORE_TOKEN="<secret>"
export KL_CORE_TLS_FINGERPRINT="<sha256>"
```

Windows PowerShell 使用 `$env:KL_CORE_ENDPOINT`、`$env:KL_CORE_TOKEN` 和
`$env:KL_CORE_TLS_FINGERPRINT`。

GUI 也可以在 **設定 → 連線 → 控制其他裝置 → 遠端 KL Core** 中儲存位址、權杖和指紋。端點和指紋
儲存在 `gui/state.json`，權杖儲存在 `credentials/core.token`。

## 維運與升級

- 替換二進位檔時保留 `~/.kl` 或設定的 KL home；其中包含設定、工作階段和憑證。
- 替換 Core 前先停止舊程序。本機傳輸可用 `kl.shutdown`；遠端 TCP/TLS 用戶端
  不能關閉 Core。
- 保留上一版發行套件目錄，以便切換啟動器回復。
- 用 `kl --version`、`kl doctor` 和一個測試工作階段驗證新版本。
- 將遠端 Core 視為對伺服器帳號的 Shell 存取。使用 TLS 和防火牆；權杖只負責
  授權，不負責隔離伺服器。
- 同時備份 `config.toml`、`sessions/` 和 `credentials/`，並保護備份，因為其中
  包含模型 API 金鑰。

## 發行流程

GitHub Actions 發行流程需要手動啟動，並建立 `v<version>-rc1`、
`v<version>-rc2` 等標籤。它會建置上述五個 RID，執行發行套件驗證，然後把封存檔
發布到 GitHub Release。

## 延伸閱讀

- [設定與維運](/zh-tw/reference/configuration/)
- [安全模型](/zh-tw/reference/security/)
- 儲存庫文件 `docs/remote-core.md`