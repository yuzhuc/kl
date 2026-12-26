import { describe, expect, it } from "vitest";
import type { Msg } from "../lib/model";
import {
  buildConversationShareText, buildPreviewText, conversationSummary, conversationTurnIndexes, formatDuration, formatMessageTimestamp, formatTurnLabel,
  groupTranscriptMessages, isNearBottom, jumpTargetTop, nearestTickIndex, previewForTick, rulerSampleIndexes, rulerTickTone,
  rulerTickTops, rulerTickWidth, toolCommandForMessage, toolKindForMessage, turnDetailLines, turnTiming,
} from "./chatTranscript";

describe("transcript ruler math", () => {
  it("samples every turn when it fits and evenly otherwise", () => {
    expect(rulerSampleIndexes(5, 200)).toEqual([0, 1, 2, 3, 4]);
    const sampled = rulerSampleIndexes(100, 100);
    expect(sampled[0]).toBe(0);
    expect(sampled.at(-1)).toBe(99);
    expect(new Set(sampled).size).toBe(sampled.length);
  });

  it("anchors one ruler tick per conversation turn", () => {
    expect(conversationTurnIndexes([
      { role: "user", text: "One" },
      { role: "assistant", text: "Answer" },
      { role: "tool", text: "read" },
      { role: "user", text: "Two" },
      { role: "assistant", text: "Answer" },
    ])).toEqual([0, 3]);
    expect(conversationTurnIndexes([{ role: "assistant", text: "Only reply" }])).toEqual([0]);
    expect(conversationTurnIndexes([])).toEqual([]);
  });

  it("lays ticks at the 10px pitch and centers short histories", () => {
    const tops = rulerTickTops(3, 200);
    expect(tops).toHaveLength(3);
    expect(tops[1] - tops[0]).toBe(10);
    expect(tops[0]).toBeGreaterThan(18);
  });

  it("uses Codex wave widths and tones", () => {
    expect([0, 1, 2, 3, 4].map((index) => rulerTickWidth(index, 1))).toEqual([20, 26, 20, 14, 10]);
    expect(rulerTickWidth(8, -1, 8)).toBe(8);
    expect(rulerTickTone(2, 2, 5, 5)).toBe("hover");
    expect(rulerTickTone(5, 2, 5, 5)).toBe("selected");
    expect(rulerTickTone(6, 2, 5, 6)).toBe("current");
    expect(rulerTickTone(7, 2, 5, 6)).toBe("idle");
  });

  it("finds hovered ticks within the 6px radius", () => {
    expect(nearestTickIndex([20, 30, 40], 34, 6)).toBe(1);
    expect(nearestTickIndex([20, 30, 40], 26, 6)).toBe(1);
    expect(nearestTickIndex([20, 30, 40], 25, 6)).toBe(0);
    expect(nearestTickIndex([20, 30, 40], 10, 6)).toBe(-1);
  });

  it("clamps jump targets and bottom distance", () => {
    expect(jumpTargetTop(200, 1000, 300)).toBe(188);
    expect(jumpTargetTop(2, 1000, 300)).toBe(0);
    expect(jumpTargetTop(950, 1000, 300)).toBe(700);
    expect(isNearBottom(1000, 680, 300)).toBe(true);
    expect(isNearBottom(1000, 600, 300)).toBe(false);
  });
});

describe("transcript previews", () => {
  const messages: Msg[] = [
    { role: "user", text: "Build the migration plan", timestamp: "2026-01-02T10:00:00Z" },
    { role: "assistant", text: "First line **bold** and `code`.\n- bullet item\nSecond paragraph." },
    { role: "user", text: "Second question", timestamp: "2026-01-03T10:00:00Z" },
    { role: "assistant", text: "Answer two" },
  ];

  it("builds markdown-free preview text", () => {
    expect(buildPreviewText("First line **bold**.\n- item one\nSecond line")).toEqual({
      body: "First line bold.",
      bullet: "item one",
    });
  });

  it("maps a tick back to the owning user turn", () => {
    expect(previewForTick(messages, 1)).toEqual({
      userIndex: 0,
      title: "Build the migration plan",
      body: "First line bold and code.",
      bullet: "bullet item",
    });
    expect(previewForTick(messages, 3).userIndex).toBe(2);
  });
});

