# KL GUI 方案 V1：Codex Desktop 对齐的全量产品设计规范

> 状态：产品设计主规范；`必须` 为硬约束，`应该` 为默认设计，`可选` 为后续增强。
>
> 更新日期：2026-11-26。
>
> 代码基线：`dev` / `main` `a5ef09e`；现有 GUI 基线为 `960d760`。
> 当前实现基线（2026-11-30）：`dev` `55128de`；本文的“现状”标记仍按 `a5ef09e` 保守记录。
>
> 客户端：Avalonia 12.1.4 / .NET 10，Windows、macOS、Linux。
>
> 参考对象：本地 Codex Desktop。视觉与交互尽量 1:1 对齐；架构、安全与平台差异服从 KL 约束。
>
> 文档关系：本文件是 GUI 产品/设计/验收主规范；[`UI方案.md`](UI方案.md) 保留为 V3 设计记录；[`../docs/gui/mvp-spec.md`](../docs/gui/mvp-spec.md) 是实现与 Core 契约参考；[`KL方案.md`](KL方案.md) 是产品总方案；[`up.md`](up.md) 是热更新方案。

---

## 0. 阅读方式与状态标记

### 0.1 三类状态不能混淆

| 标记 | 含义 | 写作要求 |
|---|---|---|
| **现状** | `a5ef09e` 已有代码/测试支持 | 必须给出代码入口或验收证据 |
| **目标** | 本规范要求达到、但尚未完整实现 | 不得写成“已完成” |
| **待定** | 需要产品决策、实测或后端能力 | 写出决策条件和备选，不假装已有答案 |

“页面存在”不等于“功能可用”。所有设置和按钮必须标注数据来源：**Core-backed**、**GUI-local**、**UI-only** 或 **Remote-disabled**。

### 0.2 优先级

- **P0**：安全、数据边界、会话正确性、发布可验证性。
- **P1**：核心体验、Codex 对齐、性能与主要缺口。
- **P2**：效率增强、跨平台完善和高级能力。

优先级只决定顺序，不降低验收标准。

---

## 1. 产品定位与设计原则

### 1.1 一句话定位

KL GUI 是一个本地优先的 AI 编码工作区：它不是网页聊天框，也不是 Core 的遥控器，而是建立在同一可信 Core 之上的正式桌面客户端。

### 1.2 设计目标

1. **本地优先**：本地模式下项目、会话、记忆、插件与配置归属于本机；远程模式下业务数据归属于 Core 所在机器，GUI 仅保留本机 UI 状态、附件和连接信息。
2. **可信执行**：GUI 只呈现和请求；工具、策略、沙箱、审计、Provider 调用全部留在 Core。
3. **低干扰**：默认紧凑、安静、层级清楚；只有运行、审批、错误和需要决策时突出。
4. **可审计**：每个工具调用有身份、命令/参数、状态、输出和关联会话。
5. **键盘优先**：发送、搜索、导航、审批、命令与关闭弹层都有可预测键位。
6. **跨平台一致**：设计语言一致，窗口按钮、文件选择器、快捷键和沙箱行为遵循平台惯例。
7. **状态可恢复**：断线、切页、切会话、重启后不丢真实历史，不伪造成功。

### 1.3 非目标

- 不把 Agent Loop、Tool Pipeline、Policy、Sandbox、Audit 复制到 C#。
- 不直接读写 Core 的 session/event/config 私有文件。
- 不读取或展示 `~/.kl/credentials/*.key` 明文。
- 不引入 Codex 账户、订阅、云电脑、浏览器操控等 KL 尚不存在的后端。
- 不让产品运行时依赖 Python；Python 仅用于构建、检查、打包和基准。
- 不把所有设置页做成真实功能；UI-only 必须明确标注。
- 不为动画牺牲布局稳定性、点击命中、性能或无障碍。

### 1.4 成功标准

用户在不理解协议的前提下，也能完成：新建/恢复会话、选择项目与模型、发送任务、理解工具进度、作出审批、取消任务、查看历史、调整设置，并在断线后恢复。开发者能依据本文件判断一个交互“是否像 Codex”“是否属于 Core”“如何验收”。

---

## 2. 不可破坏的架构边界

### 2.1 进程与数据流

```text
GUI (Avalonia)
  └─ Kl.Client
       └─ JSON-RPC 2.0：stdio / named pipe / UDS / TCP+TLS
            └─ kl-core
                 ├─ sessions / events / replay / lease
                 ├─ agent / tools / policy / sandbox / audit
                 ├─ providers / skills / hooks / MCP / plugins
                 └─ ~/.kl 私有数据
```

### 2.2 硬约束

1. GUI **必须**通过 `Kl.Client` 请求会话、事件、审批、历史、配置和自动化。
2. GUI **不得**把工具执行重新实现到 C#。现状例外是本机辅助终端、Git CLI、附件/文件索引和配置文件打开；这些不是 Agent Tool Pipeline，远程模式必须逐项明确禁用。
3. Provider 调用只允许发生在 Core；GUI 不得直接调用模型 API。
4. GUI **不得**把 hover、pressed、页面切换等 UI 状态写成 Core 状态。
5. 页面切换 **不得**复制、重建或重置 Core session。
6. **目标**：空会话首次发送后才创建并持久化；**现状**：当前会提前 `session.create`。
7. **目标**：observer 对会话 turn、审批和配置写操作只读。**现状**：Core 只对 `turn.start`、`turn.cancel`、`tool.approval.respond` 强制 writer lease；全局配置、Provider、插件和记忆写入尚无统一角色保护，GUI 必须自律禁用，协议层需另行收口。
8. API Key **只显示**“是否已配置”；修改必须经 Core RPC。
9. 产品发布默认 self-contained `bin/gui`，`kl-core.exe` 与 `kl-sandbox-runner.exe` 位于应用旁；不得依赖 `core/` 子目录或 Python。`--framework-dependent` 与 `--single-file` 是显式可选部署方式。
10. 下载、更新、插件和日志 **不得**将会话、密钥、令牌或私密 prompt 写入非授权位置。

### 2.3 数据所有权

| 数据 | 所有者 | GUI 权利 |
|---|---|---|
| 三方写边界 | Core session/event/config 真值；GUI 本机辅助能力为例外 | 经协议访问；不直接读 Core 私有文件 |
| Provider、模型、审批策略、推理强度配置 | Core | 经 `provider.*`、`permissions.*`、`agent.config.*` 等定向 RPC 读写 |
| API Key | Core credentials | 只读“已配置”标志，不读明文 |
| 工作区/用户记忆 | Core | 经 `memory.*` CRUD；实际为用户 `~/.kl/memories` 与 workspace `.kl/memory` |
| GUI transcript 缓存 | GUI | 不落盘；仅在内存中保留本次运行的会话正文，历史以 Core 为准 |
| Skills | Core 发现/读取 | `skill.list` / `skill.get` |
| MCP | Core | `mcp.list`；不私启服务器 |
| 插件目录 | Core/GUI 共享 | 目录与导入 UI；运行仍由 Core 管理 |
| GUI 布局、置顶、草稿、归档显示、用量缓存 | GUI | `~/.kl/gui/state.json`（默认 gzip） |
| GUI 附件与 Provider 缓存 | GUI | `~/.kl/attachments/<sessionId>`、`~/.kl/gui/providers-cache.json` |
| 远程 Core token | GUI | `~/.kl/credentials/core.token`；不明文显示 |
| 构建产物、缓存 | 仓库 | `bin/`、`target/`、项目 `bin/obj` |

---

## 3. Codex Desktop 参考基线与提取方法

### 3.1 参考规则

- 只参考本地安装包的渲染资源与可见界面，不复制代码、品牌文案或账号功能。
- 每个数值标注来源等级：**A=renderer 资源**、**B=运行中截图/UIA 安全导航**、**C=KL 设计判断/待实测**。
- Codex 与 KL 冲突时：视觉层级、尺寸、交互尽量对齐；安全、协议、跨平台和本地优先服从 KL。
- 资源文件可能随版本变化；升级 Codex 后必须重新核对版本和关键 token。

### 3.2 当前证据状态

| 项目 | 状态 | 处理 |
|---|---|---|
| 本地 Codex 安装版本 | **已确认** | `OpenAI.Codex` `26.1120.5083.0`；renderer `package.json` 为 `26.1120.41243` |
| Renderer 归档位置 | **已定位** | `app/resources/app.asar`；入口 `webview/webview/index.html` |
| 主要视觉样式 | **已提取** | `webview/assets/async/4ff0598cbb79.css`（1,504,867 bytes） |
| 尺寸/字体/圆角/阴影/动效 | **部分确认** | 见 3.4；多作用域值不等于 Windows 最终实测 |
| 运行中窗口布局与控件取色 | **已采样** | 见 3.3；未读取对话正文 |
| Rail/sidebar 最终宽度、窗口尺寸 | **部分取得** | 运行截图可测局部几何；完整边界待逐帧复核 |
| KL 现有视觉 token | 已有 | 以 `gui/Kl.Gui/App.axaml`、`Styles/*.axaml` 为准 |

**证据边界**：以下数值来自 renderer 资源，属于“资源精确值”，不是“当前 Windows 窗口最终实测值”。CSS 同名变量存在主题/作用域覆盖；`52px` rail、`238–360px` sidebar、`#0D0D0F`、Inter 和 `200ms` 侧栏动画仍是 KL 设计值，不能标成 Codex 官方最终值。

### 3.3 运行中 Codex Desktop 实测

观察对象：本机正在运行的 `ChatGPT.exe` 主窗口（安装版本 `26.1120.5083.0`）。只观察界面，不读取对话正文、凭据、session 或缓存。

截图样本（仅用于 UI 几何/取色，不写入仓库）：

- `codex-foreground.png`：1100×800 的窗口区域截图。
- `codex-empty-current.png`：1920×1080 桌面截图，窗口约位于 `x=399..1494`、`y=50..895`。
- `codex-current.png`：1920×1080 桌面截图，含设置页与命令面板。

#### 窗口与三栏几何

| 区域 | 运行截图观测 | 等级 | 说明 |
|---|---|---|---|
| 屏幕/缩放 | 1920×1080；窗口截图按 1:1 像素采样 | B | 未通过系统 API 单独确认 DPI |
| 窗口外框 | 约 `1096×846` | B | 桌面截图中 Codex 前台窗口边界 |
| 顶部菜单栏 | 约 `36px` | B | File / Edit / View / Help 所在行 |
| 应用 header | 约 `52px` | B | Codex 标题、通知、搜索所在行 |
| Rail | 约 `48px` | B | 左侧图标列；不是 CSS 中某个 token 的直接结论 |
| Sidebar | 约 `256px` | B | 项目、Pinned、Recents 所在列 |
| Main | 剩余约 `792px` | B | 空状态与 composer 区域 |
| 设置内容行 | 运行样本约 `64px` | B | 与 CSS `--height-token-settings-row` 一致 |
| Composer 底部区域 | 卡片约 `112px` 高 | B | 空输入、附件/权限/model footer 可见 |

这些数值是**本次运行窗口的观测值**，不是所有 DPI、主题和窗口尺寸下的固定值。Rail/sidebar 的最终宽度仍需交互逐帧复核。

#### 运行截图取色

从 `codex-foreground.png` 采样：

| 位置/区域 | 采样 HEX | 说明 |
|---|---|---|
| 左侧 rail 背景 | `#010A19` / `#020A17` | 截图采样；半透明/合成结果 |
| Sidebar 背景 | `#0F0F10` | 与 KL 当前 sidebar 接近 |
| Main 背景 | `#0F0F11` | 与 KL 当前 main 一致 |
| 项目选中行 | `#1E1E1F` | Pinned/Projects 的选中行 |
| Composer 输入卡 | `#262729` | 底部主输入卡 |
| Composer 底部 footer | `#1C1C1E` | 卡片下半部 |
| 次级文字/图标 | `#535355` | 侧栏箭头/次级图标采样 |
| 主文字附近 | `#626264` | 需结合具体文字边缘，不作为全局 token |

**重要**：截图采样包含 Windows 桌面合成、透明度和抗锯齿影响，不能替代 CSS 变量。KL 当前 `#0F0F10`、`#0F0F11`、`#262729` 与本次 Codex 运行样本一致或非常接近，可继续使用；Rail 的 `#010A19` 是本次主题/合成结果，不应直接替换所有平台的 Rail token。

#### 空状态与 Composer 实测

- 空状态居中显示一个低对比“工作气泡”图标。
- 主提示语为项目上下文问题，字号大、字重正常，不是卡片标题。
- 图标与提示语整体位于主内容上半部；下方留出大面积呼吸空间。
- Composer 位于底部，左右留有明显边距，不贴窗口边缘。
- Composer 顶部包含“当前计算机 / 当前项目”两个上下文 chip。
- 输入区默认提示为轻量文本；底部包含添加、权限、模型等入口。
- 空状态没有标尺、假 tick、假历史或假 usage。
- 窗口关闭/最大化按钮位于右上角；菜单栏不遮挡应用 header。

#### 当前可确认的交互状态

| 控件 | 状态 | 观测 |
|---|---|---|
| Rail Home | selected | 实心/高对比图标 + 深色选中底 |
| Rail 其他入口 | idle | 低对比描边图标 |
| 项目行 `kl` | selected/hover | `#1E1E1F` 填充，圆角矩形 |
| 搜索按钮 | idle | header 右侧放大镜 |
| 通知按钮 | idle | header 右侧铃铛 |
| New chat | 可点击 | 侧栏顶部独立动作行 |
| 底部上传/入口 | 可点击 | rail 下方独立圆形/胶囊按钮 |
| 设置入口 | 可点击 | 左下角独立图标按钮 |

完整 hover/pressed/focus 的逐帧时序见后续动画章节；未安全触发的状态不冒充已实测。

### 3.4 Codex 资源中可证明的 Token

来源均为 `app.asar → webview/assets/async/4ff0598cbb79.css`，除特别注明外。

#### 间距与尺寸

```css
--spacing: .25rem;                         /* 4px */
--height-toolbar: 46px;                    /* 基础定义 */
--height-toolbar: calc(var(--spacing) * 13); /* 52px，作用域覆盖 */
--app-shell-header-height: calc(var(--spacing) * 9);       /* 36px */
--app-shell-titlebar-height: calc(var(--spacing) * 2);     /* 8px，基础定义 */
--app-shell-titlebar-height: var(--height-toolbar);        /* 作用域覆盖 */
--sidebar-navigation-header-height: var(--height-toolbar);
--height-token-settings-row: 4rem;          /* 64px */
--height-token-empty-state-page: 26.25rem;  /* 420px */
```

不能把 `8/36/46/52px` 中任意一个直接认定为 Windows 最终标题栏高度。

Composer：

```css
--padding-composer-input:
  calc(var(--spacing) * 3.75)
  calc(var(--spacing) * 4.5)
  calc(var(--spacing) * 4);                /* 15px 18px 16px */
--spacing-composer-input-footer: calc(var(--spacing) * 2); /* 8px */
--spacing-composer-footer-bottom: calc(var(--spacing) * 2);/* 8px */
--composer-editor-single-line-height: calc(var(--spacing) * 9); /* fallback 36px */
```

另一作用域使用 `0 12px` 内边距、`5px` 控件间距和 `20px` 行高；最终值取决于组件上下文。

主内容与 Markdown：

```css
--thread-content-max-width: none;
--markdown-wide-block-max-width: 64rem;     /* 1024px */
--markdown-wide-block-max-height: 80vh;
```

部分 home/composer 上下文将宽块限制为 `56rem`（896px）。

#### 字体

```css
--font-sans-default:
  -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
--font-mono-default:
  ui-monospace, "SFMono-Regular", "SF Mono", menlo, consolas,
  "Liberation Mono", monospace;
--font-sans: var(--font-ui-family, var(--font-sans-default));
--font-content: var(--codex-content-font-family, var(--font-sans));
```

主题中还有更完整的系统字体栈，个别规则使用 `OpenAI Sans, Arial, sans-serif`。**Codex 默认正文字体不是写死的 Inter。**

#### 圆角

```css
--radius-2xs-base: .125rem; /* 2px */
--radius-xs-base: .25rem;   /* 4px */
--radius-sm-base: .375rem;  /* 6px */
--radius-md-base: .5rem;    /* 8px */
--radius-lg-base: .625rem;  /* 10px */
--radius-xl-base: .75rem;   /* 12px */
--radius-2xl-base: 1rem;    /* 16px */
--radius-3xl-base: 1.25rem; /* 20px */
--radius-4xl-base: 1.5rem;  /* 24px */
```

部分组件作用域会覆盖为更紧凑比例。Composer 基础定义 `--composer-surface-border-radius: 0px`，但其他规则引用 `--composer-border-radius`，不能把 0px 当最终全局值。

#### 阴影

```css
--shadow-card: 0px 4px 16px 0px #0000000d;
--drop-shadow-card: 0px 4px 8px #0000000d;
--shadow:
  0 10px 15px -3px light-dark(#0000001a, #0003),
  0 4px 6px -4px light-dark(#0000001a, #0003);
--shadow-hairline: 0px 0px 0px .5px #0000001a;
```

实际组件可见 `box-shadow: var(--shadow), var(--shadow-hairline)`。

#### 颜色与表面

