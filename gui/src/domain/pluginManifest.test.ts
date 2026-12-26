import { describe, expect, it } from "vitest";
import { parsePluginManifest } from "./pluginManifest";

describe("plugin manifest", () => {
  it("parses manifest metadata and falls back to the directory name", () => {
    expect(parsePluginManifest(JSON.stringify({
      id: "demo", description: "Demo plugin", website: "https://example.com",
      capabilities: ["tools", "hooks"], hooks: [{}],
    }), "demo-dir")).toEqual({
      name: "demo", version: "", description: "Demo plugin", author: "",
      category: "", website: "https://example.com", capabilities: "tools · hooks", hasHooks: true,
    });
  });

  it("ignores malformed and non-object manifests", () => {
    expect(parsePluginManifest("{", "demo")).toBeNull();
    expect(parsePluginManifest("[]", "demo")).toBeNull();
  });
});