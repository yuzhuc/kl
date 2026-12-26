# gui 迁移与剩余差异

> 审计基线：`gui/Kl.Gui`（Avalonia，只读参照）  
> 迁移目标：`gui/`（Tauri 3 / CEF + React/Vite + Zustand + Rust 后端）  
> 最后更新：2026-12-24  
> 范围：旧 GUI 功能、布局、交互、动画、CEF/平台联动的全量迁移；**不包含登录、注册、OAuth、账号系统**，不修改 `crates/` / `sdk/`。  
> 说明：当前仓库工作区很脏，`gui/` 与 `plan/` 含大量未跟踪文件；不要 reset / revert / clean。  
> 子系统级台账见 [`docs/gui/tauri-parity.md`](../../docs/gui/tauri-parity.md)。

## 状态图例

- `[x]` 已完成源码对齐，并且已有测试、构建或真机验证；条目内注明覆盖范围
- `[?]` 源码已修或已对齐，但指定真机/端到端场景尚未覆盖
- `[ ]` 尚未完成
- `[-]` Avalonia 基线同样存在，或明确不属于本次迁移范围

---

## 一、目标与迁移边界

- 唯一功能基线是旧 `gui/Kl.Gui` 的可运行行为、界面常量、状态文件和测试。旧文档里尚未进入该客户端的设想不算迁移范围。
- 目标客户端是 `gui/`：保留已经正确实现的部分，只补真实缺口，不按 C# 类名逐个翻译。
- 最终只保留一套 GUI 运行时。旧 `gui/` 在验收前作为只读参照，不进入正式构建，也不长期维护两套功能。
- Core 和 SDK 由独立会话负责。GUI 只封装 Core 的命令、事件和序号，不复制会话、策略、工具、Provider 或审批逻辑；Core 缺少能力时由 Core 提供，GUI 不以本地假实现兜底。
- 不新增账号系统。旧 GUI 本身的本地 Provider API Key、凭据目录检查、远程 Core 地址与 TLS 配置原样迁移，不额外添加登录、注册、OAuth 或设备配对。

---

## 二、迁移方法

1. 用 `docs/gui/tauri-parity.md` 记录每个 Avalonia 子系统到 Tauri 目标及剩余差异；完成状态必须有实现和验证，不能由占位页或文案代替。
2. 沿用户可操作的纵向切片完成迁移：外壳与导航、聊天、资料库、插件与技能、自动化、项目、代码审查、设置、右侧浏览器与终端、桌面集成。
3. 行为规则放进 `src/domain/` 的纯函数并用 Vitest 覆盖；React 只处理渲染和事件；Zustand 保存状态；Rust 后端只承接浏览器、PTY、文件、窗口等平台能力。
4. 新增行为必须同时补齐调用方、旧状态兼容和实际交互。删除同一行为的另一套实现，不保留隐藏开关或第二份 UI。

---

## 三、界面与交互范围

- **外壳**：自绘标题栏和菜单、导航 rail、侧栏搜索与分组、项目/会话操作、三栏和底部面板、拖拽尺寸、设置全屏浮层、菜单、弹层、通知、确认框和 Toast。
- **聊天**：草稿与 Core 会话、历史和恢复、Markdown、流式输出、思考、工具卡片、Diff、错误、用量、标尺、审批、用户提问、取消、编辑重试、附件、排队/引导、模型与推理强度、权限模式、连接和只读观察者状态。
- **页面**：资料库保留为 GUI 本地保存条目（新建、导入、收藏、类型/来源筛选、排序、列表/网格、查看、复制/下载、删除、批量删除、带入聊天和首页建议）；插件/技能、自动化、项目、代码审查逐项对齐旧客户端。
- **设置**：23 个分页全部有真实数据来源和操作；本地偏好、Core 配置、只读信息和运维操作分开处理。搜索覆盖标题、说明和关键词。
- **右侧面板**：CEF 浏览器保留地址补全、网页/路径解析、导航、历史、标签；终端保留 Shell、工作目录、标签、缩放、缓存、复制粘贴和进程退出清理。
- **桌面**：单实例、托盘、关闭隐藏、彻底退出、开机启动、系统主题和减少动态效果、通知、系统对话框、打开外部程序或 VS Code、剪贴板和文件操作。
- **跨页**：中文/English、改键、焦点进入/恢复、Esc/Enter、点击外部关闭、输入法组合、拖放、选择、剪贴板和只读禁用状态。

