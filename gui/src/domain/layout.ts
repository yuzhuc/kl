export const SIDEBAR_MIN_WIDTH = 238;
export const SIDEBAR_MAX_WIDTH = 468;
export const SIDEBAR_PRESETS = [238, 300, 360] as const;
export const SIDEBAR_COLLAPSE_THRESHOLD = SIDEBAR_MIN_WIDTH * 0.5;
export const SIDEBAR_ANIMATION_MS = 200;
export type TerminalPosition = "right" | "bottom";
export const CHAT_MIN_WIDTH = 352;
export const CHAT_PAGE_END_MARGIN = 3;
export const TERMINAL_SPLITTER_HIT_SIZE = 12;
export const PANEL_MIN_WIDTH = 320;
export const PANEL_MAX_WIDTH = 600;
export const PANEL_COLLAPSE_THRESHOLD = PANEL_MIN_WIDTH * 0.5;
export const PANEL_ANIMATION_MS = 320;
export const PANEL_VISIBLE_EXTENT = 0.5;
export const LAYOUT_GUTTER = CHAT_PAGE_END_MARGIN + TERMINAL_SPLITTER_HIT_SIZE + CHAT_MIN_WIDTH;

export function clampedSidebar(width: number): number {
  return Math.min(SIDEBAR_MAX_WIDTH, Math.max(SIDEBAR_MIN_WIDTH, width));
}

/** Keeps the sidebar splitter geometrically continuous while its column tweens. */
export function sidebarHandleGeometry(renderedWidth: number): { open: boolean; left: number } {
  return renderedWidth > 0.5
    ? { open: true, left: renderedWidth - 1 }
    : { open: false, left: 3 };
}

export function clampedPanel(width: number): number {
  return Math.min(PANEL_MAX_WIDTH, Math.max(PANEL_MIN_WIDTH, width));
}

export function sidebarExtent(
  visible: boolean,
  savedWidth: number,
  renderedWidth: number,
  interaction: boolean,
): number {
  if (!visible) return 0;
  if (interaction) return Math.min(SIDEBAR_MAX_WIDTH, Math.max(0, renderedWidth));
  return clampedSidebar(savedWidth);
}

export interface SqueezeResult {
  sidebarWidth: number;
  panelWidth: number;
}

export function squeeze(
  paneBaseWidth: number,
  sidebarVisible: boolean,
  sidebarWidth: number,
  panelOpen: boolean,
  panelPriority: boolean,
  requestedPanelWidth: number,
): SqueezeResult {
  if (!panelOpen || paneBaseWidth <= 0) {
    return { sidebarWidth, panelWidth: 0 };
  }
  let left = sidebarWidth;
  if (panelPriority && sidebarVisible) {
    const savedLeft = clampedSidebar(sidebarWidth);
    left = Math.min(
      savedLeft,
      Math.max(SIDEBAR_MIN_WIDTH, Math.min(savedLeft, paneBaseWidth - requestedPanelWidth - LAYOUT_GUTTER)),
    );
    left = Math.min(Math.max(left, SIDEBAR_MIN_WIDTH), savedLeft);
  }
  const panelWidth = Math.min(requestedPanelWidth, Math.max(0, paneBaseWidth - left - LAYOUT_GUTTER));
  return { sidebarWidth: left, panelWidth };
}

export function isPanelVisible(panelOpen: boolean, panelAnimating: boolean, renderedExtent: number): boolean {
  return panelOpen || panelAnimating || renderedExtent > PANEL_VISIBLE_EXTENT;
}

export interface PaneTargetsInput {
  bodyWidth: number;
  sidebarOpen: boolean;
  sidebarWidth: number;
  panelActive: boolean;
  panelOpen: boolean;
  panelPriority: boolean;
  requestedPanelWidth: number;
}

