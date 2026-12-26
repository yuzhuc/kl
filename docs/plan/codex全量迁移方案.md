# Codex CLI/TUI 全功能迁移与 KL 扩充方案

> 状态：复审后的实施基线；T0/T1、T2 首批/第二批/第三批、Goal/Persistent、后台进程管理、完整 vt100 后台终端 Pane 与事件流、跨会话正文搜索与可重建持久化索引、上下文预算/来源/new-context、生命周期 Hooks/hook.list/`/hooks`、MCP stdio/Streamable HTTP 会话级客户端/资源/模板/Prompt/状态/热重载/上下文注入/资源订阅、`mcp.event` 瞬态事件流、目录热刷新/自动工具注册与资源更新重注入、持久化子代理与侧对话 `/side`/`/btw`、Agent Command Center（`/agents`、`kl agents`、pin/hide/stop）、可配置 `/statusline`/`/title`、`--no-alt-screen` 原生 inline scrollback 与 raw output 配置、屏幕阅读器一次性探测与 reduced-motion 默认值、transcript 稳定前缀缓存与视口窗口化、transcript 字符/单词/整行键盘与鼠标多粒度选区（Unicode 字素/宽字符高亮、跨行复制、历史分页 anchor 重定位）、`kl exec --json` 类型化 JSONL、Core 类型化 Item 查询/精确游标分页与 TUI 历史/预览回放、`exec resume|fork|review`/`--last`/`--all`/`--ephemeral`、ephemeral 内存会话、execpolicy 前缀规则/宿主解析/`kl execpolicy check`/前缀审批持久化、项目信任查询/TUI 首次确认与 `.kl/rules` 祖先层加载、CLI `features`/`debug`、stdin/schema 输入、Markdown 表格/代码高亮/嵌套与任务列表/行内强调与链接、Vim 计数/`f/F/t/T`/替换/搜索/operator/文本对象/dot repeat、引用式链接/脚注/数学/Mermaid 文本降级、工具搜索/延迟加载、`request_permissions` turn/session 权限请求全链路、TUI `Ctrl+L` 清屏、`Alt+R` raw output、`Alt+.`/`Alt+,` effort 快捷键与可配置 `toggle_vim_mode`、子代理活动流、持久化代理消息板、Provider 路由能力矩阵、原生/提示词降级结构化输出、真实 reasoning summary/verbosity、会话派生 Prompt Cache Key 策略与显式覆盖、per-turn Prompt Cache TTL、Codex 格式多文件 `apply_patch`、`view_image` 多模态工具结果持久化、OpenAI Responses hosted `web_search` 请求与进度 Item/TUI 工具 Cell 动效、`kl provider models` 与 TUI 模型发现选择/写回、空输入 `←` 打开 Agent Command Center、TUI `/config` 生成控制面板、本地终端完成通知、独立 `chat` keymap 上下文（`leader p` presets、effort 增减、permission 前后切换、`Ctrl+]` skip_question、可配置 `scroll_up/down` 与 `interrupt_turn`）及 `leader c` 主输入区聚焦、独立 `editor` keymap（17 动作、`kill_whole_line`/`yank`、共享 kill register、`Ctrl+A/E` 行边界与 Unicode 词边界）、Markdown 表格单元格级选区（`m` 标记、方向键跨格、三击整格、矩形拖拽、转义管道、Markdown 表格复制与空单元格保留）、bounded transcript 缓存与完整 resize/theme reflow（4096 行上限、旧视口按需重建）、活动内联折叠焦点（F4 详情与内联焦点、Enter/←→ 展开折叠、方向/PgUp/PgDn/Home/End 导航、Esc/普通输入释放）、transcript/Markdown 本地图片与 `view_image` 成功结果真实终端协议 raster（Kitty/iTerm2/Sixel、workspace 边界与稳定 ID）、`/tui` 下次启动 Fullscreen/Scrollback 持久化选择与 35 个 reduced-motion overlay 快照已落地
> 复审日期：2026-12-18  
> Codex 基线：`45b87b451a4770c15f586c16b14eadedf3765913`（2026-12-16）  
> KL 基线：`c4fad6d`  
> 范围修正：**只迁移 Core、CLI、TUI**。不做 Tauri、桌面 GUI、浏览器页面、CSS/DOM 动效或仅服务桌面 App 的协议  
> 目标目录：`D:\kl`

## 0. 复审方法与结论

本次重新按源码对照了 Codex 的 `cli`、`exec`、`tui`、`core`、`protocol`、`tools`、`hooks`、`skills`、`plugin`、`sandboxing`、`execpolicy`、`network-proxy`、`worktree`、`multi-agent`、`message-board`、`code-mode` 等实现，并对照了 KL 的 `crates/kl-*`、Rust SDK 与 `tui/`。

按当前枚举，Codex 约有 29 个 CLI 子命令、68 个 TUI 斜杠命令；KL 当前有 37 个 CLI 命令、66 个斜杠命令（含 T0/T1/T2 新增入口）。数量不是质量指标，但能说明差距主要集中在命令入口背后的 Core 能力，而不是先补花哨界面。

结论：

1. KL 不是空壳。Core、SDK、daemon、事件回放、writer lease、跨平台沙箱、审计、插件完整性、并行安全工具、上下文压缩、TUI 会话选择、队列编辑、回退、审批、附件、Vim/Keymap 和 Codex TUI 动效契约都已有基础，应保留并增强，不能推倒重写。
2. Codex 与 KL 最大的差距是 **Core 的类型化状态机和完整运行时**：Codex 把 Turn 产出建模为稳定 `TurnItem`，KL 仍主要依赖基础 `CoreEvent`，由 TUI 在客户端拼装工具/消息状态。
3. CLI/TUI 的主要缺口是完整 Provider 能力声明和更深的 TUI/平台收口；`kl exec --json` 已补上 Codex 风格的 JSONL 与类型化 Item 事件，MCP 资源订阅事件流、子代理活动流与代理消息板已接通。
4. 需要改进而不只是“加功能”的地方：审批与沙箱仍混在一个枚举中、Turn Item 尚未统一、CLI 手写解析器难以表达复杂约束、TUI 每帧重建全部 transcript；队列、子代理取消和 `agents` 语义已修正。
5. 不应移植 Codex 的账号、云服务、桌面 App 管理和完整 app-server 对外协议。KL 只保留 TUI/CLI 真正消费的本地协议，并继续使用已有的 daemon、lease、replay 和多客户端机制。

## 1. Codex 与 KL 逐项对比

| 领域 | Codex 源码现状 | KL 现状 | 判断与动作 |
|---|---|---|---|
| 会话与历史 | Thread/Session、分页 Item、全文/出现位置搜索、队列、Goal、fork/revert、归档、侧对话、子代理会话 | 有 session rollout、列表/恢复/fork/rewind/归档/删除、prompt history 搜索、会话预览、跨会话正文搜索（实时内存 Session + 持久化内容索引回退、自动重建、分页、workspace/session/archived 过滤、UTF-8 匹配区间）、rollout 持久化队列、Goal、持久化侧对话和父子 Session；Core 新增 `session.item.list/read`、稳定 Item ID/状态/时间/revision/类型化 payload、实时 Turn 投影和精确游标分页，TUI 历史、回放、预览与向上加载直接消费 | **已落地**：以 rollout + live events 投影类型化 Item，`session.history` 保留兼容；后续补更多 Item 类型和持久化 Item 索引 |
| Turn 事件 | `turn.started/completed/failed` 与 `item.started/updated/completed`；CLI JSONL 复用同一模型 | `user.message/turn.delta/reasoning/tool.*/subagent.activity/turn.completed`；`kl exec --json` 已通过 `TurnItemProjector` 输出 Codex 风格 JSONL；Core 新增可查询 `SessionItem` 状态、revision、工具/文件变更/错误/压缩/子代理活动类型化投影，TUI 历史已复用；实时事件仍主要经 `CoreEvent` 推送 | **已扩充，继续改进**：保留 raw `event` 兼容，实时通知附带可选 `items`（`item.started/updated/completed`）；TUI transcript/工具/搜索/压缩/子代理已优先消费 Item，旧 Core 回退 raw；剩余审批/控制事件与更多 Codex Item 类型继续扩充 |
| Agent Loop | 队列/steer、持续 Goal、自动压缩、续接、Guardian、多代理、code mode、工具搜索 | 有重试、取消、并行安全工具、上下文压缩、角色路由、staged deep pipeline、Core 持久队列、活动 Turn steer、持久 Goal 与自动续跑；子代理同步只读；动态 MCP/插件工具默认延迟，模型先调用 `tool_search` 激活匹配工具，激活集合按会话持久化 | **保留强项并扩充**：持久化调度、长任务续接；不要把 KL 的流水线删掉 |
| 基础工具 | 统一 exec/PTY、写入 stdin/resize、apply patch、view image、web search、MCP resources、plan/goal、request permissions、tool search、code mode | 有 Codex 格式多文件 `apply_patch`（Add/Delete/Update/Move、`@@` context、`*** End of File`、端点模糊定位、行尾保留、多路径策略预检）、`view_image`（有界图片校验、`ToolImage`、`requires_vision` 门控与附件持久化）、OpenAI Responses hosted `web_search`（`search_tool` 能力门控，其他协议拒绝）、`request_permissions`（turn/session overlay、路径/特殊路径/glob deny/网络）、读/写/编辑、Grep/Glob、Shell、Git、worktree、Core 管理的后台 `job`/PTY 与实时输出事件、memory、todo、ask_user、web_fetch、skill、plugin、MCP tools/resources/templates/prompts/subagent；`tool_search` 按名称/描述/schema 激活延迟工具并返回 schema，未激活直调 fail closed | **已扩充/继续**：后台终端 Pane、read/event、工具发现、`apply_patch`、`view_image`、`request_permissions` 与 hosted `web_search` 请求、流式进度 Item（JSONL/历史/TUI）已落地；继续补结构化工具结果、图片生成和 code mode |
| 进程与后台任务 | 持久 PTY/process 管理、后台终端列表、输入、resize、终止和清理 | Core 已有共享 `ProcessManager`、`process.*` RPC、`process.event` 输出/状态通知、沙箱 PTY 与管道回退、`processes.json` 重启 `lost` 恢复；模型 `job` 与 TUI `/ps`、`/stop`、后台终端 Pane 共享同一进程表 | **已扩充/继续**：Pane 已支持 tail 捕获、vt100 屏幕仿真、滚动历史、真实终端按键/粘贴、resize、终止与重连补洞；后续继续补更丰富终端键位与跨 session 清理防护 |
| 权限与沙箱 | 审批策略、沙箱策略、网络访问分离；granular approval、execpolicy 前缀规则、宿主可执行文件解析、Guardian | 有跨平台沙箱、路径/网络策略、审批和审计；Codex 风格 `prefix_rule`/`host_executable`、严格优先级、Unicode 规范等价匹配、示例校验和 `kl execpolicy check` 已接入 shell/验证策略；审批支持 `allow_prefix`，将 Core 提议的前缀写入 `$KL_HOME/rules/default.rules` 并热更新当前策略；`request_permissions` grant 会求交、应用、持久化并驱动路径/网络/glob 沙箱策略；`ApprovalMode` 仍同时包含 Plan、ReadOnly、AcceptEdits、DontAsk、Auto | **已扩充/需改进**：拆分 `ApprovalPolicy`、`SandboxPolicy`、`NetworkPolicy`、Agent 模式和权限预设；继续补 granular approval、Guardian 与多环境权限预设 |
| Provider | 模型目录、能力描述、推理摘要、输出 schema、视觉/音频/Realtime、缓存、用量和错误分类 | 有 OpenAI Chat/Responses、Anthropic、重试/取消、推理档位、用量、模型目录、Provider 插件；路由能力矩阵已覆盖 tools/parallel_tools/vision/prompt_cache/reasoning_effort/reasoning_summary/output_verbosity/structured_output 并接入 `provider.list`、CLI/TUI；输出 schema、推理摘要、verbosity、会话级 `prompt_cache_key` 策略与 per-turn `prompt_cache_ttl` 按能力原生透传，其他路由明确走提示词降级或拒绝，图片输入与工具调用按能力 fail closed | **已扩充/继续**：能力矩阵、结构化输出、生成控制、缓存 key 策略与 TTL 已落地；继续补输入模态扩展与模型续接；不补账号登录型 Provider |
| 上下文 | AGENTS 层级与预算、Skills/Hooks/Memories/插件上下文、自动压缩、recap、context remaining、new context | 有 home/workspace AGENTS、Git 祖先链与 override、memory、skills、完整生命周期 Hooks、MCP `context_resources` 注入、custom instructions、个性化、自动压缩、recap、上下文预算/剩余量、保留历史的 new context 窗口边界和统一来源事件；TUI `/context`、`/new-context`、`/hooks`、`/mcp` 与 CLI `context`、`new-context`、`hooks`、`mcp` 已接通；AGENTS 根标记、fallback 文件名、总预算、home override 与 trust/rules 根边界可配置 | 仍可按需补更深目标文件目录级的动态指令加载 |
| MCP | rmcp 客户端、stdio/Streamable HTTP、工具/资源/模板/Prompt、状态、elicitation、热重载、事件流 | 本地 stdio 与 Streamable HTTP、工具、资源/模板、Prompt、能力/状态、基础 elicitation、会话头/protocol version、JSON/SSE、配置资源上下文注入、热重载、资源订阅、`mcp.event` 瞬态事件流、list_changed 目录热刷新/自动工具注册和 `resource_updated` 上下文重注入已落地；MCP 工具默认延迟并可由会话内 `tool_search` 激活；MCP 客户端按会话工作区惰性连接并隔离，`mcp.reload` 仅重载当前会话，工作区变更/归档/删除释放客户端；无会话查询使用 Core 工作区回退运行时 | **已落地**：会话级生命周期与工作区隔离完成；OAuth 不做 |
| Skills/Hooks/Plugins | Skills 根/启停、6 类生命周期 Hook、插件/本地市场/权限与来源、外部配置导入 | Skills 启停与额外根已落地；Hooks 支持 session_start/user_prompt_submit/pre_tool/post_tool/stop/subagent_stop、JSON 输入输出、拒绝与附加上下文；插件有 sidecar/WASM、签名校验、安装/重载/启停 | **扩充**：继续补插件卸载/检查/本地目录源和外部配置预览导入；保留 KL 的完整性优势 |
| 多代理与侧对话 | agent command center、side/btw、spawn/send/wait/resume/close/interrupt/list、消息板、子代理活动 | 持久化只读子 Session、父子关系、独立回放/Turn 状态、`subagent.spawn/list/get/message/wait/interrupt/close/resume`、CLI `subagent`、TUI `/subagent` 与 `/subagents` 已落地；同步 `subagent` 工具保留；持久化侧 Session、`session.side.start/list/close`、隐藏 reference-only 边界、Goal 隔离、TUI `/side` / `/btw`、Ctrl+C/Ctrl+/ 返回切换与 `/side close` 已落地；Agent Command Center 的父子层级分组、pin/hide/stop、resume/new task/new worktree/fork/rename/archive/delete 与 CLI `kl agents` 已落地；子代理 started/interacted/interrupted/completed 活动事件已进入 rollout、父会话 Item 历史、`exec --json`、CLI 与 TUI；持久化代理消息板以 Session 树隔离，提供频道/线程/搜索/分页/订阅/post/append 11 个延迟工具，通知按活跃 Turn steer、空闲 Session 入队 | **已扩充**：代理消息板与活动流已落地；保留只读子代理安全边界 |
| CLI | 约 29 个子命令；`exec` 支持 stdin、JSONL、schema、resume/fork、review、ephemeral、trust、worktree、output-last-message；`execpolicy check` | 37 个命令；有 chat/exec/resume/fork/search/context/new-context/hooks/queue/goal/review/doctor/provider/plugin/mcp/subagent/side/sandbox/worktree/daemon/features/debug/execpolicy 与 `agents [list|presets|pin|hide|stop|rename|fork|archive|unarchive|delete]` 等；`exec --json` 已输出类型化 JSONL，支持 stdin 追加提示、`--output-schema` 校验、`--skip-git-repo-check`、`--trust`、`exec resume|fork|review`、`--last`/`--all`/`--ephemeral`；`mcp` 支持 `list|inspect|reload|read|prompt|subscribe|unsubscribe|watch`，`subagent` 支持 `list|spawn|show|message|wait|interrupt|close|resume`，`side` 支持 `list|start|close`；手写解析器 | **继续扩充/改进**：补 `update`、`--search` 与迁移/兼容别名；改为强类型命令模型 |
| TUI 基础 | 68 个斜杠命令、侧对话、Goal/Persistent、后台终端、worktree、Hooks、export/raw/init/diff、命令预设、完整 Markdown/表格、图片、屏幕阅读器、title/statusline、inline 模式 | 66 个斜杠命令；`/tui` 下次启动模式选择与 `[ui] fullscreen_transcript` 持久化、`/agents` Agent Command Center（父子层级、分组、搜索、resume/new task/new worktree/fork/rename/stop/archive/delete/hide/pin）、`/statusline`/`/title` 配置持久化、`--no-alt-screen` 原生 scrollback 内联输出与 `[ui] raw_output_mode`、屏幕阅读器探测与 reduced-motion 默认值、稳定 transcript 增量缓存与只克隆可见视口、Markdown 表格单元格级选区/代码高亮/嵌套与任务列表/引用/粗斜体/删除线/链接/图片占位与 transcript 本地图片/`view_image` raster、会话选择、Core 持久队列/steer、Goal 面板/编辑/替换确认/自动续跑指示、Persistent 模型能力切换、两步 Esc 历史回退、空输入 `←` 历史预览、F3 Transcript 搜索、History Ctrl+R/Ctrl+S、`/search` 跨会话正文搜索浮层、`/context`、`/new-context`、`/hooks`、`/mcp`（服务器/工具/资源/模板/Prompt 与 `r` 热重载）、`/subagent`、`/subagents`（切换/续聊/打断/关闭）、`/side`、`/btw`（隔离侧对话、Ctrl+C 返回、Ctrl+/ 切换、关闭确认和状态栏标识）、`/keymap`、`/init`、`/export`、`/copy`、`/raw`、`/features`、`/daemon`、`/warnings`、`/ps`、`Enter` 打开后台终端 Pane、`/stop`、`/rollout`、`/diff`、`/worktree`、`/cd`、`/archive`、`/delete`、审批、用户输入、附件、Vim operator/文本对象/yank/paste、Markdown 表格/代码高亮、主题、Codex 动效契约和快照测试 | **保留并扩充**：让现有能力接 Core 新状态，补缺少的命令、侧栏、渲染和无障碍，不做桌面布局 |
| 上游追踪 | Codex 持续快速变化 | `tui/parity/codex-main.json` 已锁定 Codex TUI commit 和动效契约，`codex-tui-sync.mjs` 会检测漂移 | **需改进**：只跟踪动效不够；同时核对 CLI 子命令、斜杠命令、`TurnItem` 和协议能力清单 |

