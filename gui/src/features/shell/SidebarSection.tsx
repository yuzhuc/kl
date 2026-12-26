import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { MOTION, cubicEaseOut, tweenProgress } from "../../domain/motion";

/**
 * Sidebar section body with Avalonia's 160 ms height tween. Collapsing keeps
 * the children mounted until the height reaches zero, and a toggle during the
 * tween retargets from the current height.
 */
export default function SidebarSection({
  open,
  motion,
  children,
}: {
  open: boolean;
  motion: boolean;
  children: ReactNode;
}) {
  const [mounted, setMounted] = useState(open);
  const outerRef = useRef<HTMLDivElement | null>(null);
  const innerRef = useRef<HTMLDivElement | null>(null);
  const rafRef = useRef(0);
  const tokenRef = useRef(0);

  useEffect(() => () => cancelAnimationFrame(rafRef.current), []);

  useLayoutEffect(() => {
    const outer = outerRef.current;
    if (!outer) return;
    cancelAnimationFrame(rafRef.current);
    rafRef.current = 0;
    const token = ++tokenRef.current;

    if (!motion) {
      outer.style.height = open ? "" : "0px";
      if (open !== mounted) setMounted(open);
      return;
    }

    if (open && !mounted) {
      setMounted(true);
      return;
    }

    const from = outer.getBoundingClientRect().height;
    const to = open && innerRef.current ? innerRef.current.getBoundingClientRect().height : 0;
    if (Math.abs(from - to) < 0.5) {
      outer.style.height = open ? "" : "0px";
      if (!open && mounted) setMounted(false);
      return;
    }

    outer.style.height = `${from}px`;
    const start = performance.now();
    const step = (now: number) => {
      if (token !== tokenRef.current) return;
      const progress = tweenProgress(now - start, MOTION.sidebarSectionMs);
      outer.style.height = `${from + (to - from) * cubicEaseOut(progress)}px`;
      if (progress < 1) {
        rafRef.current = requestAnimationFrame(step);
      } else {
        rafRef.current = 0;
        outer.style.height = to > 0.5 ? "" : "0px";
        if (!open) setMounted(false);
      }
    };
    rafRef.current = requestAnimationFrame(step);
    return () => {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = 0;
    };
  }, [open, mounted, motion]);

  return (
    <div ref={outerRef} className="sidebar-section-body" aria-hidden={!open}>
      {mounted && <div ref={innerRef}>{children}</div>}
    </div>
  );
}