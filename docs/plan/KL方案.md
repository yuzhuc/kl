# KL 方案

> 产品与工程总览 + 新对话交接说明。最后更新：2026-12-24。
> 仓库根目录 `D:\kl`。细节以 [`README.md`](../../README.md) 与 [`docs/`](../../docs/README.md) 为准；本文只给全貌、硬边界、当前状态与优先级。

## 1. 一句话

KL 是一个**本地优先的 AI 编码代理**：Rust 核心（`kl-core`）负责会话、Agent 循环、策略/批准、沙箱、工具执行、provider 调用、审计与持久化；原生 Rust TUI（`tui/`）和 Tauri GUI（`gui/`）都只是 JSON-RPC 客户端，通过 Rust SDK（`sdk/`，`kl-sdk`）访问 Core，不自己执行工具或调用模型。

## 2. 技术决策

- **正式 GUI**：`gui/` —— Tauri 3 alpha + `tauri-runtime-cef`（内嵌 CEF/Chromium）+ React/Vite + Zustand 前端 + Rust 后端。旧 `gui/`（Avalonia + C# 桥接）只作只读参照，不进入正式构建、测试和发布。
- **SDK**：唯一实现是 Rust `sdk/`（`rlib` + `cdylib`）；旧的 C# SDK / 桥接 / C# TUI 已从正式代码移除，不要再恢复。
- **TUI**：`tui/`，Rust + Ratatui，直接依赖 `kl-sdk`。
- **运行时**：产品不依赖 Python / Node / .NET；Python 3.11+ 仅用于开发脚本与校验，Node 22+ 仅用于构建 `gui/`。
- **数据目录**：统一 `%USERPROFILE%\.kl`（`~/.kl`），不引入 AppData 应用数据目录。GUI 本地状态在 `~/.kl/gui/state.json`；会话/事件/配置由 Core 管理；密钥在 `~/.kl/credentials`（GUI 不展示明文）。
- **构建**：`python scripts/build.py` 跑检查并构建 `kl-core`、`kl-sandbox-runner`、TUI 与 Tauri GUI，发布到 `bin/gui`、`bin/tui`；缓存留在 `target/` 与 `gui/src-tauri/target/`。
- **发布平台**：Windows 与 macOS 发布 GUI，Linux 只发布 TUI/Core。

## 3. 不可破坏的边界与原则

- Core 不依赖 UI；GUI/TUI 不实现 Agent Loop、工具执行、Policy、Sandbox、Audit 或 Provider 调用。
- 客户端只通过 `kl-sdk`（Tauri 后端经 `gui/src-tauri/src/core.rs`，TUI 直接依赖）发起会话、事件、审批、历史和自动化请求；不直接读写 Core 管理的 session/event/config 私有文件。
- Core 是唯一执行工具、调用 provider、写会话、评估策略的进程；API key 由 Core 管理，GUI 只显示“是否已配置”，不读取 `credentials/*.key`。
- 本地执行、显式批准、上下文有界、工具调用可审计、provider 中立。
- 未知模型价格不臆造；高风险动作需要批准，批准可只对当前会话生效（`allow_session`）。
- 不新增账号系统（登录、注册、OAuth、设备配对）；旧 GUI 的本地 Provider API Key、远程 Core 地址与 TLS 指纹配置保留。
- 原生实现优先，避免补丁式堆叠和单文件巨石；非平凡逻辑要有测试。

## 4. 进程架构与协议

```text
TUI (tui/)         GUI (gui/)        Headless / CI
    \                    /                       |
     +---------- kl-sdk (Rust) ----------------+
                       |
          JSON-RPC 2.0 / stdio 或本地 socket
            （可选 TCP/TLS 远程 Core）
                       |
                Rust Core (kl-core)
     protocol / sessions / events / audit
     agent / tools / policy / sandbox
     providers / skills / hooks / MCP / plugins
                       |
       Provider APIs (OpenAI 兼容、Anthropic ...)
```

