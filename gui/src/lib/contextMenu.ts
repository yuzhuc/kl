export interface ContextMenuRectSource {
  getBoundingClientRect(): { left: number; bottom: number };
}

/** Pointer position, or a position below the focused control for Shift+F10 / Menu. */
export function contextMenuPoint(
  event: { clientX: number; clientY: number },
  target?: ContextMenuRectSource | null,
): { x: number; y: number } {
  if (event.clientX !== 0 || event.clientY !== 0) {
    return { x: event.clientX, y: event.clientY };
  }
  if (target) {
    const rect = target.getBoundingClientRect();
    return { x: rect.left, y: rect.bottom + 4 };
  }
  return { x: 8, y: 8 };
}