---

## 四、数据、接口与安全

- Core 是会话、消息、运行状态、审批和历史的真值。事件按会话与序号归并，重连或缺口后重新加载快照；不把 GUI 缓存当成新真值。等待审批和回答不会在应用重启后伪装为仍有效。
- GUI 状态只保存外观、布局、改键、列表偏好和资料库等本地 UI 数据。继续读写 `~/.kl/gui/state.json`，兼容 Avalonia 的 PascalCase、未知字段、损坏备份和原子替换。
- `CoreClient` 统一 RPC、事件和领域转换；`DesktopBridge` 只暴露经过限制的平台命令。组件不直接解析 JSON-RPC，也不获得任意 Shell 或通用文件转发能力。
- Provider API Key 只从输入框交给 Core，成功后清空；状态、日志和错误文本不包含密钥。下载和导入只操作系统选择器返回的路径。

---

## 五、颜色、布局与动效

- Avalonia 主题中的颜色、字体、字号、间距、圆角、边框、阴影和面板尺寸改成语义 CSS 变量；断点、最小宽度和溢出规则使用旧代码常量。
- 在迁移台账中列出每个动画的触发条件、起止状态、时长、曲线、可中断行为和减少动态效果终态。常规属性用 CSS 过渡；可改向的拖拽和滑块沿用 rAF Tween，不引入动画库。
- CEF 子 WebView 不参与 DOM 合成。设置/弹层打开、切换页面或被覆盖时必须隐藏；面板开合动画期间先隐藏原生页面，在最终几何位置恢复；拖动尺寸按帧同步边界。
- 系统关闭动画或用户选择关闭时直接到最终状态。无布局变化需要动画时不新增长时间装饰动画。

---

## 六、验收与切换

- 纯规则测试覆盖布局、侧栏、补全、附件、Markdown、资料库、审查、用量、状态迁移、快捷键和动效 token；组件行为在真实 Chromium 中覆盖键盘、焦点、菜单、弹层、拖拽和减少动态效果。
- 用假的 CoreClient 验证加载、错误、重试和竞态；用真实 Core 的脚本化 Provider 验证会话流式输出、工具、审批、取消、重连和只读租约。
- 用相同状态并排运行 Avalonia 与 Tauri，检查尺寸、位置、颜色、文案、焦点、动作结果和固定时间点的动画状态；覆盖最小/默认/最大宽度、长文本、空数据、断线及 Windows 100% 到 200% 缩放。跨渲染引擎不强求文字抗锯齿一致。
- 浏览器/终端单独验证遮挡、焦点、尺寸同步和进程清理；发布包验证托盘、彻底退出、单实例、开机启动、Core/CEF 随应用启动和旧状态升级。
- 交付沿用仓库平台范围：Windows 与 macOS 发布 GUI，Linux 只发布 TUI。所有台账项通过后，正式包只包含 Tauri GUI；回退使用上一版 Tauri 包，不恢复双 UI 并行维护。

---

## 七、实施结果（至 2026-12-24）

