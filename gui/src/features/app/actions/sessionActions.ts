import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  directoryExists, fileRead, fileReadOptional, fileWrite, permissionsGet, sessionArchive, sessionCompact, sessionCreate,
  sessionDelete, sessionFork, sessionHistory, sessionList, sessionRename, sessionSwitch, sessionTurnCancel,
  turnCancelForSession,
} from "../../../core";
import { applyCoreConnectionInfo } from "./coreActions";
import { collapseAttachmentPrompt } from "../../../domain/attachments";
import { buildConversationShareText } from "../../../domain/chatTranscript";
import {
  reorderWorkspaceSessions, reorderWorkspaces, replaceWorkspacePath, sameWorkspace, selectAutoArchiveSessions, sortSessions, sortWorkspaceSessions,
  toggleWorkspacePin, workspaceName,
} from "../../../domain/sidebar";
import { parseHistoryMessages } from "../../../lib/coreEvents";
import { asArray, asRecord, bool, num, str } from "../../../lib/parse";
import type { Msg, SessionRow } from "../../../lib/model";
import { t } from "../../../i18n";
import { useAppStore, type PermissionMode } from "../../../state/appStore";
import { sessionRef, setActiveSessionId, setTurnId, turnIdRef } from "../../../state/runtime";
import { focusComposer } from "../focusComposer";

function translator() {
  const lang = useAppStore.getState().lang;
  return (zh: string) => t(zh, lang);
}

function cleanTitle(value: string, fallback = ""): string {
  const clean = value.replace(/\s+/g, " ").trim();
  if (!clean) return fallback;
  return clean.length <= 48 ? clean : clean.slice(0, 47) + "…";
}

function titleFromPrompt(prompt: string): string {
  const T = translator();
  return cleanTitle(prompt, T("新会话")) || T("新会话");
}

function sessionFromCore(raw: unknown, saved: SessionRow | undefined, fallbackWorkspace: string): SessionRow | null {
  const row = asRecord(raw);
  const id = str(row, "id", "session_id");
  if (!id) return null;
  const T = translator();
  const prompt = str(row, "task", "prompt", "last_message", "lastMessage");
  const title = str(row, "title", "name") || cleanTitle(prompt, saved?.title || T("新会话"));
  const workspace = str(row, "workspace", "workspace_path", "cwd") || saved?.workspace || fallbackWorkspace;
  const preview = str(row, "last_message", "lastMessage") || saved?.preview;
  return {
    ...saved,
    id,
    title,
    workspace,
    preview,
    archived: bool(row, "archived", saved?.archived ?? false),
    createdAt: str(row, "created_at", "createdAt") || saved?.createdAt,
    updatedAt: str(row, "updated_at", "updatedAt") || saved?.updatedAt,
  };
}

function buildSessionMarkdown(session: SessionRow | undefined, workspace: string, msgs: Msg[]): string {
  const title = session?.title || translator()("KL 会话");
  const lines = [`# ${title}`, "", `> ${workspace || "—"}`, ""];
  for (const message of msgs) {
    if (message.role === "user") {
      lines.push("## User", "", collapseAttachmentPrompt(message.text), "");
    } else if (message.role === "tool") {
      if (message.text || message.toolOutput || message.toolDiff) {
        lines.push(`### Tool · ${message.toolName || "tool"}`, "");
        if (message.toolSummary || message.text) lines.push(message.toolSummary || message.text, "");
        if (message.toolOutput) lines.push("```text", message.toolOutput, "```", "");
        if (message.toolDiff) lines.push("```diff", message.toolDiff, "```", "");
      }
    } else if (message.kind === "reasoning") {
      lines.push("<details><summary>Reasoning</summary>", "", message.text, "", "</details>", "");
    } else if (message.text) {
      lines.push("## KL", "", message.text, "");
    }
  }
  return lines.join("\n").trim() + "\n";
}

async function cancelActiveTurn(): Promise<void> {
  const state = useAppStore.getState();
  if (!state.busy) return;
  const sessionId = sessionRef.current;
  if (sessionId) {
    try {
      if (turnIdRef.current) await sessionTurnCancel(turnIdRef.current, sessionId);
      else await turnCancelForSession(sessionId);
    } catch {
      // Navigating away must not be blocked by a best-effort cancellation.
    }
  }
  setTurnId(null);
}

