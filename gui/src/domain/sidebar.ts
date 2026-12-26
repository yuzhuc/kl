import type { SessionRow, WorkspaceRow } from "../lib/model";

export function normalizePath(value: string): string {
  return value.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

export function sameWorkspace(a: string, b: string): boolean {
  return Boolean(a && b && normalizePath(a) === normalizePath(b));
}

export function workspaceName(path: string): string {
  return path.split(/[/\\]/).filter(Boolean).pop() || path || "其他";
}

export function workspaceParentPath(path: string): string {
  const clean = path.replace(/[\\/]+$/, "");
  const slash = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
  return slash > 0 ? clean.slice(0, slash) : clean;
}

export function workspaceFile(path: string, name: string): string {
  return `${path.replace(/[\\/]+$/, "")}/${name}`;
}

export function sessionMatches(session: SessionRow, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return session.title.toLowerCase().includes(q)
    || session.workspace.toLowerCase().includes(q)
    || workspaceName(session.workspace).toLowerCase().includes(q);
}

export function isPinnedSession(session: SessionRow, pinnedIds: string[]): boolean {
  return pinnedIds.includes(session.id) || session.pinned === true;
}

function timeValue(iso?: string): number {
  if (!iso) return 0;
  const value = Date.parse(iso);
  return Number.isFinite(value) ? value : 0;
}

export function sortSessions(
  sessions: SessionRow[],
  sort: "updated" | "created",
): SessionRow[] {
  return [...sessions].sort((a, b) => {
    if (sort === "created") {
      return timeValue(b.createdAt) - timeValue(a.createdAt) || b.id.localeCompare(a.id);
    }
    return timeValue(b.updatedAt) - timeValue(a.updatedAt)
      || timeValue(b.createdAt) - timeValue(a.createdAt)
      || b.id.localeCompare(a.id);
  });
}
export function notificationPageSessions(
  sessions: SessionRow[],
  pinnedIds: string[],
  filter: string,
): SessionRow[] {
  if (filter === "automations") return [];
  const eligible = sessions.filter((session) => !session.archived
    && (filter !== "pinned" || isPinnedSession(session, pinnedIds)));
  return sortSessions(eligible, "updated").slice(0, 12);
}

export function selectAutoArchiveSessions(
  sessions: SessionRow[],
  cutoffMs: number,
  activeId: string | null,
): SessionRow[] {
  return sessions.filter((session) => {
    if (session.archived || (activeId && session.id === activeId)) return false;
    const updated = session.updatedAt ? Date.parse(session.updatedAt) : Number.NaN;
    return Number.isFinite(updated) && updated < cutoffMs;
  });
}

/** Manual drag order wins until the user switches the sort mode. */
export function sortWorkspaceSessions(
  sessions: SessionRow[],
  sort: "updated" | "created",
): SessionRow[] {
  const hasManual = sessions.some((session) => typeof session.sortOrder === "number" && session.sortOrder > 0);
  if (!hasManual) return sortSessions(sessions, sort);
  const order = (session: SessionRow) => typeof session.sortOrder === "number" && session.sortOrder > 0
    ? session.sortOrder
    : Number.MAX_SAFE_INTEGER;
  return [...sessions].sort((a, b) => order(a) - order(b)
    || timeValue(b.updatedAt) - timeValue(a.updatedAt)
    || a.id.localeCompare(b.id));
}

export function splitPinnedAndRecent(
  sessions: SessionRow[],
  pinnedIds: string[],
  pinnedSort: "manual" | "recent",
  sort: "updated" | "created",
): { pinned: SessionRow[]; recent: SessionRow[] } {
  const pinned = sessions.filter((session) => isPinnedSession(session, pinnedIds));
  const recent = sessions.filter((session) => !isPinnedSession(session, pinnedIds));
  if (pinnedSort === "recent") {
    pinned.sort((a, b) => timeValue(b.updatedAt) - timeValue(a.updatedAt));
  } else {
    pinned.sort((a, b) => {
      const ai = pinnedIds.indexOf(a.id);
      const bi = pinnedIds.indexOf(b.id);
      const ao = a.pinnedOrder ?? Number.MAX_SAFE_INTEGER;
      const bo = b.pinnedOrder ?? Number.MAX_SAFE_INTEGER;
      return (ai < 0 ? Number.MAX_SAFE_INTEGER : ai) - (bi < 0 ? Number.MAX_SAFE_INTEGER : bi)
        || ao - bo
        || timeValue(b.updatedAt) - timeValue(a.updatedAt);
    });
  }
  return { pinned, recent: sortSessions(recent, sort) };
}

export interface ProjectGroup {
  workspace: string;
  name: string;
  sessions: SessionRow[];
}

export function groupSessionsByProject(
  sessions: SessionRow[],
  workspaces: WorkspaceRow[],
  sort: "updated" | "created",
): ProjectGroup[] {
  const groups = new Map<string, ProjectGroup>();
  for (const workspace of workspaces) {
    if (!workspace.path) continue;
    groups.set(normalizePath(workspace.path), {
      workspace: workspace.path,
      name: workspace.name || workspaceName(workspace.path),
      sessions: [],
    });
  }
  for (const session of sessions) {
    const key = normalizePath(session.workspace);
    if (!key) continue;
    let group = groups.get(key);
    if (!group) {
      group = { workspace: session.workspace, name: workspaceName(session.workspace), sessions: [] };
      groups.set(key, group);
    }
    group.sessions.push(session);
  }
  return [...groups.values()]
    .map((group) => ({ ...group, sessions: sortWorkspaceSessions(group.sessions, sort) }))
    .filter((group) => group.sessions.length > 0);
}

/** Sidebar project section keeps workspace order (including pinned and empty projects). */
export function workspaceGroupsForSidebar(
  sessions: SessionRow[],
  workspaces: WorkspaceRow[],
  sort: "updated" | "created",
): ProjectGroup[] {
  const groups = new Map<string, ProjectGroup>();
  for (const workspace of workspaces) {
    if (!workspace.path) continue;
    groups.set(normalizePath(workspace.path), {
      workspace: workspace.path,
      name: workspace.name || workspaceName(workspace.path),
      sessions: [],
    });
  }
  for (const session of sessions) {
    const key = normalizePath(session.workspace);
    if (!key) continue;
    let group = groups.get(key);
    if (!group) {
      group = { workspace: session.workspace, name: workspaceName(session.workspace), sessions: [] };
      groups.set(key, group);
    }
    group.sessions.push(session);
  }
  return [...groups.values()]
    .map((group) => ({ ...group, sessions: sortWorkspaceSessions(group.sessions, sort) }));
}

/** Grouped history already contains workspace sessions, so Recent only keeps ungrouped rows. */
export function ungroupedRecentSessions(recent: SessionRow[], groups: ProjectGroup[]): SessionRow[] {
  const grouped = new Set(groups.flatMap((group) => group.sessions.map((session) => session.id)));
  return recent.filter((session) => !grouped.has(session.id));
}

/** Search matches either the workspace or its chats, mirroring WorkspaceItemViewModel.ApplySearch. */
export function filterSidebarWorkspaces(groups: ProjectGroup[], query: string): ProjectGroup[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return groups;
  const result: ProjectGroup[] = [];
  for (const group of groups) {
    const workspaceMatches = group.name.toLowerCase().includes(needle)
      || group.workspace.toLowerCase().includes(needle);
    if (workspaceMatches) {
      result.push(group);
      continue;
    }
    const sessions = group.sessions.filter((session) => sessionMatches(session, needle));
    if (sessions.length > 0) result.push({ ...group, sessions });
  }
  return result;
}

export function moveItem<T>(items: T[], fromIndex: number, toIndex: number): T[] {
  if (fromIndex === toIndex || fromIndex < 0 || fromIndex >= items.length) return items;
  const copy = [...items];
  const [item] = copy.splice(fromIndex, 1);
  const target = Math.max(0, Math.min(copy.length, toIndex));
  copy.splice(target, 0, item);
  return copy;
}

export interface DropRow {
  top: number;
  bottom: number;
  left: number;
  width: number;
}

export interface DropPlacement {
  /** Insertion index into the row list after removing the dragged row. */
  index: number;
  top: number;
  left: number;
  width: number;
}

/** Shared drag-and-drop preview math for pinned chats, nested chats and projects. */
export function dropPlacement(rows: DropRow[], pointerY: number, draggedIndex = -1): DropPlacement | null {
  if (rows.length === 0) return null;
  const ordered = rows.map((row, index) => ({ row, index })).sort((a, b) => a.row.top - b.row.top);
  const sorted = ordered.map((entry) => entry.row);
  const draggedSorted = draggedIndex < 0
    ? -1
    : ordered.findIndex((entry) => entry.index === draggedIndex);
  const after = sorted.filter((row) => (row.top + row.bottom) / 2 < pointerY).length;
  let insert = after;
  if (draggedSorted >= 0 && after > draggedSorted) insert -= 1;
  insert = Math.max(0, Math.min(sorted.length - 1, insert));
  const remaining = sorted.filter((_, index) => index !== draggedSorted);
  const layout = remaining.length > 0 ? remaining : sorted;
  const target = layout[Math.min(insert, layout.length - 1)];
  if (!target) return null;
  const atEnd = remaining.length > 0 && insert >= remaining.length;
  return {
    index: remaining.length > 0 ? insert : 0,
    top: Math.round(atEnd ? target.bottom - 1 : target.top - 1),
    left: Math.round(target.left),
    width: Math.max(40, Math.round(target.width)),
  };
}

export function replaceWorkspacePath<T extends WorkspaceRow>(
  workspaces: T[],
  oldPath: string,
  newPath: string,
): T[] | null {
  if (!newPath) return null;
  const target = workspaces.find((item) => sameWorkspace(item.path, oldPath));
  if (!target) return null;
  if (workspaces.some((item) => item !== target && sameWorkspace(item.path, newPath))) return null;
  return workspaces.map((item) => item === target ? { ...item, path: newPath } : item);
}

export function reorderWorkspaceSessions(
  sessions: SessionRow[],
  workspace: string,
  orderedIds: string[],
): SessionRow[] {
  const order = new Map(orderedIds.map((id, index) => [id, index + 1]));
  return sessions.map((session) => sameWorkspace(session.workspace, workspace) && order.has(session.id)
    ? { ...session, sortOrder: order.get(session.id)! }
    : session);
}

export function clearWorkspaceSessionOrder(sessions: SessionRow[]): SessionRow[] {
  return sessions.map((session) => session.sortOrder ? { ...session, sortOrder: 0 } : session);
}

export function reorderWorkspaces<T extends WorkspaceRow>(workspaces: T[], path: string, targetIndex: number): T[] {
  const from = workspaces.findIndex((item) => sameWorkspace(item.path, path));
  return from < 0 ? workspaces : moveItem(workspaces, from, targetIndex);
}

export function toggleWorkspacePin<T extends WorkspaceRow>(workspaces: T[], path: string): T[] {
  const toggled = workspaces.map((item) => sameWorkspace(item.path, path) ? { ...item, isPinned: !item.isPinned } : item);
  return toggled
    .map((item, index) => ({ item, index }))
    .sort((a, b) => Number(Boolean(b.item.isPinned)) - Number(Boolean(a.item.isPinned)) || a.index - b.index)
    .map(({ item }) => item);
}

export function relativeTime(iso: string | undefined, nowMs: number, lang: "zh" | "en"): string {
  const value = timeValue(iso);
  if (!value) return "";
  const minutes = Math.max(0, (nowMs - value) / 60_000);
  const dateOnly = (ms: number) => {
    const date = new Date(ms);
    return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
  };
  if (lang === "en") {
    if (minutes < 1) return "just now";
    if (minutes < 60) return `${Math.floor(minutes)} min ago`;
    if (minutes < 1440) return `${Math.floor(minutes / 60)} hours ago`;
    if (minutes < 10_080) return `${Math.floor(minutes / 1440)} days ago`;
    if (minutes < 43_200) return `${Math.max(1, Math.floor(minutes / 10_080))} weeks ago`;
    if (minutes < 525_600) return `${Math.max(1, Math.floor(minutes / 43_200))} months ago`;
    return dateOnly(value);
  }
  if (minutes < 1) return "刚刚";
  if (minutes < 60) return `${Math.floor(minutes)} 分钟前`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)} 小时前`;
  if (minutes < 10_080) return `${Math.floor(minutes / 1440)} 天前`;
  if (minutes < 43_200) return `${Math.max(1, Math.floor(minutes / 10_080))} 周前`;
  if (minutes < 525_600) return `${Math.max(1, Math.floor(minutes / 43_200))} 个月前`;
  return dateOnly(value);
}

export const PROJECT_INITIAL_SESSION_LIMIT = 8;

export interface ProjectPageGroup extends ProjectGroup {
  updatedAt: number;
}

/** Projects page: project metadata/search, latest-session sort, with workspace order left to the caller. */
export function projectGroupsForPage(
  sessions: SessionRow[],
  workspaces: WorkspaceRow[],
  query: string,
  ascending: boolean,
  sort: "updated" | "created",
): ProjectPageGroup[] {
  const needle = query.trim().toLowerCase();
  const groups = new Map<string, ProjectPageGroup>();
  for (const workspace of workspaces) {
    if (!workspace.path) continue;
    groups.set(normalizePath(workspace.path), {
      workspace: workspace.path,
      name: workspace.name || workspaceName(workspace.path),
      sessions: [],
      updatedAt: 0,
    });
  }
  for (const session of sessions) {
    if (session.archived) continue;
    const key = normalizePath(session.workspace);
    if (!key) continue;
    let group = groups.get(key);
    if (!group) {
      group = {
        workspace: session.workspace,
        name: workspaceName(session.workspace),
        sessions: [],
        updatedAt: 0,
      };
      groups.set(key, group);
    }
    group.sessions.push(session);
  }
  const rows = [...groups.values()]
    .map((group) => {
      const sorted = sortWorkspaceSessions(group.sessions, sort);
      const updatedAt = sorted.reduce((latest, session) =>
        Math.max(latest, timeValue(session.updatedAt || session.createdAt)), 0);
      return { ...group, sessions: sorted, updatedAt };
    })
    .filter((group) => !needle
      || group.name.toLowerCase().includes(needle)
      || group.workspace.toLowerCase().includes(needle));
  rows.sort((left, right) => (ascending ? left.updatedAt - right.updatedAt : right.updatedAt - left.updatedAt)
    || left.name.localeCompare(right.name)
    || left.workspace.localeCompare(right.workspace));
  return rows;
}

export function visibleProjectSessions(group: ProjectPageGroup, showAll: boolean): SessionRow[] {
  return showAll ? group.sessions : group.sessions.slice(0, PROJECT_INITIAL_SESSION_LIMIT);
}