/** Resolves rendered pane widths from the saved inputs, mirroring ReapplyPaneWidths. */
export function paneTargets(input: PaneTargetsInput): SqueezeResult {
  const openSidebar = input.sidebarOpen;
  const savedSidebar = clampedSidebar(input.sidebarWidth);
  if (!input.panelActive || !input.panelOpen) {
    return { sidebarWidth: openSidebar ? savedSidebar : 0, panelWidth: 0 };
  }
  const requested = clampedPanel(input.requestedPanelWidth);
  const squeezed = squeeze(
    input.bodyWidth,
    openSidebar,
    openSidebar ? savedSidebar : 0,
    true,
    input.panelPriority,
    requested,
  );
  return {
    sidebarWidth: openSidebar ? clampedSidebar(squeezed.sidebarWidth) : 0,
    panelWidth: squeezed.panelWidth,
  };
}

export const TERMINAL_BOTTOM_MIN_SIZE = 180;
export const TERMINAL_BOTTOM_DEFAULT_SIZE = 260;
export const TERMINAL_RIGHT_DEFAULT_SIZE = 462;
export const TERMINAL_PANEL_MAX_SIZE = 600;

/** Clamps the shared terminal-panel extent for its current dock position. */
export function clampedTerminalSize(position: TerminalPosition, size: number): number {
  if (!Number.isFinite(size) || size <= 0) {
    return position === "right" ? TERMINAL_RIGHT_DEFAULT_SIZE : TERMINAL_BOTTOM_DEFAULT_SIZE;
  }
  const min = position === "right" ? PANEL_MIN_WIDTH : TERMINAL_BOTTOM_MIN_SIZE;
  return Math.min(TERMINAL_PANEL_MAX_SIZE, Math.max(min, size));
}

/** Keeps one shared extent while following Avalonia's per-orientation defaults. */
export function terminalSizeForPositionChange(
  current: TerminalPosition,
  next: TerminalPosition,
  size: number,
): number {
  const currentSize = clampedTerminalSize(current, size);
  if (current === next) return currentSize;
  const currentDefault = current === "right" ? TERMINAL_RIGHT_DEFAULT_SIZE : TERMINAL_BOTTOM_DEFAULT_SIZE;
  if (Math.abs(currentSize - currentDefault) < 0.5) {
    return next === "right" ? TERMINAL_RIGHT_DEFAULT_SIZE : TERMINAL_BOTTOM_DEFAULT_SIZE;
  }
  return clampedTerminalSize(next, currentSize);
}

export function terminalCollapseThreshold(position: "right" | "bottom"): number {
  return (position === "right" ? PANEL_MIN_WIDTH : TERMINAL_BOTTOM_MIN_SIZE) * 0.5;
}

export interface TerminalTargetsInput {
  bodyWidth: number;
  sidebarOpen: boolean;
  sidebarWidth: number;
  panelActive: boolean;
  panelOpen: boolean;
  position: TerminalPosition;
  panelPriority: boolean;
  requestedSize: number;
}

export interface TerminalTargets {
  sidebarWidth: number;
  panelExtent: number;
}

/** Resolves sidebar and dock extents for either right or bottom docking. */
export function terminalTargets(input: TerminalTargetsInput): TerminalTargets {
  const sidebarWidth = input.sidebarOpen ? clampedSidebar(input.sidebarWidth) : 0;
  if (!input.panelActive || !input.panelOpen) {
    return { sidebarWidth, panelExtent: 0 };
  }
  const extent = clampedTerminalSize(input.position, input.requestedSize);
  if (input.position === "bottom") {
    return { sidebarWidth, panelExtent: extent };
  }
  const squeezed = squeeze(
    input.bodyWidth,
    input.sidebarOpen,
    sidebarWidth,
    true,
    input.panelPriority,
    extent,
  );
  return {
    sidebarWidth: input.sidebarOpen ? clampedSidebar(squeezed.sidebarWidth) : 0,
    panelExtent: squeezed.panelWidth,
  };
}
