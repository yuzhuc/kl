import { describe, expect, it } from "vitest";
import { findBinding, formatCombo, matchBuiltinShortcut } from "./hotkeys";

describe("formatCombo", () => {
  it("formats modifiers in fixed order", () => {
    expect(formatCombo({ key: "k", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+K");
    expect(formatCombo({ key: "k", ctrlKey: true, shiftKey: true, altKey: true })).toBe("Ctrl+Shift+Alt+K");
    expect(formatCombo({ key: "F5", altKey: true })).toBe("Alt+F5");
    expect(formatCombo({ key: "a", metaKey: true })).toBe("Win+A");
    expect(formatCombo({ key: "k", ctrlKey: true, shiftKey: true, altKey: true, metaKey: true })).toBe("Ctrl+Shift+Alt+Win+K");
  });

  it("requires a modifier or function key like Avalonia capture", () => {
    expect(formatCombo({ key: "a" })).toBe("");
    expect(formatCombo({ key: "F11" })).toBe("F11");
  });

  it("normalizes shifted punctuation to the physical base key", () => {
    expect(formatCombo({ key: ":", code: "Semicolon", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+;");
    expect(formatCombo({ key: "{", code: "BracketLeft", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+[");
    expect(formatCombo({ key: "}", code: "BracketRight", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+]");
    expect(formatCombo({ key: "+", code: "Equal", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+=");
    expect(formatCombo({ key: "?", ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+/");
  });
});

describe("findBinding", () => {
  it("finds action by combo", () => {
    expect(findBinding({ save: "Ctrl+S" }, "Ctrl+S")).toBe("save");
    expect(findBinding({ save: "Ctrl+S" }, "Ctrl+O")).toBeNull();
  });
});

describe("matchBuiltinShortcut", () => {
  it("requires ctrl/meta", () => {
    expect(matchBuiltinShortcut({ key: "n" })).toBeNull();
    expect(matchBuiltinShortcut({ key: "n", ctrlKey: true })).toBe("new-session");
    expect(matchBuiltinShortcut({ key: "N", ctrlKey: true, shiftKey: true })).toBe("new-window-session");
    expect(matchBuiltinShortcut({ key: ",", metaKey: true })).toBe("open-settings");
    expect(matchBuiltinShortcut({ key: "-", ctrlKey: true })).toBe("zoom-out");
    expect(matchBuiltinShortcut({ key: "x", ctrlKey: true })).toBeNull();
  });
});
