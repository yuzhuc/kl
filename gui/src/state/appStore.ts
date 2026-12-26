import { create } from "zustand";
import { clampedSidebar, clampedTerminalSize, terminalSizeForPositionChange } from "../domain/layout";
import type { ReviewFindingRow } from "../domain/review";
import { clearWorkspaceSessionOrder } from "../domain/sidebar";
import { resolveLanguage, resolveLanguagePreference, type Lang } from "../i18n";
import {
  SETTINGS_PANES,
  type ModelRow, type Msg, type Page, type Pane, type PluginRow,
  type ProviderRow, type RightPanelTab, type SessionRow,
} from "../lib/model";
import type {
  AutomationItem, LibraryItemState, ProviderProfileState, ReviewPrState, UiState, WorkspaceState,
} from "../lib/uiState";

export type ThemeMode = "dark" | "light" | "system";
export type EffectiveTheme = "dark" | "light";
export type MotionMode = "system" | "on" | "off";
export type PermissionMode = "ask" | "auto" | "full";

let toastSequence = 0;
export interface ToastState {
  id: number;
  text: string;
  err: boolean;
}

export interface PendingApproval {
  approval_id: string;
  tool: string;
  action: string;
  resource: string;
  reason: string;
  args: string;
  summary: string;
}

export interface PendingInput {
  request_id: string;
  title: string;
  questions: Array<{
    id?: string;
    question?: string;
    multiple?: boolean;
    options?: Array<{ label?: string; description?: string }>;
  }>;
}

export interface Attachment {
  name: string;
  path: string;
  content?: string;
  size?: number;
}

export interface QueuedPrompt {
  prompt: string;
  attachments: Attachment[];
}

export interface BrowserHistoryState {
  canGoBack: boolean;
  canGoForward: boolean;
}

export interface AppState {
  // Appearance and settings
  lang: Lang;
  languagePreference: "system" | Lang;
  themeMode: ThemeMode;
  effectiveTheme: EffectiveTheme;
  fontSize: number;
  codeFontSize: number;
  uiFontIndex: number;
  contentFontIndex: number;
  codeFontIndex: number;
  uiFontWeightIndex: number;
  contentFontWeightIndex: number;
  codeFontWeightIndex: number;
  contrast: number;
  separateThemeSettings: boolean;
  accentColor: string;
  lightAccentColor: string;
  darkAccentColor: string;
  lightContrast: number;
  darkContrast: number;
  translucentSidebar: boolean;
  compressHistory: boolean;
  usePointerCursor: boolean;
  reduceMotion: MotionMode;
  motionOn: boolean;

  // Shell and navigation
  home: string;
  klHome: string;
  workspace: string;
  workspaces: WorkspaceState[];
  connected: boolean;
  connectErr: string;
  coreVersion: string;
  protocolVersion: number;
  coreReadOnly: boolean;
  coreBannerText: string;
  coreReconnecting: boolean;
  bootStage: number;
  splashOn: boolean;
  splashDone: boolean;
  page: Page;
  mode: "chat" | "work";
  settingsOpen: boolean;
  pane: Pane;
  settingsSearch: string;
  lastSettingsPane: Pane;

  // Pane layout and right panel
  sidebarOpen: boolean;
  sidebarW: number;
  rightOpen: boolean;
  terminalPosition: "bottom" | "right";
  terminalPanelSize: number;
  showTerminalPanelControl: boolean;
  rightTabs: RightPanelTab[];
  activeRightTabId: string;
  browserHistory: Record<string, BrowserHistoryState>;

  // Chat
  sessions: SessionRow[];
  activeSession: string | null;
  ephemeralDraft: boolean;
  ephemeralSessionId: string | null;
  msgs: Msg[];
  historyLoading: boolean;
  draft: string;
  busy: boolean;
  turnStartedAt: number | null;
  attachments: Attachment[];
  queuedPrompts: QueuedPrompt[];
  pendingApproval: PendingApproval | null;
  pendingInput: PendingInput | null;
  inputAnswers: Record<string, string[]>;

