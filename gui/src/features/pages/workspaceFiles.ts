import { listDir } from "../../core";
import type { DirEntry } from "../../core";
import type { PaletteFileEntry } from "../../domain/palette";

const SKIPPED_DIRS = new Set([
  ".git", ".vs", ".idea", ".venv", "venv", "__pycache__", "node_modules",
  "target", "bin", "obj", "dist", "build", ".next", ".turbo",
]);
const MAX_FILES = 1500;
const MAX_DEPTH = 4;
const cache = new Map<string, Promise<PaletteFileEntry[]>>();

function relativeChild(relative: string, name: string): string {
  return relative ? `${relative}/${name}` : name;
}

/** BFS like Avalonia WorkspaceFileIndex: a folder's files come before its subfolders. */
async function walk(root: string): Promise<PaletteFileEntry[]> {
  const base = root.replace(/[/\\]+$/, "");
  const out: PaletteFileEntry[] = [];
  const pending: Array<{ dir: string; relative: string; depth: number }> = [
    { dir: root, relative: "", depth: 0 },
  ];
  for (let index = 0; index < pending.length && out.length < MAX_FILES; index += 1) {
    const { dir, relative, depth } = pending[index];
    const entries = await listDir(dir).catch(() => [] as DirEntry[]);
    for (const entry of entries) {
      if (entry.isDir) continue;
      out.push({ path: relativeChild(relative, entry.name), size: entry.size ?? 0 });
      if (out.length >= MAX_FILES) break;
    }
    if (depth >= MAX_DEPTH) continue;
    for (const entry of entries) {
      if (!entry.isDir || entry.name.startsWith(".") || SKIPPED_DIRS.has(entry.name)) continue;
      const child = relativeChild(relative, entry.name);
      pending.push({ dir: `${base}/${child}`, relative: child, depth: depth + 1 });
    }
  }
  return out.sort((a, b) => a.path.toLowerCase().localeCompare(b.path.toLowerCase()));
}

/** Indexes a workspace for composer @-mentions and command palette search. */
export function loadWorkspaceFileEntries(root: string): Promise<PaletteFileEntry[]> {
  if (!root) return Promise.resolve([]);
  const key = root.replace(/[/\\]+$/, "").toLowerCase();
  const existing = cache.get(key);
  if (existing) return existing;
  const promise = walk(root);
  cache.set(key, promise);
  return promise;
}

export async function loadWorkspaceFiles(root: string): Promise<string[]> {
  return (await loadWorkspaceFileEntries(root)).map((entry) => entry.path);
}

export function invalidateWorkspaceFiles(root: string): void {
  cache.delete(root.replace(/[/\\]+$/, "").toLowerCase());
}
