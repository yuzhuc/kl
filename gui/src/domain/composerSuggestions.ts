export interface SuggestionToken {
  trigger: "/" | "@";
  query: string;
  start: number;
  end: number;
}

export interface SuggestionInsertion {
  text: string;
  caret: number;
}

/** Finds a composer trigger only at the start of a whitespace-delimited token. */
export function findSuggestionToken(text: string, caret: number): SuggestionToken | null {
  const end = Math.max(0, Math.min(text.length, caret));
  let start = end;
  while (start > 0 && !/\s/.test(text[start - 1])) start -= 1;
  if (start >= end) return null;
  const trigger = text[start];
  if (trigger !== "/" && trigger !== "@") return null;
  return { trigger, query: text.slice(start + 1, end), start, end };
}

export function replaceSuggestionToken(text: string, caret: number, insertion: string): SuggestionInsertion {
  const token = findSuggestionToken(text, caret);
  if (!token) return { text, caret };
  const trimmed = insertion.replace(/\s+$/, "");
  const before = text.slice(0, token.start);
  const after = text.slice(token.end);
  const needsSpace = after.length === 0 || !/^\s/.test(after);
  const replacement = trimmed + (needsSpace ? " " : "");
  const nextCaret = before.length + trimmed.length + 1;
  return { text: before + replacement + after, caret: nextCaret };
}

function basename(path: string): string {
  return path.split("/").filter(Boolean).pop() || path;
}

/** Basename prefix matches rank first, then basename contains, then path contains. */
export function filterSuggestionPaths(paths: string[], query: string, limit = 40): string[] {
  const normalized = paths.map((path) => path.replace(/\\/g, "/").replace(/^\.\//, ""));
  const q = query.trim().toLowerCase();
  if (!q) return normalized.slice(0, limit);
  const ranked: Array<{ path: string; rank: number }> = [];
  for (const path of normalized) {
    const lowerPath = path.toLowerCase();
    const lowerName = basename(lowerPath);
    const rank = lowerName.startsWith(q) ? 0 : lowerName.includes(q) ? 1 : lowerPath.includes(q) ? 2 : -1;
    if (rank >= 0) ranked.push({ path, rank });
  }
  ranked.sort((a, b) => a.rank - b.rank || a.path.length - b.path.length || a.path.localeCompare(b.path));
  return ranked.slice(0, limit).map((item) => item.path);
}