## 2. 修正后的迁移边界

### 2.1 纳入

- 交互式 `kl` / `kl chat`、`kl exec`/`kl run`、`kl review`、resume/fork/queue/archive/delete/unarchive。
- TUI 的会话、流式输出、工具活动、审批、用户问题、附件、搜索、转录、Keymap/Vim、主题、状态、模型/权限、Skills、Plugins、MCP、Hooks、Worktree、Review、多代理、后台终端、诊断和 `kl exec --json`。
- Core 的类型化会话/回合/Item、持久队列、steer、Goal、上下文、Provider 能力、工具生命周期、PTY、MCP、Hooks、多代理、安全策略、存储/恢复。
- 本地运行所需能力：doctor、sandbox/execpolicy、features/debug、daemon 生命周期、completion、update、导出/备份/迁移。
- Provider 明确提供能力时支持图片输入/生成、语音/Realtime 和浏览器/计算机控制；能力不足时在 TUI 中说明原因，不提供假功能。
- TUI 自身的终端动效继续遵循 `tui/parity/codex-main.json`：帧率限制、loading、shimmer、empty state、reduced motion。桌面 CSS/窗口动画不在范围内。

### 2.2 明确排除

- 登录、登出、OAuth/设备码、账号切换、ChatGPT 套餐、计费、额度、重置额度、账户用量、个人主页、工作区消息和云端通知。
- Codex Desktop App 启动、远程控制配对/中继、Cloud Tasks、Cloud Environments、Cloud Computer 和云同步。
- 依赖账号的 Apps/Connectors、云端插件分享、云端 Marketplace、MCP OAuth 和日志云上传。
- 仅桌面 App 使用的 `project/*`、`threadSection/*` 等完整 app-server 表面；如果 CLI/TUI 不需要，不复制到 KL 协议。
- Codex Desktop 的 Scheduled、Library、Images 画廊、窗口/浏览器动效等桌面产品能力。Codex TUI 内的图片工具和 `/voice` 不在此排除范围。

保留的配置能力不等于登录：

- Provider endpoint、API Key、请求头和模型配置。
- 远程 Core 的 token/TLS 指纹，以及系统里已有的 Git/SSH/`gh` 凭据。
- MCP 所需的静态环境变量或请求头。KL 不实现 OAuth 登录流，也不回显密钥。
- 为避免语义误导，`kl auth set` 应迁移为 `kl provider key set <id>`；旧命令可保留一个版本的弃用别名。

## 3. Core 与公开协议需要扩充什么

### 3.1 类型化 Turn/Item 是第一批工作

继续使用 KL 的 `session`、`turn` 命名和现有 daemon transport，不照搬 Codex 的 app-server 方法名。协议升级到 v2，新增稳定的 `Item`：

- `user_message`、`agent_message`、`reasoning`、`plan`、`tool_call`、`command_execution`、`file_change`、`mcp_tool_call`、`dynamic_tool_call`、`web_search`、`image_view`、`image_generation`、`subagent`、`approval`、`user_input`、`compaction`、`review`、`realtime`。
- Item 至少有 `item_id`、`session_id`、`turn_id`、`type`、`status`、`created_at`、`updated_at`、`revision`、类型化 payload。
- 事件分为 `item.started`、`item.updated`、`item.completed`、`item.failed`；工具进度、文件 diff、MCP 结果和子代理状态都在 Item 内，不再由 TUI 拼接散落事件。
- `session.history` 返回 Item 分页；新增 `session.search`、`session.item.list/read`、`session.queue.*`、`session.goal.*`、`session.side.start/list/close`、`session.agent.*`、`process.*`、`mcp.*`、`hook.*`、`feature.*`、`diagnostics.*`。
- 审批、权限升级、用户输入、MCP elicitation 和动态工具调用统一为 Core 向客户端发起的关联请求，客户端只按 request ID 回答；取消和超时必须产生唯一终态。
- 保留旧事件作为 v1 投影适配器，直到 SDK、TUI、CLI 和测试全部迁移。

当前已落地的 v1 增量（第二十三批）：`session.item.list` / `session.item.read` 返回 `SessionItem`，覆盖 `user_message`、`agent_message`、`reasoning`、`command_execution`、`tool_call`、`file_change`（含可选原始 diff）、`error`、`context_compaction`；Item 带稳定 `item_id`、`session_id`、可选 `turn_id`/`seq`、状态、时间、`revision` 和类型化 payload。Core 从消息投影与事件流构建 Item，包含尚无最终快照的活动 Turn；列表按 item ID 精确游标分页，避免同序号 Item 被切断。TUI 历史初始化、向上分页、回放和会话预览已改用该接口；`session.history` 继续保留为 v1 兼容路径。**已进一步落地**：Core 实时事件与 `session.attach` 回放携带 `item.*`，重启后 Hydrate 投影状态并在 rewind 重置；TUI 对现有 transcript/工具/搜索/压缩/子代理 Item 优先消费，旧 raw event 兼容回退。**尚未完成**：剩余 Codex Item 类型（FunctionCallOutput、DynamicToolCall、CollabAgentToolCall、ImageGeneration、review mode）、v2 快照协议与审批/控制事件完全 Item 化；Plan、Proposed Plan、HookPrompt、ImageView 与 MCP ToolCall 已落地。

当前已落地的 MCP 增量（第二十四批）：`mcp.resource.subscribe` / `mcp.resource.unsubscribe` 管理 URI 订阅并回传 `subscribed`；`mcp.inspect` 增加 `subscriptions` 列表。客户端 stdio 读取改为持续分发线程，id 响应/服务端请求进入活动请求，无 id 的 `notifications/resources/updated`、`notifications/resources/list_changed`、`notifications/tools/list_changed`、`notifications/prompts/list_changed` 持续转成临时 `mcp.event` 通知（`resource_updated`、`resources_list_changed`、`tools_list_changed`、`prompts_list_changed`），不写入 session rollout。Streamable HTTP 在首次订阅后打开 GET SSE 长连接，支持 `Mcp-Session-Id` / `MCP-Protocol-Version`、8MB 单事件上限、断线有界重连和 405 停止；POST SSE 内嵌通知也进入同一通道。配置的 `context_resources` 在服务器声明 `resources.subscribe` 时自动订阅；`mcp.reload` 释放旧客户端和订阅。CLI 新增 `kl mcp subscribe|unsubscribe|watch [timeout_ms]`，TUI `/mcp` 展示订阅、`s` 切换、列表变化自动 `mcp.inspect` 刷新，`resource_updated` 在 overlay 详情中标注。

当前已落地的 MCP 目录热刷新（第二十五批）：`resources/list_changed`、`tools/list_changed`、`prompts/list_changed` 在通知线程里标记对应服务器 dirty，并将脏服务器集合挂在 `McpRuntime` 共享锁上；Core 在每次 `dispatch` 顶部处理待刷新集合并对各连接器重新拉取受支持的工具、资源、模板和 Prompt，更新 `mcp.inspect` 计数与错误状态。工具列表刷新只替换该服务器的旧工具名，重新注册 `McpTool` 并保留现有生命周期 Hook 包装；TUI 的 `mcp.event` → `mcp.inspect` 路径和 `turn.start` 前的调度因此都会看到新目录。`mcp.reload` 仍用于配置/传输连接级重载。**尚未完成**：协议 v2 的订阅持久化/跨重连补洞。

当前已落地的 MCP 上下文热更新（第二十六批）：`McpRuntime` 保存每个服务器的已配置 `context_bindings`，`resource_updated` 通知把 server→uri 写入待更新集合；Core 在下一次 dispatch 检测命中的配置绑定后重新读取并重建 `context_resources`，继续执行单资源 16KB/总 64KB 上限，读取失败时保留该 URI 之前的内容。下一轮 Turn 的 system prompt 与 `session.context` 来源会看到更新后的 `mcp_resource` 文本。fake MCP 服务器 `kl://watch` 支持 v1→v2 内容变化，并新增 Core 端到端重读/幂等测试。

当前已落地的 MCP 会话生命周期（第二十八批）：Core 创建时不再按启动目录握手 MCP，而是按 Session 的规范化工作区惰性创建独立 McpRuntime、客户端和工具注册表；当前 Session 的 Turn 工具、上下文注入、mcp.inspect/list/read/prompt/subscribe 都路由到该运行时，归档、删除和 session.cd 会释放旧客户端，fork/恢复按需重建。无 Session 的查询仍惰性使用 Core 工作区回退运行时；目录刷新与资源更新逐运行时处理，fake MCP 的 kl://cwd 资源验证双会话隔离、切换复用与工作区迁移。

当前已落地的子代理活动流（第二十九批）：Core 新增 `subagent.activity` 事件与 `SubagentActivity`（`started`、`interacted`、`interrupted`、`completed`），spawn、续聊、打断和 Turn 完成会向父会话发事件；事件写入父会话 rollout，并通过 `SessionItem` / `TurnItemDetails::SubagentActivity` 返回稳定历史。`kl exec --json` 统一投影为 `item.completed`，plain CLI 显示活动文本，TUI transcript 实时插入并自动刷新已打开的 `/subagents` 浮层。

当前已落地的代理消息板（第三十批）：Core 新增 `message_board.json` 持久状态与临时 Session 内存隔离，按主 Session 根划分会话树；子代理可按名称、ID、`root` 或树路径寻址，侧对话禁用，跨树目标拒绝。模型侧注册 `create_channel`、`upsert_channel`、`get_channels`、`list_threads`、`search_posts`、`read_thread`、`read_post`、`subscribe`、`unsubscribe`、`post`、`append` 共 11 个延迟工具，覆盖频道描述、线程、Unicode 字符搜索/分页、订阅、幂等请求、静默 append 和 bounded JSON 输出。`post` 只通知频道/线程订阅者和显式目标并排除作者；活跃接收者走 steer mailbox，空闲接收者进入持久队列，`append` 不订阅也不通知。

当前已落地的 Provider 能力矩阵（第三十一批）：`kl-provider` 为每条路由解析 `ModelCapabilities`，依次采用协议适配器默认能力、内置模型目录约束和 provider 模型文件中的显式完整覆盖；`ProviderRouter::list`、Core `provider.list`、`kl provider list` 与 TUI Models overlay 统一展示能力名数组。当前可真实声明的能力包括 `tools`、`parallel_tools`、`vision`、`prompt_cache`、OpenAI Chat/Responses 的 `reasoning_effort` 与 `output_verbosity`、OpenAI Responses 的 `search_tool`，以及 OpenAI 协议的 `structured_output` 和 `reasoning_summary`；图片原图 detail、音频、Realtime 和 code mode 尚未接通时保持不声明。Core 在 Turn、队列和 steer 接收图片前校验 `vision`，Agent 对无 `tools` 的路由不下发工具定义并拒绝执行模型擅自返回的工具调用，无 `vision` 时也拒绝带图请求。新增 Provider/Protocol/Core/Agent/配置与 CLI/TUI 投影测试。

当前已落地的原生结构化输出（第三十二批）：`turn.start` 新增可选 `output_schema`，Core 校验其必须为 JSON object，Deep 模式明确拒绝。路由声明 `structured_output` 时返回 `structured_output_mode = native`，OpenAI Chat 写入 `response_format.json_schema`、Responses 写入 `text.format` 原生 schema；未声明路由返回 `prompt`，Core 将 schema 和“仅输出符合 schema 的 JSON”指令注入 system prompt。Anthropic 明确拒绝原生 schema；CLI/TUI 的 `--output-schema` 改由 Core 下发，prompt 降级在 JSONL stderr / plain UI 明确告警，最终回复继续做 JSON Schema 校验，`review` 路径明确拒绝。新增 Provider 请求体、Protocol round-trip、Core 原生/降级/非法 schema/Deep 拒绝和 CLI review 回归测试。

当前已落地的会话派生 Prompt Cache Key（第三十三批）：`ChatRequest` 增加 `prompt_cache_key`，Agent 仅在路由声明 `prompt_cache` 时透传；Core 以 session ID 作为稳定派生 key，覆盖 Turn、Deep 阶段、压缩、recap 和同步子代理。OpenAI Chat/Responses 分别写入顶层 `prompt_cache_key`，Anthropic 对原生 key 明确配置错误；显式覆盖策略继续保留为后续能力。新增 Provider 序列化/拒绝、Agent 能力门控和 Core 会话派生回归测试。

当前已落地的原生 reasoning summary/verbosity（第三十四批）：`ChatRequest` 增加 `reasoning_summary` 与 `output_verbosity`，Agent 按能力门控；Core 将既有配置映射为提供商 wire 值（`concise -> low`、`detailed -> high`），覆盖 Turn 与 Deep 阶段。OpenAI Responses 写入 `reasoning.summary` 和 `text.verbosity`，Chat Completions 写入顶层 `verbosity`；Chat 拒绝 reasoning summary，Anthropic 拒绝两者，未声明能力时保留现有 prompt fallback 块。模型目录可收窄 GPT-5 的 summary/verbosity 能力。新增 Protocol 映射、Provider 请求体/拒绝、Agent gate、Core 原生/降级与能力列表回归测试。

当前已落地的 TUI 生成控制面板（第三十五批）：`/config` 改为交互式配置 overlay，展示并循环 `output_verbosity`（default/concise/detailed）与 `reasoning_summary`（auto/off/detailed），通过 Core `agent.config.get/set` 读取和持久化；`/debug-config` 保留只读脱敏配置转储。新增命令入口、RPC 参数、状态刷新与 `/debug-config` 回归测试，并同步帮助与 TUI 文档。

当前已落地的 per-turn Prompt Cache TTL（第三十六批）：`turn.start` 新增 `prompt_cache_ttl`（`30m`/`12h`），Core 只在 OpenAI Responses 且路由声明 `prompt_cache` 时接收，并透传普通 Turn、Deep 阶段与回合内压缩；OpenAI Responses 序列化为 `prompt_cache_options: {"ttl": ...}`，OpenAI Chat/Anthropic 明确拒绝。SDK 增加启动 API，FFI 同步解析并透传；新增 Protocol、Provider、Agent 与 Core 回归测试。

当前已落地的 Plan mode Proposed Plan 流（第四十二批）：`kl-agent` 以行级状态机增量解析独立 `<proposed_plan>` 标签，跨 provider chunk 保持前缀，标签外文本继续发射 `TurnDelta`，标签内文本发射 `CoreEvent::PlanDelta`；完成后返回去掉标签的可见文本，同时把原始带标签助手消息保留在模型历史中。协议新增 `plan.delta` / `TurnItemDetails::Plan` / `ProposedPlanItem` 与稳定 `item_plan_*` ID，`TurnItemProjector` 在 Turn 终态和 rewind 时正确收口/清理；Core 历史合并多段 delta 并保留 completed/failed 状态；TUI 以 Markdown Proposed Plan Cell 展示、恢复、复制、导出和 raw 输出，`kl exec --json` 输出 `item.started/updated/completed`。新增 parser、Agent chunk/上下文、Protocol、Core、CLI、TUI reducer/复制/导出及 80x24 reduced-motion 快照测试。

