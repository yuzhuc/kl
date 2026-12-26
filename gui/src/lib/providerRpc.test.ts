import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import { providerModels, providerUpsert } from "./rpc";

describe("provider RPC wrappers", () => {
  beforeEach(() => mocks.invoke.mockReset());

  it("sends all protocol URLs and model settings to provider.upsert", async () => {
    mocks.invoke.mockResolvedValue({});
    await providerUpsert({
      id: "gateway",
      enabled: true,
      protocols: {
        "openai-chat": "https://gateway.example/v1/chat/completions",
        "openai-responses": "https://gateway.example/v1/responses",
      },
      models: [
        {
          id: "gpt-5", name: "GPT-5", protocol: "openai-responses",
          url: "https://gateway.example/v1/responses", context_window: 256000,
          compact_threshold: 0.85, max_output_tokens: 16384, enabled: true,
          reasoning_effort: "high", reasoning_efforts: ["low", "high"],
        },
        {
          id: "gpt-5-mini", protocol: "openai-chat",
          context_window: 128000, compact_threshold: 0.8, max_output_tokens: 8192,
          enabled: false, reasoning_effort: "default", reasoning_efforts: [],
        },
      ],
    });

    expect(mocks.invoke).toHaveBeenCalledWith("core_request", {
      method: "provider.upsert",
      params: {
        id: "gateway",
        enabled: true,
        protocols: {
          "openai-chat": "https://gateway.example/v1/chat/completions",
          "openai-responses": "https://gateway.example/v1/responses",
        },
        models: [
          expect.objectContaining({ id: "gpt-5", context_window: 256000, enabled: true }),
          expect.objectContaining({ id: "gpt-5-mini", enabled: false }),
        ],
      },
    });
  });

  it("requests remote model discovery through provider.models", async () => {
    mocks.invoke.mockResolvedValue({ models: ["gpt-5"] });
    await providerModels("gateway");
    expect(mocks.invoke).toHaveBeenCalledWith("core_request", {
      method: "provider.models",
      params: { id: "gateway" },
    });
  });
});
