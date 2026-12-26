import { asArray, asRecord, bool, num, str } from "../lib/parse";
import type {
  ModelRow, ProviderModelConfig, ProviderModelInput, ProviderProtocol, ProviderProtocolUrls, ProviderRow,
} from "../lib/model";

export const PROVIDER_PROTOCOLS: Array<{
  id: ProviderProtocol;
  label: string;
  shortSuffix: string;
  versionedSuffix: string;
  placeholder: string;
}> = [
  { id: "openai-chat", label: "OpenAI Chat", shortSuffix: "/chat/completions", versionedSuffix: "/v1/chat/completions", placeholder: "https://api.deepseek.com/chat/completions" },
  { id: "anthropic", label: "Anthropic", shortSuffix: "/messages", versionedSuffix: "/v1/messages", placeholder: "https://api.deepseek.com/messages" },
  { id: "openai-responses", label: "OpenAI Responses", shortSuffix: "/responses", versionedSuffix: "/v1/responses", placeholder: "https://api.deepseek.com/responses" },
];

export const REASONING_LEVELS = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"] as const;
export const DEFAULT_REASONING_LEVELS = ["low", "medium", "high", "max"];

export function appendEndpointSuffix(
  url: string,
  suffixIndex: number,
  shortSuffix: string,
  versionedSuffix: string,
): string {
  const trimmed = url.trim().replace(/\/+$/, "");
  if (!trimmed) return "";
  const suffix = suffixIndex === 1 ? shortSuffix : suffixIndex === 2 ? versionedSuffix : "";
  if (!suffix || trimmed.toLowerCase().endsWith(suffix.toLowerCase())) return trimmed;
  return trimmed + suffix;
}

export function buildProviderProtocols(baseUrl: string, suffixIndex: number): ProviderProtocolUrls {
  const result: ProviderProtocolUrls = {};
  for (const protocol of PROVIDER_PROTOCOLS) {
    result[protocol.id] = appendEndpointSuffix(
      baseUrl, suffixIndex, protocol.shortSuffix, protocol.versionedSuffix,
    );
  }
  return result;
}

export function protocolUrl(urls: ProviderProtocolUrls, protocol: ProviderProtocol): string {
  return urls[protocol]?.trim() ?? "";
}

export function normalizeProviderId(name: string): string {
  const normalized = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^[-_.]+|[-_.]+$/g, "");
  if (normalized) return normalized;

  // Stable fallback for non-ASCII names; mirrors the old GUI's provider-<suffix> shape.
  let first = 2166136261;
  let second = 5381;
  for (const char of name.trim()) {
    first = Math.imul(first ^ char.codePointAt(0)!, 16777619);
    second = Math.imul(second, 33) ^ char.codePointAt(0)!;
  }
  const suffix = ((first >>> 0).toString(16).padStart(8, "0")
    + (second >>> 0).toString(16).padStart(8, "0")).slice(0, 12);
  return `provider-${suffix}`;
}

export function isHttpUrl(value: string): boolean {
  try {
    const url = new URL(value.trim());
    return url.protocol === "http:" || url.protocol === "https:";
  } catch {
    return false;
  }
}

export function validateProviderWebsite(website: string): boolean {
  return !website.trim() || isHttpUrl(website);
}

export function validateProviderConnection(urls: ProviderProtocolUrls, enabled: Record<ProviderProtocol, boolean>): boolean {
  for (const protocol of PROVIDER_PROTOCOLS) {
    if (!enabled[protocol.id]) continue;
    const url = protocolUrl(urls, protocol.id);
    if (!url || !isHttpUrl(url)) return false;
  }
  return PROVIDER_PROTOCOLS.some((protocol) => enabled[protocol.id]);
}

export type ProviderModelError =
  | "model-id-required"
  | "model-url-invalid"
  | "context-invalid"
  | "threshold-invalid"
  | "output-invalid"
  | "model-duplicate"
  | "reasoning-required";

export interface ProviderModelDraft {
  id: string;
  protocol: ProviderProtocol;
  url: string;
  contextWindow: string;
  compactThreshold: string;
  maxOutputTokens: string;
  reasoningEfforts: string[];
}

export function validateProviderModel(
  draft: ProviderModelDraft,
  models: Array<{ model: string }>,
  editingId?: string,
): ProviderModelError | null {
  const id = draft.id.trim();
  if (!id) return "model-id-required";
  if (!isHttpUrl(draft.url)) return "model-url-invalid";
  const contextWindow = Number(draft.contextWindow.trim());
  if (!Number.isInteger(contextWindow) || contextWindow <= 0) return "context-invalid";
  const threshold = Number(draft.compactThreshold.trim());
  if (!Number.isFinite(threshold) || threshold <= 0 || threshold > 1) return "threshold-invalid";
  const maxOutput = Number(draft.maxOutputTokens.trim());
  if (!Number.isInteger(maxOutput) || maxOutput <= 0) return "output-invalid";
  if (models.some((model) => model.model.toLowerCase() === id.toLowerCase() && model.model.toLowerCase() !== (editingId ?? "").toLowerCase())) {
    return "model-duplicate";
  }
  if (draft.reasoningEfforts.length === 0) return "reasoning-required";
  return null;
}

export function reasoningDefault(efforts: string[], current = ""): string {
  if (efforts.includes(current)) return current;
  return efforts.includes("medium") ? "medium" : (efforts[0] ?? "");
}