- [x] 旧 `gui/Kl.Gui` 功能面已迁移到 `gui`，不包含账号/登录系统，也未修改 `crates/`、`sdk/`。
- [x] 补齐全部 23 个设置分页：系统/中/英语言偏好、权限与关闭行为、Appearance 预览/高级/重置、Notifications、Storage 备份校验与命名、Config 诊断与配置项、Models/Providers、Usage、Passwords、CloudPc、Connections、Git、Environments、Worktrees、Plugins/MCP 等。
- [x] 补齐插件页 Add 菜单四种入口、已安装/系统技能分组、插件详情本地 manifest 元数据（作者/类别/网站/能力/钩子）以及 Core 未加载状态保护。
- [x] 动效按 Avalonia 源码逐项对齐：ClosePopup 类菜单保留 100 ms 淡出；设置浮层/分页保持即时切换；侧栏预览仅 120 ms 入场并在 140 ms 延迟后即时消失；ProjectSection 子菜单即时出现且无额外淡入/过渡。
- [x] 模型/推理强度浮层首次打开保持自然高度（不再从 0 高度 tween），effort/model 切换为 200/320 ms；点击与拖动保持 260 ms 滑块、顶部文字/标签同步变色、220 ms 弹簧缩放，Reduce Motion 下直接到终态。
- [x] 指针点击不再出现蓝色焦点包边：pointer modality 下清除 outline/box-shadow，Tab 键盘导航仍保留 2 px 主题焦点环；右侧空面板按钮/拖拽展开自动创建浏览器内容并播放 320 ms 宽度动画；标签页循环会打开已关闭面板；缩放下限统一为 12。
- [x] 对照 Avalonia 补齐剩余动效与状态细节：启动强制关闭右栏且不伪造恢复标签；右栏开合/拖拽期间隐藏 CEF 原生层，结束后按最终几何恢复；Toast 150 ms 从 +8 px 上移并保持水平居中；消息/代码复制显示 1200 ms 勾选与成功色（悬停时也保持）；Activity 分组子项即时显示；Product 菜单选择后回焦触发按钮。
- [x] 对照 Avalonia 修正聊天页与停靠结构：右栏/底栏改由 `ChatPage` 自身网格承载，底栏位于消息区与输入框之间，输入框始终贴底；右侧面板跨满聊天页全部行，切换停靠时保留同一面板实例与标签；面板切换按钮固定在完整聊天页右上角，不再随右栏展开左移；右/底分隔条居中并保持 10 px 流式占位；右侧面板头部为固定按钮预留 50 px；聊天头部按 Avalonia 顺序排列更多/分享/摘要并移除额外用量胶囊，空聊天不渲染 52 px 头部；底部停靠打开与右栏开合继续使用 320 ms tween，只有已打开面板切换停靠位置时才按 Avalonia 直接吸附。
- [x] 修复无边框窗口缩放：`WindowResizeHandles` 提供八方向透明命中区并调用 Tauri `startResizeDragging`，最大化/全屏隐藏，权限 `core:window:allow-start-resize-dragging` 已补齐；真实 Win32 拖动验证 4 边 4 角全部生效。
- [x] 左侧栏底部按 Codex 结构固定“设置 + 更新”入口（footer 高度 52 px）：左侧与上方导航一致的线性齿轮图标和文字打开设置，右侧圆形主题色下载按钮打开最新版本；不新增账号/登录系统。
- [x] i18n：Avalonia 的 1190 个 key 在 Tauri 中全部存在，zh/en key 集合一致。

---

## 八、本轮验证快照（2026-12-24）

### 自动化与构建

- `[x]` `cd gui && npm test -- --run`：42 个测试文件、194 个测试全部通过。
- `[x]` `cd gui && npm run build`：通过；仅有 Vite 单 chunk 超过 500 KB 的提示，无构建错误。
- `[x]` Tauri debug 构建通过：
  - 可执行文件：`D:\kl\gui\src-tauri\target-verify2\debug\kl-gui-tauri.exe`
  - 使用本机 CEF/MSVC 环境与独立 `CARGO_TARGET_DIR`，未占用旧 target 中被锁文件。
- `[x]` 本机 VS 18 构建需 `_CL_=/Z7` 规避 CEF wrapper 的 MSVC `C1902`，并用 `CEF_PATH` 指向已解压 CEF 缓存以规避沙箱重命名限制；CI/发布机应使用正常受支持的 MSVC/CEF 工具链并重跑 `cargo test` 与 Tauri 构建。

### 隔离 profile + CDP 真机验证

隔离 profile 无 provider，因此以下项目已在真实 CEF 窗口中验证：