- **协议**：一行一个 JSON-RPC 2.0 消息；`kl.handshake` 协商版本；事件带每会话递增 `seq`。
- **传输**：stdio 子进程、本地 Windows named pipe / Unix UDS，或 TCP/TLS（`--token`、证书指纹固定）。
- **会话**：`session.attach` 回放 + 实时订阅；`session.lease` 保证单写者，其余客户端为只读观察者；支持 resume、fork、compact、rewind。
- **去重与重连**：客户端按 `session_id + seq` 去重，重连从 `LastSeq` 继续。
- **后台 daemon**：`kl-core --daemon` 脱离 UI，`server.json` 发现 endpoint，单实例复用，`kl.shutdown` 本地关闭；`kl-sdk` 发现已有实例或自动启动，Tauri 后端经它连接。Tauri GUI 已接入托盘、关闭隐藏、彻底退出、单实例和登录启动。

## 5. 仓库地图

| 路径 | 作用 |
|---|---|
| `crates/kl-core` | 核心服务器、后台 daemon、会话、Agent 编排、扩展接线 |
| `crates/kl-agent` | provider 中立的回合循环、工具分发、压缩、重试 |
| `crates/kl-provider` | OpenAI Chat / Responses、Anthropic 适配器与模型元数据 |
| `crates/kl-tools` | 内置工具（文件、搜索、shell、git、worktree、job、subagent、memory、todo、ask_user、web_fetch） |
| `crates/kl-policy` | 动作/资源策略、阶段权限 |
| `crates/kl-sandbox` | Windows AppContainer、Linux bubblewrap、macOS Seatbelt |
| `crates/kl-store` | 会话元数据、状态投影、事件日志 |
| `crates/kl-audit` | JSONL 审计 + SQLite 查询索引 |
| `crates/kl-review` | diff/安全审查、可选模型审查 |
| `crates/kl-index` | 浅层仓库索引、测试选择提示 |
| `crates/kl-plugin-host` | sidecar / WASM 插件宿主、完整性校验 |
| `crates/kl-exec` | 进程启动、超时、取消、有界输出 |
| `crates/kl-protocol` | 协议 DTO、方法、错误、事件 schema |
| `sdk/` | Rust 客户端 SDK（唯一实现）：`client/`、`session/`、`protocol/`、`ffi/` |
| `tui/` | 原生 Rust Ratatui 终端客户端 |
| `gui/` | 正式 Tauri 3 + CEF + React/Vite GUI |
| `gui/` | 旧 Avalonia + C# 桥接参考项目，不参与正式构建 |
| `schemas/`、`tests/fixtures/` | 协议与插件 JSON schema、共享夹具 |
| `tests/benchmarks/` | 验收任务与工作区 |
| `scripts/` | 构建、打包、协议/文档/i18n 校验、基准、演示与冒烟 |
| `docs/` | 架构、安全、插件、GUI 与 ADR 文档 |
| `docs/plan/` | 产品总览与迁移计划（见 §9） |

## 6. 当前状态

- `kl-core`、`kl-sdk`、`tui/`、`gui/` 均已接入正式构建与发布路径；release 归档含 win-x64、win-arm64、osx-arm64 的 GUI，Linux（x64/arm64）只含 TUI/Core。
- **Tauri GUI**：旧 `gui/Kl.Gui` 功能面已迁移（23 个设置分页、动效对齐、i18n、托盘/单实例/开机启动、CEF 浏览器与终端、无边框窗口缩放等）；剩余差异、验证快照与下一步见 [`gui-tauri迁移与剩余差异.md`](gui-tauri迁移与剩余差异.md)，子系统台账见 [`../../docs/gui/tauri-parity.md`](../../docs/gui/tauri-parity.md)。
- **Codex Core/CLI/TUI 迁移**：持续进行中；计划、已落地批次与边界见 [`codex全量迁移方案.md`](codex全量迁移方案.md)。
- 其它已实现：Windows AppContainer / Linux bubblewrap / macOS Seatbelt 沙箱；MCP 客户端（stdio + Streamable HTTP）；sidecar/WASM 插件宿主与完整性校验；JSONL 审计 + SQLite 查询索引。

