import { describe, expect, it } from "vitest";
import { filterSuggestionPaths, findSuggestionToken, replaceSuggestionToken } from "./composerSuggestions";

describe("composer suggestion tokens", () => {
  it("recognizes triggers only at token boundaries", () => {
    expect(findSuggestionToken("/set", 4)).toEqual({ trigger: "/", query: "set", start: 0, end: 4 });
    expect(findSuggestionToken("hello @src/app", 14)).toEqual({ trigger: "@", query: "src/app", start: 6, end: 14 });
    expect(findSuggestionToken("mail@example", 12)).toBeNull();
    expect(findSuggestionToken("hello /", 7)).toEqual({ trigger: "/", query: "", start: 6, end: 7 });
  });

  it("replaces token and keeps following text", () => {
    expect(replaceSuggestionToken("ask @src/a now", 10, "@src/app.ts")).toEqual({
      text: "ask @src/app.ts now", caret: 16,
    });
    expect(replaceSuggestionToken("/se", 3, "/settings ")).toEqual({
      text: "/settings ", caret: 10,
    });
  });

  it("ranks basename prefixes before path contains", () => {
    const paths = ["src/other/app.ts", "src/app/main.ts", "docs/application.md", "src/alpha.ts"];
    expect(filterSuggestionPaths(paths, "app", 10)).toEqual([
      "src/other/app.ts", "docs/application.md", "src/app/main.ts",
    ]);
  });
});

