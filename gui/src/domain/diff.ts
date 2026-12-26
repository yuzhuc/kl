export type DiffLineKind = "normal" | "add" | "remove" | "hunk" | "meta";

export interface DiffLine {
  text: string;
  kind: DiffLineKind;
}

function classify(line: string): DiffLineKind {
  if (line.startsWith("diff --git") || line.startsWith("index ")
    || line.startsWith("--- ") || line.startsWith("+++ ")) return "meta";
  if (line.startsWith("@@")) return "hunk";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "remove";
  return "normal";
}

/** Matches DiffTextFormatter.Format in the Avalonia client. */
export function formatDiffLines(source: string | undefined, useMarkers: boolean): DiffLine[] {
  const normalized = (source ?? "").replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  return normalized.split("\n").map((raw) => {
    const kind = useMarkers ? "normal" : classify(raw);
    const text = !useMarkers && (kind === "add" || kind === "remove") && raw.length > 0
      ? (raw.length > 1 && raw[1] === " " ? raw.slice(2) : raw.slice(1))
      : raw;
    return { text, kind };
  });
}
