import { describe, expect, it } from "vitest";
import { resizedBounds, type WindowResizeOrigin } from "./windowResize";

const origin: WindowResizeOrigin = {
  x: 320,
  y: 106,
  width: 1280,
  height: 820,
  minWidth: 960,
  minHeight: 640,
};

describe("resizedBounds", () => {
  it("moves one edge while keeping the opposite edge fixed", () => {
    expect(resizedBounds(origin, "East", 40, 0, 1)).toEqual({ x: 320, y: 106, width: 1320, height: 820 });
    expect(resizedBounds(origin, "West", -40, 0, 1)).toEqual({ x: 280, y: 106, width: 1320, height: 820 });
    expect(resizedBounds(origin, "North", 0, -20, 1)).toEqual({ x: 320, y: 86, width: 1280, height: 840 });
    expect(resizedBounds(origin, "South", 0, 40, 1)).toEqual({ x: 320, y: 106, width: 1280, height: 860 });
  });

  it("clamps at the minimum size without moving the opposite edge", () => {
    expect(resizedBounds(origin, "West", 400, 0, 1)).toEqual({ x: 640, y: 106, width: 960, height: 820 });
    expect(resizedBounds(origin, "North", 0, 300, 1)).toEqual({ x: 320, y: 286, width: 1280, height: 640 });
  });

  it("combines diagonal deltas with DPI-scaled minimums", () => {
    expect(resizedBounds(origin, "NorthWest", -30, -20, 1)).toEqual({ x: 290, y: 86, width: 1310, height: 840 });
    expect(resizedBounds(origin, "SouthEast", 1000, 1000, 1.25)).toEqual({ x: 320, y: 106, width: 2280, height: 1820 });
    expect(resizedBounds(origin, "West", 1000, 0, 1.25)).toEqual({ x: 400, y: 106, width: 1200, height: 820 });
  });
});