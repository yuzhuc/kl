import { describe, expect, it } from "vitest";
import { looksLikeGuiStateBackup, parseMcpTools } from "./settings";

describe("settings helpers", () => {
  it("accepts only KL GUI state backups", () => {
    expect(looksLikeGuiStateBackup({ Workspaces: [] })).toBe(true);
    expect(looksLikeGuiStateBackup({ workspaces: [] })).toBe(true);
    expect(looksLikeGuiStateBackup({ unrelated: true })).toBe(false);
    expect(looksLikeGuiStateBackup([])).toBe(false);
  });

  it("parses MCP tools and ignores nameless rows", () => {
    expect(parseMcpTools({ tools: [{ name: "read", description: "Read a file" }, { description: "bad" }] }))
      .toEqual([{ name: "read", description: "Read a file" }]);
    expect(parseMcpTools([{ name: "search" }])).toEqual([{ name: "search", description: "" }]);
  });
});