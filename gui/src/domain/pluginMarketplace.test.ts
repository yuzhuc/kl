import { describe, expect, it } from "vitest";
import type { PluginRow } from "../lib/model";
import {
  marketplaceSections, matchInstalledPlugin, pluginGlyph, TILE_COLORS, tileColor, unmatchedInstalledPlugins,
} from "./pluginMarketplace";

describe("plugin marketplace", () => {
  it("portrays the built-in catalog and filters rows by query", () => {
    const sections = marketplaceSections([], "github");
    expect(sections).toHaveLength(1);
    expect(sections[0].title).toBe("热门");
    expect(sections[0].rows[0]).toMatchObject({ name: "GitHub", description: "Triage PRs, issues, CI, and publish flows" });
    expect(marketplaceSections([], "")[0].rows).toHaveLength(6);
  });

  it("attaches matching local plugins to catalog rows", () => {
    const github: PluginRow = { id: "github", name: "GitHub", enabled: true };
    const canva: PluginRow = { id: "canva", name: "Canva", enabled: false };
    expect(matchInstalledPlugin("GitHub", [github])).toBe(github);
    const sections = marketplaceSections([github, canva], "");
    const popular = sections.find((section) => section.title === "热门")!;
    const smallBusiness = sections.find((section) => section.title === "小型企业")!;
    expect(popular.rows.find((row) => row.name === "GitHub")?.installed).toBe(github);
    expect(smallBusiness.rows.find((row) => row.name === "Canva")?.installed).toBe(canva);
  });

  it("keeps installed plugins that are not in the built-in catalog separate", () => {
    const plugins: PluginRow[] = [{ id: "local", name: "Local Tool", enabled: true }];
    expect(unmatchedInstalledPlugins(plugins).map((plugin) => plugin.name)).toEqual(["Local Tool"]);
    expect(unmatchedInstalledPlugins(plugins, "zzz")).toEqual([]);
  });

  it("derives a stable glyph and tile color", () => {
    expect(pluginGlyph("canva")).toBe("C");
    expect(pluginGlyph("  ")).toBe("?");
    expect(TILE_COLORS).toContain(tileColor("Canva"));
    expect(tileColor("Canva")).toBe(tileColor("Canva"));
  });
});