Codex 使用语义 token、`light-dark()` 与 `color-mix()`，不是逐区域固定 HEX：

```css
--app-color-background-surface:
  light-dark(var(--gray-fixed-0), var(--gray-fixed-900));
--app-color-background-surface-under:
  light-dark(var(--gray-fixed-50), black);
--app-shell-sidebar-docked-background: var(--color-surface);
--app-shell-page-window-fill:
  light-dark(var(--color-surface-secondary), var(--color-surface-tertiary));
--app-color-text-foreground:
  light-dark(#1a1c1f, var(--gray-fixed-150));
--color-token-border-default:
  var(--color-border,
      color-mix(in oklab, var(--app-color-text-foreground) 8%, transparent));
```

深色侧栏存在 `color-mix(in oklab, var(--color-surface) 65%, transparent)` 覆盖；页面存在 80%/85% 透明混合覆盖。`gray-fixed-*` 的最终 RGB 尚未全部解析，不能声称 Codex 深色主背景等于 KL 的 `#0F0F11`。

#### 动效

```css
--transition-duration-basic: .15s;
--transition-ease-basic: ease;
--animation-duration-streaming-text: .7s;
--animate-token-pulsing-dot:
  token-pulsing-dot 1.25s infinite ease-in-out;
transition: background-color .15s, opacity .15s;
```

启动页 `webview/webview/index.html`：

```css
.startup-loader__logo { width: 56px; height: 56px; }
animation: startup-openai-blossom-shimmer 2200ms
  cubic-bezier(0.4, 0, 0.2, 1) infinite;
@media (prefers-reduced-motion: reduce) { /* 装饰动画关闭 */ }
```

未找到 rail/sidebar 展开、页面切换、菜单开关的精确 duration/easing。

### 3.5 KL 对齐决策

1. 采用 Codex 的 4px 基础间距与 `2/4/6/8/10/12/16/20/24px` 圆角阶梯作为后续 token 校准依据。
2. 基础交互过渡向 `150ms ease` 对齐；运行脉动向 `1.25s ease-in-out` 对齐。现有 `200ms` 侧栏动画在取得 Codex 精确值前保留。
3. 字体采用“系统栈优先、Inter 可配置”的方向，避免把 Inter 当成 Codex 原生字体；中文回退 Microsoft YaHei。
4. 颜色保持 KL 当前 HEX token 可用，但新增表面/文本/边框语义层，为 `light-dark`/透明混合迁移留出路径。
5. 主内容不强行复刻 Codex 的 `none`；KL 保留 `736–960px` 阅读列，宽 Markdown 参考 `64rem`。
6. 设置内容行参考 `64px` token；KL 的 `32px` 是导航行，不是同一组件，不直接替换。
7. Windows 最终标题栏、rail/sidebar 宽度、composer 最终尺寸继续以实机测量为准。

---

## 4. 信息架构与导航

### 4.1 全局结构

```text
自定义标题栏 / 平台窗口控制
├─ Rail（全局入口）
├─ Sidebar（项目、会话、导航上下文）
└─ Main（Chat / Library / Projects / Plugins / Automation / Settings）
```

- **Rail** 回答“我在哪个功能区”。
- **Sidebar** 回答“我在哪个项目/会话/设置分组”。
- **Main** 回答“我现在做什么”。
- 三者不得承担重复导航；同一动作只保留一个主入口。

### 4.2 页面状态

```text
UiSection = Chat | Library | Projects | Plugins | Automation | Settings
```

| 页面 | Sidebar | Main | 数据来源 |
|---|---|---|---|
| Chat | 项目树 + 最近/置顶会话 | header + transcript + composer | Core + GUI 导航状态 |
| Library | 资料库分类 | 本地 prompt/note 列表与预览 | GUI-local |
| Projects | 项目列表 | 项目卡片、路径、进入/添加 | GUI state + Core workspace |
| Plugins | 插件 / 技能 tab | 目录、导入、技能正文 | 共享目录 + Core RPC |
| Automation | 任务列表/筛选 | 任务详情、执行结果 | GUI-local 调度 + Core 执行 |
| Settings | Codex 分组导航 | 分区设置页 | Core / GUI / UI-only 混合 |

### 4.3 导航规则

1. Rail 选中态唯一；hover/pressed 不产生第二套高亮块。
2. 切页不关闭当前 Core session，但 Chat 返回时必须恢复原会话的显示状态。
3. 从设置打开会话时，先关闭设置页，再选中目标会话；不覆盖 rail。
4. 浏览器式“前进/后退”不是当前目标；至少提供稳定的返回路径和 Esc 语义。
5. 深链接/启动恢复只恢复 GUI 状态，不自动发送、审批或执行任务。
6. 项目入口不得直接弹出系统目录选择器；只有“添加项目”显式触发。

### 4.4 项目与会话模型

- 项目包含：名称、路径、图标/颜色、排序、折叠、最近会话。
- 会话包含：标题、项目、更新时间、置顶、归档、预览摘要。
- 搜索只过滤导航，不改变 Core 历史。
- 拖拽只修改 GUI 导航顺序；不得重写 Core 事件或时间戳。
- 删除会话必须二次确认，并明确不可撤销。

---

## 5. 窗口、布局与响应式

### 5.1 窗口框架

- **现状**：Avalonia 自绘标题栏与窗口控制。
- **必须**：标题栏与主内容使用同一深色背景，不出现系统亮色条。
- **必须**：Windows/macOS/Linux 的关闭、最大化、最小化位置遵循平台惯例。
- **必须**：双击标题栏切换最大化；拖动区域不得覆盖按钮和菜单。
- **应该**：菜单提供文件、编辑、视图、帮助；每项都有快捷键和禁用态。
- **目标**：snapped、maximized、fullscreen 与 DPI 变化下不裁切 composer、审批和窗口按钮。

### 5.2 推荐尺寸阶梯

以下为 KL 当前实现/设计基准；Codex 精确值待 renderer 证据回填。

| 项目 | 窄 | 标准 | 宽 | 说明 |
|---|---:|---:|---:|---|
| 窗口 | 960×640 | 1280×800 | — | 当前最小/设计尺寸 |
| Rail | 52 | 52 | 52 | 按钮 36×36、图标约 18 |
| Sidebar | 238–468 | 默认 238 | 300–360 | XAML 初始 284，运行时以状态为准 |
| Main 阅读列 | 100% | 736–960 | 960 | `MaxWidth` 后必须真正居中 |
| 标尺 | 44 | 44 | 44 | tick canvas 6；预览卡 322×Max220 |
| Composer | 阅读列 736 | 阅读列 736 | 阅读列 960 | 圆角 24；输入 45–180px |
| 标题栏 | 44 | 44 | 44 | 当前根 Grid 第一行 |
| 最小窗口 | 960×640 | 960×640 | — | 当前值；Codex 待核对 |

### 5.3 断点行为

- 侧栏可收起时，Main 获得全部剩余宽度。
- 超宽窗口下，阅读列居中；背景保留，不得左对齐。
- 窄窗口下，优先收起侧栏，不压缩按钮到不可点击。
- 缩放 100%–200% 不产生横向滚动；文本可换行，代码块内部横向滚动。
- 拖拽调整宽度实时预览，松手后持久化；取消动画不能改变点击热区。

### 5.4 布局稳定性

- 打开 chip、菜单、审批面板不得推动 transcript 产生跳动。
- 运行状态改变只更新状态区，不改变行高与横向位置。
- Chevron 只旋转图标；展开面板在下方淡入，不挤跳正在阅读的内容。
- 所有弹层锚定明确，超出视口时翻转/夹取，不遮挡窗口控制。

---

## 6. 视觉系统

### 6.1 现有深色基准

以 `App.axaml` 和 `Styles/Controls.axaml` 为准：

| Token | 颜色 | 用途 |
|---|---|---|
| Rail background | `#0D0D0F` | 第一栏 |
| Sidebar background | `#0F0F10` | 第二栏 |
| Main background | `#0F0F11` | 第三栏 |
| Rail active | `#1C1C1E` | 当前全局入口 |
| Tooltip fill | `#202022` | 悬浮提示 |
| More menu fill | `#1C1C1E` | 更多菜单 |
| More menu hover | `#2C2C2F` | 更多菜单 hover |
| Pressed fill | `#2B2B2F` | 普通 pressed |
| Pressed fill strong | `#343438` | 强 pressed |
| Composer fill | `#262729` | 输入卡片 |
| Text primary | `#E3E4E6` | 主文字 |
| Text secondary | `#A2A3A6` | 次文字 |
| Text tertiary | `#7C7D81` | 辅助文字 |
| Icon idle | `#727274` | 未选图标 |
| Icon hover | `#E3E4E6` | hover |
| Icon active | `#E3E4E6` | 选中 |

本表以 `Styles/ThemeDark.axaml` 为准；`plan/UI方案.md` 中较早的 `#F4F4F5`、`#C8C9CC`、`#96979B`、`#8B8C90`、`#28282A` 等已不是当前主题精确值。新增颜色必须进入 token，不在单个页面硬编码。

### 6.2 字体与排版

- **字体**：系统字体栈优先（Segoe UI / -apple-system / system-ui），Inter 作为可选 UI 字体；中文回退 Microsoft YaHei。代码字体使用 ui-monospace / SF Mono / Consolas 栈。Codex 默认并非写死 Inter。
- **原则**：界面小字号保持清晰，正文优先舒适；不以缩小文字解决布局问题。
- 正文、标题、辅助文本、代码、按钮分别定义字号/字重/行高 token。
- 中文与英文共享布局；长英文模型名、路径和错误信息不得无提示截断。
- 数字、token、费用使用等宽数字或统一对齐，避免刷新跳动。

### 6.3 间距、圆角与边框

- 使用 4px 基础间距与 `4/8/12/16/24/32` 页面留白阶梯；组件间距遵循 §3.4 的 Codex 表达式。
- 圆角采用 Codex 资源阶梯 `2/4/6/8/10/12/16/20/24px`；卡片、输入框、菜单、chip 按组件类型映射，不逐页随意变化。
- 边框保持 1px、低对比；选中态不能只靠边框，必须有填充/图标/字重变化。
- 阴影只用于浮层；普通列表和页面不使用“卡片套卡片”。

### 6.4 控件状态

每个交互控件必须定义：normal、hover、pressed、selected、disabled、focus、loading、error。

- hover 底色必须从同色 alpha-0 开始，不能从 `Transparent` 开始，避免移出闪白。
- 旧选中项立即取消，不产生双选中。
- 键盘焦点有清晰焦点环，不被 hover 样式覆盖。
- 禁用控件不得仍可点击，但保留可读标签说明原因。
- loading 不阻塞无关区域；错误态提供重试或下一步。

### 6.5 图标

- 使用统一描边/填充体系，尺寸通常为 16/18/24。
- 状态图标与动作图标分离；成功、失败、运行、取消有稳定语义。
- 不混用系统 emoji；平台差异仅限窗口和文件系统图标。

---

## 7. 聊天页

### 7.1 页面结构

```text
Chat Header（标题、项目、状态、操作）
Transcript（可滚动、可虚拟化）
  ├─ User message
  ├─ Assistant Markdown
  ├─ Reasoning activity
  ├─ Tool activity group
  └─ Error / usage
Composer（附件、输入、模型、强度、权限、发送/停止）
```

### 7.2 空状态

- 星形/品牌图标、主标题、项目行与主 composer 居中。
- **目标**：不显示假历史、假标尺 tick、假 usage；首次真实发送前不产生持久化会话。
- **现状**：`EnsureCoreSessionAsync` 只在首次真实发送时创建 Core session；空 draft 不创建 Core rollout，但 GUI 仍会缓存空 draft 状态。`session.create` 本身会立即写空 rollout，真正的 lazy/draft 语义需要 Core 配合。
- 空状态仍可输入 `/`、`@`。

### 7.3 会话 header

- 显示会话标题、项目、writer/observer、连接与运行状态。
- 操作包括重命名、归档、删除、导出/复制等已有能力；危险动作二次确认。
- observer 会话显示只读提示，审批和发送不可用。

### 7.4 用户消息

- 右对齐气泡，最大宽度限制，长文本换行。
- 附件以 chip/缩略图展示，不把二进制内容塞入 transcript。
- **目标**：发送失败保留输入内容，允许重试；不得显示为已成功。**现状**：Core 启动失败会保留草稿；进入 `RunTurnAsync` 后失败不自动恢复普通输入的 composer。

### 7.5 Assistant Markdown

- 左对齐 Markdown：标题、列表、引用、表格、链接、inline code、代码块。
- 链接可点击但危险协议需拦截；外部链接打开前显示目标。
- 工具输出按纯文本处理，不把 ANSI 渲染成 HTML。
- 长内容默认折叠/懒渲染，保留“展开全部”和复制入口。

### 7.6 Reasoning、错误与用量

- reasoning 使用低对比活动行，可展开；不伪装成最终回答。
- error 显示原因、是否可重试、关联 turn；敏感信息脱敏。
- usage/cost 仅在真实事件到达后显示；未知价格不得臆造。

### 7.7 滚动与虚拟化

**现状**：transcript 未虚拟化。2026-11-27 试装 `VirtualizingStackPanel` 后，增量消息 + `ScrollToEnd` 会触发 ScrollViewer 持续抖动并导致测试宿主崩溃，已回退为 `StackPanel`，虚拟化待上游修复或改用 `ItemsRepeater`。标尺已改为按 `Messages` 索引 + 实测高度/均值估算的映射，不再依赖已实现容器，每 user turn 一个 tick。

**目标**：

1. 采用虚拟列表，只渲染可见项及少量缓冲。
2. 流式追加时保持底部跟随；用户上滚后停止自动跟随。
3. 新消息到达时显示“回到底部”，不强制跳转。
4. 展开/折叠工具项时保持阅读锚点。
5. 切会话时重置滚动到合理位置，并恢复草稿。
6. 标尺 tick 由真实 user turn 派生，能映射到虚拟索引。
7. 1 万条历史下仍可流畅搜索、跳转和展开，内存有上限。

---

## 8. 工具活动、Shell 与审批

### 8.1 活动行模型

- 单工具保持内联活动行。
- 多工具按 turn 分组，默认折叠；组内按 `CallId` 精确配对。
- 每个工具包含：名称、摘要、状态、耗时（如有）、关联 CallId、展开入口。
- 运行、成功、失败、取消有不同图标/颜色，但不改变整行布局。

### 8.2 Shell 面板

- 行文案：`已运行 <command>`；命令使用 chip，状态独立展示。
- 展开显示命令、输出摘要、diff/详情；大输出折叠并限制 UI 渲染长度。
- 复制命令与复制输出分开；失败时保留退出码/错误摘要。
- Windows 与 POSIX 命令展示不强行统一 shell 语法。

### 8.3 工具类型呈现

| 类型 | 主摘要 | 展开内容 |
|---|---|---|
| 文件读取/编辑 | 路径、动作 | diff、片段、行号 |
| 搜索 | 查询、范围、命中数 | 分组命中 |
| Shell | 命令、状态 | stdout/stderr、退出码 |
| Git/worktree | 仓库、动作 | diff、分支、路径 |
| Job | 任务、状态 | 进度、输出、取消 |
| Subagent | 目标、状态 | 子任务摘要 |
| MCP | server/tool | 参数摘要、结果 |
| Plugin | 插件/工具 | 权限、结果 |
| Memory | 范围、动作 | 条目与写入结果 |
| Todo | 列表、进度 | 待办项与状态 |
| Ask user | 问题 | 问题与用户回答 |
| Web fetch | URL、状态 | 允许列表校验、结果摘要 |
| Agent profile | 名称、目标 | 当前预设与能力范围 |

工具摘要遵循“名称 + 一句人话 + 状态”；参数默认折叠，敏感字段脱敏。未知工具使用通用卡片，不丢失原始名称和结果。

### 8.4 审批面板

- 当前会话内显示审批信息；**现状**：审批内联在对应工具项下（`InlineApprovalTemplate`），三档按钮随工具卡片展开；不再使用居中模态卡。
- 三个决定：`allow`、`allow_session`、`deny`。
- 显示动作、资源、命令/参数、风险原因和会话范围。
- 审批期间禁止重复发送；deny/取消后明确任务终止状态。
- observer 只能查看，不能审批。
- 危险动作不可用“默认允许”掩盖；`dontAsk` 等高权限模式需清晰标识。

### 8.5 动效

- Chevron 单图标旋转 90°。
- 展开面板淡入并上移约 3px。
- 运行状态约 1.4s 脉动。
- 动画不得改变行高、滚动位置或点击热区。
- reduced-motion 下保留状态变化，取消循环与位移。

---

## 9. Composer 与命令系统

### 9.1 固定区域

composer 必须包含：附件、多行输入、工作模式、权限 chip、模型 chip、推理强度、发送/停止。

- 发送中主按钮变为停止；停止后可继续输入。
- 审批等待时阻止重复发送，并显示等待原因。
- 断线时显示重连状态，不允许静默排队发送。

### 9.2 模型与推理强度

**现状契约**：

- 关闭态：模型名自然宽度 + 48px 强度槽，整体居中，不截断模型名。
- 打开态：显示「选择模型与强度」，不再是箭头。
- 模型列表宽度按最长模型名自适应，最小 254px。
- 档位来自模型的 `reasoning_efforts`；模型无声明时才 fallback 四档，协议支持多种 effort id，不限于四档。
- 只有最高档文字与整条轨道变紫；低档显示进度色。
- 按 `provider/model` 保存选择；回落链：已保存 → 模型默认 → 更低最近档 → 第一档。