- `[x]` 窗口 4 边 + 4 角缩放全部可调整窗口尺寸，并恢复到 1280x820。
- `[x]` 右侧分隔条与窗口右缘缩放手柄冲突已修；关闭态可从右缘拖出右栏，打开态拖动 1:1 跟手。
- `[x]` 右栏按钮展开到 320px，浏览器内容存在；关闭后再次从边缘拖出仍有内容。
- `[x]` 底部面板通过 `Ctrl + 反引号` 与分隔条拖动开合，最终高度和内容正常；返回设置后无遗留空白。
- `[x]` 模型/思考强度：点击与拖动均连续更新 fill、thumb、标题颜色；模型/effort 页面切换与 Escape 关闭正常。
- `[x]` 鼠标点击无蓝色 focus outline；Tab 键盘导航仍保留 2px 焦点环。
- `[x]` 设置壳层只保留右侧关闭 X；左侧 X 与底部“返回”已删除。
- `[x]` 设置 → Plugins 标题操作区、tabs + 搜索布局已对齐；旧 `settings-pane-toolbar` 不再用于 Plugins。
- `[x]` 设置内深浅主题可即时切换，无需重启；左下角“设置 + 下载更新”配色已按浅/深两套主题验证，无登录入口。
- `[x]` 摘要弹层样式已实测：宽 232px、12px 圆角、`top: calc(100% + 4px)`、100ms opacity 过渡。
- `[x]` 其它覆盖：More 菜单 180 ms 延迟 + 100 ms 淡出、160 ms 折叠、Ctrl+F 搜索、通知筛选、项目/会话菜单；既有模型浮层、强度变色、指针/键盘焦点、标签页循环与 12/14 缩放保持通过；最大化时手柄数量为 0、还原后恢复为 8。
- 截图证据（已整理到 `gui/docs/verify/screenshots/`）：
  - `gui/docs/verify/screenshots/settings-light.png`
  - `gui/docs/verify/screenshots/settings-dark.png`
  - `gui/docs/verify/screenshots/settings-plugins-dark.png`

### 本轮尚未覆盖

- 隔离 profile 没有可用 provider，无法创建真实会话，所以真实聊天头部、摘要内容、会话树逐条去重没有完成端到端视觉回归。
- 最大化/全屏及还原、动画中途反向、Reduce Motion、终端聚焦时快捷键、关闭所有 tab 后重开、CEF 原生层遮挡/多窗口等仍需补测。
- 真实 GitHub / 插件市场端到端 CRUD、插件压缩包由 Core 解包安装、提交级像素截图回归仍属外部集成验证，不在本机自动化覆盖内。

---

## 九、剩余差异清单

### 用户反馈项

#### 1. 无边框窗口拖动缩放

- `[x]` 八方向缩放手柄本体、Tauri 权限和挂载路径已对齐；4 边 + 4 角已在最新构建实测通过。
- `[x]` 右侧分隔条不再覆盖右缘窗口缩放手柄；`x=1266` 命中 `.resize-edge.right`，`x=1274` 命中 `window-resize-handle.e`。
- `[?]` 最大化/全屏时隐藏、还原后恢复、多 DPI 缩放仍需逐项回归。
- 关键文件：`gui/src/features/shell/WindowResizeHandles.tsx`、`gui/src/features/shell/PaneSplitter.tsx`、`gui/src/styles.css`。

#### 2. 右侧面板展开后空白、拖动展开无内容

- `[x]` 按钮展开、关闭、关闭态从右缘拖出、打开态拖动、内容恢复均在最新构建通过。
- `[x]` 右侧面板空 tab 时自动创建浏览器 tab 的 action/store 路径已保留。
- `[?]` “关闭所有 tab 后再次点击/拖动展开”未做真实会话端到端测试。
- `[?]` 右侧 CEF 浏览器子 WebView 在拖动/重开期间的遮挡与 bounds 恢复仍需专项回归。

#### 3. 右侧/底部面板开合与拖动动画