function activeSessionRow(): SessionRow | undefined {
  const state = useAppStore.getState();
  return state.sessions.find((session) => session.id === state.activeSession);
}

async function loadSessionHistory(sessionId: string): Promise<void> {
  try {
    const history = await sessionHistory(sessionId, 100);
    const messages = parseHistoryMessages<Msg & { role: string; text: string }>(history);
    if (useAppStore.getState().activeSession !== sessionId) return;
    useAppStore.getState().patch({ msgs: messages as Msg[], historyLoading: false });
  } catch {
    if (useAppStore.getState().activeSession === sessionId) {
      useAppStore.getState().patch({ msgs: [], historyLoading: false });
    }
  }
}

export async function reloadActiveSessionHistory(): Promise<void> {
  const sessionId = useAppStore.getState().activeSession;
  if (sessionId) await loadSessionHistory(sessionId);
}

export async function loadSessions(): Promise<SessionRow[]> {
  const state = useAppStore.getState();
  try {
    const result = await sessionList();
    const byId = new Map<string, SessionRow>();
    for (const saved of state.sessions) byId.set(saved.id, saved);
    const activeWorkspace = state.workspace || state.home || "";
    for (const raw of asArray(result, "sessions")) {
      const row = asRecord(raw);
      const id = str(row, "id", "session_id");
      if (!id || id === useAppStore.getState().ephemeralSessionId) continue;
      const next = sessionFromCore(raw, byId.get(id), activeWorkspace);
      if (next) byId.set(id, next);
    }
    const sessions = [...byId.values()].sort((a, b) =>
      (b.updatedAt || "").localeCompare(a.updatedAt || "") || a.title.localeCompare(b.title));
    useAppStore.getState().setSessions(sessions);
    return sessions;
  } catch {
    return state.sessions;
  }
}

async function syncPermissionModeFromCore(): Promise<void> {
  const result = await permissionsGet().catch(() => null);
  if (!result) return;
  const approvalMode = str(result, "approval_mode");
  const mode: PermissionMode | null = approvalMode === "dontAsk" ? "full"
    : approvalMode === "auto" || approvalMode === "acceptEdits" ? "auto"
      : approvalMode === "ask" || approvalMode === "plan" || approvalMode === "read-only" ? "ask"
        : null;
  const state = useAppStore.getState();
  if (mode && state.permissionMode !== mode) state.patch({ permissionMode: mode });
}

export async function openSession(session: SessionRow, options: { focus?: boolean } = {}): Promise<void> {
  await cancelActiveTurn();
  const store = useAppStore.getState();
  store.patch({
    page: "chat",
    settingsOpen: false,
    activeSession: session.id,
    ephemeralDraft: false,
    ephemeralSessionId: null,
    msgs: [],
    historyLoading: true,
    draft: "",
    attachments: [],
    busy: false,
    turnStartedAt: null,
    queuedPrompts: [],
    pendingApproval: null,
    pendingInput: null,
    inputAnswers: {},
    connectErr: "",
    coreReadOnly: false,
    coreBannerText: "",
  });
  setActiveSessionId(session.id);
  setTurnId(null);
  useAppStore.getState().upsertSession({ ...session, unread: false });
  const switched = await sessionSwitch(session.id)
    .then((snapshot) => { applyCoreConnectionInfo(snapshot); return true; })
    .catch(() => false);
  if (switched) await syncPermissionModeFromCore();
  await loadSessionHistory(session.id);
  if (options.focus !== false) focusComposer();
}

export async function newSession(ephemeral = false): Promise<void> {
  const state = useAppStore.getState();
  if (!ephemeral && !state.activeSession && !state.ephemeralDraft) {
    state.patch({ page: "chat", settingsOpen: false });
    focusComposer();
    return;
  }
  await cancelActiveTurn();
  setActiveSessionId(null);
  setTurnId(null);
  useAppStore.getState().startDraftSession(ephemeral);
  useAppStore.getState().patch({
    page: "chat",
    settingsOpen: false,
    msgs: [],
    historyLoading: false,
    draft: "",
    attachments: [],
    busy: false,
    turnStartedAt: null,
    queuedPrompts: [],
    pendingApproval: null,
    pendingInput: null,
    inputAnswers: {},
    connectErr: "",
    coreReadOnly: false,
    coreBannerText: "",
  });
  focusComposer();
}

