import type { SessionRow } from "../lib/model";

export type PaletteFilter = "all" | "actions" | "chats" | "files" | "text";

export interface PaletteTextGroup {
  path: string;
  lines: Array<{ line: number; text: string }>;
}

export interface PaletteFileEntry {
  path: string;
  size: number;
}

/** Matches MainWindowViewModel.Palette: actions only on Actions or empty All. */
export function paletteShowsActions(filter: PaletteFilter, query: string): boolean {
  return filter === "actions" || (filter === "all" && query.trim().length === 0);
}

export function paletteSessions(
  sessions: SessionRow[],
  query: string,
  activeTranscriptMatches: boolean,
  activeSessionId: string | null,
  limit = 8,
): SessionRow[] {
  const needle = query.trim().toLowerCase();
  return sessions
    .filter((session) => !session.archived)
    .filter((session) => needle.length === 0
      || session.title.toLowerCase().includes(needle)
      || (activeTranscriptMatches && session.id === activeSessionId))
    .sort((left, right) => timeValue(right.updatedAt) - timeValue(left.updatedAt)
      || right.id.localeCompare(left.id))
    .slice(0, limit);
}

function timeValue(iso: string | undefined): number {
  if (!iso) return 0;
  const value = Date.parse(iso);
  return Number.isFinite(value) ? value : 0;
}

/** Path contains-match, basename prefix first, then shortest/lexicographic. */
export function matchPalettePaths(paths: string[], query: string, limit = 12): string[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const ranked: Array<{ path: string; basenamePrefix: boolean }> = [];
  for (const path of paths) {
    const normalized = path.replace(/\\/g, "/").replace(/^\.\//, "");
    const lower = normalized.toLowerCase();
    if (!lower.includes(needle)) continue;
    const basename = lower.slice(lower.lastIndexOf("/") + 1);
    ranked.push({ path: normalized, basenamePrefix: basename.startsWith(needle) });
  }
  ranked.sort((left, right) => Number(right.basenamePrefix) - Number(left.basenamePrefix)
    || left.path.length - right.path.length
    || left.path.localeCompare(right.path));
  return ranked.slice(0, limit).map((item) => item.path);
}

export function eligiblePaletteTextFiles(entries: PaletteFileEntry[], maxBytes = 512 * 1024): PaletteFileEntry[] {
  return entries.filter((entry) => entry.size > 0 && entry.size <= maxBytes);
}

/** Returns every non-overlapping, case-insensitive match in display order. */
export function matchTextRanges(text: string, query: string): Array<{ start: number; end: number }> {
  const needle = query.trim().toLowerCase();
  if (!needle || !text) return [];
  const lower = text.toLowerCase();
  const ranges: Array<{ start: number; end: number }> = [];
  let at = 0;
  while (at <= lower.length - needle.length) {
    const index = lower.indexOf(needle, at);
    if (index < 0) break;
    ranges.push({ start: index, end: index + needle.length });
    at = index + needle.length;
  }
  return ranges;
}

/** One file may contribute at most maxLines matching lines; binary content is ignored. */
export function matchPaletteContent(content: string, query: string, maxLines = 3): Array<{ line: number; text: string }> {
  const needle = query.trim().toLowerCase();
  if (needle.length < 2 || content.includes("\0")) return [];
  const matches: Array<{ line: number; text: string }> = [];
  const lines = content.split(/\r?\n/);
  for (let index = 0; index < lines.length && matches.length < maxLines; index += 1) {
    const line = lines[index];
    if (!line.toLowerCase().includes(needle)) continue;
    const trimmed = line.trim();
    matches.push({ line: index + 1, text: trimmed.length <= 200 ? trimmed : trimmed.slice(0, 200) + "…" });
  }
  return matches;
}

export function paletteEmptyLabel(filter: PaletteFilter, query: string): string {
  const short = query.trim().length < 2;
  switch (filter) {
    case "files": return short ? "输入至少 2 个字符搜索文件" : "没有匹配的文件";
    case "text": return short ? "输入至少 2 个字符搜索文本" : "没有匹配的文本";
    case "actions": return "";
    case "chats": return "没有匹配项";
    default: return "没有匹配项";
  }
}