当前已落地的 ImageView 与 MCP ToolCall 类型化 Item（第四十三、四十四批）：`TurnItemDetails` 新增 `ImageView` 与 `McpToolCall`。成功 `view_image` 以稳定 `item_tool_*` ID 发射 `item.started` / `item.completed`，失败回退带失败状态的 `ToolCall` 以避免伪造成功图片；TUI 继续使用既有 workspace 边界与 Kitty/iTerm2/Sixel raster，而不是把图片路径当普通输出。`mcp__server__tool` 解析为 server/tool，投影 arguments、`in_progress/completed/failed`、结构化 result 与 error；Core rollout、attach、Hydrate、`kl exec --json` 和 TUI 工具 Cell 使用同一模型。新增协议 JSON shape、Core 历史成功/失败、CLI 与 TUI reducer/历史映射测试。

当前已落地的会话级 Prompt Cache Key 策略（第三十七批）：`session.create.prompt_cache_key` 支持 `session_derived`（默认）、`omit` 与 `{"custom":"..."}`，策略持久化到 SessionMeta，并继承到 fork、side 与持久/工具子代理；Core 在所有 Turn、Deep 阶段、压缩与 recap 请求中解析同一策略。SDK/FFI 同步选项入口，新增 Policy/Store/Core/FFI 与子代理回归测试。

当前已落地的 `view_image` 多模态工具（第三十九批）：工具接收本地 `path` 与 `high`/`original` detail，按读权限策略校验，限制 32MB，校验 PNG 解码及 JPEG/GIF/WebP 头部结构，返回 `ToolOutcome.images` 和结构化 JSON 文本。`Tool` 新增 `requires_vision`，Agent 对无 `vision` 路由隐藏并拒绝该工具；`AttachmentSink` 经 Core 会话附件存储持久化图片，`AttachmentLoader` 在下一模型请求前补齐字节。Responses、Anthropic 与 OpenAI Chat 分别序列化工具结果图片；TUI 在 transcript 中保留可复制文本占位，并对成功结果按 Kitty/iTerm2/Sixel 写入真实终端图片 placement。新增工具、Agent 能力门控、Provider 三协议与 Core 端到端测试。

### 3.2 会话、队列和恢复

- 队列移到 Core 并持久化，支持 add/list/update/reorder/delete/start；TUI 只负责展示和编辑。
- 运行中的新输入可实现 steer；打断、客户端断开、daemon 退出都要明确结算队列和活动 Turn。
- 子代理与侧对话都是 Session，带 `parent_session_id`、`relation`、`agent_status`，可查询、切换、续聊和关闭；不要继续用一个同步 Tool 假装多代理。
- daemon 重启后不重放可能已有副作用的命令、补丁或 MCP 调用；把 Turn 标记为 `interrupted/recovery_required`，展示最后已知 Item。PTY 子进程用所有权标记清理，禁止误杀无关进程。
- 所有增量事件带 session 内递增 `seq`。保留 KL 现有 replay/lease 优势，新增快照 + seq 恢复和幂等写。
- 会话创建与 fork 支持 `ephemeral`：保持相同的 Turn、事件、附件与回放语义，但全部驻留 Core 内存、不写入 sessions/rollout/attachments；可直接创建，也可从持久会话 fork，退出时清理，并允许用于 `kl exec --ephemeral` 的一次性运行。

### 3.3 权限模型要拆开

当前 `ApprovalMode` 同时表示 Plan、ReadOnly、AcceptEdits、DontAsk、Auto，导致沙箱、审批和行为模式互相覆盖。改为正交模型：

- `AgentMode`：build/plan/review/verify/explore/deep，控制系统提示词和工具访问。
- `SandboxPolicy`：read-only、workspace-write、full-access、外部沙箱，控制文件/进程/网络隔离。
- `ApprovalPolicy`：ask、guardian/auto-review、never、granular；granular 分别控制 sandbox 升级、execpolicy、Skills、MCP 和 request_permissions。
- `NetworkPolicy`：禁用、受限域名、代理和升级审批。
- TUI 的四个“权限预设”只是上述四项的组合，不再污染 Core 基本类型。
- 结构化 execpolicy 已落地首批：Starlark 子集加载 `prefix_rule`/`host_executable`、allow/prompt/prompt-user/forbidden 最严优先、宿主可执行文件声明约束、Unicode canonical matching、`match`/`not_match` 规则自测、配置中相对路径解析和 `kl execpolicy check`；Core 自动加载 `$KL_HOME/rules/*.rules`，shell 审批的 `allow_prefix` 仅接受 Core 已提议的前缀，持久追加到 `default.rules` 并更新当前 Turn 的内存策略。项目信任落地后，`workspace.trust`/`--trust` 将 `<git root>` 写入 `config.toml` 的 `[projects]`，受信任项目按 `<git root> -> workspace` 加载每层 `.kl/rules/*.rules`；未信任或显式 `untrusted` 的仓库不加载项目规则。禁止规则和 prompt 规则优先于自动批准及 verify 白名单，危险命令/网络硬拒绝不可被规则覆盖。后续补 granular 审批、GIT/进程边界规则与环境策略要求层。
- Guardian 只能按策略建议/拒绝，不能授权超过用户或管理策略；Guardian 不可用时 fail-closed。

### 3.4 Agent、上下文和 Provider

- `ProviderAdapter` 返回能力描述：流式、工具、并行工具、推理摘要、输出 schema、Prompt 缓存、上下文窗口、模型续接、图片/音频/Realtime、用量和错误分类。Agent 不按模型名硬编码。
- 保留 OpenAI Chat/Responses、Anthropic，并支持 Ollama、LM Studio 和通用兼容端点；不实现账号型云端 Provider。
- AGENTS 指令按 home、仓库祖先、当前 cwd 和受信任子目录形成固定优先级；每份带来源、边界和预算，避免只读根目录一个文件。
- 上下文来源统一为可追踪片段：AGENTS、memory、Skills、Hooks、MCP 资源和附件；压缩、recap 和 new-context 都产生可显示事件，不能静默丢上下文。
- 保留 KL 的 role routing/Deep 流水线；补 Goal 持续执行、自动续接和 `context_remaining` 查询。

### 3.5 工具与进程

- 扩充 Tool 生命周期：参数流式摘要、进度、结构化结果、附件、diff、取消、清理和副作用级别；工具结果不再只有字符串。
- 保留现有并行安全工具执行，但补“资源冲突/工作区写入互斥”；并行结果始终按 CallId 回放。
- 交互式 PTY/后台终端进入 Core：spawn、write、resize、read/event、terminate、list、clean；后台命令从 `/ps`、`/stop` 可见，不再只藏在模型 Tool 内存里。
- `apply_patch` Codex 语义、`view_image`、OpenAI Responses hosted `web_search` 请求/进度 Item/TUI、工具搜索/延迟加载、`request_permissions`、Plan/Goal 与异步用户输入已落地；继续补 image generation（能力允许时）和 code mode。
- code mode 在独立受限宿主中运行，不能执行在 Core 进程内；code mode 只是工具调用入口，最终仍生成标准 Tool Item、审计和策略记录。
- 保留 KL 的 Plugin sidecar/WASM 与签名校验；不要为了追 Codex crate 数量重写插件宿主。

### 3.6 扩展系统

- MCP 已改为会话工作区级别：stdio + Streamable HTTP、工具/资源/模板/Prompt、状态、事件、elicitation、热重载、失败隔离、每服务器权限和会话级客户端生命周期均已接入；资源调用也生成 MCP Item。
- Hooks 扩展为 SessionStart、UserPromptSubmit、PreToolUse、PostToolUse、Stop、SubagentStop；明确输入/输出 JSON、超时、deny/阻断、附加上下文和来源可信度。
- Skills 启停与额外根目录已落地；继续补系统/用户/项目来源标记和显式选择；失败不阻断整个会话。
- Plugins 补 inspect/search/uninstall/reconcile、本地目录源和离线包；云端分享和账号市场不做。
- 保留外部配置导入，但必须由用户显式执行：发现 Claude Code/Codex 配置和历史后先预览，不自动扫描写入。

### 3.7 存储和兼容

- 继续使用 `~/.kl` 与 Codex 风格 rollout 目录；不换存储根。
- 新事件写 v2 Item 信封，旧 rollout 可读并投影成 Item；保留 v1 读取至少两个发布周期。
- 已在 `~/.kl` 增加可重建的跨会话正文搜索索引；索引损坏不影响搜索回退和会话恢复。
- 迁移幂等、可恢复；不确定字段保留，较新 schema 只读打开，不静默重写。

## 4. CLI 需要补齐和改进什么

### 4.1 解析和全局选项

- 将手写参数解析改为强类型子命令模型（本项目采用 `clap` derive），统一帮助、冲突校验、completion 和错误退出码。
- 全局选项统一为：`--cd/-C`、`--provider`、`--model`、`--agent`、`--profile`、`-c key=value`、`--approval`、`--sandbox`、`--search`、`--ephemeral`、`--strict-config`、`--json`、`-o/--output-last-message`、`--color`、`--no-alt-screen`、`--no-daemon`、`--remote`。
- 区分审批与沙箱参数：**禁止**再让一个 `--agent plan` 或 `permissions.set` 同时修改它们。

### 4.2 `kl exec`/`kl run`

把 `exec` 定为非交互规范入口，`run` 保留为别名：

- prompt 可来自参数或 stdin；同时存在时按 Codex 语义把 stdin 作为显式上下文块。
- `--json` 输出 JSONL Item/Turn 事件，而不是只输出最终对象；stdout 只写机器事件，诊断写 stderr。
- `exec resume` / `exec fork` 已支持按 session id、名称或 `--last` 选择会话，`--all` 关闭工作区过滤；`exec --ephemeral` 直接创建内存会话，恢复时则 fork 出内存副本后继续运行，原会话不被修改。直接 ephemeral 运行结束后清理，不污染持久列表。
- `kl exec review` 已支持 `--uncommitted`、`--base <ref>`、`--commit <sha>`、只允许搭配 `--commit` 的 `--title`、自定义 prompt/stdin instructions 和 `--json` 对象输出；缺少目标时返回用法错误码 64。
- 支持 `--output-schema <file>` 校验最终结果，支持 `-o`、`--worktree`、`--skip-git-repo-check` 和 `--trust`；`--trust` 经 Core `workspace.trust` 持久化项目信任，即使 `--ephemeral` 也不丢失信任记录，但不会覆盖显式 `untrusted`。`kl execpolicy check` 已支持 `--rules` 重复合并、`--pretty`、`--resolve-host-executables` 和 Codex 对齐 JSON 结果；剩余 `--search` 组合与更严格参数冲突收敛。
- `kl exec --json` 的 `approval.required` 增加可选 `proposed_execpolicy_amendment`；交互式文本审批在 Core 提议前缀时支持 `y`/`s`/`p`/`n`（单次、会话、前缀永久、拒绝），其中前缀审批仅由 Core 生成并验证。
- 非 TTY 下遇到必须审批的动作，默认发出 approval-required 事件并以固定退出码 3 结束，不阻塞等待；只有显式策略允许时才自动执行。
- `kl exec review` 支持 uncommitted/base/commit/custom prompt 和人类/JSON 两种输出；`kl review` 作为快捷入口保留。

### 4.3 会话与任务命令

- `kl agents` 本地会话/子代理命令中心、`kl hooks`、`kl daemon status|start|stop|restart`、`kl worktree`、`kl queue`、`kl features`、`kl debug` 与 `kl execpolicy check` 已落地；`exec resume|fork|review`、顶层 `resume`/`fork`、`--last`、`--all`、`--ephemeral`、`--trust` 和 JSON 输出也已落地；待补 `kl update`。
- `resume`/`fork` 已支持 ID、名称、`--last`、`--all`、工作区过滤和交互选择器；无 TTY 时输出清晰表格或 JSON。
- `kl agents` 已改成 Codex 语义的会话/子代理中心；KL 原“列出 Agent 预设”通过 `kl agents presets` 保留，`--agent` 参数继续选择预设。
- `kl auth` 移除登录暗示，改为 `kl provider key set|clear|status`；旧命令短期别名并提示弃用。
- `kl mcp` 补 list/get/add/remove/enable/disable/reload/status/resource/prompt；`kl plugin` 补 inspect/search/uninstall/reconcile/marketplace；均不包含 OAuth/云分享。
- `doctor` 检查 Core、协议、配置层、沙箱 readiness、Provider 能力、MCP/Plugin 健康、存储版本和 daemon 状态；不显示密钥。

## 5. TUI 需要补齐和改进什么

> TUI 范围只包含终端。Codex 基线有 68 个斜杠命令，`keymap/bindings.rs` 定义 12 个键位上下文；KL 当前有 66 个斜杠命令、13 个 keymap 上下文（新增 `vim_operator`、`vim_text_object`）。重点不是复制动作名，而是每个可见动作都接通状态机、渲染、鼠标命中、帮助文本和测试，不能添加没有实现的空绑定。

### 5.1 本轮已落地（T0）

| 能力 | Codex 参照 | KL 实现与测试 |
|---|---|---|
| 空输入 `←` 打开历史回溯 | Transcript backtrack 用 `←/→` 选 prompt | `tui/src/app/input.rs` 仅在 composer 与附件为空、无 popup/modal/overlay、无活动 Turn 时调用 `open_backtrack_preview()`；非空输入仍移动光标，活动 Turn 不会被误取消 |
| Transcript 历史浏览 | `←/→` 或 `h/l` 选提示，`↑/↓` 滚动，`Enter` rewind，`Esc` cancel | 复用 `begin_backtrack`、`move_backtrack`、`request_rewind`；`tui/src/app/input.rs` 覆盖空输入进入、前后切换、取消和无历史提示 |
| 全文查找与 Pager 半页 | `find_transcript`（F3），Pager 半页滚动 | 新增 `Action::FindTranscript`（F3），可从主界面直接打开 Transcript 搜索；Pager 增加 `Ctrl+U/Ctrl+D` 半页别名；keymap 与输入测试已覆盖 |
| 命令语义校正 | `/agents` 是会话/代理命令中心，`/presets` 是预设；另有 `/resume`、`/pwd` | T0 拆分入口，T2 第十三批将 `/agents` 接成完整 Agent Command Center；`/presets` 独立进入 Agent preset；新增 `/resume`、`/pwd`、`/quit`；`/agents` 不再混同 preset |

说明：`/agents` 现已落地为完整 Agent Command Center，支持父子 Session 层级、Workspace/Status/Kind/Model 与 Pinned/Archived 分组、搜索、状态过滤、resume、new task、new worktree、fork、rename、stop、archive、delete、hide、pin 和帮助；持久化子代理的发送/打断/关闭仍由 `/subagents` 提供。

### 5.2 T1 首批已落地

- 两步 `Esc`：第一次 prime 并由 footer 显示 `esc again / ← history` 提示；第二次才打开 backtrack preview；输入、粘贴、鼠标或直接按 `←` 会清除/绕过 prime；活动 Turn 中 `Esc` 仍只取消 Turn。
- History 导航：`Ctrl+R` 打开跨 session History overlay，overlay 内 `Ctrl+R`/`Ctrl+S` 对应上一项/下一项，原 `Up/Down` 保持可用。
- `/keymap`：显示经过用户 override 后的最终绑定，按 context/action 聚合，并复用现有 overlay 列表；不直接编辑 TOML。
- `/init`：调用已有 Core `workspace.init` 创建 `AGENTS.md`；默认不覆盖，只有显式 `--force` 才覆盖，并区分 created / already exists。
- `/debug-config`：复用现有 redacted `config.get` 配置诊断 overlay。

T1 第二轮已落地：

- Backtrack 草稿完整恢复：取消回退时恢复完整 `Composer`（文本、光标、undo/redo 栈）、附件、滚动位置、follow 状态以及 History recall 的索引与草稿；`@mention` 与粘贴内容本来就在 Composer 文本中，一并恢复。
- Pager 视口半页：`render_pager` 把真实正文高度写入 `AppState.transcript_page_height`，`Ctrl+U/Ctrl+D`、PageUp/PageDown、`j/k`、`G` 和鼠标滚轮都按当前视口计算，不再硬编码 20 行。
- `/export [path]`：导出带 User/Assistant/Reasoning/Tool/System/Info/Error 的 Markdown；目标必须位于 canonical workspace 内，拒绝 symlink、非普通文件和目录逃逸，由 runtime 写文件并把成功/失败写回 transcript。
- `/raw [on|off|status]`：切换 copy-friendly 纯文本 transcript；保留自动换行，去掉 Markdown/代码块装饰和前缀，状态仅作用于当前 TUI 会话。
- `/mention [path]`：在光标处插入 `@` 或 `@path` 并立即刷新工作区文件补全。
- `/features`：显示 Core handshake 返回的真实 feature 列表和 server version；`SessionClient` 在 open/reconnect 时保存 `HandshakeInfo`。
- `/daemon`：调用 `server.info` 显示当前是否 server 模式、writer 状态、Core 版本、协议版本、transport、endpoint 与 PID；本地 named-pipe/unix-socket 模式可直接在 overlay 中经二次确认 restart/stop daemon，embedded stdio 与远端 TCP/TLS 明确为只读；CLI 对应 `kl daemon status|start|stop|restart`。
- `/warnings`：调用 `kl.doctor` 显示实时诊断检查，失败项排在最前；连接/重连、turn、sandbox、doctor 失败与 runtime 错误进入按 `source+message` 去重、最多 100 条的 retained warning store。overlay 合并实时检查与 retained 项（同一 doctor 失败不重复），`d` 只移除 retained 项。
- `/rollout`：`session.status` 新增可选 `rollout_path`，由 `kl-store` 解析真实持久化 rollout 路径，TUI 可直接展示。
- `/archive`、`/delete`：统一进入键盘/鼠标可操作的二次确认 modal，默认选中取消；归档由 Core 持久化，删除会先在当前 workspace 创建新 Session，再删除旧 Session，避免 Core 拒绝删除活动会话。
- `/cd [path]`：新增 Core `session.cd`，支持相对当前工作区、绝对路径和 `~`，canonicalize 后校验目录并写回 session rollout；TUI 同步更新 workspace、文件补全索引。
- `/diff [base]`：新增只读 Core `workspace.diff`，由 `kl-review` 执行无外部 diff 的 `git diff` 并追加 untracked 文件；TUI 用现有 Pager 展示、搜索、选择与复制，不让 TUI 拼接 shell 命令。