- `[x]` 右侧按钮开合 tween、底部 `Ctrl + 反引号` tween、拖动跟手和最终态已实测。
- `[x]` 面板网格归属、分隔条位置和固定切换按钮位置在源码中已对齐。
- `[?]` 动画中途反向不跳变、未过阈值回弹、Reduce Motion 直切仍需补录屏/逐帧确认。
- `[?]` 与 Avalonia 同窗口尺寸、同停靠状态的像素级并排截图尚未完成。

#### 4. 切换侧面面板后的位置

- `[?]` 当前右栏/底栏都挂在聊天页网格内，结构接近 Avalonia；已确认基础布局可用，但尚未做同尺寸并排截图。
- 仍需核对：右栏起始 x 与宽度、底栏纵向位置、输入框贴底、面板按钮固定位置、切换停靠时是否出现中间空白帧。

#### 5. 模型与思考强度切换动画

- `[x]` 点击强度、拖动滑块、fill 宽度、thumb 位移、标题/顶部文字颜色插值均已真机验证。
- `[x]` 模型页与 effort 页切换、Escape 关闭已验证。
- `[x]` 源码含 260ms effort 位移、220ms spring thumb、颜色插值、sheen 与拖动预览。
- `[?]` 快速连点/动画中途反向、Reduce Motion 直切仍需专项验证。
- 关键文件：`gui/src/features/pages/ComposerModelFlyout.tsx`、`gui/src/components/motion.ts`。

#### 6. 鼠标点击后蓝色包边

- `[x]` pointer modality 点击后清除 outline/shadow，Tab 键盘导航仍出现可见焦点环；最新构建已验证。
- `[?]` 仍需覆盖全部交互元素逐个点击检查，尤其是菜单项、滑块和模型浮层内部控件。
- 约束：不要用全局 `outline: none` 消除键盘焦点环。

#### 7. 左下角“设置 + 更新”按钮

- `[x]` 左侧为齿轮“设置”入口，右侧为圆形下载更新按钮，无账号/登录入口。
- `[x]` 深浅两套主题颜色已对齐并真机验证：
  - 浅色：设置文字 `rgb(133,135,140)`、图标 `rgb(74,75,80)`、更新按钮 `rgb(91,99,217)`。
  - 深色：设置文字 `rgb(114,114,117)`、图标 `rgb(163,163,165)`、更新按钮 `rgb(96,106,204)`。
- 关键文件：`gui/src/features/shell/Sidebar.tsx`、`gui/src/styles.css`。

#### 8. 历史聊天列表“双倍显示”

- `[x]` `workspaceGroupsForSidebar` 的 `groups + extras` 重复追加 bug 已删除。
- `[x]` 置顶会话不再进入项目树；项目树中的会话会被 `ungroupedRecentSessions` 从“最近”排除。
- `[x]` 已补单测：orphan workspace 只出现一次；同一 session 在置顶/项目/最近合计只出现一次。
- `[?]` 隔离 profile 没有真实会话，仍需在真实会话列表上逐 session id 做一次 UI 计数。
- 关键文件：`gui/src/domain/sidebar.ts`、`gui/src/domain/sidebar.test.ts`、`gui/src/features/shell/Sidebar.tsx`。

#### 9. 聊天页顶部内容、顺序与摘要

- `[?]` 有会话才显示 52px 头部、标题下拉、更多、分享、摘要的基本结构已对齐源码。
- `[x]` 摘要弹层尺寸/圆角/定位/100ms 过渡已用真实渲染 DOM 验证。
- `[?]` 真实会话下仍欠并排截图：标题图标/字号/间距、更多/分享/摘要顺序和 tooltip、摘要行内容、1200ms 复制成功态、头部与面板按钮相对位置。

### 其他功能/交互差异

#### 10. Help → 故障排除与 doctor 结果共享

