import { PROVIDER_PROTOCOLS } from "./providerConfig";
import type { ProviderModelConfig, ProviderRow } from "../lib/model";

export const PROVIDER_CACHE_VERSION = 1;

export interface ProviderCacheProfile {
  displayName?: string;
  note?: string;
  website?: string;
}

export interface ProviderCacheFile {
  version: number;
  savedAt: string;
  providers: ProviderRow[];
}

type Row = Record<string, unknown>;

function asRow(value: unknown): Row {
  return value !== null && typeof value === "object" ? value as Row : {};
}

function pick(row: Row, ...keys: string[]): unknown {
  for (const key of keys) {
    if (Object.prototype.hasOwnProperty.call(row, key)) return row[key];
    const found = Object.keys(row).find((name) => name.toLowerCase() === key.toLowerCase());
    if (found) return row[found];
  }
  return undefined;
}

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function flag(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function numberValue(value: unknown, fallback: number): number {
  const parsed = typeof value === "number" ? value : Number(value);
  return Number.isFinite(parsed) ? parsed : fallback;
}

function stringList(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === "string" && item.length > 0) : [];
}

function protocols(value: unknown): Partial<Record<"openai-chat" | "anthropic" | "openai-responses", string>> {
  const row = asRow(value);
  const out: Partial<Record<"openai-chat" | "anthropic" | "openai-responses", string>> = {};
  for (const protocol of PROVIDER_PROTOCOLS) {
    const url = text(pick(row, protocol.id, protocol.id.replace(/-/g, "_"))).trim();
    if (url) out[protocol.id] = url;
  }
  return out;
}

function modelFromCache(raw: unknown, providerId: string, keyConfigured: boolean): ProviderModelConfig | null {
  if (typeof raw === "string") {
    return {
      provider: providerId, model: raw, name: raw, protocol: "openai-chat", url: "",
      contextWindow: 128000, compactThreshold: 0.8, maxOutputTokens: 8192, enabled: true,
      reasoningEffort: "default", reasoningEfforts: [], capabilities: [], keyConfigured,
      available: true, detail: "",
    };
  }
  const row = asRow(raw);
  const model = text(pick(row, "Model", "model", "id")).trim();
  if (!model) return null;
  return {
    provider: text(pick(row, "Provider", "provider")) || providerId,
    model,
    name: text(pick(row, "Name", "name")) || model,
    protocol: text(pick(row, "Protocol", "protocol")) || "openai-chat",
    url: text(pick(row, "Url", "url")),
    contextWindow: numberValue(pick(row, "ContextWindow", "contextWindow", "context_window"), 128000),
    compactThreshold: numberValue(pick(row, "CompactThreshold", "compactThreshold", "compact_threshold"), 0.8),
    maxOutputTokens: numberValue(pick(row, "MaxOutputTokens", "maxOutputTokens", "max_output_tokens"), 8192),
    enabled: flag(pick(row, "Enabled", "enabled"), true),
    reasoningEffort: text(pick(row, "ReasoningEffort", "reasoningEffort", "reasoning_effort")) || "default",
    reasoningEfforts: stringList(pick(row, "ReasoningEfforts", "reasoningEfforts", "reasoning_efforts")),
    capabilities: stringList(pick(row, "Capabilities", "capabilities")),
    keyConfigured: flag(pick(row, "KeyConfigured", "keyConfigured", "key_configured"), keyConfigured),
    available: flag(pick(row, "Available", "available"), true),
    detail: text(pick(row, "Detail", "detail")),
  };
}

function providerFromCache(raw: unknown): ProviderRow | null {
  const row = asRow(raw);
  const id = text(pick(row, "Id", "id")).trim();
  if (!id) return null;
  const keyConfigured = flag(pick(row, "KeyConfigured", "keyConfigured", "key_configured"), false);
  const rawModels = pick(row, "Models", "models", "configuredModels", "configured_models");
  const configuredModels = Array.isArray(rawModels)
    ? rawModels.map((item) => modelFromCache(item, id, keyConfigured)).filter((item): item is ProviderModelConfig => item !== null)
    : [];
  const rawProtocols = pick(row, "Protocols", "protocols");
  return {
    id,
    name: text(pick(row, "Name", "name")) || id,
    note: text(pick(row, "Note", "note")),
    website: text(pick(row, "Website", "website")),
    isDefault: flag(pick(row, "IsDefault", "isDefault", "is_default"), false),
    enabled: flag(pick(row, "Enabled", "enabled"), true),
    keyConfigured,
    available: flag(pick(row, "Available", "available"), true),
    detail: text(pick(row, "Detail", "detail")),
    protocols: protocols(rawProtocols),
    configuredModels,
    models: configuredModels.map((model) => model.model),
  };
}

