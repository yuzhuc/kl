import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { WindowResizeBounds, WindowResizeOrigin } from "./domain/windowResize";

export {
  agentConfigGet, agentConfigSet, agentList, auditTail, autostartGet, autostartSet,
  configGet, configSetDefaultModel, coreConnect, coreTest, doctor, hookList, mcpList, memoryDelete, memoryList, memoryRead, memoryWrite,
  onCoreEvent, permissionsGet, permissionsSet, pluginInstall, pluginList, pluginReload,
  pluginSetEnabled, providerDelete, providerList, providerModels, providerSetApiKey, providerSetEnabled,
  providerUpsert, reviewRun, sessionArchive, sessionCompact, sessionDelete, sessionFork, sessionHistory, sessionList,
  sessionRename, skillGet, skillList, stateRead, stateWrite, systemMotionEnabled, turnCancelForSession,
} from "./lib/rpc";
export type { AgentConfigInput, CoreConnectOptions, CoreConnectionInfo, CoreEventEnvelope, ProviderUpsertInput, SkillItem } from "./lib/rpc";
export type { ProviderModelInput, ProviderModelsResult, ProviderProtocolUrls } from "./lib/model";

export async function onCoreDisconnected(handler: () => void): Promise<UnlistenFn> {
  return listen("core-disconnected", () => handler());
}
export type { AutomationItem, UiState } from "./lib/uiState";

export interface SessionSnapshot {
  session_id: string;
  workspace?: string;
  provider?: string;
  model?: string;
  message_count?: number;
  turn_state?: string;
  name?: string | null;
  is_writer?: boolean;
}

export async function sessionCreate(workspace: string): Promise<SessionSnapshot> {
  return invoke("session_create", { workspace });
}

export async function sessionSwitch(sessionId: string): Promise<SessionSnapshot> {
  return invoke("session_switch", { sessionId });
}

export async function coreReconnect(): Promise<import("./lib/rpc").CoreConnectionInfo> {
  return invoke("core_reconnect");
}

export async function sessionTakeWriteLease(): Promise<{ writer: boolean }> {
  return invoke("session_take_write_lease");
}

export interface TurnStarted {
  turn_id: string;
  provider?: string;
  model?: string;
}

export async function sessionTurnStart(
  prompt: string,
  opts?: { provider?: string; model?: string; reasoningEffort?: string; agent?: string; quality?: string; attachmentIds?: string[]; sessionId?: string; rewindFromSeq?: number },
): Promise<TurnStarted> {
  return invoke("session_turn_start", {
    prompt,
    provider: opts?.provider ?? null,
    model: opts?.model ?? null,
    reasoningEffort: opts?.reasoningEffort ?? null,
    agent: opts?.agent ?? null,
    quality: opts?.quality ?? null,
    attachmentIds: opts?.attachmentIds ?? null,
    sessionId: opts?.sessionId ?? null,
    rewindFromSeq: opts?.rewindFromSeq ?? null,
  });
}

export async function sessionAttachmentPut(name: string, mediaType: string, dataBase64: string, sessionId?: string): Promise<unknown> {
  return invoke("session_attachment_put", { name, mediaType, dataBase64, sessionId: sessionId ?? null });
}
export async function sessionTurnCancel(turnId: string, sessionId?: string): Promise<unknown> {
  return invoke("session_turn_cancel", { turnId, sessionId: sessionId ?? null });
}

export async function sessionRespondApproval(approvalId: string, decision: string, sessionId?: string): Promise<unknown> {
  return invoke("session_respond_approval", { approvalId, decision, sessionId: sessionId ?? null });
}

export async function sessionRespondUserInput(requestId: string, action: string, answers: Record<string, unknown>, sessionId?: string): Promise<unknown> {
  return invoke("session_respond_user_input", { requestId, action, answers, sessionId: sessionId ?? null });
}

export async function windowHide(): Promise<void> { await invoke("window_hide"); }

export async function notificationAttention(sound: boolean): Promise<void> {
  await invoke("notification_attention", { sound });
}

export async function windowExitBackground(): Promise<void> { await invoke("window_exit_background"); }

export async function windowResizeOrigin(): Promise<WindowResizeOrigin> {
  return invoke("window_resize_origin");
}

