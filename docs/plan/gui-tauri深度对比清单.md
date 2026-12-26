# gui 深度对比清单（Avalonia `gui/Kl.Gui` → `gui`）

> 用途：逐项核对，驱动「完全一样」收敛。✅=源码已对齐；⚠️=数值/结构有差异；🔶=需双端并排实机确认（无法无头验证）。
> 基线：Avalonia `MainWindow.axaml` / `MainWindow.*.cs` / `Services/ThreePaneLayout.cs` / `Styles/*`。
> 约束：不新增登录/账号；不动 `crates/`、`sdk/`；不 reset/clean 脏工作区；不杀用户已开 GUI。

## 0. 结论速览
布局数学、动效 token、内容区 padding/max-width、面板停靠结构在源码层面已对齐。剩余差异集中在
**细粒度视觉/动画时序 + CEF 原生子 WebView 的遮挡与 bounds 恢复**，必须双端并排截图才能定稿。
下面每项给 Avalonia 值 → Tauri 值，方便直接判断。

## 0.1 本轮已改（`能改全改`，build + 194 测试通过）
- ✅ Plugins「添加」按钮改成 Avalonia 同款 4 项下拉（创建插件 / 添加插件市场 / 上传插件压缩包 / 添加自定义 MCP 服务器）；
  上传由「选目录」改回 Avalonia 的「选压缩包文件」，`SettingsIntegrationPanes.tsx` + 复用 `FloatingMenu`/`contextMenuPoint`。
- ✅ 设置外壳移除右侧关闭 X（Avalonia 设置页面无 X），Esc 仍关闭（`useGlobalShortcuts` 已有）。
- ✅ 模型/强度浮层宽 `300→254`，对齐 Avalonia `ReasoningFlyoutCard MinWidth=254`。
- 复核确认无需改（源码已对齐 Avalonia）：焦点蓝框(pointer 模态 `outline/box-shadow:none !important` + Tab 才出 2px 焦点环)、
  聊天头显隐(`IsChatPage && Messages.Count>0` ↔ `msgs.length>0`)、右下面板停靠几何与 320ms tween、模型/强度页切换滑入动画。

## 1. 窗口 / 标题栏
- ✅ 标题栏高度 36px（Avalonia `ExtendClientAreaTitleBarHeightHint=36` ↔ Tauri `.titlebar{height:36px}`）。
- ✅ 无边框自绘标题栏（`decorations:false` ↔ `WindowDecorations=BorderOnly`）。
- ⚠️ 默认窗口：Avalonia `Width=1280 Height=800`；Tauri 按屏 DPI 计算，基准 `1280x820`（`startup_window_size`）。若要对齐默认 800，需改 `lib.rs` 基准高度。
- 🔶 最小尺寸 Avalonia `MinWidth=960 MinHeight=640` ↔ Tauri `MIN_WINDOW_*`，需实机核对数值。

## 2. 三栏布局数学（侧栏 / 内容 / 右下面板）
- ✅ 侧栏 238px，min 238 / max 468；gutter = 3(边距)+12(splitter)+352(chat 最小) = 367；面板 min 320 / max 600；右默认 462、底默认 260。
  Avalonia `ThreePaneLayout.cs` ↔ Tauri `domain/layout.ts` 常量逐一对齐。
- ✅ 右下面板停靠：Avalonia `ApplyTerminalPosition` 把 `TerminalPanelBorder` 移到 列2(右)/行3(底)，splitter 到 列1(右)/行2(底)；
  Tauri `.chat-page[data-dock=right]` 双列 + `.right-dock` 列2跨5行 / `.bottom-dock` 列1行4，结构等价。
- ✅ 开合动画 320ms（Avalonia `PanelAnimationDurationMilliseconds=320` ↔ `PANEL_ANIMATION_MS=320`，cubic-ease-out）。
- ✅ 拖动=1:1 跟手；越阈才开合；松手 tween 吸附；切停靠位置时 snap（不 tween）。两端逻辑一致。
- 🔶 「切换侧面面板 位置不同」需实机：把 右↔底 停靠各开/关各拖一次，逐帧对比 splitter 与面板边缘的 x/y。重点看
  右侧 `PaneSplitter` 的 `right: renderedPanelExtent + 3` 是否始终贴住面板左缘；以及面板 CEF 视图 bounds 是否跟到最终位置。

## 3. 右侧/底部面板「展开无内容」
- ✅ 拖出开合会 `setRightPanelOpen(true)` → 0 tab 时 `openBrowserTab()`→`addRightTab` 同时置 `rightOpen=true`+`activeRightTabId`，
  面板渲染「打开/终端」home 卡。逻辑已闭环。
- 🔶 「拖开无内容、点按钮才有」的根因最可能是 **CEF 原生子 WebView 在动画期间被 block、结束时 bounds 未同步到最终面板位置**（`useBrowserSurface` 靠 ResizeObserver 复算）。
  需实机：开一个有 URL 的 tab → 关面板 → 从右缘拖开，看 CEF 是否贴到面板内并显示页面。
- 🔶 关闭所有 tab 后再拖开/点开的重开路径，需实机回归。

