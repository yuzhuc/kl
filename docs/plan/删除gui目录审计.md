# 删除 `gui/`（C# Avalonia）前深度对比审计

## 结论
Tauri（`gui`）功能面已完整覆盖 C#（`gui/Kl.Gui`），且**整条构建/打包流水线早已改为 Tauri**、不依赖任何 C#。可以删 `gui/`。删完需一并清理下面 §3 的几处引用，否则仓库留悬空引用。

## 一、功能面对齐（逐一对应，安全）
- **设置分页**：C# `SettingsPane` 23 项 == Tauri `SETTINGS_PANE_DEFS` 23 项，无缺无多。
- **主页面**：C# `AppSection`（Chat/Library/Plugins/Automation/Projects/CodeReview，Settings 走 overlay）== Tauri `page`（`chat/library/review/plugins/projects/automation` + `settingsOpen`）。C# 的 CodeReview == Tauri `"review"`。
- **枚举/子系统对应**：
  - `AutomationFilter`(All/Active/Ended) == Tauri `AutomationPage` 的 `filter: "all"|"active"|"ended"`
  - `AttentionKind`(TurnCompleted/Approval/Question/Automation) == Tauri `domain/attention.ts`
  - `ChatItemKind`(User/Assistant/Reasoning/Tool/ToolGroup/Error) == Tauri transcript 渲染
  - 插件市场目录（20 节 × 6）：Tauri `domain/pluginMarketplace.ts`（217 行）自带，不依赖 C#
- **服务/命令**（`src-tauri/src/lib.rs`）：TTS、autostart、browser、terminal、attention、automation、files、audit、git、import、usage、tray/单实例、无边框缩放 —— C# 各 Service 都有对应。

## 二、构建/打包已全 Tauri（删 `gui/` 不破坏构建）
- `scripts/package.py --gui` = 构建 **Tauri** GUI（`from tauri_gui import build_tauri_gui`，产物 `kl-gui-tauri`），无 C#/dotnet/kl.sln。
- `scripts/tauri_gui.py`：`GUI_DIR = gui`、`npm run tauri build`，**零** C# 引用（已 grep 确认无 `Kl.Gui`/`SdkBridge`/`dotnet`/`.sln`）。
- CI（`ci.yml`/`release.yml`）：不 build C#、不调 C# i18n 脚本。

## 三、删 `gui/` 后必须一并清理（否则留悬空引用）
1. **`gui/`** 整目录（`Kl.Gui`、`Kl.Gui.Tests`、`Kl.Gui.HeadlessTests`、`Kl.SdkBridge`）。
2. **`kl.sln`**（根）：引用上面 4 个 C# 工程，删 `gui/` 后即悬空 → 直接删（构建不用它，cargo + `tauri_gui.py` 已接管）。
3. **C# 专用 i18n 脚本**：`scripts/i18n_extract.py`、`scripts/i18n_cs.py`、`scripts/check_i18n.py`（都 target `gui/Kl.Gui` 的 XAML/C#，CI 不调用）→ 删；`scripts/README.md` 里对应 3 行说明一并删。
4. **文档措辞**（不阻塞，顺手改）：
   - `docs/architecture/overview.md:245`：「legacy `gui/Kl.SdkBridge` … for reference」→ 标注已移除。
   - `sdk/README.md:5`：「The legacy `gui/Kl.SdkBridge` also …」→ 同上。
   - `docs/adr/0001-rust-core-csharp-cli.md`：历史 ADR，可原样保留（决策记录）。
   - `plan/gui方案.md` / `plan/KL项目.md`：历史规划，可留作记录。

## 四、我没验证 / 风险
- 未逐行 diff 每个 `MainWindowViewModel.*` 局部类（Chat/Review/Providers/RemoteCore/…）的行为细节，只核对了**功能面/枚举/分页/页面/子系统**这一层；个别交互微差异可能仍在（前几轮已修掉一批）。
- 没跑 C# 测试（`Kl.Gui.Tests`/`HeadlessTests`）—— 它们随 `gui/` 一起删，删前无需再跑。
- 删除在 git 里可逆；建议**先 commit 当前状态再动手删**。

## 五、第二轮深度对比（动画/交互逐条，删除前完成）
C# 全仓 593 处动画/过渡标记逐条核对，**全部已在 Tauri 有对应实现且参数一致，无缺失**：

| C# 行为 | C# 参数 | Tauri 实现 |
|---|---|---|
| 右栏/侧栏显示隐藏/拖拽吸附 | 320ms CubicEaseOut（`Tween.RunAsync`） | `usePaneLayout` rAF tween（PANEL=320 / SIDEBAR=200ms） |
| 侧栏分组折叠高度 | 160ms | `SidebarSection.tsx`（`MOTION.sidebarSectionMs=160`） |
| Composer 模型卡高度 | 320ms spline(0.19,1,0.22,1) | `.composer-choice-card`（同曲线） |
| 模型/effort 页滑入 | opacity 200ms + Y 320ms delay 16/40ms | `.composer-choice-page.models`、`.effort-*`（同参数） |
| 思考旋钮按压放大 32/28 | SpringEasing(420,38) | `ComposerModelFlyout` `useSpringNumber(32/28)` + `springProgress` |
| Toast | 150ms CubicEaseOut | `.toast` 150ms + `toast-in` |
| Ruler 刻度 hover | 110ms cubic-out / 边框 120ms | `.ruler-tick`/`.ruler-preview`（同参数） |
| 菜单/弹窗/遮罩 | 100ms | `.menu-pop`/`.modal`/`.palette-*` 100ms |
| 设置 toggle 开关 | 250ms cubic-bezier(0.65,0,0.35,1) | `.toggle-switch/.toggle-thumb`（完全一致） |
| 模型行 hover | 75ms | `.composer-model-row` 75ms |
| 全局动效开关（ReduceMotion） | `SetMotionTransitions` 存/恢复 Transitions | `domain/motion.ts` MotionMode(system/on/off) + `effectiveDuration` |
| 85 处 `:pointerover` 瞬变（C# 本身无过渡） | — | Tauri `:hover` 同样瞬变，行为一致 |

C# 的 15 条 `Controls.axaml` transition、`MainWindow.axaml` 11 条、`MainOverlaysView.axaml` 10 条逐条对上（时长/缓动一致）。

## 六、删除执行记录
- 已删：`gui/` 全目录、根 `kl.sln`、`scripts/i18n_extract.py`、`scripts/i18n_cs.py`、`scripts/check_i18n.py`。
- 已清理引用：`scripts/README.md` 的 Legacy GUI helpers 节、`docs/README.md` 的 `gui/README.md` 行、`docs/architecture/overview.md` 与 `sdk/README.md` 的 SdkBridge 措辞、`docs/adr/0010` 测试命令、`docs/gui/tauri-parity.md` 顶部补删除说明。
- 保留（历史/非悬空）：`docs/adr/0001`（决策记录）、`.gui-ref/`（审计截图材料，用户可自行删）、`plan/*.md` 中的 C# 提及（历史规划）、`docs/deployment.md` 及 docs-site 的 `gui\kl.exe` 是**发布包内路径**，不是 C# 源码树。
- 验证：`gui` 侧 `npm run build` + `npm test` 通过后才算完成。