export async function windowResizeTo(bounds: WindowResizeBounds): Promise<void> {
  await invoke("window_resize_to", { ...bounds });
}

export interface LaunchFlags { smoke: boolean; tray: boolean; capture: boolean; }
export async function launchFlags(): Promise<LaunchFlags> {
  return invoke("launch_flags");
}

export interface AutomationRan { id: string; name: string; sessionId: string; status: string; result: string; notify: string; newChatEachRun: boolean; }
export interface AutomationStarted { id: string; }
export async function automationRunNow(id: string): Promise<void> {
  await invoke("automation_run_now", { id });
}
export async function onAutomationStarted(handler: (p: AutomationStarted) => void): Promise<UnlistenFn> {
  return listen<AutomationStarted>("automation-started", (e) => handler(e.payload));
}
export async function onAutomationRan(handler: (p: AutomationRan) => void): Promise<UnlistenFn> {
  return listen<AutomationRan>("automation-ran", (e) => handler(e.payload));
}

export async function onCloseRequested(handler: () => void): Promise<UnlistenFn> { return listen("kl-close-requested", () => handler()); }

export interface TtsEnded { generation: number; label: string; }
export async function ttsSpeak(text: string, label: string): Promise<void> {
  await invoke("tts_speak", { text, label });
}
export async function ttsStop(): Promise<void> {
  await invoke("tts_stop");
}
export async function onTtsEnded(handler: (event: TtsEnded) => void): Promise<UnlistenFn> {
  return listen<TtsEnded>("tts-ended", (event) => handler(event.payload));
}

export async function homeDir(): Promise<string> {
  return invoke("home_dir");
}

export async function klHomeDir(): Promise<string> {
  return invoke("kl_home_dir");
}

export async function findReadme(workspace?: string): Promise<string | null> {
  return invoke("find_readme", { workspace: workspace ?? "" });
}

export async function appLogWrite(message: string): Promise<void> {
  await invoke("app_log_write", { message });
}

export interface DirEntry {
  name: string;
  path: string;
  isDir: boolean;
  mtime?: number;
  size?: number;
}

export async function directoryExists(path: string): Promise<boolean> {
  return invoke("directory_exists", { path });
}

export async function listDir(path: string): Promise<DirEntry[]> {
  return invoke("list_dir", { path });
}

export async function openExternal(url: string): Promise<void> {
  await invoke("open_external", { url });
}

export async function openPath(path: string, target: "system" | "vscode"): Promise<void> {
  await invoke("open_path", { path, target });
}

export interface BrowserBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BrowserHistory {
  canGoBack: boolean;
  canGoForward: boolean;
  url?: string;
}

export async function browserOpen(url: string, b: BrowserBounds, label = "browser"): Promise<void> {
  await invoke("browser_open", { label, url, ...b });
}

export async function browserNavigate(url: string, label = "browser"): Promise<void> {
  await invoke("browser_navigate", { label, url });
}

export async function browserSetBounds(b: BrowserBounds, label = "browser"): Promise<void> {
  await invoke("browser_set_bounds", { label, ...b });
}

export async function browserSetVisible(visible: boolean, label = "browser"): Promise<void> {
  await invoke("browser_set_visible", { label, visible });
}

export async function browserReload(label = "browser"): Promise<void> {
  await invoke("browser_reload", { label });
}

export async function browserBack(label = "browser"): Promise<void> {
  await invoke("browser_back", { label });
}

export async function browserForward(label = "browser"): Promise<void> {
  await invoke("browser_forward", { label });
}

export async function browserHistory(label = "browser"): Promise<BrowserHistory> {
  return invoke("browser_history", { label });
}

export interface BrowserNavigationEvent {
  label: string;
  url: string;
}

export interface BrowserTitleEvent {
  label: string;
  title: string;
}

export interface BrowserLoadingEvent {
  label: string;
  loading: boolean;
}

export interface BrowserErrorEvent {
  label: string;
  url: string;
}

export async function onBrowserNavigation(
  handler: (event: BrowserNavigationEvent) => void,
): Promise<UnlistenFn> {
  return listen<BrowserNavigationEvent>("browser-navigation", (event) => handler(event.payload));
}

export async function onBrowserTitle(
  handler: (event: BrowserTitleEvent) => void,
): Promise<UnlistenFn> {
  return listen<BrowserTitleEvent>("browser-title", (event) => handler(event.payload));
}

