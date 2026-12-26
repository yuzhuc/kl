import { describe, expect, it } from "vitest";
import {
  LAYOUT_GUTTER, SIDEBAR_MIN_WIDTH, clampedSidebar, clampedTerminalSize, isPanelVisible, sidebarExtent,
  sidebarHandleGeometry, squeeze,
} from "./layout";

// Mirrors gui/Kl.Gui.HeadlessTests/ThreePaneLayoutTests.cs
const BASE = 1600;

describe("ThreePaneLayout.Squeeze", () => {
  it("closed panel keeps saved sidebar", () => {
    expect(squeeze(BASE, true, 300, false, false, 0)).toEqual({ sidebarWidth: 300, panelWidth: 0 });
  });
  it("open panel without priority keeps sidebar and takes the rest", () => {
    const r = squeeze(BASE, true, 300, true, false, 500);
    expect(r.panelWidth).toBe(500);
    expect(r.panelWidth + 300 + LAYOUT_GUTTER).toBeLessThanOrEqual(BASE + 0.01);
  });
  it("priority panel keeps sidebar when there is room", () => {
    expect(squeeze(BASE, true, 300, true, true, 600)).toEqual({ sidebarWidth: 300, panelWidth: 600 });
  });
  it("priority panel squeezes sidebar before panel", () => {
    const r = squeeze(1200, true, 300, true, true, 600);
    expect(r.sidebarWidth).toBe(SIDEBAR_MIN_WIDTH);
    expect(r.panelWidth).toBeCloseTo(1200 - SIDEBAR_MIN_WIDTH - LAYOUT_GUTTER, 6);
  });
  it("priority panel never squeezes below sidebar minimum", () => {
    const r = squeeze(600, true, 300, true, true, 500);
    expect(r.sidebarWidth).toBe(SIDEBAR_MIN_WIDTH);
    expect(r.panelWidth).toBeCloseTo(Math.max(0, 600 - SIDEBAR_MIN_WIDTH - LAYOUT_GUTTER), 6);
  });
  it("hidden sidebar gives the panel everything", () => {
    expect(squeeze(BASE, false, 0, true, true, 600)).toEqual({ sidebarWidth: 0, panelWidth: 600 });
  });
});

describe("ThreePaneLayout.SidebarExtent", () => {
  it("keeps the splitter on the rendered sidebar edge while animating", () => {
    expect(sidebarHandleGeometry(238)).toEqual({ open: true, left: 237 });
    expect(sidebarHandleGeometry(24)).toEqual({ open: true, left: 23 });
    expect(sidebarHandleGeometry(0.5)).toEqual({ open: false, left: 3 });
    expect(sidebarHandleGeometry(0)).toEqual({ open: false, left: 3 });
  });

  it("follows ownership", () => {
    expect(sidebarExtent(false, 300, 120, true)).toBe(0);
    expect(sidebarExtent(true, 300, 150, true)).toBe(150);
    expect(sidebarExtent(true, 300, 150, false)).toBe(300);
    expect(sidebarExtent(true, 100, 100, false)).toBe(SIDEBAR_MIN_WIDTH);
    expect(clampedSidebar(100)).toBe(SIDEBAR_MIN_WIDTH);
  });
});

describe("ThreePaneLayout.IsPanelVisible", () => {
  it("covers animation and stale extent", () => {
    expect(isPanelVisible(true, false, 0)).toBe(true);
    expect(isPanelVisible(false, true, 0)).toBe(true);
    expect(isPanelVisible(false, false, 30)).toBe(true);
    expect(isPanelVisible(false, false, 0)).toBe(false);
    expect(isPanelVisible(false, false, 0.3)).toBe(false);
  });
});

