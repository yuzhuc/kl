import { describe, expect, it } from "vitest";
import { contextMenuPoint } from "./contextMenu";

describe("contextMenuPoint", () => {
  it("uses pointer coordinates for mouse right-click", () => {
    expect(contextMenuPoint({ clientX: 42, clientY: 84 })).toEqual({ x: 42, y: 84 });
  });

  it("anchors keyboard-opened menus below the control", () => {
    expect(contextMenuPoint(
      { clientX: 0, clientY: 0 },
      { getBoundingClientRect: () => ({ left: 120, bottom: 36 }) },
    )).toEqual({ x: 120, y: 40 });
  });

  it("falls back to the viewport margin without a rect", () => {
    expect(contextMenuPoint({ clientX: 0, clientY: 0 })).toEqual({ x: 8, y: 8 });
  });
});