  // Data loaded from Core
  endpoint: string;
  model: string;
  permissionMode: PermissionMode;
  effort: string;
  modelChoice: string;
  modelReasoningEfforts: Record<string, string>;
  qualityMode: string;
  agentPreset: string;
  allModels: ModelRow[];
  providers: ProviderRow[];
  plugins: PluginRow[];
  skills: Array<{ name: string; description?: string; path?: string; isSystem?: boolean }>;
  automations: AutomationItem[];
  libraryItems: LibraryItemState[];
  reviewPrs: ReviewPrState[];
  providerProfiles: Record<string, ProviderProfileState>;

  // Sidebar and page preferences
  pinnedIds: string[];
  pinnedSort: "manual" | "recent";
  sidebarMode: "grouped" | "merged";
  sessionSort: "updated" | "created";
  projectSectionOpen: boolean;
  pinnedOpen: boolean;
  recentOpen: boolean;
  marketplaces: string[];

  // Persisted preferences
  fullAccessWarningDismissed: boolean;
  notificationFilter: string;
  sendShortcut: "enter" | "ctrlEnter";
  closeWindowAction: "always" | "shortcut" | "never";
  fileOpenTarget: "system" | "vscode";
  launchAtLogin: boolean;
  autoArchiveDays: number;
  turnNotifications: "unfocused" | "always" | "never";
  approvalNotifications: boolean;
  questionNotifications: boolean;
  automationNotifications: boolean;
  notificationSound: boolean;
  showContextUsage: boolean;
  numberShortcuts: boolean;
  shortcutBindings: Record<string, string>;
  diffMarkerMode: "color" | "markers";
  terminalShell: string;
  followUpMode: "queue" | "steer";
  reviewMode: string;
  reviewFullFiles: boolean;
  reviewInstructions: string;
  worktreeRoot: string;
  worktreeFetchBeforeCreate: boolean;
  worktreeConfirmDelete: boolean;
  gitBranchPrefix: string;
  remoteCoreEndpoint: string;
  remoteCoreTlsFingerprint: string;

  // Transient chrome
  doctorResult: unknown | null;
  doctorRunning: boolean;
  doctorError: string;
  reviewRunning: boolean;
  reviewStatus: string;
  reviewFindings: ReviewFindingRow[];
  showFullWarn: boolean;
  notificationsOpen: boolean;
  toast: ToastState | null;
  closeConfirm: boolean;
  shortcutCapture: string | null;
  shortcutCaptureStatus: string;
  workspaceRename: { id: string; path: string; name: string } | null;
  agentsEditor: { path: string; hint: string; draft: string; status: string; error: boolean } | null;
  paletteOpen: boolean;
  createProjectOpen: boolean;
  cleanupOpen: boolean;
  sessionDeleteTarget: SessionRow | null;
}

export interface AppActions {
  patch: (partial: Partial<AppState>) => void;
  hydrate: (ui: UiState) => void;
  showToast: (text: string, err?: boolean) => void;
  openSettings: (pane?: Pane) => void;
  closeSettings: () => void;
  toggleSidebar: () => void;
  setMode: (mode: "chat" | "work") => void;
  setSidebarMode: (mode: "grouped" | "merged") => void;
  setPinnedSort: (sort: "manual" | "recent") => void;
  setSessionSort: (sort: "updated" | "created") => void;
  addRightTab: (kind: RightPanelTab["kind"], opts?: Partial<RightPanelTab>) => RightPanelTab;
  updateRightTab: (id: string, patch: Partial<RightPanelTab>) => void;
  closeRightTab: (id: string) => void;
  activateRightTab: (id: string) => void;
  toggleRightPanel: () => void;
  cycleRightTab: (delta: number) => void;
  setSessions: (sessions: SessionRow[]) => void;
  upsertSession: (row: SessionRow) => void;
  removeSession: (id: string) => void;
  setActiveSession: (id: string | null) => void;
  startDraftSession: (ephemeral?: boolean) => void;
  setWorkspace: (path: string) => void;
  upsertWorkspace: (row: WorkspaceState) => void;
  removeWorkspace: (path: string) => void;
  recordUsage: (sessionId: string | undefined, data: Record<string, unknown>) => void;
}

