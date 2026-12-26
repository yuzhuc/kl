import { describe, expect, it } from "vitest";
import { parseHistoryMessages } from "./coreEvents";

describe("parseHistoryMessages", () => {
  it("parses structured session.history messages with reasoning and tools", () => {
    const rows = parseHistoryMessages({
      messages: [
        { role: "user", text: "hi" },
        { role: "assistant", text: "answer", reasoning: "because" },
        { role: "tool", tool: { name: "shell", summary: "ok", output: "done" } },
      ],
    });
    expect(rows.map((row) => row.role)).toEqual(["user", "assistant", "assistant", "tool"]);
    expect(rows[1]).toMatchObject({ kind: "reasoning", text: "because" });
    expect(rows[3]).toMatchObject({ toolName: "shell", toolStatus: "done", toolOutput: "done" });
  });
});