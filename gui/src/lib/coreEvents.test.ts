import { describe, expect, it } from "vitest";
import { appendReasoning, appendToolOutput, completeTool, SequenceGuard, appendAssistantDelta, completeAssistant, parseCoreEvent, parseHistoryMessages, settleRunningActivities, turnMeta, upsertToolStarted } from "./coreEvents";
import { mergeUiState } from "./uiState";
import type { Msg } from "./model";

describe("parseCoreEvent", () => {
  it("parses envelope", () => {
    const e = parseCoreEvent({ params: { session_id: "s1", seq: 3, event: { type: "turn.delta", data: { text: "hi" } } } });
    expect(e).toEqual({ sessionId: "s1", seq: 3, type: "turn.delta", data: { text: "hi" }, text: "hi" });
  });
  it("rejects junk", () => {
    expect(parseCoreEvent(null)).toBeNull();
    expect(parseCoreEvent({})).toBeNull();
  });
});

describe("SequenceGuard", () => {
  it("drops duplicates and out-of-order events per session", () => {
    const g = new SequenceGuard();
    expect(g.accept("a", 1)).toBe(true);
    expect(g.accept("a", 1)).toBe(false);
    expect(g.accept("a", 0)).toBe(false);
    expect(g.accept("a", 2)).toBe(true);
    expect(g.accept("b", 1)).toBe(true);
    expect(g.accept(undefined, 1)).toBe(true);
  });
});

describe("message reducers", () => {
  it("appends deltas to open assistant message", () => {
    let msgs = appendAssistantDelta([], "he");
    msgs = appendAssistantDelta(msgs, "llo");
    expect(msgs).toEqual([{ role: "assistant", text: "hello" }]);
  });
  it("completed turn keeps meta", () => {
    const msgs = completeAssistant<{ role: string; text: string; meta?: string }>([{ role: "assistant", text: "hi" }], "", "ok · in 3");
    expect(msgs[0].meta).toBe("ok · in 3");
    expect(turnMeta({ status: "ok", input_tokens: 3, output_tokens: 4 })).toBe("ok · in 3 · out 4");
  });
});

describe("mergeUiState", () => {
  it("preserves unknown fields from the loaded file", () => {
    const merged = mergeUiState({ workspaces: [1], futureField: "x" } as never, { theme: "light" });
    expect(merged).toMatchObject({ workspaces: [1], futureField: "x", theme: "light" });
  });
});


describe("tool reducers", () => {
  it("routes by call id and bounds output", () => {
    let msgs: Msg[] = upsertToolStarted([], "c1", "shell");
    msgs = upsertToolStarted(msgs, "c2", "read");
    msgs = appendToolOutput(msgs, "c1", "hello ");
    msgs = appendToolOutput(msgs, "c1", "world");
    expect(msgs[0].toolOutput).toBe("hello world");
    expect(msgs[1].toolOutput).toBe("");
    msgs = completeTool(msgs, "c1", { ok: true, summary: "exit 0", diff: "+line" });
    expect(msgs[0]).toMatchObject({ toolStatus: "done", toolSummary: "exit 0", toolDiff: "+line" });
    msgs = completeTool(msgs, "c2", { ok: false, summary: "boom" });
    expect(msgs[1].toolStatus).toBe("failed");
  });
  it("reasoning merges into one running item and settles on assistant/tool activity", () => {
    let msgs: Msg[] = appendReasoning([], "a");
    msgs = appendReasoning(msgs, "b");
    expect(msgs).toEqual([{ role: "assistant", kind: "reasoning", text: "ab", toolStatus: "running" }]);
    msgs = appendAssistantDelta(msgs, "answer");
    expect(msgs[0].toolStatus).toBe("done");
    expect(msgs[1]).toEqual({ role: "assistant", text: "answer" });
    msgs = upsertToolStarted(msgs, "c1", "shell");
    expect(msgs.every((message) => message.toolStatus !== "running" || message.toolCallId === "c1")).toBe(true);
  });
  it("settles running tool and reasoning items when a turn stops", () => {
    const msgs: Msg[] = [
      { role: "assistant", kind: "reasoning", text: "why", toolStatus: "running" },
      { role: "tool", text: "shell", toolCallId: "c1", toolStatus: "running" },
    ];
    expect(settleRunningActivities(msgs, "cancelled").map((message) => message.toolStatus)).toEqual(["cancelled", "cancelled"]);
  });
});


describe("parseHistoryMessages attachments", () => {
  it("keeps the original model prompt separately from the displayed attachment summary", () => {
    const model = 'fix\n\n<attachment name="main.ts" path="C:\\\\work\\\\main.ts">const x = 1;</attachment>';
    const rows = parseHistoryMessages({ messages: [{ role: "user", text: model, seq: 7 }] });
    expect(rows[0]).toMatchObject({ role: "user", text: "fix\n\n附件：main.ts", apiText: model, seq: 7 });
  });
});