### 5.3 历史、回退和输入

Codex 源码基线：`app_backtrack.rs`、`app_backtrack/{browsing,prompt_navigation,legacy_input}.rs`、`bottom_pane/chat_composer_history.rs`。

KL 已有：本地及跨 session prompt history、`Ctrl+R` 搜索与分页、两步 `Esc` 与空输入 `←` 直达、`Ctrl+R/Ctrl+S` History 导航、prime footer hint、`BacktrackState`、prompt 选择、rewind、取消时恢复完整 `Composer`/附件/滚动/follow/history recall、按 `before_seq` 加载更早历史、Transcript 搜索、按字符/单词/整行精确选择复制、按真实视口高度的半页滚动、鼠标 `PagerLine` 单击/双击/三击/Shift 点击/拖拽/滚轮与键盘共用同一 `TranscriptSelection`。

本轮已补齐：

1. Composer 内联 reverse-i-search：`Ctrl+R/Ctrl+S` 前后步进、大小写不敏感去重、无匹配保持打开、边界不前进、`Enter` 仅接受匹配、`Esc/Ctrl+C` 恢复原草稿、popup 和 history recall 状态；匹配文本高亮并显示 footer 状态。
2. Transcript 滚到顶部时自动分页加载更早历史（键盘 `Up/k/PageUp/g` 与鼠标滚轮均可触发，`loading_older` 防重复），加载后保留游标、滚动、选区和搜索状态。
3. `mark_markdown`/`copy_markdown` 语义：Pager 中 `m` 标记光标处或最近复制块，`y` 复制原始 Markdown 或选区；`/copy` 打开 picker，可选整条响应、fenced code block（带语言标签）和 blockquote。
4. `/daemon` 本地生命周期确认流程、CLI `daemon` 子命令、100 条上限的 retained warning store 与 `/warnings` 合并/去重/`d` 删除。
5. Transcript 多粒度选区：`TranscriptPoint` 保存行与 UTF-8 字节列，字符按 Unicode 字素簇、单词按 Unicode 词边界、整行按行范围复制；键盘支持 `Shift+方向/Home/End`、`v` 字符选择、`V`/Shift+`v` 整行选择、`w/b/e` 与修饰方向键词移动；鼠标支持单击字符、双击单词、三击整行、Shift 点击和跨行拖拽。渲染按字符边界截取选区并用显示宽度补齐，Unicode/中文/宽字符不会越界；历史分页加载后同步偏移/钳制选区锚点与光标列。

仍需补齐：

1. 更多状态机测试：跨 session 切换期间的回退、分页请求并发与 popup/modal 遮挡；实时 Core/RPC 更新与重连已补 Transcript overlay 刷新并保留游标、列、滚动、选区、Find 与标记块状态。
2. `select_transcript` 已接入共享 leader `Ctrl+X [`（保留 `Ctrl+Space`），字符/单词/整行键盘与鼠标选区、`y` 复制、`Esc` 分级清理均已完成；共享 leader 命名空间已支持 `[keymap.global] leader` 多前缀、安全校验、改绑与隐式默认让位。活动内联折叠焦点已落地：F4 打开详情并保留内联焦点，关闭后 `Enter`/`←→` 展开折叠、方向/`PgUp`/`PgDn`/`Home`/`End` 导航、`Esc` 或普通输入释放，并在历史替换/回退时清理旧焦点。

### 5.4 Keymap 动作缺口矩阵

Codex `bindings.rs` 的可执行动作数量（按上下文）：`global` 32、`chat` 12、`composer` 7、`editor` 17、`vim_normal` 39、`vim_search` 4、`vim_operator` 20、`vim_text_object` 9、`pager` 12、`list` 10、`agents` 14、`approval` 8。

| 上下文 | KL 现状 | 缺口与实施边界 |
|---|---|---|
| `global` | 已有 interrupt、quit、toggle_side_conversation、open_transcript、find_transcript、select_transcript（leader `[` 与 Ctrl+Space）、focus_activity（F4，定位最新工具/推理/子代理活动详情）、open_history、copy_last_response、paste、external_editor、clear_terminal（Ctrl+L）、toggle_raw_output（Alt+R）、runtime-only open_warnings（F2）与可配置 toggle_vim_mode；共享 leader 默认 Ctrl+X，open_agents 默认 leader `a`，focus_main_composer 默认 leader `c`（关闭活动浏览浮层/回退或从侧对话返回父会话），支持多前缀安全校验、覆盖与显式冲突检查，隐式默认会自动让位 | 缺 sidebar/pane 系列与 fast mode。Pane/sidebar 只有内容真实存在后再绑定，不能做空动作 |
| `chat` | 已新增独立 `chat` 上下文并在主聊天/弹出层优先于 composer 路由：`open_presets`（leader `p`）、`decrease/increase_reasoning_effort`、可配置但默认未绑定的 `previous/next_permission_mode`、`scroll_up/down`、`interrupt_turn`（映射到活动 Turn 取消/关闭语义）、`edit_queued_prompt`/`prompt_stack_back` 与 `skip_question`（Ctrl+]）；`[keymap.chat]` 保留旧 composer alias 映射，问题栈外 `prompt_stack_back` 回落到队列召回；UserInput 跳过会从提交 map 省略题目，全部跳过提交空 map | 待补 voice（需要真实音频管线）；问题栈末题后的完整队列编辑边界仍需继续对齐 |
| `composer` | 已覆盖 submit（活动 Turn 中 steer）、queue（Tab）、complete、toggle_shortcuts（`?` 打开/关闭并可改绑）、undo/redo、队列编辑、Composer 内联 history 搜索；编辑键已拆到 `editor`，旧 `[keymap.composer]` 编辑配置继续兼容 | 与 `editor` 拆分完成；保留旧别名兼容 |
| `editor` | 独立上下文已落地 17 个 Codex 动作：newline、方向/词移动、行首行尾（Ctrl+A/E 越界跨行）、Backspace/Delete、词删除、行首行尾 kill、`kill_whole_line`、`yank`；使用 Unicode word bounds，编辑 kill 与 Vim 共用寄存器，popup > chat > composer > editor > global 路由保持 | 已无 Codex `editor` 动作缺项；更细 Vim 多寄存器与选区扩展另行推进 |
| `vim_normal/search/operator/text_object` | 已覆盖 Codex 参考的 39/20/9/4 个动作：insert/append/open、计数 motion、d/c/y operator、文本对象、find/till、replace/substitute/Replace 模式、yank/paste register、`/`/`?` 搜索与 n/N、语义化 `.` repeat（删除/改插/替换/查找/搜索/文本对象/paste 与 Insert 内编辑移动） | 独立 `editor` 子上下文已补齐；更细寄存器与选区扩展可继续推进，Codex 现有 Vim action 已无缺项 |
| `pager` | 已覆盖 Codex pager action 集：`scroll_up/down`（Up/k、Down/j）、`page_up/down`（PageUp/Ctrl+B、PageDown/Ctrl+F）、`half_page_up/down`（Ctrl+U/D，按真实视口高度一半）、`jump_top/bottom`（Home/g g、End/G）、`search/find`、`next_match/previous_match`、`copy/copy_markdown/mark_markdown`、`close/close_transcript` 与 `toggle`；保留 F3、`/copy` 整段选择并避免 `close_transcript` 默认占用 Ctrl+T 的详情切换 | 多种 `select_transcript` 目标、独立窗口化缓存和全量 overlay 快照仍待补 |
| `list` | 已有上下、翻页、顶底、接受、取消、搜索、toggle，并新增可改绑的 `move_left`/`move_right`；session picker 的排序/范围及归档过滤通过既有左右语义接收 | 其余 overlay 只有出现真实横向选项后再接入，不能用空动作占位 |
| `agents` | 已接入 `agents` 上下文并落地整组动作：分组前后、resume、search、new task、new worktree、fork、rename、stop、archive、delete、hide、toggle pin、toggle grouping | 无核心阻塞；代理消息板与子代理活动流已补齐 |
| `approval` | 已有上一项/下一项/接受/关闭、`approve`（y）、`approve_prefix`（p，Core 提议前缀时显示 `Allow commands starting with ...`）、`approve_session`（a/s）、`deny`（d，拒绝但 Turn 继续）、`decline`（n）与 `cancel`（c；无活动 Turn 时安全降级 Deny）。审批中 `n/c/Esc` 取消活动 Turn 并清理该 Turn 排队审批/权限弹窗；`Modal::Approval` 增加 `No, continue without running it` 与 `No, and tell KL what to do differently` 两项。`open_fullscreen`（Ctrl+A/Ctrl+Shift+A，PgUp/PgDn 滚动长参数，首次 Esc/Ctrl+A 退出全屏）与 `open_thread`（`o` 打开对应工具详细记录，Esc 恢复待审批弹窗）完成；`PermissionModal` 共用全屏与 a/s，但 d/n/c/Esc 只拒绝当前权限请求、不取消 Turn | 缺 Core 协议级 network policy amendment、Guardian/严格自动审查真实实现，以及审批来源/多环境字段；不能用空动作伪造 |

实现约束：一个动作只有在 `KeyContext -> Action -> AppState/AppAction -> runtime/Core -> UI/help -> 测试` 全链路接通后才进入默认绑定；用户改绑仍走现有冲突检查；modal、popup、overlay 的 context 优先级不能改变。

### 5.5 斜杠命令对照

KL 已有 65 个入口：`/help`、`/keymap`、`/status`、`/cost`、`/sessions`、`/resume`、`/search`、`/context`、`/new-context`、`/model`、`/provider`、`/auth`、`/permissions`、`/plan`、`/recap`、`/goal`、`/persistent`、`/memory`、`/skills`、`/plugins`、`/mcp`、`/hooks`、`/agents`、`/subagents`、`/subagent`、`/side`、`/btw`、`/presets`、`/pwd`、`/cd`、`/diff`、`/worktree`、`/review`、`/audit`、`/config`、`/debug-config`、`/features`、`/daemon`、`/warnings`、`/ps`、`/stop`、`/rollout`、`/archive`、`/delete`、`/mention`、`/vim`、`/theme`、`/statusline`、`/title`、`/raw`、`/export`、`/attach`、`/compact`、`/fork`、`/new`、`/init`、`/rename`、`/effort`、`/clear`、`/transcript`、`/history`、`/copy`、`/queue`、`/exit`、`/quit`。其中 `/auth` 仍只表示 Provider API Key 配置，不引入账号登录。

按依赖分阶段补齐：

- **T1 本地/Core 命令（已落地）**：`/warnings`、`/features`、`/daemon`、`/raw`、`/export`、`/copy`、`/rollout`、`/diff`、`/mention`、`/cd`、`/archive`、`/delete`，以及此前的 `/keymap`、`/init`、`/debug-config`。`/archive`、`/delete` 走二次确认 modal；`/cd` 通过 `session.cd` 持久化真实 Session 工作区；`/diff` 通过只读 `workspace.diff` 获取 Core git diff（含 untracked）；`/export` 拒绝工作区外路径和 symlink；`/copy` 提供整条响应/代码块/引用块复制；`/daemon` 已支持本地生命周期确认，`/warnings` 已合并实时 `kl.doctor` 与 retained warning store（`d` 仅移除 retained 项）。
- **T2 首批（已落地）**：`workspace.worktree` 通过 Core 复用 `WorktreeTool` 完成 list/create/remove，保留名称校验、工作区路径约束、只读权限拒绝与活动 Turn 拒绝；TUI `/worktree` overlay 支持列表、创建 prompt、详情、删除确认和刷新；CLI `kl worktree list|create|remove --session <id>` 复用同一 Core 方法，删除默认询问且非 TTY 要求 `--yes`。
- **T2（第三批已落地）**：`/plan` 切换现有 `plan` agent preset，`/plan <task>` 在空闲时直接以 Plan 模式启动、活动 Turn 时持久入队；Core 新增 `session.recap`，复用当前会话模型、工作区和上下文预算生成只读摘要，TUI `/recap` 在可滚动 Pager 中展示且不修改历史；Skills 新增 `skill.set_enabled`、`~/.kl/skills.toml` 持久启停与额外根，模型/Skill 工具只看到启用项，TUI `/skills` 可按 `t` 切换且禁用项仍可查阅；Agent 项目指令按 `.git` 根到 workspace 的祖先顺序加载，同目录 `AGENTS.override.md` 优先，单文件 16KB、整链 32KB 截断并带来源标签（非 Git 工作区只读当前目录）。
- **T2 第四批（已落地）**：Core 在 rollout state 持久化 Goal，提供 `session.goal.get/set/clear`、`goal.updated`、`goal` 工具、预算耗尽/取消/清理状态机和活动 Goal 自动续跑；CLI 新增 `kl goal <session> get|set|pause|resume|complete|clear`；TUI `/goal` 支持面板、编辑、暂停/恢复、清理、未完成 Goal 替换确认、状态栏指示和 `goal.updated` 实时同步。`/persistent` 依据模型 `reasoning_efforts` 显式能力开关，支持恢复原 effort 与 `/goal` 联动；协议增加 `persistent` effort，Core 注入 `<persistent_mode>` 指令并在内部续跑中继承当前 effort，OpenAI Chat/Responses 请求按 Codex 语义归一化为 `disabled`。**明确边界**：Codex 模型目录中的 `persistent_turn_budget`、持久时钟续期与 current-time reminder 尚未移植；KL 不在模型未声明 `persistent` 时伪造该能力。
- **T2 第五批（已落地）**：Core 持有跨调用共享的 `ProcessManager`（registry 为 `~/.kl/processes.json`），提供 `process.list/spawn/read/write/resize/terminate/clean`；模型 `job` 工具改为 `ManagedJobTool` 并共享同一进程表，按 session 隔离所有权。PTY 优先经 `SandboxManager::launcher` 启动，后端不支持 launcher 时退回同沙箱管道并标记 `pty=false`；Core 重启会把持久化 `running` 标为 `lost` 且不可恢复输出显式提示。TUI `/ps` 打开 overlay（`r` 刷新），`/stop` 调用 `process.clean` 并显示 stopped/removed 数量；`process.clean` 必须携带非空 `session_id`，避免误清其他 session。
- **T2 第六批（已落地）**：`process.read` 新增 `tail` 捕获；Core 通过 `process.event` 临时通知推送 `ProcessEventParams`（session、ProcessInfo、`start_cursor/next_cursor`、output、truncated）并经现有 emitter 广播，不写入 rollout，避免输出撑爆会话存储。TUI `/ps` 的 Enter 打开 vt100 终端 Pane：初始 tail、实时输出/状态更新、光标/擦除/SGR 颜色与属性、候选屏与主屏切换、宽字符、滚动历史（有界 4096 行）、立即转发真实按键与 bracketed paste、resize（打开时、终端 Resize 与 Ctrl+R）、Ctrl+T 终止、Shift+方向/Home/End/翻页与鼠标滚轮滚动、`Ctrl+]` 返回列表；事件缺口通过 `process.read` 按 cursor 补洞，加载中/补洞期间的并发事件先缓冲；重连/daemon 重启后重新 tail 同步，缺失状态 `lost` 仍显式展示。
- **T2 第七批（已落地）**：`session.search` 扫描实时内存 Session 与 rollout 持久化 Session 的可见 user/assistant 正文（跳过 internal/tool/system），支持大小写不敏感字面匹配、UTF-8 字节匹配区间、上下文 snippet、分页 cursor、`workspace`/`session_id`/`archived` 过滤，并容忍无关损坏 rollout。CLI 新增 `kl search <query> [--session] [--workspace] [--archived] [--json]`；TUI `/search [query]` 打开正文搜索浮层，支持输入查询/编辑、上下与翻页、滚轮/鼠标选择、Enter 切换 Session、`r` 重跑、`w` 当前工作区过滤、`a` 归档过滤和接近列表尾部自动加载下一页，匹配区间在结果行中以 `[...]` 标出。**边界**：当前按需扫描 rollout，未增加持久化搜索索引；类型化 Item 级跳转与索引重建留作后续性能批次。
- **T2，依赖其余 Core 状态机**：`/import`、`/plugins` 本地市场操作；`/hooks`、`/mcp`、`/subagents` 与 `/side` / `/btw` 已落地。
- **T3，依赖 Provider/媒体能力**：`/voice`、图片输入/查看/生成、Realtime；Provider 不支持时明确显示能力和降级原因，不能假装成功。
- **不迁移**：login/logout、usage、rc/remote、app、dot、daybreak、账号型 Apps、云端反馈上传。Pets 属于可选终端装饰，不替代任何编码能力。

