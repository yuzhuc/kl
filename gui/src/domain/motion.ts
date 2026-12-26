export const MOTION = {
  fastOpacityMs: 40,
  sliderBackgroundMs: 75,
  hoverForegroundMs: 100,
  pressedStrokeMs: 100,
  popupOpacityMs: 100,
  hoverBackgroundMs: 120,
  pressedTransformMs: 120,
  composerOpacityMs: 120,
  rulerOpacityMs: 150,
  overlayOpacityMs: 200,
  cardScaleMs: 220,
  toggleMs: 250,
  pageSlideMs: 320,
  pageSlideDelayMs: 16,
  sidebarSectionMs: 160,
} as const;

export const EASING = {
  overlay: "cubic-bezier(0.23, 1, 0.32, 1)",
  pageSlide: "cubic-bezier(0.19, 1, 0.22, 1)",
  control: "cubic-bezier(0.16, 1, 0.3, 1)",
  slider: "cubic-bezier(0.25, 0.1, 0.25, 1)",
  toggle: "cubic-bezier(0.65, 0, 0.35, 1)",
} as const;

/** Cubic ease-out, matching Services/Tween.cs: 1 - (1 - p)^3. */
export function cubicEaseOut(progress: number): number {
  const p = Math.min(1, Math.max(0, progress));
  return 1 - Math.pow(1 - p, 3);
}

export function tweenValue(from: number, to: number, progress: number): number {
  return from + (to - from) * cubicEaseOut(progress);
}

/** Normalized step response for Avalonia SpringEasing (mass 1, stiffness 420, damping 38). */
export function springProgress(
  progress: number,
  mass = 1,
  stiffness = 420,
  damping = 38,
  durationMs = 220,
): number {
  const p = Math.min(1, Math.max(0, progress));
  if (p === 0 || p === 1) return p;
  const omega = Math.sqrt(stiffness / mass);
  const zeta = damping / (2 * Math.sqrt(stiffness * mass));
  const damped = omega * Math.sqrt(Math.max(0, 1 - zeta * zeta));
  const step = (scale: number) => {
    const t = (scale * durationMs) / 1000;
    const decay = Math.exp(-zeta * omega * t);
    if (zeta < 1) {
      return 1 - decay * (Math.cos(damped * t) + (zeta / Math.sqrt(1 - zeta * zeta)) * Math.sin(damped * t));
    }
    return 1 - decay * (1 + omega * t);
  };
  const end = step(1);
  return end === 0 ? p : step(p) / end;
}

export type MotionMode = "system" | "on" | "off";

export function effectiveDuration(baseMs: number, mode: MotionMode, systemAnimationsEnabled: boolean): number {
  if (mode === "on") return 0;
  if (mode === "system" && !systemAnimationsEnabled) return 0;
  return baseMs;
}

export function tweenProgress(elapsedMs: number, durationMs: number): number {
  if (durationMs <= 0) return 1;
  return Math.min(1, Math.max(0, elapsedMs / durationMs));
}