- `[?]` `doctorResult`、`doctorRunning`、`doctorError` 已提升到 `appStore`，由 `runDoctor()` 统一写入。
- `[?]` Help → 故障排除会打开 Models 并运行 doctor；Models/Connections 页面直接读取共享结果。
- `[?]` 端到端仍需验证：菜单点击后完整 summary + checks 出现在页面，失败时错误状态保留。
- 关键文件：`gui/src/features/app/actions/settingsActions.ts`、`gui/src/features/app/actions/chromeActions.ts`、`gui/src/features/pages/AgentPanes.tsx`。

#### 11. 聊天斜杠命令 `/doctor`

- `[?]` `/doctor` 已改用共享 `runDoctor()`，不再只是截断 Toast；页面状态可同步读取结果。
- `[?]` 仍需在真实聊天输入框中验证命令触发、结果展示和失败消息。

#### 12. 全局快捷键

- `[?]` `useGlobalShortcuts` 已改为 `window.addEventListener("keydown", onKeyDown, true)` capture 阶段。
- `[?]` xterm 聚焦时新建会话、搜索、面板、改键快捷键，以及 Ctrl+C/V/L 不被破坏，仍需真机终端回归。
- 关键文件：`gui/src/features/shell/useGlobalShortcuts.ts`。

#### 13. 弹层关闭动画

- `[x]` `usePresence` 已支持非零关闭停留、`closing` 状态和 Reduce Motion 直切。
- `[x]` 主要弹层已显式接入 100–200ms：Modal、Toast、Command Palette、TitleBar、Sidebar、Chat 菜单、Agent/Transcript/Library/Plugins/Automation、ComposerModelFlyout。
- `[?]` 仍需逐项真机确认关闭淡出、快速重开不跳帧，以及是否有遗漏的原生/简单 `IsVisible` 弹层。
- 关键文件：`gui/src/components/Presence.tsx`。

#### 14. 命令面板关键词高亮

- `[x]` 已使用共享 `HighlightText`，重复匹配会分段高亮。
- `[?]` 仍需真机验证标题、路径、正文多次命中及特殊字符输入。
- 关键文件：`gui/src/features/shell/CommandPalette.tsx`、`gui/src/components/HighlightText.tsx`。

#### 15. 浏览器地址建议高亮

- `[x]` 建议项主文本与详情路径均已使用 `HighlightText`。
- `[?]` 仍需真机验证输入部分地址/标题时的高亮与选中态。
- 关键文件：`gui/src/features/shell/RightPanel.tsx`。

#### 16. 设置内 Plugins 面板

- `[x]` 标题右侧“打开插件目录”和“添加”按钮、内容区 tabs + 搜索框已按 Avalonia 排布，并在最新构建验证。
- `[?]` “添加”目前仍直接选择目录并执行安装，未实现 Avalonia 顶部下拉菜单的完整导入语义；需确认是否要补下拉或明确保留直接安装。
- `[ ]` 插件压缩包安装契约仍依赖 Core；GUI 只展示 Core 返回的错误，不伪造成功。
- 关键文件：`gui/src/features/pages/SettingsIntegrationPanes.tsx`、`gui/src/features/shell/SettingsShell.tsx`。

#### 17. 设置壳层额外入口

- `[x]` 左侧关闭 X 与底部“返回”已删除，仅保留右侧一个关闭 X。
- `[?]` Avalonia 原 XAML 没有关闭 X；当前保留一个明确关闭入口属于可操作性取舍，若严格像素 parity 需再确认是否移除。
- 关键文件：`gui/src/features/shell/SettingsShell.tsx`。

#### 18. 终端字体实时更新

- `[?]` `Terminal.tsx` 已在 `codeFontIndex` / `codeFontSize` / `codeFontWeightIndex` 变化时更新 xterm options 并 `fit()`。
- `[?]` 仍需真机验证已有终端不丢输出、列行数重算、滚动位置保留及重启后持久化。
- 关键文件：`gui/src/components/Terminal.tsx`。

#### 19. 插件安装契约（Core 依赖）

- `[ ]` 目录、zip/tar 安装的 Core 契约需在 Core 会话确认；本轮不改 `crates/`。
- 验收：GUI 入口状态与 Core 返回值一致，失败原样展示。

#### 20. 其他平台/CEF 联动回归