每条命令必须同时进入 `slash_commands()`、`execute_command()`、overlay/modal、`AppAction`、runtime dispatch、帮助/补全和测试；不能只把字符串放进弹窗。

### 5.6 Agents、侧对话、Pane 与后台终端

- `/agents` 已落地为 Codex agent command center，不是 preset 列表：接父子 Session，支持 Pinned/Archived 与 Workspace/Status/Kind/Model 分组，以及分组切换、resume、search、new task、new worktree、fork、rename、stop、archive、delete、hide、pin 和 grouping；`/presets` 保留独立 preset 选择。
- `/subagents` 显示当前 Session 的子代理、状态、最近活动和父子关系；可切换、续聊、打断、等待、关闭，但不能把子代理文本直接混入主 transcript。
- `/side`、`/btw` 打开隔离的侧 Session；共享工作区/策略上下文，但必须有独立事件流、输入焦点和返回主会话的快捷键。
- 后台终端必须由 Core 管理：spawn、write、resize、read/event、terminate、list、clean；当前 `process.event` 实时通知、`process.read` cursor/tail 补洞、`/ps`、`/stop` 与 vt100 后台终端 Pane 已共享同一进程表；Core 重启后清理孤儿并显式标记不可恢复，终端仿真不改变开关权限边界。
- Codex 的 sidebar、activity、pane 切换/缩放/equalize/zoom 等全局动作只有在真实 Pane 内容（活动、文件、终端、agent 列表）落地后才有意义；KL 做紧凑 TUI Pane，不复制桌面多栏布局。

### 5.7 渲染、性能和无障碍

- Markdown 从当前基础实现升级为：嵌套列表、表格、引用、链接/OSC 8 hyperlink、代码块语言标记、基础语法高亮、Mermaid 文本降级和明确截断。
- 图形协议检测要真正接入图片渲染：Kitty/Sixel/iTerm2 显示附件图片，其他终端显示可复制的路径与元数据；不能把 PNG 字节当文本输出。
- 已补 `--no-alt-screen` 原生 inline transcript scrollback、`[ui] raw_output_mode` 启动配置、屏幕阅读器一次性探测、`/title` 与 `/statusline` 配置持久化、实时 OSC 终端标题和退出清理；仍待键盘能力检测与更完整的内联 scrollback reflow。
- Transcript 改为按宽度缓存、窗口化布局和增量更新，至少验证 1 万 Item 大历史滚动；保留现有 120 FPS 上限、loading/shimmer/empty-state 和 reduced-motion 契约。
- 补 CJK/IME、bracketed paste、屏幕阅读器输出和所有 overlay 的 hit map/键盘等价路径；新增 overlay 快照覆盖 session、queue、tool、agents、MCP、hooks、worktree、side conversation 和 screen-reader 模式。
- 所有动效只在 TUI 内实现，继续保持 `tui/parity/codex-main.json` 的 Codex 动效契约；不增加 Tauri、桌面 CSS 或浏览器动画。

### 5.8 TUI 实施顺序

