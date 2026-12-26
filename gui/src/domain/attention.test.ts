import { describe, expect, it } from "vitest";
import { shouldRequestAttention } from "./attention";

describe("desktop attention rules", () => {
  const base = {
    approvalNotifications: true,
    questionNotifications: true,
    automationNotifications: true,
    turnNotifications: "unfocused" as const,
  };

  it("matches Avalonia focus and preference gates", () => {
    expect(shouldRequestAttention("approval", base, false)).toBe(true);
    expect(shouldRequestAttention("approval", base, true)).toBe(false);
    expect(shouldRequestAttention("approval", { ...base, approvalNotifications: false }, false)).toBe(false);
    expect(shouldRequestAttention("question", base, false)).toBe(true);
    expect(shouldRequestAttention("question", { ...base, questionNotifications: false }, false)).toBe(false);
    expect(shouldRequestAttention("automation", base, false)).toBe(true);
    expect(shouldRequestAttention("automation", base, true)).toBe(false);
    expect(shouldRequestAttention("turn", base, false)).toBe(true);
    expect(shouldRequestAttention("turn", base, true)).toBe(false);
    expect(shouldRequestAttention("turn", { ...base, turnNotifications: "always" }, true)).toBe(true);
    expect(shouldRequestAttention("turn", { ...base, turnNotifications: "never" }, false)).toBe(false);
  });
});