**目标**：模型能力不足时禁用不支持档位；远程/observer 模式给出只读原因。

### 9.3 权限菜单

- 现状三档：请求批准 `ask` / 帮我批准 `auto` / 完全访问 `dontAsk`。
- 选中行整行橙色并带勾；菜单不改变当前任务状态。
- **目标**：第四档“自定义（config.toml）”，需先确认 Core 表达方式，不能让 GUI 私读配置。
- 高权限模式在会话 header 与发送前保持可见。

### 9.4 `/` 命令

- 输入 `/` 弹出命令菜单，宽度约 340，锚定输入框上方。
- 现有命令：`new`、`compact`、`fork`、`settings`、`plugins`、`library`、`doctor`、`review`。
- `↑↓` 选择、`Enter` 确认、`Esc` 关闭、点击选择。
- **目标**：支持带参数命令；参数补全不得把整段命令误当模型消息发送。

### 9.5 `@` 提及

- 输入 `@` 弹出工作区文件菜单，宽度约 400。
- 支持前缀排序、键盘/点击选择、Esc 关闭。
- **目标**：Skills / Plugins 分组；分组不得改变现有文件选择逻辑。
- 文件提及只插入引用，不自动读取 Core 私有文件。

### 9.6 输入行为

- Enter 发送，Shift+Enter 换行；设置可覆盖时必须明确显示。
- IME 组合态不得触发发送或菜单确认。
- 粘贴保留纯文本结构；图片/代码文件按附件能力处理。
- 拖入文本/代码进入附件流程；目录按文本文件展开；图片处理是目标能力。
- 草稿按会话保存；切会话不串草稿；发送成功后清空当前草稿。
- 草稿与输入历史需有大小上限；避免把敏感内容无界写入 GUI 状态。
- 粘贴代码保留语言标记与换行；图片粘贴是否支持多模态取决于 Provider 能力。
- 超长输入给出限制提示，不静默截断。

---

## 10. 对话标尺

### 10.1 行为

- 每个真实 user turn 对应一个 tick；不制造占位假 tick。
- 滚动时当前 tick 高亮；hover 显示即时跟随的预览卡。
- 点击 tick 跳转；预览卡图标可固定/取消当前 turn。
- 标尺只在有会话时显示。
- 当前/选中标记使用 dash + square；hover 只增长，不破坏方形状态。

### 10.2 命中与可访问性

- 视觉窄条，透明命中带更宽。
- 键盘必须能逐 tick 移动、跳转、固定；不能只依赖鼠标。
- 虚拟化后由 turn 索引映射到容器偏移，不使用已销毁的可视树节点。

### 10.3 验收

- 流式追加、展开工具、切换会话、恢复历史时 tick 数量与位置正确。
- hover 不滞后、不遮挡主内容点击。
- 大历史下跳转不产生长循环渲染。

---

## 11. 设置页

### 11.1 结构

- **现状**：设置是独立页面，从 rail 右侧替换 body；rail 保持可见并高亮设置项，被遮住的侧栏与内容区禁用，避免 Tab/快捷键落到后台。`IsSettingsPage` 已随开关生效。`SettingsPane` 共 23 页。
- **目标**：设置成为完整页面，不覆盖 rail，不使用居中模态框；可作为现有页面的分区或目标页，不代表 23 个页面已全部独立实现。
- 第 2 栏：标题「设置」+ 搜索 + 分组标签 + 导航。
- 第 3 栏：大标题 + 分区标题 + 卡片；卡片行左侧标题/说明，右侧控件，1px 分隔。当前 `SettingsPane` 共 23 个页面；表中数据管理、个人资料、语音等可作为现有页面的分区或目标页，不代表 23 个页面已全部独立实现。
- 设置内容行高度参考 Codex `64px` token；KL 的 `32px` 设置导航行保持紧凑，不与内容行混用。
- 通用设置改动即应用；只有需要事务提交的操作才使用“保存”。
- 记住上次设置页；打开时把当前导航项滚到可见位置。
- Ctrl+F 聚焦搜索；Esc 先清空搜索，再关闭设置。
- 设置页按页面语义立即替换（不淡入、不位移），滚动位置回到顶部。

### 11.2 能力分类

| 分类 | 规则 |
|---|---|
| Core-backed | 显示真实数据；写操作必须经 Core RPC；失败回滚 UI（完整回滚为目标） |
| GUI-local | 写 `~/.kl/gui/state.json`；不得冒充 Core 配置 |
| UI-only | 明确“即将支持/仅展示”；点击可打开详情，不伪造成功 |
| Remote-disabled | 显示原因；本地路径/Git/worktree/import 等操作禁用 |

### 11.3 页面目录与数据源

| 页面 | 内容 | 数据源 | 保存语义 |
|---|---|---|---|
| 常规 | 权限、工作模式、排序、语言、启动恢复 | Core + GUI | 即时 |
| 通知 | 筛选、全部已读 | GUI | 即时 |
| 外观 | 字号、侧栏宽度/分组、主题 | GUI | 即时 |
| 已归档聊天 | 列表、恢复 | Core archive + GUI 归档 flag | 显式动作 |
| 快捷键 | 键位捕获、重置与持久化 | GUI-local | 即时 |
| 存储 | 路径、统计、添加工作区 | GUI + 系统 | 显式动作 |
| 使用情况和计费 | token/费用、会话汇总 | Core turn usage + GUI 本地累计 | 自动；不含 Core 历史用量查询 |
| 记忆 | 工作区/用户条目 CRUD | Core `memory.*` | 显式保存 |
| 配置 | 脱敏配置、打开文件 | Core `config.get` | Core 管理 |
| 数据管理 | 目录、导出、清理 | GUI | 显式确认；与部分存储功能合并 |
| 插件/技能 | 目录、导入、MCP、技能正文 | Core/GUI | 混合 |
| Provider/模型 | Provider、模型、强度、Key 状态 | `provider.*`、`config.set_default_model` | Core 管理 |
| 连接 | 本地/远程 endpoint/TLS | GUI + Core handshake | 显式连接 |
| Git/Worktrees | 仓库与工作区操作 | GUI-local Git CLI / Remote-disabled | 显式动作 |
| 审查/审计 | 结果与记录 | Core | 只读/触发 |
| 钩子/环境 | hooks 运行状态、本机 hooks 文件入口 | Core runtime + GUI file action | 混合 |
| 导入 | 外部会话/资料发现与导入 | GUI-local / Remote-disabled | 显式动作 |
| 个人资料 | 真实统计与常用插件；昵称/账户未完整实现 | GUI-local / UI-only | 即时或占位 |
| 语音 | 听写/语音入口 | UI-only | 待定 |
| 迷你界面/智能伙伴 | Codex 对齐入口 | UI-only | 待定 |
| 账户/广告/家长控制等 | Codex 对齐占位 | UI-only | 不伪造 |

### 11.4 搜索

**现状**：检索全部设置页的卡片文本，当前页无命中时自动跳到首个有命中的页面；命中的页面标题与设置项标题用 `HighlightTextBlock` 高亮命中片段；无命中提示保留。仍无独立结果列表。

**目标**：

1. 跨页面检索页面标题、分区、控件标签和说明。
2. 结果显示所属页面与命中片段；点击跳转并高亮。
3. 无结果显示「没有匹配的设置项」。
4. 搜索不触发 Core 写操作，不打开文件选择器。
5. 高亮不破坏 i18n 文本节点和布局。

### 11.5 安全设置

- API Key 只显示“是否已配置”；清空、替换必须显式确认。
- 远程 token 不明文回显；日志与错误中脱敏。
- 删除会话、清理缓存、断开连接、重置设置必须二次确认。
- 打开配置文件是显式动作；GUI 不解析或覆盖用户未授权字段。

---

## 12. 状态模型与 Core 契约

### 12.1 状态分层

```text
UiSection：当前页面
CoreState：Connecting | ReadyWriter | ReadyObserver | TurnRunning |
           WaitingApproval | TurnCompleted | TurnFailed | Reconnecting | Failed
TurnState：Idle | Sending | Running | WaitingApproval | Cancelling | Completed | Failed
ToolState：Pending | Running | Success | Failed | Cancelled
ConnectionState：Disconnected | Connecting | Connected | Reconnecting | Failed
```

UI 状态不得覆盖 Core 状态；断线时保留最后已知会话内容，并明确“可能不完整”。**现状**：代码使用 `IsCoreReady`、`IsCoreBusy`、`IsCoreReadOnly`、`IsBusy`、`IsApprovalOpen` 等 bool 与状态文本；上述 enum 是目标模型，不代表已落地。

### 12.2 会话规则

- 切换会话前取消活动 turn 或请求用户确认，避免旧事件进入新会话。**现状**：运行中切会话/项目通常被拒绝；只有“新建会话”会显式取消 busy turn。
- `session_id + seq` 去重；重连从 `LastSeq` 继续 replay。事件不重复，但断线时正在运行的 turn 不会自动恢复或重发 prompt。
- 单 writer，多 observer；observer 升级必须等待旧 writer detach、断开或租约过期后重新获得租约，不能抢占。
- 页面切换不重建 session。
- **目标**：空会话首次发送后才持久化；**现状**：空 draft 直到首次发送才创建 Core session，但 `session.create` 会立即写空 rollout。

### 12.3 主要协议面

| 能力 | 方法/事件 | GUI 约束 |
|---|---|---|
| 握手 | `kl.handshake` | 校验版本/能力 |
| 会话 | `session.*` | 创建、列表、attach、resume、fork、rename、delete |
| 回合 | `turn.start` / turn 事件 | 带模型、强度、rewind 等参数 |
| 工具 | tool 事件 | 按 CallId 配对 |
| 审批 | approval 事件/响应 | 三决定，observer 只读 |
| 配置 | `config.get`、`agent.config.*`、`provider.*`、`config.set_default_model` | 脱敏读取；只使用定向 setter |
| 权限 | `permissions.get/set` | 即时应用并处理失败 |
| 记忆 | `memory.*` | 用户记忆实际为 `~/.kl/memories`；旧 `memory/` 会迁移 |
| 技能 | `skill.list` / `skill.get` | 列表与正文；无启停/编辑 RPC |
| MCP | `mcp.list` | 已注册工具发现；不提供 server 健康/配置状态 |
| 插件 | `plugin.list/install/reload/enable/disable` | 热重载 RPC 已实现；目录为 GUI/Core 共享 |
| 自动化 | 无专用 RPC | GUI-local 调度；每次创建真实 Core 会话，结果截断保存，不自动删除 |

### 12.4 远程模式

- 支持 endpoint、token、证书指纹固定。
- 本地路径、Git/worktree、import、插件安装、打开本机 hooks/config/KL Home 等操作在远程 Core 下禁用并说明原因。**现状遗漏**：内置终端仍启动本机 ConPTY Shell，目标必须补上 `IsRemoteCore` 禁用。
- 远程错误不得泄露 token、证书私钥或完整私密 prompt。
- **目标**：断线重连使用退避；恢复后校验会话与 seq，不重复事件。**现状**：GUI 最多重连 4 次（400/1600/3600/6400ms）；stdio Core 进程重启会重新加载 history，可能丢失断线期间事件，且不会自动恢复正在运行的 turn。

### 12.5 错误映射

| 错误类型 | UI 行为 |
|---|---|
| Core 未启动/找不到 | 显示诊断路径与构建提示 |
| 协议不兼容 | 阻止写入，显示版本信息 |
| 权限拒绝 | 保留草稿，显示原因与可选操作 |
| 网络/TLS | 显示重连状态，不无限弹窗 |
| 配置无效 | 定位字段，回滚 UI，不覆盖文件 |
| 磁盘/状态写入失败 | 明确未保存，提供重试/导出 |
| Provider 失败 | 显示可重试错误与 turn 关联 |

---

## 13. 动效与反馈

### 13.1 基准速查

| 场景 | 时长 | 位移/曲线 | 规则 |
|---|---:|---|---|
| 侧栏收起/展开 | KL 现 `200ms`；Codex 展开待逐帧，settle `120ms`（A） | 位移，可取消 | Codex 有独立 settle 动画，见 13.3 |
| 侧栏 settle | `120ms ease-out`（A） | 浮层 margin/radius/shadow → docked | `827d8967a7ca.css` |
| 基础 hover/透明度 | `150ms ease`（A） | background-color、opacity | Codex 资源值 |
| 列表行 hover | `75ms ease`（A） | background-color | `062d87be60f0.css` |
| Tooltip 进入 | `300ms` snappy（A） | opacity 0→1、translateY 4px | `00258a1e6048.css` |
| Surface 打开 | `150ms` snappy（A） | entry transform、radius | `00258a1e6048.css` |
| Modal 进入 | `300ms` snappy（A） | opacity 0→1、scale .9→1 | `09332ae67084.css` |
| Modal 退出 | `300ms` snappy（A） | opacity 1→0、scale 1→.9 | 同上 |
| 侧滑 Surface 进入 | View Transition（A） | opacity 0→1、translateX 100%→0 | `09332ae67084.css` |
| 侧滑 Surface 退出 | View Transition（A） | opacity 1→0、translateX 0→100% | 同上 |
| Disclosure 展开 | `200ms ease-out`（A） | grid-template-rows | `00258a1e6048.css` |
| Composer 高度 | `220ms cubic-bezier(.2,0,0,1)`（A） | height/padding-block | `02c645341e97.css` |
| Composer 宽度展开 | `300ms` snappy（A） | width `container-lg`→100% | `7a032518a35e.css` |
| 开关滑块 | `250ms cubic-move`（A） | inset-inline-start | `1f13aed106da.css` |
| 分段控件指示器 | `150ms cubic-move`（A） | transform | `4140b33c407a.css` |
| 流式文本词进入 | `500ms ease-out`（A） | reveal word | `02c645341e97.css`；另有 `.7s` 全局 token |
| 输入中圆点 | `1800ms cubic-bezier(.4,0,.2,1)` infinite（A） | opacity .28→.95、translateY -2.5px | `deb1b6ffbc5a.css` |
| 运行状态 | `1.25s ease-in-out`（A） | scale 1→1.25→1 | `4ff0598cbb79.css` |
| 推理滑杆 | 实时预览 | 磁吸 | 松手才写 Core |

### 13.2 时序与曲线 Token

除 §3.4 的基础值外，renderer 中还可证明以下分级时序：

```css
--transition-duration-basic: .15s;
--transition-duration-moderate: .2s;
--transition-duration-relaxed: .3s;
--ease-basic: ease;
--ease-enter-snappy: cubic-bezier(.23, 1, .32, 1);
--cubic-enter: cubic-bezier(.19, 1, .22, 1);
--cubic-exit: cubic-bezier(.8, 0, .4, 1);
--cubic-exit-snappy: cubic-bezier(.65, 0, .4, 1);
--cubic-move: cubic-bezier(.65, 0, .35, 1);
--ease-card: cubic-bezier(.16, 1, .3, 1);
```

### 13.3 可复用 Keyframes 与实现映射

```css
/* 运行指示点：1.25s ease-in-out infinite */
@keyframes token-pulsing-dot {
  0%, 100% { transform: scale(1); }
  50%      { transform: scale(1.25); }
}

/* 输入中圆点：1.8s cubic-bezier(.4,0,.2,1) infinite */
@keyframes typing-dot-gentle-lift {
  0%, 48%, 100% { opacity: .28; transform: translateY(0); }
  22%           { opacity: .95; transform: translateY(-2.5px); }
}

/* Tooltip：300ms snappy */
@keyframes tip-enter {
  from { opacity: 0; transform: translateY(4px); }
  to   { opacity: 1; transform: translateY(0); }
}

/* Modal：300ms snappy，进入/退出成对 */
@keyframes modal-enter { from { opacity: 0; transform: scale(.9); } }
@keyframes modal-exit  { to   { opacity: 0; transform: scale(.9); } }

/* 右侧 Surface：View Transition */
@keyframes surface-enter { from { opacity: 0; transform: translateX(100%); } }
@keyframes surface-exit  { to   { opacity: 0; transform: translateX(100%); } }

/* Composer 宽度展开：300ms snappy */
@keyframes expand-composer {
  from { width: min(100%, var(--container-lg)); }
  to   { width: 100%; }
}
```

侧栏 settle 不是简单透明度动画，而是从浮层形态过渡到 docked 形态：

```css
@keyframes settle-sidebar {
  from {
    margin-top: 4px;
    margin-bottom: 4px;
    margin-inline-start: 4px;
    border-radius: var(--app-shell-sidebar-popover-radius);
    background-color: var(--app-shell-sidebar-popover-background);
    box-shadow: inset 0 0 0 var(--hairline) var(--app-shell-sidebar-popover-border),
                var(--shadow-card);
  }
  to {
    margin-top: 0;
    margin-bottom: 0;
    margin-inline-start: 0;
    border-start-start-radius: var(--app-shell-window-radius, 12px);
    border-start-end-radius: 0;
    border-end-end-radius: 0;
    border-end-start-radius: var(--app-shell-window-radius, 12px);
    background-color: var(--app-shell-sidebar-docked-background);
    box-shadow: none;
  }
}
/* 使用：animation: .12s ease-out forwards settle-sidebar; */
```