- **T0（本轮已落地）**：空输入 `←` 进入历史 backtrack；Transcript 的 `←/→/h/l`、Enter、Esc 保持闭环；F3 打开 Transcript 搜索；Pager 增加 Ctrl+U/Ctrl+D；`/agents` 与 `/presets` 拆分；补 `/resume`、`/pwd`、`/quit`；所有新增路径都有输入/keymap/命令测试。
- **T1（首批已落地）**：两步 Esc + primed 状态重置和 footer hint；History `Ctrl+R/Ctrl+S` 导航；`/keymap` 展示最终绑定；`/init` 调用 `workspace.init`；`/debug-config` 复用配置诊断。
- **T1（第二批已落地）**：backtrack 恢复完整 Composer/附件/滚动/history recall；Pager 按真实视口高度计算半页并修正鼠标/键盘硬编码；`/export`、`/raw`、`/mention`、`/features`、`/daemon` 状态、`/warnings` 实时诊断、`/rollout`、`/archive`、`/delete`、`/cd`、`/diff` 全部接通状态机、渲染和测试；Core/SDK 新增 handshake 缓存、`session.cd`、`workspace.diff` 与 `session.status.rollout_path`。
- **T1（第三批已落地）**：Composer 内联历史搜索；Transcript 顶部自动分页加载、整条消息/代码块/引用块 `/copy` 与 `m` 原始 Markdown 复制；`/daemon` 本地 restart/stop 确认流程与 CLI `daemon` 子命令；100 条上限、`source+message` 去重、可与 doctor 合并并可 `d` 删除的 retained warning store。
- **T1（剩余）**：仅保留后续测试增强（跨 session 回退/分页并发/遮挡/重连状态）和多种 `select_transcript` 候选；本阶段功能项已全部落地。
- **T2（首批已落地）**：`workspace.worktree` Core 方法、CLI `worktree list|create|remove` 与 TUI `/worktree` 列表/创建/删除确认/刷新；复用现有工具策略、沙箱、路径校验和活动 Turn 门禁。
- **T2（第二批已落地）**：Core 在 session rollout state 中持久化 `queued_turns`，新增同租约门禁的 `queue.list`、`queue.enqueue`、`queue.remove`、`queue.run_next` 与 `turn.steer`；Agent 在轮次边界注入 steer，关闭/结束竞态回退持久队列；TUI 恢复队列、Enter steer、Tab 入队、队列编辑与自动续跑；CLI 新增 `kl queue <session> [list|add|remove|run|steer]`；取消活动 Turn 时已接受但未注入的 steer 会回收到持久队列。
- **T2（已落地第六批）**：后台终端 Pane、`process.read` tail/补洞与 `process.event` 实时输出/状态事件；见 5.5 第六批。
- **T2（已落地第七批）**：跨会话正文搜索 `session.search`、CLI `kl search` 与 TUI `/search` 浮层；见 5.5 第七批。
- **T2（已落地第八批）**：`session.context` 返回有效预算、已用/剩余 token、活跃窗口/完整历史消息数与来源；`session.new_context` 持久化 `context_start` 窗口边界、保留完整历史和 rollout；每轮发 `context.sources`，重置发 `context.window_reset`；CLI 新增 `kl context <session>`、`kl new-context <session>`，TUI 新增 `/context` 来源浮层与 `/new-context` 确认入口，SDK FFI 同步事件归一化。
- **T2（已落地第九批）**：生命周期 Hooks 覆盖 `session_start`、`user_prompt_submit`、`pre_tool`、`post_tool`、`stop`、`subagent_stop`，按声明顺序执行、5 秒超时、stdin JSON 输入、JSON deny/reason 与上限 16KB 的 additional context；Hooks 上下文接入 `session.context` / `context.sources` 及后续模型请求；新增 `hook.list`、CLI `kl hooks [event]`、TUI `/hooks` 浮层与刷新，保留旧 `KL_*` 环境变量和 pre/post 配置兼容。
- **T2（已落地第十批）**：MCP 补齐 `resources/list`、`resources/templates/list`、`resources/read`、`prompts/list`、`prompts/get`、能力/状态汇总、`mcp.inspect`/`mcp.reload`/`mcp.resource.read`/`mcp.prompt.get`；启用服务器经由现有沙箱连接，单服务器失败隔离并在状态中报告错误，资源文本 16KB、blob 64KB、上下文注入总计 64KB，`context_resources` 以 `ContextSourceKind::McpResource` 接入 `session.context` 与模型 system prompt；CLI 新增 `kl mcp inspect|reload|read|prompt`，TUI `/mcp` 展示服务器/工具/资源/模板/Prompt，Enter 看详情、`r` 热重载；协议 schema、Core/CLI/TUI 测试同步。
- **T2（已落地第十一批）**：持久化子代理 Session（`SessionKind::Subagent` + `parent_session_id`）、`subagent.spawn/list/get/message/wait/interrupt/close/resume`、等待/续聊/打断/关闭/恢复、父会话选择保持和独立事件流；子会话强制只读、禁用递归 `subagent`、拒绝交互式审批与用户输入；CLI `kl subagent ...` 与 TUI `/subagent <prompt>`、`/subagents`（Enter 切换、`m` 续聊、`x` 打断、`c` 关闭确认、`r` 刷新）落地，会话选择器标记 `[subagent]`。
- **T2（已落地第十二批）**：持久化侧对话 Session（`SessionKind::Side` + `parent_session_id`）、`session.side.start/list/close`、reference-only 隐藏边界与 `<side_conversation>` 策略、Goal 隔离、`subagent` 工具过滤、侧对话禁止 rename/goal 变更；CLI `kl side list|start|close` 与 TUI `/side [prompt|close]`、`/btw <question>`、`Ctrl+C` 返回父会话、`Ctrl+/` 切换、关闭确认、状态栏/会话选择器 `[side]` 标记落地，协议/核心/SDK/CLI/TUI 测试同步。
- **T2（已落地第十三批）**：Agent Command Center 全链路落地——协议/Core/Store/SDK 新增 `session.pin`、`session.hide`、`session.stop`、可持久化 `pinned`/`hidden` 元数据与 `session.list.include_hidden` 过滤，`session.stop` 取消活动 Turn；TUI `/agents` 提供父子 Session 层级、Pinned/Archived 与 Workspace/Status/Kind/Model 分组、Tab 状态过滤、`/`/F3 搜索、`Ctrl+G` 分组切换、显示隐藏项、resume/new task/new worktree/fork/rename/stop/archive/delete/hide/pin/help、鼠标悬停与点击、表头跳过和 `agents` keymap context；CLI `kl agents` TTY 进入命令中心、非 TTY/`list` 按状态分组，支持 `presets|pin|hide|stop|rename|fork|archive|unarchive|delete` 及 `--hidden`/`--json`；新增 `agent_center_96x24` 快照与隔离 CLI 冒烟验证。
- **T2（已落地第十四批）**：`kl exec --json` 改为逐行 JSONL 机器事件流：首行 `thread.started`，后续输出 Codex 对齐的 `turn.started`、`item.started/updated/completed`、`turn.completed/failed`，并新增 `approval.required/resolved`、`user_input.required/resolved` 与兼容的 `kl.result`；`TurnItemProjector` 统一投影 agent message、reasoning、command execution、tool call、file change、error 和 context compaction，shell/git 输出聚合、diff 增删改解析和流式 Item ID 保持稳定。`--json` 下 stdout 仅输出 JSONL，审批按 `--yes`/非交互拒绝处理，用户输入自动取消并由 Core 事件收口；协议与 CLI 单测、隔离 ScriptedProvider 冒烟均通过。
- **T2（已落地第十五批）**：CLI 增加 `kl features`、`kl debug`（均支持 `--json`），`kl exec` 支持无 prompt/`-` 读取 stdin、显式 prompt 追加 stdin 上下文、`--output-schema` 内建 JSON Schema 子集校验和 `--skip-git-repo-check` 兼容开关；`--json` 模式 schema 失败输出错误事件，非 JSON 模式返回验证退出码。隔离 ScriptedProvider 冒烟验证 JSONL、features、debug 与 schema 路径。
- **T2（已落地第十六批）**：协议新增 `SessionCreateParams.ephemeral` 与 `SessionForkParams`；Store 增加内存态 ephemeral 会话、事件、附件与跨 ephemeral/persistent 附件复制，`ephemeral` 会话的 save/load/events/attachments/archive/delete 均不写磁盘；Core 支持 ephemeral 创建、fork、删除与活跃会话清理，SDK 透传 `ephemeral`。CLI 新增 `exec resume|fork|review`、顶层 `resume|fork` 的 `--ephemeral`、全接口 `--last`/`--all`，review 支持 `--uncommitted`/`--base`/`--commit`/`--title`、自定义 instructions 与 JSON 输出；直接 ephemeral exec 退出即清理。CLI 单测、Store ephemeral 附件桥接测试、ScriptedProvider 隔离冒烟与文档检查通过。
- **T2（已落地第十七批）**：`kl-policy` 加入 Codex 兼容 execpolicy 子集：`prefix_rule`/`host_executable`、allow/prompt/prompt-user/forbidden 严格优先级、模式替代 token、Unicode canonical matching、`match`/`not_match` 示例校验、宿主路径声明与 opt-in basename fallback；`PolicyConfig` 增加 `execpolicy_rules`/`resolve_host_executables` 并在 Core 加载时按配置目录解析相对路径。Shell 评估先执行既有危险命令/网络硬拒绝，再应用 execpolicy，最后回退自动批准；复杂 shell 管道/重定向不通过前缀规则自动放行，verify 阶段中 prompt/forbidden 规则优先于白名单。CLI 新增 `kl execpolicy check --rules ... [--pretty] [--resolve-host-executables] <command...>`，输出 Codex 对齐 JSON；策略单元测试、配置路径测试、CLI 解析/校验测试和隔离二进制冒烟通过。
- **T2（已落地第十八批）**：前缀审批全链路——协议 `ApprovalDecision::AllowPrefix` 与 `tool.approval.requested.proposed_execpolicy_amendment`；Agent 只为无既有规则、简单且非高危解释器入口的 shell 命令提议完整 token 前缀；Core 仅接受当前请求携带的提议，追加 `prefix_rule` 到 `$KL_HOME/rules/default.rules`（去重、控制字符/空 token 校验）并热更新当前 `PolicyEngine`，后续 Turn 自动加载 `$KL_HOME/rules/*.rules`。TUI 审批浮层动态增加前缀选项、`p` 快捷键、方向键/鼠标选择和 hit target，keymap 支持 `approve_prefix`/`approve_for_prefix`；CLI 文本审批支持 `p`，`kl exec --json`、SDK FFI 事件保留提议前缀；Core 端到端测试验证首次审批、落盘、下一 Turn 自动放行且不重复弹窗。
- **T2（已落地第十九批）**：项目级执行策略边界——协议新增 `workspace.trust`（`WorkspaceTrustParams/Result`），CLI 增加全局 `--trust`；Core 将 canonical git 根持久化到 `config.toml` 的 `[projects."<path>"] trust_level = "trusted"`，并在执行前更新内存配置。只有可信项目的 `.kl/rules/*.rules` 才会按 `<git root> -> workspace` 深度顺序加入 execpolicy，用户层 `$KL_HOME/rules/*.rules` 先于项目层加载；`untrusted` 祖先/当前目录会阻断加载，`--trust` 也不能覆盖显式 `untrusted`。项目规则加载失败继续 fail-closed。协议、配置、Core 分层加载与重启持久化测试已覆盖。
- **T2（已落地第二十批）**：TUI 项目信任交互——协议新增只读 `workspace.trust.get`（`WorkspaceTrustGetParams/Result`、`ProjectTrustState`）并返回 canonical workspace、Git 项目根与 `trusted|unset|untrusted`；Core 沿 workspace 到项目根计算有效状态，显式 `untrusted` 优先。TUI 在启动、切换会话及 `/cd` 成功后查询；writer 遇到 `unset` 弹出与 Codex 对齐的披露与保护性确认，确认调用 `workspace.trust` 持久化，取消只在当前进程记住且不写配置，写入失败允许重试；显式 `untrusted` 只提示、不弹窗，服务端继续 fail-closed。协议 schema、Core 状态/优先级与 TUI 键盘/失败恢复/渲染测试已覆盖。
- **T2（已落地第二十一批）**：在 `~/.kl/session_search_index.json` 持久化可见会话正文索引；索引按活动/归档 rollout 集合、元数据、文件长度与修改时间校验，缺失、过期、损坏、版本不符或归档/删除/保存变化时自动从 rollout 重建，写入采用原子替换且失败不影响搜索或会话恢复。实时内存 Session 仍直接查询，持久化 Session 复用索引；ephemeral Session 不写入索引。新增索引复用、rollout 变更重建、损坏恢复、归档/删除/索引版本及 ephemeral 隔离测试。
- **T2（已落地第二十二批）**：MCP 补齐 Streamable HTTP 传输：`mcp.toml` 支持 `transport = "http"`（别名 `streamable_http`/`streamable-http`）或按 `url` 自动推断，并支持自定义 `headers`；HTTP 客户端维护 `Mcp-Session-Id` 与协商后的 `MCP-Protocol-Version`，接受 JSON 或 SSE 响应、跳过通知并解析匹配响应、通过 POST 回答服务端请求（含 elicitation）、拒绝重定向、限制 8MB 响应并做 250ms 有界 DELETE 清理。`mcp.reload` 绑定当前会话工作区，无会话时回退 Core 启动目录。新增配置解析与推断、会话/SSE/通知、elicitation POST、非法 URL/保留头/HTTP 错误、运行时加载及工作区切换测试。
- **T2（已落地第二十三批）**：Core 新增 `session.item.list` / `session.item.read` 类型化历史协议，`SessionItem` 携带稳定 `item_id`/`session_id`、可选 `turn_id`/`seq`、状态、时间、revision 和类型化 payload，覆盖 user/agent message、reasoning、command/tool execution、file change（含原始 diff）、error 与 context compaction；列表使用精确 item-ID `cursor`/`next_cursor`，不会切断同序号 Item。Core 从消息投影和事件流重建历史，并补充活动 Turn 在未落最终快照前的用户消息、流式 assistant/reasoning 与运行中工具状态；修正多 Turn assistant 历史游标配对，避免跨 Turn 重复 Item ID。SDK 增加 `SessionClient::items/item`，TUI 初始化历史、Transcript 向上加载、历史回退和会话预览全部改用类型化 Item；`session.history` 继续作为兼容接口。新增协议 round-trip、多 Turn 唯一 ID、实时 Turn、工具/diff/错误/压缩、精确游标分页、读取与 Core 进程传输测试，完整 TUI 测试通过。
- **T2（已落地第二十四批）**：MCP 增加资源订阅与事件流：`mcp.resource.subscribe` / `mcp.resource.unsubscribe`、`mcp.inspect.subscriptions`、临时 `mcp.event` 通知。Stdio 采用后台 dispatcher 统一处理响应、服务端请求和通知；Streamable HTTP 增加订阅后 GET SSE 监听，POST SSE 内嵌通知也走同一回调，保持会话头/协议版本、重定向拒绝、8MB 事件上限和 405 停止。`context_resources` 在服务器声明 `resources.subscribe` 时自动订阅；`mcp.reload` 清理旧客户端。CLI 新增 `kl mcp subscribe|unsubscribe|watch [timeout_ms]`，TUI `/mcp` 显示订阅并支持 `s` 切换和 `mcp.event` 刷新/标注。新增 stdio/HTTP 通知、能力探测、自动订阅、订阅 RPC、事件不落 rollout、CLI 渲染和 TUI overlay 测试。
- **T2（已落地第二十五批）**：MCP 增加目录热刷新：`list_changed` 事件按服务器排队，下一次 Core dispatch 自动重拉 tools/resources/templates/prompts，更新 `mcp.inspect` 计数与错误状态，并按服务器替换 `ToolRegistry` 中的旧工具；新工具重新经过生命周期 Hook 包装，模型下一轮即可看到，无需 `mcp.reload`。新增 fake MCP 服务器 watch URI、Core 端到端目录更新/工具注册/去重测试，并同步文档与方案边界。
- **T2（已落地第二十六批）**：MCP 资源更新自动重注入：`resource_updated` 按服务器/URI 排队，Core 下一次 dispatch 对命中的 `context_resources` 重新读取并重建 16KB/64KB 有界上下文，读取失败回退旧值；新增 `kl://watch` 版本化 fake 服务器与 Core 热更新/幂等测试，并更新协议无关文档和方案。
- **T2（已落地第二十七批）**：工具搜索/延迟加载：内置工具继续 eager 暴露，动态 MCP 与插件工具默认延迟；存在延迟工具时模型可见虚拟 `tool_search`，按名称/描述/schema 排序搜索（最多 8 个、查询上限 256 字符）并返回已激活 schema，未激活直调 fail closed 并提示先搜索。激活集合写入会话 rollout，支持创建、恢复、fork、compact/rewind 快照与回滚；新增工具注册表/Agent/Core 会话重载端到端与向后兼容测试。
- **T2（已落地第二十八批）**：MCP 会话级客户端生命周期：移除 Core 启动时全局 MCP 握手，按会话与规范化工作区惰性创建独立 McpRuntime、客户端和工具注册表；Turn、上下文注入、mcp.inspect/list/read/prompt/subscribe 全部路由到当前会话运行时，工作区 session.cd、归档、删除会释放对应客户端，fork/恢复按需重新连接；无会话查询才惰性使用 Core 工作区回退运行时。目录热刷新和资源更新在所有活跃会话运行时独立处理，模型工具在每会话装配时重新经过 Hook 包装；新增 fake MCP kl://cwd、双会话隔离、切换复用与 session.cd 重连测试。
- **T2（已落地第二十九批）**：子代理活动流：Core 发 `subagent.activity`（`started`/`interacted`/`interrupted`/`completed`），父会话 rollout 持久化并由 `SessionItem` 投影为 `TurnItemDetails::SubagentActivity`；`kl exec --json` 输出 `item.completed`，CLI plain 与 TUI transcript 实时显示，`/subagents` 打开时自动重新拉取。新增 Core 重启后活动历史、exec JSONL 与 TUI 更新/刷新测试。
- **T2（已落地第三十批）**：代理消息板：新增 Session 树隔离的持久化频道/线程/订阅/帖子存储与 11 个延迟工具，支持频道 upsert、线程按创建/活动排序、Unicode 搜索与无字符边界截断、游标分页、订阅偏好、请求去重、静默 append、有界 JSON 输出；post 通知订阅者与显式目标，活跃代理走 steer、空闲代理持久入队；新增 Core 注册/工具搜索/侧对话隐藏、跨树拒绝、重启恢复、通知/append/Unicode/分页测试。
- **T2（已落地第三十一批）**：Provider 路由能力矩阵：协议默认、目录约束与模型显式覆盖统一解析为能力列表；`provider.list`/CLI/TUI 展示；图片输入在 Turn/队列/steer/Agent 严格执行 `vision` 门控，无 `tools` 时不下发也不执行工具；audio/realtime/code mode/search 等未实现能力不伪报（structured output 在第三十二批接通）。新增能力推导、覆盖加载、协议夹具、核心 gate 与 Agent fail-closed 测试。
- **T2（已落地第三十二批）**：原生结构化输出：`turn.start.output_schema`、`TurnStartResult.structured_output_mode` 与 `ModelCapabilities.structured_output` 贯通 Protocol/Core/Agent/Provider；OpenAI Chat/Responses 发送原生 `json_schema`，其他路由明确提示词降级，Anthropic 拒绝原生 schema；CLI `--output-schema` 经 Core 下发并提示降级，Deep/review 明确拒绝。新增 Provider/Protocol/Core/CLI 测试与协议夹具。
- **T2（已落地第三十三批）**：会话派生 Prompt Cache Key：`ChatRequest.prompt_cache_key` 由 Agent 按 `prompt_cache` 能力门控，Core 以 session ID 覆盖 Turn、Deep 阶段、压缩、recap 与同步子代理；OpenAI Chat/Responses 在请求体顶层发送 key，Anthropic 拒绝原生 cache key。新增 Provider 序列化/拒绝、Agent 能力门控与 Core 会话派生测试。
- **T2（已落地第三十四批）**：原生 reasoning summary/verbosity：Core 将既有配置映射到 `reasoning.summary`、`text.verbosity`/`verbosity`，Agent 按能力门控，OpenAI Chat/Responses 序列化，Chat/Anthropic 对不支持字段明确拒绝；原生能力存在时抑制 prompt fallback，缺失时保留提示词块。模型目录按 GPT-5 收窄能力，并新增 Protocol/Provider/Agent/Core 测试。
- **T2（已落地第三十六批）**：per-turn Prompt Cache TTL：`turn.start.prompt_cache_ttl`（`30m`/`12h`）经 Protocol/Core/Agent/Provider 按路由门控，仅 OpenAI Responses 且声明 `prompt_cache` 时发送 `prompt_cache_options.ttl`；普通 Turn、Deep 阶段与回合内压缩继承该值，Chat/Anthropic 明确拒绝。SDK/FFI 同步透传，新增 Protocol/Provider/Agent/Core 回归测试。
- **T2（已落地第三十七批）**：会话级 Prompt Cache Key 策略：`session.create.prompt_cache_key` 支持 `session_derived`、`omit` 与 `custom`，持久化到 SessionMeta 并继承到 fork、side 和子代理；Core 在 Turn、Deep、压缩、recap 与工具子代理请求统一解析，SDK/FFI 选项透传。新增策略序列化、Store 重载、Core 全链路与 FFI 解析测试。
- **T2（已落地第三十八批）**：`apply_patch` 内置工具：支持 Codex 的 `*** Begin Patch` / `End Patch`、Add/Delete/Update File、`Move to`、`@@` context、`*** End of File`、Unicode 标点/空白 fuzzy seek、混合 LF/CRLF/CR 保留、父目录创建、覆盖与移动删除，并输出按 `A/M/D` 分组的 unified diff。所有 hunk 与路径在写入前预检，拒绝重复目标；首路径之外的额外 `Ask` 路径 fail closed，避免会话审批把未审批资源带入多文件补丁。新增工具元数据、多文件/多 chunk、CRLF/EOF、二进制覆盖、重复路径、失败不半写、路径逃逸与审批边界测试。
- **T2（已落地第三十九批）**：`view_image` 内置工具、`ToolImage`/`ToolOutcome.images` 与 `requires_vision` 门控落地；Core 通过会话 `AttachmentSink` 持久化工具图片并在下一模型请求前由 `AttachmentLoader` 补回。OpenAI Responses、Anthropic 与 OpenAI Chat 均序列化工具图片；TUI 在第三十三批接入 composer 图片附件真实终端协议预览，并在第三十四批接入 transcript/Markdown 本地图片与 `view_image` 工具结果真实协议 raster。
- **T2（已落地第四十批）**：OpenAI Responses hosted `web_search`：`ChatRequest.web_search`、Responses `{"type":"web_search","external_web_access":true}` 与 `search_tool` 能力声明；Agent 仅在路由声明能力且 Core 的 `web_search + network_access` 开启时下发，OpenAI Chat/Anthropic 显式拒绝，Deep 与同步子代理继承开关。新增能力矩阵、Provider wire/拒绝、Responses stream 忽略搜索 Item、Agent 门控与 Core 运行时开关测试。**边界**：本批只下发宿主搜索并保留最终答案文本；搜索进度 Item/TUI 在第四十一批补齐。
- **T2（已落地第四十一批）**：OpenAI Responses hosted `web_search` 生命周期投影：协议新增 `CoreEvent::WebSearch`、`WebSearchItem`/`WebSearchStatus` 与 `TurnItemDetails::WebSearch`，`TurnItemProjector` 输出 `item.started`/`item.updated`/`item.completed` 并在 Turn 终态结算未完成搜索；Provider 解析 `response.output_item.added/done` 的 `web_search_call`（search query/queries、open_page URL、find_in_page 目标）且保留最终答案文本；Agent 映射为 CoreEvent；Core 历史投影为带稳定 call 派生 ID 与 in-progress/completed/failed 状态的类型化 `SessionItem`；TUI 以工具 Cell 显示 searching/completed/failed 并复用运行中 spinner 动画，历史回放同步消费。新增协议、Provider、Agent、Core 与 TUI 回归测试。
- **T2（已落地第四十二批）**：TUI 模型发现选择与写回：协议新增 `provider.model.upsert`（`ProviderModelUpsertParams`/`ProviderModelUpsertResult`）；Core 只更新目标模型条目并保留同 provider 的其他模型、未知字段与显式 capability 覆盖，验证协议 URL 后重建并注册当前 provider 路由，使同一 Core 进程立即在 `provider.list` 中看到新模型；`/model` 与 `/provider` 的 `d` 调用 `provider.models`，Models overlay 合并新 ID 为 `+ provider/model [new]`，Enter 通过单模型写回加入保守默认参数后链式设为默认并更新 TUI/session prefs。新增协议 round-trip、Core 热注册与重启持久化、TUI 发现/合并/写回/设默认全链路测试。
- **T2（已落地第四十三批）**：工具多资源审批与 `apply_patch` 全路径批准：`Tool::policy_requests_for` 保留单资源调用的默认兼容，`apply_patch` 汇总全部源路径与 `Move to` 目标；Agent 逐资源评估，任一 `Deny` 整批 fail closed，对全部 `Ask`/always-ask 资源只触发一次审批，回传兼容主字段 `resource` 与完整 `resources` 列表；Core 以工具 + 完整排序资源集作为会话记住键，避免拿单路径批准放行新增路径；Protocol/CLI JSONL/SDK FFI/TUI 全链路透传和展示多资源，旧单资源事件缺省回退兼容。新增工具路径收集、Agent 允许/拒绝不半写、Hook 包装透传、Core 端到端与规则键、协议往返/旧事件、TUI 解析/渲染及 `kl exec --json` 回归测试。
- **T2（已落地第四十四批）**：`request_permissions` 全链路：协议新增 `permissions.request.respond`、`RequestPermissionProfile`（legacy read/write 与 canonical entries/glob depth、network）、`permissions.requested/resolved` 与 exec JSONL `permissions.required/resolved`；Policy 增加共享权限 overlay（显式路径/敏感路径/网络 grant，deny 优先），Sandbox 在 AppContainer 下为网络 grant 添加 InternetClient；工具新增 `request_permissions` 与 `PermissionGate`，Agent/Core 接入 broker、turn cancel、响应求交、live policy 应用和 session grant 持久化；TUI/普通 CLI/JSONL 提供 turn/session/deny 交互与自动批准，SDK/FFI 透传响应。新增协议、policy（含 Windows 盘符与花括号 glob 转义）、tools、store、Core broker/gate/session 持久化、SDK FFI、TUI 键盘/鼠标/渲染与 CLI 回归测试。**边界**：当前仅本地单环境，`environment_id` 透传但无多执行环境；Guardian/自动审查未实现，`strict_auto_review` 不伪造自动审查能力。
- **T2（已落地第四十五批）**：Core/Agent 扩充 Codex AGENTS 发现配置：`AgentSettings`/`AgentConfig` 新增 `project_root_markers`（默认 `[".git"]`）、`project_doc_fallback_filenames`（默认空，排在 `AGENTS.override.md`/`AGENTS.md` 之后）与 `project_doc_max_bytes`（默认 32KB，0 关闭）；项目根标记同时约束 workspace 祖先链、trust 根与项目 `.kl/rules` 加载，空标记关闭祖先遍历。home 指令优先读取 `AGENTS.override.md`，非法 `.`/`..`/路径分隔符/NUL/Windows 冒号 fallback 条目与重复项被忽略。补 Agent 发现/预算/home override、Core TOML 默认与 redacted、Configured context source 与 trust 边界回归测试，同步 README、crate 文档、迁移矩阵与 memory。
- **T3（已落地第十六批）**：TUI 全局键位继续对齐 Codex：新增默认 `Ctrl+L` 的 `clear_terminal`，清空 alternate-screen 或 inline 可视屏幕/滚动回退并重置 inline 固化游标，保留会话 transcript 状态；新增可配置 `toggle_vim_mode`（默认不绑定），复用 `/vim` 的状态清理并支持 Composer/Global 改绑。新增 keymap 默认/改绑、输入分发、清屏/切 Vim 与帮助/文档回归测试。
- **T3（已落地第十七批）**：TUI 主聊天快捷键补齐 Codex `Alt+R` `toggle_raw_output`，直接复用并显示 `/raw` 状态；新增 `decrease_reasoning_effort`（Alt+, / Shift+Down）与 `increase_reasoning_effort`（Alt+. / Shift+Up），在当前模型 advertised effort 顺序上边界钳制、不回绕，并复用 `SetEffort` RPC 链。新增 keymap 默认/改绑、raw 切换、effort 升降/边界和帮助/文档回归测试。
- **T2（依赖其余 Core 扩充）**：Persistent 模型目录级时间预算/时钟提醒（当前只实现 effort 能力、指令与续跑继承）。
- **T3（已落地首批）**：TUI `[ui] status_line` / `terminal_title` 配置、`/statusline` 与 `/title` 选择器及内联参数、`model/effort/permissions/context/session/workspace/goal/cost/state` 项、OSC 终端标题实时更新与退出清理、`--no-alt-screen` 主屏内联视口；新增 `statusline_96x24` 快照，配置/命令/渲染/PTY 冒烟验证同步。
- **T3（已落地第二批）**：Transcript 增加 Markdown 表格解析与按宽对齐/截断渲染，代码 fence 语言与注释/字符串/关键词基础高亮；Vim 增加 `vim_operator`/`vim_text_object` 上下文、`d/c/y` + motion/行操作、`iw/aw/iW/aW` 与成对括号/引号对象、CJK 边界、yank register、`p/P`、字符/行粘贴、变更撤销分组和取消 operator，新增键盘路径与 keymap 覆盖测试。
- **T3（已落地第三批）**：Composer Vim 增加 numeric count（`2w`、`3dw`、`2d3w`、`2dd/cc/yy`、`2x/X/D/C/Y`，saturate 999，10 秒过期及输入/鼠标/粘贴取消），跨行 `w/b/e` 和按计数/当前视口计算的 motion range；新增行内 `f/F/t/T` 字符查找、operator motion（`dfx`/`ct`/`yT` 等）、CJK 字符边界和配置绑定（`find_forward` 等，operator 兼容 Codex `motion_find_*` 名称）。`vim_normal`/`vim_operator`、计数与查找组合、重复/取消及配置映射测试同步。
- **T3（已落地第四批）**：Composer Vim 补齐 `r<char>` 单字符替换、`s` 计数替换并进入 Insert、`S`/计数整行替换、`R` 覆盖式 Replace 模式；Replace 模式支持逐字符覆盖、行尾追加、粘贴覆盖、Backspace 恢复原文、光标移动后普通删除语义、整组 undo 和关闭时清理，支持 `r\n`/Shift+Enter 换行。Keymap 增加 `replace_char`/`enter_replace_mode`/`substitute_char` 与 `substitute_line` 别名，配置覆盖测试同步。
- **T3（已落地第五批）**：Composer Vim 新增 `/`/`?` 搜索与 `n`/`N` 正反向循环导航，查询支持光标编辑、粘贴、Ctrl+U、空查询重复上次模式、Backspace 空查询/Esc 取消；搜索结果缺失自动回绕，支持 `d/`、`c/`、`y/` operator 搜索和行首 linewise 边界校正。新增 `vim_search` keymap context（Codex 名称 `forward/backward/next/previous`），活跃查询渲染到 footer 并定位光标，查询/上次搜索匹配在 Composer 内高亮；空 Composer 的 Normal `/` 仍进入 Insert slash-command 输入。键盘、operator、配置、回绕与渲染测试同步。
- **T3（已落地第六批）**：Composer Vim 补齐 Codex 语义化 dot repeat（`.`，keymap 名称 `repeat_last_change`、别名 `repeat`）：记录并重放删除、`d/c` 目标、`x/X/s/S/D/C`、`r<char>`、`R` Replace、Insert 文本/粘贴/删除/移动、计数、`f/F/t/T`、搜索、文本对象、buffer `gg/G` 与 `p/P`；重放使用已解析语义，不依赖后续 keymap 改绑，整个过程归入一个 undo 组，no-op 插入删除不会覆盖上次变更。补充 `gg/G` operator 的 linewise buffer 范围、空 `i<Esc>` 与替换缓冲区后的 repeat 状态清理，以及键盘/配置/计数/查找/搜索/text object/paste/no-op 测试。
- **T3（已落地第七批）**：本地终端通知接入 `[ui] notifications` / `notification_method` / `notification_condition`；支持自动终端探测、OSC 9、OSC 777、BEL、tmux DCS passthrough、Ghostty 255 字节正文限制、控制字符清理和 UTF-8 安全截断。完成 turn、审批请求和用户提问按关注状态与自定义事件过滤排队发送，失败 turn 不误报完成；新增配置、协议编码与优先级回归测试。
- **T3（已落地第八批）**：`--no-alt-screen` 将已完成的稳定 transcript cell 通过 Ratatui inline viewport 写入终端原生 scrollback，活动 streaming assistant/reasoning 与 Running 工具保留在视口，待完成后一次性固化；主视口跳过已固化前缀，Ctrl+T 仍展示完整 transcript。新增 `[ui] raw_output_mode`（兼容 `raw_output`）启动配置、`/raw` 运行时切换、原生 scrollback 分块写入和前缀失效保护；配置/渲染/生命周期回归测试同步。
- **T3（已落地第九批）**：首次启动以 450ms 有界探测宿主屏幕阅读器，Windows 检查 `SPI_GETSCREENREADER` 与同登录会话的 Narrator，macOS 检查 VoiceOver，Linux 检查 AT-SPI/Orca；命中且用户未显式配置动画时默认关闭动画并持久化 `[ui] screen_reader_detection_done`，保留注释和无关配置，后续启动跳过探测；新增探测超时、优先级、持久化与配置保留测试。
- **T3（已落地第十批）**：Transcript 渲染增加稳定前缀增量缓存：流式 assistant/reasoning 与 Running 工具所在尾部每帧重排，已完成前缀只追加一次；主视图只克隆当前视口行，缓存按会话、宽度、raw/verbose 与 inline 固化前缀失效。新增稳定/活动尾部复用、宽度/raw/前缀失效、大历史只返回视口行测试。
- **T3（已落地第十一批）**：Markdown 渲染补嵌套无序/有序列表（2 空格层级映射为 4 空格输出）、`☐`/`☑` 任务项、嵌套 `>` 引用、`~`/反引号 fence、`**`/`__` 粗体、`*`/`_` 斜体、`***` 粗斜体、`~~` 删除线、转义、行内代码、行内/自动链接与图片可见占位目标；修复首个列表项双 assistant bullet，并让表格单元格复用同一行内解析。新增列表/任务/引用/fence、行内样式/链接/图片/转义、表格链接与删除线测试。
- **T3（已落地第十二批）**：Markdown 新增大小写不敏感/空白归一化的引用式链接定义与使用（`[text][id]`、`[id][]`、短路 `[id]`、引用式图片），脚注引用与定义正文渲染，行内 `$...$`/`$$...$$` 数学降级为 `∑` 展示、多行 `$$` 块显示为 math 面板，Mermaid fenced block 显示为明确的 text fallback；代码围栏与四空格缩进代码中的定义不会被误收集，引用定义跳过渲染且表格/脚注正文复用同一内部链接解析。
- **T3（已落地第十三批）**：`/config` 生成控制 overlay：展示 output verbosity 与 reasoning summary 当前值，Enter 循环选项并通过 Core `agent.config.get/set` 持久化；`/debug-config` 保持只读脱敏配置转储。新增 `/config` RPC、循环更新、状态刷新和帮助/文档回归测试。
- **T3（已落地第十四批）**：空 Composer 按 `←` 按 Codex 当前键位打开 Agent Command Center，直接查看/切换分组会话、子代理与历史；`Esc Esc` 继续进入 prompt history backtrack，编辑中的 `←` 仍只移动光标，活动 Turn 保持运行。Empty footer、帮助文本和 TUI 文档同步显示 `← agents`；新增无历史、已有会话、活动 Turn 与非空草稿回归测试。
- **T3（已落地第十五批）**：`kl provider models <id> [--json]` 接入已有 Core `provider.models` 远程发现 RPC，按 OpenAI/Anthropic/OpenAI Responses 协议端点与凭据查询模型 ID，并输出协议、端点及模型列表；不隐式修改 provider 文件。新增发现结果渲染与帮助回归测试。该批不隐式写配置；TUI 发现写回在第四十二批补齐。
- **T3（已落地第十八批）**：TUI keymap 继续对齐 Codex：新增全局 `select_transcript`（Ctrl+Space）打开 Transcript 并进入逐行键盘选区，`j/k/↑/↓` 扩展、`y` 复制、第一次 `Esc` 清选区、第二次关闭；新增 `focus_activity`（F4）打开详情模式并定位最新工具、推理或子代理活动块；`?` 改为可配置 `toggle_shortcuts` 并支持再次触发关闭 Help overlay，保留 `open_help`/`help` 配置别名；list 上下文新增可改绑的 `move_left`/`move_right`，由 session picker 等真实横向控件消费。补键盘选区、复制、改绑、活动聚焦、面板开关与左右改绑测试；帮助文本、TUI 文档和配置说明同步。
- **T3（已落地第十九批）**：审批浮层新增可改绑 `open_fullscreen`（Ctrl+A/Ctrl+Shift+A）与 `open_thread`（`o`）：全屏模式扩展参数区并用 PgUp/PgDn 滚动长参数，Ctrl+A 或 Esc 先退出全屏再回到审批；打开对应工具记录时暂存完整 modal 队列，在 Transcript 中定位匹配 `call_id` 的工具详情块，Esc 关闭后原样恢复待审批弹窗。补 fullscreen 滚动/退出优先于拒绝、线程定位/恢复、keymap 改绑与渲染测试；TUI/根文档和迁移控制表同步。
- **T3（已落地第二十批）**：`open_fullscreen` 扩展到多路径 `request_permissions` 浮层，长 summary 用 PgUp/PgDn 滚动且 Esc 先退出全屏；结构化 `UserInput` 浮层接入 Codex 问题栈导航，`Shift+Right`/`Alt+Down` 回到上一题、`Shift+Left`/`Alt+Up` 前进下一题，切换时保留每题选择与自定义文本。补权限全屏键盘/渲染、问题栈保留答案与 keymap 默认绑定测试；文档同步。
- **T3（已落地第二十一批）**：补 Codex 共享 leader 与 warnings 入口：`OpenAgents` 默认 `leader a`，`SelectTranscript` 增加隐式 `leader [` 并保留 Ctrl+Space；`[keymap.global] leader` 默认 Ctrl+X，可配置多前缀，绑定中的 `leader` token 会展开，纯字符与 Ctrl+Alt AltGr 字符前缀被拒绝。显式绑定接管冲突序列时隐式 leader 默认让位，两个显式绑定冲突则启动前失败；runtime-only `open_warnings` 绑定 F2 并打开 Warnings/doctor overlay，不接受为配置 action。补 TOML 加载、改绑、别名覆盖、显式冲突、隐式让位、非法 leader、F2 打开 doctor 和 leader 序列端到端测试；帮助文本、TUI 文档和根 README 同步。
- **T3（已落地第二十二批）**：审批 keymap 对齐 Codex 语义：`approve y`、`approve_prefix p`、`approve_session a/s`、`deny d`（Turn 继续）、`decline n`、`cancel c`、`close Esc`。活动 Turn 下的审批收到 n/c/Esc 时取消该 Turn 并清理其排队中的审批/权限 modal，保留其他 Turn；无活动 Turn 时降级为 Deny。审批浮层新增 `No, continue without running it` 与 `No, and tell KL what to do differently` 可选项，方向键/鼠标选择后 Enter 与快捷键共用同一路径；权限请求的 d/n/c/Esc 仅拒绝当前权限而不取消 Turn。补默认/改绑、活动 Turn 取消与队列清理、deny 保持 Turn、cancel 选项、权限拒绝不取消 Turn、全屏退出优先与渲染/命中目标测试，更新 reduced-motion snapshot、帮助文本、TUI README、根 README 和迁移矩阵。
- **T3（已落地第二十三批）**：新增独立 `chat` keymap 上下文，并按 Codex app-level 语义在主聊天/弹出层优先于 `composer` 匹配：`open_presets` 默认 `leader p`，reasoning effort 增减绑定 `Alt+,`/`Alt+.` 与 `Shift+Down/Up`，`previous_permission_mode`/`next_permission_mode` 可配置且默认未绑定，`skip_question` 默认 `Ctrl+]`，并接入 `edit_queued_prompt`/`prompt_stack_back`。`[keymap.chat]` 兼容旧 composer alias（`submit`/`queue`/`toggle_shortcuts`/history/undo/redo）并映射回 composer；问题栈外的 `prompt_stack_back` 回落到队列编辑，避免回归 KL 既有队列操作。`UserInput` 跳过题目时从提交答案 map 省略该题，全部跳过提交空 map；补 keymap、配置兼容、优先级、权限前后切换、问题跳过、队列回归、parity 与帮助文本测试，并同步 TUI/根 README 与本方案。
- **T3（已落地第二十四批）**：补 Codex 剩余可配置 chat/global 动作：`leader c` 默认 `focus_main_composer`，关闭当前浏览浮层、取消 backtrack 或从侧对话返回父会话；`chat.scroll_up` / `chat.scroll_down` 可作为未绑定配置动作按行滚动主 transcript；`chat.interrupt_turn` 兼容映射到活动 Turn 取消/关闭语义。补共享 leader 改绑、配置加载、滚动/取消分发、浮层关闭、侧对话返回与文档测试。
- **T3（已落地第二十五批）**：Pager 对齐 Codex 动作集：`Ctrl+U/Ctrl+D` 改为真正的半页滚动（按视口高度一半），`PageUp/PageDown` 与 `Ctrl+B/Ctrl+F` 保持整页；新增 Home/g g 与 End/G 顶底跳转，配置层支持 `scroll_up/down`、`half_page_up/down`、`jump_top/bottom`、`find`、`mark_markdown`、`close_transcript` 别名；半页到达顶部时仍触发历史加载。补默认/改绑、半页与整页分离、顶底加载与帮助文本回归测试。
- **T3（已落地第二十六批）**：Transcript 选区从整行扩展为字符/单词/整行多粒度：记录 UTF-8 字节列与显示列，支持 Shift 方向/Home/End 扩展、`v`/`V` 字符与整行模式、`w/b/e` 及修饰方向键词移动、Unicode 字素簇移动、鼠标单击/双击/三击/Shift 点击/跨行拖拽；复制按行拼接精确选区，渲染按字符边界和显示宽度高亮且不污染选区外单元格；历史分页重载后偏移并钳制 anchor。补默认/鼠标/键盘/Unicode/渲染/历史分页回归测试，并同步 TUI/根 README 与迁移矩阵。
- **T3（已落地第二十七批）**：新增独立 `editor` keymap 上下文并对齐 Codex 17 个动作，路由顺序保持 popup > chat > composer > editor > global。`newline`/方向/词移动/Backspace/Delete/词删除/行首行尾 kill/`kill_whole_line`/`yank` 可独立改绑；`Ctrl+K`/`Ctrl+U` 等编辑 kill 写入 Vim 共享寄存器，`Ctrl+Y` 回贴且清空草稿后仍保留，`kill_whole_line` 使用 linewise 语义。词移动移植 Codex 的 Unicode word boundary 分段，`Ctrl+A`/`Ctrl+E` 在行边界继续跨到相邻行，`Ctrl+O` 恢复 Codex 的复制最后回复默认键。旧 `[keymap.composer]` 编辑键与 Codex 动作别名映射到 `editor`；补默认/改绑/TOML、Unicode、整行 kill/yank、跨行边界、popup 优先级和 parity keymap 回归测试，同步帮助文本、TUI/根 README、迁移矩阵与 memory。
- **T3（已落地第二十八批）**：Transcript Markdown 表格单元格级选区：复用并强化管道表格解析，支持转义 `\|`、外部/内部管道、代码围栏跳过、`KL:`/续行/引用前缀与多列空单元格；`m` 在表格内进入单元格标记，方向/`h/j/k/l` 按逻辑行列移动并跳过分隔行，三击选中整格，普通拖拽跨格自动切矩形、跨出表格回落字符选区；复制重建带表头/对齐分隔行/选中行的 Markdown 表格，保留未选列空位与 `\|`，单格复制原文；高亮按单元内容多段渲染，不污染管道和选区外单元格。补解析/复制/单格/围栏/键盘/三击/拖拽/渲染回归测试，同步帮助文本、TUI/根 README、迁移矩阵与 memory。
- **T3（已落地第二十九批）**：Transcript 缓存与 reflow 收口：稳定前缀缓存限制为 4096 行，超出后记录 omitted 计数；滚到更早历史时按稳定范围重建当前视口，不把历史重新永久写回缓存；宽度、主题、raw/verbose 和 inline commit 变化均使缓存失效并按新宽度重排稳定文本，保留 active tail 的按需渲染。补 2200 项长历史缓存上限/旧视口重建测试和宽度/主题/verbose reflow 测试；同步 README、TUI README、迁移矩阵与 memory。
- **T3（已落地第三十批）**：活动内联折叠焦点：`F4` 详情与行内焦点互转，关闭 Transcript 后保留活动聚焦；`Enter`/`Space` 或 `→`/`l` 展开、`←`/`h` 折叠，`↑`/`↓`/`j`/`k`、`PageUp`/`PageDown`、`Home`/`End` 浏览工具/推理/子代理活动；`Esc`、再次 `F4` 或普通输入释放焦点，普通按键继续走原 composer/action 路径；会话切换、`/clear`、历史替换与 rewind 清除陈旧索引。补折叠/展开渲染、焦点切换/导航/释放与缓存状态测试，同步 README、TUI README、迁移矩阵与 memory。
- **T3（已落地第三十一批）**：Transcript 实时刷新与重连状态保持：Core 事件、RPC 结果、`Reconnected`/daemon restart 与 runtime notice 后，已打开的 Transcript overlay 会按当前 items 重建；重建保留活动详情模式、`prompt_seq` 游标定位、字节列/首选列、滚动、字符/单词/整行/表格选区锚点、Find 输入/查询/匹配索引，以及按 label+text 重新定位的标记复制块；非 Transcript overlay 不受影响。补 live Core 更新与 reconnect 保留交互状态测试，同步 README、TUI README、迁移矩阵与 memory。
- **T3（已落地第三十二批）**：全量 overlay 快照：`ui_snapshots` 以 96x24 reduced-motion 冻结当时的 34 个 `OverlayKind`（Help、Keymap、Sessions、Agent Center、Models、Providers、Permissions、Memory、Skills、Plugins、MCP、Agents、Subagents、Hooks、Review、Audit、Config、Status、Context、Features、Daemon、Warnings、Worktree、Diff、Transcript、History、Copy、Recap、Goal、Ps、Terminal、Session Search、Statusline、Terminal Title），覆盖选择列表、详情分栏、多状态 checkbox、会话搜索/过滤、分页器 Find 与选区块、终端 Pane 输入和 picker；同时修正详情型 overlay 的布局，无列表项且存在详情时全宽显示正文，不再误显示空列表提示或右缘分隔线。补 34 份 overlay 快照与布局回归，同步 README、TUI README、迁移矩阵与 memory。
- **T3（已落地第三十三批）**：真实终端图片协议接入 composer 图片附件预览：启动探测 Kitty（Kitty/Ghostty/WezTerm）、iTerm2 OSC 1337 与 Sixel；图片附件入队时在 32 MiB 解码预算内解码 PNG/JPEG/GIF/WebP（首帧），缩放到最多 6x3 单元格并生成 Kitty 4096 字节分块 base64 传输、iTerm2 `File=inline=1` OSC、64 色 RLE Sixel 序列；`Presentation` 返回绘制后绝对单元格位置，Ratatui 帧后写入协议，Kitty 传输/删除固定 image ID，布局/模态遮挡/Ctrl+L/挂起/恢复时清理并强制重绘，tmux 下使用 DCS passthrough。composer 可在标签下方横向排布最多 4 个图片缩略图；Sixel 缺少窗口像素指标时保留可复制路径与元数据降级。新增协议编码、分块、定位、tmux、Sixel 调色板、附件入队、布局缓存和 composer 图片快照测试，同步文档与迁移矩阵。
- **T3（已落地第三十五批）**：TUI 启动模式选择器 `/tui`：新增 `TuiMode` overlay，提供 `Scrollback`（原生终端复制/粘贴/scrollback）与 `Fullscreen`（KL 全屏视口）两项、当前持久化模式标记、方向键/Home/End 与鼠标选中、Enter 保存和 Esc 取消；`[ui] fullscreen_transcript` 默认 true，启动时决定是否进入 alternate screen，而 `--no-alt-screen` 始终作为 launch override。保存使用 `toml_edit` 只改目标字段并保留注释、keymap 与其他 UI 配置，非法配置不改写文件；运行中不切换当前终端所有权，成功后明确提示重启生效。新增 `/tui` 命令/帮助、picker 键盘/鼠标、偏好迁移/保留配置/错误恢复、override 优先级与 35 个 reduced-motion overlay 快照，同步 README、TUI README、迁移矩阵与 memory。
- **T3（已落地第三十四批）**：Transcript/Markdown 图片 raster 与 `view_image` 结果渲染：助手 Markdown 的本地 `![alt](path)`/引用式图片在跳过 fenced code 与 inline code 后解析，canonicalize 后只允许展示工作区内常规文件（拒绝目录、符号链接逃逸与 HTTP/data/file URI），沿用 32 MiB 图片预算、Kitty/iTerm2/Sixel 编码、tmux passthrough 与按路径元数据/协议/单元格尺寸/尺寸上限失效的 64 项预览缓存；成功时以稳定 24-bit image ID 预留最多 32x8 空白行并输出视口内 placement，raw output、无图形协议、解码失败与图片未完整进入视口时保留 `[image: alt] (path)` 文本。`view_image` 仅对 `Ok` 工具结果渲染，路径取自结构化 args/output（含 JSON 字符串嵌套），失败状态不伪造图片；稳定缓存同步保存/裁剪图片锚点，滚动和旧视口重建仍只克隆可见行且不越界覆盖 composer。新增本地/工作区外 Markdown、`view_image` 成功/失败、raw output、预览缓存复用及 render placement 测试，同步 README、TUI README、迁移矩阵与 memory。
- **T3（已落地第三十六批）**：Core 实时 `item.*` 状态机与 TUI Item reducer：`EventParams` 在保留 raw `event` 兼容字段的同时附带可选 `items`，由 `TurnItemProjector::project_item_events` 输出 Codex 风格 `item.started` / `item.updated` / `item.completed`；`EventHub` 为每个会话缓存投影状态，Core 重启后从 rollout 回放 Hydrate 打开的工具/流式状态，rewind 清空旧分支投影，`session.attach` 回放对每个源事件生成相同 Item。TUI 对 user message、agent/reasoning 流、hosted web search、command/tool、file change、error、context compaction、subagent activity 优先消费 `params.items`，保留旧 Core raw event 回退；实时投影使用与 `session.item.list` 相同的稳定 Item ID，TUI 历史加载会恢复 ID 到行索引的映射，重连/续跑中的 `item.updated` 更新原行而不重复；实时工具结果与历史统一拆出独立 file-change 记录，文本流不再重复追加。补协议 round-trip、Core 实时/重启 Hydrate/attach 回放和 TUI 无重复 reducer 回归测试，同步协议 schema 与文档。
- **T3（已落地第四十六批）**：HookPrompt Item：Hook 输出新增带 `hook_run_id` 的 `HookPromptFragment`，沿 session start/resume/clear、UserPromptSubmit、pre/post tool、Stop、SubagentStop 及子代理/侧对话保留附加上下文；协议新增 `CoreEvent::HookPrompt` / `hook.prompt`、`TurnItemDetails::HookPrompt` 与稳定 `item_{seq}_hook_prompt` 生命周期。Agent 在对应 `ToolCompleted` 后发射工具 Hook fragments，Core rollout/attach/Hydrate 投影为 SessionItem，`kl exec --json` 输出 started/completed，TUI 渲染 `hook prompt:` 信息 Cell 并保留旧 Core raw 回退；新增协议、Hook run ID、Agent、Core 生命周期与历史、CLI JSONL 和 TUI 去重回归测试。
- **T3（已落地第四十四批）**：MCP ToolCall Item：`mcp__server__tool` 投影为带 server/tool/arguments/status/result/error 的独立 `mcp_tool_call`，Core 历史、CLI JSONL 与 TUI 工具 Cell 统一消费，成功/失败生命周期均有回归。
- **T3（已落地第四十三批）**：ImageView Item：成功 `view_image` 投影为 `image_view` 生命周期并复用本地图片 raster，失败保持失败 ToolCall；协议、Core 历史、CLI 与 TUI reducer/历史映射均覆盖。
- **T3（已落地第四十二批）**：Plan mode Proposed Plan 流：Agent 增量识别独立 `<proposed_plan>` 行并分流 `PlanDelta`/`TurnDelta`，保留原始标签历史；Protocol/Core/TUI/CLI 全链路使用稳定 `item_plan_*` ID、`plan.delta` 与 `Plan` Item，覆盖跨 chunk、未闭合标签、rewind、历史合并、复制、Markdown 导出、raw 输出和 reduced-motion 快照。
- **T3（已落地第三十七批）**：Codex `update_plan` / Plan Item 全链路：新增 `PlanTool` 与控制型 `ToolOutcome.plan_update`，严格校验 plan 数组、step 非空、`pending/in_progress/completed`、最多一个进行中步骤与 64KB/64 步/1000 字符/4000 字符上限；`Agent` 注入 planning 指引，成功发射 `CoreEvent::PlanUpdated`，Plan mode 按 Codex 语义拒绝且不产生 Plan 事件。协议新增 `UpdatePlanArgs`/`PlanItemArg`/`StepStatus`、`TurnItemDetails::PlanUpdate` 与稳定 `item_{seq}_plan_update` 投影，`session.item.list/read`、live `params.items`、attach 回放、重启 Hydrate 和 rollout 历史均可恢复；`update_plan` 通用 Tool Item 被抑制。TUI 新增独立 Plan checklist Cell（勾选/进行中/待办、说明、复制块、Markdown 导出、历史映射、raw 输出）、`plan.updated` reducer 与 reduced-motion 快照；`kl exec --json` 输出 `plan_update` Item。新增工具、Agent、协议、Core 历史、CLI、TUI reducer/复制/导出与快照测试，同步文档与 memory。
- **T3（体验与平台收口）**：剩余真实终端凭据、设备 smoke；Provider Realtime/音频与图片生成仍待 Provider 侧能力。

