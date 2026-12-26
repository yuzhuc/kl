import { describe, expect, it } from "vitest";
import { cachedProviderRows, normalizeProviderRows, parseProviderCache, serializeProviderCache } from "./providerCache";
import type { ProviderRow } from "../lib/model";

const provider: ProviderRow = {
  id: "deepseek",
  name: "DeepSeek",
  enabled: true,
  keyConfigured: true,
  isDefault: true,
  protocols: { "openai-chat": "https://api.deepseek.com/v1/chat/completions" },
  configuredModels: [{
    provider: "deepseek", model: "deepseek-chat", name: "DeepSeek Chat", protocol: "openai-chat",
    url: "https://api.deepseek.com/v1/chat/completions", contextWindow: 128000, compactThreshold: 0.8,
    maxOutputTokens: 8192, enabled: true, reasoningEffort: "medium", reasoningEfforts: ["low", "medium", "high"],
    capabilities: ["tools"], keyConfigured: true, available: true, detail: "default",
  }],
  models: ["deepseek-chat"],
};

describe("provider cache", () => {
  it("round-trips cards and models without credentials", () => {
    const raw = serializeProviderCache([provider], {
      deepseek: { displayName: "团队 DeepSeek", note: "共享额度", website: "https://www.deepseek.com" },
    }, "2026-01-01T00:00:00.000Z");
    expect(raw).not.toMatch(/api[_-]?key|secret/i);
    const file = parseProviderCache(raw);
    expect(file).not.toBeNull();
    const row = cachedProviderRows(file!, {
      deepseek: { displayName: "团队 DeepSeek", note: "共享额度", website: "https://www.deepseek.com" },
    })[0];
    expect(row).toMatchObject({
      id: "deepseek", name: "团队 DeepSeek", note: "共享额度", website: "https://www.deepseek.com",
      enabled: true, keyConfigured: true, models: ["deepseek-chat"],
    });
    expect(row.configuredModels?.[0]).toMatchObject({
      protocol: "openai-chat", contextWindow: 128000, compactThreshold: 0.8, maxOutputTokens: 8192,
      reasoningEfforts: ["low", "medium", "high"],
    });
  });

  it("accepts PascalCase files and rejects corrupt or unknown versions", () => {
    const raw = JSON.stringify({
      Version: 1,
      SavedAt: "now",
      Providers: [{ Id: "local", Name: "Local", Enabled: false, Models: ["local-model"] }],
    });
    expect(parseProviderCache(raw)?.providers[0]).toMatchObject({ id: "local", enabled: false, models: ["local-model"] });
    expect(parseProviderCache("not json")).toBeNull();
    expect(parseProviderCache('{"Version":999,"Providers":[]}')).toBeNull();
  });

  it("deduplicates ids and assigns stable copy suffixes like Avalonia", () => {
    const rows = normalizeProviderRows([
      { id: "z", name: "Alpha", enabled: true },
      { id: "b", name: "Alpha", isDefault: true },
      { id: "a", name: "Alpha", enabled: false },
      { id: "c", name: "Alpha", enabled: true },
      { id: "Z", name: "duplicate id" },
    ]);
    expect(rows.map((row) => row.id)).toEqual(["b", "c", "z", "a"]);
    expect(rows.map((row) => row.name)).toEqual(["Alpha", "Alpha copy", "Alpha copycopy", "Alpha copycopycopy"]);
  });

  it("keeps cached profile fields when the preference is absent", () => {
    const file = parseProviderCache(JSON.stringify({
      Version: 1,
      Providers: [{ Id: "cached", Name: "Cached", Note: "note", Website: "https://example.com" }],
    }));
    expect(cachedProviderRows(file!)[0]).toMatchObject({ note: "note", website: "https://example.com" });
  });
});