Avalonia 映射：

- `token-pulsing-dot` → 状态图标的 `ScaleTransform` 循环动画。
- `typing-dot-gentle-lift` → 三个圆点错开 delay 的循环动画。
- `tip-enter` → ToolTip/Popup 的 opacity + translateY。
- `modal-enter/exit` → 遮罩 + 卡片双阶段动画；关闭时延迟移除。
- `surface-enter/exit` → 右侧抽屉的 `TranslateTransform.X` + opacity。
- `expand-composer` → Composer 宽度动画；必须限制最大高度，避免键盘弹出时抖动。
- `settle-sidebar` → 侧栏从浮层到 docked 的 margin/radius/shadow 复合动画；Avalonia 需拆分多个 Animation 或使用关键帧。

- 侧栏 settle 动画 `.12s ease-out` 见 `827d8967a7ca.css`；Tooltip/Disclosure 见 `00258a1e6048.css`；Modal/Surface View Transition 见 `09332ae67084.css`；Composer 高度/宽度见 `02c645341e97.css`、`7a032518a35e.css`；开关/分段控件见 `1f13aed106da.css`、`4140b33c407a.css`；输入圆点见 `deb1b6ffbc5a.css`。

### 13.4 完整动画矩阵

“资源值”来自 Codex renderer；“实测值”来自运行中窗口截图/逐帧；“目标值”是 KL 规范。未取得的值明确写待实测，不用推测填充。

| 场景 | 触发 | 时长/easing | 变化属性 | 布局影响 | reduced-motion | KL 落位 |
|---|---|---|---|---|---|---|
| 基础 hover | 指针进入按钮/菜单行 | 通用 `150ms ease`；列表行可见 `75ms ease`（A） | background-color、opacity | 无 | 可缩短为 0 | Avalonia `Transitions` |
| 基础 pressed | 按下 | 通用 `150ms ease`（A） | 背景、边框、图标亮度 | 无 | 可缩短 | `:pressed` + Transition |
| Rail 选中切换 | 点击入口 | 资源通用 `150ms ease`；运行态待逐帧 | 填充、图标线/面切换 | 无 | 立即切换 | 现有 rail 样式扩展 |
| 侧栏展开/收起 | 点击标题栏开关 | 展开时序待实测；settle `120ms ease-out`（A） | width、位移、透明度、margin/radius/shadow | 有，需可取消 | 立即完成 | `DoubleTransition.Width` + 复合关键帧 |
| 页面切换 | Rail/Sidebar 导航 | 运行样本为内容替换；KL 目标 `120ms`，Codex 精确值待逐帧 | opacity、translateY | 无 | 立即显示 | ContentHost 切换动画 |
| 菜单打开 | 点击 more/上下文菜单 | Surface `150ms` snappy（A） | opacity、scale/translateY、radius | 无 | 立即显示 | Popup 打开动画 |
| 菜单关闭 | Esc/点击外部 | Modal/Surface 退出资源为 `300ms`（A） | opacity、scale/translateX | 无 | 立即关闭 | Popup 关闭需自定义生命周期 |
| Hover card/Tooltip | 指针停留 | Tooltip `300ms` snappy + 4px（A） | opacity、translateY | 无 | 立即显示 | 不阻塞主内容 |
| Chevron 展开 | 点击工具行 | 目标短；Codex 运行态待逐帧 | rotate 90° | 无 | 立即切换 | 单图标 RenderTransform |
| 工具面板展开 | 点击 Chevron | Disclosure `200ms ease-out`（A） | grid-template-rows；KL 目标淡入上移 3px | 下方内容下移 | 立即展开 | 高度动画需谨慎 |
| 运行脉动 | turn/tool running | `1.25s ease-in-out infinite`（A） | scale 1→1.25→1 | 无 | 关闭循环 | Avalonia Animation |
| 流式文本 | token delta | 词进入 `500ms ease-out`；全局 token `.7s`（A） | opacity/transform | 无 | 关闭 token 动画 | 不做逐 token 布局动画 |
| 输入中圆点 | 等待输入/处理 | `1800ms` ease-in-out infinite（A） | opacity/translateY -2.5px | 无 | 关闭循环 | 三点错峰动画 |
| Composer 高度 | 输入换行/展开 | `220ms cubic-bezier(.2,0,0,1)`（A） | height、padding-block | 有 | 立即调整 | 限制最大高度 |
| Composer 宽度 | 空态进入/展开 | `300ms` snappy（A） | width | 有 | 立即到位 | 不与高度动画叠加 |
| 开关 | 点击 toggle | `250ms cubic-move`（A） | thumb inset-inline-start | 无 | 立即切换 | ToggleSwitch 模板动画 |
| 分段控件指示器 | 切换选项 | `150ms cubic-move`（A） | transform | 无 | 立即切换 | Segmented 模板动画 |
| 推理滑杆 | 拖动/松手 | 实时预览（现有） | thumb/track/fill | 无 | 保留拖动反馈 | Pointer + tween，松手写 Core |
| 弹层打开 | 命令面板/审批/详情 | Modal `300ms` snappy（A） | opacity、scale .9→1 | 无 | 立即显示 | Overlay + Animation |
| 弹层关闭 | Esc/遮罩/完成 | Modal/Surface `300ms` snappy（A） | opacity、scale 1→.9 | 无 | 立即关闭 | 需延迟移除或自定义 Popup |
| Toast | 成功/错误/通知 | 待逐帧；规范 slide-in + fade | slide-in + fade；自动消失 | 无 | 立即显示/隐藏 | 独立通知层 |
| 空状态进入 | 新会话/切项目 | 待逐帧；规范 opacity + 轻微上移 | opacity、轻微上移 | 无 | 立即显示 | Content 切换 |
| 启动 Logo | 应用启动 | `2200ms cubic-bezier(.4,0,.2,1) infinite`（A） | shimmer | 无 | 装饰动画关闭 | 可参考，不复制品牌图形 |
| 滚动条 | 滚动/悬停 | 待逐帧；规范 opacity + width | opacity、width | 无 | 立即显示 | Avalonia ScrollBar 模板 |
| 拖拽排序 | 拖动会话/项目 | 待逐帧；规范 lift/shadow/placeholder | lift/shadow/placeholder | 有 | 保留必要反馈 | 现有拖拽扩展 |

### 13.4.1 补充尺寸与断点证据

| 证据 | 等级 | 说明 |
|---|---|---|
| `--thread-content-responsive-max-width:var(--container-3xl)` | A | 响应式线程列 |
| `--app-shell-left-panel-width:var(--app-shell-animated-left-panel-width)` | A | 侧栏宽度由运行时动画变量驱动 |
| `@media (width>=768px)` 侧栏关闭时 padding 起点为 rail width + 8px | A | 证明存在 768px 断点 |
| `--composer-expanded-height` | A | 受 `100svh / zoom`、toolbar、bottom inset、container height 共同约束 |
| compact composer 控件高度 `20px`；comfortable `32px` | A | 由 `data-composer-density` 作用域决定 |
| Switch thumb 位移 `250ms cubic-move` | A | 开关动画 |
| 设置行 `64px` | A | `--height-token-settings-row` |
| Tooltip `300ms` + 4px | A | `tip-enter` |
| Modal `300ms` + scale .9 | A | `modal-enter/exit` |
| Disclosure `200ms` | A | `grid-template-rows` |
| Composer 高度 `220ms` | A | `cubic-bezier(.2,0,0,1)` |
| Composer 宽度 `300ms` | A | `expand-composer` |
| 列表 hover `75ms`；通用 hover `150ms` | A | 不同组件密度不同 |
| reduced-motion | A | `:root[data-reduced-motion=true]` 与 `prefers-reduced-motion` 双通道；圆点/activity/disclosure/图片动画被关闭或置 0 |

### 13.5 逐帧测量规范

后续补测必须按以下记录，避免只写“有动画”：

```text
场景：
触发方式：
录制/截图样本：
起始帧 t0：
结束帧 t1：
时长 = t1 - t0：
属性变化：
easing 观察：
是否改变布局：
是否阻塞输入：
reduced-motion：
证据等级：A/B/C
```

精确采样：60fps 逐帧，关键动作至少记录 t=0/50/100/150/200/250/300ms；短于 100ms 的动作用 120fps 或录屏。测量时固定窗口尺寸、DPI、主题和滚动位置。70ms 间隔截图只能证明变化顺序与方向，不能用于宣称精确时长或 easing。

### 13.6 Avalonia 实现约束

- 简单颜色/透明度优先用 `Transitions`，不要写自定义动画类。
- width/height 动画只在侧栏等确有必要的场景使用；长 transcript 禁用高度动画。
- Popup 的 light-dismiss 会立即移除视觉树；关闭淡出需要延迟关闭、自定义 overlay 或双阶段状态，不能假设 Popup 自动支持。
- 所有动画可被新输入取消；取消时直接到终态，不留下半透明或偏移。
- 动画不得改变点击命中区域；视觉位移与命中区必须同步或保持稳定。
- reduced-motion 下保留状态变化和必要拖动反馈，只移除装饰、脉动、滑入和缩放。

### 13.7 当前 KL 动效落地状态

| 能力 | 现状 | 代码入口 | 下一步 |
|---|---|---|---|
| 侧栏展开/收起 | 已有，约 200ms | `MainWindow.Appearance.cs` | 实测 Codex 后校准 |
| section 展开 | 已有，约 160ms | `MainWindow.Appearance.cs` | 与完整矩阵对齐 |
| 标尺 transform/brush | 已有，tick 按索引+估算偏移映射 | `MainWindow.Ruler.cs` | 长会话精度 |
| 推理滑杆 | 已有自定义 tween | Composer/Controls | 动态档位、松手写 Core |
| 运行脉动 | 已有，1.25s `SineEaseInOut` | `Styles/Controls.axaml` `TextBlock.running-pulse` | reduced-motion 下清除动画 |
| 页面切换 | 内容区 120ms `CubicEaseOut`；设置页立即替换（页面，不是弹层） | `Styles/Controls.axaml` `.content-host` | 保持 |
| Tool panel | 已有，200ms 淡入 + 3px 位移，不做高度动画 | `Styles/Controls.axaml` `.tool-panel` | 后续补 Chevron 旋转 |
| Popup 关闭淡出 | 已有，卡片 100ms 后关闭；light-dismiss 仍即时 | `MainWindow.Popups.cs` | 升级 Avalonia 后接 `Closing` |
| Hover 防闪白 | 已有 alpha-0 起始 | `Styles/Controls.axaml` | 全控件审计 |
| 开关滑块 | 已有，250ms `cubic-move`，reduced-motion 已覆盖 | `Styles/Controls.axaml` 设置页样式 | 保持 |
| Toast | 已有：150ms 淡入 + 8px 上浮，3.2s 自动消失；reduced-motion 即时显示、1.6s 消失；`LiveSetting=Polite` 播报 | `MainWindow.Notifications.cs` `ShowToast` | 保持 |

### 13.8 动画运行时采样记录

录制条件：Codex Desktop `26.1120.5083.0`，Windows 11，窗口约 `1272×799`，浅色主题，代码显示缩放 `125%`。早期 70ms 截图只能确认方向、遮挡顺序和“是否位移”，不能当作精确 duration/easing。新增 `PrintWindow + DIB` 同步帧序列按约 16ms 间隔捕获，仍受 PNG/BMP 编码、调度与窗口合成影响，只用于确认可见帧变化，不宣称等同于显示器刷新率。数值以 §13.1–13.3 的 renderer 资源为准。

| 场景 | 采样与可见变化 | 布局/输入影响 | reduced-motion | 证据 |
|---|---|---|---|---|
| 模型/强度浮层打开 | 先出现遮罩变暗，随后浮层从 Composer 锚点放大进入；资源入口为 `300ms` + `scale(.9)` | Composer 不移动；遮罩拦截背景点击 | 应取消缩放，保留即时状态 | B 方向；A 参数 |
| 模型/强度浮层关闭 | 点击 tick 后遮罩与浮层同时退出，Composer 恢复；样本不足以确认 300ms 全程 | 输入焦点回到 Composer，chip 保持新档位 | 立即关闭 | B 方向；A 参数 |
| 分段控件切换 | Plugins → Apps/MCPs/Marketplace：选中背景先移动，随后列表内容替换；资源指示器为 `150ms cubic-move` | 控件宽度固定，搜索占位随 tab 变化 | 指示器立即到位 | B 方向；A 参数 |
| 设置页切换 | 新标题和分区卡片替换；旧内容直接退出，未见整页横向滑动 | 设置导航不抖动；滚动位置需回到顶部 | 立即显示 | B；精确过渡待 60fps |
| 长设置页滚动 | 内容区独立滚动，设置导航和标题区域保持稳定 | Browser/Mini & Pets 证明必须支持长页面 | 不改变 | B |
| 列表 hover | 进入设置行/插件行时只改变局部底色，不移动文字或右侧控件 | 命中区稳定，不产生第二层边框 | 颜色可即时切换 | B；A `75/150ms` |
| 开关滑块 | 安全策略允许只读定位，但拒绝切换用户设置 | 不修改用户配置，因此不记录运行帧 | 应即时切换 | 未采样；A `250ms cubic-move` |
| Tooltip / Toast / 拖拽 / 侧栏 settle | 未形成安全、稳定的运行样本 | 不记录推测值 | 遵循 §13.4 | C |

**结论**：本轮验证了遮罩→浮层的层级顺序、分段指示器与内容切换的分离、设置页替换而非整页漂移，以及长页滚动稳定性。精确时长和 easing 使用 renderer 的 A 级值；Codex 运行帧只标 B/C。会话内工具、审批与标尺另用 KL 本地 mock 事件验证布局和动效，不接触 Codex 用户正文。

##### 13.8.0.1 同步帧序列分析（约 16ms 间隔，B）

捕获方式：`PrintWindow(hwnd, memDC, PW_RENDERFULLCONTENT)` + 32bpp top-down DIB，循环目标间隔 `16ms`；点击在独立线程与首帧同步触发。帧文件仅存系统临时目录，不提交。由于磁盘写入与 Windows 合成本身会跳帧，以下时间是“可见变化帧序号”，不是严格播放时间。

| 场景 | 样本 | 可见变化 | 解释 |
|---|---|---|---|
| 模型浮层打开 | `model-open-sync`，40 帧 | 0–5 帧稳定；第 6 帧约 30,136 像素变化，区域 `(816,645)–(1083,774)`；第 8 帧约 11,980 像素变化，区域 `(887,709)–(1100,776)`；第 9 帧后稳定 | 遮罩/浮层先出现，随后内容/thumb 区域更新；与“先遮罩、后浮层内容”一致 |
| 模型浮层关闭 | `model-close-sync`，40 帧 | 第 2 帧 4,452 像素变化 `(911,747)–(1077,774)`；第 3 帧 11,946 像素变化 `(426,699)–(1100,776)`；之后主体稳定 | 关闭先改变浮层下部/轨道，再恢复 Composer 区域；不支持“完整 300ms 退出动画”结论 |
| Tabs 面板关闭 | `tabs-close-sync`，40 帧 | 第 2 帧 648 像素按钮态；第 9 帧 143,226 像素变化，区域 `(289,44)–(1267,798)`；之后稳定 | 面板与主内容一起重绘，接近直接切换而非可观察的逐帧横滑；renderer 的 View Transition 参数保留为 A |
| Add 菜单关闭 | `add-close-sync`，40 帧 | 第 1 帧 664 像素滚动/边缘变化；第 6 帧 235,991 像素变化，区域 `(414,361)–(1149,774)`；之后稳定 | 菜单主体与遮罩在单次可见重绘中退出；未观察到完整逐帧缩放/淡出 |
| Tabs 进入全屏视图 | `tabs-fullview-sync`，48 帧 | 第 1–2 帧按钮态；第 11 帧 155,417 像素变化 `(289,44)–(1258,798)`；第 29 帧 107,119 像素变化 `(289,47)–(1070,798)`；第 31 帧 Composer 区 4,367 像素变化 | 全屏切换包含至少两次可见重绘：先窗格扩展，后内容/Composer 重排；不支持“单次瞬时切换” |
| Tabs 退出全屏视图 | `tabs-exitfull-sync`，48 帧 | 第 3 帧按钮区 3,527 像素变化；第 19 帧 207,181 像素变化 `(316,44)–(1258,798)`；之后稳定 | 退出同样先按钮反馈，再整栏恢复；运行态未显示逐帧横滑 |
| Tooltip 悬停 | `tooltip-sync`，64 帧 | 指针移入后第 7 帧 3,517 像素变化，区域 `(29,47)–(114,108)`；之后稳定 | Tooltip 在悬停延迟后出现；捕获未覆盖完整 300ms 进入过程 |
| 权限菜单关闭 | `permission-close-sync`，48 帧 | 第 6 帧 67,713 像素变化，区域 `(442,537)–(755,774)`；之后稳定 | 遮罩与菜单一起恢复；未观察到完整逐帧退出 |
| 设置页切换 | `settings-page-switch-sync`，48 帧 | 第 2 帧导航区 8,519 像素变化；第 27 帧主内容 81,329 像素变化；第 31–32 帧主题控件小范围更新 | 先更新导航选中，再替换设置内容；内容切换不是即时单帧完成 |
| 设置内容滚动 | `settings-scroll-sync`，64 帧 | 鼠标滚轮事件后无可视像素变化 | 当前捕获点未命中可滚动区域或滚动未生效；不能据此判定无滚动动画 |
| 设置搜索空态 | `settings-search-empty-sync`，48 帧 | 仅第 19/35 帧各 17 像素边缘变化；搜索框仍为空 | 输入未生效，样本作废；不记录为空态动画证据 |

