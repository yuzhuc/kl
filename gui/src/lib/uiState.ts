import type { SessionRow, WorkspaceRow } from "./model";

export interface LibraryItemState {
  id: string;
  title: string;
  content: string;
  createdAt: string;
  updatedAt: string;
  isStarred: boolean;
  isUploaded: boolean;
}

export interface ReviewPrState {
  id: string;
  url: string;
  owner: string;
  repo: string;
  number: number;
  title: string;
  createdAt: string;
}

export interface ProviderProfileState {
  displayName: string;
  note: string;
  website: string;
}

export interface WorkspaceState extends WorkspaceRow {
  sessions?: SessionRow[];
}

export interface AutomationItem {
  id: string;
  name: string;
  prompt: string;
  intervalMinutes: number;
  weekdaysOnly: boolean;
  timeOfDay: string;
  notify: string;
  effort: string;
  newChatEachRun: boolean;
  model: string;
  enabled: boolean;
  createdAt: string;
  lastRunAt?: string;
  nextRunAt?: string;
  lastStatus?: string;
  lastResult?: string;
}

export interface UiState {
  endpoint?: string;
  model?: string;
  permissionMode?: string;
  fullAccessWarningDismissed?: boolean;
  contentFontSize?: number;
  uiFontIndex?: number;
  contentFontIndex?: number;
  codeFontIndex?: number;
  uiFontWeightIndex?: number;
  contentFontWeightIndex?: number;
  codeFontWeightIndex?: number;
  contrast?: number;
  translucentSidebar?: boolean;
  compressHistory?: boolean;
  interactionMode?: string;
  isAddProjectPinned?: boolean;
  isProjectSectionExpanded?: boolean;
  isCodeReviewPinned?: boolean;
  sidebarWidth?: number;
  isSidebarGrouped?: boolean;
  sessionSort?: string;
  pinnedSort?: string;
  agentPreset?: string;
  qualityMode?: string;
  modelReasoningEfforts?: Record<string, string>;
  language?: string;
  notificationFilter?: string;
  remoteCoreEndpoint?: string | null;
  remoteCoreTlsFingerprint?: string | null;
  sendShortcut?: string;
  closeWindowAction?: string;
  fileOpenTarget?: string;
  launchAtLogin?: boolean;
  autoArchiveDays?: number;
  turnNotifications?: string;
  approvalNotifications?: boolean;
  questionNotifications?: boolean;
  automationNotifications?: boolean;
  notificationSound?: boolean;
  showContextUsage?: boolean;
  numberShortcuts?: boolean;
  shortcutBindings?: Record<string, string>;
  accentColor?: string;
  themeMode?: string;
  separateThemeSettings?: boolean;
  lightAccentColor?: string;
  darkAccentColor?: string;
  lightContrast?: number;
  darkContrast?: number;
  diffMarkerMode?: string;
  terminalShell?: string;
  terminalPosition?: string;
  terminalPanelSize?: number;
  showTerminalPanelControl?: boolean;
  terminalPanelOpen?: boolean;
  usePointerCursor?: boolean;
  contentCodeFontSize?: number;
  reduceMotion?: string;
  followUpMode?: string;
  reviewMode?: string;
  reviewFullFiles?: boolean;
  reviewInstructions?: string;
  worktreeRoot?: string;
  worktreeFetchBeforeCreate?: boolean;
  worktreeConfirmDelete?: boolean;
  gitBranchPrefix?: string;
  lastSettingsPane?: string;
  activeWorkspaceId?: string | null;
  activeSessionId?: string | null;
  workspaces?: WorkspaceState[];
  automations?: AutomationItem[];
  libraryItems?: LibraryItemState[];
  reviewPrs?: ReviewPrState[];
  providerProfiles?: Record<string, ProviderProfileState>;
  // Convenience aliases inherited from the first Tauri prototype. Kept in
  // sync when reading so old state files keep working without a migration step.
  theme?: string;
  lang?: string;
  workspace?: string;
  notifications?: Record<string, boolean>;
  shortcuts?: Record<string, string>;
  pinnedIds?: string[];
  sidebarMode?: string;
  sidebarOpen?: boolean;
  rightPanelWidth?: number;
  effort?: string;
  marketplaces?: string[];
  modelChoice?: string;
  pinnedOpen?: boolean;
  recentOpen?: boolean;
  projectOpen?: boolean;
  [key: string]: unknown;
}

