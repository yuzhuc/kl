import { describe, expect, it } from "vitest";
import { parseReviewResult } from "./review";

describe("review result parsing", () => {
  it("maps core findings into display rows", () => {
    const parsed = parseReviewResult({
      summary: "2 findings",
      findings: [
        { severity: "high", file: "src/a.ts", line: 12, rule: "unsafe", evidence: "e", recommendation: "r" },
        { file: "README.md", line: "3" },
      ],
    });
    expect(parsed.summary).toBe("2 findings");
    expect(parsed.findings).toEqual([
      { severity: "high", location: "src/a.ts:12", rule: "unsafe", evidence: "e", recommendation: "r" },
      { severity: "info", location: "README.md:3", rule: "", evidence: "", recommendation: "" },
    ]);
  });

  it("uses a workspace placeholder and handles string payloads", () => {
    const parsed = parseReviewResult(JSON.stringify({
      findings: [{ severity: "low", evidence: "no file" }, null, "bad"],
    }));
    expect(parsed.findings).toEqual([
      { severity: "low", location: "(workspace)", rule: "", evidence: "no file", recommendation: "" },
    ]);
    expect(parseReviewResult("plain text")).toEqual({ summary: "plain text", findings: [] });
    expect(parseReviewResult(null)).toEqual({ summary: "", findings: [] });
  });
});