export async function openWorkspaceDialog(): Promise<string | null> {
  const picked = await openDialog({ directory: true, multiple: false }).catch(() => null);
  if (typeof picked !== "string" || !picked) return null;
  const clean = picked.replace(/[\\/]+$/, "") || picked;
  const state = useAppStore.getState();
  const existing = state.workspaces.find((workspace) => sameWorkspace(workspace.path, clean));
  if (!existing) {
    state.upsertWorkspace({
      id: clean,
      name: workspaceName(clean),
      path: clean,
      isExpanded: state.mode === "work",
      isPinned: false,
      sessions: [],
    });
  }
  await selectWorkspace(existing?.path ?? clean);
  return clean;
}

export function openCreateProjectDialog(): void {
  useAppStore.getState().patch({ createProjectOpen: true });
}

export async function chooseProjectSourcePath(): Promise<string | null> {
  const picked = await openDialog({ directory: true, multiple: false }).catch(() => null);
  return typeof picked === "string" && picked.trim() ? picked.trim() : null;
}

export async function createProject(name: string, sourcePath: string): Promise<string | null> {
  const state = useAppStore.getState();
  const projectName = name.trim();
  const rawPath = sourcePath.trim();
  const cleanPath = rawPath.replace(/[\\/]+$/, "") || rawPath;
  if (!projectName || !cleanPath || /[\x00-\x1f]/.test(projectName) || /[\x00-\x1f]/.test(cleanPath)) {
    return translator()("请检查项目名称和源文件夹。");
  }
  if (state.workspaces.some((workspace) => sameWorkspace(workspace.path, cleanPath))) {
    return translator()("该文件夹已经是一个项目。");
  }
  const remote = Boolean(state.remoteCoreEndpoint.trim());
  if (!remote && !(await directoryExists(cleanPath).catch(() => false))) {
    return translator()("项目目录不存在。");
  }
  state.upsertWorkspace({
    id: cleanPath,
    name: projectName,
    path: cleanPath,
    isExpanded: state.mode === "work",
    isPinned: false,
    sessions: [],
  });
  state.patch({ createProjectOpen: false });
  await selectWorkspace(cleanPath);
  return null;
}

export function openSessionDeleteDialog(session: SessionRow): void {
  useAppStore.getState().patch({ sessionDeleteTarget: session });
}

export async function chooseWorkspaceSourcePath(): Promise<void> {
  if (!useAppStore.getState().workspaceRename) return;
  const picked = await openDialog({ directory: true, multiple: false }).catch(() => null);
  if (typeof picked === "string" && picked.trim()) setWorkspaceSourcePath(picked);
}

export function setWorkspaceSourcePath(path: string): boolean {
  const state = useAppStore.getState();
  const pending = state.workspaceRename;
  const raw = path.trim();
  const clean = raw.replace(/[\\/]+$/, "") || raw;
  if (!pending || !clean) return false;
  const oldPath = pending.path;
  const workspaces = replaceWorkspacePath(state.workspaces, oldPath, clean);
  if (!workspaces) {
    state.showToast(translator()("该文件夹已经是一个项目。"), true);
    return false;
  }
  const moveSessions = (rows: SessionRow[]) => rows.map((session) =>
    sameWorkspace(session.workspace, oldPath) ? { ...session, workspace: clean } : session);
  state.patch({
    workspaces: workspaces.map((workspace) => ({
      ...workspace,
      sessions: workspace.sessions ? moveSessions(workspace.sessions) : workspace.sessions,
    })),
    sessions: moveSessions(state.sessions),
    workspace: sameWorkspace(state.workspace, oldPath) ? clean : state.workspace,
    workspaceRename: { ...pending, path: clean },
  });
  return true;
}