describe("turn timing and labels", () => {
  const messages: Msg[] = [
    { role: "user", text: "Question", timestamp: "2026-01-02T10:00:00" },
    { role: "tool", text: "shell", toolName: "shell" },
    { role: "assistant", text: "Answer", timestamp: "2026-01-02T10:01:05", meta: "completed", turnInputTokens: 120, turnOutputTokens: 45 },
  ];

  it("derives duration and tool counts for history turns", () => {
    expect(turnTiming(messages, 2)).toMatchObject({ durationMs: 65000, toolCount: 1 });
    expect(formatDuration(65000)).toBe("1m 5s");
    expect(turnDetailLines(messages, 2, "en")).toEqual(["10:00:00 -> 10:01:05", "1 tool call", "tokens 120/45", "completed"]);
  });

  it("builds the summary and plain-text share body", () => {
    const summaryMessages: Msg[] = [
      { role: "user", text: "One", timestamp: "2026-01-02T10:00:00" },
      { role: "assistant", text: "Answer", timestamp: "2026-01-02T10:01:05" },
      { role: "user", text: "Two", timestamp: "2026-01-02T10:02:00" },
      { role: "assistant", text: "", kind: "reasoning" },
      { role: "assistant", text: "Second", timestamp: "2026-01-02T10:03:00" },
    ];
    expect(conversationSummary(summaryMessages)).toEqual({ turns: 2, replies: 2, totalDurationMs: 125000 });
    expect(buildConversationShareText(summaryMessages)).toBe("用户：\nOne\n\nKL：\nAnswer\n\n用户：\nTwo\n\nKL：\nSecond\n");
  });

  it("formats same-day and cross-day labels", () => {
    const now = new Date(2026, 0, 2, 12, 0, 0);
    expect(formatTurnLabel("2026-01-02T10:05:00", "zh", now)).toBe("今天 10:05");
    expect(formatTurnLabel("2025-12-31T10:05:00", "en", now)).toContain("10:05");
    expect(formatMessageTimestamp("2026-01-02T10:05:00", "zh", now)).toBe("10:05");
    expect(formatMessageTimestamp("2025-12-31T10:05:00", "en", now)).toContain("10:05");
  });
});

describe("transcript activity grouping", () => {
  it("classifies tool names and extracts JSON command arguments", () => {
    expect(toolKindForMessage({ toolName: "apply_patch", text: "apply_patch" })).toBe("Edit");
    expect(toolKindForMessage({ toolName: "exec_command", text: "exec_command" })).toBe("Shell");
    expect(toolKindForMessage({ toolKind: "Context", toolName: "compact", text: "" })).toBe("Context");
    expect(toolCommandForMessage({ toolInput: '{"command":"git status"}', toolName: "shell", text: "shell" })).toBe("git status");
    expect(toolCommandForMessage({ toolInput: '{"path":"README.md"}', toolName: "read", text: "read" })).toBe('{"path":"README.md"}');
  });

  it("groups repeated consecutive tool calls of the same kind", () => {
    const messages: Msg[] = [
      { role: "user", text: "run" },
      { role: "tool", text: "shell", toolName: "shell", toolInput: '{"command":"one"}' },
      { role: "tool", text: "shell", toolName: "shell", toolInput: '{"command":"two"}' },
      { role: "tool", text: "read", toolName: "read" },
      { role: "assistant", text: "done" },
      { role: "tool", text: "read", toolName: "read" },
    ];
    const rows = groupTranscriptMessages(messages);
    expect(rows.map((row) => row.type)).toEqual(["message", "tool-group", "message", "message", "message"]);
    expect(rows[1]).toMatchObject({ type: "tool-group", kind: "Shell" });
    expect(rows[1].type === "tool-group" && rows[1].items.map((item) => item.index)).toEqual([1, 2]);
  });

  it("leaves approvals, context markers and single calls ungrouped", () => {
    const messages: Msg[] = [
      { role: "tool", action: "approval", text: "approval", toolName: "shell" },
      { role: "tool", text: "context", toolName: "context", toolStatus: "done" },
      { role: "tool", text: "read", toolName: "read" },
    ];
    expect(groupTranscriptMessages(messages).every((row) => row.type === "message")).toBe(true);
  });
});