describe("pane controller helpers", () => {
  it("exposes Avalonia collapse thresholds and animation durations", async () => {
    const mod = await import("./layout");
    expect(mod.SIDEBAR_COLLAPSE_THRESHOLD).toBeCloseTo(119, 6);
    expect(mod.PANEL_COLLAPSE_THRESHOLD).toBe(160);
    expect(mod.SIDEBAR_ANIMATION_MS).toBe(200);
    expect(mod.PANEL_ANIMATION_MS).toBe(320);
    expect(mod.clampedPanel(100)).toBe(320);
    expect(mod.clampedPanel(900)).toBe(600);
  });

  it("paneTargets squeezes the sidebar for an open priority panel", async () => {
    const { paneTargets } = await import("./layout");
    const r = paneTargets({ bodyWidth: 1150, sidebarOpen: true, sidebarWidth: 300, panelActive: true, panelOpen: true, panelPriority: true, requestedPanelWidth: 600 });
    expect(r.sidebarWidth).toBe(SIDEBAR_MIN_WIDTH);
    expect(r.panelWidth).toBeCloseTo(1150 - SIDEBAR_MIN_WIDTH - LAYOUT_GUTTER, 6);
  });

  it("paneTargets restores the saved sidebar when the panel closes or the page is inactive", async () => {
    const { paneTargets } = await import("./layout");
    expect(paneTargets({ bodyWidth: 1296, sidebarOpen: true, sidebarWidth: 300, panelActive: true, panelOpen: false, panelPriority: false, requestedPanelWidth: 600 }))
      .toEqual({ sidebarWidth: 300, panelWidth: 0 });
    expect(paneTargets({ bodyWidth: 1296, sidebarOpen: true, sidebarWidth: 300, panelActive: false, panelOpen: true, panelPriority: true, requestedPanelWidth: 600 }))
      .toEqual({ sidebarWidth: 300, panelWidth: 0 });
    expect(paneTargets({ bodyWidth: 1296, sidebarOpen: false, sidebarWidth: 300, panelActive: true, panelOpen: true, panelPriority: true, requestedPanelWidth: 600 }))
      .toEqual({ sidebarWidth: 0, panelWidth: 600 });
  });
});

describe("terminal dock sizing", () => {
  it("uses orientation minimums and shared maximum", async () => {
    const { clampedTerminalSize, terminalCollapseThreshold } = await import("./layout");
    expect(clampedTerminalSize("bottom", 0)).toBe(260);
    expect(clampedTerminalSize("right", 0)).toBe(462);
    expect(clampedTerminalSize("bottom", 100)).toBe(180);
    expect(clampedTerminalSize("right", 200)).toBe(320);
    expect(clampedTerminalSize("bottom", 900)).toBe(600);
    expect(terminalCollapseThreshold("bottom")).toBe(90);
    expect(terminalCollapseThreshold("right")).toBe(160);
  });

  it("uses orientation defaults when switching an uncustomized panel", async () => {
    const { terminalSizeForPositionChange } = await import("./layout");
    expect(terminalSizeForPositionChange("bottom", "right", 260)).toBe(462);
    expect(terminalSizeForPositionChange("right", "bottom", 462)).toBe(260);
    expect(terminalSizeForPositionChange("bottom", "right", 400)).toBe(400);
    expect(terminalSizeForPositionChange("right", "bottom", 500)).toBe(500);
    expect(terminalSizeForPositionChange("right", "right", 320)).toBe(320);
  });
});

describe("terminal dock targets", () => {
  it("bottom docking keeps the sidebar at its saved width", async () => {
    const { terminalTargets } = await import("./layout");
    expect(terminalTargets({
      bodyWidth: 1000, sidebarOpen: true, sidebarWidth: 300, panelActive: true,
      panelOpen: true, position: "bottom", panelPriority: true, requestedSize: 420,
    })).toEqual({ sidebarWidth: 300, panelExtent: 420 });
  });

  it("right docking squeezes the sidebar before the panel", async () => {
    const { terminalTargets, SIDEBAR_MIN_WIDTH, LAYOUT_GUTTER } = await import("./layout");
    const result = terminalTargets({
      bodyWidth: 1100, sidebarOpen: true, sidebarWidth: 300, panelActive: true,
      panelOpen: true, position: "right", panelPriority: true, requestedSize: 600,
    });
    expect(result.sidebarWidth).toBe(SIDEBAR_MIN_WIDTH);
    expect(result.panelExtent).toBeCloseTo(1100 - SIDEBAR_MIN_WIDTH - LAYOUT_GUTTER, 6);
  });

  it("inactive pages collapse both panes", async () => {
    const { terminalTargets } = await import("./layout");
    expect(terminalTargets({
      bodyWidth: 1000, sidebarOpen: true, sidebarWidth: 300, panelActive: false,
      panelOpen: true, position: "right", panelPriority: true, requestedSize: 420,
    })).toEqual({ sidebarWidth: 300, panelExtent: 0 });
  });
});

