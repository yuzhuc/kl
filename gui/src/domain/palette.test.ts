import { describe, expect, it } from "vitest";
import { eligiblePaletteTextFiles, matchPaletteContent, matchPalettePaths, matchTextRanges, paletteEmptyLabel, paletteShowsActions, paletteSessions } from "./palette";

describe("command palette rules", () => {
  it("shows actions only for Actions or empty All", () => {
    expect(paletteShowsActions("all", "  ")).toBe(true);
    expect(paletteShowsActions("all", "chat")).toBe(false);
    expect(paletteShowsActions("actions", "chat")).toBe(true);
  });

  it("filters and sorts sessions, including active transcript matches", () => {
    const sessions = [
      { id: "old", title: "Old", workspace: "D:/repo", updatedAt: "2026-01-01T00:00:00Z" },
      { id: "new", title: "Release", workspace: "D:/repo", updatedAt: "2026-02-01T00:00:00Z" },
      { id: "archived", title: "Release archived", workspace: "D:/repo", archived: true, updatedAt: "2026-03-01T00:00:00Z" },
    ];
    expect(paletteSessions(sessions, "release", false, "old").map((item) => item.id)).toEqual(["new"]);
    expect(paletteSessions(sessions, "needle", true, "old").map((item) => item.id)).toEqual(["old"]);
    expect(paletteSessions(sessions, "", false, null, 1).map((item) => item.id)).toEqual(["new"]);
  });

  it("ranks basename prefix matches and bounds results", () => {
    expect(matchPalettePaths(["src/app/main.ts", "src/main.ts", "README.md"], "main", 2)).toEqual(["src/main.ts", "src/app/main.ts"]);
  });

  it("finds every non-overlapping case-insensitive text match", () => {
    expect(matchTextRanges("Alpha alpha ALPHA", "alpha")).toEqual([
      { start: 0, end: 5 },
      { start: 6, end: 11 },
      { start: 12, end: 17 },
    ]);
    expect(matchTextRanges("aaaa", "aa")).toEqual([{ start: 0, end: 2 }, { start: 2, end: 4 }]);
    expect(matchTextRanges("abc", "  ")).toEqual([]);
  });

  it("finds bounded non-binary text matches and ignores oversized files", () => {
    expect(matchPaletteContent("alpha\nbeta needle\nneedle again\nneedle 3\nneedle 4", "needle", 3)).toEqual([
      { line: 2, text: "beta needle" },
      { line: 3, text: "needle again" },
      { line: 4, text: "needle 3" },
    ]);
    expect(matchPaletteContent("needle\0binary", "needle")).toEqual([]);
    expect(eligiblePaletteTextFiles([{ path: "a", size: 10 }, { path: "b", size: 512 * 1024 + 1 }])).toEqual([{ path: "a", size: 10 }]);
  });

  it("returns the old empty hints", () => {
    expect(paletteEmptyLabel("files", "a")).toBe("输入至少 2 个字符搜索文件");
    expect(paletteEmptyLabel("text", "ab")).toBe("没有匹配的文本");
  });
});