每批验收都必须包含：键盘路径、鼠标路径、活动 Turn 中行为、取消/重连恢复、帮助文本一致性和 `cargo test -p kl-tui`；改到渲染时再跑 `ui_snapshots` 与 `parity_contract`。

## 6. 实施顺序

### 阶段 0：锁定差距与兼容基线

- 在现有 `codex-tui-sync.mjs` 基础上增加 Codex CLI 子命令、斜杠命令、`ThreadItem/TurnItem` 的类型清单检查。
- 为每项建立 `Codex ID → KL 实现/替代/排除 → CLI/TUI 入口 → 测试` 控制表。
- 冻结当前 `kl-protocol` v1 样本、rollout 样本和 TUI 快照；确认不覆盖工作区已有改动。

验收：新检查能发现 Codex 新增未归类命令或 Item；排除项只命中账号/云端/桌面范围。

### 阶段 1：Core 状态机和 `exec --json`

- Core 已落地类型化 Item 查询投影、稳定 ID、revision、活动 Turn 状态和精确游标分页；snapshot + replay、父子 Session、持久队列/steer 已有基础。后续补 v2 全量 Item 事件状态机与更多 Item 类型。
- `kl exec --json` 已复用事件流并输出 Codex 风格 JSONL，TUI 历史/回放已消费 Core Item；`kl.result` 与 `session.history` 作为兼容结果保留。现有 user.message、turn.delta/reasoning、web_search、tool.*、context.compacted、subagent.activity 与终态结算已通过 `EventParams.items` 优先消费，旧 Core 仍回退 raw event；审批/权限/用户输入等控制事件继续保留 raw 通道。
- 拆分 Approval/Sandbox/Network/AgentMode；保留旧参数适配并给出显式迁移。
- TUI 改为 Item reducer，补队列恢复、错误和重连。

