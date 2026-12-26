import { useEffect, useRef, useState, type ReactNode } from "react";
import { useAppStore } from "../state/appStore";

/** Keeps programmatic popup closes mounted for Avalonia's 100ms fade. */
export function usePresence(open: boolean, durationMs = 0): { mounted: boolean; closing: boolean } {
  const motionOn = useAppStore((state) => state.motionOn);
  const effectiveMs = motionOn ? durationMs : 0;
  const [mounted, setMounted] = useState(open);
  useEffect(() => {
    if (open) {
      setMounted(true);
      return;
    }
    if (effectiveMs <= 0) {
      setMounted(false);
      return;
    }
    const timer = setTimeout(() => setMounted(false), effectiveMs);
    return () => clearTimeout(timer);
  }, [effectiveMs, open]);
  if (effectiveMs <= 0) return { mounted: open, closing: false };
  return { mounted: open || mounted, closing: !open && mounted };
}

export function useCachedValue<T>(value: T, active: boolean): T {
  const last = useRef(value);
  if (active) last.current = value;
  return active ? value : last.current;
}

export function useCachedNode(node: ReactNode, active: boolean): ReactNode {
  const last = useRef(node);
  if (active) last.current = node;
  return active ? node : last.current;
}