export type AppStore = AppState & AppActions;

let toastTimer: ReturnType<typeof setTimeout> | undefined;
let tabSerial = 0;

function newTabId(kind: RightPanelTab["kind"]): string {
  tabSerial += 1;
  return `${kind}-${Date.now().toString(36)}-${tabSerial}`;
}

export function normalizeThemeMode(value: string | undefined): ThemeMode {
  return value === "light" || value === "system" ? value : "dark";
}

export function resolveEffectiveTheme(mode: ThemeMode, systemLight = false): EffectiveTheme {
  if (mode === "system") return systemLight ? "light" : "dark";
  return mode;
}

function validPane(value: string | undefined): Pane {
  return (SETTINGS_PANES as readonly string[]).includes(value ?? "") ? value as Pane : "General";
}

function sessionsFromWorkspaces(workspaces: WorkspaceState[]): SessionRow[] {
  const seen = new Set<string>();
  const sessions: SessionRow[] = [];
  for (const workspace of workspaces) {
    for (const session of workspace.sessions ?? []) {
      if (seen.has(session.id)) continue;
      seen.add(session.id);
      sessions.push({ ...session, workspace: session.workspace || workspace.path });
    }
  }
  return sessions;
}

function freshBrowserTab(): RightPanelTab {
  return { id: newTabId("browser"), kind: "browser", title: "新标签页" };
}

const initial = {
  lang: "zh" as Lang,
  languagePreference: "system" as "system" | Lang,
  themeMode: "dark" as ThemeMode,
  effectiveTheme: "dark" as EffectiveTheme,
  fontSize: 14,
  codeFontSize: 12,
  uiFontIndex: 0,
  contentFontIndex: 0,
  codeFontIndex: 0,
  uiFontWeightIndex: 0,
  contentFontWeightIndex: 0,
  codeFontWeightIndex: 0,
  contrast: 50,
  separateThemeSettings: false,
  accentColor: "#4D9FFF",
  lightAccentColor: "#3566F0",
  darkAccentColor: "#4D9FFF",
  lightContrast: 50,
  darkContrast: 50,
  translucentSidebar: false,
  compressHistory: true,
  usePointerCursor: false,
  reduceMotion: "system" as MotionMode,
  motionOn: true,

  home: "",
  klHome: "",
  workspace: "",
  workspaces: [] as WorkspaceState[],
  connected: false,
  connectErr: "",
  coreVersion: "",
  protocolVersion: 0,
  coreReadOnly: false,
  coreBannerText: "",
  coreReconnecting: false,
  bootStage: 0,
  splashOn: true,
  splashDone: false,
  page: "chat" as Page,
  mode: "work" as const,
  settingsOpen: false,
  pane: "General" as Pane,
  settingsSearch: "",
  lastSettingsPane: "General" as Pane,

  sidebarOpen: true,
  sidebarW: 238,
  rightOpen: false,
  terminalPosition: "bottom" as const,
  terminalPanelSize: 260,
  showTerminalPanelControl: true,
  rightTabs: [] as RightPanelTab[],
  activeRightTabId: "",
  browserHistory: {} as Record<string, BrowserHistoryState>,

  sessions: [] as SessionRow[],
  activeSession: null as string | null,
  ephemeralDraft: false,
  ephemeralSessionId: null as string | null,
  msgs: [] as Msg[],
  historyLoading: false,
  draft: "",
  busy: false,
  turnStartedAt: null as number | null,
  attachments: [] as Attachment[],
  queuedPrompts: [] as QueuedPrompt[],
  pendingApproval: null as PendingApproval | null,
  pendingInput: null as PendingInput | null,
  inputAnswers: {} as Record<string, string[]>,

  endpoint: "https://api.deepseek.com",
  model: "deepseek-chat",
  permissionMode: "full" as PermissionMode,
  effort: "",
  modelChoice: "",
  modelReasoningEfforts: {} as Record<string, string>,
  qualityMode: "",
  agentPreset: "",
  allModels: [] as ModelRow[],
  providers: [] as ProviderRow[],
  plugins: [] as PluginRow[],
  skills: [] as Array<{ name: string; description?: string; path?: string; isSystem?: boolean }>,
  automations: [] as AutomationItem[],
  libraryItems: [] as LibraryItemState[],
  reviewPrs: [] as ReviewPrState[],
  providerProfiles: {} as Record<string, ProviderProfileState>,

  pinnedIds: [] as string[],
  pinnedSort: "manual" as const,
  sidebarMode: "grouped" as const,
  sessionSort: "updated" as const,
  projectSectionOpen: true,
  pinnedOpen: true,
  recentOpen: true,
  marketplaces: [] as string[],

  fullAccessWarningDismissed: false,
  notificationFilter: "priority",
  sendShortcut: "enter" as const,
  closeWindowAction: "shortcut" as const,
  fileOpenTarget: "system" as const,
  launchAtLogin: false,
  autoArchiveDays: 0,
  turnNotifications: "unfocused" as const,
  approvalNotifications: true,
  questionNotifications: true,
  automationNotifications: true,
  notificationSound: true,
  showContextUsage: true,
  numberShortcuts: true,
  shortcutBindings: {} as Record<string, string>,
  diffMarkerMode: "color" as const,
  terminalShell: "powershell",
  followUpMode: "queue" as const,
  reviewMode: "standard",
  reviewFullFiles: false,
  reviewInstructions: "",
  worktreeRoot: "",
  worktreeFetchBeforeCreate: false,
  worktreeConfirmDelete: true,
  gitBranchPrefix: "kl/",
  remoteCoreEndpoint: "",
  remoteCoreTlsFingerprint: "",

  doctorResult: null as unknown | null,
  doctorRunning: false,
  doctorError: "",
  reviewRunning: false,
  reviewStatus: "",
  reviewFindings: [] as ReviewFindingRow[],
  showFullWarn: false,
  notificationsOpen: false,
  toast: null as ToastState | null,
  closeConfirm: false,
  shortcutCapture: null as string | null,
  shortcutCaptureStatus: "",
  workspaceRename: null,
  agentsEditor: null,
  paletteOpen: false,
  createProjectOpen: false,
  cleanupOpen: false,
  sessionDeleteTarget: null as SessionRow | null,
};

