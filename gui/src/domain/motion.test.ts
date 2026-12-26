import { describe, expect, it } from "vitest";
import { EASING, MOTION, cubicEaseOut, effectiveDuration, springProgress, tweenValue } from "./motion";

describe("motion tokens", () => {
  it("keeps Avalonia durations", () => {
    expect(MOTION.overlayOpacityMs).toBe(200);
    expect(MOTION.pageSlideMs).toBe(320);
    expect(MOTION.hoverBackgroundMs).toBe(120);
    expect(MOTION.fastOpacityMs).toBe(40);
    expect(MOTION.sidebarSectionMs).toBe(160);
  });

  it("keeps Avalonia easings", () => {
    expect(EASING.overlay).toBe("cubic-bezier(0.23, 1, 0.32, 1)");
    expect(EASING.pageSlide).toBe("cubic-bezier(0.19, 1, 0.22, 1)");
  });

  it("normalizes the spring endpoints", () => {
    expect(springProgress(0)).toBe(0);
    expect(springProgress(1)).toBe(1);
    expect(springProgress(0.5)).toBeGreaterThan(0);
  });
});

describe("cubicEaseOut", () => {
  it("matches Tween.cs", () => {
    expect(cubicEaseOut(0)).toBe(0);
    expect(cubicEaseOut(1)).toBe(1);
    expect(cubicEaseOut(0.5)).toBeCloseTo(0.875, 9);
    expect(cubicEaseOut(-1)).toBe(0);
    expect(cubicEaseOut(2)).toBe(1);
    expect(tweenValue(100, 200, 0.5)).toBeCloseTo(187.5, 9);
  });
});

describe("effectiveDuration", () => {
  it("honours reduce-motion modes", () => {
    expect(effectiveDuration(200, "on", true)).toBe(0);
    expect(effectiveDuration(200, "system", false)).toBe(0);
    expect(effectiveDuration(200, "system", true)).toBe(200);
    expect(effectiveDuration(200, "off", false)).toBe(200);
  });
});
