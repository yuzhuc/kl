---
title: 設定與維運
description: KL home 目錄、執行階段設定、診斷、限制和備份說明。
sidebar:
  order: 2
---

## KL home

除非傳入 `--home`，KL 會將使用者狀態儲存在 `~/.kl`：

| 路徑 | 內容 |
|---|---|
| `config.toml` | 模型供應商、模型、代理、策略、沙箱和審查設定 |
| `credentials/` | Core 管理的模型金鑰和遠端 Core 權杖 |
| `agents/` | 自訂代理預設集 |
| `skills/` | 使用者層級技能 |
| `mcp.toml` | 啟用的 MCP 伺服器 |
| `sessions/` | Core 管理的工作階段資料和事件日誌 |
| `gui/state.json` | GUI 工作區、版面、自動化和連線設定 |
| `gui/webview2/` | 內建瀏覽器設定，可安全重建 |
| `plugins/` | 共用本機外掛目錄 |
| `logs/core.log` | 背景本機 Core 日誌 |
| `server.json` | 本機或遠端端點探索資訊 |

工作區中的 `AGENTS.md`、`.kl/memory/` 和專案技能會依工作階段選擇的工作區探索。

## 執行階段覆寫

| 設定 | 用途 |
|---|---|
| `--home <path>` | 使用獨立的 KL home；遠端部署必須設定 |
| `--config <path>` | 使用指定設定檔啟動 Core |
| `KL_CORE_PATH` | 讓元件建置連線到指定 `kl-core` |
| `KL_CORE_ENDPOINT` | 使用 `tcp://`、`tls://` 或 `host:port` 連線遠端 Core |
| `KL_CORE_TOKEN` | 授權非回送遠端 Core 連線 |
| `KL_CORE_TLS_FINGERPRINT` | 固定驗證遠端 Core 憑證指紋 |

環境變數會覆寫 GUI 中儲存的連線設定，適合一次性工作階段。已探索的遠端端點連線
失敗時不會回退到本機 Core。

## 本機 Core 生命週期

GUI 會啟動背景 `kl-core --daemon`。關閉視窗會將 GUI 隱藏到系統匣，Core 繼續為同一
home 中的用戶端服務。系統匣結束操作會送出 `kl.shutdown` 並停止它。

背景 Core 會在 KL home 下寫入 `server.json` 和 `logs/core.log`。端點名稱由 KL home
衍生，因此不同 home 不會衝突。同一個 home 一次只能執行一個 Core。

## 診斷

```bash
kl doctor
kl --version
kl chat --workspace .
```

常用檢查：

- `kl doctor` 檢查本機執行階段、設定和 Core 連線。
- `kl.handshake` 傳回協商後的協定版本。
- `server.info` 報告目前端點和傳輸方式。
- 稽核記錄隨工作階段儲存；JSONL 是事實來源，SQLite 是查詢索引。
- GUI 設定頁顯示 Core 版本、協定、模型供應商/模型、金鑰是否已設定、Core 路徑和
  KL home。

## 容量與行為限制

- 遠端 Core 最多接受 64 個並行 TCP/TLS 連線。
- 每個用戶端有 1024 行輸出事件佇列；讀取過慢的用戶端會中斷，並可從最後序號重連。
- TLS 寫入和刷新逾時為 30 秒。一般 TCP 沒有寫入逾時，不受信任網路必須使用 TLS。
- 一個 home 只能有一個 Core；兩個服務共用 home 會競爭工作階段儲存。
- 一個工作階段只有一個寫入租約，其他用戶端以唯讀觀察者身分連線。
- `kl.shutdown` 只在本機具名管線或 UDS 上接受。
- GUI 內建終端機不受 Core 策略、沙箱和稽核保護。

## 備份與還原

複製工作階段資料前先停止 Core。應備份整個 KL home；至少同時備份 `config.toml`、
`sessions/` 和 `credentials/`。憑證屬於敏感資料，備份必須加密並限制存取。

還原 home 時，Core 的協定範圍必須能夠讀取原工作階段。保留上一版發行套件，直到
新 Core 成功啟動並至少開啟一個工作階段。

## 延伸閱讀

- [部署指南](/zh-tw/guides/deployment/)
- [架構](/zh-tw/reference/architecture/)
- [安全模型](/zh-tw/reference/security/)