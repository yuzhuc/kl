import { describe, expect, it } from "vitest";
import { parseInline, parseMarkdown, plainText } from "./markdown";

describe("markdown parser", () => {
  it("parses fenced code even while a reply is still streaming", () => {
    const blocks = parseMarkdown("before\n\n```ts\nconst x = 1;\n");
    expect(blocks[0]).toMatchObject({ type: "paragraph" });
    expect(blocks[1]).toEqual({ type: "code", lang: "ts", code: "const x = 1;" });
  });

  it("parses headings, lists, quotes and tables", () => {
    const blocks = parseMarkdown("# Title\n\n- one\n- **two**\n\n> quote\n\n| A | B |\n| --- | --- |\n| 1 | 2 |");
    expect(blocks.map((block) => block.type)).toEqual(["heading", "list", "quote", "table"]);
    expect(blocks[1]).toMatchObject({ type: "list", ordered: false });
    expect(plainText("**bold** and `code`")).toBe("bold and code");
  });

  it("keeps unsafe link schemes as text for the renderer to reject", () => {
    const nodes = parseInline("[x](javascript:alert(1)) [ok](https://example.com)");
    const links = nodes.filter((node) => node.type === "link");
    expect(links).toHaveLength(2);
    expect(links[1]).toMatchObject({ type: "link", href: "https://example.com" });
  });
});