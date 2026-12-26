import { describe, expect, it } from "vitest";
import {
  clearWorkspaceSessionOrder, dropPlacement, filterSidebarWorkspaces, groupSessionsByProject, moveItem, notificationPageSessions,
  projectGroupsForPage, relativeTime, reorderWorkspaceSessions, selectAutoArchiveSessions,
  reorderWorkspaces, replaceWorkspacePath, sortSessions, sortWorkspaceSessions, splitPinnedAndRecent, visibleProjectSessions,
  toggleWorkspacePin, ungroupedRecentSessions, workspaceGroupsForSidebar,
} from "./sidebar";
import { isPinnedSession } from "./sidebar";
import type { SessionRow, WorkspaceRow } from "../lib/model";

const rows: SessionRow[] = [
  { id: "a", title: "A", workspace: "D:/one", updatedAt: "2026-01-01T00:00:00Z", pinnedOrder: 1 },
  { id: "b", title: "B", workspace: "D:/two", updatedAt: "2026-01-03T00:00:00Z", pinnedOrder: 0 },
  { id: "c", title: "C", workspace: "D:/one", updatedAt: "2026-01-02T00:00:00Z" },
];

describe("sidebar ordering", () => {
  it("splits pinned ids in manual order and recent by activity", () => {
    const split = splitPinnedAndRecent(rows, ["a", "b"], "manual", "updated");
    expect(split.pinned.map((row) => row.id)).toEqual(["a", "b"]);
    expect(split.recent.map((row) => row.id)).toEqual(["c"]);
  });

  it("sorts by created time when requested", () => {
    const sorted = sortSessions(rows, "created");
    expect(sorted.map((row) => row.id)).toHaveLength(3);
  });

  it("groups sessions by workspace and moves dragged items", () => {
    const groups = groupSessionsByProject(rows, [{ id: "w", name: "one", path: "D:/one" }], "updated");
    expect(groups.find((group) => group.name === "one")?.sessions.map((row) => row.id)).toEqual(["c", "a"]);
    expect(moveItem(["a", "b", "c"], 0, 2)).toEqual(["b", "c", "a"]);
  });

  it("keeps manual nested session order until cleared", () => {
    const reordered = reorderWorkspaceSessions(rows, "D:/one", ["a", "c"]);
    expect(sortWorkspaceSessions(reordered.filter((row) => row.workspace === "D:/one"), "updated").map((row) => row.id))
      .toEqual(["a", "c"]);
    expect(clearWorkspaceSessionOrder(reordered).every((row) => !row.sortOrder)).toBe(true);
  });
});

describe("workspace ordering", () => {
  const workspaces: WorkspaceRow[] = [
    { id: "one", name: "one", path: "D:/one", isPinned: false },
    { id: "two", name: "two", path: "D:/two", isPinned: false },
    { id: "three", name: "three", path: "D:/three", isPinned: true },
  ];

  it("preserves workspace order for the sidebar and appends session-only workspaces", () => {
    const groups = workspaceGroupsForSidebar(rows, workspaces, "updated");
    expect(groups.map((group) => group.name)).toEqual(["one", "two", "three"]);
  });

  it("retargets one project path without allowing duplicates", () => {
    const moved = replaceWorkspacePath(workspaces, "D:/one", "D:/renamed");
    expect(moved?.map((item) => item.path)).toEqual(["D:/renamed", "D:/two", "D:/three"]);
    expect(moved?.[0].id).toBe("one");
    expect(replaceWorkspacePath(workspaces, "D:/one", "d:\\TWO")).toBeNull();
  });

  it("reorders projects and pins them to the top", () => {
    expect(reorderWorkspaces(workspaces, "D:/two", 0).map((item) => item.id)).toEqual(["two", "one", "three"]);
    expect(toggleWorkspacePin(workspaces, "D:/two").map((item) => item.id)).toEqual(["two", "three", "one"]);
  });
});

