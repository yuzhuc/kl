import { describe, expect, it } from "vitest";
import type { ModelRow } from "../lib/model";
import {
  composerModelOptions, effortAtFraction, effortStateValue, resolveComposerEfforts, resolveComposerModelLabel,
  selectedComposerModel,
} from "./composerModels";

describe("composer effort resolution", () => {
  it("prefers a saved supported effort", () => {
    expect(resolveComposerEfforts(["low", "medium", "high"], "medium", "high")).toEqual({
      ids: ["low", "medium", "high"],
      current: "high",
    });
  });

  it("uses the model default when no saved tier applies", () => {
    expect(resolveComposerEfforts(["low", "medium", "high"], "medium", undefined)).toEqual({
      ids: ["low", "medium", "high"],
      current: "medium",
    });
  });

  it("falls back to the nearest lower tier and normalizes values", () => {
    expect(resolveComposerEfforts(["LOW", "medium"], "high", "ultra")).toEqual({
      ids: ["low", "medium"],
      current: "medium",
    });
    expect(resolveComposerEfforts(["high", "low"], undefined, "medium")).toEqual({
      ids: ["high", "low"],
      current: "low",
    });
  });

  it("uses the shared fallback list and maps default back to empty state", () => {
    const result = resolveComposerEfforts([], undefined, undefined);
    expect(result).toEqual({ ids: ["default", "low", "medium", "high"], current: "default" });
    expect(effortStateValue(result.current)).toBe("");
  });

  it("snaps a live drag fraction to the nearest available tier", () => {
    expect(effortAtFraction(["low", "medium", "high"], 0)).toBe("low");
    expect(effortAtFraction(["low", "medium", "high"], 0.51)).toBe("medium");
    expect(effortAtFraction(["low", "medium", "high"], 2)).toBe("high");
    expect(effortAtFraction([], 0.4)).toBe("default");
  });
});

describe("composer model options", () => {
  const models: ModelRow[] = [
    { provider: "openai", model: "gpt-5", name: "GPT-5", enabled: true },
    { provider: "deepseek", model: "deepseek-chat", name: "Chat", enabled: true },
    { provider: "hidden", model: "off", name: "Off", enabled: false },
  ];

  it("keeps enabled models and formats a readable label", () => {
    expect(composerModelOptions(models)).toEqual([
      { id: "openai/gpt-5", label: "Openai GPT 5", provider: "openai", model: "gpt-5" },
      { id: "deepseek/deepseek-chat", label: "Deepseek Chat", provider: "deepseek", model: "deepseek-chat" },
    ]);
    expect(selectedComposerModel(models, "openai/gpt-5")?.name).toBe("GPT-5");
  });
});
describe("composer model label fallback", () => {
  it("prefers the selected model option label", () => {
    expect(resolveComposerModelLabel(
      [{ provider: "deepseek", model: "deepseek-chat", name: "Chat", enabled: true }],
      "deepseek/deepseek-chat",
      "fallback",
      "模型",
    )).toBe("Deepseek Chat");
  });

  it("uses the saved model verbatim when no catalog row exists", () => {
    expect(resolveComposerModelLabel([], "", "deepseek-flash", "模型")).toBe("deepseek-flash");
  });

  it("formats provider/model choices and falls back to the provided label", () => {
    expect(resolveComposerModelLabel([], "deepseek/deepseek-flash", "", "模型")).toBe("Deepseek Flash");
    expect(resolveComposerModelLabel([], "", "", "模型")).toBe("模型");
  });
});