| Toast（复制主题） | `toast-copy-theme-sync`，96 帧 | 96 帧像素完全一致；点击未产生可见反馈 | 样本作废，不能据此判定无 Toast 或无动画 |
| Toast（导入主题弹窗关闭） | `toast-safe-close-dialog`，180 帧 | 仅完成取消导入；未保存、未导入任何主题 | 安全清理动作，不构成 Toast 进入/退出证据 |
| 主题导入工具提示 | `toast-import-theme-focused-sync`，180 帧 | 第 6 帧出现 “导入深色主题” 深色圆角提示，区域 `(843,260)–(973,325)`；之后保持至捕获结束 | 这是图标 tooltip，不是成功/错误 Toast；不能混为 Toast 动画样本 |
| Toast（复制 Linear 主题） | `toast-safe-copy-linear`，180 帧 | 180 帧像素完全一致 | 复制操作未形成可观察 Toast；样本作废 |
| 侧栏 Ctrl+B | `sidebar-settle-toggle-2`，120 帧 | 120 帧像素完全一致，设置页侧栏未收起 | 快捷键未命中当前页面/窗口；样本作废 |

**限制**：同步帧证明“哪些帧发生可见变化、变化区域与顺序”，但不能把 16ms 目标间隔当成真实 60fps，也不能从 BMP 像素精确拟合 easing。需要硬件采集或浏览器 `requestAnimationFrame` 插桩才能进一步验证真实显示时序。

Codex renderer 同时证明 reduced-motion 有两条通道：`:root[data-reduced-motion=true]` 与 `@media (prefers-reduced-motion: reduce)`。装饰性循环、图片动画、disclosure 与转场会被关闭或置 0；KL 必须同时支持应用内开关和系统设置，不能只检查其中一个。

#### 13.8.1 剩余动效的完整实现参数

以下参数来自 renderer，属于 A 级；未进行运行逐帧确认的项明确标注。它们已经满足“记录动画参数”的要求，但不等同于已测量真实帧时长。

| 场景 | 完整参数 | 变化与边界 | 运行验证 |
|---|---|---|---|
| 侧栏 settle | `120ms ease-out forwards` | margin 4px→0、浮层圆角→docked 圆角、背景与 inset/shadow→无 | A；运行待测 |
| Tooltip | `300ms var(--ease-enter-snappy)` | opacity 0→1、translateY 4px→0；不阻挡命中 | A；运行待测 |
| Surface 打开 | `150ms var(--ease-enter-snappy)` | opacity/transform/radius；锚点不漂移 | A；模型浮层方向已 B 验证 |
| Modal 进出 | `300ms var(--ease-enter-snappy)` | opacity + scale .9↔1；关闭需延迟移除 | A；方向待测 |
| 侧滑 Surface | View Transition，`cubic-enter` / `cubic-exit` | opacity + translateX 100%↔0 | A；运行待测 |
| Disclosure | `200ms ease-out` | grid-template-rows 0fr→1fr；子内容 opacity | A；运行待测 |
| Composer 高度 | `220ms cubic-bezier(.2,0,0,1)` | height + padding-block；受最大高度约束 | A；运行待测 |
| Composer 宽度 | `300ms var(--ease-enter-snappy)` | `min(100%,container-lg)`→100% | A；运行待测 |
| 开关 thumb | `250ms cubic-move` | inset-inline-start；轨道颜色同步过渡 | A；运行待测 |
| 分段指示器 | `150ms cubic-move` | transform；内容切换不改变控件宽度 | A；Plugins tab 方向 B 验证 |
| 流式词进入 | `500ms ease-out`；全局 token `.7s` | opacity/transform；禁止逐 token 触发布局 | A；未触发流式输出 |
| 输入圆点 | `1800ms cubic-bezier(.4,0,.2,1) infinite` | opacity .28→.95、translateY -2.5px，三点错峰 | A；未触发 |
| 运行脉动 | `1250ms ease-in-out infinite` | scale 1→1.25→1 | A；未触发 |
| 启动 shimmer | `2200ms cubic-bezier(.4,0,.2,1) infinite` | 背景/渐变位移；不复制品牌图形 | A；未录制启动 |
| 列表 hover | `75ms ease` | background-color；不改变 bounds | A；方向 B 验证 |
| 通用 hover/pressed | `150ms ease` | background/border/icon opacity；alpha-0 起始防闪白 | A；方向 B 验证 |
| 拖拽排序 | renderer 有 lift/shadow/placeholder 样式，精确 keyframe 未提取 | 拖动项 transform/shadow、占位高度；松手回落 | C；需专门提取/录屏 |
| Toast | renderer 有进出场样式，精确 keyframe 未提取 | slide + fade、自动消失；错误态常驻 | C；运行样本未形成有效进入/退出序列 |

#### 13.8.2 搜索、加载与状态特效补全

以下也是 renderer A 级参数；补齐“有动画但未列全”的搜索高亮、shimmer、骨架、工作指示与额度警示效果。

| 场景 | 时长/easing | 关键变化 | reduced-motion |
|---|---|---|---|
| 搜索结果高亮 | `4.5s ease-out both` | 背景 alpha `.52→.24→0`，glow alpha `.42→.22→0` | 装饰高亮可关闭 |
| 工作指示进入 | `.18s ease-out backwards`（默认变量） | opacity 0→1 | 可立即显示 |
| Typing label shimmer | `2s ease infinite` | background-position `-100%→200%`，文字渐变裁切 | 关闭循环 |
| Typing bubble dots | `1s step-end infinite`，逐点 delay | 对称 opacity 曲线 `.3→.2→.3` | 关闭循环 |
| Gentle typing dots | `1.8s cubic-bezier(.4,0,.2,1) infinite` | opacity `.28→.95`、translateY `-2.5px` | 关闭循环 |
| Wave dots | `1s steps(3,end) infinite` | 离散波形位移 | 关闭循环 |
| Banner shimmer sweep | `.9s ease-in-out`，delay `.2s` | opacity 0→.6→0、translateX `-120%→120%`、skew `-12deg` | 关闭装饰 |
| 文本 loading shimmer | 默认 `2s steps(48,end) infinite` | background-position `-100%→250%` | 关闭循环 |
| Loading shimmer mask | `2.8s ease infinite` | mask offset `0%→100%` | mask/animation 关闭 |
| Activity overlay shimmer | `5s steps(48,end) infinite` | background-position `-100%→250%` | 关闭循环 |
| Loading block pulse | 默认 `1.5s ease-in-out infinite alternate` | opacity `1→.86`、brightness `1→1.04` | 关闭循环 |
| 结果区 shimmer | `3s linear infinite` | translateX `-100%→100%` | 关闭循环 |
| 骨架块 | `2s ease-in-out infinite alternate-reverse` | shimmer；标题/动作/描述另有 `2s` pulse、opacity `.45` | 关闭循环 |
| 搜索/命令菜单 popup | 进入 `100ms cubic-bezier(.16,1,.3,1)`；退出 `90ms` | opacity + translateY `-4→0` + scale `.98→1`；退出上移 3px | 立即开关 |
| 额度警示表面 | `2s ease-in-out`，delay 变量，`3 both` | 0/80/100% 常态，22% 变 warning 色/背景/shadow | 可立即切换 |
| Label reveal/handoff | `var(--shimmer-sweep-duration) linear both` | translateX `var(--handoff-offset)→0`，74% 到终态 | 立即到位 |
| 活动图标帧动画 | `var(--row-duration) steps(var(--columns),end) infinite` | 精灵帧横向步进；reading/code-thinking/computer/image 使用不同 hold 区间 | 装饰动画关闭 |

**实现约束**：shimmer/pulse 必须用 `RenderTransform` 或背景位置，不改变布局；所有循环动画受 `--decorative-animation-play-state` 与 reduced-motion 控制；搜索结果高亮只持续一次，不阻塞选择。

### 13.9 禁止项

- 禁止 `Transparent` 起始导致鼠标移出闪白。
- 禁止整页重排、双选中、点击区域漂移。
- 禁止在流式输出中逐 token 触发布局动画。
- 尊重系统 reduced-motion；键盘用户不被动画阻塞。

---

## 14. i18n 与无障碍

### 14.1 i18n

- XAML 使用 `{DynamicResource S.<sha8>}`，C# 使用 `Loc.T` / `Loc.F`。
- 流程：写中文 → `python scripts/i18n_extract.py` → 补 `en` → `python scripts/check_i18n.py`。
- 协议值、路径、模型名、用户数据、代码不翻译。
- 切换语言即时生效；长英文文案不得破坏布局。
- 当前目录 1033 条，新增功能必须同步双语。

### 14.2 键盘

| 快捷键 | 行为 |
|---|---|
| Ctrl+N | 新会话 |
| Ctrl+Enter | 发送/确认（以当前设置为准） |
| Ctrl+F | 搜索；设置内聚焦设置搜索 |
| Ctrl+, | 打开设置 |
| Esc | 关闭弹层 → 清搜索 → 退出当前上下文 |
| ↑↓ / Enter | 菜单选择与确认 |
| Tab / Shift+Tab | 焦点前进/后退 |

### 14.3 无障碍

- 所有图标按钮有可读名称；不只靠颜色传达状态。
- 焦点顺序符合视觉顺序；弹层打开后焦点进入，关闭后归还。
- 正文与控件对比度满足 WCAG AA 目标。
- 触控/鼠标命中区不小于 32px，关键窗口按钮遵循平台尺寸。
- 屏幕阅读器可读取消息、工具状态、审批选项和设置标签。
- 标尺、拖拽排序提供键盘替代操作。

---

## 15. 逐页 Codex 对照与覆盖清单

> 范围按用户最终确认：**除登录、个人主页、通知等账户相关页面外，Codex Desktop 其余 UI 全部记录**。模型选择、滑条、特效、布局、页面、弹层和动画都属于必看范围。
>
> 证据等级：A=renderer 资源；B=运行中截图/安全导航观察；C=设计判断或待实测。

### 15.1 本轮实际查看状态

| 页面/区域 | 是否查看 | 证据 | 结论 |
|---|---|---|---|
| Chat / New chat 空态 | 已查看 | `codex-page-home.png`（B） | 三栏、空态、Composer、上下文 chip、底部状态均已记录 |
| Sidebar 导航与项目树 | 已查看 | `codex-page-home.png`、hover 截图（B） | New chat、Pinned、Projects、Recents、项目选中态已记录 |
| 项目行 hover / 更多按钮 | 已查看 | `codex-automation-real-5.png`、`codex-automation-real-7.png`（B） | 行内出现移动、更多按钮；更多按钮打开项目卡片菜单 |
| 项目卡片菜单 | 已查看 | `codex-automation-page.png`、`codex-automation-real-8.png`（B） | 顶部项目名/置顶、会话数量、路径、Edit project；会话条目可展开 |
| 权限菜单 | 已查看 | `codex-permission-menu-real.png`（B） | 四档：Ask for approval / Approve for me / Full access / Custom (config.toml) |
| 模型选择 + 推理强度滑条 | 已查看 | `codex-model-menu-real.png`、`codex-effort-low.png`（B） | 模型/强度浮层、6 档轨道、实时数值、键盘左右调节已确认 |
| 附件 / Add 菜单 | 已查看 | `codex-attachment-menu-real.png`（B） | Files and folders、Work in a project、Goal、Plan mode、Skill、Plugins 等分组 |
| Plugins 页 | 已查看 | `codex-plugins-expanded.png` + UIA（B） | Customize 导航、Public/Personal、分类、双列卡片、安装/更多、搜索/刷新/设置/Add |
| Skills 页 | 已查看 | `codex-skills-real.png` + UIA（B） | Installed + System directory、双列技能卡、启用勾选、搜索/刷新/设置/Add |
| Scheduled / Automation | 已查看 | `codex-scheduled-real.png`（B） | New task、空列表、空态说明、6 个任务模板卡 |
| Library | 已查看 | `codex-library-clicked.png`（B） | Suggested/Favorites/Folders/Images/All、搜索、New、视图切换；当前为加载失败空态 |
| Images | 已查看 | `codex-images-real.png` + UIA（B） | Trending/Templates/My images、瀑布流卡片、生成 Composer |
| Explore / More 菜单 | 已查看 | `codex-explore-real.png`（B） | Projects、Health、Maps、Code Review、Pinned；Health/Maps 属 KL 无后端 |
| Code Review | 已查看 | `codex-review-real.png` + UIA（B） | 加载后空态：Select a pull request / Choose one from the sidebar |
| Tabs / New tab | 已查看 | `codex-tabs-open.png` + UIA（B） | 右侧 462px 面板、搜索、Open、Terminal/Files 工具卡 |
| 命令面板 | 已查看 | `codex-command-palette-real.png` + UIA（B） | 768×505、Quick actions/Chats/Recent files、All/Actions/Chats/Files/Text/People |
| 设置页 | 已查看主要子页 | `codex-*-settings-real.png` + UIA（B） | 15 个主设置页和 Plugins 四个 tab 已观察；明细见 15.8 |
| Provider / Models / Memory / Personalization | 未发现独立入口 | — | 本机设置导航无 Provider/Models 独立页；Personalization 已查看 |
| Plugins / MCP / Connections 设置 | 已查看 | `codex-plugin-settings-real.png`、`codex-connections-settings-real.png` + UIA（B） | Plugins 的 Plugins/Apps/MCPs/Marketplace 与连接页已观察 |
| Git / Environments / Worktrees / Hooks / Audit | 已查看，Audit 未见独立入口 | `codex-*-settings-real.png` + UIA（B） | Git/Environments/Worktrees 已观察；Hooks 已加载出 From Plugins 列表；导航无独立 Audit 页 |
| 登录 / 个人主页 / 通知 | 按用户要求跳过 | — | 不查看、不记录账户隐私 |
| 会话内工具/审批/标尺 | 未触发 | — | 不读取正文、不发送消息、不执行工具；保持 CSS/协议级规范，运行态标 C |

**当前结论**：主页面、Plugins、Skills、Scheduled、Library、Images、Code Review、Tabs、命令面板、权限菜单、模型/强度滑条、Add 菜单和主要设置子页已经实际查看。点击不稳定时不再盲点，已改用 UI Automation 获取控件名和边界，并用真实指针点击切换不含 InvokePattern 的分段控件。账号、密码及登录相关页面不进入本轮记录。

### 15.2 页面覆盖矩阵

| KL 页面 | Codex 对照状态 | 当前文档覆盖 | 下一步 |
|---|---|---|---|
| Chat / New chat | 已实测空态 | 详细 | 会话页需在安全前提下观察布局，不读取正文 |
| Projects | Sidebar、项目卡片菜单与独立页已实测 | 详细 | 见 15.5.1；未读取项目名称/路径 |
| Plugins / Skills | 已实测 | 详细 | 已补页面结构、卡片、tab、搜索、安装/启用状态 |
| Automation / Scheduled | 已实测 | 详细 | 已补空列表、New task、模板卡 |
| Library | 已实测（加载失败空态） | 详细 | 已补分类、工具条、错误态；成功态待有数据 |
| Images | 已实测 | 详细 | KL 无后端，作为视觉/交互参考 |
| Code Review / Health / Maps | Code Review 空态、Health 引导、Maps 主布局已实测 | 部分 | Health/Maps 为 UI-only；PR 详情需真实数据 |
| Settings / General / Appearance | 已实测 | 详细 | 见 15.8；Notifications 按用户要求排除 |
| Archived / Shortcuts / Storage / Data controls / Import | 已实测 | 详细 | 见 15.8；补实际列表/错误/清理布局 |
| Usage / Billing | 导航未提供 | UI-only | 本机未发现独立页面；KL 无套餐后端 |
| Memory / Personalization / Config | Personalization/Configuration 已实测 | 详细 | Memory 无独立页，并入 Personalization；见 15.8 |
| Providers / Models / Connections | Connections 已实测；Provider/Models 无独立页 | 部分 | Codex 经 config.toml；KL 经 Core provider RPC |
| Plugins / MCP | 已实测 | 详细 | Plugins/Apps/MCPs/Marketplace；见 15.8 |
| Code review / Audit | Code Review 设置已实测；Audit 无独立页 | 详细/UI-only | 见 15.8；KL 审计仍走 Core 事件 |
| Git / Worktrees / Hooks / Environments | 已实测 | 详细 | 见 15.8；补本机能力与远程禁用说明 |
| 搜索 / 通知 / Toast | 搜索入口已观察；通知按要求排除 | 部分 | 搜索分三种；Toast 仍需运行态样本 |
| 弹层 / Modal / Surface | CSS 动画已提取，运行态待测 | 详细（动画） | 绑定到具体页面并补关闭动画 |

### 15.3 每页统一记录模板

后续逐页查看必须按此模板补齐，避免只写“像 Codex”：

