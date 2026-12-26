export type AttentionKind = "turn" | "approval" | "question" | "automation";

export interface AttentionSettings {
  approvalNotifications: boolean;
  questionNotifications: boolean;
  automationNotifications: boolean;
  turnNotifications: "unfocused" | "always" | "never";
}

export function shouldRequestAttention(
  kind: AttentionKind,
  settings: AttentionSettings,
  windowActive: boolean,
): boolean {
  if (kind === "approval") return settings.approvalNotifications && !windowActive;
  if (kind === "question") return settings.questionNotifications && !windowActive;
  if (kind === "automation") return settings.automationNotifications && !windowActive;
  return settings.turnNotifications === "always"
    || (settings.turnNotifications === "unfocused" && !windowActive);
}