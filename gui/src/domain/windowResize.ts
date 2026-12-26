export type ResizeDirection =
  | "East" | "North" | "NorthEast" | "NorthWest"
  | "South" | "SouthEast" | "SouthWest" | "West";

export interface WindowResizeOrigin {
  x: number;
  y: number;
  width: number;
  height: number;
  minWidth: number;
  minHeight: number;
}

export interface WindowResizeBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export function resizedBounds(
  origin: WindowResizeOrigin,
  direction: ResizeDirection,
  dx: number,
  dy: number,
  scale: number,
): WindowResizeBounds {
  const minWidth = Math.round(origin.minWidth * scale);
  const minHeight = Math.round(origin.minHeight * scale);
  let { x, y, width, height } = origin;

  if (direction.includes("East")) width += dx;
  if (direction.includes("West")) {
    width -= dx;
    x += dx;
  }
  if (direction.includes("South")) height += dy;
  if (direction.includes("North")) {
    height -= dy;
    y += dy;
  }

  if (width < minWidth) {
    if (direction.includes("West")) x -= minWidth - width;
    width = minWidth;
  }
  if (height < minHeight) {
    if (direction.includes("North")) y -= minHeight - height;
    height = minHeight;
  }

  return { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) };
}