## 4. 聊天页「上面的内容」（会话头 52px）
- ✅ 结构对齐：左 `[folder][标题][chevD]`（点开 title menu：重命名/压缩/导出/删除）；
  右 `[⋮ more][share][sliders 摘要]`（各 28px、gap 7px），仅在有会话时显示。
- ✅ 摘要弹层 232px 宽、12 圆角、`top: calc(100%+4px)`、opacity 100ms——两端一致。
- ⚠️ 头 52px 高度一致，但 Avalonia `ShowConversationHeader` 与 `HasConversation` 两个条件（头 vs 按钮）需确认 Tauri 是否用同一 `msgs.length>0` 判定，避免出现「有标题无按钮」错位。
- 🔶 实机核对：图标尺寸/间距、more/share/摘要顺序与 tooltip、摘要行内容、复制成功 1200ms 态、头部与面板切换钮的相对位置。

## 5. 模型 / 思考强度浮层（composer chip + flyout）
- ✅ effort 页：`[强度文字(居中,跟随色)]` + `[模型名 ›]`（居中）+ 230px 滑轨；模型页=模型列表。
- ✅ 页切换=滑入（transform 320ms `0.19/1/0.22/1` + opacity 200ms `0.23/1/0.32/1`），与 Avalonia `TranslateTransform Y 0.32s + Opacity 0.2s` 对齐。
- ✅ 强度文字跟随色：`fillEnd = blendHex(accent,purple,pow(frac,0.8))` 实时套到标题/chip；滑轨 fill/thumb 260/220ms；sheen；thumb 弹性放大。
- ✅ 浮层宽度已改 `300→254`（对齐 Avalonia `MinWidth=254`）。
- 🔶 快速连点中途反向、Reduce Motion 直切，需实机确认无跳帧。

## 6. 焦点 / 蓝色包边
- ✅ 指针(modality)清除 outline/box-shadow；Tab 键盘保留 2px 主题焦点环（`html[data-input-modality]` 门控）。
- 🔶 「点击后蓝色包边」若仍出现，多半是**某个具体控件**未走 `.composer`/按钮的统一 outline 规则。实机逐个点：菜单项、滑块、模型浮层内部控件、面板 tab、摘要钮。全局禁 outline 不可取（会毁键盘可达性）。

## 7. 首页（空态 hero）
- ✅ 48px 云+提示双图标、标题 29px semibold、建议 `MaxWidth=620`、建议 chip、连接失败提示。两端对齐。
- 🔶 建议区行数/换行、work 模式工作区名虚线下划线可点切换——实机核对。

## 8. 正文 / 工具卡 / 审批 / 用量
- ✅ `.chat-scroll padding:12px 23px 16px 26px` ↔ Avalonia `TranscriptScroller Padding=26,12,23,16`；`.msgs max-width:713` ↔ `TranscriptItems MaxWidth=713`。
- ✅ 历史骨架 shimmer、顶部 32px 滚动阴影、jump-bottom、左侧 ruler（tick+预览卡 120ms opacity）、工具行/展开面板、审批卡、用量。
- 🔶 ruler 波形宽度/色阶、工具卡展开高度 260、diff 标记——实机逐条比。

## 9. 设置（23 分页 + 外壳）
- ✅ 23 分页均有真实数据源/操作；搜索覆盖标题/说明/关键词；深浅主题即时切换；只保留右侧一个关闭 X。
- ✅ 已移除设置外壳右侧关闭 X（对齐 Avalonia；Esc 仍可关闭）。
- ✅ Plugins「添加」已补 4 项下拉（创建/市场/上传 zip/加 MCP），上传走文件选择（对齐 Avalonia）。
- 🔶 设置各页逐页 深/浅 截图回归；设置打开时 CEF 子 WebView 隐藏与 bounds 恢复。

## 10. 其它面板 / 弹层动画
- ✅ `usePresence`：非零关闭停留、`closing` 态、Reduce Motion 直切；菜单 100ms 淡出；Toast 150ms 上移+8px。
- 🔶 面板动画中途反向不跳帧、未过阈回弹、关闭所有 tab 重开、快速重开不跳帧——录屏逐帧。

## 11. 平台 / CEF / 桌面集成（外部集成，本机自动化不覆盖）
- 🔶 真实 GitHub/插件市场 CRUD；插件压缩包由 Core 解包（GUI 不伪造成功）；CEF156 back/forward；多窗口/托盘/关闭隐藏/彻底退出/开机启动/通知/外部应用/VS Code；最大化/全屏还原；100%↔200% DPI；终端聚焦快捷键与字体实时更新。

## 12. 建议执行顺序（驱动「完全一样」）
1. 实机并排（同窗口尺寸/同停靠态）截图 2/3/4/5/6/10 各态 → 定 `⚠️` 项最终值（尤其浮层 300vs254、窗口 820vs800、是否移除设置 X、是否补 Plugins 下拉）。
2. 专测 CEF bounds/遮挡（3/9/11）。
3. 逐帧验动画反向/回弹/Reduce Motion（10）。
4. 平台集成（11）单独验。

> 我刻意**没有盲改**数值型 UI：这些都要实机截图才能定「更对」，乱改只会更糟。定稿前以上表为准。
