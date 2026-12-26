import { describe, expect, it } from "vitest";
import type { LibraryItemState } from "../lib/uiState";
import { libraryItemKind, libraryPreview, libraryTitle, selectLibraryItems, type LibraryViewOptions } from "./library";

function item(title: string, overrides: Partial<LibraryItemState> = {}): LibraryItemState {
  return {
    id: title,
    title,
    content: "body",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    isStarred: false,
    isUploaded: false,
    ...overrides,
  };
}

function options(overrides: Partial<LibraryViewOptions> = {}): LibraryViewOptions {
  return {
    tab: "all",
    query: "",
    typeFilter: "all",
    sourceFilter: "all",
    sort: "activity",
    descending: true,
    ...overrides,
  };
}

describe("library", () => {
  it("filters the same file types as the Avalonia library", () => {
    const items = [item("a.png"), item("b.md"), item("plain note"), item("data.csv"), item("deck.pptx"), item("f.pdf")];

    expect(selectLibraryItems(items, options({ typeFilter: "images" })).map((row) => row.title)).toEqual(["a.png"]);
    expect(selectLibraryItems(items, options({ typeFilter: "docs" })).map((row) => row.title).sort())
      .toEqual(["b.md", "plain note"]);
    expect(selectLibraryItems(items, options({ typeFilter: "sheets" })).map((row) => row.title)).toEqual(["data.csv"]);
    expect(selectLibraryItems(items, options({ typeFilter: "slides" })).map((row) => row.title)).toEqual(["deck.pptx"]);
    expect(selectLibraryItems(items, options({ typeFilter: "pdf" })).map((row) => row.title)).toEqual(["f.pdf"]);
  });

  it("separates uploaded files from created notes", () => {
    const items = [item("up.png", { isUploaded: true }), item("my note")];

    expect(selectLibraryItems(items, options({ sourceFilter: "uploaded" })).map((row) => row.title)).toEqual(["up.png"]);
    expect(selectLibraryItems(items, options({ sourceFilter: "created" })).map((row) => row.title)).toEqual(["my note"]);
  });

  it("sorts activity in both directions and limits recommendations to twenty", () => {
    const items = Array.from({ length: 21 }, (_, index) => item(`note-${index}`, {
      updatedAt: `2026-01-${String(index + 1).padStart(2, "0")}T00:00:00Z`,
    }));

    expect(selectLibraryItems(items, options({ descending: false }))[0].title).toBe("note-0");
    expect(selectLibraryItems(items, options({ descending: true }))[0].title).toBe("note-20");
    expect(selectLibraryItems(items, options({ tab: "recommended" }))).toHaveLength(20);
  });

  it("classifies file kinds for icons and filters", () => {
    expect(libraryItemKind(item("photo.png"))).toBe("image");
    expect(libraryItemKind(item("notes.md"))).toBe("doc");
    expect(libraryItemKind(item("budget.csv"))).toBe("sheet");
    expect(libraryItemKind(item("deck.pptx"))).toBe("slides");
    expect(libraryItemKind(item("paper.pdf"))).toBe("pdf");
    expect(libraryItemKind(item("plain note"))).toBe("note");
  });

  it("derives titles and previews from note content", () => {
    const note = item("", { content: "  First line\nSecond line" });
    expect(libraryTitle(note, "Untitled")).toBe("First line");
    expect(libraryPreview(note, 6)).toBe("  Firs…");
    expect(libraryTitle(item("", { content: " " }), "Untitled")).toBe("Untitled");
  });
});
