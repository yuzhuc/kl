import { describe, expect, it } from "vitest";
import { matchingSettingsPanes } from "./settingsSearch";

describe("settings search", () => {
  it("matches localized labels and keywords", () => {
    expect(matchingSettingsPanes("主题")).toContain("Appearance");
    expect(matchingSettingsPanes("provider api")).toContain("Providers");
    expect(matchingSettingsPanes("remote core")).toContain("Connections");
    expect(matchingSettingsPanes("definitely-not-a-pane")).toEqual([]);
  });
});