import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties, PointerEvent as ReactPointerEvent, RefObject } from "react";
import { cubicEaseOut, tweenProgress } from "../../domain/motion";
import {
  CHAT_PAGE_END_MARGIN, PANEL_ANIMATION_MS, PANEL_COLLAPSE_THRESHOLD, SIDEBAR_ANIMATION_MS,
  SIDEBAR_COLLAPSE_THRESHOLD, SIDEBAR_MIN_WIDTH, clampedSidebar, isPanelVisible, sidebarHandleGeometry,
  squeeze, terminalCollapseThreshold, terminalTargets, clampedTerminalSize, type TerminalPosition,
} from "../../domain/layout";
export type { TerminalPosition } from "../../domain/layout";

export type PaneEdge = "left" | "right" | "bottom" | "settings";

interface DragSession {
  edge: PaneEdge;
  pointerId: number;
  startX: number;
  startY: number;
  startExtent: number;
  intent: number;
}

export interface EdgeHandlers {
  onPointerDown: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onPointerMove: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onPointerUp: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onPointerCancel: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onLostPointerCapture: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onPointerEnter: () => void;
  onPointerLeave: () => void;
}

export interface PaneEdgeState {
  active: boolean;
  open: boolean;
  dragging: boolean;
  suppressHover: boolean;
  style: CSSProperties;
  handlers: EdgeHandlers;
}

export interface PaneLayoutController {
  bodyRef: RefObject<HTMLDivElement | null>;
  sidebarOpen: boolean;
  sidebarW: number;
  panelOpen: boolean;
  panelPosition: TerminalPosition;
  panelSize: number;
  renderedSidebarW: number;
  renderedPanelExtent: number;
  settingsSidebarW: number;
  panelVisible: boolean;
  panelAnimating: boolean;
  dragging: PaneEdge | null;
  leftEdge: PaneEdgeState;
  rightEdge: PaneEdgeState;
  bottomEdge: PaneEdgeState;
  settingsEdge: PaneEdgeState;
}

/**
 * Single owner for side/bottom pane animation and gestures. Persisted inputs live
 * in the app store; only rendered extents are kept here while tweening/dragging.
 */
