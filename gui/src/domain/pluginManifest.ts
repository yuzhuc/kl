export interface PluginManifestInfo {
  name: string;
  version: string;
  description: string;
  author: string;
  category: string;
  website: string;
  capabilities: string;
  hasHooks: boolean;
}

function text(row: Record<string, unknown>, ...keys: string[]): string {
  for (const key of keys) {
    const value = row[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  return "";
}

export function parsePluginManifest(raw: string, fallbackName: string): PluginManifestInfo | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
  const row = parsed as Record<string, unknown>;
  const capabilities = Array.isArray(row.capabilities)
    ? row.capabilities.filter((value): value is string => typeof value === "string").join(" · ")
    : text(row, "capabilities");
  return {
    name: text(row, "name", "id") || fallbackName,
    version: text(row, "version"),
    description: text(row, "description"),
    author: text(row, "author"),
    category: text(row, "category"),
    website: text(row, "website", "homepage"),
    capabilities,
    hasHooks: Array.isArray(row.hooks) && row.hooks.length > 0,
  };
}