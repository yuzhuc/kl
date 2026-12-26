import { describe, expect, it } from "vitest";
import { formatDiffLines } from "./diff";

describe("diff formatting", () => {
  it("colors lines and strips the leading marker in color mode", () => {
    expect(formatDiffLines("--- a/file\n@@ -1 +1 @@\n-old\n+new\n keep", false)).toEqual([
      { text: "--- a/file", kind: "meta" },
      { text: "@@ -1 +1 @@", kind: "hunk" },
      { text: "old", kind: "remove" },
      { text: "new", kind: "add" },
      { text: " keep", kind: "normal" },
    ]);
  });

  it("keeps raw markers and neutral tone in marker mode", () => {
    expect(formatDiffLines("+new\r\n-old", true)).toEqual([
      { text: "+new", kind: "normal" },
      { text: "-old", kind: "normal" },
    ]);
  });
});
