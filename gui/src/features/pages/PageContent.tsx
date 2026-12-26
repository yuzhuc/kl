import { startTransition, useEffect, useMemo, useState, type ReactNode } from "react";
import Icon from "../../components/Icon";
import ToggleSwitch from "../../components/ToggleSwitch";
import ProvidersPane from "./ProvidersPane";
import ConnectionsPane from "./ConnectionsPane";
import { ConfigPane, GeneralAgentCard, MemoryPane, ModelsPane, PersonalizationPane } from "./AgentPanes";
import {
  autostartSet, fileReadOptional, gitStatus, hookList, importApply, importScan, openExternal,
  type GitEntry, type ImportCandidate,
} from "../../core";
import {
  ACCENT_COLORS, ACCENT_COLOR_LABELS, CODE_FONTS, CODE_FONT_LABELS, FONT_WEIGHTS, FONT_WEIGHT_LABELS,
  UI_FONTS, UI_FONT_LABELS,
} from "../../domain/appearance";
import { isValidBranchPrefix } from "../../domain/worktree";
import { EFFORTS, PANE_ZH } from "../../lib/model";
import { asArray, asRecord } from "../../lib/parse";
import { SHORTCUT_DEFINITIONS, shortcutGesture } from "../../lib/hotkeys";
import { resolveLanguage, t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import { setPermissionMode } from "../app/actions/chatActions";
import { blockRemoteLocalPath, ensureCoreWritable } from "../app/actions/coreActions";
import { setTerminalPosition } from "../app/actions/rightPanelActions";
import { archiveSession, openAgentsEditor, openSession, openSessionDeleteDialog, openWorkspaceDialog } from "../app/actions/sessionActions";
import {
  loadModels, loadPlugins, openConfiguredPath, setTerminalShell,
} from "../app/actions/settingsActions";
import {
  AuditPane, CodeReviewPane, EnvironmentsPane, StoragePane, UsagePane, WorktreesPane,
} from "./SettingsPanes";
import { CloudPcPane, PasswordsPane, PluginsSettingsPane } from "./SettingsIntegrationPanes";

function Card({ children }: { children: ReactNode }) {
  return <div className="set-card">{children}</div>;
}

function Row({ title, sub, children }: { title: string; sub?: string; children?: ReactNode }) {
  return (
    <div className="set-line">
      <div className="grow"><div className="ttl">{title}</div>{sub ? <div className="sub">{sub}</div> : null}</div>
      {children}
    </div>
  );
}

function Seg<T extends string>({ value, options, onChange }: {
  value: T;
  options: Array<[T, string, { disabled?: boolean; title?: string }?]>;
  onChange: (value: T) => void;
}) {
  return (
    <div className="seg">
      {options.map(([id, label, meta]) => (
        <button
          key={id}
          className={value === id ? "on" : ""}
          disabled={meta?.disabled}
          title={meta?.title}
          onClick={() => onChange(id)}
        >{label}</button>
      ))}
    </div>
  );
}


export default function PageContent() {
  const state = useAppStore();
  const {
    pane, lang, home, klHome, workspace, mode, connected, sessions, activeSession, ephemeralSessionId,
    permissionMode, effort, modelChoice, endpoint, languagePreference,
    sendShortcut, followUpMode, closeWindowAction, fileOpenTarget, launchAtLogin, autoArchiveDays,
    turnNotifications, approvalNotifications, questionNotifications, automationNotifications,
    notificationSound, showContextUsage, numberShortcuts, terminalShell, terminalPosition,
    showTerminalPanelControl, compressHistory, reduceMotion, themeMode, effectiveTheme,
    separateThemeSettings, accentColor, lightAccentColor, darkAccentColor, contrast, lightContrast,
    darkContrast, translucentSidebar, usePointerCursor, diffMarkerMode, fontSize, codeFontSize,
    uiFontIndex, contentFontIndex, codeFontIndex, uiFontWeightIndex, contentFontWeightIndex,
    codeFontWeightIndex, shortcutBindings, shortcutCapture, shortcutCaptureStatus,
    remoteCoreEndpoint, remoteCoreTlsFingerprint, coreReadOnly, qualityMode, agentPreset,
    worktreeRoot, worktreeFetchBeforeCreate, worktreeConfirmDelete, gitBranchPrefix, patch, showToast,
  } = state;
  const T = (zh: string) => t(zh, lang);
  const activeWorkspace = workspace || home;

  const [imports, setImports] = useState<ImportCandidate[]>([]);
  const [hooks, setHooks] = useState("");
  const [hooksStatus, setHooksStatus] = useState(() => T("打开此页时读取 hooks.toml。"));
  const [gitInfo, setGitInfo] = useState<{ branch: string; entries: GitEntry[] } | null>(null);
  const [gitFailed, setGitFailed] = useState(false);
  const [shortcutSearch, setShortcutSearch] = useState("");
  const [importSelected, setImportSelected] = useState<Record<string, boolean>>({});
  const [importStatus, setImportStatus] = useState("");
  const [appearanceAdvanced, setAppearanceAdvanced] = useState(false);
  const [launchAtLoginStatus, setLaunchAtLoginStatus] = useState("");

  const remoteCore = Boolean(remoteCoreEndpoint.trim());

  useEffect(() => {
    if (!connected) return;
    if (["Models", "Providers", "Passwords"].includes(pane)) void loadModels();
    if (pane === "Plugins") void loadPlugins(activeWorkspace);
    if (pane === "Git") {
      if (remoteCore) {
        setGitInfo(null);
        setGitFailed(false);
      } else {
        setGitFailed(false);
        void gitStatus(activeWorkspace)
          .then((info) => { startTransition(() => setGitInfo(info)); setGitFailed(false); })
          .catch(() => { setGitInfo(null); setGitFailed(true); });
      }
    }
    if (pane === "Import") {
      void importScan(home || ".").then((rows) => {
        setImports(rows);
        setImportSelected({});
        setImportStatus(rows.length === 0 ? T("没有找到可导入项。") : t("找到 {0} 个可导入项。", lang, [rows.length]));
      }).catch((error) => setImportStatus(t("扫描失败：{0}", lang, [String(error)])));
    }
    if (pane === "Hooks") {
      const hooksPath = klHome ? `${klHome.replace(/[\\/]+$/, "")}/hooks.toml` : "";
      if (hooksPath) {
        void fileReadOptional(hooksPath).then((content) => {
          if (content === null) {
            setHooksStatus(t("未找到 hooks.toml（{0}）", lang, [hooksPath]));
          } else {
            const lines = content.split(/\r?\n/).filter((line) => line.trim()).length;
            setHooksStatus(t("已配置 {0} 行钩子；修改后重启 KL Core 生效。", lang, [lines]));
          }
        }).catch((error) => setHooksStatus(t("无法读取 hooks.toml：{0}", lang, [String(error)])));
      }
      void hookList().then((result) => {
        const rows = asArray(asRecord(result), "hooks");
        setHooks(rows.length ? JSON.stringify(rows, null, 2) : "");
      }).catch((error) => setHooks(String(error)));
    }  }, [pane, connected, activeWorkspace, home, activeSession, ephemeralSessionId, remoteCore]); // eslint-disable-line react-hooks/exhaustive-deps

  const filteredShortcuts = useMemo(() => {
    const query = shortcutSearch.trim().toLowerCase();
    return SHORTCUT_DEFINITIONS.filter((definition) => {
      if (!query) return true;
      const title = lang === "en" ? definition.en : definition.zh;
      const description = lang === "en" ? definition.descriptionEn : definition.descriptionZh;
      const gesture = shortcutGesture(definition.id, shortcutBindings);
      return `${title} ${description} ${gesture}`.toLowerCase().includes(query);
    });
  }, [shortcutSearch, lang, shortcutBindings]);

  const branchPrefixValid = isValidBranchPrefix(gitBranchPrefix);

  const setBool = (key: "approvalNotifications" | "questionNotifications" | "automationNotifications" | "notificationSound" | "showContextUsage" | "numberShortcuts" | "compressHistory" | "translucentSidebar" | "usePointerCursor" | "showTerminalPanelControl" | "separateThemeSettings", value: boolean) => {
    patch({ [key]: value } as never);
  };

  if (pane === "Appearance") {
    const activeAccent = separateThemeSettings
      ? (effectiveTheme === "light" ? lightAccentColor : darkAccentColor)
      : accentColor;
    const activeContrast = separateThemeSettings
      ? (effectiveTheme === "light" ? lightContrast : darkContrast)
      : contrast;
    const setActiveAccent = (value: string) => {
      if (!separateThemeSettings) patch({ accentColor: value });
      else if (effectiveTheme === "light") patch({ lightAccentColor: value });
      else patch({ darkAccentColor: value });
    };
    const setActiveContrast = (value: number) => {
      if (!separateThemeSettings) patch({ contrast: value });
      else if (effectiveTheme === "light") patch({ lightContrast: value });
      else patch({ darkContrast: value });
    };
    const backgroundHex = effectiveTheme === "light" ? "#F7F7F8" : "#0F0F11";
    const foregroundHex = effectiveTheme === "light" ? "#1B1C1E" : "#E3E4E6";
    const resetAppearance = () => {
      patch({
        themeMode: "dark",
        accentColor: "#4D9FFF",
        lightAccentColor: "#3566F0",
        darkAccentColor: "#4D9FFF",
        contrast: 50,
        lightContrast: 50,
        darkContrast: 50,
        separateThemeSettings: false,
        uiFontIndex: 0,
        contentFontIndex: 0,
        codeFontIndex: 0,
        uiFontWeightIndex: 0,
        contentFontWeightIndex: 0,
        codeFontWeightIndex: 0,
        fontSize: 14,
        codeFontSize: 12,
        translucentSidebar: false,
        usePointerCursor: false,
        diffMarkerMode: "color",
        reduceMotion: "system",
      });
      showToast(T("已恢复默认外观设置。"));
    };
    const themeChoices: Array<["system" | "light" | "dark", string]> = [
      ["system", T("跟随系统")], ["light", T("浅色")], ["dark", T("深色")],
    ];
    const weightOptions = FONT_WEIGHTS.map((weight, index) => [
      String(index), T(FONT_WEIGHT_LABELS[index] ?? String(weight)),
    ] as [string, string]);
    return (
      <>
        <div className="settings-section-title">{T("视觉风格")}</div>
        <Card>
          <Row title={T("模式")}>
            <div className="settings-mode-grid">
              {themeChoices.map(([value, label]) => (
                <button
                  key={value}
                  type="button"
                  data-mode={value}
                  className={"settings-mode-card" + (themeMode === value ? " active" : "")}
                  title={label}
                  aria-label={label}
                  aria-pressed={themeMode === value}
                  onClick={() => patch({ themeMode: value })}
                >
                  <span className="mode-preview-sidebar"><i /><i /><i /></span>
                  <span className={"mode-preview-content" + (value === "light" ? " light" : "")}>
                    <i className="accent" /><i /><i /><i className="accent" />
                  </span>
                </button>
              ))}
            </div>
          </Row>
          <Row title={T("强调色")}>
            <div className="accent-row">
              <select
                className="text-input accent-select"
                aria-label={T("强调色")}
                value={activeAccent}
                onChange={(event) => setActiveAccent(event.target.value)}
              >
                {ACCENT_COLORS.map((color, index) => (
                  <option key={color} value={color}>{T(ACCENT_COLOR_LABELS[index] ?? color)}</option>
                ))}
              </select>
              <span className="accent-hex"><i style={{ background: activeAccent }} />{activeAccent.toUpperCase()}</span>
            </div>
          </Row>
          <Row title={T("背景")}>
            <span className="accent-hex"><i style={{ background: backgroundHex }} />{backgroundHex}</span>
          </Row>
          <Row title={T("前景")}>
            <span className="accent-hex"><i style={{ background: foregroundHex }} />{foregroundHex}</span>
          </Row>
          <Row title={T("字体")}>
            <select className="text-input" value={uiFontIndex} onChange={(event) => patch({ uiFontIndex: Number(event.target.value) })}>
              {UI_FONTS.map((font, index) => <option key={font} value={index}>{T(UI_FONT_LABELS[index] ?? font)}</option>)}
            </select>
          </Row>
        </Card>

        <div className="appearance-advanced-head">
          <button className="subtle-link" onClick={() => setAppearanceAdvanced((open) => !open)} aria-expanded={appearanceAdvanced}>
            <Icon name={appearanceAdvanced ? "chevD" : "chevR"} size={11} /><span>{T("高级")}</span>
          </button>
          <button className="subtle-link" title={T("将所有外观设置恢复为默认值")} onClick={resetAppearance}>{T("重置为默认设置")}</button>
        </div>

        {appearanceAdvanced && (
          <div className="appearance-advanced">
            <Card>
              <Row title={T("界面字号")} sub={T("调整 KL 聊天内容的字号")}>
                <div className="toolbar">
                  <input className="text-input font-size-input" type="number" min={12} max={20} value={fontSize} onChange={(event) => patch({ fontSize: Math.min(20, Math.max(12, Number(event.target.value) || 14)) })} />
                  <span className="font-size-unit">px</span>
                </div>
              </Row>
              <Row title={T("代码字体大小")} sub={T("调整聊天和差异视图中代码使用的基础字号")}>
                <div className="toolbar">
                  <input className="text-input font-size-input" type="number" min={9} max={20} value={codeFontSize} onChange={(event) => patch({ codeFontSize: Math.min(20, Math.max(9, Number(event.target.value) || 12)) })} />
                  <span className="font-size-unit">px</span>
                </div>
              </Row>
            </Card>

            <Card>
              <Row title={T("减少动态效果")} sub={T("减少动画效果或匹配系统设置")}>
                <Seg value={reduceMotion} options={[["system", T("系统")], ["on", T("开启")], ["off", T("关闭")]]} onChange={(value) => patch({ reduceMotion: value })} />
              </Row>
              <Row title={T("分别设置浅色和深色模式")} sub={T("分别选择各自的主题、颜色和字体")}>
                <ToggleSwitch checked={separateThemeSettings} onChange={(value) => setBool("separateThemeSettings", value)} label={T("分别设置浅色和深色模式")} />
              </Row>
            </Card>

            <Card>
              <Row title={T("界面字体样式")}>
                <Seg value={String(uiFontWeightIndex)} options={weightOptions} onChange={(value) => patch({ uiFontWeightIndex: Number(value) })} />
              </Row>
              <Row title={T("内容字体")}>
                <select className="text-input" value={contentFontIndex} onChange={(event) => patch({ contentFontIndex: Number(event.target.value) })}>
                  <option value={0}>{T("与界面字体相同")}</option>
                  <option value={1}>Inter</option>
                  <option value={2}>{T("系统")}</option>
                </select>
                <Seg value={String(contentFontWeightIndex)} options={weightOptions} onChange={(value) => patch({ contentFontWeightIndex: Number(value) })} />
              </Row>
              <Row title={T("代码字体")}>
                <select className="text-input" value={codeFontIndex} onChange={(event) => patch({ codeFontIndex: Number(event.target.value) })}>
                  {CODE_FONTS.map((font, index) => <option key={font} value={index}>{T(CODE_FONT_LABELS[index] ?? font)}</option>)}
                </select>
                <Seg value={String(codeFontWeightIndex)} options={weightOptions} onChange={(value) => patch({ codeFontWeightIndex: Number(value) })} />
              </Row>
              <Row title={T("半透明侧边栏")}>
                <ToggleSwitch checked={translucentSidebar} onChange={(value) => setBool("translucentSidebar", value)} label={T("半透明侧边栏")} />
              </Row>
              <Row title={T("对比度")} sub={`${activeContrast}`}>
                <input type="range" min={0} max={100} value={activeContrast} onChange={(event) => setActiveContrast(Number(event.target.value))} />
              </Row>
            </Card>

            <Card>
              <Row title={T("差异标记")} sub={T("使用颜色或 +/- 标记显示更改")}>
                <Seg value={diffMarkerMode} options={[["color", T("颜色")], ["markers", "+/-"]]} onChange={(value) => patch({ diffMarkerMode: value })} />
              </Row>
              <Row title={T("使用指针光标")} sub={T("悬停交互元素时切换为指针光标")}>
                <ToggleSwitch checked={usePointerCursor} onChange={(value) => setBool("usePointerCursor", value)} label={T("使用指针光标")} />
              </Row>
            </Card>
          </div>
        )}
      </>
    );
  }
  if (pane === "General") {
    const setLaunchAtLogin = (value: boolean) => {
      void autostartSet(value).then(() => {
        patch({ launchAtLogin: value });
        setLaunchAtLoginStatus(value ? T("已加入开机启动。") : T("已取消开机启动。"));
      }).catch((error) => setLaunchAtLoginStatus(t("无法更新开机启动：{0}", lang, [String(error)])));
    };
    const setLanguage = (value: "system" | "zh" | "en") => {
      const systemLanguage = typeof navigator !== "undefined" ? navigator.language : "zh";
      patch({ languagePreference: value, lang: resolveLanguage(value, systemLanguage) });
    };
    const archiveChoices = Array.from(new Set([0, 7, 30, autoArchiveDays])).sort((a, b) => a - b);
    return (
      <>
        <Card>
          <div className="settings-section-heading">{T("权限")}</div>
          <Row title={T("完整访问权限")} sub={T("当 KL 以完整访问权限运行时，它无需你的批准即可编辑你电脑上的任何文件，并运行可访问网络的命令。这会显著增加数据丢失、泄露或意外行为的风险。了解更多关于风险升高的信息。")}>
            <ToggleSwitch
              checked={permissionMode === "full"}
              disabled={coreReadOnly}
              label={T("完整访问权限")}
              onChange={(value) => void setPermissionMode(value ? "full" : "auto")}
            />
          </Row>
        </Card>

        <Card>
          <div className="settings-section-heading">{T("常规")}</div>
          <Row title={T("语言")} sub={T("界面语言；跟随系统时按系统 UI 语言选择。")}>
            <Seg value={languagePreference} options={[["system", T("跟随系统")], ["zh", T("简体中文")], ["en", "English"]]} onChange={setLanguage} />
          </Row>
          <Row title={T("项目外聊天文件夹")} sub={T("在项目外发起的聊天，其数据的默认存储位置。")}>
            <span className="set-value">{klHome || "—"}</span>
            <button className="small-btn" disabled={!klHome} onClick={() => {
              if (!klHome || blockRemoteLocalPath(T("打开 KL Home"))) return;
              void openExternal(klHome).catch((error) => showToast(String(error), true));
            }}>{T("打开")}</button>
          </Row>
          <Row title={T("默认文件打开位置")} sub={T("默认打开文件和文件夹的位置")}>
            <Seg value={fileOpenTarget} options={[["system", T("系统默认")], ["vscode", "VS Code"]]} onChange={(value) => patch({ fileOpenTarget: value })} />
          </Row>
          <Row title={T("集成终端 Shell")} sub={T("选择要在集成终端中打开的 Shell。")}>
            <select className="text-input" value={terminalShell} onChange={(event) => setTerminalShell(event.target.value)}>
              <option value="powershell">PowerShell</option>
              <option value="cmd">{T("命令提示符")}</option>
              <option value="git-bash">Git Bash</option>
            </select>
          </Row>
          <Row title={T("关闭窗口前确认")} sub={T("使用关闭标签页的快捷键会导致窗口关闭时，显示警告")}>
            <Seg value={closeWindowAction} options={[
              ["shortcut", T("仅在使用“关闭”快捷键时")],
              ["always", T("始终")],
              ["never", T("从不")],
            ]} onChange={(value) => patch({ closeWindowAction: value })} />
          </Row>
          <Row title={T("登录时启动")} sub={T("登录 Windows 后自动打开 KL")}>
            <ToggleSwitch checked={launchAtLogin} onChange={setLaunchAtLogin} label={T("登录时启动")} />
          </Row>
          {launchAtLoginStatus && <div className="set-sub-status" role="status">{launchAtLoginStatus}</div>}
          <Row title={T("底部面板")} sub={T("在应用标题栏中显示底部面板控件")}>
            <ToggleSwitch checked={showTerminalPanelControl && !remoteCore} disabled={remoteCore} onChange={(value) => setBool("showTerminalPanelControl", value)} label={T("底部面板")} />
          </Row>
          <Row title={T("默认终端位置")} sub={T("选择终端快捷键和环境操作在何处打开终端面板")}>
            <Seg value={terminalPosition} options={[["bottom", T("底部")], ["right", T("右侧")]]} onChange={setTerminalPosition} />
          </Row>
          <Row title={T("自动归档不活跃的聊天")} sub={T("将一段时间未活动的本地聊天归档")}>
            <select className="text-input" value={autoArchiveDays} onChange={(event) => patch({ autoArchiveDays: Number(event.target.value) })}>
              {archiveChoices.map((days) => (
                <option key={days} value={days}>{days === 0 ? T("永不") : t("{0} 天", lang, [days])}</option>
              ))}
            </select>
          </Row>
          <Row title={T("压缩本地保存的聊天历史记录")} sub={T("以压缩格式保存 GUI 聊天记录和设置，以节省磁盘空间。")}>
            <ToggleSwitch checked={compressHistory} onChange={(value) => setBool("compressHistory", value)} label={T("压缩本地保存的聊天历史记录")} />
          </Row>
          <GeneralAgentCard T={T} showToast={showToast} />
        </Card>

        <Card>
          <div className="settings-section-heading">{T("编辑器")}</div>
          <Row title={T("显示上下文窗口使用情况")} sub={T("在会话标题栏显示本会话的 token 用量")}>
            <ToggleSwitch checked={showContextUsage} onChange={(value) => setBool("showContextUsage", value)} label={T("显示上下文窗口使用情况")} />
          </Row>
          <Row title={T("发送快捷键")} sub={T("选择按 Enter 时是发送提示词还是换行")}>
            <Seg value={sendShortcut} options={[["enter", T("按 Enter 键")], ["ctrlEnter", "Ctrl+Enter"]]} onChange={(value) => patch({ sendShortcut: value })} />
          </Row>
          <Row title={T("后续消息处理方式")} sub={T("在 KL 运行时将后续消息加入队列，或引导当前运行。")}>
            <Seg<"queue" | "steer"> value={followUpMode} options={[
              ["queue", T("排队")],
              ["steer", T("引导"), { disabled: true, title: T("KL Core 暂不支持在回合运行中引导") }],
            ]} onChange={(value) => patch({ followUpMode: value })} />
          </Row>
        </Card>

      </>
    );
  }
  if (pane === "Notifications") return (
    <>
      <div className="settings-section-heading">{T("通知")}</div>
      <Card>
        <Row title={T("轮次完成通知")} sub={T("设置 KL 完成后何时提醒你")}>
          <Seg value={turnNotifications} options={[
            ["unfocused", T("仅在未聚焦时")],
            ["always", T("始终")],
            ["never", T("从不")],
          ]} onChange={(value) => patch({ turnNotifications: value })} />
        </Row>
        <Row title={T("启用权限通知")} sub={T("当对话需要你批准时显示提醒")}>
          <ToggleSwitch checked={approvalNotifications} onChange={(value) => setBool("approvalNotifications", value)} label={T("启用权限通知")} />
        </Row>
        <Row title={T("启用问题通知")} sub={T("当对话中有人提问时显示提醒")}>
          <ToggleSwitch checked={questionNotifications} onChange={(value) => setBool("questionNotifications", value)} label={T("启用问题通知")} />
        </Row>
        <Row title={T("自动化通知")} sub={T("定时任务完成或失败时显示提醒")}>
          <ToggleSwitch checked={automationNotifications} onChange={(value) => setBool("automationNotifications", value)} label={T("自动化通知")} />
        </Row>
        <Row title={T("通知提示音")} sub={T("任务完成、请求权限和提问时的提示音")}>
          <Seg value={notificationSound ? "default" : "off"} options={[["default", T("默认")], ["off", T("关闭")]]}
            onChange={(value) => setBool("notificationSound", value === "default")} />
        </Row>
      </Card>
    </>
  );

  if (pane === "Import") {
    const keyOf = (candidate: ImportCandidate) => `${candidate.kind}:${candidate.path}`;
    const selectedCandidates = imports.filter((candidate) => importSelected[keyOf(candidate)]);
    const allSelected = imports.length > 0 && selectedCandidates.length === imports.length;
    const remote = Boolean(remoteCoreEndpoint.trim());
    const scan = () => {
      void importScan(home || ".").then((rows) => {
        setImports(rows);
        setImportSelected({});
        setImportStatus(rows.length === 0 ? T("没有找到可导入项。") : t("找到 {0} 个可导入项。", lang, [rows.length]));
      }).catch((error) => setImportStatus(t("扫描失败：{0}", lang, [String(error)])));
    };
    const applySelected = async () => {
      if (remote || coreReadOnly || selectedCandidates.length === 0 || !ensureCoreWritable()) return;
      let imported = 0;
      for (const candidate of selectedCandidates) {
        try {
          await importApply(candidate.kind, candidate.path, activeWorkspace);
          imported++;
          setImports((rows) => rows.filter((row) => keyOf(row) !== keyOf(candidate)));
        } catch (error) {
          setImportStatus(t("导入失败：{0}", lang, [String(error)]));
        }
      }
      setImportStatus(t("已处理 {0} 项，成功 {1} 项。", lang, [selectedCandidates.length, imported]));
      showToast(t("已处理 {0} 项，成功 {1} 项。", lang, [selectedCandidates.length, imported]));
    };
    return (
      <Card>
        <Row title={T("从其他 AI 应用导入")} sub={remote ? T("远程 KL Core：导入只会在本机执行，已禁用。") : T("扫描 Codex 和 Claude 的说明文件与技能，合并到 KL 的 AGENTS.md 和 skills 目录。")}>
          <button className="small-btn" onClick={() => {
            if (blockRemoteLocalPath(T("打开导入源目录"))) return;
            void openExternal(home).catch((error) => showToast(String(error), true));
          }}>{T("打开源目录")}</button>
          <button className="small-btn" disabled={remote} onClick={scan}>{T("重新扫描")}</button>
          <button className="small-btn light" disabled={remote || coreReadOnly || selectedCandidates.length === 0} onClick={() => void applySelected()}>{T("导入所选")}</button>
        </Row>
        {importStatus && <Row title={importStatus} />}
        {imports.length > 0 && (
          <Row title={t("找到 {0} 个可导入项。", lang, [imports.length])}>
            <label className="provider-check">
              <input
                type="checkbox"
                checked={allSelected}
                onChange={() => setImportSelected(Object.fromEntries(imports.map((candidate) => [keyOf(candidate), !allSelected])))}
              />
              <span>{T("全选")}</span>
            </label>
          </Row>
        )}
        {imports.map((candidate) => {
          const key = keyOf(candidate);
          return (
            <Row key={key} title={`${candidate.name || candidate.path}`} sub={`${candidate.source} · ${candidate.kind} · ${candidate.path}`}>
              <input
                type="checkbox"
                aria-label={candidate.name || candidate.path}
                checked={Boolean(importSelected[key])}
                onChange={(event) => setImportSelected({ ...importSelected, [key]: event.target.checked })}
              />
            </Row>
          );
        })}
        {imports.length === 0 && !importStatus && <Row title={T("没有找到可导入项。")} />}
      </Card>
    );
  }
  if (pane === "Archived") {
    const archived = sessions.filter((session) => session.archived);
    return (
      <>
        <div className="settings-desc-line">{T("归档的聊天不会出现在侧边栏；点击右侧按钮可恢复。")}</div>
        <Card>
          {archived.length === 0 && <Row title={T("没有已归档的聊天")} />}
          {archived.map((session) => (
            <Row key={session.id} title={session.title} sub={session.workspace || session.id}>
              <button className="small-btn" onClick={() => void openSession(session)}>{T("打开")}</button>
              <button className="small-btn light" onClick={() => void archiveSession(session, false)}>{T("取消归档")}</button>
              <button className="small-btn" onClick={() => openSessionDeleteDialog(session)}>{T("删除")}</button>
            </Row>
          ))}
        </Card>
      </>
    );
  }

  if (pane === "Storage") return <StoragePane klHome={klHome} activeWorkspace={activeWorkspace} T={T} showToast={showToast} />;
  if (pane === "Config") return <ConfigPane T={T} showToast={showToast} />;
  if (pane === "Audit") return <AuditPane T={T} />;
  if (pane === "Usage") return <UsagePane T={T} />;
  if (pane === "Environments") return <EnvironmentsPane />;
  if (pane === "Worktrees") return <WorktreesPane activeWorkspace={activeWorkspace} home={home} remoteEndpoint={remoteCoreEndpoint} T={T} showToast={showToast} />;

  if (pane === "Hooks") {
    const hooksPath = klHome ? `${klHome.replace(/[\\/]+$/, "")}/hooks.toml` : "";
    const refreshHooks = () => void hookList().then((result) => {
      const rows = asArray(asRecord(result), "hooks");
      setHooks(rows.length ? JSON.stringify(rows, null, 2) : "");
    }).catch((error) => showToast(String(error), true));
    return (
      <>
        <div className="settings-pane-toolbar">
          <div className="settings-desc-line">{T("KL Core 在启动时读取 hooks.toml；工具执行前后会运行匹配的钩子。")}</div>
          <div className="settings-pane-toolbar-actions">
            <button
              className="small-btn"
              disabled={!klHome}
              onClick={() => klHome && void openConfiguredPath(hooksPath, klHome, T("打开 hooks.toml")).catch((error) => showToast(String(error), true))}
            >{T("打开 hooks.toml")}</button>
            <button className="small-btn" onClick={() => {
              refreshHooks();
              if (!hooksPath) return;
              void fileReadOptional(hooksPath).then((content) => {
                if (content === null) setHooksStatus(t("未找到 hooks.toml（{0}）", lang, [hooksPath]));
                else setHooksStatus(t("已配置 {0} 行钩子；修改后重启 KL Core 生效。", lang, [content.split(/\r?\n/).filter((line) => line.trim()).length]));
              }).catch((error) => setHooksStatus(t("无法读取 hooks.toml：{0}", lang, [String(error)])));
            }}>{T("刷新")}</button>
          </div>
        </div>
        <div className="settings-section-title">{T("配置状态")}</div>
        <Card>
          <Row title="hooks.toml" sub={hooksStatus}>
            <span className="set-value">{hooksPath || "—"}</span>
          </Row>
          {hooks ? <pre className="log" style={{ margin: 16 }}>{hooks}</pre> : <Row title={T("未配置钩子")} />}
        </Card>
      </>
    );
  }
  if (pane === "Git") {
    const refreshGit = () => {
      if (remoteCore) return;
      setGitFailed(false);
      void gitStatus(activeWorkspace)
        .then((info) => { setGitInfo(info); setGitFailed(false); })
        .catch(() => { setGitInfo(null); setGitFailed(true); });
    };
    const statusText = remoteCore
      ? ""
      : gitFailed
        ? T("当前项目不是 Git 仓库。")
        : !gitInfo
          ? T("打开此页时读取当前项目的 Git 状态。")
          : gitInfo.entries.length === 0
            ? T("工作区干净")
            : t("{0} 个未提交更改", lang, [gitInfo.entries.length]);
    return (
      <>
        {remoteCore && (
          <Card>
            <Row title={T("远程 KL Core：Git、worktree、导入和插件导入只会在本机执行，已禁用；请在 Core 所在机器上操作。")} />
          </Card>
        )}
        <div className="settings-section-title settings-section-title-row">
          <span>{T("当前项目")}</span>
          <button className="small-btn" disabled={remoteCore} onClick={refreshGit}>{T("刷新")}</button>
        </div>
        <Card>
          <Row title={T("分支")} sub={gitInfo?.branch || "—"}>
            <span className="git-workspace-path" title={activeWorkspace}>{activeWorkspace || "—"}</span>
          </Row>
          <Row title={T("项目路径")} sub={activeWorkspace || "—"} />
          <Row title={T("状态")} sub={statusText || "—"} />
          {!remoteCore && (gitInfo?.entries ?? []).map((entry, index) => (
            <Row key={`${entry.path}-${index}`} title={entry.path}>
              <span className="kbd">{entry.status || "·"}</span>
            </Row>
          ))}
        </Card>
        <Card>
          <Row
            title={T("分支前缀")}
            sub={branchPrefixValid ? T("KL 创建新分支时使用的前缀") : T("分支前缀包含非法字符，请检查 Git 设置。")}
          >
            <input
              className="text-input"
              style={{ width: 260 }}
              value={gitBranchPrefix}
              placeholder="kl/"
              onChange={(event) => patch({ gitBranchPrefix: event.target.value })}
            />
          </Row>
        </Card>
      </>
    );
  }
  if (pane === "Memory") return <MemoryPane T={T} showToast={showToast} />;

  if (pane === "Personalization") return (
    <PersonalizationPane
      T={T}
      showToast={showToast}
      onOpenMemory={() => patch({ pane: "Memory", lastSettingsPane: "Memory" })}
      onOpenAgents={() => {
        if (!klHome) return;
        void openAgentsEditor(`${klHome.replace(/[\\/]+$/, "")}/AGENTS.md`, T("编辑所选机器上的 AGENTS.md 文件。代码仓库的说明也可能适用。"));
      }}
    />
  );
  if (pane === "Shortcuts") {
    const captureDef = shortcutCapture ? SHORTCUT_DEFINITIONS.find((item) => item.id === shortcutCapture) : null;
    const captureTitle = captureDef ? (lang === "en" ? captureDef.en : captureDef.zh) : "";
    return (
      <>
        <div className="toolbar" style={{ marginBottom: 12 }}>
          <input className="text-input" style={{ flex: 1 }} value={shortcutSearch} placeholder={T("搜索快捷键")} onChange={(event) => setShortcutSearch(event.target.value)} />
        </div>
        <div className="settings-section-title">{T("数字快捷键")}</div>
        <Card>
          <Row title={T("数字快捷键")} sub={T("使用 Ctrl+1-9 切换页面，使用 Alt+1-9 切换聊天")}>
            <Seg<"on" | "off"> value={numberShortcuts ? "on" : "off"} options={[
              ["on", T("Ctrl+1-9 切换页面")], ["off", T("关闭")],
            ]} onChange={(value) => setBool("numberShortcuts", value === "on")} />
          </Row>
        </Card>
        {shortcutCapture && (
          <Card>
            <Row title={t("为“{0}”录制快捷键", lang, [captureTitle])} sub={T("按下新的组合键；需要包含 Ctrl、Alt、Shift 或 Win。按 Esc 取消。")}>
              <button className="subtle-link" onClick={() => patch({ shortcutCapture: null, shortcutCaptureStatus: "" })}>{T("取消")}</button>
            </Row>
            {shortcutCaptureStatus && <div className="provider-error" style={{ padding: "0 18px 12px" }}>{shortcutCaptureStatus}</div>}
          </Card>
        )}
        <div className="settings-section-title">{T("快捷键列表")}</div>
        <Card>
          {filteredShortcuts.length === 0 && <Row title={T("没有匹配的快捷键")} />}
          {filteredShortcuts.map((definition) => {
            const gesture = shortcutGesture(definition.id, shortcutBindings);
            return (
              <Row key={definition.id} title={lang === "en" ? definition.en : definition.zh} sub={lang === "en" ? definition.descriptionEn : definition.descriptionZh}>
                {gesture ? <span className="kbd">{gesture}</span> : <span className="shortcut-unassigned">{T("未分配")}</span>}
                <button className="icon-btn" title={T("更改快捷键")} aria-label={T("更改快捷键")} onClick={() => patch({ shortcutCapture: definition.id, shortcutCaptureStatus: "" })}>
                  <Icon name="compose" size={13} />
                </button>
                <button className="icon-btn" title={T("恢复默认快捷键")} aria-label={T("恢复默认快捷键")} onClick={() => {
                  const next = { ...shortcutBindings };
                  delete next[definition.id];
                  patch({ shortcutBindings: next });
                }}>
                  <Icon name="trash" size={13} />
                </button>
              </Row>
            );
          })}
        </Card>
      </>
    );
  }

  if (pane === "Providers") return <ProvidersPane />;

  if (pane === "Models") return <ModelsPane T={T} showToast={showToast} />;

  if (pane === "Passwords") return <PasswordsPane T={T} showToast={showToast} />;

  if (pane === "Plugins") return <PluginsSettingsPane T={T} />;
  if (pane === "CodeReview") return <CodeReviewPane activeWorkspace={activeWorkspace} connected={connected} />;

  if (pane === "Connections") return <ConnectionsPane T={T} showToast={showToast} />;

  if (pane === "CloudPc") return <CloudPcPane T={T} showToast={showToast} />;

  return <Card><Row title={T(PANE_ZH[pane] ?? pane)} sub={T("此设置页暂无可编辑项")} /></Card>;
}