export function defaultUiState(): UiState {
  return {
    endpoint: "https://api.deepseek.com",
    model: "deepseek-chat",
    permissionMode: "full",
    fullAccessWarningDismissed: false,
    contentFontSize: 14,
    contentCodeFontSize: 12,
    contentFontIndex: 0,
    uiFontIndex: 0,
    codeFontIndex: 0,
    uiFontWeightIndex: 0,
    contentFontWeightIndex: 0,
    codeFontWeightIndex: 0,
    contrast: 50,
    translucentSidebar: false,
    compressHistory: true,
    interactionMode: "work",
    isAddProjectPinned: false,
    isProjectSectionExpanded: true,
    isCodeReviewPinned: false,
    sidebarWidth: 238,
    isSidebarGrouped: true,
    sessionSort: "updated",
    pinnedSort: "manual",
    agentPreset: "",
    qualityMode: "",
    modelReasoningEfforts: {},
    language: "",
    notificationFilter: "priority",
    remoteCoreEndpoint: null,
    remoteCoreTlsFingerprint: null,
    sendShortcut: "enter",
    closeWindowAction: "shortcut",
    fileOpenTarget: "system",
    launchAtLogin: false,
    autoArchiveDays: 0,
    turnNotifications: "unfocused",
    approvalNotifications: true,
    questionNotifications: true,
    automationNotifications: true,
    notificationSound: true,
    showContextUsage: true,
    numberShortcuts: true,
    shortcutBindings: {},
    accentColor: "#4D9FFF",
    themeMode: "dark",
    separateThemeSettings: false,
    lightAccentColor: "#3566F0",
    darkAccentColor: "#4D9FFF",
    lightContrast: 50,
    darkContrast: 50,
    diffMarkerMode: "color",
    terminalShell: "powershell",
    terminalPosition: "bottom",
    terminalPanelSize: 0,
    showTerminalPanelControl: true,
    terminalPanelOpen: false,
    usePointerCursor: false,
    reduceMotion: "system",
    followUpMode: "queue",
    reviewMode: "standard",
    reviewFullFiles: false,
    reviewInstructions: "",
    worktreeRoot: "",
    worktreeFetchBeforeCreate: false,
    worktreeConfirmDelete: true,
    gitBranchPrefix: "kl/",
    lastSettingsPane: "General",
    activeWorkspaceId: null,
    activeSessionId: null,
    workspaces: [],
    automations: [],
    libraryItems: [],
    reviewPrs: [],
    providerProfiles: {},
    theme: "dark",
    lang: "zh",
    workspace: "",
    notifications: { approval: true, progress: true, completion: true },
    shortcuts: {},
    pinnedIds: [],
    sidebarMode: "grouped",
    sidebarOpen: true,
    rightPanelWidth: 462,
    effort: "",
    marketplaces: [],
    modelChoice: "",
    pinnedOpen: true,
    recentOpen: true,
    projectOpen: true,
  };
}

