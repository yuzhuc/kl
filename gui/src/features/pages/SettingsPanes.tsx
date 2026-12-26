import { startTransition, useEffect, useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import Icon from "../../components/Icon";
import ModalLayer from "../../components/ModalLayer";
import ToggleSwitch from "../../components/ToggleSwitch";
import {
  auditTail, dirSize, gitWorktreeCreate, gitWorktreeList, gitWorktreeRemove,
  openExternal, stateExportBackup, stateImportBackup, stateRead, type WorktreeEntry,
} from "../../core";
import { isValidBranchPrefix, isValidWorktreeName, worktreeTargetPath } from "../../domain/worktree";
import { t } from "../../i18n";
import { errText } from "../../lib/model";
import { collectSessionUsage, flattenConfig, formatBytes, parseAuditRecords, summarizeAudit, usageTotals } from "../../lib/usage";
import { useAppStore } from "../../state/appStore";
import { markStateImported } from "../../state/runtime";
import { runReview } from "../app/actions/reviewActions";
import { openConfiguredPath } from "../app/actions/settingsActions";
import { openCreateProjectDialog, openWorkspaceRename } from "../app/actions/sessionActions";

type TFn = (zh: string) => string;
type ToastFn = (text: string, err?: boolean) => void;

function useLoaded<T>(load: () => Promise<T>, deps: unknown[]): { data: T | null; error: string; refresh: () => void } {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState("");
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let cancelled = false;
    load()
      .then((v) => { if (!cancelled) startTransition(() => { setData(v); setError(""); }); })
      .catch((e) => { if (!cancelled) setError(errText(e)); });
    return () => { cancelled = true; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, revision]);
  return { data, error, refresh: () => setRevision((value) => value + 1) };
}

function PaneShell({ children }: { children: React.ReactNode }) {
  return <div className="set-card">{children}</div>;
}

function Line({ title, sub, children, className }: { title: string; sub?: string; children?: React.ReactNode; className?: string }) {
  return (
    <div className={"set-line" + (className ? ` ${className}` : "")}>
      <div className="grow"><div className="ttl">{title}</div>{sub ? <div className="sub">{sub}</div> : null}</div>
      {children}
    </div>
  );
}

// ---------- Storage (mirrors Avalonia MeasureStorage folders + proportional bar) ----------
const STORAGE_FOLDERS: Array<{ dir: string; label: string; group: "chat" | "attachments" | "plugins" | "other" }> = [
  { dir: "sessions", label: "聊天（进行中）", group: "chat" },
  { dir: "archived_sessions", label: "已归档聊天", group: "chat" },
  { dir: "attachments", label: "附件", group: "attachments" },
  { dir: "plugins", label: "插件", group: "plugins" },
  { dir: "cache", label: "缓存", group: "other" },
  { dir: "audit", label: "审计日志", group: "other" },
  { dir: "gui", label: "界面状态", group: "other" },
  { dir: "memories", label: "记忆", group: "other" },
  { dir: "log", label: "日志", group: "other" },
];