describe("projects page grouping", () => {
  const workspaces = [
    { id: "a", name: "Alpha", path: "C:/alpha" },
    { id: "b", name: "Beta", path: "C:/beta" },
    { id: "c", name: "Empty", path: "C:/empty" },
  ];
  const sessions = [
    ...Array.from({ length: 10 }, (_, index) => ({
      id: `a-${index}`,
      title: `Alpha ${index}`,
      workspace: "C:/alpha",
      updatedAt: `2026-01-${String(index + 1).padStart(2, "0")}T10:00:00Z`,
      archived: false,
    })),
    { id: "b-1", title: "Beta chat", workspace: "C:/beta", updatedAt: "2025-12-01T10:00:00Z", archived: false },
    { id: "a-archived", title: "Archived", workspace: "C:/alpha", updatedAt: "2026-12-01T10:00:00Z", archived: true },
  ];

  it("sorts projects by latest session and filters by project name or path", () => {
    const descending = projectGroupsForPage(sessions, workspaces, "", false, "updated");
    expect(descending.map((group) => group.name)).toEqual(["Alpha", "Beta", "Empty"]);
    expect(descending[0].sessions).toHaveLength(10);
    expect(descending[0].sessions[0].id).toBe("a-9");
    expect(projectGroupsForPage(sessions, workspaces, "beta", false, "updated").map((group) => group.name)).toEqual(["Beta"]);
    expect(projectGroupsForPage(sessions, workspaces, "c:/empty", true, "updated").map((group) => group.name)).toEqual(["Empty"]);
  });

  it("shows first eight sessions until expanded", () => {
    const [alpha] = projectGroupsForPage(sessions, workspaces, "Alpha", false, "updated");
    expect(visibleProjectSessions(alpha, false)).toHaveLength(8);
    expect(visibleProjectSessions(alpha, true)).toHaveLength(10);
  });
});
describe("notification and archive selection", () => {
  it("derives the notification pane from active sessions and Avalonia filters", () => {
    const sessions: SessionRow[] = [
      { id: "plain", title: "Plain", workspace: "D:/one", updatedAt: "2026-01-04T00:00:00Z" },
      { id: "pinned", title: "Pinned", workspace: "D:/one", updatedAt: "2026-01-02T00:00:00Z", pinned: true },
      { id: "recent", title: "Recent", workspace: "D:/one", updatedAt: "2026-01-03T00:00:00Z" },
      { id: "archived", title: "Archived", workspace: "D:/one", updatedAt: "2026-01-05T00:00:00Z", archived: true, pinned: true },
    ];
    expect(notificationPageSessions(sessions, ["pinned"], "priority").map((row) => row.id))
      .toEqual(["plain", "recent", "pinned"]);
    expect(notificationPageSessions(sessions, ["pinned"], "pinned").map((row) => row.id)).toEqual(["pinned"]);
    expect(notificationPageSessions(sessions, ["pinned"], "automations")).toEqual([]);
    const many = Array.from({ length: 14 }, (_, index) => ({
      id: `s${index}`,
      title: `S${index}`,
      workspace: "D:/one",
      updatedAt: new Date(Date.UTC(2026, 0, index + 1)).toISOString(),
    }));
    expect(notificationPageSessions(many, [], "priority")).toHaveLength(12);
  });

  it("selects only stale inactive sessions for automatic archive", () => {
    const cutoff = Date.parse("2026-02-01T00:00:00Z");
    const sessions: SessionRow[] = [
      { id: "stale", title: "Stale", workspace: "D:/one", updatedAt: "2026-01-01T00:00:00Z" },
      { id: "active", title: "Active", workspace: "D:/one", updatedAt: "2026-01-01T00:00:00Z" },
      { id: "archived", title: "Archived", workspace: "D:/one", updatedAt: "2026-01-01T00:00:00Z", archived: true },
      { id: "fresh", title: "Fresh", workspace: "D:/one", updatedAt: "2026-02-02T00:00:00Z" },
      { id: "invalid", title: "Invalid", workspace: "D:/one" },
    ];
    expect(selectAutoArchiveSessions(sessions, cutoff, "active").map((row) => row.id)).toEqual(["stale"]);
  });
});
describe("sidebar drag and preview rules", () => {
  const dragRows = [
    { top: 10, bottom: 40, left: 8, width: 220 },
    { top: 41, bottom: 71, left: 8, width: 220 },
    { top: 72, bottom: 102, left: 8, width: 220 },
  ];

  it("maps pointer positions to insertion indexes after removing the dragged row", () => {
    expect(dropPlacement(dragRows, 62, 0)).toMatchObject({ index: 1, top: 71, left: 8, width: 220 });
    expect(dropPlacement(dragRows, 200, 0)).toMatchObject({ index: 2, top: 101 });
    expect(dropPlacement(dragRows, 0, 2)).toMatchObject({ index: 0, top: 9 });
    expect(dropPlacement([], 20, 0)).toBeNull();
  });

  it("filters a workspace match to all chats and a chat match to matching workspaces", () => {
    const workspaces = [
      { id: "one", name: "one", path: "D:/one" },
      { id: "two", name: "two", path: "D:/two" },
    ];
    const groups = workspaceGroupsForSidebar(rows, workspaces, "updated");
    expect(filterSidebarWorkspaces(groups, "one").map((group) => group.name)).toEqual(["one"]);
    expect(filterSidebarWorkspaces(groups, "one")[0].sessions).toHaveLength(2);
    expect(filterSidebarWorkspaces(groups, "B").map((group) => group.name)).toEqual(["two"]);
  });

  it("renders an orphan session workspace exactly once", () => {
    const groups = workspaceGroupsForSidebar(rows, [{ id: "one", name: "One", path: "D:/one" }], "updated");
    expect(groups.map((group) => group.name)).toEqual(["One", "two"]);
    expect(groups.filter((group) => group.name === "two")).toHaveLength(1);
  });

  it("does not render the same session in both grouped projects and recent", () => {
    const pinnedIds = ["a"];
    const split = splitPinnedAndRecent(rows, pinnedIds, "manual", "updated");
    const groups = workspaceGroupsForSidebar(
      rows.filter((row) => !isPinnedSession(row, pinnedIds)),
      [{ id: "one", name: "one", path: "D:/one" }],
      "updated",
    );
    const recent = ungroupedRecentSessions(split.recent, groups);
    const ids = [...split.pinned, ...groups.flatMap((group) => group.sessions), ...recent].map((row) => row.id);
    expect(new Set(ids)).toEqual(new Set(["a", "b", "c"]));
    expect(ids).toHaveLength(3);
  });

  it("keeps a partial manual order ahead of untouched chats", () => {
    const partial = [
      { id: "a", title: "A", workspace: "D:/one", updatedAt: "2026-01-01T00:00:00Z", sortOrder: 2 },
      { id: "b", title: "B", workspace: "D:/one", updatedAt: "2026-01-03T00:00:00Z" },
      { id: "c", title: "C", workspace: "D:/one", updatedAt: "2026-01-02T00:00:00Z", sortOrder: 1 },
    ];
    expect(sortWorkspaceSessions(partial, "updated").map((row) => row.id)).toEqual(["c", "a", "b"]);
  });

  it("uses Avalonia relative buckets", () => {
    const now = Date.UTC(2026, 5, 17, 12, 0, 0);
    expect(relativeTime(new Date(now - 30_000).toISOString(), now, "zh")).toBe("刚刚");
    expect(relativeTime(new Date(now - 15 * 60_000).toISOString(), now, "zh")).toBe("15 分钟前");
    expect(relativeTime(new Date(now - 2 * 3_600_000).toISOString(), now, "zh")).toBe("2 小时前");
    expect(relativeTime(new Date(now - 8 * 86_400_000).toISOString(), now, "zh")).toBe("1 周前");
    expect(relativeTime(new Date(now - 65 * 86_400_000).toISOString(), now, "zh")).toBe("2 个月前");
  });
});
