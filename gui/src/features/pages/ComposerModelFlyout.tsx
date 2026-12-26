import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from "react";
import Icon from "../../components/Icon";
import { usePresence } from "../../components/Presence";
import { composerModelOptions, effortAtFraction } from "../../domain/composerModels";
import { activeAccent, blendHex } from "../../domain/appearance";
import { cubicEaseOut, springProgress, tweenProgress } from "../../domain/motion";
import type { ModelRow } from "../../lib/model";
import { useAppStore } from "../../state/appStore";

const TRACK_WIDTH = 230;
const THUMB_SIZE = 28;
const TRAVEL = TRACK_WIDTH - THUMB_SIZE;
const SLIDE_DURATION_MS = 260;
const THUMB_SPRING_MS = 220;
const DRAG_THRESHOLD_PX = 8;

export interface ComposerModelFlyoutProps {
  open: boolean;
  models: ModelRow[];
  modelChoice: string;
  modelLabel: string;
  efforts: string[];
  currentEffort: string;
  onSelectModel: (choice: string) => void;
  onSelectEffort: (effort: string) => void;
  onPreviewEffort?: (effort: string | null, fraction?: number, immediate?: boolean) => void;
  T: (zh: string) => string;
}

function useTweenNumber(target: number, durationMs: number): number {
  const [value, setValue] = useState(target);
  const currentRef = useRef(target);
  const frameRef = useRef(0);

  useLayoutEffect(() => {
    cancelAnimationFrame(frameRef.current);
    const from = currentRef.current;
    if (Math.abs(from - target) < 0.0005 || durationMs <= 0) {
      currentRef.current = target;
      setValue(target);
      return;
    }
    const started = performance.now();
    const step = (now: number) => {
      const progress = tweenProgress(now - started, durationMs);
      const next = from + (target - from) * cubicEaseOut(progress);
      currentRef.current = next;
      setValue(next);
      if (progress < 1) frameRef.current = requestAnimationFrame(step);
    };
    frameRef.current = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frameRef.current);
  }, [durationMs, target]);

  return value;
}

function useSpringNumber(target: number, durationMs: number): number {
  const [value, setValue] = useState(target);
  const currentRef = useRef(target);
  const frameRef = useRef(0);

  useLayoutEffect(() => {
    cancelAnimationFrame(frameRef.current);
    const from = currentRef.current;
    if (Math.abs(from - target) < 0.0005 || durationMs <= 0) {
      currentRef.current = target;
      setValue(target);
      return;
    }
    const started = performance.now();
    const step = (now: number) => {
      const progress = tweenProgress(now - started, durationMs);
      const next = from + (target - from) * springProgress(progress);
      currentRef.current = next;
      setValue(next);
      if (progress < 1) frameRef.current = requestAnimationFrame(step);
    };
    frameRef.current = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frameRef.current);
  }, [durationMs, target]);

  return value;
}

