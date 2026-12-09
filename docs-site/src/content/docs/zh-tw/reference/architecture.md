---
title: 架構
description: KL 如何隔離 Rust Core、C# 用戶端和模型供應商。
sidebar:
  order: 1
---

## 程序模型

```text
TUI（C#）       GUI（C#）       無介面 / CI
    \              |              /
     +--------- Kl.Client -------+
                    |
        JSON-RPC 2.0 / stdio 或本機通訊端
                    |
              Rust Core（kl-core）
   工作階段 / 代理 / 工具 / 策略 / 沙箱 / 稽核
                    |
        模型 API、MCP 伺服器和外掛
```

Rust Core 是可信任的執行邊界。對協定用戶端而言，只有 Core 會執行工具、呼叫模型、
寫入工作階段或評估策略。C# TUI、GUI 和無介面用戶端透過 `Kl.Client` 發起請求並
呈現事件。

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

## C# 用戶端

- `Kl.Client` 提供傳輸、請求/回應、工作階段狀態和事件串流。
- `Kl.Tui` 提供 Terminal.Gui v2 聊天介面、核准和斜線命令。
- `Kl.Gui` 是 Avalonia 桌面用戶端，提供工作階段、工具活動、模型控制、設定、
  瀏覽器面板和本機終端機分頁。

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
