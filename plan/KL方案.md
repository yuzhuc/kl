# KL 方案 V15

> 更新日期：2026-11-30
>
> `dev` 基线：`55128de`；仓库根目录为 `D:\kl`
>
> 说明：本文件是产品总方案；具体界面与交互见 `plan/UI方案.md`，GUI 技术契约见
> `docs/gui/mvp-spec.md`，热更新见 `plan/up.md`。

---

## 1. 产品定位

KL 是一个本地优先的 AI 编程代理，由 Rust 可信内核与 C# 客户端组成：

- `kl-core`：会话、Agent Loop、Provider、Tool、Policy、Sandbox、Audit、MCP、插件和持久化。
- `Kl.Client`：Rust Core 的共享 C# 协议客户端。
- TUI：Terminal.Gui 终端客户端。
- GUI：Avalonia 桌面客户端，视觉和交互以 Codex Desktop 为参考。

产品目标不是做一层“套壳聊天框”，而是让 GUI/TUI 都成为同一 Core 协议之上的正式客户端。

---

## 2. 架构与不可破坏边界

```text
TUI ─┐
GUI ─┼── Kl.Client ── JSON-RPC ── kl-core ── Provider / Tools / Policy / Sandbox
SDK ─┘
```

必须保持：

- Core 不依赖 UI。
- GUI/TUI 不实现 Agent Loop、工具执行、Policy、Sandbox、Audit 或 Provider 调用。
- GUI/TUI 只通过 `Kl.Client` 发起会话、事件、审批、历史和自动化请求。
- 客户端不直接读取 Core 管理的 session/event/config 私有文件。
- 产品运行时不依赖 Python；Python 只用于构建、检查、打包和 benchmark。
- 用户数据统一位于 `%USERPROFILE%\.kl`，不得重新引入 AppData 应用数据目录。
- 本地构建使用 `python scripts/build.py`；缓存留在仓库 `target/` 与项目 `bin/obj`，
  最终产物发布到仓库内 `bin/`（默认 self-contained，MSVC CRT 静态链接）。
- 业务代码不依赖 `VCRUNTIME140.dll` 之类的额外系统组件。

---

## 3. 当前状态

| 模块 | 状态 | 说明 |
|---|---|---|
| Rust Core | 可用 | 13 个 crate；会话、Agent、工具、策略、沙箱、审计、本地多客户端传输和后台 daemon 已实现 |
| `Kl.Client` | 可用 | stdio、本地 server、后台 core 启动、attach/replay、LastSeq 重连、writer lease、observer |
| TUI | 可用 | Terminal.Gui 2 客户端；命令、审批、历史和 server 模式已接入 |
| GUI | 可用，持续美化 | Avalonia 12.1.4；Core 协议客户端；Codex 风格三栏、会话树、聊天活动行、标尺、设置与项目页、托盘和开机启动已实现 |
| 后台运行 | 可用 | `kl-core --daemon` 脱离 UI、`server.json` 发现、单实例复用、`kl.shutdown` 本地关闭；关闭窗口驻留托盘 |
| GUI 测试 | 通过 | 322 GUI + 68 Avalonia headless passed；TUI 55 passed |
| 本地构建 | 可用 | 默认 self-contained（含 .NET 10 运行时），静态 MSVC CRT；GUI/TUI 发布到 `bin/` |
| 正式发布 | 部分完成 | release 归档已包含 GUI（win-x64/win-arm64/osx-arm64）和 `kl-sandbox-runner.exe`；release 尚未接测试门禁；Linux 包暂不含 GUI；真实 Provider/MCP live smoke 仍待凭据 |

最近一批工作集中在：

- 后台 core 与托盘：`--daemon` 脱离 UI、按 home 隔离 endpoint、单实例复用；
  关闭窗口只隐藏，托盘点击切换显示/置顶，退出菜单先停 core 再退出 UI。
- 跨平台开机启动：Windows HKCU Run、Linux autostart、macOS LaunchAgent（`--tray`）。
- Codex 风格左侧 rail、会话侧栏和可拖拽宽度。
- 项目、置顶、分组、搜索、拖拽排序、悬浮预览卡和 section menu。
- 聊天页颜色、字体、气泡、composer 和 Markdown 代码块对齐。
- 工具调用活动行、Shell 展开面板、命令 chip 和状态 badge。
- 对话标尺、hover 预览、当前轮高亮和滚动联动。
- 设置页、项目页、插件页和自动化页的统一页面结构。
- composer 的模型 chip 与四档推理强度滑杆，按轮写入 Core。

---

## 4. 已实现能力

### 4.1 Core / 协议