## 7. 当前优先级与已知缺口

**P0**

- release 流程接入主测试门禁：`.github/workflows/release.yml` 目前直接打包，未跑 `cargo test` / `npm test` / Tauri 后端测试（CI 已覆盖）。
- 有真实凭据时完成 Provider / MCP live smoke；无凭据时保持 pending，不伪造通过。
- GUI：真实会话端到端回归、最大化/全屏/多 DPI 缩放、终端聚焦快捷键与字体实时更新、Reduce Motion 全链路（细项见 gui 清单）。

**P1**

- GUI：面板动画中途反向/回弹与 CEF 遮挡、Plugins “添加”下拉语义、CEF 子 WebView 隐藏/恢复、逐页深浅主题截图回归。
- TUI/Core：Codex 迁移剩余项（见 [`codex全量迁移方案.md`](codex全量迁移方案.md) 第 6 节）。

**P2**

- 自动更新 / 热更新与外部资源热加载（见 [`up.md`](up.md)）。
- Prompt caching、Git snapshot/rewind/revert；MCP resources/prompts/OAuth；Provider Realtime/音频、图片生成。
- `request_permissions` 目前只实现本地单工作区环境；Guardian / 自动审查与 Codex 多环境执行器尚未迁移，`strict_auto_review` 不伪造自动审查。
- 会话 `rewind` 不撤销工具副作用；fork 会话不带事件；Windows AppContainer 下 PTY fail closed。
- GUI/SDK/插件拆仓。

## 8. 验收命令

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p kl-sandbox --bins
cargo test --workspace
cd gui; npm test; npm run build
cargo test --manifest-path gui/src-tauri/Cargo.toml
python scripts/check_protocol.py
python scripts/check_docs.py
python scripts/build.py
```

完整 workspace 测试前先 `cargo build -p kl-sandbox --bins`，否则 Core 的 sandbox 集成测试可能找不到 `kl-sandbox-runner.exe`。

托盘验收：关闭窗口后 core 仍存活、托盘可再次唤出；托盘“退出 KL 后台”后 `~/.kl/server.json` 被删除、core 与 UI 都退出。

## 9. 文档入口

| 文档 | 用途 |
|---|---|
| [`README.md`](../../README.md) | 仓库总览、构建与运行入口 |
| [`docs/README.md`](../../docs/README.md) | 文档索引 |
| [`docs/architecture/overview.md`](../../docs/architecture/overview.md) | 进程模型、传输、协议与会话 |
| [`docs/gui/mvp-spec.md`](../../docs/gui/mvp-spec.md) | Tauri GUI 实现契约与 Core 接口 |
| [`docs/gui/tauri-parity.md`](../../docs/gui/tauri-parity.md) | GUI 子系统迁移台账（Avalonia → Tauri） |
| [`gui方案.md`](gui方案.md) | Codex Desktop 对齐的 GUI 设计规范与证据基线 |
| [`gui-tauri迁移与剩余差异.md`](gui-tauri迁移与剩余差异.md) | GUI 迁移结果、剩余差异与验证清单 |
| [`codex全量迁移方案.md`](codex全量迁移方案.md) | Codex Core/CLI/TUI 迁移基线与进度 |
| [`up.md`](up.md) | 热更新计划（草案） |

## 10. 开发约定

- 未经明确要求不要 commit / push。
- 不打印、缓存或提交 `.env`、`credentials/*.key`、auth/session 内容。
- 改 provider 配置必须经过 Core RPC 或明确的配置编辑，并保留用户已有设置。
- 新依赖先确认；能用现有实现就不要加抽象。
- 非平凡逻辑要有测试；改动后运行对应测试及 `check_docs.py` / `check_protocol.py`。
- 日常开发保持 `sdk/`、`tui/`、`gui/src-tauri/` 的模块边界，不要再把所有逻辑塞回单文件。
- 不要杀用户已打开的 GUI 进程；隔离验证只停本轮自己启动的实例。