export function usePaneLayout(options: {
  ready: boolean;
  motionOn: boolean;
  panelActive: boolean;
  sidebarOpen: boolean;
  sidebarW: number;
  panelPosition: TerminalPosition;
  panelOpen: boolean;
  panelSize: number;
  onSidebarOpenChange: (open: boolean) => void;
  onSidebarWChange: (width: number) => void;
  onPanelOpenChange: (open: boolean) => void;
  onPanelSizeChange: (size: number) => void;
}): PaneLayoutController {
  const {
    ready, motionOn, panelActive, sidebarOpen, sidebarW,
    panelPosition, panelOpen, panelSize,
    onSidebarOpenChange, onSidebarWChange, onPanelOpenChange, onPanelSizeChange,
  } = options;

  const [renderedSidebarW, setRenderedSidebarW] = useState(() => sidebarOpen ? clampedSidebar(sidebarW) : 0);
  const [renderedPanelExtent, setRenderedPanelExtent] = useState(0);
  const [settingsSidebarW, setSettingsSidebarW] = useState(() => clampedSidebar(sidebarW));
  const [dragging, setDragging] = useState<PaneEdge | null>(null);
  const [panelAnimating, setPanelAnimating] = useState(false);
  const [suppress, setSuppress] = useState({ left: false, right: false, bottom: false });

  const bodyRef = useRef<HTMLDivElement | null>(null);
  const bodyWRef = useRef(typeof window === "undefined" ? 1600 : window.innerWidth);
  const renderedSidebarRef = useRef(renderedSidebarW);
  const renderedPanelRef = useRef(0);
  const settingsSidebarRef = useRef(clampedSidebar(sidebarW));
  const sidebarRafRef = useRef(0);
  const panelRafRef = useRef(0);
  const sidebarAnimatingRef = useRef(false);
  const panelAnimatingRef = useRef(false);
  const sidebarTargetRef = useRef(sidebarOpen ? clampedSidebar(sidebarW) : 0);
  const panelTargetRef = useRef(0);
  const dragRef = useRef<DragSession | null>(null);
  const hoverRef = useRef({ left: false, right: false, bottom: false });
  const hydratedRef = useRef(false);
  const readyRef = useRef(ready);
  const motionRef = useRef(motionOn);
  const panelActiveRef = useRef(panelActive);
  const priorityRef = useRef(true);
  const prevPanelPositionRef = useRef(panelPosition);
  const prevPanelOpenRef = useRef(panelOpen);
  const summaryRef = useRef({
    sidebarOpen,
    sidebarW: clampedSidebar(sidebarW),
    panelOpen,
    panelSize: clampedTerminalSize(panelPosition, panelSize),
    position: panelPosition,
  });
  const callbacksRef = useRef({
    onSidebarOpenChange, onSidebarWChange, onPanelOpenChange, onPanelSizeChange,
  });

  readyRef.current = ready;
  motionRef.current = motionOn;
  panelActiveRef.current = panelActive;
  callbacksRef.current = {
    onSidebarOpenChange, onSidebarWChange, onPanelOpenChange, onPanelSizeChange,
  };

  if (!dragRef.current) {
    const previous = summaryRef.current;
    const nextSize = clampedTerminalSize(panelPosition, panelSize);
    if (panelOpen && !previous.panelOpen) priorityRef.current = true;
    if (sidebarOpen !== previous.sidebarOpen) priorityRef.current = false;
    if (!sidebarAnimatingRef.current) settingsSidebarRef.current = clampedSidebar(sidebarW);
    summaryRef.current = {
      sidebarOpen,
      sidebarW: clampedSidebar(sidebarW),
      panelOpen,
      panelSize: nextSize,
      position: panelPosition,
    };
  }

  const applySidebarWidth = useCallback((width: number) => {
    renderedSidebarRef.current = width;
    setRenderedSidebarW(width);
  }, []);

  const applyPanelExtent = useCallback((extent: number) => {
    renderedPanelRef.current = extent;
    setRenderedPanelExtent(extent);
  }, []);

  const stopSidebarRaf = useCallback(() => {
    if (sidebarRafRef.current) cancelAnimationFrame(sidebarRafRef.current);
    sidebarRafRef.current = 0;
  }, []);

  const stopPanelRaf = useCallback(() => {
    if (panelRafRef.current) cancelAnimationFrame(panelRafRef.current);
    panelRafRef.current = 0;
  }, []);

  const snapSidebar = useCallback((width: number) => {
    stopSidebarRaf();
    sidebarAnimatingRef.current = false;
    sidebarTargetRef.current = width;
    applySidebarWidth(width);
  }, [applySidebarWidth, stopSidebarRaf]);

  const snapPanel = useCallback((extent: number) => {
    stopPanelRaf();
    panelAnimatingRef.current = false;
    panelTargetRef.current = extent;
    setPanelAnimating(false);
    applyPanelExtent(extent);
  }, [applyPanelExtent, stopPanelRaf]);

  const animateSidebar = useCallback((target: number, onFrame?: (width: number) => void) => {
    stopSidebarRaf();
    sidebarTargetRef.current = target;
    const from = renderedSidebarRef.current;
    if (!motionRef.current || Math.abs(from - target) < 0.5) {
      sidebarAnimatingRef.current = false;
      applySidebarWidth(target);
      onFrame?.(target);
      return;
    }
    sidebarAnimatingRef.current = true;
    if (!dragRef.current && !hoverRef.current.left) {
      setSuppress((s) => (s.left ? s : { ...s, left: true }));
    }
    const start = performance.now();
    const step = (now: number) => {
      const progress = tweenProgress(now - start, SIDEBAR_ANIMATION_MS);
      const width = from + (target - from) * cubicEaseOut(progress);
      applySidebarWidth(width);
      onFrame?.(width);
      if (progress < 1) sidebarRafRef.current = requestAnimationFrame(step);
      else {
        sidebarRafRef.current = 0;
        sidebarAnimatingRef.current = false;
        applySidebarWidth(target);
        onFrame?.(target);
      }
    };
    sidebarRafRef.current = requestAnimationFrame(step);
  }, [applySidebarWidth, stopSidebarRaf]);

  const animatePanel = useCallback((target: number) => {
    stopPanelRaf();
    panelTargetRef.current = target;
    const from = renderedPanelRef.current;
    if (!motionRef.current || Math.abs(from - target) < 0.5) {
      panelAnimatingRef.current = false;
      setPanelAnimating(false);
      applyPanelExtent(target);
      return;
    }
    panelAnimatingRef.current = true;
    setPanelAnimating(true);
    if (!dragRef.current) {
      const side = summaryRef.current.position;
      if (!hoverRef.current[side]) setSuppress((s) => (s[side] ? s : { ...s, [side]: true }));
    }
    const start = performance.now();
    const step = (now: number) => {
      const progress = tweenProgress(now - start, PANEL_ANIMATION_MS);
      const extent = from + (target - from) * cubicEaseOut(progress);
      applyPanelExtent(extent);
      if (progress < 1) panelRafRef.current = requestAnimationFrame(step);
      else {
        panelRafRef.current = 0;
        panelAnimatingRef.current = false;
        setPanelAnimating(false);
        applyPanelExtent(target);
      }
    };
    panelRafRef.current = requestAnimationFrame(step);
  }, [applyPanelExtent, stopPanelRaf]);

  const computeTargets = useCallback(() => terminalTargets({
    bodyWidth: bodyWRef.current,
    sidebarOpen: summaryRef.current.sidebarOpen,
    sidebarWidth: summaryRef.current.sidebarW,
    panelActive: panelActiveRef.current,
    panelOpen: summaryRef.current.panelOpen,
    position: summaryRef.current.position,
    panelPriority: priorityRef.current,
    requestedSize: summaryRef.current.panelSize,
  }), []);

  const applyTargets = useCallback((animate: boolean) => {
    if (!hydratedRef.current || !readyRef.current) return;
    const shouldAnimate = animate && motionRef.current && !dragRef.current;
    if (!panelActiveRef.current) {
      if (!dragRef.current) {
        const s = summaryRef.current;
        const sidebarWidth = s.sidebarOpen ? clampedSidebar(s.sidebarW) : 0;
        if (Math.abs(renderedSidebarRef.current - sidebarWidth) >= 0.5) {
          if (shouldAnimate) animateSidebar(sidebarWidth);
          else snapSidebar(sidebarWidth);
        } else if (!sidebarAnimatingRef.current) {
          snapSidebar(sidebarWidth);
        }
        snapPanel(0);
      }
      return;
    }
    const targets = computeTargets();
    if (Math.abs(renderedSidebarRef.current - targets.sidebarWidth) >= 0.5) {
      if (shouldAnimate) animateSidebar(targets.sidebarWidth);
      else snapSidebar(targets.sidebarWidth);
    } else if (!sidebarAnimatingRef.current) {
      snapSidebar(targets.sidebarWidth);
    }
    if (Math.abs(renderedPanelRef.current - targets.panelExtent) >= 0.5) {
      if (shouldAnimate) animatePanel(targets.panelExtent);
      else snapPanel(targets.panelExtent);
    } else if (!panelAnimatingRef.current) {
      snapPanel(targets.panelExtent);
    }
  }, [animatePanel, animateSidebar, computeTargets, snapPanel, snapSidebar]);

  useEffect(() => {
    if (!readyRef.current) return;
    if (!hydratedRef.current) {
      hydratedRef.current = true;
      prevPanelPositionRef.current = panelPosition;
      prevPanelOpenRef.current = panelOpen;
      applyTargets(false);
      return;
    }
    if (dragRef.current) return;
    const positionChanged = prevPanelPositionRef.current !== panelPosition;
    const panelOpenChanged = prevPanelOpenRef.current !== panelOpen;
    prevPanelPositionRef.current = panelPosition;
    prevPanelOpenRef.current = panelOpen;
    // Avalonia snaps a dock move while open, but still tweens opening as the dock moves.
    applyTargets(!positionChanged || panelOpenChanged);
  }, [ready, motionOn, sidebarOpen, sidebarW, panelPosition, panelOpen, panelSize, applyTargets]);

  useEffect(() => {
    if (!hydratedRef.current) return;
    if (!panelActive) {
      stopPanelRaf();
      stopSidebarRaf();
      panelAnimatingRef.current = false;
      sidebarAnimatingRef.current = false;
      setPanelAnimating(false);
    }
    if (!dragRef.current) applyTargets(false);
  }, [panelActive, applyTargets, stopPanelRaf, stopSidebarRaf]);

  useLayoutEffect(() => {
    const el = bodyRef.current;
    if (!el) return;
    const measure = () => {
      const width = el.clientWidth;
      if (width <= 0 || Math.abs(width - bodyWRef.current) < 0.5) return;
      bodyWRef.current = width;
      if (hydratedRef.current && readyRef.current && !dragRef.current) applyTargets(false);
    };
    bodyWRef.current = el.clientWidth || bodyWRef.current;
    const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    observer?.observe(el);
    window.addEventListener("resize", measure);
    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [applyTargets]);

  useEffect(() => {
    document.body.classList.toggle("dragging-x", dragging === "left" || dragging === "right" || dragging === "settings");
    document.body.classList.toggle("dragging-y", dragging === "bottom");
    return () => {
      document.body.classList.remove("dragging-x", "dragging-y");
    };
  }, [dragging]);

  useEffect(() => () => {
    if (sidebarRafRef.current) cancelAnimationFrame(sidebarRafRef.current);
    if (panelRafRef.current) cancelAnimationFrame(panelRafRef.current);
  }, []);

  const clearSuppress = useCallback((side: "left" | "right" | "bottom") => {
    setSuppress((s) => (s[side] ? { ...s, [side]: false } : s));
  }, []);

  const sidebarPanelExtent = useCallback((sidebarWidth: number): number => {
    const s = summaryRef.current;
    if (s.position !== "right" || !s.panelOpen || !panelActiveRef.current) return 0;
    return squeeze(
      bodyWRef.current,
      s.sidebarOpen,
      sidebarWidth,
      true,
      false,
      s.panelSize,
    ).panelWidth;
  }, []);

  const leftPointerDown = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    stopSidebarRaf();
    stopPanelRaf();
    sidebarAnimatingRef.current = false;
    panelAnimatingRef.current = false;
    setPanelAnimating(false);
    priorityRef.current = false;
    hoverRef.current.left = true;
    clearSuppress("left");
    dragRef.current = {
      edge: "left",
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      startExtent: renderedSidebarRef.current,
      intent: summaryRef.current.sidebarW,
    };
    setDragging("left");
  }, [clearSuppress, stopPanelRaf, stopSidebarRaf]);

  const leftPointerMove = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    clearSuppress("left");
    const drag = dragRef.current;
    if (!drag || drag.edge !== "left" || drag.pointerId !== e.pointerId) return;
    const bodyLeft = bodyRef.current?.getBoundingClientRect().left ?? 0;
    const pointerWidth = e.clientX - bodyLeft;
    const s = summaryRef.current;
    if (!s.sidebarOpen) {
      if (pointerWidth >= SIDEBAR_COLLAPSE_THRESHOLD) {
        s.sidebarOpen = true;
        callbacksRef.current.onSidebarOpenChange(true);
        animateSidebar(SIDEBAR_MIN_WIDTH);
        drag.intent = SIDEBAR_MIN_WIDTH;
      }
      return;
    }
    if (pointerWidth < SIDEBAR_COLLAPSE_THRESHOLD) {
      s.sidebarOpen = false;
      callbacksRef.current.onSidebarOpenChange(false);
      animateSidebar(0);
      if (s.position === "right" && s.panelOpen) {
        const available = squeeze(bodyWRef.current, false, 0, true, false, s.panelSize).panelWidth;
        snapPanel(available);
      }
      return;
    }
    if (sidebarAnimatingRef.current) return;
    const width = clampedSidebar(pointerWidth);
    drag.intent = width;
    snapSidebar(width);
    if (s.position === "right" && s.panelOpen) snapPanel(sidebarPanelExtent(width));
  }, [animateSidebar, clearSuppress, sidebarPanelExtent, snapPanel, snapSidebar]);

  const finishLeftDrag = useCallback((pointerId: number, target: EventTarget & Element) => {
    const drag = dragRef.current;
    if (!drag || drag.edge !== "left" || drag.pointerId !== pointerId) return;
    try { (target as HTMLElement).releasePointerCapture?.(pointerId); } catch { /* already released */ }
    if (sidebarAnimatingRef.current) snapSidebar(sidebarTargetRef.current);
    if (summaryRef.current.sidebarOpen) {
      const width = clampedSidebar(renderedSidebarRef.current);
      summaryRef.current.sidebarW = width;
      snapSidebar(width);
      callbacksRef.current.onSidebarWChange(width);
    }
    dragRef.current = null;
    setDragging(null);
    applyTargets(true);
  }, [applyTargets, snapSidebar]);

  const leftPointerUp = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    finishLeftDrag(e.pointerId, e.currentTarget);
  }, [finishLeftDrag]);

  const rightPointerDown = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || summaryRef.current.position !== "right") return;
    e.preventDefault();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    stopPanelRaf();
    stopSidebarRaf();
    panelAnimatingRef.current = false;
    sidebarAnimatingRef.current = false;
    setPanelAnimating(false);
    priorityRef.current = true;
    hoverRef.current.right = true;
    clearSuppress("right");
    if (!summaryRef.current.panelOpen && renderedPanelRef.current > 0.5) {
      summaryRef.current.panelOpen = true;
      callbacksRef.current.onPanelOpenChange(true);
    }
    dragRef.current = {
      edge: "right",
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      startExtent: renderedPanelRef.current,
      intent: summaryRef.current.panelSize,
    };
    setDragging("right");
  }, [clearSuppress, stopPanelRaf, stopSidebarRaf]);

  const rightPointerMove = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    clearSuppress("right");
    const drag = dragRef.current;
    if (!drag || drag.edge !== "right" || drag.pointerId !== e.pointerId) return;
    const pointerExtent = drag.startExtent + (drag.startX - e.clientX);
    const s = summaryRef.current;
    if (s.panelOpen) {
      if (pointerExtent < PANEL_COLLAPSE_THRESHOLD) {
        s.panelOpen = false;
        callbacksRef.current.onPanelOpenChange(false);
        snapPanel(0);
        return;
      }
      const intent = clampedTerminalSize("right", pointerExtent);
      drag.intent = intent;
      const squeezed = squeeze(
        bodyWRef.current,
        s.sidebarOpen,
        s.sidebarOpen ? clampedSidebar(s.sidebarW) : 0,
        true,
        true,
        intent,
      );
      snapPanel(squeezed.panelWidth);
      if (s.sidebarOpen) snapSidebar(clampedSidebar(squeezed.sidebarWidth));
      return;
    }
    if (pointerExtent >= PANEL_COLLAPSE_THRESHOLD) {
      const intent = clampedTerminalSize("right", pointerExtent);
      drag.intent = intent;
      s.panelOpen = true;
      priorityRef.current = true;
      callbacksRef.current.onPanelOpenChange(true);
      const squeezed = squeeze(
        bodyWRef.current,
        s.sidebarOpen,
        s.sidebarOpen ? clampedSidebar(s.sidebarW) : 0,
        true,
        true,
        intent,
      );
      snapPanel(squeezed.panelWidth);
      if (s.sidebarOpen) snapSidebar(clampedSidebar(squeezed.sidebarWidth));
    }
  }, [clearSuppress, snapPanel, snapSidebar]);

  const bottomPointerDown = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || summaryRef.current.position !== "bottom") return;
    e.preventDefault();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    stopPanelRaf();
    panelAnimatingRef.current = false;
    setPanelAnimating(false);
    hoverRef.current.bottom = true;
    clearSuppress("bottom");
    if (!summaryRef.current.panelOpen && renderedPanelRef.current > 0.5) {
      summaryRef.current.panelOpen = true;
      callbacksRef.current.onPanelOpenChange(true);
    }
    dragRef.current = {
      edge: "bottom",
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      startExtent: renderedPanelRef.current,
      intent: summaryRef.current.panelSize,
    };
    setDragging("bottom");
  }, [clearSuppress, stopPanelRaf]);

  const bottomPointerMove = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    clearSuppress("bottom");
    const drag = dragRef.current;
    if (!drag || drag.edge !== "bottom" || drag.pointerId !== e.pointerId) return;
    const threshold = terminalCollapseThreshold("bottom");
    const pointerExtent = drag.startExtent + (drag.startY - e.clientY);
    const s = summaryRef.current;
    if (s.panelOpen) {
      if (pointerExtent < threshold) {
        s.panelOpen = false;
        callbacksRef.current.onPanelOpenChange(false);
        snapPanel(0);
        return;
      }
      const intent = clampedTerminalSize("bottom", pointerExtent);
      drag.intent = intent;
      snapPanel(intent);
      return;
    }
    if (pointerExtent >= threshold) {
      const intent = clampedTerminalSize("bottom", pointerExtent);
      drag.intent = intent;
      s.panelOpen = true;
      callbacksRef.current.onPanelOpenChange(true);
      snapPanel(intent);
    }
  }, [clearSuppress, snapPanel]);

  const finishPanelDrag = useCallback((edge: "right" | "bottom", pointerId: number, target: EventTarget & Element) => {
    const drag = dragRef.current;
    if (!drag || drag.edge !== edge || drag.pointerId !== pointerId) return;
    try { (target as HTMLElement).releasePointerCapture?.(pointerId); } catch { /* already released */ }
    if (summaryRef.current.panelOpen) {
      const intent = clampedTerminalSize(summaryRef.current.position, drag.intent);
      summaryRef.current.panelSize = intent;
      callbacksRef.current.onPanelSizeChange(intent);
    }
    dragRef.current = null;
    setDragging(null);
    applyTargets(true);
  }, [applyTargets]);

  const rightPointerUp = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    finishPanelDrag("right", e.pointerId, e.currentTarget);
  }, [finishPanelDrag]);
  const bottomPointerUp = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    finishPanelDrag("bottom", e.pointerId, e.currentTarget);
  }, [finishPanelDrag]);

  const settingsPointerDown = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    clearSuppress("left");
    hoverRef.current.left = true;
    priorityRef.current = false;
    settingsSidebarRef.current = clampedSidebar(summaryRef.current.sidebarW);
    setSettingsSidebarW(settingsSidebarRef.current);
    dragRef.current = {
      edge: "settings",
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      startExtent: settingsSidebarRef.current,
      intent: settingsSidebarRef.current,
    };
    setDragging("settings");
  }, [clearSuppress]);

  const settingsPointerMove = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    clearSuppress("left");
    const drag = dragRef.current;
    if (!drag || drag.edge !== "settings" || drag.pointerId !== e.pointerId) return;
    const bodyLeft = bodyRef.current?.getBoundingClientRect().left ?? 0;
    const width = clampedSidebar(e.clientX - bodyLeft);
    drag.intent = width;
    settingsSidebarRef.current = width;
    setSettingsSidebarW(width);
  }, [clearSuppress]);

  const finishSettingsDrag = useCallback((pointerId: number, target: EventTarget & Element) => {
    const drag = dragRef.current;
    if (!drag || drag.edge !== "settings" || drag.pointerId !== pointerId) return;
    try { (target as HTMLElement).releasePointerCapture?.(pointerId); } catch { /* already released */ }
    const width = clampedSidebar(settingsSidebarRef.current);
    settingsSidebarRef.current = width;
    summaryRef.current.sidebarW = width;
    setSettingsSidebarW(width);
    callbacksRef.current.onSidebarWChange(width);
    dragRef.current = null;
    setDragging(null);
  }, []);

  const settingsPointerUp = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    finishSettingsDrag(e.pointerId, e.currentTarget);
  }, [finishSettingsDrag]);

  const leftHandlers: EdgeHandlers = {
    onPointerDown: leftPointerDown,
    onPointerMove: leftPointerMove,
    onPointerUp: leftPointerUp,
    onPointerCancel: leftPointerUp,
    onLostPointerCapture: leftPointerUp,
    onPointerEnter: () => { hoverRef.current.left = true; clearSuppress("left"); },
    onPointerLeave: () => { hoverRef.current.left = false; },
  };
  const rightHandlers: EdgeHandlers = {
    onPointerDown: rightPointerDown,
    onPointerMove: rightPointerMove,
    onPointerUp: rightPointerUp,
    onPointerCancel: rightPointerUp,
    onLostPointerCapture: rightPointerUp,
    onPointerEnter: () => { hoverRef.current.right = true; clearSuppress("right"); },
    onPointerLeave: () => { hoverRef.current.right = false; },
  };
  const bottomHandlers: EdgeHandlers = {
    onPointerDown: bottomPointerDown,
    onPointerMove: bottomPointerMove,
    onPointerUp: bottomPointerUp,
    onPointerCancel: bottomPointerUp,
    onLostPointerCapture: bottomPointerUp,
    onPointerEnter: () => { hoverRef.current.bottom = true; clearSuppress("bottom"); },
    onPointerLeave: () => { hoverRef.current.bottom = false; },
  };
  const settingsHandlers: EdgeHandlers = {
    onPointerDown: settingsPointerDown,
    onPointerMove: settingsPointerMove,
    onPointerUp: settingsPointerUp,
    onPointerCancel: settingsPointerUp,
    onLostPointerCapture: settingsPointerUp,
    onPointerEnter: () => { hoverRef.current.left = true; clearSuppress("left"); },
    onPointerLeave: () => { hoverRef.current.left = false; },
  };

  const panelVisible = isPanelVisible(
    summaryRef.current.panelOpen && panelActive,
    panelAnimating,
    renderedPanelExtent,
  );
  const settingsWidth = dragging === "settings" ? settingsSidebarW : clampedSidebar(sidebarW);
  const leftHandle = sidebarHandleGeometry(renderedSidebarW);

  return {
    bodyRef,
    sidebarOpen,
    sidebarW: clampedSidebar(sidebarW),
    panelOpen,
    panelPosition,
    panelSize: clampedTerminalSize(panelPosition, panelSize),
    renderedSidebarW,
    renderedPanelExtent,
    settingsSidebarW: settingsWidth,
    panelVisible,
    panelAnimating,
    dragging,
    leftEdge: {
      active: true,
      open: leftHandle.open,
      dragging: dragging === "left",
      suppressHover: suppress.left || (dragging !== null && dragging !== "left"),
      style: { left: leftHandle.left },
      handlers: leftHandlers,
    },
    rightEdge: {
      active: panelPosition === "right" && panelActive,
      open: panelVisible,
      dragging: dragging === "right",
      suppressHover: suppress.right || (dragging !== null && dragging !== "right"),
      style: { right: Math.max(0, renderedPanelExtent) + CHAT_PAGE_END_MARGIN },
      handlers: rightHandlers,
    },
    bottomEdge: {
      active: panelPosition === "bottom" && panelActive,
      open: panelVisible,
      dragging: dragging === "bottom",
      suppressHover: suppress.bottom || (dragging !== null && dragging !== "bottom"),
      style: {
        bottom: Math.max(0, renderedPanelExtent),
        left: renderedSidebarW,
      },
      handlers: bottomHandlers,
    },
    settingsEdge: {
      active: true,
      open: true,
      dragging: dragging === "settings",
      suppressHover: suppress.left || (dragging !== null && dragging !== "settings"),
      style: { left: settingsWidth - 1 },
      handlers: settingsHandlers,
    },
  };
}

