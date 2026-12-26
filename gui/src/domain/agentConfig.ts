import type { AgentConfigInput } from "../lib/rpc";
import { asRecord, bool, str } from "../lib/parse";

export type OutputVerbosity = "default" | "concise" | "detailed";
export type ReasoningSummary = "auto" | "off" | "detailed";
export type PersonalStyle = "default" | "friendly" | "professional";
export type ToneLevel = "default" | "low" | "high";
export type EmojiUsage = "default" | "less" | "more";
export type VisualAnswers = "default" | "off" | "on";
export type HeadingStyle = "default" | "concise" | "detailed";

export interface AgentSettings {
  reasoningEffort: string;
  webSearch: boolean;
  networkAccess: boolean;
  outputVerbosity: OutputVerbosity;
  reasoningSummary: ReasoningSummary;
  memoryEnabled: boolean;
  pluginsEnabled: boolean;
  customInstructions: string;
  personalStyle: PersonalStyle;
  warmth: ToneLevel;
  enthusiasm: ToneLevel;
  emojiUsage: EmojiUsage;
  visualAnswers: VisualAnswers;
  headingStyle: HeadingStyle;
  quickAnswers: boolean;
}

export const DEFAULT_AGENT_SETTINGS: AgentSettings = {
  reasoningEffort: "default",
  webSearch: false,
  networkAccess: false,
  outputVerbosity: "default",
  reasoningSummary: "auto",
  memoryEnabled: false,
  pluginsEnabled: false,
  customInstructions: "",
  personalStyle: "default",
  warmth: "default",
  enthusiasm: "default",
  emojiUsage: "default",
  visualAnswers: "default",
  headingStyle: "default",
  quickAnswers: false,
};

function oneOf<T extends string>(value: string, allowed: readonly T[], fallback: T): T {
  return (allowed as readonly string[]).includes(value) ? value as T : fallback;
}

export function parseAgentSettings(result: unknown): AgentSettings {
  const root = asRecord(result);
  const config = Object.keys(asRecord(root.config)).length > 0 ? asRecord(root.config) : root;
  return {
    reasoningEffort: str(config, "reasoning_effort", "reasoningEffort") || DEFAULT_AGENT_SETTINGS.reasoningEffort,
    webSearch: bool(config, "web_search", false) || bool(config, "webSearch", false),
    networkAccess: bool(config, "network_access", false) || bool(config, "networkAccess", false),
    outputVerbosity: oneOf(str(config, "output_verbosity", "outputVerbosity"), ["default", "concise", "detailed"], "default"),
    reasoningSummary: oneOf(str(config, "reasoning_summary", "reasoningSummary"), ["auto", "off", "detailed"], "auto"),
    memoryEnabled: bool(config, "memory_enabled", false) || bool(config, "memoryEnabled", false),
    pluginsEnabled: bool(config, "plugins_enabled", false) || bool(config, "pluginsEnabled", false),
    customInstructions: str(config, "custom_instructions", "customInstructions"),
    personalStyle: oneOf(str(config, "personal_style", "personalStyle"), ["default", "friendly", "professional"], "default"),
    warmth: oneOf(str(config, "warmth"), ["default", "low", "high"], "default"),
    enthusiasm: oneOf(str(config, "enthusiasm"), ["default", "low", "high"], "default"),
    emojiUsage: oneOf(str(config, "emoji_usage", "emojiUsage"), ["default", "less", "more"], "default"),
    visualAnswers: oneOf(str(config, "visual_answers", "visualAnswers"), ["default", "off", "on"], "default"),
    headingStyle: oneOf(str(config, "heading_style", "headingStyle"), ["default", "concise", "detailed"], "default"),
    quickAnswers: bool(config, "quick_answers", false) || bool(config, "quickAnswers", false),
  };
}

const PATCH_KEYS: Array<[keyof AgentSettings, keyof AgentConfigInput]> = [
  ["reasoningEffort", "reasoning_effort"],
  ["webSearch", "web_search"],
  ["networkAccess", "network_access"],
  ["outputVerbosity", "output_verbosity"],
  ["reasoningSummary", "reasoning_summary"],
  ["memoryEnabled", "memory_enabled"],
  ["pluginsEnabled", "plugins_enabled"],
  ["customInstructions", "custom_instructions"],
  ["personalStyle", "personal_style"],
  ["warmth", "warmth"],
  ["enthusiasm", "enthusiasm"],
  ["emojiUsage", "emoji_usage"],
  ["visualAnswers", "visual_answers"],
  ["headingStyle", "heading_style"],
  ["quickAnswers", "quick_answers"],
];

export function agentSettingsPatch(changes: Partial<AgentSettings>): AgentConfigInput {
  const patch: AgentConfigInput = {};
  for (const [source, target] of PATCH_KEYS) {
    if (changes[source] !== undefined) (patch as Record<string, unknown>)[target] = changes[source];
  }
  return patch;
}