export function toProviderModelInput(model: ProviderModelConfig): ProviderModelInput {
  return {
    id: model.model,
    ...(model.name ? { name: model.name } : {}),
    protocol: model.protocol,
    ...(model.url ? { url: model.url } : {}),
    context_window: model.contextWindow,
    compact_threshold: model.compactThreshold,
    max_output_tokens: model.maxOutputTokens,
    enabled: model.enabled,
    reasoning_effort: model.reasoningEffort || "default",
    reasoning_efforts: model.reasoningEfforts,
  };
}

export interface ProviderCatalog {
  providers: ProviderRow[];
  models: ModelRow[];
  activeProvider: string;
  activeModel: string;
}

function readProtocols(value: unknown): Partial<Record<ProviderProtocol, string>> {
  const row = asRecord(value);
  const protocols: Partial<Record<ProviderProtocol, string>> = {};
  for (const protocol of PROVIDER_PROTOCOLS) {
    const url = row[protocol.id];
    if (typeof url === "string" && url.trim()) protocols[protocol.id] = url.trim();
  }
  return protocols;
}

function readStringArray(value: unknown): string[] {
  const direct = Array.isArray(value) ? value : asArray(value);
  return direct.filter((item): item is string => typeof item === "string" && item.length > 0);
}

export function parseProviderCatalog(result: unknown, configResult?: unknown): ProviderCatalog {
  const root = asRecord(result);
  const providers = new Map<string, ProviderRow>();
  const models: ModelRow[] = [];

  const ensureProvider = (id: string, name = id): ProviderRow => {
    const key = id.toLowerCase();
    let row = providers.get(key);
    if (!row) {
      row = { id, name, enabled: true, models: [], configuredModels: [], protocols: {} };
      providers.set(key, row);
    }
    return row;
  };

  for (const raw of asArray(root, "providers")) {
    const row = asRecord(raw);
    const id = str(row, "provider", "id");
    if (!id) continue;
    const provider = ensureProvider(id);
    provider.protocols = { ...(provider.protocols ?? {}), ...readProtocols(row.protocols) };
  }

  for (const raw of asArray(root, "models")) {
    const row = asRecord(raw);
    const providerId = str(row, "provider", "provider_id");
    const modelId = str(row, "model", "id");
    if (!providerId || !modelId) continue;
    const provider = ensureProvider(providerId);
    const summary: ProviderModelConfig = {
      provider: providerId,
      model: modelId,
      name: str(row, "name") || modelId,
      protocol: str(row, "protocol") || "openai-chat",
      url: str(row, "url"),
      contextWindow: num(row.context_window, 128000),
      compactThreshold: num(row.compact_threshold, 0.8),
      maxOutputTokens: num(row.max_output_tokens, 8192),
      enabled: bool(row, "enabled", true),
      reasoningEffort: str(row, "reasoning_effort") || "default",
      reasoningEfforts: readStringArray(row.reasoning_efforts),
      capabilities: readStringArray(row.capabilities),
      keyConfigured: bool(row, "key_configured", false),
      available: bool(row, "available", true),
      detail: str(row, "detail"),
    };
    provider.configuredModels = [...(provider.configuredModels ?? []), summary];
    provider.models = [...(provider.models ?? []), modelId];
    provider.keyConfigured = Boolean(provider.keyConfigured || summary.keyConfigured);
    provider.available = Boolean(provider.available || summary.available);
    provider.detail = provider.detail || summary.detail;
    if (summary.url) {
      for (const protocol of PROVIDER_PROTOCOLS) {
        if (protocol.id === summary.protocol && !provider.protocols?.[protocol.id]) {
          provider.protocols = { ...(provider.protocols ?? {}), [protocol.id]: summary.url };
        }
      }
    }
    models.push({
      provider: providerId,
      model: modelId,
      name: summary.name,
      enabled: summary.enabled,
      reasoningEffort: summary.reasoningEffort,
      reasoningEfforts: summary.reasoningEfforts,
    });
  }

  const configRoot = asRecord(configResult);
  const configBody = asRecord(configRoot.config);
  const configuredProviders = asRecord(configBody.providers);
  for (const [id, raw] of Object.entries(configuredProviders)) {
    if (!id) continue;
    const entry = asRecord(raw);
    const provider = ensureProvider(id);
    if (typeof entry.enabled === "boolean") provider.enabled = entry.enabled;
  }

  // config.get's redacted catalog reports credential state even for providers with no models.
  const redactedProviders = asRecord(configRoot.providers).providers;
  for (const raw of Array.isArray(redactedProviders) ? redactedProviders : []) {
    const entry = asRecord(raw);
    const id = str(entry, "id", "provider");
    if (!id) continue;
    const provider = ensureProvider(id);
    if (typeof entry.key_configured === "boolean") provider.keyConfigured = entry.key_configured;
    if (typeof entry.enabled === "boolean" && typeof asRecord(configuredProviders[id]).enabled !== "boolean") {
      provider.enabled = entry.enabled;
    }
  }

  for (const provider of providers.values()) {
    if (!provider.configuredModels || provider.configuredModels.length === 0) {
      provider.enabled = provider.enabled !== false;
    } else if (typeof provider.enabled !== "boolean") {
      provider.enabled = provider.configuredModels.some((model) => model.enabled);
    }
  }

  return {
    providers: [...providers.values()],
    models,
    activeProvider: str(root, "active_provider"),
    activeModel: str(root, "active_model"),
  };
}
