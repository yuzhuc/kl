import { useEffect, useRef, type ReactNode } from "react";
import { useCachedNode, usePresence } from "./Presence";

let lastUserFocus: HTMLElement | null = null;
let focusTrackerInstalled = false;

function ensureFocusTracker(): void {
  if (focusTrackerInstalled || typeof document === "undefined") return;
  focusTrackerInstalled = true;
  const track = (event: Event) => {
    if (!event.isTrusted) return;
    const target = event.target;
    if (!(target instanceof HTMLElement) || target === document.body) return;
    if (target.closest(".palette-mask, .menu-pop")) return;
    lastUserFocus = target;
  };
  document.addEventListener("focusin", track, true);
  document.addEventListener("pointerdown", track, true);
}

interface ModalLayerProps {
  open: boolean;
  children: ReactNode;
  className?: string;
  onBackdrop?: () => void;
}

/** Modal mask with the Avalonia-style 100ms fade and focus return on close. */
export default function ModalLayer({ open, children, className = "", onBackdrop }: ModalLayerProps) {
  const { mounted, closing } = usePresence(open, 100);
  const content = useCachedNode(children, open);
  const focusReturn = useRef<HTMLElement | null>(null);
  const wasOpen = useRef(false);

  useEffect(() => {
    ensureFocusTracker();
    if (open && !wasOpen.current && !focusReturn.current) {
      focusReturn.current = lastUserFocus;
    }
    wasOpen.current = open;
    if (!open && !mounted && focusReturn.current) {
      const target = focusReturn.current;
      focusReturn.current = null;
      if (target.isConnected) target.focus();
    }
  }, [open, mounted]);

  if (!mounted || content == null) return null;
  return (
    <div
      className={"modal-mask" + (className ? ` ${className}` : "") + (closing ? " closing" : "")}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onBackdrop?.();
      }}
    >
      {content}
    </div>
  );
}
