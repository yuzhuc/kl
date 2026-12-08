---
title: 安全模型
description: KL 的策略、核准、沙箱、憑證和稽核邊界。
sidebar:
  order: 3
---

KL 將 Rust Core 視為可信任邊界。用戶端可以請求操作，但只有 Core 會評估策略、取得
核准、呼叫沙箱並寫入稽核記錄。

## 權限模式

| 模式 | 行為 |
|---|---|
| `ask` | 敏感操作需要核准 |
| `plan` | 禁止寫入和 Shell 操作 |
| `acceptEdits` | 自動核准編輯，Shell 和外掛仍需核准 |
| `dontAsk` | 未被拒絕的操作無需互動確認 |
| `auto` | 使用已設定的自動核准策略 |
| `read-only` | 只允許讀取操作 |

核准結果包括 `allow`、`deny` 和 `allow_session`。`allow_session` 會在目前工作階段
記住該規則。

## 路徑和命令安全

- 路徑基於正規化工作區解析，除非明確授權，否則必須位於允許的根目錄內。
- `.env`、憑證、`.ssh`、`.aws`、`.gnupg` 和 `.git` 等敏感路徑會被拒絕或要求核准。
- Shell 命令在核准前會經過命令模式檢查。
- Git 寫入需要核准；唯讀檢查會被單獨辨識。
- `web_fetch` 需要設定允許清單，並拒絕回送、私有、連結本機、多播和帶 userinfo
  的 URL，包括重新導向目標。

## 沙箱後端

`strict` 是預設沙箱模式。它要求真實作業系統後端；後端不可用時會拒絕執行。

| 平台 | 後端 | 主要控制 |
|---|---|---|
| Windows | AppContainer | 工作區授權、子程序 Job Object、回送隔離 |
| Linux | bubblewrap | 唯讀主機、可寫根目錄、命名空間和網路隔離 |
| macOS | Seatbelt | 預設拒絕設定、授權根目錄和網路策略 |

Shell 命令和 MCP 伺服器程序都透過目前沙箱執行。無法包裝的後端會拒絕 PTY 請求，
包括 Windows AppContainer。

## 憑證與稽核

模型 API 金鑰只存放在 `~/.kl/credentials/<provider>.key`，由 Core 讀寫。用戶端透過
`provider.set_api_key` 提交新金鑰，只能看到金鑰是否已設定。

每次工具請求都會產生稽核記錄和持久化工作階段事件。策略拒絕會發出
`sandbox.violation`；核准會發出 `tool.approval.requested` 和
`tool.approval.resolved`。

## 已知限制

- GUI 內建終端機不受 Core 策略、沙箱和稽核保護。
- MCP 伺服器使用 Core 啟動時的工作區，而不是每個工作階段獨立的工作區。
- 真實模型和 MCP 煙霧測試需要憑證或本機伺服器。
- DNS 重綁定防護基於請求前解析。

## 延伸閱讀

- 儲存庫文件 `docs/security/policy.md`
- 外掛契約 `docs/plugin-api/README.md`
