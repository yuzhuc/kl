import { describe, expect, it } from "vitest";
import { collectSessionUsage, flattenConfig, formatBytes, parseAuditRecords, summarizeAudit, usageTotals } from "./usage";

describe("formatBytes", () => {
  it("formats like the Avalonia storage view", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(1048576)).toBe("1 MB");
  });
});

describe("collectSessionUsage", () => {
  it("reads PascalCase and camelCase session rows and skips unmetered ones", () => {
    const state = {
      Workspaces: [
        {
          Sessions: [
            { Id: "a", Title: "旧", InputTokens: 100, OutputTokens: 40, CostUsd: 0.5 },
            { Id: "b", Title: "新", inputTokens: 5, outputTokens: 5, costUsd: 0 },
            { Id: "c", Title: "未计量", InputTokens: 0, OutputTokens: 0, CostUsd: 0 },
          ],
        },
      ],
    };
    const rows = collectSessionUsage(state);
    expect(rows.map((r) => r.id)).toEqual(["a", "b"]);
    expect(usageTotals(rows)).toEqual({ input: 105, output: 45, cost: 0.5 });
  });
});

describe("flattenConfig", () => {
  it("flattens nested objects and masks sensitive keys", () => {
    const rows = flattenConfig({ agent: { reasoning_effort: "high" }, api_key: "sk-x", list: [1, 2] });
    expect(rows).toContainEqual(["agent.reasoning_effort", "high"]);
    expect(rows).toContainEqual(["api_key", "•••"]);
    expect(rows).toContainEqual(["list", "[1,2]"]);
  });
});

describe("audit parsing", () => {
  it("parses records envelope and summarizes", () => {
    const rows = parseAuditRecords({
      records: [
        { timestamp: "t1", tool: "shell", ok: true, duration_ms: 10 },
        { timestamp: "t2", tool: "shell", ok: false, duration_ms: 5, error: "boom" },
        { timestamp: "t3", tool: "read", ok: true, duration_ms: 1 },
      ],
    });
    const sum = summarizeAudit(rows);
    expect(sum).toMatchObject({ total: 3, ok: 2, failed: 1, durationMs: 16 });
    expect(sum.byTool[0]).toEqual(["shell", 2]);
  });
});
