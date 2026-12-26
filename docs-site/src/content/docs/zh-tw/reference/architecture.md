---
title: 架構
description: KL 如何隔離 Rust Core、SDK 用戶端和模型供應商。
sidebar:
  order: 1
---

## 程序模型

```text
TUI (tui/)       GUI (gui/)       Headless / CI
    \                  /                      |
     +-------- kl-sdk (Rust) -----------------+
                    |
        JSON-RPC 2.0 over stdio or local socket
          (optional TCP/TLS remote Core)
                    |
              Rust Core (kl-core)
   sessions / agent / tools / policy / sandbox / audit
                    |
       provider APIs, MCP servers and plugins
```

Rust Core 是可信任的執行邊界。對協定用戶端而言，只有 Core 會執行工具、呼叫模型、寫入
工作階段或評估策略。原生 Rust TUI 和 Tauri GUI 的 Rust 後端都使用 `kl-sdk`；無介面
用戶端也可以直接使用 `kl-sdk` 發起請求並呈現事件。

正式桌面用戶端是 `gui/` 中的 Tauri 2 應用程式：前端使用 React/Vite，Rust 後端透過
`kl-sdk` 連接 Core。舊版 Avalonia 實作保留在 `gui/`，僅供參考，不參與正式建置與發行。

GUI 的內建終端機是例外：它是由用戶端直接啟動的使用者互動式 Shell，不受 KL
沙箱、核准或稽核保護。

## Rust 分層

| 層 | 職責 |
|---|---|
| `kl-protocol` | JSON-RPC 訊息、事件、錯誤和 DTO |
| `kl-core` | 伺服器、工作階段、協調和擴充裝配 |
| `kl-agent` | 與模型無關的回合迴圈、工具調度和內容壓縮 |
| `kl-provider` | OpenAI 相容、Anthropic 和 Responses 適配器 |
| `kl-tools` | 內建工具和統一執行管線 |
| `kl-policy` | 路徑、命令、外掛和核准決策 |
| `kl-sandbox` | Windows AppContainer、Linux bubblewrap 和 macOS Seatbelt |
| `kl-store` | 工作階段中繼資料、事件日誌和投影 |
| `kl-audit` | 附加式 JSONL 稽核和 SQLite 查詢索引 |
| `kl-plugin-host` | Sidecar/WASM 監督和完整性檢查 |
| `kl-exec` | 工具使用的命令規格與執行後端 |
| `kl-review` | 審查模式、嚴重層級與發現項目 |
| `kl-index` | 倉庫符號索引與索引檔案 |
| `sdk/` (`kl-sdk`) | Rust 傳輸、握手、工作階段生命週期、重連和 C ABI |
| `kl-tui` | 基於 `kl-sdk` 的原生 Ratatui 終端機介面 |

## 用戶端

- `kl-sdk` 提供原生 Rust 傳輸、請求/回應、工作階段狀態和事件串流，原始碼拆分為
  `client`、`session`、`protocol` 和 `ffi` 模組。
- `kl-tui` 提供 Ratatui 終端機聊天介面、核准和斜線命令。
- `gui/` 是正式 Tauri 2 + React/Vite 桌面用戶端；`gui/src-tauri/src/`
  中的 Rust 後端透過 `kl-sdk` 連接 Core，並向 React 前端傳送事件。
- `gui/` 是舊版 Avalonia + C# 橋接參考專案。

## 協定與工作階段

- 每行一則 JSON-RPC 2.0 訊息，透過 stdio 或本機具名管線/UDS 傳輸。
- `kl.handshake` 在工作階段方法前協商協定版本。
- Core 依工作階段傳送帶遞增 `seq` 的事件；用戶端用 `session_id + seq` 去重。
- `session.attach` 重播已儲存事件並訂閱即時事件。
- 工作階段租約允許一個寫入者，其他用戶端以唯讀觀察者身分連線。
- 選用的 TCP/TLS 遠端 Core 使用端點、權杖和憑證指紋設定。

## 延伸閱讀

- [安全模型](/zh-tw/reference/security/)
- 儲存庫文件 `docs/architecture/overview.md`
- `crates/README.md` 中的各 crate 職責