import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { windowResizeOrigin, windowResizeTo } from "../../core";
import {
  resizedBounds,
  type ResizeDirection,
  type WindowResizeBounds,
  type WindowResizeOrigin,
} from "../../domain/windowResize";

const HANDLES: ReadonlyArray<{ edge: string; direction: ResizeDirection }> = [
  { edge: "n", direction: "North" },
  { edge: "e", direction: "East" },
  { edge: "s", direction: "South" },
  { edge: "w", direction: "West" },
  { edge: "ne", direction: "NorthEast" },
  { edge: "nw", direction: "NorthWest" },
  { edge: "se", direction: "SouthEast" },
  { edge: "sw", direction: "SouthWest" },
];

interface ResizeSession {
  pointerId: number;
  direction: ResizeDirection;
  startX: number;
  startY: number;
  origin: WindowResizeOrigin | null;
  pending: WindowResizeBounds | null;
  frame: number;
  target: HTMLDivElement;
}

export default function WindowResizeHandles() {
  const [unavailable, setUnavailable] = useState(false);
  const sessionRef = useRef<ResizeSession | null>(null);

  useEffect(() => {
    const win = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const sync = () => {
      Promise.all([win.isMaximized(), win.isFullscreen().catch(() => false)])
        .then(([maximized, fullscreen]) => {
          if (!disposed) setUnavailable(maximized || fullscreen);
        })
        .catch(() => undefined);
    };
    sync();
    win.onResized(sync).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
      const session = sessionRef.current;
      sessionRef.current = null;
      if (session) {
        if (session.frame) cancelAnimationFrame(session.frame);
        try { session.target.releasePointerCapture(session.pointerId); } catch { /* already released */ }
      }
    };
  }, []);

  if (unavailable) return null;
  const win = getCurrentWindow();

  const flushResize = (session: ResizeSession) => {
    const bounds = session.pending;
    session.pending = null;
    if (bounds) void windowResizeTo(bounds).catch(() => undefined);
  };

  const queueResize = (session: ResizeSession, bounds: WindowResizeBounds) => {
    session.pending = bounds;
    if (session.frame) return;
    session.frame = requestAnimationFrame(() => {
      session.frame = 0;
      if (sessionRef.current === session) flushResize(session);
    });
  };

  const startResize = (event: ReactPointerEvent<HTMLDivElement>, direction: ResizeDirection) => {
    if (event.button !== 0 || sessionRef.current) return;
    event.preventDefault();
    event.stopPropagation();
    if (!/Win/i.test(navigator.platform || navigator.userAgent)) {
      void win.startResizeDragging(direction).catch(() => undefined);
      return;
    }
    const target = event.currentTarget;
    const session: ResizeSession = {
      pointerId: event.pointerId,
      direction,
      startX: event.screenX,
      startY: event.screenY,
      origin: null,
      pending: null,
      frame: 0,
      target,
    };
    try { target.setPointerCapture(event.pointerId); } catch { /* pointer may already be gone */ }
    sessionRef.current = session;
    windowResizeOrigin().then((origin) => {
      if (sessionRef.current === session) session.origin = origin;
    }).catch(() => {
      if (sessionRef.current !== session) return;
      sessionRef.current = null;
      try { target.releasePointerCapture(session.pointerId); } catch { /* already released */ }
      void win.startResizeDragging(direction).catch(() => undefined);
    });
  };

  const moveResize = (event: ReactPointerEvent<HTMLDivElement>) => {
    const session = sessionRef.current;
    if (!session || session.pointerId !== event.pointerId || !session.origin) return;
    event.preventDefault();
    const scale = window.devicePixelRatio || 1;
    const dx = (event.screenX - session.startX) * scale;
    const dy = (event.screenY - session.startY) * scale;
    queueResize(session, resizedBounds(session.origin, session.direction, dx, dy, scale));
  };

  const finishResize = (event: ReactPointerEvent<HTMLDivElement>) => {
    const session = sessionRef.current;
    if (!session || session.pointerId !== event.pointerId) return;
    if (session.frame) {
      cancelAnimationFrame(session.frame);
      session.frame = 0;
    }
    flushResize(session);
    sessionRef.current = null;
    try { session.target.releasePointerCapture(session.pointerId); } catch { /* already released */ }
  };

  return (
    <>
      {HANDLES.map(({ edge, direction }) => (
        <div
          key={edge}
          className={`window-resize-handle ${edge}`}
          onPointerDown={(event) => startResize(event, direction)}
          onPointerMove={moveResize}
          onPointerUp={finishResize}
          onPointerCancel={finishResize}
          onLostPointerCapture={finishResize}
          aria-hidden
        />
      ))}
    </>
  );
}