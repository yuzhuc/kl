import { clampedTerminalSize } from "../domain/layout";
import type { AppState } from "./appStore";
import type { SessionRow } from "../lib/model";
import type { UiState, WorkspaceState } from "../lib/uiState";

function persistSession(session: SessionRow) {
  return {
    id: session.id,
    title: session.title,
    workspace: session.workspace,
    createdAt: session.createdAt,
    updatedAt: session.updatedAt,
    isPinned: Boolean(session.pinned),
    isArchived: Boolean(session.archived),
    isUnread: Boolean(session.unread),
    pinnedOrder: session.pinnedOrder ?? 0,
    sortOrder: session.sortOrder ?? 0,
    inputTokens: session.inputTokens ?? 0,
    outputTokens: session.outputTokens ?? 0,
    costUsd: session.costUsd ?? 0,
  };
}

function persistedWorkspaces(state: AppState): WorkspaceState[] {
  const byPath = new Map<string, WorkspaceState>();
  for (const workspace of state.workspaces) {
    if (!workspace.path) continue;
    byPath.set(workspace.path, {
      ...workspace,
      name: workspace.name || workspace.path.split(/[/\\]/).filter(Boolean).pop() || workspace.path,
      sessions: [],
    });
  }
  for (const session of state.sessions) {
    const path = session.workspace || state.workspace || state.home || "";
    if (!path) continue;
    let workspace = byPath.get(path);
    if (!workspace) {
      workspace = {
        id: path,
        name: path.split(/[/\\]/).filter(Boolean).pop() || path,
        path,
        isExpanded: true,
        isPinned: false,
        sessions: [],
      };
      byPath.set(path, workspace);
    }
    workspace.sessions!.push(persistSession(session));
  }
  if (state.workspace && !byPath.has(state.workspace)) {
    byPath.set(state.workspace, {
      id: state.workspace,
      name: state.workspace.split(/[/\\]/).filter(Boolean).pop() || state.workspace,
      path: state.workspace,
      isExpanded: true,
      isPinned: false,
      sessions: [],
    });
  }
  return [...byPath.values()];
}

/** Builds the on-disk state while retaining fields written by future versions. */
export function toUiState(state: AppState, raw: UiState = {}): UiState {
  const workspaces = persistedWorkspaces(state);
  const activeWorkspace = workspaces.find((workspace) => workspace.path === state.workspace);
  return {
    ...raw,
    endpoint: state.endpoint,
    model: state.model,
    permissionMode: state.permissionMode,
    fullAccessWarningDismissed: state.fullAccessWarningDismissed,
    contentFontSize: state.fontSize,
    contentCodeFontSize: state.codeFontSize,
    uiFontIndex: state.uiFontIndex,
    contentFontIndex: state.contentFontIndex,
    codeFontIndex: state.codeFontIndex,
    uiFontWeightIndex: state.uiFontWeightIndex,
    contentFontWeightIndex: state.contentFontWeightIndex,
    codeFontWeightIndex: state.codeFontWeightIndex,
    contrast: state.contrast,
    translucentSidebar: state.translucentSidebar,
    compressHistory: state.compressHistory,
    interactionMode: state.mode,
    isProjectSectionExpanded: state.projectSectionOpen,
    sidebarWidth: state.sidebarW,
    isSidebarGrouped: state.sidebarMode === "grouped",
    sidebarMode: state.sidebarMode,
    sessionSort: state.sessionSort,
    pinnedSort: state.pinnedSort,
    agentPreset: state.agentPreset,
    qualityMode: state.qualityMode,
    modelReasoningEfforts: state.modelReasoningEfforts,
    language: state.languagePreference === "system" ? "" : state.languagePreference === "en" ? "en" : "zh-Hans",
    lang: state.lang,
    notificationFilter: state.notificationFilter,
    remoteCoreEndpoint: state.remoteCoreEndpoint || null,
    remoteCoreTlsFingerprint: state.remoteCoreTlsFingerprint || null,
    sendShortcut: state.sendShortcut,
    closeWindowAction: state.closeWindowAction,
    fileOpenTarget: state.fileOpenTarget,
    launchAtLogin: state.launchAtLogin,
    autoArchiveDays: state.autoArchiveDays,
    turnNotifications: state.turnNotifications,
    approvalNotifications: state.approvalNotifications,
    questionNotifications: state.questionNotifications,
    automationNotifications: state.automationNotifications,
    notificationSound: state.notificationSound,
    showContextUsage: state.showContextUsage,
    numberShortcuts: state.numberShortcuts,
    shortcutBindings: state.shortcutBindings,
    shortcuts: state.shortcutBindings,
    accentColor: state.accentColor,
    themeMode: state.themeMode,
    theme: state.effectiveTheme,
    separateThemeSettings: state.separateThemeSettings,
    lightAccentColor: state.lightAccentColor,
    darkAccentColor: state.darkAccentColor,
    lightContrast: state.lightContrast,
    darkContrast: state.darkContrast,
    diffMarkerMode: state.diffMarkerMode,
    terminalShell: state.terminalShell,
    terminalPosition: state.terminalPosition,
    terminalPanelSize: clampedTerminalSize(state.terminalPosition, state.terminalPanelSize),
    showTerminalPanelControl: state.showTerminalPanelControl,
    terminalPanelOpen: state.rightOpen,
    usePointerCursor: state.usePointerCursor,
    reduceMotion: state.reduceMotion,
    followUpMode: state.followUpMode,
    reviewMode: state.reviewMode,
    reviewFullFiles: state.reviewFullFiles,
    reviewInstructions: state.reviewInstructions,
    worktreeRoot: state.worktreeRoot,
    worktreeFetchBeforeCreate: state.worktreeFetchBeforeCreate,
    worktreeConfirmDelete: state.worktreeConfirmDelete,
    gitBranchPrefix: state.gitBranchPrefix,
    lastSettingsPane: state.lastSettingsPane,
    activeWorkspaceId: activeWorkspace?.id ?? null,
    activeSessionId: state.activeSession,
    workspaces,
    automations: state.automations,
    libraryItems: state.libraryItems,
    reviewPrs: state.reviewPrs,
    providerProfiles: state.providerProfiles,
    workspace: state.workspace,
    notifications: {
      approval: state.approvalNotifications,
      progress: state.automationNotifications,
      completion: state.turnNotifications !== "never",
    },
    pinnedIds: state.pinnedIds,
    sidebarOpen: state.sidebarOpen,
    rightPanelWidth: state.terminalPosition === "right"
      ? clampedTerminalSize("right", state.terminalPanelSize)
      : 462,
    effort: state.effort,
    marketplaces: state.marketplaces,
    modelChoice: state.modelChoice,
    pinnedOpen: state.pinnedOpen,
    recentOpen: state.recentOpen,
    projectOpen: state.projectSectionOpen,
  };
}