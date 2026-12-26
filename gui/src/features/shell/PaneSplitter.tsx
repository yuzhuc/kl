import type { PaneEdgeState } from "./usePaneLayout";

export default function PaneSplitter({
  side,
  edge,
  title,
}: {
  side: "left" | "right" | "bottom" | "settings";
  edge: PaneEdgeState;
  title: string;
}) {
  if (!edge.active) return null;
  const horizontal = side === "bottom";
  return (
    <div
      className={`resize-edge ${side}`}
      data-open={edge.open ? "true" : "false"}
      data-dragging={edge.dragging ? "true" : "false"}
      data-suppress={edge.suppressHover ? "true" : "false"}
      style={edge.style}
      title={title}
      role="separator"
      aria-orientation={horizontal ? "horizontal" : "vertical"}
      aria-label={title}
      {...edge.handlers}
    >
      <div className="resize-line" />
    </div>
  );
}