验收：CLI JSONL、TUI replay 和 SDK 得到完全相同的 Item；切换客户端/重启 daemon 不丢队列、不重复副作用；旧数据可读。

### 阶段 2：完整编码工作流

- 交互式 PTY/后台终端、结构化工具生命周期、Codex 格式 `apply_patch`、worktree、Git diff、Review、request permissions、Plan/Goal（worktree、后台 PTY/`process.*`、`process.event`、`/ps`、`/stop`、后台终端 Pane 与 tail/补洞、`apply_patch` 已落地；vt100 屏幕仿真与常用终端键位/粘贴已补，更丰富终端键位继续扩充（多资源审批已补齐））。
- 已落地：`.git` 根到 workspace 的 AGENTS 祖先链、`AGENTS.override.md` 优先、可配置 `project_root_markers`/fallback 文件名/总预算、home override、16KB/32KB 截断预算、压缩/recap、跨会话正文搜索与可重建持久化索引、上下文预算/remaining、new-context 窗口边界、统一来源事件、生命周期 Hooks 上下文与 MCP 资源上下文；待补：更深目标文件目录级动态指令加载。
- TUI `/ps`、`/stop` 已接入 Core 进程表并共享模型 `job`，Enter 可进入实时后台终端 Pane（tail、输入、resize、终止、重连补洞）；`/recap`、`/plan`、`/goal`、`/persistent`、`/init`、`/pwd`、`/diff`、`/worktree`、`/mention`、`/cd` 已完成。后续补结构化工具生命周期与更丰富终端键位。

验收：长任务可排队/steer/恢复；后台终端在 TUI 可见并可输入/resize/终止；Review 和 worktree 在 CLI、TUI 调用同一 Core 操作；安全测试全部 fail-closed。

### 阶段 3：扩展和多代理

- MCP stdio/Streamable HTTP、资源/模板/Prompt/状态/热重载/资源上下文与当前会话工作区重载、资源订阅与 `mcp.event` 事件流、list_changed 目录热刷新/自动工具注册、`resource_updated` 上下文重注入与会话级客户端生命周期已落地。生命周期 Hooks、Skills 启停与额外根已落地；Plugins 检查和本地市场。
- 持久化子代理 Session、消息、等待、续聊、打断和关闭、`/subagents` 切换，侧对话 `/side` / `/btw`、隔离边界、关闭确认和返回切换，以及 Agent Command Center（`/agents`、`kl agents`、pin/hide/stop）、子代理活动流和会话树代理消息板已落地。
- 工具搜索/延迟加载已落地：内置工具保持 eager，动态 MCP/插件工具延迟加载，按会话持久化激活集合；剩余 code mode；保留并行工具执行与资源互斥。

验收：子代理可见、可切换、可取消；侧对话不污染主 transcript；MCP 无需重启 Core 可重载；Hooks 顺序、超时和附加内容可测；code mode 不能绕过策略。

### 阶段 4：Provider、媒体和 TUI 深化

- Provider 路由能力矩阵、结构化输出、生成控制、会话级缓存 key/TTL、OpenAI Responses hosted `web_search` 请求与进度 Item/TUI 已落地（tools/parallel_tools/vision/prompt_cache/search_tool/reasoning_effort/reasoning_summary/output_verbosity/structured_output、OpenAI 原生 `json_schema`、`reasoning.summary`、`text.verbosity`/`verbosity`、稳定或显式/省略的 `prompt_cache_key` 与 `prompt_cache_options.ttl`、其他路由明确的 prompt 降级与 fail-closed 门控）；`kl provider models` 与 TUI 模型发现/单模型写回已落地，继续补上下文与模型续接能力；图片输入/查看/生成和 Realtime 按能力开放。
- 表格/语法/链接/图片渲染、完整 inline/raw scrollback、屏幕阅读器、本地完成通知和 transcript 性能。
- 已补 `/export`、`/copy`、`/raw`、`/rollout`、`/warnings`、`/config` 生成控制面板、`/debug-config`、`/features`、`/daemon` 状态与本地生命周期、`/keymap`、`/title`、`/statusline`、本地终端通知、屏幕阅读器探测、稳定 transcript 增量缓存、扩展 Markdown（含引用式链接/脚注/数学/Mermaid 文本降级）与 `--no-alt-screen` 原生 inline/raw scrollback；全量 overlay 快照、composer 图片附件真实协议（Kitty/iTerm2/Sixel）以及 transcript/Markdown 本地图片与 `view_image` 成功结果 raster 已落地。

验收：Provider 不支持某项能力时 TUI/CLI 明确降级；大历史与实时输出达到性能目标；图形/无图形终端、读屏、Windows Terminal/WSL/Unix 终端行为可测。

### 阶段 5：平台收口

- 完成 CLI 命令迁移、completion、update、doctor、execpolicy、迁移工具和兼容别名。
- 更新文档、键位/命令帮助和 Codex 对照 manifest；删除客户端本地队列、重复 provider 推断和旧手写解析路径。
- 不创建 Tauri 工程，不迁移桌面 app-server 资源。

验收：控制表全部通过；`kl --help`、斜杠命令帮助、Codex 参照清单一致；无登录/云端点残留；三平台 release smoke 通过。

## 7. 测试与发布门禁

- Protocol：v1 兼容、v2 Item 快照、分页、revision、重连补洞、幂等写、重启恢复。
- Agent/Tools：并行 CallId、结构化输出、取消、超时、压缩、队列/steer、子代理、PTY 孤儿清理、MCP reload、Hook 顺序。
- CLI：帮助/冲突/别名、stdin、JSONL 顺序、退出码、无 TTY 审批拒绝、output schema、resume/fork、`-o`、`--ephemeral`。
- TUI：Keymap/Vim、IME/CJK、resize/换行、原始/inline 模式、屏幕阅读、终端无图形降级、所有 overlay 快照、reduced-motion 和现有动效契约。
- 安全：审批与沙箱分离、路径穿越、符号链接、工作区外写入、网络域限制、权限升级、execpolicy 最严优先、插件/来源校验、密钥脱敏。
- 性能：1 万 Item 会话、持续流式输出、大工具输出、长 Markdown/表格、后台终端和跨会话搜索；TUI 仍维持当前 120 FPS 上限和按需重绘。
- CI 不依赖真实 Provider；用 ScriptedProvider 和本地假 MCP/假终端。真实 Provider、语音和系统沙箱只做凭据/设备门控 smoke。

## 8. 默认决策与风险

- Provider API Key 属于资源配置，保留 `provider key` 管理；不增加账号登录。
- 保留 KL 的本地优先、插件完整性、审计和 daemon/lease/replay 设计；只移植 Codex 能力，不整体复制其 crate 图。
- Codex TUI-only 的装饰能力（Pets、主题、标题、statusline）仍在控制表中，但排在 Core/CLI 编码能力之后；标题/statusline 已按真实配置、渲染和持久化补齐，不得用它们替代功能迁移。
- Codex 账号、云端 Apps、远程控制、云环境和 app-server 桌面资源不能无损迁移到纯 CLI/TUI；本方案以不提供这些入口为明确边界，不制造虚假的本地替代。
- 本方案基于静态源码和代码对照，没有构建/运行 Codex 或 KL，也没有逐条阅读 Codex 的全部测试。阶段 0 必须补齐能力控制表和许可证检查后，才能宣称“完整迁移”。