export async function selectWorkspace(path: string): Promise<void> {
  if (!path) return;
  const state = useAppStore.getState();
  if (sameWorkspace(path, state.workspace) && state.activeSession) {
    useAppStore.getState().patch({
      page: "chat",
      settingsOpen: false,
      workspaces: state.workspaces.map((workspace) => sameWorkspace(workspace.path, path)
        ? { ...workspace, isExpanded: workspace.isExpanded === false }
        : workspace),
    });
    return;
  }

  await cancelActiveTurn();
  const store = useAppStore.getState();
  if (!store.workspaces.some((workspace) => sameWorkspace(workspace.path, path))) {
    store.upsertWorkspace({
      id: path,
      name: workspaceName(path),
      path,
      isExpanded: store.mode === "work",
      isPinned: false,
      sessions: [],
    });
  } else {
    store.patch({
      workspaces: store.workspaces.map((workspace) => sameWorkspace(workspace.path, path)
        ? { ...workspace, isExpanded: true }
        : workspace),
    });
  }
  store.setWorkspace(path);

  const current = useAppStore.getState();
  const latest = sortSessions(
    current.sessions.filter((session) => !session.archived && sameWorkspace(session.workspace, path)),
    current.sessionSort,
  )[0];
  if (latest) {
    await openSession(latest);
  } else {
    setActiveSessionId(null);
    setTurnId(null);
    const after = useAppStore.getState();
    after.startDraftSession(false);
    after.patch({
      page: "chat",
      settingsOpen: false,
      msgs: [],
      historyLoading: false,
      draft: "",
      attachments: [],
      busy: false,
      turnStartedAt: null,
      pendingApproval: null,
      pendingInput: null,
      inputAnswers: {},
      queuedPrompts: [],
      connectErr: "",
      coreReadOnly: false,
      coreBannerText: "",
    });
  }
  await loadSessions();
  if (!latest) focusComposer();
}

export async function newWorkspaceSession(path: string): Promise<void> {
  if (!path) return;
  await cancelActiveTurn();
  const store = useAppStore.getState();
  if (!store.workspaces.some((workspace) => sameWorkspace(workspace.path, path))) {
    store.upsertWorkspace({
      id: path,
      name: workspaceName(path),
      path,
      isExpanded: true,
      isPinned: false,
      sessions: [],
    });
  } else {
    store.patch({
      workspaces: store.workspaces.map((workspace) => sameWorkspace(workspace.path, path)
        ? { ...workspace, isExpanded: true }
        : workspace),
    });
  }
  setActiveSessionId(null);
  setTurnId(null);
  const after = useAppStore.getState();
  after.setWorkspace(path);
  after.startDraftSession(false);
  after.patch({
    page: "chat",
    settingsOpen: false,
    msgs: [],
    historyLoading: false,
    draft: "",
    attachments: [],
    busy: false,
    turnStartedAt: null,
    pendingApproval: null,
    pendingInput: null,
    inputAnswers: {},
    queuedPrompts: [],
    connectErr: "",
  });
  focusComposer();
}

export function updateWorkspaceExpanded(path: string, expanded: boolean): void {
  const state = useAppStore.getState();
  state.patch({
    workspaces: state.workspaces.map((workspace) => sameWorkspace(workspace.path, path)
      ? { ...workspace, isExpanded: expanded }
      : workspace),
  });
}

export function toggleWorkspacePinned(path: string): void {
  const state = useAppStore.getState();
  state.patch({ workspaces: toggleWorkspacePin(state.workspaces, path) });
}

export function moveWorkspace(path: string, targetIndex: number): void {
  const state = useAppStore.getState();
  state.patch({ workspaces: reorderWorkspaces(state.workspaces, path, targetIndex) });
}