export const useAppStore = create<AppStore>()((set, get) => ({
  ...initial,

  patch: (partial) => set(partial),

  hydrate: (ui) => {
    const workspaces = (ui.workspaces ?? []).map((workspace) => ({
      ...workspace,
      sessions: (workspace.sessions ?? []).map((session) => ({
        ...session,
        workspace: session.workspace || workspace.path,
      })),
    }));
    const sessions = sessionsFromWorkspaces(workspaces);
    const languagePreference = resolveLanguagePreference(ui.language);
    const systemLanguage = typeof navigator !== "undefined" ? navigator.language : "zh";
    const themeMode = normalizeThemeMode(ui.themeMode ?? ui.theme);
    const pane = validPane(ui.lastSettingsPane);
    const terminalPosition = ui.terminalPosition === "right" ? "right" : "bottom";
    const savedPanelSize = (ui.terminalPanelSize && ui.terminalPanelSize > 0)
      ? ui.terminalPanelSize
      : terminalPosition === "right" ? (ui.rightPanelWidth ?? 0) : 0;
    const terminalPanelSize = clampedTerminalSize(terminalPosition, savedPanelSize);
    set({
      lang: resolveLanguage(languagePreference, systemLanguage),
      languagePreference,
      themeMode,
      effectiveTheme: resolveEffectiveTheme(themeMode),
      fontSize: ui.contentFontSize ?? 14,
      codeFontSize: ui.contentCodeFontSize ?? 12,
      uiFontIndex: ui.uiFontIndex ?? 0,
      contentFontIndex: ui.contentFontIndex ?? 0,
      codeFontIndex: ui.codeFontIndex ?? 0,
      uiFontWeightIndex: ui.uiFontWeightIndex ?? 0,
      contentFontWeightIndex: ui.contentFontWeightIndex ?? 0,
      codeFontWeightIndex: ui.codeFontWeightIndex ?? 0,
      contrast: ui.contrast ?? 50,
      separateThemeSettings: ui.separateThemeSettings ?? false,
      accentColor: ui.accentColor ?? "#4D9FFF",
      lightAccentColor: ui.lightAccentColor ?? "#3566F0",
      darkAccentColor: ui.darkAccentColor ?? "#4D9FFF",
      lightContrast: ui.lightContrast ?? 50,
      darkContrast: ui.darkContrast ?? 50,
      translucentSidebar: ui.translucentSidebar ?? false,
      compressHistory: ui.compressHistory ?? true,
      usePointerCursor: ui.usePointerCursor ?? false,
      reduceMotion: ui.reduceMotion === "on" || ui.reduceMotion === "off" ? ui.reduceMotion : "system",
      workspace: ui.workspace ?? workspaces[0]?.path ?? "",
      workspaces,
      mode: ui.interactionMode === "chat" ? "chat" : "work",
      pane,
      lastSettingsPane: pane,
      coreVersion: "",
      protocolVersion: 0,
      coreReadOnly: false,
      coreBannerText: "",
      coreReconnecting: false,
      sidebarOpen: ui.sidebarOpen !== false,
      sidebarW: clampedSidebar(ui.sidebarWidth ?? 238),
      rightOpen: false,
      terminalPosition,
      terminalPanelSize,
      showTerminalPanelControl: ui.showTerminalPanelControl !== false,
      rightTabs: [],
      activeRightTabId: "",
      browserHistory: {},
      sessions,
      activeSession: ui.activeSessionId ?? null,
      endpoint: ui.endpoint ?? "https://api.deepseek.com",
      model: ui.model ?? "deepseek-chat",
      permissionMode: ui.permissionMode === "auto" || ui.permissionMode === "ask" ? ui.permissionMode : "full",
      effort: ui.effort ?? "",
      modelChoice: ui.modelChoice ?? "",
      modelReasoningEfforts: ui.modelReasoningEfforts ?? {},
      qualityMode: ui.qualityMode ?? "",
      agentPreset: ui.agentPreset ?? "",
      automations: ui.automations ?? [],
      libraryItems: ui.libraryItems ?? [],
      reviewPrs: ui.reviewPrs ?? [],
      providerProfiles: ui.providerProfiles ?? {},
      pinnedIds: ui.pinnedIds?.length ? ui.pinnedIds : sessions.filter((session) => session.pinned).map((session) => session.id),
      pinnedSort: ui.pinnedSort === "recent" ? "recent" : "manual",
      sidebarMode: ui.sidebarMode === "merged" ? "merged" : "grouped",
      sessionSort: ui.sessionSort === "created" ? "created" : "updated",
      projectSectionOpen: ui.isProjectSectionExpanded !== false,
      pinnedOpen: ui.pinnedOpen !== false,
      recentOpen: ui.recentOpen !== false,
      fullAccessWarningDismissed: ui.fullAccessWarningDismissed ?? false,
      notificationFilter: ui.notificationFilter ?? "priority",
      sendShortcut: ui.sendShortcut === "ctrlEnter" ? "ctrlEnter" : "enter",
      closeWindowAction: ui.closeWindowAction === "always" || ui.closeWindowAction === "never" ? ui.closeWindowAction : "shortcut",
      fileOpenTarget: ui.fileOpenTarget === "vscode" ? "vscode" : "system",
      launchAtLogin: ui.launchAtLogin ?? false,
      autoArchiveDays: ui.autoArchiveDays ?? 0,
      turnNotifications: ui.turnNotifications === "always" || ui.turnNotifications === "never" ? ui.turnNotifications : "unfocused",
      approvalNotifications: ui.approvalNotifications !== false,
      questionNotifications: ui.questionNotifications !== false,
      automationNotifications: ui.automationNotifications !== false,
      notificationSound: ui.notificationSound !== false,
      showContextUsage: ui.showContextUsage !== false,
      numberShortcuts: ui.numberShortcuts !== false,
      shortcutBindings: ui.shortcutBindings ?? {},
      diffMarkerMode: ui.diffMarkerMode === "markers" ? "markers" : "color",
      terminalShell: ui.terminalShell ?? "powershell",
      followUpMode: ui.followUpMode === "steer" ? "steer" : "queue",
      reviewMode: ui.reviewMode ?? "standard",
      reviewFullFiles: ui.reviewFullFiles ?? false,
      reviewInstructions: ui.reviewInstructions ?? "",
      worktreeRoot: ui.worktreeRoot ?? "",
      worktreeFetchBeforeCreate: ui.worktreeFetchBeforeCreate ?? false,
      worktreeConfirmDelete: ui.worktreeConfirmDelete !== false,
      gitBranchPrefix: ui.gitBranchPrefix ?? "kl/",
      remoteCoreEndpoint: ui.remoteCoreEndpoint ?? "",
      remoteCoreTlsFingerprint: ui.remoteCoreTlsFingerprint ?? "",
      marketplaces: ui.marketplaces ?? [],
      doctorResult: null,
      doctorRunning: false,
      doctorError: "",
    });
  },

  showToast: (text, err = false) => {
    if (toastTimer) globalThis.clearTimeout(toastTimer);
    set({ toast: { id: ++toastSequence, text, err } });
    toastTimer = globalThis.setTimeout(() => set({ toast: null }), get().motionOn ? 3200 : 1600);
  },

  openSettings: (pane) => {
    const next = pane ?? get().lastSettingsPane;
    set({ settingsOpen: true, pane: next, lastSettingsPane: next, settingsSearch: "", notificationsOpen: false });
  },

  closeSettings: () => set({ settingsOpen: false, settingsSearch: "" }),

  toggleSidebar: () => set((state) => ({ sidebarOpen: !state.sidebarOpen })),

  setMode: (mode) => set((state) => ({
    mode,
    workspaces: state.workspaces.map((workspace) => ({ ...workspace, isExpanded: mode === "work" })),
  })),

  setSidebarMode: (mode) => set({ sidebarMode: mode }),

  setPinnedSort: (sort) => set({ pinnedSort: sort }),

  setSessionSort: (sort) => set((state) => ({
    sessionSort: sort,
    sessions: clearWorkspaceSessionOrder(state.sessions),
  })),

  addRightTab: (kind, opts = {}) => {
    const id = opts.id ?? newTabId(kind);
    const existing = get().rightTabs;
    const terminalCount = existing.filter((tab) => tab.kind === "terminal").length + 1;
    const tab: RightPanelTab = {
      id,
      kind,
      title: opts.title ?? (kind === "browser" ? "新标签页" : `终端 ${terminalCount}`),
      url: opts.url,
      navigationId: kind === "browser" ? (opts.navigationId ?? (opts.url ? 1 : 0)) : undefined,
      shell: opts.shell ?? (kind === "terminal" ? get().terminalShell : undefined),
    };
    set((state) => ({
      rightTabs: state.rightTabs.some((item) => item.id === id) ? state.rightTabs : [...state.rightTabs, tab],
      activeRightTabId: id,
      rightOpen: true,
    }));
    return tab;
  },

  updateRightTab: (id, patch) => set((state) => ({
    rightTabs: state.rightTabs.map((tab) => tab.id === id ? { ...tab, ...patch } : tab),
  })),

  closeRightTab: (id) => {
    set((state) => {
      const index = state.rightTabs.findIndex((tab) => tab.id === id);
      if (index < 0) return state;
      const remaining = state.rightTabs.filter((tab) => tab.id !== id);
      const active = state.activeRightTabId === id
        ? (remaining[Math.min(index, remaining.length - 1)]?.id ?? "")
        : state.activeRightTabId;
      const browserHistory = { ...state.browserHistory };
      delete browserHistory[id];
      return {
        rightTabs: remaining,
        activeRightTabId: active,
        rightOpen: remaining.length === 0 ? false : state.rightOpen,
        browserHistory,
      };
    });
  },

  activateRightTab: (id) => {
    if (!get().rightTabs.some((tab) => tab.id === id)) return;
    set({ activeRightTabId: id, rightOpen: true });
  },

  toggleRightPanel: () => {
    const state = get();
    if (state.remoteCoreEndpoint.trim()) return;
    if (state.rightOpen) {
      set({ rightOpen: false });
      return;
    }
    const active = state.rightTabs.find((tab) => tab.id === state.activeRightTabId) ?? state.rightTabs[0];
    const panelSize = terminalSizeForPositionChange(state.terminalPosition, "right", state.terminalPanelSize);
    if (active) {
      set({
        rightOpen: true, terminalPosition: "right", terminalPanelSize: panelSize, activeRightTabId: active.id,
      });
      return;
    }
    const tab = freshBrowserTab();
    set({
      rightTabs: [tab], activeRightTabId: tab.id, rightOpen: true,
      terminalPosition: "right", terminalPanelSize: panelSize,
    });
  },

  cycleRightTab: (delta) => {
    const state = get();
    if (state.rightTabs.length === 0) return;
    const index = Math.max(0, state.rightTabs.findIndex((tab) => tab.id === state.activeRightTabId));
    const next = state.rightTabs[(index + delta + state.rightTabs.length) % state.rightTabs.length];
    set({ activeRightTabId: next.id, rightOpen: true });
  },

  setSessions: (sessions) => set({ sessions }),

  upsertSession: (row) => set((state) => {
    const index = state.sessions.findIndex((item) => item.id === row.id);
    if (index < 0) return { sessions: [row, ...state.sessions] };
    const copy = [...state.sessions];
    copy[index] = { ...copy[index], ...row };
    return { sessions: copy };
  }),

  removeSession: (id) => set((state) => ({
    sessions: state.sessions.filter((session) => session.id !== id),
    activeSession: state.activeSession === id ? null : state.activeSession,
    msgs: state.activeSession === id ? [] : state.msgs,
  })),

  setActiveSession: (id) => set({ activeSession: id, ephemeralDraft: id ? false : get().ephemeralDraft }),

  startDraftSession: (ephemeral = false) => set({
    activeSession: null,
    ephemeralDraft: ephemeral,
    ephemeralSessionId: null,
  }),

  setWorkspace: (path) => set({ workspace: path }),

  upsertWorkspace: (row) => set((state) => {
    const index = state.workspaces.findIndex((workspace) => workspace.path === row.path);
    if (index < 0) return { workspaces: [...state.workspaces, row] };
    const copy = [...state.workspaces];
    copy[index] = { ...copy[index], ...row };
    return { workspaces: copy };
  }),

  removeWorkspace: (path) => set((state) => ({
    workspaces: state.workspaces.filter((workspace) => workspace.path !== path),
    workspace: state.workspace === path ? (state.workspaces.find((workspace) => workspace.path !== path)?.path ?? "") : state.workspace,
  })),

  recordUsage: (sessionId, data) => {
    if (!sessionId) return;
    const numeric = (value: unknown) => typeof value === "number" && Number.isFinite(value) ? value : 0;
    const input = numeric(data.input_tokens);
    const output = numeric(data.output_tokens);
    const cost = numeric(data.cost_usd);
    if (!input && !output && !cost) return;
    const now = new Date().toISOString();
    set((state) => ({
      sessions: state.sessions.map((session) => session.id === sessionId ? {
        ...session,
        inputTokens: (session.inputTokens ?? 0) + input,
        outputTokens: (session.outputTokens ?? 0) + output,
        costUsd: (session.costUsd ?? 0) + cost,
        updatedAt: now,
      } : session),
    }));
  },


}));

export function flattenSessionIds(workspaces: WorkspaceState[]): SessionRow[] {
  return sessionsFromWorkspaces(workspaces);
}