```text
页面：
入口/导航路径：
Codex 版本：
证据等级与样本：
布局（header/sidebar/content/footer）：
尺寸/间距/圆角/颜色/字体：
控件与状态（normal/hover/pressed/selected/disabled/focus/loading）：
空态/加载态/错误态：
键盘与 Esc：
动画（触发/时长/easing/属性/布局影响/reduced-motion）：
与 KL 当前实现差异：
Avalonia 落位：
KL 能力分类（Core-backed/GUI-local/UI-only/Remote-disabled）：
未确认项：
```

### 15.4 项目卡片菜单实测

来源：`codex-automation-page.png`、`codex-automation-real-8.png`（B）。

- 触发：项目行 hover 后点击行尾更多按钮。
- 浮层锚定项目行，宽度约 `240px`，圆角约 `12px`，背景约 `#1C1C1E`。
- 顶部：项目图标、项目名、独立置顶按钮。
- 中部：会话数量与项目路径；路径单行省略，不换行。
- 分隔线后：`Edit project` 动作行。
- 下方可展开会话列表：每个会话显示气泡图标、标题、相对时间与更多按钮。
- 空项目显示 `No chats`。
- 点击浮层外部关闭；不修改项目数据。
- KL 应对齐：项目菜单、会话预览、路径省略、Edit project；但 KL 的“添加项目”必须保持显式入口，不能由项目 rail 直接触发系统选择器。

### 15.5 主页面与弹层实测明细

#### 15.5.1 Explore 菜单、Projects、Health 与 Maps（补充 UIA，B）

- **Explore 菜单**：点击 rail `Explore` 后在侧栏区域打开菜单；当前语言/版本复测为 `228×151`，含 Projects、Health、Finance、Maps、Code Review；每行高约 `29–30px`，右侧 `20×21` 的 Pin/Unpin 是独立点击区。点击外部关闭，不自动固定。
- **Projects**：主区顶部 `Search projects`、`Updated` 排序和 `Create`；项目行间距约 `71px`，悬停/常驻右侧依次为 `Project actions`、`Pin project`、`Start new chat in project`，三个按钮各 `32×32`，彼此间距 4px。未读取项目名称或路径。
- **Health**：本机是接入引导页，居中标题 `You now have access to Health in ChatGPT`、说明和 `Continue` 主按钮。未点击 Continue，未连接任何健康数据；KL 无对应后端，标 UI-only。
- **Maps**：标题 `Maps`；顶部搜索框约 `704×41`，占位 `Ask ChatGPT what’s nearby`，左侧附件按钮 `28×29`；中部地图约 `728×401`；下方地点列表约 `728×102`，单条地点卡约 `320×89`；再下是三列 `232×310` 的 Prompt suggestions 图片卡。未发送位置或查询。KL 无地图后端，只参考搜索/地图/结果列表/建议卡布局。
- Maps 运行复测（B）：标题 `(406,106,48,29)`、搜索 `(418,186,704,41)`、附件/模型/听写/发送位于 `y=234`。当前有位置权限引导条：说明在 `y=339/360`，`Find my location` 与 `Not now` 各约 `25px` 高；地图标记按钮约 `50×29`。未点击定位。
- Health 运行复测（B）：标题块 `384×56` 位于 `(578,314)`，说明 `262×47` 位于 `(639,380)`，Continue `76×42` 位于 `(732,454)`；未继续。

#### Plugins 页（`codex-plugins-expanded.png` + UIA，B）

- 布局：左侧 `Customize` 导航 238px；右侧主内容。
- 导航：Plugins / Skills，Installed 分组，已安装 GitHub、Ponytail。
- Header：标题 `Plugins`、说明 `Connect plugins to let Codex work across your tools`。
- 工具条：Search plugins（约 191×20）、Refresh 32×32、Settings 32×32、Add 63×32。
- 运行复测（B）：标题 `300×36` 位于 `(439,98)`；说明 `300×19` 位于 `(439,140)`；Refresh `33×32`、Settings `33×32`、Add `65×32`。公开/个人 tab 当前各 `61×36`。
- Add 菜单：`185×123` 位于 `(1154,151)`；四项为创建插件、添加插件市场、上传插件压缩包、添加自定义 MCP 服务器，行高 `29–30px`、内容宽 `177px`。
- Tab：Public / Personal，尺寸约 71×36 / 85×36。
- 内容：分类标题 + 双列卡片网格；卡片约 443–447×61，间距 16–24。
- 卡片：35×35 图标、名称、说明、右侧 Install 29×29 或 More 29×29；不可用显示 plan 图标。
- 动效：页面/Surface 使用已提取的 150–300ms token；卡片 hover 需继续逐帧测量。

#### Skills 页（`codex-skills-real.png` + UIA，B）

- Header：标题 `Skills`、说明 `Extend Codex with task-specific skills`。
- 工具条：Search skills、Refresh、Settings、Add。
- Installed：双列技能卡，约 443×61；右侧 29×29 启用勾选。
- Skill directory：System tab；卡片重复系统技能列表。
- 卡片：图标 + 名称 + 说明 + enabled 状态。
- KL 映射：列表/正文/详情；当前 KL 只有 `skill.list/get`，启停/编辑需扩协议或明确本机文件操作。

#### Scheduled / Automation（`codex-scheduled-real.png`，B）

- 左侧：`Scheduled`、搜索/筛选、`+ New task`、`No scheduled tasks`。
- 主区空态：日历勾选图标、`Schedule a task`、说明文案。
- 六个 2×3 模板卡：Weekly meal plan、Weekly finances update、Email monitor、Find flights for a trip、Sleep coaching、中文任务模板。
- 模板卡：图标、标题、说明；点击只应打开创建流程，本轮未创建。
- KL 映射：Automation 列表、筛选、编辑、启用、运行结果；GUI-local 调度 + Core 执行。

#### Library（`codex-library-clicked.png`，B）

- Header：`Library`、搜索、`New` 下拉、视图/筛选按钮。
- Tab：Suggested、Favorites、Folders、Images、All。
- 当前错误态：`Failed to load files.` + `Try again` 胶囊按钮。
- 成功态运行复测（B）：当前资料为 4 列网格，卡片宽 `210px`，首排高度 `98/141px`，行间距约 `28px`；每卡右上角 `36×36` 操作菜单。切换到列表视图后，行高 `50px`，右侧操作按钮 `28×28`，列头/时间列从 `x=1103` 开始。
- 工具条：Filter `33×32`、Grid/List 各 `33×32`、Search `191×20`、New `64×32`、Settings `32×32`；Images/All tab 各 `60×36`。
- Filter 菜单 `220×271`：文件类型（图像/文档/电子表格/演示文稿/PDF）与来源（已上传）分组，复选框行约 `212×30`。
- 该样本同时证明错误态与成功网格/列表布局。
- KL 映射：资料库分类、prompt/note 列表、预览、编辑、复制、发送。

#### Images（`codex-images-real.png` + UIA，B）

- Header：`Images`、Free offer、Templates / My images。
- Tab：Trending、Templates、My images。
- 内容：5 列瀑布流卡片，圆角约 16–20px；底部标题覆盖在渐变上。
- 底部 Composer：`Describe a new image`、模型选择、语音、发送。
- KL 无图像生成后端；只参考页面布局、卡片和 Composer，不伪造功能。

#### Code Review（`codex-review-real.png` + UIA，B）

- 页面先显示居中加载圈。
- 加载后空态：`Select a pull request`、`Choose one from the sidebar to review its changes`。
- 侧栏当前没有 PR 项，因此未查看 PR 详情。
- KL 映射：审查入口、空态、加载态；发现列表/详情需 Core 数据。

#### Tabs / New tab（`codex-tabs-open.png` + UIA，B）

- 右侧面板宽约 462px。
- 顶部：`+ New tab` 标签、Close tab、Enter full view、Hide tabs。
- 搜索：`Search files or enter a URL`，约 405×45。
- 本轮 UIA 复测：TabItem `239×33`；Close tab `21×21`；Enter full view/Hide tabs 各 `28×28`；搜索 ComboBox `405×45`。隐藏后面板从可访问树消失，主内容恢复。
- Open 分组：Terminal、Files 两张约 110×89 工具卡。
- KL 可参考：多标签/工具入口布局；不等同于 KL 的 Terminal panel。

#### 命令面板（`codex-command-palette-real.png` + UIA，B）

- 尺寸：768×505，锚定窗口上部。
- 搜索框：约 766×47，占位 `Search chats, actions, and project files`。
- 分组：Quick actions、Chats、Recent files。
- 行高：36px；动作行右侧快捷键；聊天行右侧项目/时间；文件行右侧路径。
- 底部 Search in：All / Actions / Chats / Files / Text / People。
- 空态和过滤动效仍需补测。

#### 权限菜单（`codex-permission-menu-real.png` + UIA，B）

- 浮层约 383×176，四行各约 43–44px。
- 标题：`How should ChatGPT actions be approved?` + `Learn more`。
- 四档：Ask for approval、Approve for me、Full access、Custom (config.toml)。
- 每行：图标、标题、说明；当前选中行右侧勾。
- KL 现状只有三档；第四档是目标，需 Core 配置表达。

#### 模型 / 推理强度（`codex-model-menu-real.png`、`codex-effort-low.png` + UIA，B）

- 模型 chip：`DeepSeek V4.1 Flash Max`，约 166×28。
- 点击后浮层：顶部模型名/版本、中部 6 档轨道、底部 `Select effort`。
- 轨道：灰→蓝→紫渐变；当前第 5/6 档，白色圆形 thumb。
- 浮层文案：`DeepSeek V4.1 Flash Max, 5 of 6.`、`Use Left and Right arrow keys to adjust power`。
- 本轮 UIA 复测：chip `166×28`；浮层 Menu `254×96`，位于 `(936,684)`；模型行 `158×48`；Power 行 `246×32`；轨道容器 `230×28`。可访问树暴露 Menu/Group/MenuItem 与状态文本，但不暴露原生 Slider Value 属性。
- 键盘实测（B）：从第 3 档按 Left 依次变为第 2、1 档，继续按 Left 停留在第 1 档；从第 1 档按 Right 依次为 2/3/4/5/6 档，继续按 Right 停留第 6 档。`Home`/`End` 不改变档位。
- 提交实测（B）：浮层内按 Enter 后关闭，chip 显示当前档位名称（`DeepSeek V4.1 Flash Max`）；测试后已恢复原第 5 档。每次方向键步进后等待 100ms 读取状态，不是动画帧采样。
- 点击左侧 tick 后浮层关闭，chip 恢复模型名；档位变化已确认。
- KL 已有动态档位滑杆；应对齐轨道渐变、thumb、键盘左右调节、松手写 Core。Codex 轨道交互keyframe未单列，实时预览/Enter 提交的行为已由运行样本确认。

#### Add / 附件菜单（`codex-attachment-menu-real.png`，B）

- 浮层标题 `Add`。
- 主分组：Files and folders、Work in a project、Goal、Plan mode、Skill。
- Plugins 分组：GitHub、Documents、PDF、Spreadsheets。
- 每行图标 + 标题 + 说明；当前选中/可用态高亮。
- KL 可参考：附件、工作区、Goal/Plan/Skill、插件动作分组；无后端动作必须禁用或 UI-only。

### 15.8 设置页逐页实测

来源：`codex-plugin-settings-real.png`、`codex-general-settings-real.png`、`codex-appearance-settings-real.png`、`codex-configuration-settings-real.png`、`codex-personalization-settings-real.png`、`codex-shortcuts-settings-real.png`、`codex-import-settings-real.png`、`codex-archived-settings-real.png`、`codex-storage-settings-real.png`、`codex-data-controls-settings-real.png`、`codex-connections-settings-real.png`、`codex-review-settings-real.png`、`codex-git-settings-real.png`、`codex-environments-settings-real.png` 与运行中 UI Automation（B）。

#### 15.8.1 设置容器与通用几何

- 本机运行样本：左 rail `52px`，设置导航 `238px`，主内容从 `x=525` 开始；单列卡片宽约 `729px`，不是把控件塞满整个窗口。
- 导航分组：个人、集成、编码。导航项约 `212×30`，选中项是局部底色 + 白色文字，不移动整栏。
- 页面 header：标题基线约 `y=110`、字号/高度对应 `34px`；说明约 `y=149`、高 `20px`。主内容左右内边距约 `24px`。
- 分区标题约 `22px` 高，卡片内标题/说明多为 `18/17–20px`；常规双行设置行的节奏约为 `69px`，与 renderer 的 `--height-token-settings-row:64px` 共同构成“内容行高”而非导航行高。
- 右侧控件：小开关 `33×21`，图标按钮 `27–29×27–29`，胶囊按钮常见 `29px` 高；下拉宽度随内容变化，不是统一占满。
- 卡片行使用 1px 分隔；长页面只在主内容区滚动，导航与 rail 不跟着滚动。
- 打开/切换设置页：内容区直接替换新标题与卡片，样本未见整页横向滑动；hover 仅局部变色，不改变控件边界。
- 本机未发现 Provider/Models、Notifications、Usage/Billing、Audit 的独立导航项。Notifications 属于用户明确排除范围；其余不得因 Codex 没有入口就删除 KL 计划能力，应标“Codex 无独立页 / KL 自有”。

#### 15.8.2 General

- Header：`General`；说明为常规偏好。
- 权限与默认值：Permissions、Default location for chats、Where to save files、Terminal shell、Language、Ask before closing、Open in full view、Open on startup。
- 会话维护：Archive/compress older chats、Show reasoning levels、Open source licenses、Plugins、Composer density、Send shortcut、Follow-up behavior、Celebrate with confetti。
- 控件：权限/语言/终端等用右侧下拉或胶囊；布尔项用 `33×21` 开关；动作项用文字按钮。
- 状态：只观察正常态，不切换任何用户设置。
- KL 映射：权限/审批、默认工作区、文件落点、终端、语言、关闭确认、启动恢复可接 Core/GUI；没有后端的能力标 UI-only，不能伪装成功。

#### 15.8.3 Appearance

- Header：`Appearance`。
- 主题卡：System / Light / Dark 三张并排预览卡；选中卡有明确边框/勾选，不是只改文字颜色。
- 工具：Import theme、Copy theme、Code theme、Accent color、Background、Foreground、UI font、Advanced、Reset。
- 本机样本：Accent `#606ACC`，Background `#0F0F11`，Foreground `#E3E4E6`，字体 Inter；这些是当前用户主题值，不是所有用户的固定默认值。
- KL 映射：主题预览、导入/复制、代码主题、强调色、背景/前景和字体属于 GUI-local；切换必须即时预览且可恢复，不写 Core 配置。

#### 15.8.4 Configuration

- Header：`Configuration`。
- 顶部：Codex / Work 作用域切换、配置文件路径与打开入口。
- 策略：Approval policy、Sandbox、Network access、Web search、Output detail、Reasoning summary。
- 工具维护：Diagnose tools、Reinstall tools。
- KL 映射：作用域与配置展示可接 `config.get`；审批/沙盒/网络/搜索必须由 Core 表达，GUI 不直接改写 Core 私有配置。诊断/重装属于本机维护能力，远程模式禁用并说明原因。

#### 15.8.5 Personalization

- Header：`Personalization`。
- Memory：ChatGPT memory、Codex memory。
- Writing style：语气、友好度、热情度、Emoji 使用、Visual answers、Custom instructions。
- Search：相关搜索开关。
- 布局：分区卡 + 多行文本/选择控件；长文本编辑区不挤在单行内。
- KL 映射：记忆走 `memory.*`；写作偏好是 GUI-local 的提示词配置，必须经 Core 保存/注入；不能把 Codex 的云端记忆按钮直接当成 KL 已有能力。

#### 15.8.6 Keyboard shortcuts

- Header：`Keyboard shortcuts`。
- 工具：搜索快捷键、按 keystroke 搜索、可编辑快捷键行；每行右侧 `29×29` 的修改/清除按钮。
- 状态：列表可滚动；当前键位文本与动作名左对齐，操作按钮独立命中。
- KL 映射：GUI-local 持久化；修改冲突必须提示，不允许静默覆盖；Ctrl+F/Esc 的设置内语义按 §11.1。

#### 15.8.7 Import

- Header：`Import`。
- 内容：同步开关、可导入内容定制、兼容应用发现/加载。
- 状态：发现区可显示加载态；只有显式选择后才能导入，不能自动扫描并写 Core 历史。
- KL 映射：GUI-local 文件发现 + 显式 Core 导入；远程模式禁用本机发现。

#### 15.8.8 Archived chats

- Header：`Archived chats`。
- 本机样本为云端加载失败：错误说明 + `Retry` 胶囊按钮。
- 该样本只证明错误布局，不包含会话标题或内容。
- KL 映射：归档列表来自 Core/GUI 归档标记；错误态保留重试，点击条目才打开会话，恢复/删除需二次确认。

#### 15.8.9 Device storage

- Header：`Device storage`。
- 顶部：Worktrees、Archive、清理动作。
- 用量：总用量条约 `13.5 GB` 的分段占用条 + 分类明细。
- 底部：应用数据目录与打开入口。
- KL 映射：统计可来自本机目录与 Core 元数据；清理 Worktrees/Archive 必须预览影响并二次确认，不能递归删除会话或凭据。

#### 15.8.10 Data controls

