export type Page = "chat" | "library" | "review" | "plugins" | "projects" | "automation";

export const SETTINGS_PANES = [
  "General", "Notifications", "Import", "Appearance", "Archived", "Storage", "Config", "Models",
  "Personalization", "Memory", "Shortcuts", "Providers", "Usage",
  "Plugins", "Passwords", "CloudPc",
  "Hooks", "Connections", "CodeReview", "Git", "Audit", "Environments", "Worktrees",
] as const;
export type Pane = (typeof SETTINGS_PANES)[number];

export interface SessionRow {
  id: string;
  title: string;
  workspace: string;
  preview?: string;
  archived?: boolean;
  unread?: boolean;
  pinned?: boolean;
  createdAt?: string;
  updatedAt?: string;
  pinnedOrder?: number;
  sortOrder?: number;
  inputTokens?: number;
  outputTokens?: number;
  costUsd?: number;
}

export interface WorkspaceRow {
  id: string;
  name: string;
  path: string;
  isExpanded?: boolean;
  isPinned?: boolean;
}

export type AttachmentRef = { name: string; path: string; attachmentId?: string };

export interface Msg {
  seq?: number;
  id?: string;
  role: "user" | "assistant" | "tool";
  text: string;
  apiText?: string;
  pending?: boolean;
  meta?: string;
  kind?: string;
  toolCallId?: string;
  toolName?: string;
  toolKind?: string;
  toolStatus?: "running" | "done" | "failed" | "cancelled";
  toolInput?: string;
  toolOutput?: string;
  toolSummary?: string;
  toolDiff?: string;
  timestamp?: string;
  createdAt?: string;
  durationMs?: number;
  turnStartedAt?: string;
  turnTools?: number;
  turnInputTokens?: number;
  turnOutputTokens?: number;
  turnDetail?: string;
  liked?: boolean;
  attachments?: string[];
  action?: "approval" | "user_input";
  actionId?: string;
  questions?: unknown[];
}

export interface PluginRow {
  name: string;
  id?: string;
  enabled: boolean;
  loaded?: boolean;
  description?: string;
  version?: string;
  status?: string;
  kind?: string;
  healthy?: boolean;
  detail?: string;
  manifestPath?: string;
  author?: string;
  category?: string;
  website?: string;
  capabilities?: string;
  hasHooks?: boolean;
}

export type ProviderProtocol = "openai-chat" | "anthropic" | "openai-responses";

export interface ProviderProtocolUrls {
  "openai-chat"?: string;
  anthropic?: string;
  "openai-responses"?: string;
}

export interface ProviderModelInput {
  id: string;
  name?: string;
  protocol: string;
  url?: string;
  context_window: number;
  compact_threshold: number;
  max_output_tokens: number;
  enabled: boolean;
  reasoning_effort: string;
  reasoning_efforts: string[];
}

export interface ProviderModelsResult {
  provider: string;
  protocol: string;
  url: string;
  models: string[];
}

export interface ProviderModelConfig {
  provider: string;
  model: string;
  name: string;
  protocol: string;
  url: string;
  contextWindow: number;
  compactThreshold: number;
  maxOutputTokens: number;
  enabled: boolean;
  reasoningEffort: string;
  reasoningEfforts: string[];
  capabilities: string[];
  keyConfigured: boolean;
  available: boolean;
  detail: string;
}

export interface ProviderRow {
  id?: string;
  name?: string;
  note?: string;
  website?: string;
  enabled?: boolean;
  models?: string[];
  configuredModels?: ProviderModelConfig[];
  protocols?: Partial<Record<ProviderProtocol, string>>;
  keyConfigured?: boolean;
  available?: boolean;
  detail?: string;
  isDefault?: boolean;
}

export interface ModelRow {
  provider: string;
  model: string;
  name: string;
  enabled: boolean;
  reasoningEffort?: string;
  reasoningEfforts?: string[];
}

export interface RightPanelTab {
  id: string;
  kind: "browser" | "terminal";
  title: string;
  url?: string;
  navigationId?: number;
  loading?: boolean;
  browserError?: string;
  shell?: string;
  cwd?: string;
}


export const EFFORTS = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"] as const;

export const PANE_ZH: Record<string, string> = {
  General: "通用", Notifications: "通知", Import: "导入", Appearance: "外观", Archived: "已归档会话",
  Storage: "存储", Config: "配置", Personalization: "个性化", Shortcuts: "键盘快捷键", Providers: "模型提供商",
  Usage: "用量", Plugins: "插件", Passwords: "密码", CloudPc: "云电脑", Hooks: "钩子",
  Connections: "连接", CodeReview: "代码审查", Git: "Git", Environments: "环境", Worktrees: "工作树",
  Memory: "记忆", Models: "模型", Audit: "审计日志",
};

export function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