- Provider-neutral Agent Loop。
- 文件、搜索、Shell、Git、worktree、job、subagent、memory、todo、ask_user、web_fetch 等工具。
- 统一 Tool Pipeline：校验、Hook、Policy、审批、Sandbox、执行、结果边界和 Audit。
- 会话持久化、resume、fork、compaction、memory 和审批规则。
- 本地 server：attach/replay、seq 去重、断线重连、单 writer、多 observer。
- 后台进程：`kl-core --daemon` 独立于 UI 运行，`server.json` 发现 endpoint，
  已运行实例直接复用；`kl.shutdown` 仅本地传输可用并清理 endpoint 文件。
- Windows AppContainer、Linux bubblewrap、macOS Seatbelt 沙箱边界。
- MCP server 通过 SandboxManager 启动。
- `skill.list` / `skill.get` 技能发现与正文读取。

### 4.2 GUI

- Core 会话：新建、恢复、列表、搜索、重命名、删除。
- 流式聊天：assistant/reasoning/tool/error 事件和 usage/cost。
- 审批三决定：`allow`、`allow_session`、`deny`。
- Codex 风格活动行：单工具内联，多工具按 `CallId` 分组，Chevron 动画，Shell 展开面板。
- Markdown：代码块、inline code、复制/换行操作和亮暗层级。
- 对话标尺：每轮标记、滚动当前轮高亮、hover 预览、跳转与固定标记。
- 侧栏：项目树、最近会话、置顶区、拖拽排序、预览卡和右键 section menu。
- composer：`/` 命令菜单、`@` 文件菜单、三档权限胶囊和推理强度滑杆。
- 页面：聊天、项目、插件、自动化、设置。
- 数据目录：`~/.kl/gui/state.json`、`~/.kl/plugins`、Core 管理的 `~/.kl/sessions`。
- 托盘与生命周期：关闭窗口隐藏 UI，core 继续运行；托盘点击显示/置顶或隐藏；
  “退出 KL 后台”停止 core 后退出 UI；可选开机启动（Windows/Linux/macOS）。

### 4.3 构建与数据

```text
缓存：D:\kl\target、项目 bin/obj
输出：D:\kl\bin\gui、D:\kl\bin\tui
状态：%USERPROFILE%\.kl\gui\state.json
插件：%USERPROFILE%\.kl\plugins
会话：%USERPROFILE%\.kl\sessions（Core 管理）
密钥：%USERPROFILE%\.kl\credentials（GUI 不展示明文）
```

---

## 5. 当前优先级

### P0：发布与可验证性

1. release 流程接入主测试门禁：`release.yml` 目前直接打包，没有任何
   `cargo test` / `dotnet test` 步骤。
2. 决定 Linux 包是否纳入 GUI（目前只有 Windows 与 macOS 归档带 `--gui`）。
3. 有真实凭据时完成 Provider/MCP live smoke；无凭据时保持 pending，不伪造通过。

已完成：GUI 纳入 release archive、release bundle 带 `kl-sandbox-runner.exe`。

### P1：GUI 质量收口

1. transcript 虚拟化和大历史性能（标尺需先适配虚拟化容器）。
2. 标尺、活动行、拖拽和设置页的 UI 回归测试。
3. UI 方案第 8 节列出的交互缺口（技能启停、图片拖入、设置跨页搜索等）。

已完成：并发工具卡片按 `CallId` 配对、断线自动重连与 LastSeq 恢复、
Provider/模型/凭证编辑经 Core 协议、对话中切换模型与推理强度、
后台 core 与托盘驻留、跨平台开机启动。

### P2：后续能力

- GUI/SDK/插件仓库拆分。
- Prompt caching、Git snapshot/rewind/revert。
- MCP resources/prompts/OAuth。
- 跨平台桌面发布与自动更新（方案见 `plan/up.md`）。

---

## 6. 验收

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
dotnet build kl.sln
dotnet test kl.sln --no-build
python scripts/check_protocol.py
python scripts/check_docs.py
python scripts/check_i18n.py
python scripts/build.py
```

GUI 单独验收：

```powershell
dotnet test D:\kl\gui\Kl.Gui.Tests\Kl.Gui.Tests.csproj -c Release --nologo
dotnet test D:\kl\gui\Kl.Gui.HeadlessTests\Kl.Gui.HeadlessTests.csproj -c Release --nologo
D:\kl\bin\gui\kl.exe
```

托盘验收：关闭窗口后 core 仍存活、托盘可再次唤出；托盘“退出 KL 后台”后
`~/.kl/server.json` 被删除、core 与 UI 都退出。

---

## 7. 文档入口

| 文档 | 用途 |
|---|---|
| `plan/KL方案.md` | 产品总方案、阶段、风险和验收 |
| `plan/UI方案.md` | GUI 视觉、布局、交互和 UI 验收 |
| `plan/up.md` | 热更新（增量下载、core 热重启、插件热重载）计划 |
| `README.md` | 仓库总览与开发入口 |
| `gui/Kl.Gui/README.md` | GUI 代码边界和功能说明 |
| `docs/gui/mvp-spec.md` | GUI 技术规格、事件契约和阶段状态 |
| `docs/architecture/overview.md` | Core/Client/TUI/GUI 系统架构 |