- Header：`Data controls`。
- 内容：Shared links、Model training 开关、Network access、Archive chats、Delete chats、Export data。
- 状态：危险动作与普通偏好分区隔离；删除/导出必须显式确认并显示目标。
- KL 映射：训练/共享链接属 Codex 云端能力，KL 标 UI-only；Archive/Delete/Export 必须走 Core/GUI 的真实数据边界，不读取凭据。

#### 15.8.11 Plugins 设置的四个 tab

顶部：`Browse directory`、`Add`；分段控件 `Plugins 2 / Apps 6 / MCPs 4 / Marketplace 1`，右侧搜索框约 `177×19`。切换时只有内容与搜索占位变化，分段容器宽度固定。

- **Plugins**：每行约 `729×70`，插件名 + 说明 + 右侧开关；行是详情入口，开关是独立动作。
- **Apps**：同一列表几何；Codex Document、GitHub、Pets、Plugin Management、Safety Settings、Search Service；每行 `Enable app` 开关。
- **MCPs**：`Servers` 分组列出 node_repl、semantic-cache、slimsnap，每行 `Settings` 图标与 `Enable` 开关；`From plugins` 显示 codex_apps；`MCP Apps → App data` 提供 `Clear all app data`。名称只是本机配置事实，不记录命令、参数或密钥。
- **Marketplace**：市场名、`1 plugin`、市场清单路径、`Upgrade marketplace`、`Remove marketplace`。路径显示但本文不复制用户私有绝对路径。
- KL 映射：插件/技能可接现有 `plugin.*` / `skill.*`；MCP 列表可接 `mcp.list`，设置编辑需要扩协议或显式配置入口；市场升级/移除必须校验来源并确认，不能直接照搬 Codex 的云端市场模型。

#### 15.8.12 Connections

- Header：`Connections`。
- 三张入口卡：Control this PC、Control other devices、SSH。
- 每卡含图标、标题、说明与状态/动作；本机只观察入口，不建立连接。
- KL 映射：本地/远程 Core 连接是 KL 的一等能力；endpoint/token/TLS 指纹按现有远程协议展示，token 不明文回显，失败态保留上次可用配置。

#### 15.8.13 Code Review settings

- Header：`Code Review`。
- 分段：Preferences / Review agent / Code Navigation。
- 内容：仓库搜索、GitHub 连接加载态。
- KL 映射：偏好是 GUI-local；仓库/PR/发现来自 Core review 与 Git 适配；没有 GitHub 凭据时显示未连接，不伪造仓库列表。

#### 15.8.14 Git

- Header：`Git`。
- 内容：Branch prefix、Merge/Squash、Force with lease、Draft pull requests、Inline/Detached review、Commit instructions、Pull request instructions。
- 控件：短选项用下拉/开关，指令用多行编辑器。
- KL 映射：本地 Git CLI 能力；远程 Core 模式禁用本机仓库操作，或明确由远端 Core 执行。指令保存必须保留用户已有文本并显示字数/校验反馈。

#### 15.8.15 Environments

- Header：`Environments`。
- 工具：`Add project`；项目列表行约 `729px` 宽，每行右侧 `Add environment` `29×29`。
- 状态：环境项显示加载态；未创建环境时不展示假成功。
- KL 映射：项目/环境是 GUI-local 工作区配置；创建、启动、删除环境必须显式确认，远程模式不允许操作 GUI 所在机器的目录。

#### 15.8.16 本轮新增观察的其余设置

| 页面 | 已观察结构 | 状态/边界 | KL 分类 |
|---|---|---|---|
| Worktrees | Worktree root 输入、Fetch before creating、Automatically delete old、Worktrees to keep、Ask before deleting、Managed worktrees + Refresh、`No worktrees yet` | 删除/保留策略必须先预览；未点击修改 | GUI-local / Remote-disabled |
| Hooks | `Manage lifecycle hooks from config and enabled plugins`、Learn more、Reload hooks；加载完成后 `From Plugins` 分组显示插件名、`3 hooks 3 need review` | 加载态约 3.5 秒后进入列表；未打开详情或批准 hook | Core runtime + GUI action |
| Voice | Microphone、Language、Dictation、Lower other app audio、Dictate in other apps、Advanced、Recent recordings、Voice dictionary | 不启用麦克风、不读取录音；语音入口 UI-only | UI-only |
| Mini & Pets | Show mini 快捷键、Show mini、Customize、My pets、Create pet、3×3 宠物卡 | 只观察卡片与布局，不创建/切换宠物 | UI-only |
| Computer use | Always-allowed apps、Chrome/Edge 扩展未安装、Excel/Word live control 开关 | 不安装扩展、不启用应用控制 | UI-only / 安全高风险 |
| Browser | 链接打开目的地、Show full URL、浏览数据/历史、密码与联系人、扩展、下载、站点权限表、Developer mode 全 CDP | 不清理、不导入、不启用 CDP；密码子页因安全策略未打开 | UI-only / 安全高风险 |
| Cloud computer | Work cookies、website approvals、Website permissions + Add website | 不清 cookies、不授权网站；KL 无云端电脑后端 | UI-only |
| Passwords | renderer 证明为受限 Surface：`Passwords` 标题、Search passwords、Saved passwords 计数、Website/Account 行、详情、Refresh/Load more；运行打开被安全策略拒绝 | 只记录布局与状态字符串，不读取任何站点、账户或密码；未运行验证精确几何 | UI-only / 敏感数据不纳入 KL |

#### 15.8.17 设置页未完成项

- Notifications、个人主页/账户/登录按用户要求排除。
- Passwords 已从 renderer 补齐页面结构、控件与空/错/加载态；运行打开被安全策略拒绝，因此精确几何和动效保持 C 级，不读取任何凭据。
- Usage/Billing、Provider/Models、Audit 在本机导航未发现独立入口；只在覆盖矩阵标记，不虚构布局。
- Hooks 已等待加载完成并取得 `From Plugins` 列表；插件详情、hook 启用/批准与失败态未触发。
- Worktrees 只取得空态；Managed worktrees 的列表、恢复快照详情和删除确认未触发。
- Archived chats 已从 renderer 补齐成功列表、筛选/分组、恢复与删除确认；运行态仍是加载失败样本。
- Connections/Code Review/Environments 已从 renderer 补齐设备/连接列表、SSH 表单、仓库详情和环境编辑器；运行态只观察入口/加载。
- 所有开关、主题、快捷键和危险动作均未修改；本节是布局与状态证据，不是用户配置备份。

| 缺口 | 未取得内容 | 处理边界 | 证据 |
|---|---|---|---|
| Worktrees 数据态 | 非空列表、恢复快照和删除确认的 renderer 结构已补齐；KL mock 行与确认弹层已运行验证 | 不创建测试 worktree、不删除用户数据；详见 15.8.19–15.8.20 | A + KL B |
| 设置数据态 | Archived/Connections/Code Review/Environments 非空列表与详情 | renderer 已补齐结构、状态与表单；不读取真实会话、设备或仓库数据 | A / 运行 C |
| 会话数据态 | Chat 正文、工具结果、审批卡、标尺运行态；Library 等非空数据 | 不读取 Codex 用户正文；已用 KL 本地 mock 事件完成工具面板、审批卡与标尺的 headless 运行验证；Codex 对应运行帧保持 C 级 | KL B / Codex C |
| 精确逐帧 | Tooltip、Toast、拖拽、侧栏 settle、开关滑块及 reduced-motion 对照 | renderer 已给出精确 duration/easing/keyframes；模型浮层与 Tabs 关闭已有约 16ms 同步帧序列；Toast/侧栏快捷键样本因无变化作废，拖拽与 reduced-motion 对照仍待补 | 参数 A / 部分运行 B |

#### 15.8.18 Passwords 页面结构（renderer A，运行态未验证）

来源：`webview/assets/async/452582.c67171fc5d.js`。运行打开被安全策略拒绝，因此这里只记录打包 UI 结构与状态字符串，不读取、截图或展示任何已保存站点、账户或密码。

- 页面标题：`Passwords`；说明：`View and manage saved website passwords`。
- Header：`Saved passwords` 或 `Saved passwords ({count})`，右侧 `Refresh`。
- 搜索：`Search passwords`。
- 列表：Website（origin hostname）+ Account（account label）双行条目，右侧详情动作；整行和详情按钮都可打开详情 Surface。
- 状态：`Loading saved passwords…`、`No saved passwords`、`No matching passwords`；加载/同步错误提供 Refresh/Retry。
- 分页：底部 `Load more`；搜索未覆盖已加载集合时提示 `Load more passwords to search the rest`。
- 详情：Website、Account、Saved 时间、查看/隐藏密码、`Delete password`；删除使用 compact Modal，标题 `Delete this password?`，说明 `This won't sign you out of the website`。
- 默认密码管理器：ChatGPT Passwords / 1Password，支持 Loading、Not set、加载错误、保存错误与 Retry。
- KL 决策：不把密码管理纳入 KL 产品范围；若未来提供外部密码管理器集成，只能做显式授权适配，GUI/Core 都不保存或回显明文密码。

#### 15.8.19 KL mock 会话态运行验证

为避开 Codex 用户正文与真实工具执行，使用 `FakeCoreSessionService` 注入合成事件，在 Avalonia headless 中验证 KL 自己的会话 UI：

- 测试：`gui/Kl.Gui.HeadlessTests/MainWindowInteractionTests.cs` 的 `MockTranscriptRendersToolsApprovalAndRulerWithoutRealCore`。
- 事件：`TurnStarted`、`UserMessage`、`ReasoningDelta`、`ToolStarted/ToolOutput/ToolCompleted`、`AssistantDelta`、`TurnCompleted`、`ApprovalRequested`。
- 验证：合成工具输出进入 `ChatItemViewModel`；点击/`Toggle()` 后 `tool-panel` 可见；`RulerStrip` 可见且 `RulerTicksPanel` 至少有一个 tick；审批 Allow/Deny 按钮可见。
- 边界：不启动 `kl-core`、不发送消息、不执行 shell、不读取 Codex 会话；只证明 KL 布局与事件映射，不冒充 Codex 运行态证据。
- 结果：该测试通过；完整 headless 套件随后回归。
- 第二个测试 `ArchivedAndWorktreeDataStatesRenderWithoutRealData` 注入合成归档会话与非空 `WorktreeRow`，验证归档行、worktree 分支/路径和删除确认弹层；不调用真实 Git 删除。

#### 15.8.20 Worktrees 非空列表、恢复快照与删除确认（renderer A）

来源：`webview/assets/async/430642.989917c37f.js`。运行态只取得空态；以下内容补齐非空数据态与确认流程的结构，不创建或删除任何 worktree。

- 页面 tab：`General` / `Environments`。
- Managed worktrees 按 repository 分组：仓库路径单行省略；标题显示 `# worktree(s)`；点击整行展开/折叠，chevron 与 disclosure 使用通用动效。
- 每个 worktree 行：等宽路径、Environments、关联会话标题/数量、`Open chat`、`New chat in this worktree`、`Delete`。
- Pinned/active chat 保护：有 pinned chat 时显示保护提示，并禁止删除，要求先取消 pin；关联会话仍在加载时 Delete 禁用并显示 `Waiting for linked chats to load`。
- 加载/错误/空态：`Fetching worktree details…`、`Unable to load worktrees`、`No worktrees yet`；Header 右侧 Refresh。
- 恢复快照：自动清理前的 `Saves a recovery snapshot first`；Tooltip 说明保存 local commits、当前文件改动与未被 Git 忽略的 untracked files，以便从原仓库恢复。
- 删除确认是 compact Modal：标题 `Delete this worktree?`，显示 worktree 路径；有未提交改动时使用更明确的丢改动文案；`Don't ask again` 复选框、Cancel、危险色 `Delete worktree`。
- 关闭自动清理也有独立确认：`Turn off automatic worktree deletion?`，说明旧 worktree 会保留到手动删除。
- KL 映射：列表/关联会话/环境来自 Core 或 GUI 工作区状态；删除必须经过二次确认、检查 pinned/active 与未提交改动，远程模式禁用本机文件操作。

#### 15.8.21 Archived chats 数据态（renderer A）

来源：`webview/assets/async/821345.f51b230a34.js`。运行样本为加载失败；以下补齐列表、筛选、分组、恢复与删除结构，不读取任何会话标题。

- Header/工具：`Search archived chats`、Filter、Group、项目筛选；范围 Local / Cloud / All chats，类型 Chats / Scheduled tasks，排序 Updated / Created / Alphabetical。
- 分组：None / Project；项目分组显示项目名、`# chat(s)`、`No project` 与 Project actions。
- 行：会话标题（无标题回退 `Untitled chat`）、日期时间、可选仓库名；行内 `Unarchive` 与删除动作；删除 aria-label 含会话标题。
- 状态：`Loading archived chats…`、`No archived chats`、`No matching archived chats`；本机、远端设备、ChatGPT 云聊天分别有独立错误与 Retry。
- 单项删除：compact Modal `Delete archived chat?`，正文说明永久删除该聊天及附属 side chats；提供 Cancel。
- 项目批量删除：`Delete # local chats?`；全部本地归档删除：`Delete all archived local chats?`；都明确影响所选计算机上的本地归档与 side chats。
- 动效：列表使用行 hover；删除/恢复期间按钮 loading；确认框复用 `300ms + scale(.9)` Modal token。
- KL 映射：归档来自 Core/GUI 标记；恢复走显式动作，删除必须二次确认；不提供 Codex 云归档语义。

#### 15.8.22 Connections 数据态与 SSH 表单（renderer A）

来源：`webview/assets/async/178725.fe899b0403.js`、`905476.2fc02d3acb.js`。运行态只观察入口卡；以下补充分段页面、设备/连接列表与表单。

- 顶部 tab：Control this PC / Control other devices / SSH（macOS 对应 Control this Mac；Windows 另有 WSL）。
- Control this PC：远程控制开关、Keep this PC awake、可控制本机的设备列表；空态 `Add device to control this PC remotely`，加载 `Loading device list`，错误/Retry、撤销访问。
- Control other devices：本机可控制的设备列表；空态、加载、连接状态（Connected/Connecting/Offline/Disconnected/Connection failed）、详情菜单、Restart、Delete。
- SSH：连接列表/表格，行含显示名、Host、状态、自动连接、远程控制、动作菜单；空态 `Connect to a remote device through SSH connection`。
- Add/Edit SSH 表单：Display name、Hostname、SSH port、认证方式、Identity file path；校验必填、端口 1–65535、重名；Save 后可连接，失败保留已保存配置并显示错误。
- 配对/授权：8 位 PIN、设备发现、授权弹层；属于账户/登录关联，按用户范围只记录入口与状态，不触发。
- KL 映射：本地/远程 Core endpoint、token、TLS 指纹复用现有连接模型；SSH 是 KL 无后端的 UI-only，不能假装已连接。

#### 15.8.23 Environments 数据态与编辑器（renderer A）

来源：`webview/assets/async/754281.947020e8a0.js`。运行态只观察项目列表与加载；以下补齐项目/环境详情。

- 项目选择：`Select a project`、`Available projects`、`Add project`；空态 `No projects yet`、加载/错误/Retry；每行 `Open {project}`、`Add environment to {project}`。
- 环境列表：项目环境与 `Inherited environments (#)` 分开；可展开来源文件夹与文件名；每项 View/Edit。
- 环境详情：Name、Setup script、Cleanup script、平台选择（All/Windows/macOS/Linux）、环境变量、Actions；Setup 在 worktree 创建时运行，Cleanup 在清理前运行。
- Actions：名称、命令、图标（Run/Debug/Test/Tool）、平台、删除；空态提示添加动作。
- 编辑器：Simple setup 与 Advanced options；名称/命令必填；Save、Retry save、Discard edits；磁盘冲突时明确提示会丢弃未保存编辑。
- 状态：`No local environment is configured`、`Fetching your project configuration…`、`Environment needs attention`、不可用与读取失败。
- KL 映射：环境是 GUI-local 工作区配置；执行脚本必须显式确认并遵守 Core 沙箱/策略，远程模式禁用本机项目操作。

#### 15.8.24 Code Review 设置数据态（renderer A）

来源：`webview/assets/async/71320.e95a7b1263.js`。运行态只观察 Preferences/Review agent/Code Navigation 与仓库搜索；以下补齐连接、仓库与详情。

- Preferences：Review provider（GitHub/GitLab）、provider instance、打开 review link 的目标、复制链接格式、Repository access、Review instructions 多行输入。
- Personal preferences：Automatic review、Review trigger、Use credits、Exhaustive code review；个人安全审查另有 Automatic security review、最低自动/手动报告 severity、security trigger。
- 仓库列表：`Search repositories`、Git provider、连接状态、`No repositories found`、加载/错误/Retry、Previous/Next 分页；每行显示 Automatic code review 状态。
- 仓库详情：Review code / Security 两组 Trigger、scope、exhaustive、自动/手动 severity；Path-based severity override；Review instructions 对应 `AGENTS.md` / `SECURITY.md`；threat model source/path；merge protection/blocking severity。
- 权限：共享仓库设置可能要求 admin/push 权限；403/409/连接失效有独立错误与 Refresh/Retry。
- KL 映射：偏好 GUI-local；仓库/PR/发现来自 Core review 与 Git 适配；GitHub funding、merge check 与 Codex Security 无 KL 后端，标 UI-only。

