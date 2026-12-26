import { describe, expect, it } from "vitest";
import {
  appendEndpointSuffix, buildProviderProtocols, normalizeProviderId, parseProviderCatalog, reasoningDefault,
  toProviderModelInput, validateProviderConnection, validateProviderModel,
} from "./providerConfig";

describe("provider endpoint configuration", () => {
  it("builds complete protocol URLs for each suffix mode", () => {
    const protocols = buildProviderProtocols("https://api.example.com/", 2);
    expect(protocols).toEqual({
      "openai-chat": "https://api.example.com/v1/chat/completions",
      anthropic: "https://api.example.com/v1/messages",
      "openai-responses": "https://api.example.com/v1/responses",
    });
    expect(appendEndpointSuffix("https://api.example.com/chat/completions", 1, "/chat/completions", "/v1/chat/completions"))
      .toBe("https://api.example.com/chat/completions");
    expect(buildProviderProtocols("https://api.example.com/custom", 0)["openai-chat"])
      .toBe("https://api.example.com/custom");
  });

  it("derives stable ASCII and non-ASCII provider ids", () => {
    expect(normalizeProviderId(" DeepSeek Team ")).toBe("deepseek-team");
    expect(normalizeProviderId("深度求索")).toMatch(/^provider-[0-9a-f]{12}$/);
    expect(normalizeProviderId("深度求索")).toBe(normalizeProviderId("深度求索"));
  });

  it("validates connection URLs and model fields", () => {
    expect(validateProviderConnection({ "openai-chat": "https://api.example.com/v1/chat/completions" }, {
      "openai-chat": true, anthropic: false, "openai-responses": false,
    })).toBe(true);
    expect(validateProviderConnection({ "openai-chat": "api.example.com" }, {
      "openai-chat": true, anthropic: false, "openai-responses": false,
    })).toBe(false);
    expect(validateProviderModel({
      id: "model-a", protocol: "openai-chat", url: "https://api.example.com/v1/chat/completions",
      contextWindow: "128000", compactThreshold: "0.8", maxOutputTokens: "8192", reasoningEfforts: ["medium"],
    }, [])).toBeNull();
    expect(validateProviderModel({
      id: "model-a", protocol: "openai-chat", url: "https://api.example.com/v1/chat/completions",
      contextWindow: "128000", compactThreshold: "1.5", maxOutputTokens: "8192", reasoningEfforts: ["medium"],
    }, [])).toBe("threshold-invalid");
    expect(validateProviderModel({
      id: "model-a", protocol: "openai-chat", url: "https://api.example.com/v1/chat/completions",
      contextWindow: "128000", compactThreshold: "0.8", maxOutputTokens: "8192", reasoningEfforts: ["medium"],
    }, [{ model: "MODEL-A" }])).toBe("model-duplicate");
  });
});

describe("provider catalog parsing", () => {
  it("merges protocol URLs, models, config state, and credential status", () => {
    const catalog = parseProviderCatalog({
      active_provider: "deepseek",
      active_model: "deepseek-chat",
      providers: [{
        provider: "deepseek",
        protocols: { "openai-chat": "https://api.deepseek.com/chat/completions", anthropic: "https://api.deepseek.com/messages" },
      }],
      models: [{
        provider: "deepseek", model: "deepseek-chat", name: "DeepSeek Chat", protocol: "openai-chat",
        url: "https://api.deepseek.com/chat/completions", context_window: 128000, compact_threshold: 0.8,
        max_output_tokens: 8192, enabled: true, reasoning_effort: "medium", reasoning_efforts: ["low", "medium", "high"],
        key_configured: true, available: true, detail: "ok",
      }],
    }, {
      config: { providers: { deepseek: { enabled: false } } },
      providers: { providers: [{ id: "deepseek", key_configured: true }] },
    });

    expect(catalog.activeProvider).toBe("deepseek");
    expect(catalog.models).toHaveLength(1);
    expect(catalog.models[0].reasoningEfforts).toEqual(["low", "medium", "high"]);
    const provider = catalog.providers[0];
    expect(provider.enabled).toBe(false);
    expect(provider.keyConfigured).toBe(true);
    expect(provider.protocols?.anthropic).toBe("https://api.deepseek.com/messages");
    expect(provider.configuredModels?.[0].contextWindow).toBe(128000);
  });

  it("keeps a provider returned only by Core config", () => {
    const catalog = parseProviderCatalog({ models: [] }, {
      config: { providers: { local: { enabled: false } } },
      providers: { providers: [{ id: "local", key_configured: true }] },
    });
    expect(catalog.providers).toEqual([expect.objectContaining({ id: "local", enabled: false, keyConfigured: true })]);
  });

  it("preserves model safety settings when converting RPC inputs", () => {
    expect(toProviderModelInput({
      provider: "p", model: "m", name: "M", protocol: "openai-responses", url: "https://api.example.com/responses",
      contextWindow: 256000, compactThreshold: 0.9, maxOutputTokens: 16384, enabled: false,
      reasoningEffort: "high", reasoningEfforts: ["low", "high"], capabilities: [], keyConfigured: true,
      available: true, detail: "",
    })).toEqual({
      id: "m", name: "M", protocol: "openai-responses", url: "https://api.example.com/responses",
      context_window: 256000, compact_threshold: 0.9, max_output_tokens: 16384, enabled: false,
      reasoning_effort: "high", reasoning_efforts: ["low", "high"],
    });
  });

  it("keeps a valid reasoning default and falls back to medium", () => {
    expect(reasoningDefault(["low", "medium"], "low")).toBe("low");
    expect(reasoningDefault(["low", "medium"], "max")).toBe("medium");
    expect(reasoningDefault(["high"], "")).toBe("high");
  });
});
