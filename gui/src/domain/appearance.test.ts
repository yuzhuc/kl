import { describe, expect, it } from "vitest";
import {
  ACCENT_COLOR_LABELS, ACCENT_COLORS, activeAccent, appearanceCssVariables, CODE_FONT_LABELS, CODE_FONTS,
  contrastTextColor, FONT_WEIGHT_LABELS, FONT_WEIGHTS, UI_FONT_LABELS, UI_FONTS,
} from "./appearance";

describe("appearance variables", () => {
  it("uses separate theme accents and applies contrast", () => {
    expect(activeAccent({ effectiveTheme: "light", separateThemeSettings: true, accentColor: "#111111", lightAccentColor: "#222222", darkAccentColor: "#333333" })).toBe("#222222");
    expect(contrastTextColor("#888888", 50, "dark")).toBe("#888888");
    expect(contrastTextColor("#888888", 100, "dark")).not.toBe("#888888");
  });

  it("keeps option labels aligned with values", () => {
    expect(ACCENT_COLOR_LABELS).toHaveLength(ACCENT_COLORS.length);
    expect(CODE_FONT_LABELS).toHaveLength(CODE_FONTS.length);
    expect(UI_FONT_LABELS).toHaveLength(UI_FONTS.length);
    expect(FONT_WEIGHT_LABELS).toHaveLength(FONT_WEIGHTS.length);
  });

  it("computes font and accent variables", () => {
    const vars = appearanceCssVariables({
      effectiveTheme: "dark", separateThemeSettings: false, accentColor: "#4D9FFF",
      lightAccentColor: "#3566F0", darkAccentColor: "#4D9FFF", contrast: 50,
      lightContrast: 50, darkContrast: 50, fontSize: 15, codeFontSize: 13,
      uiFontIndex: 0, contentFontIndex: 0, codeFontIndex: 0,
      uiFontWeightIndex: 0, contentFontWeightIndex: 0, codeFontWeightIndex: 0,
      translucentSidebar: false, usePointerCursor: false, diffMarkerMode: "color", motionOn: true,
    });
    expect(vars["--accent"]).toBe("#4D9FFF");
    expect(vars["--focus-ring"]).toBeUndefined();
    expect(vars["--content-font-size"]).toBe("15px");
    expect(vars["--code-font-size"]).toBe("13px");
  });
});