import { beforeEach, describe, expect, it, vi } from "vitest";

const { listDir } = vi.hoisted(() => ({ listDir: vi.fn() }));
vi.mock("../../core", () => ({ listDir }));

import { invalidateWorkspaceFiles, loadWorkspaceFiles } from "./workspaceFiles";

const entry = (name: string, isDir = false) => ({ name, path: name, isDir });

describe("workspace files index", () => {
  beforeEach(() => {
    listDir.mockReset();
    invalidateWorkspaceFiles("D:/ws");
  });

  it("keeps root files before descending into subfolders", async () => {
    listDir.mockImplementation(async (dir: string) => {
      if (dir === "D:/ws") {
        return [entry("node_modules", true), entry("demo", true), entry("AGENTS.md"), entry("README.md")];
      }
      if (dir === "D:/ws/demo") return [entry("deep", true), entry("app.ts")];
      return [];
    });
    await expect(loadWorkspaceFiles("D:/ws")).resolves.toEqual(["AGENTS.md", "demo/app.ts", "README.md"]);
  });

  it("caps the walk without dropping root files", async () => {
    const many = Array.from({ length: 1600 }, (_, index) => entry(`f${index}.ts`));
    listDir.mockImplementation(async (dir: string) => {
      if (dir === "D:/ws") return [entry("demo", true), entry("root.md")];
      if (dir === "D:/ws/demo") return many;
      return [];
    });
    const files = await loadWorkspaceFiles("D:/ws");
    expect(files).toHaveLength(1500);
    expect(files).toContain("root.md");
  });
});