function compareProviderText(a: string, b: string): number {
  return a.localeCompare(b, undefined, { sensitivity: "accent" });
}

/** Removes duplicate ids, then gives colliding names Avalonia's copy suffixes. */
export function normalizeProviderRows(rows: ProviderRow[]): ProviderRow[] {
  const unique: ProviderRow[] = [];
  const seen = new Set<string>();
  for (const row of rows) {
    const id = (row.id || row.name || "").trim();
    if (!id || seen.has(id.toLowerCase())) continue;
    seen.add(id.toLowerCase());
    unique.push({ ...row, id: row.id || id });
  }

  const used = new Set<string>();
  return unique
    .map((row, index) => ({ row, index }))
    .sort((a, b) =>
      Number(b.row.isDefault === true) - Number(a.row.isDefault === true)
      || Number(b.row.enabled !== false) - Number(a.row.enabled !== false)
      || compareProviderText(a.row.name || a.row.id || "", b.row.name || b.row.id || "")
      || compareProviderText(a.row.id || "", b.row.id || "")
      || a.index - b.index)
    .map(({ row }) => {
      const base = (row.name || "").trim() || row.id || "";
      if (!used.has(base.toLowerCase())) {
        used.add(base.toLowerCase());
        return { ...row, name: base };
      }
      let suffix = " copy";
      let candidate = base + suffix;
      while (used.has(candidate.toLowerCase())) {
        suffix += "copy";
        candidate = base + suffix;
      }
      used.add(candidate.toLowerCase());
      return { ...row, name: candidate };
    });
}

/** Reads the legacy GUI's versioned, credential-free provider cache. */
export function parseProviderCache(raw: string | null | undefined): ProviderCacheFile | null {
  if (!raw) return null;
  try {
    const root = asRow(JSON.parse(raw));
    if (numberValue(pick(root, "Version", "version"), 0) !== PROVIDER_CACHE_VERSION) return null;
    const rows = pick(root, "Providers", "providers");
    if (!Array.isArray(rows)) return null;
    const providers = normalizeProviderRows(rows.map(providerFromCache).filter((item): item is ProviderRow => item !== null));
    return {
      version: PROVIDER_CACHE_VERSION,
      savedAt: text(pick(root, "SavedAt", "savedAt")),
      providers,
    };
  } catch {
    return null;
  }
}

/** Applies GUI-local display profiles without changing credentials or Core truth. */
export function cachedProviderRows(
  file: ProviderCacheFile,
  profiles: Record<string, ProviderCacheProfile> = {},
): ProviderRow[] {
  return normalizeProviderRows(file.providers.map((row) => {
    const id = row.id || "";
    const profile = profiles[id.toLowerCase()] ?? profiles[id];
    return {
      ...row,
      name: profile?.displayName?.trim() || row.name || id,
      note: profile ? (profile.note ?? "") : (row.note ?? ""),
      website: profile ? (profile.website ?? "") : (row.website ?? ""),
    };
  }));
}

/** Serializes only display/model metadata; credentials never enter this file. */
export function serializeProviderCache(
  providers: ProviderRow[],
  profiles: Record<string, ProviderCacheProfile> = {},
  savedAt = new Date().toISOString(),
): string {
  const rows = normalizeProviderRows(providers).flatMap((row) => {
    const id = (row.id || row.name || "").trim();
    if (!id) return [];
    const profile = profiles[id.toLowerCase()] ?? profiles[id];
    return [{
      Id: id,
      Name: profile?.displayName?.trim() || row.name?.trim() || id,
      Note: profile ? (profile.note ?? "") : (row.note ?? ""),
      Website: profile ? (profile.website ?? "") : (row.website ?? ""),
      IsDefault: row.isDefault === true,
      Enabled: row.enabled !== false,
      KeyConfigured: row.keyConfigured === true,
      Models: (row.configuredModels ?? []).map((model) => ({
        Provider: model.provider || id,
        Model: model.model,
        Name: model.name || model.model,
        Protocol: model.protocol,
        Url: model.url || "",
        ContextWindow: model.contextWindow,
        CompactThreshold: model.compactThreshold,
        MaxOutputTokens: model.maxOutputTokens,
        Enabled: model.enabled,
        KeyConfigured: model.keyConfigured,
        ReasoningEffort: model.reasoningEffort || "default",
        ReasoningEfforts: model.reasoningEfforts ?? [],
        Capabilities: model.capabilities ?? [],
        Available: model.available,
        Detail: model.detail || "",
      })),
      Protocols: row.protocols ?? {},
    }];
  });
  return JSON.stringify({ Version: PROVIDER_CACHE_VERSION, SavedAt: savedAt, Providers: rows }, null, 2);
}