- `[ ]` 真实 GitHub / 插件市场 CRUD 自动化 E2E。
- `[ ]` CEF 156 的 back/forward 规避逻辑升级回归。
- `[ ]` 设置页/弹窗/确认框覆盖聊天页时，CEF 子 WebView 隐藏与恢复 bounds。
- `[ ]` 右栏/底栏拖动期间 CEF 隐藏，不能出现原生浏览器层闪过度或压住菜单。
- `[ ]` 多窗口、托盘、关闭隐藏、彻底退出、开机启动、通知、外部应用打开。
- `[ ]` 最大化/全屏还原、多 DPI、Reduce Motion 全链路。

---

## 十、基线同样存在或不属于本轮

- `[-]` `showContextUsage` 开关：Avalonia 与 Tauri 都存在“保存开关但摘要主要看 UsageText”的接线疑点；如要修，应同时明确目标行为。
- `[-]` 置顶/项目/最近：Tauri 已按用户“只显示一个”的目标完成去重；这与 Avalonia 旧结构不完全相同，属于有意修正。
- `[-]` 终端字重：Avalonia 基线没有清晰赋值路径；Tauri 已补终端 options 更新，以用户可见效果为准。
- `[-]` 账号/登录/注册/OAuth/设备配对：Avalonia 原本没有，本迁移不新增。
- `[-]` 旧 Avalonia 的 C# 类名、MVVM 结构不需要逐类照搬；以状态文件、Core 契约和用户可见行为为准。

---

## 十一、剩余实施顺序

1. **P0：真实会话端到端** —— 用有 provider 的 profile 建会话，回归聊天头部/摘要、历史树逐 session id 去重。
2. **P0：窗口与终端边界** —— 最大化/全屏还原、8 方向多 DPI 缩放、终端聚焦快捷键、终端字体实时更新。
3. **P1：动画补齐验证** —— 面板动画中途反向/回弹/关闭所有 tab 后重开、Reduce Motion 全链路。
4. **P1：设置与交互细节** —— Plugins “添加”下拉语义确认、CEF 子 WebView 遮挡/恢复。
5. **P2：平台集成** —— 多窗口、托盘、通知、启动/退出、外部应用、真实市场 CRUD。

---

## 十二、每次修复后的验证清单

- [x] `cd gui && npm test -- --run`
- [x] `cd gui && npm run build`
- [x] Tauri debug 无 bundle 构建
- [x] 真实窗口验证 4 边 4 角缩放
- [ ] 最大化/全屏还原与多 DPI
- [x] 右栏/底栏按钮开合、拖动展开、拖动关闭、内容恢复
- [ ] 关闭所有 tab 后重新展开
- [ ] 面板动画中途反向/回弹与 CEF 遮挡
- [x] 模型/思考强度点击、拖动、颜色/位移、页面切换
- [ ] Reduce Motion 与快速中断
- [x] 鼠标点击无蓝框，Tab 仍可见焦点
- [x] 设置深浅主题即时切换与左下角配色
- [ ] 真实会话下聊天头部与摘要
- [ ] 真实会话下置顶/项目/最近逐 session id 只出现一次
- [ ] 终端聚焦时全局快捷键与终端字体实时更新
- [x] 设置 Plugins 布局与设置壳层去除重复入口
- [ ] Plugins 下拉语义/压缩包契约
- [ ] 设置各页逐页深/浅主题截图回归

---

## 十三、注意事项

- 不要因为旧台账写了“通过”就跳过最新构建实测。
- 不要把 `worktree` 里已有的 Core/协议/SDK/TUI/文档改动回滚。
- 不要为了消除蓝框全局禁用 `outline`，会破坏键盘可访问性。
- 不要在未确认目标前移除最后一个设置关闭入口。
- 不要添加登录、账号、OAuth 或设备配对界面。
- 不要杀用户已打开的 GUI 进程；隔离验证只停本轮自己启动的实例。
- 源码已修但未列入“真机通过”的项目，统一保持 `[?]`，不要写成全部完成。