export function moveSessionWithinWorkspace(sessionId: string, workspace: string, targetIndex: number): void {
  const state = useAppStore.getState();
  const sorted = sortWorkspaceSessions(
    state.sessions.filter((session) => !session.archived && sameWorkspace(session.workspace, workspace)),
    state.sessionSort,
  );
  const dragged = sorted.find((session) => session.id === sessionId);
  if (!dragged) return;

  const pinned = (session: SessionRow) => session.pinned === true || state.pinnedIds.includes(session.id);
  const visibleRemaining = sorted.filter((session) => session.id !== sessionId && !pinned(session));
  const remaining = sorted.filter((session) => session.id !== sessionId);
  const insertion = Math.max(0, Math.min(visibleRemaining.length, targetIndex));
  let fullInsertion: number;
  if (visibleRemaining.length === 0) {
    fullInsertion = remaining.length;
  } else if (insertion <= 0) {
    fullInsertion = remaining.findIndex((session) => session.id === visibleRemaining[0].id);
  } else if (insertion >= visibleRemaining.length) {
    fullInsertion = remaining.findIndex((session) => session.id === visibleRemaining[visibleRemaining.length - 1].id) + 1;
  } else {
    fullInsertion = remaining.findIndex((session) => session.id === visibleRemaining[insertion].id);
  }
  if (fullInsertion < 0) fullInsertion = remaining.length;
  const ordered = [...remaining.slice(0, fullInsertion), dragged, ...remaining.slice(fullInsertion)];
  state.patch({
    sessions: reorderWorkspaceSessions(state.sessions, workspace, ordered.map((session) => session.id)),
  });
}

export async function archiveWorkspaceChats(path: string): Promise<void> {
  const state = useAppStore.getState();
  const targets = state.sessions.filter((session) => !session.archived && sameWorkspace(session.workspace, path));
  if (targets.length === 0) return;
  try {
    await Promise.all(targets.map((session) => sessionArchive(session.id, true)));
    const after = useAppStore.getState();
    after.patch({
      sessions: after.sessions.map((session) => sameWorkspace(session.workspace, path)
        ? { ...session, archived: true, unread: false }
        : session),
    });
    if (targets.some((session) => session.id === sessionRef.current)) {
      setActiveSessionId(null);
      setTurnId(null);
      useAppStore.getState().patch({
        msgs: [],
        historyLoading: false,
        draft: "",
        attachments: [],
        busy: false,
        queuedPrompts: [],
        pendingApproval: null,
        pendingInput: null,
      });
    }
    await loadSessions();
  } catch (error) {
    useAppStore.getState().showToast(error instanceof Error ? error.message : String(error), true);
  }
}

export async function removeWorkspace(path: string): Promise<void> {
  const state = useAppStore.getState();
  if (state.workspaces.length <= 1) {
    state.showToast(translator()("至少保留一个项目"), true);
    return;
  }
  const remaining = state.workspaces.filter((workspace) => !sameWorkspace(workspace.path, path));
  const wasActive = sameWorkspace(state.workspace, path);
  state.patch({
    workspaces: remaining,
    sessions: state.sessions.filter((session) => !sameWorkspace(session.workspace, path)),
  });
  if (wasActive) {
    const next = remaining[0];
    if (next) await selectWorkspace(next.path);
  }
}

export function openWorkspaceRename(path: string): void {
  const workspace = useAppStore.getState().workspaces.find((item) => sameWorkspace(item.path, path));
  if (!workspace) return;
  useAppStore.getState().patch({
    workspaceRename: { id: workspace.id || workspace.path, path: workspace.path, name: workspace.name },
  });
}

export function confirmWorkspaceRename(name: string): void {
  const state = useAppStore.getState();
  const pending = state.workspaceRename;
  const clean = name.trim().slice(0, 80);
  if (!pending || !clean) return;
  state.patch({
    workspaces: state.workspaces.map((workspace) => sameWorkspace(workspace.path, pending.path)
      ? { ...workspace, name: clean }
      : workspace),
    workspaceRename: null,
  });
}

