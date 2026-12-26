import { beforeEach, describe, expect, it } from "vitest";
import {
  browserLabel, browserTabTitle, buildBrowserSuggestions, clearBrowserRecents, parseBrowserAddress,
  rememberBrowserRecent, snapshotBrowserRecents,
} from "./browser";

describe("browser address parsing", () => {
  it("parses urls, hosts, files and searches", () => {
    expect(parseBrowserAddress("https://example.com/a")).toMatchObject({ kind: "url", url: "https://example.com/a" });
    expect(parseBrowserAddress("localhost:1420")).toMatchObject({ kind: "url", url: "http://localhost:1420/" });
    expect(parseBrowserAddress("example.com")).toMatchObject({ kind: "url", url: "https://example.com/" });
    expect(parseBrowserAddress("C:\\work\\index.html")).toMatchObject({ kind: "file" });
    expect(parseBrowserAddress("hello world")).toMatchObject({ kind: "search" });
    expect(parseBrowserAddress("   ")).toBeNull();
  });

  it("creates bounded ASCII labels and readable titles", () => {
    expect(browserLabel("browser-tab.1")).toBe("browser-tab-1");
    expect(browserLabel("x".repeat(100)).length).toBe(64);
    expect(browserTabTitle("https://github.com/org/repo")).toBe("github.com");
    expect(browserTabTitle("file:///D:/work/main.ts")).toBe("main.ts");
  });
});

describe("browser address suggestions", () => {
  beforeEach(() => clearBrowserRecents());

  it("builds a search action before matching recents", () => {
    const suggestions = buildBrowserSuggestions("dotnet avalonia", []);
    expect(suggestions).toHaveLength(1);
    expect(suggestions[0]).toMatchObject({ kind: "search", text: "dotnet avalonia" });
    expect(suggestions[0].url).toContain("cn.bing.com/search?q=");

    const recent = { url: "https://example.com/docs", title: "Example Docs" };
    const mixed = buildBrowserSuggestions("example", [recent]);
    expect(mixed.map((item) => item.kind)).toEqual(["search", "recent"]);
    expect(mixed[1]).toMatchObject({ label: "Example Docs", detail: "example.com" });
  });

  it("does not repeat a recent page that is already the action uri", () => {
    const suggestions = buildBrowserSuggestions("example.com", [
      { url: "https://example.com/", title: "Example" },
    ]);
    expect(suggestions).toHaveLength(1);
    expect(suggestions[0]).toMatchObject({ kind: "open", url: "https://example.com/" });
  });

  it("caps suggestions and keeps recent order", () => {
    const recents = Array.from({ length: 10 }, (_, index) => ({
      url: `https://site${index}.test/page`,
      title: `Match ${index}`,
    }));
    const suggestions = buildBrowserSuggestions("Match", recents, "", 3);
    expect(suggestions).toHaveLength(3);
    expect(suggestions.map((item) => item.kind)).toEqual(["search", "recent", "recent"]);
    expect(suggestions[1].label).toBe("Match 0");
    expect(suggestions[2].label).toBe("Match 1");
  });
});

describe("browser recents", () => {
  beforeEach(() => clearBrowserRecents());

  it("remembers only http pages, dedupes, preserves titles and caps at twenty", () => {
    rememberBrowserRecent("file:///C:/notes.txt", "Notes");
    rememberBrowserRecent("ftp://example.com/file", "Ftp");
    rememberBrowserRecent("https://example.com/docs", "Docs");
    expect(snapshotBrowserRecents()).toEqual([{ url: "https://example.com/docs", title: "Docs" }]);

    rememberBrowserRecent("https://a.test/", "A");
    rememberBrowserRecent("https://b.test/", "B");
    rememberBrowserRecent("https://a.test/", null);
    expect(snapshotBrowserRecents().map((page) => page.url)).toEqual([
      "https://a.test/", "https://b.test/", "https://example.com/docs",
    ]);
    expect(snapshotBrowserRecents()[0].title).toBe("A");

    for (let index = 0; index < 25; index += 1) {
      rememberBrowserRecent(`https://site${index}.test/`, `Site ${index}`);
    }
    const pages = snapshotBrowserRecents();
    expect(pages).toHaveLength(20);
    expect(pages[0].url).toBe("https://site24.test/");
  });
});