function record(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

function pick(obj: Record<string, unknown>, ...keys: string[]): unknown {
  for (const key of keys) {
    if (obj[key] !== undefined) return obj[key];
  }
  return undefined;
}

function str(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value : fallback;
}

function num(value: unknown, fallback = 0): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function bool(value: unknown, fallback = false): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function normalizeSession(raw: unknown, workspace = ""): SessionRow | null {
  const r = record(raw);
  const id = str(pick(r, "id", "Id"));
  if (!id) return null;
  const title = str(pick(r, "title", "Title"), "新会话");
  return {
    id,
    title,
    workspace: str(pick(r, "workspace", "Workspace", "path", "Path"), workspace),
    archived: bool(pick(r, "archived", "isArchived", "Archived", "IsArchived")),
    unread: bool(pick(r, "unread", "isUnread", "Unread", "IsUnread")),
    pinned: bool(pick(r, "pinned", "isPinned", "Pinned", "IsPinned")),
    createdAt: str(pick(r, "createdAt", "CreatedAt")) || undefined,
    updatedAt: str(pick(r, "updatedAt", "UpdatedAt")) || undefined,
    pinnedOrder: num(pick(r, "pinnedOrder", "PinnedOrder")),
    sortOrder: num(pick(r, "sortOrder", "SortOrder")),
    inputTokens: num(pick(r, "inputTokens", "InputTokens")),
    outputTokens: num(pick(r, "outputTokens", "OutputTokens")),
    costUsd: num(pick(r, "costUsd", "CostUsd")),
  };
}

function normalizeWorkspace(raw: unknown): WorkspaceState | null {
  const r = record(raw);
  const path = str(pick(r, "path", "Path"));
  if (!path) return null;
  const sessionsRaw = pick(r, "sessions", "Sessions");
  const sessions = Array.isArray(sessionsRaw)
    ? sessionsRaw.map((s) => normalizeSession(s, path)).filter((s): s is SessionRow => Boolean(s))
    : [];
  return {
    id: str(pick(r, "id", "Id"), path),
    name: str(pick(r, "name", "Name"), path.split(/[/\\]/).filter(Boolean).pop() || path),
    path,
    isExpanded: bool(pick(r, "isExpanded", "IsExpanded"), true),
    isPinned: bool(pick(r, "isPinned", "IsPinned")),
    sessions,
  };
}

function normalizeAutomation(raw: unknown): AutomationItem | null {
  const r = record(raw);
  const id = str(pick(r, "id", "Id"));
  if (!id) return null;
  return {
    id,
    name: str(pick(r, "name", "Name"), "新自动化"),
    prompt: str(pick(r, "prompt", "Prompt")),
    intervalMinutes: num(pick(r, "intervalMinutes", "IntervalMinutes"), 60),
    weekdaysOnly: bool(pick(r, "weekdaysOnly", "WeekdaysOnly")),
    timeOfDay: str(pick(r, "timeOfDay", "TimeOfDay"), "09:00"),
    notify: str(pick(r, "notify", "Notify"), "important"),
    effort: str(pick(r, "effort", "Effort")),
    newChatEachRun: bool(pick(r, "newChatEachRun", "NewChatEachRun")),
    model: str(pick(r, "model", "Model")),
    enabled: bool(pick(r, "enabled", "isEnabled", "IsEnabled")),
    createdAt: str(pick(r, "createdAt", "CreatedAt"), new Date().toISOString()),
    lastRunAt: str(pick(r, "lastRunAt", "LastRunAt")) || undefined,
    nextRunAt: str(pick(r, "nextRunAt", "NextRunAt")) || undefined,
    lastStatus: str(pick(r, "lastStatus", "LastStatus")) || undefined,
    lastResult: str(pick(r, "lastResult", "LastResult")) || undefined,
  };
}

function normalizeLibraryItem(raw: unknown): LibraryItemState | null {
  const r = record(raw);
  const id = str(pick(r, "id", "Id"));
  if (!id) return null;
  const now = new Date().toISOString();
  return {
    id,
    title: str(pick(r, "title", "Title")),
    content: str(pick(r, "content", "Content")),
    createdAt: str(pick(r, "createdAt", "CreatedAt"), now),
    updatedAt: str(pick(r, "updatedAt", "UpdatedAt"), now),
    isStarred: bool(pick(r, "isStarred", "IsStarred")),
    isUploaded: bool(pick(r, "isUploaded", "IsUploaded")),
  };
}

function normalizeReviewPr(raw: unknown): ReviewPrState | null {
  const r = record(raw);
  const id = str(pick(r, "id", "Id"));
  const url = str(pick(r, "url", "Url"));
  if (!id && !url) return null;
  return {
    id: id || url,
    url,
    owner: str(pick(r, "owner", "Owner")),
    repo: str(pick(r, "repo", "Repo")),
    number: num(pick(r, "number", "Number")),
    title: str(pick(r, "title", "Title")),
    createdAt: str(pick(r, "createdAt", "CreatedAt"), new Date().toISOString()),
  };
}

/** Normalizes Avalonia PascalCase and prototype camelCase state without losing unknown keys. */
export function normalizeUiState(raw: unknown): UiState {
  const defaults = defaultUiState();
  const r = record(raw);
  const out: UiState = { ...defaults, ...r } as UiState;

  const language = str(pick(r, "language", "Language", "lang"), "");
  const normalizedLanguage = language.trim().toLowerCase();
  const preference = normalizedLanguage.startsWith("en")
    ? "en"
    : normalizedLanguage.startsWith("zh") ? "zh" : "system";
  out.language = preference === "system" ? "" : preference === "en" ? "en" : "zh-Hans";
  out.lang = preference === "en" ? "en" : "zh";

  const themeModeRaw = str(pick(r, "themeMode", "ThemeMode", "theme", "Theme"), "dark");
  const themeMode = themeModeRaw === "light" || themeModeRaw === "system" ? themeModeRaw : "dark";
  out.themeMode = themeMode;
  out.theme = themeMode === "light" ? "light" : "dark";

  const workspaces = (Array.isArray(pick(r, "workspaces", "Workspaces")) ? pick(r, "workspaces", "Workspaces") as unknown[] : [])
    .map(normalizeWorkspace)
    .filter((w): w is WorkspaceState => Boolean(w));
  out.workspaces = workspaces;

  const automations = (Array.isArray(pick(r, "automations", "Automations")) ? pick(r, "automations", "Automations") as unknown[] : [])
    .map(normalizeAutomation)
    .filter((a): a is AutomationItem => Boolean(a));
  out.automations = automations;

  const libraryItems = (Array.isArray(pick(r, "libraryItems", "LibraryItems")) ? pick(r, "libraryItems", "LibraryItems") as unknown[] : [])
    .map(normalizeLibraryItem)
    .filter((i): i is LibraryItemState => Boolean(i));
  out.libraryItems = libraryItems;

  const reviewPrs = (Array.isArray(pick(r, "reviewPrs", "ReviewPrs")) ? pick(r, "reviewPrs", "ReviewPrs") as unknown[] : [])
    .map(normalizeReviewPr)
    .filter((p): p is ReviewPrState => Boolean(p));
  out.reviewPrs = reviewPrs;

  const profiles = record(pick(r, "providerProfiles", "ProviderProfiles"));
  const normalizedProfiles: Record<string, ProviderProfileState> = {};
  for (const [id, value] of Object.entries(profiles)) {
    const p = record(value);
    normalizedProfiles[id] = {
      displayName: str(pick(p, "displayName", "DisplayName")),
      note: str(pick(p, "note", "Note")),
      website: str(pick(p, "website", "Website")),
    };
  }
  out.providerProfiles = normalizedProfiles;

  const activeId = str(pick(r, "activeWorkspaceId", "ActiveWorkspaceId"));
  const workspace = str(pick(r, "workspace", "Workspace"), "");
  out.workspace = workspace || workspaces.find((w) => w.id === activeId)?.path || workspaces[0]?.path || "";
  out.activeWorkspaceId = activeId || workspaces.find((w) => w.path === out.workspace)?.id || null;

  const compactValues = {
    contentFontSize: num(pick(r, "contentFontSize", "ContentFontSize"), defaults.contentFontSize!),
    contentCodeFontSize: num(pick(r, "contentCodeFontSize", "ContentCodeFontSize"), defaults.contentCodeFontSize!),
    uiFontIndex: num(pick(r, "uiFontIndex", "UiFontIndex"), defaults.uiFontIndex!),
    contentFontIndex: num(pick(r, "contentFontIndex", "ContentFontIndex"), defaults.contentFontIndex!),
    codeFontIndex: num(pick(r, "codeFontIndex", "CodeFontIndex"), defaults.codeFontIndex!),
    uiFontWeightIndex: num(pick(r, "uiFontWeightIndex", "UiFontWeightIndex"), defaults.uiFontWeightIndex!),
    contentFontWeightIndex: num(pick(r, "contentFontWeightIndex", "ContentFontWeightIndex"), defaults.contentFontWeightIndex!),
    codeFontWeightIndex: num(pick(r, "codeFontWeightIndex", "CodeFontWeightIndex"), defaults.codeFontWeightIndex!),
    contrast: num(pick(r, "contrast", "Contrast"), defaults.contrast!),
    lightContrast: num(pick(r, "lightContrast", "LightContrast"), defaults.lightContrast!),
    darkContrast: num(pick(r, "darkContrast", "DarkContrast"), defaults.darkContrast!),
    autoArchiveDays: num(pick(r, "autoArchiveDays", "AutoArchiveDays"), defaults.autoArchiveDays!),
  };
  Object.assign(out, compactValues);

  out.permissionMode = str(pick(r, "permissionMode", "PermissionMode"), defaults.permissionMode!);
  out.fullAccessWarningDismissed = bool(pick(r, "fullAccessWarningDismissed", "FullAccessWarningDismissed"), false);
  out.translucentSidebar = bool(pick(r, "translucentSidebar", "TranslucentSidebar"), false);
  out.compressHistory = bool(pick(r, "compressHistory", "CompressHistory"), true);
  out.interactionMode = str(pick(r, "interactionMode", "InteractionMode"), defaults.interactionMode!) === "chat" ? "chat" : "work";
  out.isAddProjectPinned = bool(pick(r, "isAddProjectPinned", "IsAddProjectPinned"), false);
  out.isProjectSectionExpanded = bool(pick(r, "isProjectSectionExpanded", "IsProjectSectionExpanded"), true);
  out.isCodeReviewPinned = bool(pick(r, "isCodeReviewPinned", "IsCodeReviewPinned"), false);
  out.sidebarWidth = num(pick(r, "sidebarWidth", "SidebarWidth"), defaults.sidebarWidth!);
  out.isSidebarGrouped = bool(pick(r, "isSidebarGrouped", "IsSidebarGrouped"), true);
  out.sidebarMode = str(pick(r, "sidebarMode", "SidebarMode"), out.isSidebarGrouped ? "grouped" : "merged") === "merged" ? "merged" : "grouped";
  out.isSidebarGrouped = out.sidebarMode === "grouped";
  out.sessionSort = str(pick(r, "sessionSort", "SessionSort"), "updated") === "created" ? "created" : "updated";
  out.pinnedSort = str(pick(r, "pinnedSort", "PinnedSort"), "manual") === "recent" ? "recent" : "manual";
  out.agentPreset = str(pick(r, "agentPreset", "AgentPreset"), "");
  out.qualityMode = str(pick(r, "qualityMode", "QualityMode"), "");
  out.modelReasoningEfforts = record(pick(r, "modelReasoningEfforts", "ModelReasoningEfforts")) as Record<string, string>;
  out.notificationFilter = str(pick(r, "notificationFilter", "NotificationFilter"), "priority");
  out.remoteCoreEndpoint = str(pick(r, "remoteCoreEndpoint", "RemoteCoreEndpoint"), "") || null;
  out.remoteCoreTlsFingerprint = str(pick(r, "remoteCoreTlsFingerprint", "RemoteCoreTlsFingerprint"), "") || null;
  out.sendShortcut = str(pick(r, "sendShortcut", "SendShortcut"), "enter");
  out.closeWindowAction = str(pick(r, "closeWindowAction", "CloseWindowAction"), "shortcut");
  out.fileOpenTarget = str(pick(r, "fileOpenTarget", "FileOpenTarget"), "system");
  out.launchAtLogin = bool(pick(r, "launchAtLogin", "LaunchAtLogin"), false);
  out.turnNotifications = str(pick(r, "turnNotifications", "TurnNotifications"), "unfocused");
  out.approvalNotifications = bool(pick(r, "approvalNotifications", "ApprovalNotifications"), true);
  out.questionNotifications = bool(pick(r, "questionNotifications", "QuestionNotifications"), true);
  out.automationNotifications = bool(pick(r, "automationNotifications", "AutomationNotifications"), true);
  out.notificationSound = bool(pick(r, "notificationSound", "NotificationSound"), true);
  out.showContextUsage = bool(pick(r, "showContextUsage", "ShowContextUsage"), true);
  out.numberShortcuts = bool(pick(r, "numberShortcuts", "NumberShortcuts"), true);
  out.accentColor = str(pick(r, "accentColor", "AccentColor"), defaults.accentColor!);
  out.separateThemeSettings = bool(pick(r, "separateThemeSettings", "SeparateThemeSettings"), false);
  out.lightAccentColor = str(pick(r, "lightAccentColor", "LightAccentColor"), defaults.lightAccentColor!);
  out.darkAccentColor = str(pick(r, "darkAccentColor", "DarkAccentColor"), defaults.darkAccentColor!);
  out.diffMarkerMode = str(pick(r, "diffMarkerMode", "DiffMarkerMode"), "color") === "markers" ? "markers" : "color";
  out.terminalShell = str(pick(r, "terminalShell", "TerminalShell"), "powershell");
  out.terminalPosition = str(pick(r, "terminalPosition", "TerminalPosition"), "bottom") === "right" ? "right" : "bottom";
  out.terminalPanelSize = num(pick(r, "terminalPanelSize", "TerminalPanelSize"), 0);
  out.showTerminalPanelControl = bool(pick(r, "showTerminalPanelControl", "ShowTerminalPanelControl"), true);
  out.terminalPanelOpen = bool(pick(r, "terminalPanelOpen", "TerminalPanelOpen"), false);
  out.usePointerCursor = bool(pick(r, "usePointerCursor", "UsePointerCursor"), false);
  out.reduceMotion = str(pick(r, "reduceMotion", "ReduceMotion"), "system");
  out.followUpMode = str(pick(r, "followUpMode", "FollowUpMode"), "queue") === "steer" ? "steer" : "queue";
  out.reviewMode = str(pick(r, "reviewMode", "ReviewMode"), "standard");
  out.reviewFullFiles = bool(pick(r, "reviewFullFiles", "ReviewFullFiles"), false);
  out.reviewInstructions = str(pick(r, "reviewInstructions", "ReviewInstructions"), "");
  out.worktreeRoot = str(pick(r, "worktreeRoot", "WorktreeRoot"), "");
  out.worktreeFetchBeforeCreate = bool(pick(r, "worktreeFetchBeforeCreate", "WorktreeFetchBeforeCreate"), false);
  out.worktreeConfirmDelete = bool(pick(r, "worktreeConfirmDelete", "WorktreeConfirmDelete"), true);
  out.gitBranchPrefix = str(pick(r, "gitBranchPrefix", "GitBranchPrefix"), "kl/");
  out.lastSettingsPane = str(pick(r, "lastSettingsPane", "LastSettingsPane"), "General");

  const bindings = record(pick(r, "shortcutBindings", "ShortcutBindings", "shortcuts", "Shortcuts"));
  out.shortcutBindings = Object.fromEntries(Object.entries(bindings).filter((entry): entry is [string, string] => typeof entry[1] === "string"));
  out.shortcuts = out.shortcutBindings;
  out.notifications = {
    approval: out.approvalNotifications,
    progress: out.automationNotifications,
    completion: out.turnNotifications !== "never",
    ...record(pick(r, "notifications", "Notifications")),
  };
  out.pinnedIds = Array.isArray(pick(r, "pinnedIds", "PinnedIds")) ? pick(r, "pinnedIds", "PinnedIds") as string[] : [];
  out.sidebarOpen = bool(pick(r, "sidebarOpen", "SidebarOpen"), true);
  out.rightPanelWidth = num(pick(r, "rightPanelWidth", "RightPanelWidth"), 462);
  out.effort = str(pick(r, "effort", "Effort"), "");
  out.marketplaces = Array.isArray(pick(r, "marketplaces", "Marketplaces")) ? pick(r, "marketplaces", "Marketplaces") as string[] : [];
  out.modelChoice = str(pick(r, "modelChoice", "ModelChoice"), "");
  out.pinnedOpen = bool(pick(r, "pinnedOpen", "PinnedOpen"), true);
  out.recentOpen = bool(pick(r, "recentOpen", "RecentOpen"), true);
  out.projectOpen = out.isProjectSectionExpanded;
  out.activeSessionId = str(pick(r, "activeSessionId", "ActiveSessionId"), "") || null;

  return out;
}

export function mergeUiState(base: UiState, patch: UiState): UiState {
  return { ...base, ...patch };
}