export async function onBrowserLoading(
  handler: (event: BrowserLoadingEvent) => void,
): Promise<UnlistenFn> {
  return listen<BrowserLoadingEvent>("browser-loading", (event) => handler(event.payload));
}

export async function onBrowserError(
  handler: (event: BrowserErrorEvent) => void,
): Promise<UnlistenFn> {
  return listen<BrowserErrorEvent>("browser-error", (event) => handler(event.payload));
}

export async function browserClose(label = "browser"): Promise<void> {
  await invoke("browser_close", { label });
}

export async function openNewWindow(): Promise<void> {
  await invoke("open_new_window");
}
export async function termCreate(cwd: string, cols: number, rows: number, shell?: string): Promise<string> {
  return invoke("term_create", { cwd, cols, rows, shell: shell ?? null });
}
export async function termWrite(id: string, data: string): Promise<void> {
  await invoke("term_write", { id, data });
}
export async function termResize(id: string, cols: number, rows: number): Promise<void> {
  await invoke("term_resize", { id, cols, rows });
}
export async function termClose(id: string): Promise<void> {
  await invoke("term_close", { id });
}
export async function onTermOutput(
  handler: (id: string, data: string) => void,
): Promise<UnlistenFn> {
  return listen<{ id: string; data: string }>("term-output", (e) => handler(e.payload.id, e.payload.data));
}
export async function onTermExit(handler: (id: string) => void): Promise<UnlistenFn> {
  return listen<{ id: string }>("term-exit", (e) => handler(e.payload.id));
}

export async function stateExportBackup(targetPath: string): Promise<void> {
  await invoke("state_export_backup", { targetPath });
}

export async function stateImportBackup(sourcePath: string): Promise<void> {
  await invoke("state_import_backup", { sourcePath });
}

export async function fileRead(path: string): Promise<string> {
  return invoke("file_read", { path });
}

export async function fileReadOptional(path: string): Promise<string | null> {
  return invoke("file_read_optional", { path });
}
export async function fileWrite(path: string, content: string): Promise<void> {
  await invoke("file_write", { path, content });
}
export async function fileCreate(path: string, isDir: boolean): Promise<void> {
  await invoke("file_create", { path, isDir });
}
export async function fileDelete(path: string): Promise<void> {
  await invoke("file_delete", { path });
}
export async function fileRename(from: string, to: string): Promise<void> {
  await invoke("file_rename", { from, to });
}
export async function fileCopy(from: string, to: string): Promise<void> {
  await invoke("file_copy", { from, to });
}
export async function readFileBase64(path: string): Promise<string> {
  return invoke("read_file_base64", { path });
}
export async function dirSize(path: string): Promise<number> {
  return invoke("dir_size", { path });
}
export interface GitEntry { status: string; path: string; }
export async function gitStatus(workspace: string): Promise<{ branch: string; entries: GitEntry[] }> {
  return invoke("git_status", { workspace });
}
export interface WorktreeEntry { path: string; head: string; branch: string; bare: boolean; detached: boolean; prunable: string; }
export async function gitWorktreeList(workspace: string): Promise<WorktreeEntry[]> {
  return invoke("git_worktree_list", { workspace });
}
export async function gitWorktreeCreate(
  workspace: string, branch: string, root: string, name: string, fetchBefore: boolean,
): Promise<{ path: string; branch: string }> {
  return invoke("git_worktree_create", { workspace, branch, root, name, fetchBefore });
}
export async function gitWorktreeRemove(workspace: string, path: string): Promise<void> {
  await invoke("git_worktree_remove", { workspace, path });
}
export interface ImportCandidate { kind: string; source: string; name: string; path: string; }
export async function importScan(home: string): Promise<ImportCandidate[]> {
  return invoke("import_scan", { home });
}
export async function importApply(kind: string, src: string, workspace: string): Promise<string> {
  return invoke("import_apply", { kind, src, workspace });
}
export interface PrItem {
  number: number;
  title: string;
  url: string;
  isDraft: boolean;
  author?: { login?: string };
}
export async function prList(workspace: string): Promise<PrItem[]> {
  return invoke("pr_list", { workspace });
}
export async function prDiff(workspace: string, number: number): Promise<string> {
  return invoke("pr_diff", { workspace, number });
}