export async function openAgentsEditor(path: string, hint: string): Promise<void> {
  let draft = "";
  let status = "";
  let error = false;
  try {
    draft = (await fileReadOptional(path)) ?? "";
  } catch (cause) {
    error = true;
    status = `${translator()("无法读取 AGENTS.md：")}${cause instanceof Error ? cause.message : String(cause)}`;
  }
  useAppStore.getState().patch({ agentsEditor: { path, hint, draft, status, error } });
}
export async function saveAgentsEditor(): Promise<void> {
  const state = useAppStore.getState();
  const editor = state.agentsEditor;
  if (!editor) return;
  if (editor.draft.length > 64 * 1024) {
    state.patch({ agentsEditor: { ...editor, status: translator()("AGENTS.md 不能超过 64 KiB。"), error: true } });
    return;
  }
  try {
    await fileWrite(editor.path, editor.draft);
    useAppStore.getState().patch({
      agentsEditor: { ...editor, status: translator()("已保存。下一个回合生效。"), error: false },
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    useAppStore.getState().patch({
      agentsEditor: { ...editor, status: `${translator()("保存失败：")}${message}`, error: true },
    });
  }
}
export async function ensureSession(workspace: string, titleHint = ""): Promise<string> {
  const current = sessionRef.current;
  if (current) return current;
  const created = await sessionCreate(workspace);
  applyCoreConnectionInfo(created);
  const id = created.session_id;
  if (!id) throw new Error("session.create: missing session_id");
  sessionRef.current = id;
  const store = useAppStore.getState();
  store.setActiveSession(id);
  const now = new Date().toISOString();
  if (store.ephemeralDraft) {
    store.patch({ ephemeralSessionId: id });
  } else {
    store.upsertSession({
      id,
      title: titleFromPrompt(titleHint),
      workspace,
      createdAt: now,
      updatedAt: now,
    });
  }
  return id;
}

export async function renameSession(session: SessionRow, title: string): Promise<boolean> {
  const clean = title.trim();
  if (!clean) return false;
  try {
    await sessionRename(session.id, clean);
    useAppStore.getState().upsertSession({ ...session, title: clean, updatedAt: new Date().toISOString() });
    return true;
  } catch (error) {
    useAppStore.getState().showToast(error instanceof Error ? error.message : String(error), true);
    return false;
  }
}

export async function archiveSession(session: SessionRow, archived: boolean): Promise<void> {
  try {
    await sessionArchive(session.id, archived);
    useAppStore.getState().upsertSession({ ...session, archived });
    if (archived && sessionRef.current === session.id) {
      setActiveSessionId(null);
      setTurnId(null);
      useAppStore.getState().patch({
        msgs: [],
        pendingApproval: null,
        pendingInput: null,
        queuedPrompts: [],
        busy: false,
      });
    }
    await loadSessions();
  } catch (error) {
    useAppStore.getState().showToast(error instanceof Error ? error.message : String(error), true);
  }
}
export async function archiveStaleSessions(days: number): Promise<void> {
  if (days <= 0) return;
  const state = useAppStore.getState();
  const stale = selectAutoArchiveSessions(state.sessions, Date.now() - days * 86_400_000, state.activeSession);
  let archived = 0;
  for (const session of stale) {
    try {
      await sessionArchive(session.id, true);
      useAppStore.getState().upsertSession({ ...session, archived: true });
      archived += 1;
    } catch {
      // A chat that moved or disappeared in Core stays untouched.
    }
  }
  if (archived > 0) await loadSessions();
}

export async function deleteSession(session: SessionRow): Promise<void> {
  try {
    await sessionDelete(session.id);
    useAppStore.getState().removeSession(session.id);
    if (sessionRef.current === session.id) {
      sessionRef.current = null;
      setActiveSessionId(null);
      setTurnId(null);
      useAppStore.getState().patch({ msgs: [], draft: "", attachments: [], busy: false, queuedPrompts: [] });
    }
  } catch (error) {
    useAppStore.getState().showToast(error instanceof Error ? error.message : String(error), true);
  }
}

export async function forkActiveSession(): Promise<void> {
  const state = useAppStore.getState();
  if (state.busy) return;
  const active = activeSessionRow();
  if (!active || !state.activeSession) {
    state.showToast(translator()("请先打开一个 KL Core 会话，再复制为分支。"), true);
    return;
  }
  try {
    const result = await sessionFork(active.id);
    const newId = str(asRecord(result), "session_id", "id");
    if (!newId) throw new Error(translator()("KL Core 没有返回新会话 ID。"));
    const now = new Date().toISOString();
    const fork: SessionRow = {
      ...active,
      id: newId,
      title: `${active.title} · ${translator()("分支")}`,
      createdAt: now,
      updatedAt: now,
      pinned: false,
      unread: false,
    };
    state.upsertSession(fork);
    await loadSessions();
    await openSession(useAppStore.getState().sessions.find((item) => item.id === newId) ?? fork);
  } catch (error) {
    state.showToast(translator()("复制会话失败：") + (error instanceof Error ? error.message : String(error)), true);
  }
}

export async function compactActiveSession(): Promise<void> {
  const state = useAppStore.getState();
  if (state.busy) return;
  const active = activeSessionRow();
  if (!active || !state.activeSession) {
    state.showToast(translator()("当前没有打开的 KL Core 会话。"), true);
    return;
  }
  try {
    const result = asRecord(await sessionCompact(active.id));
    const omitted = num(result.omitted_messages);
    await openSession(active);
    const summary = omitted > 0
      ? `${translator()("上下文已压缩（省略")} ${omitted} ${translator()("条消息）")}`
      : translator()("上下文已压缩");
    const current = useAppStore.getState();
    current.patch({
      msgs: [...current.msgs, {
        role: "tool",
        text: summary,
        toolName: "context",
        toolStatus: "done",
        toolSummary: summary,
      }],
    });
  } catch (error) {
    state.showToast(translator()("压缩上下文失败：") + (error instanceof Error ? error.message : String(error)), true);
  }
}

export function togglePin(id: string): void {
  const state = useAppStore.getState();
  const pinned = state.pinnedIds.includes(id);
  const pinnedIds = pinned ? state.pinnedIds.filter((item) => item !== id) : [id, ...state.pinnedIds];
  state.patch({
    pinnedIds,
    sessions: state.sessions.map((session) => session.id === id ? { ...session, pinned: !pinned } : session),
  });
}

export function setPinnedOrder(ids: string[]): void {
  const state = useAppStore.getState();
  state.patch({
    pinnedIds: ids,
    sessions: state.sessions.map((session) => {
      const index = ids.indexOf(session.id);
      return index >= 0 ? { ...session, pinned: true, pinnedOrder: index } : session;
    }),
  });
}

export async function selectAdjacentSession(delta: number): Promise<void> {
  const state = useAppStore.getState();
  const visible = state.sessions.filter((session) => !session.archived);
  if (visible.length === 0) return;
  const index = visible.findIndex((session) => session.id === sessionRef.current);
  const nextIndex = index < 0
    ? (delta >= 0 ? 0 : visible.length - 1)
    : (index + delta + visible.length) % visible.length;
  await openSession(visible[nextIndex]);
}

export function markSessionUnread(id: string, unread = true): void {
  const current = useAppStore.getState().sessions.find((session) => session.id === id);
  if (!current) return;
  useAppStore.getState().upsertSession({ ...current, unread });
}

export async function exportActiveSession(): Promise<void> {
  const state = useAppStore.getState();
  const active = activeSessionRow();
  if (!active) {
    state.showToast(translator()("当前没有打开的 KL Core 会话。"), true);
    return;
  }
  const markdown = buildSessionMarkdown(active, state.workspace, state.msgs);
  const suggested = active.title.replace(/[<>:"/\\|?*\x00-\x1f]/g, "_").slice(0, 60) + ".md";
  try {
    const path = await saveDialog({
      title: translator()("导出会话"),
      defaultPath: suggested,
      filters: [{ name: "Markdown", extensions: ["md"] }],
    });
    if (!path) return;
    await fileWrite(path, markdown);
    state.showToast(path);
  } catch (error) {
    state.showToast(error instanceof Error ? error.message : String(error), true);
  }
}

export async function shareActiveSession(): Promise<boolean> {
  const state = useAppStore.getState();
  const active = activeSessionRow();
  if (!active) return false;
  const text = buildConversationShareText(state.msgs, translator()("用户："));
  if (!text) return false;
  try {
    await navigator.clipboard.writeText(text);
    state.showToast(translator()("会话已复制到剪贴板"));
    return true;
  } catch (error) {
    state.showToast(error instanceof Error ? error.message : String(error), true);
    return false;
  }
}
