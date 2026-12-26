import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useCachedNode, usePresence } from "../../components/Presence";

export interface FloatingMenuProps {
  open?: boolean;
  anchor?: HTMLElement | null;
  at?: { x: number; y: number } | null;
  onClose: () => void;
  children: ReactNode;
  className?: string;
  placement?: "side" | "below-start";
  presenceMs?: number;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  role?: string;
}

/** Portaled menu that flips left near the right edge and clamps to the viewport. */
export default function FloatingMenu({
  open = true,
  anchor,
  at,
  onClose,
  children,
  className = "",
  placement = "side",
  presenceMs = 100,
  onMouseEnter,
  onMouseLeave,
  role = "menu",
}: FloatingMenuProps) {
  const ref = useRef<HTMLDivElement | null>(null);
  const anchorRef = useRef<HTMLElement | null>(null);
  const focusReturn = useRef<HTMLElement | null>(null);
  const wasOpen = useRef(false);
  const [style, setStyle] = useState<CSSProperties>({ position: "fixed", left: 0, top: 0, visibility: "hidden" });
  const { mounted, closing } = usePresence(open, presenceMs);
  const content = useCachedNode(children, open);
  if (anchor) anchorRef.current = anchor;
  const activeAnchor = anchor ?? anchorRef.current;

  useEffect(() => {
    if (open && !wasOpen.current && !focusReturn.current) {
      const active = document.activeElement;
      if (active instanceof HTMLElement && active !== document.body) focusReturn.current = active;
    }
    wasOpen.current = open;
    if (!open && !mounted && focusReturn.current) {
      const target = focusReturn.current;
      const active = document.activeElement;
      focusReturn.current = null;
      if (target.isConnected && (!active || active === document.body)) target.focus();
    }
  }, [open, mounted]);

  useLayoutEffect(() => {
    if (!mounted || (!activeAnchor && !at)) return;
    const place = () => {
      const menu = ref.current;
      if (!menu) return;
      const menuRect = menu.getBoundingClientRect();
      const margin = 8;
      const width = menuRect.width || 220;
      const height = menuRect.height || 220;
      let left: number;
      let top: number;
      if (at) {
        left = Math.max(margin, Math.min(at.x, window.innerWidth - width - margin));
        top = Math.max(margin, Math.min(at.y, window.innerHeight - height - margin));
      } else if (activeAnchor && placement === "below-start") {
        const rect = activeAnchor.getBoundingClientRect();
        left = Math.max(margin, Math.min(rect.left, window.innerWidth - width - margin));
        top = rect.bottom + 4;
        if (top + height > window.innerHeight - margin) top = Math.max(margin, rect.top - height - 4);
      } else if (activeAnchor) {
        const rect = activeAnchor.getBoundingClientRect();
        const gap = 6;
        const rightSpace = window.innerWidth - rect.right - gap - margin;
        const leftSpace = rect.left - gap - margin;
        if (rightSpace >= width) left = rect.right + gap;
        else if (leftSpace >= width) left = rect.left - width - gap;
        else left = Math.max(margin, Math.min(rect.left, window.innerWidth - width - margin));
        top = Math.max(margin, Math.min(rect.top, window.innerHeight - height - margin));
      } else {
        return;
      }
      setStyle({ position: "fixed", left, top, visibility: "visible" });
    };
    place();
    const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(place) : null;
    if (ref.current) observer?.observe(ref.current);
    window.addEventListener("resize", place);
    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", place);
    };
  }, [activeAnchor, at, mounted, placement]);

  useEffect(() => {
    if (!open || !mounted) return;
    const onMouseDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (ref.current?.contains(target) || activeAnchor?.contains(target)) return;
      onClose();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) {
        event.preventDefault();
        onClose();
      }
    };
    const onScroll = (event: Event) => {
      if (ref.current?.contains(event.target as Node)) return;
      onClose();
    };
    const onBlur = () => onClose();
    document.addEventListener("mousedown", onMouseDown);
    document.addEventListener("keydown", onKeyDown);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("blur", onBlur);
    return () => {
      document.removeEventListener("mousedown", onMouseDown);
      document.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("blur", onBlur);
    };
  }, [activeAnchor, mounted, onClose, open]);

  if (typeof document === "undefined" || !mounted || content == null) return null;
  return createPortal(
    <div
      ref={ref}
      className={"menu-pop floating-menu " + className + (closing ? " closing" : "")}
      style={style}
      role={role}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
    >
      {content}
    </div>,
    document.body,
  );
}
