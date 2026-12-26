// @ts-expect-error node types are not bundled; vitest executes in Node
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

describe("architecture fitness", () => {
  const app = read("./App.tsx");

  it("App does not call the generic RPC escape hatch", () => {
    expect(app).not.toContain("coreRequest(");
  });

  it("App does not invoke Tauri commands directly", () => {
    expect(app).not.toContain('invoke("');
  });

  it("App composes the shared layout and event modules", () => {
    expect(app).toContain("domain/layout");
    expect(app).toContain("lib/uiState");
    const bootstrap = read("./features/app/useAppBootstrap.ts");
    expect(bootstrap).toContain("lib/coreEvents");
    expect(bootstrap).toContain("lib/uiState");
  });

  it("keeps Library as the saved-note store instead of a workspace file browser", () => {
    const library = read("./features/pages/LibraryPage.tsx");
    const chat = read("./features/pages/ChatPage.tsx");
    expect(library).toContain("domain/library");
    expect(library).toContain("libraryItems");
    expect(library).not.toContain("listDir(");
    expect(chat).toContain("libraryItems.slice(0, 4)");
  });
});