export function StoragePane({ klHome, activeWorkspace, T, showToast }: { klHome: string; activeWorkspace: string; T: TFn; showToast: ToastFn }) {
  const { data, refresh } = useLoaded(async () => {
    const sizes = await Promise.all(STORAGE_FOLDERS.map((f) => (klHome ? dirSize(klHome + "/" + f.dir).catch(() => 0) : Promise.resolve(0))));
    const total = klHome ? await dirSize(klHome).catch(() => 0) : 0;
    return { sizes, total };
  }, [klHome]);
  const [backupStatus, setBackupStatus] = useState("");

  const copyPath = (p: string) => {
    void navigator.clipboard.writeText(p).then(() => showToast(p)).catch((e) => showToast(errText(e), true));
  };

  const stateDir = klHome ? `${klHome.replace(/[\\/]+$/, "")}/gui` : "";
  const exportBackup = async () => {
    try {
      const target = await saveDialog({
        defaultPath: `kl-settings-${new Date().toISOString().slice(0, 10)}.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!target || Array.isArray(target)) return;
      await stateExportBackup(target);

      setBackupStatus(t("已导出到 {0}", useAppStore.getState().lang, [target]));
    } catch (error) {
      setBackupStatus(t("导出失败：{0}", useAppStore.getState().lang, [errText(error)]));
    }
  };

  const importBackup = async () => {
    try {
      const source = await openDialog({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
      if (!source || Array.isArray(source)) return;
      await stateImportBackup(source);
      markStateImported();
      setBackupStatus(T("已导入设置；重启 KL 后生效，重启前不会保存新的更改。原设置已自动备份。"));
    } catch (error) {
      const message = errText(error);
      const detail = message.includes("invalid_gui_state_backup") ? T("文件不是 KL 的 GUI 设置备份。") : message;
      setBackupStatus(t("导入失败：{0}", useAppStore.getState().lang, [detail]));
    }
  };

  if (!data) return <><div className="settings-section-title">{T("此设备")}</div><div className="settings-desc-line">{T("管理存储在此电脑上的聊天和工作树")}</div><PaneShell><Line title={T("存储空间")} sub={T("正在计算…")} /></PaneShell></>;
  const groups = { chat: 0, attachments: 0, plugins: 0, other: 0 };
  STORAGE_FOLDERS.forEach((f, i) => { groups[f.group] += data.sizes[i]; });
  groups.other = Math.max(0, data.total - groups.chat - groups.attachments - groups.plugins);
  const seg = (v: number, color: string) =>
    data.total > 0 && v > 0 ? <span className="storage-seg" style={{ width: (v / data.total) * 100 + "%", background: color }} /> : null;
  const legend = [
    ["chat", "#E3C63B", T("聊天存储空间"), groups.chat],
    ["attachments", "#4CD07D", T("附件"), groups.attachments],
    ["plugins", "#4C9FE8", T("插件"), groups.plugins],
    ["other", "#6B6B70", T("其他"), groups.other],
  ] as const;

  return (
    <>
      <div className="settings-section-title">{T("此设备")}</div>
      <div className="settings-desc-line">{T("管理存储在此电脑上的聊天和工作树")}</div>
      <div className="settings-section-title-row" style={{ marginTop: 18 }}>
        <span className="storage-total">{T("KL 占用")} {formatBytes(data.total)}</span>
        <button className="small-btn" onClick={refresh}>{T("刷新")}</button>
      </div>
      <div className="storage-bar">
        {seg(groups.chat, "#E3C63B")}{seg(groups.attachments, "#4CD07D")}{seg(groups.plugins, "#4C9FE8")}{seg(groups.other, "#6B6B70")}
      </div>
      <div className="storage-legend">
        {legend.map(([key, color, label, value]) => (
          <div key={key} className="storage-legend-item">
            <div className="storage-legend-title"><i style={{ background: color }} /><span>{label}</span></div>
            <div className="storage-legend-value">{formatBytes(value)}</div>
          </div>
        ))}
      </div>

      <div className="settings-section-title" style={{ marginTop: 32 }}>{T("各文件夹的存储用量")}</div>
      <PaneShell>
        <Line title={T("应用数据文件夹")} sub={stateDir || "—"}>
          <span className="provider-status">{T("容量按文件当前大小统计。")}</span>
          <button className="small-btn" disabled={!stateDir} onClick={() => copyPath(stateDir)}>{T("复制")}</button>
          <button className="small-btn" disabled={!stateDir} onClick={() => stateDir && void openExternal(stateDir).catch((e) => showToast(errText(e), true))}>{T("浏览")}</button>
        </Line>
        {STORAGE_FOLDERS.map((f, i) => {
          const path = klHome + "/" + f.dir;
          return <Line key={f.dir} title={T(f.label)} sub={path}><span className="pill">{formatBytes(data.sizes[i])}</span></Line>;
        })}
        <Line title={T("清理旧聊天")} sub={T("永久删除前，请先查看聊天及其子智能体")}>
          <button className="small-btn" onClick={() => useAppStore.getState().patch({ cleanupOpen: true })}>{T("查看")}</button>
        </Line>
        <Line title={T("管理工作树")} sub={T("查看工作副本，并选择要保留的旧工作树数量")}>
          <button className="small-btn" onClick={() => useAppStore.getState().patch({ pane: "Worktrees", lastSettingsPane: "Worktrees" })}>{T("管理")}</button>
        </Line>
        <Line title={T("已归档的聊天")} sub={T("恢复或删除单个已归档的聊天")}>
          <button className="small-btn" onClick={() => useAppStore.getState().patch({ pane: "Archived", lastSettingsPane: "Archived" })}>{T("管理")}</button>
        </Line>
      </PaneShell>

      <div className="settings-section-title">{T("备份与恢复")}</div>
      <div className="settings-desc-line">{T("导出 GUI 设置、工作区、聊天记录和本地提示词；导入会先自动备份当前设置")}</div>
      <PaneShell>
        <Line title={T("设置文件")} sub={T("备份不包含 API 密钥；导入后重启 KL 生效")}>
          <button className="small-btn" onClick={() => void exportBackup()}>{T("导出设置…")}</button>
          <button className="small-btn" onClick={() => void importBackup()}>{T("导入设置…")}</button>
        </Line>
        {backupStatus && <div className="provider-status" style={{ padding: "0 18px 12px" }}>{backupStatus}</div>}
      </PaneShell>
    </>
  );
}
// ---------- Audit ----------
export function AuditPane({ T }: { T: TFn }) {
  const { data, error, refresh } = useLoaded(async () => parseAuditRecords(await auditTail(100)), []);
  if (error) {
    return (
      <>
        <div className="settings-section-title settings-section-title-row">
          <span>{T("最近的审计记录")}</span>
          <button className="small-btn" onClick={refresh}>{T("刷新")}</button>
        </div>
        <div className="settings-desc-line">{error}</div>
      </>
    );
  }
  if (!data) return <><div className="settings-section-title">{T("最近的审计记录")}</div><div className="settings-desc-line">{T("连接中…")}</div></>;
  const sum = summarizeAudit(data);
  const rows = [...data].reverse();
  const status = sum.total + " · OK " + sum.ok + " · " + T("失败") + " " + sum.failed + " · " + (sum.durationMs >= 1000 ? (sum.durationMs / 1000).toFixed(1) + "s" : sum.durationMs + "ms");
  return (
    <>
      <div className="settings-section-title settings-section-title-row">
        <span>{T("最近的审计记录")}</span>
        <button className="small-btn" onClick={refresh}>{T("刷新")}</button>
      </div>
      <div className="settings-desc-line">{status}</div>
      <PaneShell>
        {rows.length === 0 && <Line title={T("还没有审计记录。")} />}
        {rows.map((r, i) => (
          <Line key={i} title={(r.tool + " · " + r.action).trim()} sub={[r.timestamp, r.resource, r.error].filter(Boolean).join(" · ") || "—"}>
            <span className={r.ok ? "pill" : "pill pill-err"}>{r.decision || (r.ok ? "ok" : "failed")}</span>
            <span className="muted">{r.durationMs}ms</span>
          </Line>
        ))}
      </PaneShell>
    </>
  );
}

// ---------- Usage (persisted per-session metering, mirrors Avalonia RefreshUsage) ----------
export function UsagePane({ T }: { T: TFn }) {
  const { data } = useLoaded(async () => collectSessionUsage(await stateRead()), []);
  if (!data) return <PaneShell><Line title={T("用量趋势")} sub={T("连接中…")} /></PaneShell>;
  const totals = usageTotals(data);
  const costText = totals.cost > 0 ? "$" + totals.cost.toFixed(4) : "$0";
  const recent = [...data].sort((a, b) => a.updatedAt.localeCompare(b.updatedAt)).slice(-12);
  const peak = Math.max(0, ...recent.map((r) => r.inputTokens + r.outputTokens));
  return (
    <>
      <div className="settings-section-title">{T("用量趋势")}</div>
      <PaneShell>
        <div className="usage-trend">
          <div className="sub">{T("本地已记录的 token 用量；最近的 12 个会话。")}</div>
          {recent.length > 0 ? (
            <div className="usage-bars">
              {recent.map((r, index) => (
                <span
                  key={r.id || `${r.title}-${index}`}
                  className="usage-bar"
                  title={r.title}
                  style={{ height: Math.max(4, peak > 0 ? Math.round((110 * (r.inputTokens + r.outputTokens)) / peak) : 4) + "px" }}
                />
              ))}
            </div>
          ) : (
            <div className="usage-empty">{T("还没有本地用量记录")}</div>
          )}
          <div className="sub">{T("过去 12 个会话")}</div>
        </div>
      </PaneShell>

      <div className="settings-section-title">{T("本地用量")}</div>
      <PaneShell>
        <div className="usage-summary">
          <div className="grow">
            <div className="ttl">{T("已记录用量")}</div>
            <div className="sub">{T("只统计本版本之后完成的回合；更早的会话没有用量数据。")}</div>
          </div>
          <div className="usage-metric">
            <strong>{totals.input.toLocaleString()} / {totals.output.toLocaleString()}</strong>
            <span>{T("输入 / 输出 tokens")}</span>
          </div>
          <div className="usage-metric usage-cost">
            <strong>{costText}</strong>
            <span>{T("费用（USD）")}</span>
          </div>
        </div>
        {data.length === 0 && <div className="usage-empty usage-list-empty">{T("还没有记录到用量")}</div>}
        {data.slice(0, 20).map((r) => (
          <div key={r.id || r.title} className="usage-row">
            <span className="usage-row-title">{r.title}</span>
            <span className="usage-row-tokens">{r.inputTokens.toLocaleString()} / {r.outputTokens.toLocaleString()}</span>
            <span className="usage-row-cost">{r.costUsd > 0 ? "$" + r.costUsd.toFixed(4) : "—"}</span>
          </div>
        ))}
      </PaneShell>
    </>
  );
}
// ---------- Code review ----------
export function CodeReviewPane({ activeWorkspace, connected }: { activeWorkspace: string; connected: boolean }) {
  const lang = useAppStore((state) => state.lang);
  const reviewMode = useAppStore((state) => state.reviewMode);
  const reviewFullFiles = useAppStore((state) => state.reviewFullFiles);
  const reviewInstructions = useAppStore((state) => state.reviewInstructions);
  const reviewRunning = useAppStore((state) => state.reviewRunning);
  const reviewStatus = useAppStore((state) => state.reviewStatus);
  const reviewFindings = useAppStore((state) => state.reviewFindings);
  const patch = useAppStore((state) => state.patch);
  const [tab, setTab] = useState<"prefs" | "agent">("prefs");
  const T = (zh: string, values?: Array<string | number>) => t(zh, lang, values);

  return (
    <>
      <div className="set-tabs" role="tablist" aria-label={T("代码审查")}>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "prefs"}
          className={"set-tab" + (tab === "prefs" ? " active" : "")}
          onClick={() => setTab("prefs")}
        >{T("偏好设置")}</button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "agent"}
          className={"set-tab" + (tab === "agent" ? " active" : "")}
          onClick={() => setTab("agent")}
        >{T("审查智能体")}</button>
      </div>

      {tab === "prefs" ? (
        <>
          <section className="review-settings-section">
            <h3 className="review-settings-heading">{T("个人偏好")}</h3>
            <PaneShell>
              <Line title={T("审查强度")} sub={T("选择审查发现问题的严格程度")}>
                <select
                  className="text-input review-mode-select"
                  value={reviewMode}
                  onChange={(event) => patch({ reviewMode: event.target.value })}
                >
                  <option value="quick">{T("快速")}</option>
                  <option value="standard">{T("标准")}</option>
                  <option value="strict">{T("严格")}</option>
                </select>
              </Line>
            </PaneShell>
          </section>

          <section className="review-settings-section">
            <div className="review-run-head">
              <h3 className="review-settings-heading">{T("审查结果")}</h3>
              <button
                className="small-btn light"
                disabled={reviewRunning || !connected || !activeWorkspace}
                onClick={() => void runReview()}
              >{reviewRunning ? T("正在审查…") : T("运行审查")}</button>
            </div>
            <div className="review-run-status">{reviewStatus || T("运行审查后在此显示结果。")}</div>
            <div className="set-card review-findings-card">
              {reviewFindings.length === 0 ? (
                <div className="review-no-findings">{T("运行审查后在此显示结果。")}</div>
              ) : reviewFindings.map((finding, index) => (
                <div key={index} className="review-finding">
                  <div className="review-finding-head">
                    <span className="review-finding-severity">{finding.severity}</span>
                    <span className="review-finding-location">{finding.location}</span>
                  </div>
                  {finding.rule && <div className="review-finding-rule">{finding.rule}</div>}
                  {finding.evidence && <div className="review-finding-evidence">{finding.evidence}</div>}
                  {finding.recommendation && <div className="review-finding-recommendation">{finding.recommendation}</div>}
                </div>
              ))}
            </div>
          </section>
        </>
      ) : (
        <>
          <section className="review-settings-section">
            <h3 className="review-settings-heading">{T("审查智能体")}</h3>
            <PaneShell>
              <Line title={T("发送完整文件")} sub={T("发送完整文件内容，而不是只发送差异")}>
                <ToggleSwitch
                  checked={reviewFullFiles}
                  onChange={(value) => patch({ reviewFullFiles: value })}
                  label={T("发送完整文件")}
                />
              </Line>
            </PaneShell>
          </section>

          <section className="review-settings-section">
            <h3 className="review-settings-heading">{T("审查指令")}</h3>
            <div className="review-instructions-help">{T("将添加到审查智能体的提示中")}</div>
            <div className="set-card review-instructions-card">
              <textarea
                className="review-instructions"
                placeholder={T("添加审查智能体指引...")}
                value={reviewInstructions}
                onChange={(event) => patch({ reviewInstructions: event.target.value })}
              />
            </div>
          </section>
        </>
      )}
    </>
  );
}
// ---------- Environments ----------
export function EnvironmentsPane() {
  const lang = useAppStore((state) => state.lang);
  const workspaces = useAppStore((state) => state.workspaces);
  const T = (zh: string) => t(zh, lang);
  return (
    <>
      <div className="settings-section-title">{T("选择项目")}</div>
      <div className="environments-add-row">
        <button className="small-btn" onClick={openCreateProjectDialog}>{T("添加项目")}</button>
      </div>
      <PaneShell>
        {workspaces.length === 0 && <Line title={T("选择项目进入对话，或添加新的本地项目")} />}
        {workspaces.map((workspace) => (
          <div key={workspace.path} className="set-line environment-row">
            <span className="environment-folder"><Icon name="folder" size={16} /></span>
            <div className="grow">
              <div className="ttl">{workspace.name || workspace.path}</div>
              <div className="sub">{workspace.path}</div>
            </div>
            <button
              className="icon-btn"
              title={T("编辑项目")}
              aria-label={T("编辑项目")}
              onClick={() => openWorkspaceRename(workspace.path)}
            ><Icon name="squarePen" size={13} /></button>
          </div>
        ))}
      </PaneShell>
    </>
  );
}
// ---------- Worktrees ----------
function normalizeWorktreePath(path: string): string {
  return path.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

export function WorktreesPane({
  activeWorkspace, home, remoteEndpoint, T, showToast,
}: {
  activeWorkspace: string; home: string; remoteEndpoint: string; T: TFn; showToast: ToastFn;
}) {
  const lang = useAppStore((state) => state.lang);
  const worktreeRoot = useAppStore((state) => state.worktreeRoot);
  const fetchBefore = useAppStore((state) => state.worktreeFetchBeforeCreate);
  const confirmDelete = useAppStore((state) => state.worktreeConfirmDelete);
  const branchPrefix = useAppStore((state) => state.gitBranchPrefix);
  const patch = useAppStore((state) => state.patch);
  const [rows, setRows] = useState<WorktreeEntry[]>([]);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<WorktreeEntry | null>(null);

  useEffect(() => {
    if (!pendingDelete) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      setPendingDelete(null);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [pendingDelete]);
  const remote = Boolean(remoteEndpoint.trim());
  const prefixValid = isValidBranchPrefix(branchPrefix);
  const cleanName = name.trim();
  const nameValid = isValidWorktreeName(cleanName);
  const branch = `${branchPrefix.trim()}${cleanName}`;
  const target = cleanName ? worktreeTargetPath(activeWorkspace, worktreeRoot, cleanName, home) : "";

  const reload = () => {
    if (remote) {
      setRows([]);
      return Promise.resolve();
    }
    return gitWorktreeList(activeWorkspace)
      .then(setRows)
      .catch((error) => showToast(T("worktree 列表") + "：" + errText(error), true));
  };
  useEffect(() => { void reload(); }, [activeWorkspace, remote]); // eslint-disable-line react-hooks/exhaustive-deps

  const create = async () => {
    if (remote) return;
    if (!nameValid) {
      showToast(T("工作树名称只能包含字母、数字、点、下划线和短横线。"), true);
      return;
    }
    if (!prefixValid) {
      showToast(T("分支前缀包含非法字符，请检查 Git 设置。"), true);
      return;
    }
    setBusy(true);
    try {
      const result = await gitWorktreeCreate(activeWorkspace, branch, worktreeRoot, cleanName, fetchBefore);
      setName("");
      showToast(t("已创建工作树 {0}（分支 {1}）。", lang, [result.path, result.branch]));
      await reload();
    } catch (error) {
      showToast(t("创建工作树失败：{0}", lang, [errText(error)]), true);
    } finally {
      setBusy(false);
    }
  };

  const removeNow = async (row: WorktreeEntry) => {
    try {
      await gitWorktreeRemove(activeWorkspace, row.path);
      showToast(T("已删除工作树。"));
      await reload();
    } catch (error) {
      showToast(t("删除工作树失败：{0}", lang, [errText(error)]), true);
    }
  };

  const requestRemove = (row: WorktreeEntry) => {
    if (remote) return;
    if (confirmDelete) setPendingDelete(row);
    else void removeNow(row);
  };

  const openFolder = (path: string) => {
    if (remote) return;
    void openConfiguredPath(path).catch((error) => showToast(errText(error), true));
  };

  return (
    <>
      {remote && (
        <PaneShell>
          <Line title={T("远程 KL Core：Git、worktree、导入和插件导入只会在本机执行，已禁用；请在 Core 所在机器上操作。")} sub={activeWorkspace || "—"} />
        </PaneShell>
      )}

      <div className="settings-section-title">{T("创建与清理")}</div>
      <PaneShell>
        <Line title={T("工作树根目录")} sub={T("留空以使用默认位置")}>
          <input
            className="text-input"
            style={{ width: 300 }}
            value={worktreeRoot}
            placeholder={`${activeWorkspace.replace(/[\\/]+$/, "")}/.kl/worktrees`}
            disabled={remote}
            onChange={(event) => patch({ worktreeRoot: event.target.value })}
          />
        </Line>
        <Line title={T("创建工作树前始终获取上游更新")}>
          <ToggleSwitch
            checked={fetchBefore}
            onChange={(value) => patch({ worktreeFetchBeforeCreate: value })}
            label={T("创建工作树前始终获取上游更新")}
          />
        </Line>
        <Line title={T("删除工作树前询问")}>
          <ToggleSwitch
            checked={confirmDelete}
            onChange={(value) => patch({ worktreeConfirmDelete: value })}
            label={T("删除工作树前询问")}
          />
        </Line>
      </PaneShell>

      <div className="settings-section-title settings-section-title-row">
        <span>{T("托管的工作树")}</span>
        <button className="small-btn" disabled={remote} onClick={() => void reload()}>{T("刷新")}</button>
      </div>
      <div className="settings-desc-line">
        {remote
          ? T("当前项目路径不可用。")
          : rows.length === 0
            ? T("尚无工作树")
            : t("共 {0} 个工作树", lang, [rows.length])}
      </div>
      <div className="worktree-create-row">
        <input
          className="text-input"
          placeholder={T("新工作树名称，如 feature/login")}
          value={name}
          disabled={remote || busy}
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => { if (event.key === "Enter" && nameValid && prefixValid) void create(); }}
        />
        <button
          className="small-btn light"
          disabled={remote || busy || !nameValid || !prefixValid}
          onClick={() => void create()}
        >{busy ? T("正在创建工作树…") : T("创建工作树")}</button>
      </div>
      {cleanName && (!nameValid || !prefixValid) && (
        <div className="settings-desc-line worktree-validation">
          {!nameValid ? T("工作树名称只能包含字母、数字、点、下划线和短横线。") : T("分支前缀包含非法字符，请检查 Git 设置。")}
        </div>
      )}
      {cleanName && nameValid && prefixValid && <div className="settings-desc-line worktree-validation">{branch} → {target}</div>}

      <PaneShell>
        {rows.length === 0 && <div className="worktree-empty">{T("尚无工作树")}</div>}
        {rows.map((row) => {
          const current = normalizeWorktreePath(row.path) === normalizeWorktreePath(activeWorkspace);
          return (
            <Line
              key={row.path}
              className="worktree-row"
              title={row.branch || "—"}
              sub={row.path}
            >
              {current && <span className="worktree-current">{T("当前")}</span>}
              <button
                className="icon-btn"
                title={T("在资源管理器中打开")}
                aria-label={T("在资源管理器中打开")}
                disabled={remote}
                onClick={() => openFolder(row.path)}
              ><Icon name="folder" size={13} /></button>
              <button
                className="icon-btn"
                title={T("删除工作树")}
                aria-label={T("删除工作树")}
                disabled={remote}
                onClick={() => requestRemove(row)}
              ><Icon name="trash" size={13} /></button>
            </Line>
          );
        })}
      </PaneShell>
      <ModalLayer open={Boolean(pendingDelete)} onBackdrop={() => setPendingDelete(null)}>
        {pendingDelete ? (
          <div className="modal worktree-delete-modal" role="alertdialog" aria-modal="true" onMouseDown={(event) => event.stopPropagation()}>
            <h3>{T("删除工作树？")}</h3>
            <p>{t("删除工作树 {0}？", lang, [pendingDelete.path])}</p>
            <div className="acts">
              <button className="small-btn" onClick={() => setPendingDelete(null)}>{T("取消")}</button>
              <button
                className="small-btn danger"
                onClick={() => { const row = pendingDelete; setPendingDelete(null); if (row) void removeNow(row); }}
              >{T("删除")}</button>
            </div>
          </div>
        ) : null}
      </ModalLayer>
    </>
  );
}