export default function ComposerModelFlyout({
  open,
  models, modelChoice, modelLabel, efforts, currentEffort, onSelectModel, onSelectEffort, onPreviewEffort, T,
}: ComposerModelFlyoutProps) {
  const { mounted, closing } = usePresence(open, 200);
  const motionOn = useAppStore((state) => state.motionOn);
  const effectiveTheme = useAppStore((state) => state.effectiveTheme);
  const accentHex = useAppStore((state) => activeAccent(state));
  const [page, setPage] = useState<"effort" | "model">("effort");
  const [height, setHeight] = useState<number | null>(null);
  const [dragging, setDragging] = useState(false);
  const [freeDrag, setFreeDrag] = useState(false);
  const [slideFraction, setSlideFraction] = useState<number | null>(null);
  const effortRef = useRef<HTMLDivElement | null>(null);
  const modelRef = useRef<HTMLDivElement | null>(null);
  const trackRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);
  const freeDragRef = useRef(false);
  const slideFractionRef = useRef<number | null>(null);
  const pressScreenXRef = useRef(0);
  const wasOpen = useRef(false);
  const slideClearTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const count = Math.max(1, efforts.length);
  const currentIndex = efforts.length > 0 ? Math.max(0, efforts.indexOf(currentEffort)) : 0;
  const restingFraction = count > 1 ? currentIndex / (count - 1) : 0;
  const visibleFraction = slideFraction ?? restingFraction;
  const shownIndex = slideFraction === null
    ? currentIndex
    : Math.max(0, Math.min(count - 1, Math.round(slideFraction * (count - 1))));
  const animatedFraction = useTweenNumber(visibleFraction, freeDrag || !motionOn ? 0 : SLIDE_DURATION_MS);
  const thumbScale = useSpringNumber(dragging ? 32 / THUMB_SIZE : 1, motionOn ? THUMB_SPRING_MS : 0);
  const options = composerModelOptions(models);

  const clearSlideTimer = () => {
    if (slideClearTimerRef.current) clearTimeout(slideClearTimerRef.current);
    slideClearTimerRef.current = null;
  };

  useEffect(() => {
    if (open && !wasOpen.current) {
      clearSlideTimer();
      setPage("effort");
      draggingRef.current = false;
      freeDragRef.current = false;
      slideFractionRef.current = null;
      setDragging(false);
      setFreeDrag(false);
      setSlideFraction(null);
    }
    if (!open && !mounted && page !== "effort") setPage("effort");
    wasOpen.current = open;
  }, [open, mounted, page]);

  useEffect(() => {
    if (slideFraction === null || draggingRef.current) return;
    if (Math.abs(slideFraction - restingFraction) < 0.0005) {
      clearSlideTimer();
      slideFractionRef.current = null;
      setSlideFraction(null);
    }
  }, [restingFraction, slideFraction]);

  useEffect(() => () => clearSlideTimer(), []);

  useLayoutEffect(() => {
    if (!mounted && !open) return;
    const target = page === "effort" ? effortRef.current : modelRef.current;
    if (!target) return;
    const update = () => setHeight((current) => current === target.offsetHeight ? current : target.offsetHeight);
    update();
    const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(update) : null;
    observer?.observe(target);
    return () => observer?.disconnect();
  }, [models.length, efforts.length, mounted, open, page]);

  const fractionFromPointer = (clientX: number): number => {
    const track = trackRef.current;
    if (!track || TRAVEL <= 0) return restingFraction;
    const rect = track.getBoundingClientRect();
    return Math.max(0, Math.min(1, (clientX - rect.left - THUMB_SIZE / 2) / TRAVEL));
  };

  const selectIndex = (index: number) => {
    const next = Math.max(0, Math.min(count - 1, index));
    const targetFraction = count > 1 ? next / (count - 1) : 0;
    draggingRef.current = false;
    freeDragRef.current = false;
    setDragging(false);
    setFreeDrag(false);
    clearSlideTimer();
    if (motionOn) {
      slideFractionRef.current = targetFraction;
      setSlideFraction(targetFraction);
      slideClearTimerRef.current = setTimeout(() => {
        slideFractionRef.current = null;
        setSlideFraction(null);
        slideClearTimerRef.current = null;
      }, SLIDE_DURATION_MS + 40);
    } else {
      slideFractionRef.current = null;
      setSlideFraction(null);
    }
    onPreviewEffort?.(null);
    onSelectEffort(efforts[next] ?? "default");
  };

  const cancelInteraction = () => {
    clearSlideTimer();
    draggingRef.current = false;
    freeDragRef.current = false;
    slideFractionRef.current = null;
    setDragging(false);
    setFreeDrag(false);
    setSlideFraction(null);
    onPreviewEffort?.(null);
  };

  const previewFraction = (fraction: number) => {
    onPreviewEffort?.(effortAtFraction(efforts, fraction), fraction, freeDragRef.current || !motionOn);
  };

  const onTrackPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture?.(event.pointerId);
    const fraction = fractionFromPointer(event.clientX);
    clearSlideTimer();
    draggingRef.current = true;
    freeDragRef.current = false;
    slideFractionRef.current = fraction;
    pressScreenXRef.current = event.screenX;
    setDragging(true);
    setFreeDrag(false);
    setSlideFraction(fraction);
    previewFraction(fraction);
  };

  const onTrackPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    if (!freeDragRef.current) {
      if (Math.abs(event.screenX - pressScreenXRef.current) < DRAG_THRESHOLD_PX) return;
      freeDragRef.current = true;
      setFreeDrag(true);
    }
    const fraction = fractionFromPointer(event.clientX);
    slideFractionRef.current = fraction;
    setSlideFraction(fraction);
    previewFraction(fraction);
  };

  const onTrackPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    const fraction = slideFractionRef.current ?? fractionFromPointer(event.clientX);
    try { event.currentTarget.releasePointerCapture?.(event.pointerId); } catch { /* already released */ }
    selectIndex(Math.round(fraction * (count - 1)));
  };

  const onTrackKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    let next = currentIndex;
    if (event.key === "ArrowLeft" || event.key === "ArrowDown") next -= 1;
    else if (event.key === "ArrowRight" || event.key === "ArrowUp") next += 1;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = count - 1;
    else return;
    event.preventDefault();
    selectIndex(next);
  };

  if (!open && !mounted) return null;
  const displayEffort = efforts[shownIndex] ?? "default";
  const fillT = Math.pow(Math.max(0, Math.min(1, animatedFraction)), 0.8);
  const purple = effectiveTheme === "light" ? "#7C3AED" : "#9333EA";
  const fillStart = blendHex(accentHex, purple, fillT * (0.3 + 0.3 * fillT));
  const fillEnd = blendHex(accentHex, purple, fillT);
  const fillBackground = `linear-gradient(90deg, ${fillStart}, ${fillEnd})`;

  return (
    <div
      className={"menu-pop composer-choice-flyout" + (closing ? " closing" : "")}
      data-page={page}
      role="dialog"
      aria-label={T("模型与推理强度")}
    >
      <div className="composer-choice-card" style={height === null ? undefined : { height }}>
        <div
          ref={effortRef}
          className={"composer-choice-page effort" + (page === "effort" ? " active" : "")}
          aria-hidden={page !== "effort"}
        >
          <div className="effort-top-row">
            <div className="effort-title" style={{ color: fillEnd }}>{displayEffort}</div>
            <button
              className="effort-model-link"
              tabIndex={page === "effort" ? 0 : -1}
              onClick={() => setPage("model")}
            >
              <span>{modelLabel}</span><Icon name="chevR" size={9} />
            </button>
          </div>
          <div className="effort-slider-motion">
            <div
              ref={trackRef}
              className={"effort-track" + (dragging ? " dragging" : "")}
              role="slider"
              tabIndex={page === "effort" ? 0 : -1}
              aria-label={T("推理强度")}
              aria-valuemin={0}
              aria-valuemax={count - 1}
              aria-valuenow={shownIndex}
              aria-valuetext={displayEffort}
              onPointerDown={onTrackPointerDown}
              onPointerMove={onTrackPointerMove}
              onPointerUp={onTrackPointerUp}
              onPointerCancel={cancelInteraction}
              onLostPointerCapture={() => { if (draggingRef.current) cancelInteraction(); }}
              onKeyDown={onTrackKeyDown}
            >
              <div className="effort-track-bg" />
              <div
                className="effort-fill"
                style={{ width: `${THUMB_SIZE / 2 + TRAVEL * animatedFraction}px`, background: fillBackground }}
              />
              <div className="effort-sheen" />
              {efforts.map((_, index) => {
                const tickFraction = count > 1 ? index / (count - 1) : 0;
                return (
                  <span
                    key={index}
                    className="effort-tick"
                    style={{ left: `${TRAVEL * tickFraction + THUMB_SIZE / 2 - 2}px` }}
                  />
                );
              })}
              <div
                className="effort-thumb-position"
                style={{ transform: `translateX(${TRAVEL * animatedFraction}px)` }}
              >
                <span className="effort-thumb" style={{ transform: `scale(${thumbScale})` }} />
              </div>
            </div>
          </div>
        </div>

        <div
          ref={modelRef}
          className={"composer-choice-page models" + (page === "model" ? " active" : "")}
          aria-hidden={page !== "model"}
        >
          <div className="composer-model-head">{T("模型")}</div>
          <div className="composer-model-list">
            {options.length === 0 && <div className="composer-model-empty">{T("暂无可用模型")}</div>}
            {options.map((item) => {
              const active = item.id === modelChoice;
              return (
                <button
                  key={item.id}
                  className="menu-item composer-model-row"
                  role="menuitemradio"
                  aria-checked={active}
                  tabIndex={page === "model" ? 0 : -1}
                  onClick={() => onSelectModel(item.id)}
                >
                  <span className="composer-model-name">{item.label}</span>
                  {active && <span className="sc"><Icon name="check" size={13} /></span>}
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