### 15.6 覆盖结论与访问边界

- 所有非登录页面入口、主要布局、控件、空/错/加载态、数据态结构、确认流程与动画参数均已记录；真实用户数据态用 renderer A 级结构补齐，不用隐私数据填充。
- KL 的会话工具/审批/标尺、归档列表、非空 Worktrees 与删除确认已有 headless 运行验证；这证明 KL 实现，不冒充 Codex 运行帧。
- Codex 精确动画参数来自 renderer；现有运行样本确认方向与层级。真实帧测量与 Codex 数据态运行复核标 C 级，未触发真实工具、设备、仓库、删除或账户操作。

### 15.7 KL 自有页面的处理原则

- Codex 没有 Automation/Library 等页面时，不强行找“对应页”；按 KL 的 Core/GUI 边界独立设计。
- Codex 有但 KL 无后端的页面，只记录入口与视觉参考，功能标 UI-only。
- 设置页数据来源必须逐项标注；不能因为 Codex 有某个开关，就假设 KL Core 已有 RPC。
- 所有运行态观察不得读取对话正文、凭据、会话或项目隐私。

---

## 16. 性能与可靠性

### 16.1 性能目标

| 场景 | 目标 | 验收 |
|---|---|---|
| 冷启动 | 快速显示外壳 | 不等待所有历史加载 |
| 打开会话 | 先骨架/最近消息 | 大历史不分页卡死 |
| 流式输出 | 平滑追加 | 不每 token 重建整页 |
| transcript | 虚拟化 | 1 万条可滚动/搜索 |
| 工具大输出 | 有界渲染 | 折叠不占满内存 |
| 设置搜索 | 即时 | 跨页结果可跳转 |
| 切页/切会话 | 不重复拉起 Core | 无旧事件串台 |

### 16.2 可靠性

- 过期请求使用取消令牌，迟到结果不得覆盖新会话。
- Core 崩溃/断线保留 UI 内容并显示恢复状态。
- 写操作失败回滚乐观 UI，不显示假成功。
- 日志脱敏；不记录 token、API Key、完整私密 prompt。
- 状态文件并发写入采用原子替换；写入前保留旧文件，损坏时可恢复。
- 更新失败自动回滚，不触碰 `~/.kl` 会话和凭据。

---

## 17. 现状矩阵与路线图

### 17.1 现状矩阵

| 能力 | 状态 | 代码入口/证据 | 下一步 |
|---|---|---|---|
| 三栏/自绘标题栏 | 已完成 | `MainWindow.axaml`、`MainWindow.Chrome.cs` | 实测 DPI/窄屏 |
| Rail/侧栏/拖拽 | 已完成 | `MainWindow.Sidebar.cs` | 补交互回归 |
| 聊天流式/历史 | 已完成 | `CoreSessionService.cs`、`MainWindowViewModel.Core.cs` | 虚拟化 |
| 工具按 CallId | 已完成 | `_toolItemsByCallId` | 补并行测试 |
| 审批/取消 | 已完成 | `ChatItemViewModel.IsApprovalPending` + `InlineApprovalTemplate`，按 CallId 内联到工具项；Esc 拒绝最早待审批项 | 审批历史折叠 |
| 标尺 | 已完成 | `MainWindow.Ruler.cs` | 虚拟化映射 |
| Markdown/代码块 | 已完成 | `SessionMarkdown`、样式 | 大输出性能 |
| 模型/强度 chip | 已完成 | `MainWindow.Composer.cs` | 能力禁用态 |
| 三档权限 | 已完成 | `MainWindowViewModel.Core.cs` | 第四档自定义 |
| 动效治理 | 部分完成 | 侧栏/标尺/滑杆有动效；页面/tool panel/关闭淡出多被禁用 | 按规范恢复 |
| 断线/observer | 已完成 | SDK 会话租约/重连；`CanWriteCore`/`EnsureCanWriteCore` 在本地赋值和 RPC 前统一拦截审批、Provider、模型/Key、插件、记忆、agent 配置、权限模式与导入等写入口，按钮同步禁用 | 多窗 UX 实测 |
| Provider/模型/Key | 已完成 | Core RPC settings | 错误回滚测试 |
| 设置页 | 已完成 | rail 右侧独立页面，`IsSettingsPage`/rail 高亮/后台禁用；Esc 先清搜索再返回原页面 | 23 pane 深化 |
| 空 draft 持久化 | 部分完成 | `EnsureCoreSessionAsync` 首次发送才创建 | Core 仍会写空 rollout，需 lazy/draft 语义 |
| transcript 缓存边界 | 已完成 | `SessionState.Messages` 标 `[JsonIgnore]`，仅内存保存；旧 state 文件照常加载；启动/删除会话后自动用 `session.history` 加载，通知预览回退到 Core `last_message` | 等 `session.search` RPC 恢复全文搜索 |
| 记忆 CRUD | 已完成 | `memory.*` | 保持 |
| 技能正文 | 已完成 | `skill.get`（需 session） | 启停/编辑需扩协议或明确本机文件操作 |
| MCP 列表 | 已完成 | `mcp.list` | resources/prompts 待协议 |
| transcript 虚拟化 | 未完成：VSP 在增量追加 + 滚动到底时抖动崩溃，已回退 | 无虚拟容器；标尺改用索引估算 | 等上游修复或改 `ItemsRepeater` |
| 设置跨页搜索/高亮 | 已完成：跨页检索 + 自动跳页 + 标签命中高亮 + 无命中提示 | `MainWindow.Settings.cs` `ApplySettingsSearch`，`Controls/HighlightTextBlock.cs` | P2 结果列表/片段预览 |
| 无障碍 | 部分完成：图标按钮 ToolTip→`AutomationProperties.Name`、Toast/错误横幅 LiveSetting、切设置页聚焦标题、审批按钮 AutomationId | `MainWindow.Accessibility.cs`、`MainWindow.axaml` | 完整读屏回归 |
| 图片/目录拖入 | 目录已支持（按文本扩展名展开，受 8 个/10 万字符限制）；图片待多模态 | `AddAttachments` + `WorkspaceFileIndex` | 图片待 Core 协议 |
| 弹层关闭淡出 | 已完成 | `MainWindow.Popups.cs`：打开/关闭/切换统一入口，关闭时卡片 100ms 淡出后再关 Popup；reduced-motion 与 light-dismiss 立即关闭 | 升级 Avalonia 后接 `Closing` |
| 标尺/拖拽 UI 回归 | 已完成：审批三档决策、标尺跳转、侧栏拖拽/折叠/宽度持久化、工具行展开/折叠均有 headless 覆盖 | `MainWindowInteractionTests.cs` | 真实鼠标与 DPI 回归 |
| release/live smoke | 未完成 | 无 release 测试门禁 | P0 |
| Git snapshot/rewind | 未完成 | Core 无 Git 快照能力 | P2 |
| Prompt caching | 未完成 | Provider 请求未使用缓存标记 | P2 |
| MCP resources/prompts/OAuth | 未完成 | 协议与服务端未实现 | P2 |
| 插件管理/重载 RPC | 已完成 | `plugin.list/install/reload/enable/disable` | 自动发现/更新编排 |
| 自动更新/外部资源监听 | 草案 | `plan/up.md` | P2 |
| Linux GUI 发布 | 未完成 | release Linux 任务无 `--gui` | 产品决策 |

### 17.2 路线图

**P0**
1. release 流程接入 `cargo test` / `dotnet test` 门禁。
2. 打包后的 `kl serve`、Provider/MCP live smoke；无凭据保持 pending。
3. 安全与数据边界回归：observer 只读、Key 不明文、远程脱敏。

**P1**
1. transcript 虚拟化与标尺适配。
2. 设置跨页搜索与命中高亮。
3. 标尺、活动行、拖拽、审批的真实鼠标与 DPI 回归。
4. Codex 视觉细节实测：超宽居中、DPI、窄屏、弹层边界。

**P2**
1. `/` 参数、`@` Skills/Plugins、技能启停。
2. 图片/目录拖入、附件预览。
3. 权限第四档、弹层关闭淡出。
4. 插件热重载、外部资源热加载、自动更新（RPC `plugin.reload` 已实现，缺 GUI 自动监听/更新编排；见 `up.md`）。

---

## 18. 测试与验收

### 18.1 测试层

| 层 | 工具 | 覆盖 |
|---|---|---|
| ViewModel/service | `gui/Kl.Gui.Tests` | 状态、解析、附件、i18n、Core 请求 |
| Avalonia headless | `gui/Kl.Gui.HeadlessTests` | 布局、点击、语言切换、焦点 |
| 协议契约 | `scripts/check_protocol.py`、Rust/.NET fixtures | RPC/事件兼容 |
| i18n | `scripts/check_i18n.py` | 双语完整、资源键一致 |
| 真实应用 | `bin/gui/kl.exe` | DPI、窗口、文件选择器、Core 启动、重连 |

### 18.2 关键场景

| 场景 | 操作 | 期望 |
|---|---|---|
| 新建会话 | 输入后发送 | 首次发送时创建 Core session；空 draft 不落盘，但会缓存 GUI 状态 |
| 并行工具 | 两个 CallId 交错事件 | 卡片不串台 |
| 审批 | allow_session | 当前会话后续不再询问；状态可见 |
| observer | 尝试发送/审批 | 禁用并提示 |
| 断线 | 中断 Core 后恢复 | server/TCP 从 LastSeq replay；stdio 可能丢断线期间事件，不自动重发 turn |
| 切会话 | turn 运行中切换 | 取消/确认，无旧事件 |
| 标尺 | hover/点击/固定 | 真实 tick，位置正确 |
| 设置搜索 | 跨页输入关键词 | 显示页面与命中，可跳转 |
| 模型滑杆 | 拖动/松手 | 实时预览，仅松手写 Core |
| 远程模式 | 打开本地 Git 操作 | 禁用并说明原因 |

### 18.3 命令基线

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
dotnet test kl.sln
python scripts/check_protocol.py
python scripts/check_docs.py
python scripts/check_i18n.py
python scripts/build.py --skip-checks
.\bin\gui\kl.exe
```

当前已通过基线：GUI 260 + headless 9 + TUI 55；`cargo test --workspace` 全绿。此基线是 2026-11-25 的记录，不替代每次改动的回归。

---

## 19. 附录

### 19.0 已证实的现状偏差

以下内容必须在后续实现/验收中显式处理，不能因为旧文档写“已完成”而跳过：

1. 设置当前是 body overlay，不是独立页面；`IsSettingsPage` 未生效，实际 23 个 pane。
2. 审批当前是 `420–560` 居中模态卡，不是会话内联面板。
3. 推理档位来自模型能力，动态最多约 8 档，回落才是四档。
4. 页面、tool panel、关闭淡出等动效多数被禁用；只有侧栏、标尺、滑杆和运行脉动较完整。
5. 运行中切会话/项目通常被拒绝，不是自动取消后切换。
6. observer 的会话写操作有 lease 保护；GUI 已统一拦截本地赋值与 RPC 两层写入（Provider/模型/Key/插件/记忆/agent 配置/权限模式），但 Core 全局写入协议本身尚无角色保护。
7. ~~`SessionState.Messages` 把 transcript 写入 GUI state~~（已改为 `[JsonIgnore]`）；~~命令面板读取 `~/.kl/history.jsonl`~~（已移除，仅匹配标题与当前会话已加载消息）。当前会话打开/重启后由 `session.history` 重新加载。
8. 远程模式已禁用 Git/worktree/import/插件安装等，但内置终端仍会启动本机 ConPTY Shell。

### 19.1 核心事件清单

当前协议共 16 种 Core 事件：`session.created`、`user.message`、`conversation.rewound`、`turn.started`、`turn.delta`、`turn.reasoning`、`tool.started`、`tool.output`、`tool.approval.requested`、`tool.approval.resolved`、`tool.completed`、`sandbox.violation`、`audit.recorded`、`context.compacted`、`turn.completed`、`turn.failed`。`Error` 与 `ConnectionLost` 是 SDK/GUI 本地合成事件；`audit.recorded` 仅在 verbose 模式转发。`tool.completed.output` 当前上限约 8KiB。

### 19.2 关键文件索引

| 职责 | 文件 |
|---|---|
| 窗口与布局 | `gui/Kl.Gui/MainWindow.axaml` |
| 窗口分部类 | `gui/Kl.Gui/MainWindow.Chrome.cs` 等 |
| Composer | `gui/Kl.Gui/MainWindow.Composer.cs` |
| 侧栏/拖拽 | `gui/Kl.Gui/MainWindow.Sidebar.cs` |
| 标尺 | `gui/Kl.Gui/MainWindow.Ruler.cs` |
| 设置 | `gui/Kl.Gui/MainWindow.Settings.cs`、`Views/*.axaml` |
| 状态与 CallId 路由 | `gui/Kl.Gui/ViewModels/MainWindowViewModel.Core.cs` |
| Core 会话 | `gui/Kl.Gui/Services/CoreSessionService.cs` |
| 事件桥接 | `gui/Kl.Gui/Services/CoreSessionPresenter.cs` |
| 协议模型 | `gui/Kl.Gui/Services/CoreProtocolModels.cs` |
| 样式/token | `gui/Kl.Gui/App.axaml`、`Styles/*.axaml` |
| i18n | `gui/Kl.Gui/Resources/i18n/catalog.json` |
| 附件 | `gui/Kl.Gui/Services/AttachmentStore.cs`（文本上限与目录约束） |
| 文件索引 | `gui/Kl.Gui/Services/WorkspaceFileIndex.cs`（搜索范围与大小上限） |

### 19.3 Codex 证据来源

- 本机安装：`OpenAI.Codex` `26.1120.5083.0`；renderer `package.json` 为 `26.1120.41243`。
- 应用目录：`C:\Program Files\WindowsApps\OpenAI.Codex_26.1120.5083.0_x64__2p2nqsd0c76g0\app`。
- Renderer 归档：应用目录下 `resources/app.asar`；入口 `webview/webview/index.html`。
- 主要样式：`webview/assets/async/4ff0598cbb79.css`（1,504,867 bytes）；资源精确定义见 §3.4。
- 动画/布局补充样式：`00258a1e6048.css`（Tooltip/Disclosure）、`02c645341e97.css`（Composer）、`09332ae67084.css`（Modal/Surface View Transition）、`827d8967a7ca.css`（Sidebar settle）、`7a032518a35e.css`（Composer width）、`1f13aed106da.css`（Switch）、`4140b33c407a.css`（Segmented）、`deb1b6ffbc5a.css`（Typing dots）、`062d87be60f0.css`（Row hover）。
- 已确认：包版本、入口、主要 CSS、基础尺寸/字体/圆角/阴影/颜色表达式/动效 token；运行中窗口的局部几何与取色见 §3.3。
- 尚未确认：所有 DPI/窗口尺寸下的 rail/sidebar 最终宽度、Windows 最终标题栏作用域、部分 `gray-fixed-*` RGB；主页面/菜单精确时序仍以 60fps/120fps 逐帧实测为准，70ms 样本只证明方向。
- 新增 renderer 证据：`deb1b6ffbc5a.css` 含精确的 `typing-dot-gentle-lift-UbbZ3A` keyframes；`452582.c67171fc5d.js` 含 Passwords；`430642.989917c37f.js` 含 Worktrees；`821345.f51b230a34.js` 含 Archived chats；`178725.fe899b0403.js` / `905476.2fc02d3acb.js` 含 Connections；`754281.947020e8a0.js` 含 Environments；`71320.e95a7b1263.js` 含 Code Review 设置。
- 运行截图样本：`codex-page-home.png`、`codex-sidebar-hover.png`、`codex-newchat-hover.png`、`codex-composer-hover.png`、`codex-permission-open.png`、`codex-model-open.png`、`codex-context-open.png`、`codex-search-open.png`、`codex-file-menu-open.png`、`codex-app-menu-open.png`、`codex-switcher-open.png`、`codex-pages-final.png` 与 `codex-*-settings-real.png`。通知/账户样本不纳入本轮引用。仅存系统临时目录，不提交。
- 已查看：首页空态、Sidebar、Composer 主体、主要入口、15 个主要设置页、Plugins 四个 tab，以及 Worktrees/Hooks/Voice/Mini & Pets/Computer use/Browser/Cloud computer、Explore 菜单、Projects、Health、Maps；明细与未完成项见 §15.1、§15.5.1、§15.8。
- 不得写入用户目录中的会话、凭据或隐私数据。

### 19.4 未决问题

1. 从已验证的 renderer 资源继续解析 rail/sidebar 最终宽度、窗口尺寸、部分 `gray-fixed-*` RGB 与页面/菜单动效；无法确认的值保持 C 级。
2. 第四档“自定义权限”的 Core 表达与持久化方式。
3. 图片/目录附件是否进入 Provider 多模态协议，还是仅本地引用。
4. 设置跨页搜索的结果模型与高亮组件。
5. 是否将本机辅助终端、Git CLI、附件/文件索引、配置文件打开列为正式“GUI 本机能力”例外，并逐项定义远程禁用策略。
6. 空会话 lazy/draft 与 observer 全局只读是否需要扩 Core 协议。
7. Linux 是否发布 GUI；当前 release 仅 Windows/macOS 带 `--gui`。
8. 插件热重载后的自动发现/更新编排与外部资源监听（见 `up.md`）。
