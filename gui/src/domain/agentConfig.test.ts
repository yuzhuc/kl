import { describe, expect, it } from "vitest";
import { agentSettingsPatch, parseAgentSettings } from "./agentConfig";

describe("agent settings mapping", () => {
  it("parses the Core response and applies safe defaults", () => {
    const settings = parseAgentSettings({
      reasoning_effort: "high",
      web_search: true,
      network_access: true,
      output_verbosity: "concise",
      reasoning_summary: "detailed",
      memory_enabled: true,
      plugins_enabled: true,
      custom_instructions: "be brief",
      personal_style: "professional",
      warmth: "low",
      enthusiasm: "high",
      emoji_usage: "less",
      visual_answers: "on",
      heading_style: "concise",
      quick_answers: true,
    });
    expect(settings).toMatchObject({
      reasoningEffort: "high", webSearch: true, networkAccess: true, outputVerbosity: "concise",
      reasoningSummary: "detailed", memoryEnabled: true, pluginsEnabled: true, customInstructions: "be brief",
      personalStyle: "professional", warmth: "low", enthusiasm: "high", emojiUsage: "less",
      visualAnswers: "on", headingStyle: "concise", quickAnswers: true,
    });
    expect(parseAgentSettings({} as never)).toMatchObject({ personalStyle: "default", outputVerbosity: "default" });
  });

  it("converts changed camelCase fields to Core snake_case keys only", () => {
    expect(agentSettingsPatch({ webSearch: true, memoryEnabled: false, customInstructions: "x" })).toEqual({
      web_search: true, memory_enabled: false, custom_instructions: "x",
    });
  });
});
