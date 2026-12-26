import { useEffect, useRef, useState } from "react";
import { cubicEaseOut, tweenProgress } from "../domain/motion";

/** rAF-driven numeric tween with cubic ease-out, cancellable on retarget/unmount. */
export function useTweenedNumber(target: number, durationMs: number): number {
  const [value, setValue] = useState(target);
  const currentRef = useRef(target);
  const rafRef = useRef(0);

  useEffect(() => {
    const from = currentRef.current;
    if (from === target || durationMs <= 0) {
      currentRef.current = target;
      setValue(target);
      return;
    }
    const start = performance.now();
    const step = (now: number) => {
      const p = tweenProgress(now - start, durationMs);
      const next = from + (target - from) * cubicEaseOut(p);
      currentRef.current = next;
      setValue(next);
      if (p < 1) rafRef.current = requestAnimationFrame(step);
    };
    rafRef.current = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafRef.current);
  }, [target, durationMs]);

  return value;
}
