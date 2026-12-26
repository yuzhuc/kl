import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import Icon from "../../components/Icon";
import { usePresence } from "../../components/Presence";
import { t } from "../../i18n";
import { contextMenuPoint } from "../../lib/contextMenu";
import type { SessionRow } from "../../lib/model";
import {
  dropPlacement, filterSidebarWorkspaces, isPinnedSession, moveItem, normalizePath, notificationPageSessions, relativeTime,
  sameWorkspace, sessionMatches, splitPinnedAndRecent, ungroupedRecentSessions, workspaceGroupsForSidebar,
  workspaceName, type DropPlacement, type DropRow, type ProjectGroup,
} from "../../domain/sidebar";
import { useAppStore } from "../../state/appStore";
import { focusComposer } from "../app/focusComposer";
import { menuAction } from "../app/actions/chromeActions";
import {
  archiveSession, markSessionUnread, moveSessionWithinWorkspace, moveWorkspace,
  newSession, openSession, openSessionDeleteDialog, openWorkspaceDialog, openWorkspaceRename,
  renameSession, selectWorkspace, setPinnedOrder, togglePin, updateWorkspaceExpanded,
} from "../app/actions/sessionActions";
import FloatingMenu from "./FloatingMenu";
import NotificationMenu from "./NotificationMenu";
import ProjectSectionMenu from "./ProjectSectionMenu";
import SidebarPreview, { type SidebarPreviewState } from "./SidebarPreview";
import SidebarSection from "./SidebarSection";
import WorkspaceActionsMenu from "./WorkspaceActionsMenu";

function notificationGroup(iso: string | undefined, lang: "zh" | "en"): string {
  const date = iso ? new Date(iso) : new Date();
  const today = new Date();
  const startToday = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
  const startDate = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  if (startDate === startToday) return lang === "en" ? "Today" : "今天";
  if (startDate === startToday - 86_400_000) return lang === "en" ? "Yesterday" : "昨天";
  return `${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

type DragMode = "pinned" | "nested" | "workspace";

interface SidebarDrag {
  mode: DragMode;
  id: string;
  workspace: string;
  pointerId: number;
  originY: number;
  active: boolean;
  placement: DropPlacement | null;
}

interface RowMenuState {
  anchor?: HTMLElement | null;
  x?: number;
  y?: number;
  session: SessionRow;
}

interface WorkspaceMenuState {
  anchor?: HTMLElement | null;
  x?: number;
  y?: number;
  workspace: ProjectGroup;
}

export interface SidebarProps {
  renderedWidth: number;
  savedWidth: number;
  open: boolean;
}

export default function Sidebar({ renderedWidth, savedWidth, open }: SidebarProps) {
  const lang = useAppStore((state) => state.lang);
  const mode = useAppStore((state) => state.mode);
  const page = useAppStore((state) => state.page);
  const workspace = useAppStore((state) => state.workspace);
  const workspaces = useAppStore((state) => state.workspaces);
  const sessions = useAppStore((state) => state.sessions);
  const activeSession = useAppStore((state) => state.activeSession);
  const pinnedIds = useAppStore((state) => state.pinnedIds);
  const pinnedSort = useAppStore((state) => state.pinnedSort);
  const sidebarMode = useAppStore((state) => state.sidebarMode);
  const sessionSort = useAppStore((state) => state.sessionSort);
  const projectOpen = useAppStore((state) => state.projectSectionOpen);
  const pinnedOpen = useAppStore((state) => state.pinnedOpen);
  const recentOpen = useAppStore((state) => state.recentOpen);
  const notificationsOpen = useAppStore((state) => state.notificationsOpen);
  const settingsOpen = useAppStore((state) => state.settingsOpen);
  const notificationFilter = useAppStore((state) => state.notificationFilter);
  const paletteOpen = useAppStore((state) => state.paletteOpen);
  const motionOn = useAppStore((state) => state.motionOn);

  const [productOpen, setProductOpen] = useState(false);
  const productPresence = usePresence(productOpen, 100);
  const [moreOpen, setMoreOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [rowMenu, setRowMenu] = useState<RowMenuState | null>(null);
  const [workspaceMenu, setWorkspaceMenu] = useState<WorkspaceMenuState | null>(null);
  const [projectMenuAnchor, setProjectMenuAnchor] = useState<HTMLElement | null>(null);
  const [pinnedMenuAnchor, setPinnedMenuAnchor] = useState<HTMLElement | null>(null);
  const [notificationMenuAnchor, setNotificationMenuAnchor] = useState<HTMLElement | null>(null);
  const [notificationsCleared, setNotificationsCleared] = useState(false);
  const [renameId, setRenameId] = useState<string | null>(null);
  const [renameText, setRenameText] = useState("");
  const [preview, setPreview] = useState<SidebarPreviewState | null>(null);
  const previewPresence = usePresence(Boolean(preview), 120);
  const [dropLine, setDropLine] = useState<{ left: number; top: number; width: number } | null>(null);

  const rootRef = useRef<HTMLElement | null>(null);
  const productButtonRef = useRef<HTMLButtonElement | null>(null);
  const moreButtonRef = useRef<HTMLButtonElement | null>(null);
  const moreOpenTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const moreCloseTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const morePinnedRef = useRef(false);
  const moreHoveredRef = useRef(false);
  const previewShowTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const previewCloseTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const previewPendingRef = useRef<SidebarPreviewState | null>(null);
  const previewCurrentRef = useRef<SidebarPreviewState | null>(null);
  const lastPreviewRef = useRef<SidebarPreviewState | null>(null);
  if (preview) lastPreviewRef.current = preview;
  const renderedPreview = preview ?? lastPreviewRef.current;
  const previewHoveredRef = useRef(false);
  const menuOpenRef = useRef(false);
  const dragRef = useRef<SidebarDrag | null>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);
  const skipClickRef = useRef(false);
  const skipClickTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const T = (zh: string) => t(zh, lang);
  const activeSessions = useMemo(() => sessions.filter((session) => !session.archived), [sessions]);
  const matchingSessions = useMemo(
    () => activeSessions.filter((session) => sessionMatches(session, search)),
    [activeSessions, search],
  );
  const { pinned, recent } = useMemo(
    () => splitPinnedAndRecent(matchingSessions, pinnedIds, pinnedSort, sessionSort),
    [matchingSessions, pinnedIds, pinnedSort, sessionSort],
  );
  const unpinnedSessions = useMemo(
    () => activeSessions.filter((session) => !isPinnedSession(session, pinnedIds)),
    [activeSessions, pinnedIds],
  );
  const allWorkspaceGroups = useMemo(
    () => workspaceGroupsForSidebar(unpinnedSessions, workspaces, sessionSort),
    [unpinnedSessions, workspaces, sessionSort],
  );
  const projectGroups = useMemo(
    () => filterSidebarWorkspaces(allWorkspaceGroups, search),
    [allWorkspaceGroups, search],
  );
  const visibleRecent = useMemo(
    () => sidebarMode === "grouped" ? ungroupedRecentSessions(recent, projectGroups) : recent,
    [projectGroups, recent, sidebarMode],
  );
  const workspaceExpanded = useMemo(
    () => new Map(workspaces.map((item) => [normalizePath(item.path), item.isExpanded !== false])),
    [workspaces],
  );
  const workspacePinned = useMemo(
    () => new Map(workspaces.map((item) => [normalizePath(item.path), item.isPinned === true])),
    [workspaces],
  );
  const workspaceNameById = useMemo(
    () => new Map(workspaces.map((item) => [normalizePath(item.path), item.name || workspaceName(item.path)])),
    [workspaces],
  );
  const workspaceChatCount = (path: string) => activeSessions.filter((session) => sameWorkspace(session.workspace, path)).length;

  menuOpenRef.current = Boolean(
    rowMenu || workspaceMenu || projectMenuAnchor || pinnedMenuAnchor || notificationMenuAnchor || productOpen || moreOpen || renameId,
  );

  const clearMoreTimers = () => {
    if (moreOpenTimer.current) clearTimeout(moreOpenTimer.current);
    if (moreCloseTimer.current) clearTimeout(moreCloseTimer.current);
    moreOpenTimer.current = undefined;
    moreCloseTimer.current = undefined;
  };

  const clearPreviewTimers = () => {
    if (previewShowTimer.current) clearTimeout(previewShowTimer.current);
    if (previewCloseTimer.current) clearTimeout(previewCloseTimer.current);
    previewShowTimer.current = undefined;
    previewCloseTimer.current = undefined;
  };

  const hidePreview = () => {
    clearPreviewTimers();
    previewPendingRef.current = null;
    previewCurrentRef.current = null;
    previewHoveredRef.current = false;
    setPreview(null);
  };

  const showPreview = (next: SidebarPreviewState) => {
    clearPreviewTimers();
    previewPendingRef.current = null;
    previewCurrentRef.current = next;
    setPreview(next);
  };

  const requestPreview = (next: SidebarPreviewState) => {
    if (menuOpenRef.current || dragRef.current?.active) return;
    if (previewCloseTimer.current) clearTimeout(previewCloseTimer.current);
    previewCloseTimer.current = undefined;
    if (previewCurrentRef.current) {
      showPreview(next);
      return;
    }
    if (previewShowTimer.current) clearTimeout(previewShowTimer.current);
    previewPendingRef.current = next;
    previewShowTimer.current = setTimeout(() => {
      previewShowTimer.current = undefined;
      const pending = previewPendingRef.current;
      previewPendingRef.current = null;
      if (pending && !menuOpenRef.current) showPreview(pending);
    }, motionOn ? 200 : 0);
  };

  const leavePreviewRow = () => {
    if (previewShowTimer.current) clearTimeout(previewShowTimer.current);
    previewShowTimer.current = undefined;
    previewPendingRef.current = null;
    if (!previewCurrentRef.current) return;
    if (previewCloseTimer.current) clearTimeout(previewCloseTimer.current);
    previewCloseTimer.current = setTimeout(() => {
      previewCloseTimer.current = undefined;
      if (previewHoveredRef.current) return;
      previewCurrentRef.current = null;
      setPreview(null);
    }, motionOn ? 140 : 0);
  };

  const closeMore = () => {
    clearMoreTimers();
    morePinnedRef.current = false;
    moreHoveredRef.current = false;
    setMoreOpen(false);
  };

  const scheduleMoreClose = () => {
    if (moreCloseTimer.current) clearTimeout(moreCloseTimer.current);
    moreCloseTimer.current = setTimeout(() => {
      moreCloseTimer.current = undefined;
      if (!morePinnedRef.current && !moreHoveredRef.current) setMoreOpen(false);
    }, 180);
  };

  const closeTransientMenus = () => {
    setRowMenu(null);
    setWorkspaceMenu(null);
    setProjectMenuAnchor(null);
    setPinnedMenuAnchor(null);
    setNotificationMenuAnchor(null);
    setProductOpen(false);
  };

  const closeAllMenus = () => {
    closeTransientMenus();
    closeMore();
    hidePreview();
  };


  const consumeDragClick = (): boolean => {
    if (!skipClickRef.current) return false;
    skipClickRef.current = false;
    if (skipClickTimer.current) clearTimeout(skipClickTimer.current);
    return true;
  };

  useEffect(() => {
    const input = searchOpen ? document.getElementById("sidebar-search-input") as HTMLInputElement | null : null;
    if (!input) return;
    input.focus();
    input.select();
  }, [searchOpen]);

  useEffect(() => {
    const onBlur = () => {
      closeAllMenus();
      setDropLine(null);
    };
    window.addEventListener("blur", onBlur);
    return () => window.removeEventListener("blur", onBlur);
  }, []);

  useEffect(() => {
    const focusSearch = () => {
      useAppStore.getState().patch({ sidebarOpen: true, notificationsOpen: false });
      closeAllMenus();
      setSearchOpen(true);
    };
    globalThis.addEventListener("kl-focus-session-search", focusSearch);
    return () => globalThis.removeEventListener("kl-focus-session-search", focusSearch);
  }, []);

  useEffect(() => {
    const onPointerDown = (event: MouseEvent) => {
      if (!(event.target as HTMLElement).closest(".product-wrap")) setProductOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, []);

  useEffect(() => {
    if (!productOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      setProductOpen(false);
      productButtonRef.current?.focus();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [productOpen]);

  useEffect(() => {
    closeAllMenus();
  }, [page, settingsOpen]);

  useEffect(() => {
    if (open) return;
    closeAllMenus();
  }, [open]);

  useEffect(() => () => {
    clearMoreTimers();
    clearPreviewTimers();
    dragCleanupRef.current?.();
    if (skipClickTimer.current) clearTimeout(skipClickTimer.current);
    document.body.classList.remove("sidebar-dragging");
  }, []);
  const goPage = (next: "library" | "review" | "plugins" | "projects" | "automation") => {
    closeAllMenus();
    useAppStore.getState().patch({ page: next, settingsOpen: false, notificationsOpen: false });
  };

  const openSessionRow = (session: SessionRow) => {
    if (consumeDragClick()) return;
    closeAllMenus();
    if (page === "chat" && activeSession === session.id) {
      focusComposer();
      return;
    }
    useAppStore.getState().patch({ page: "chat", settingsOpen: false, notificationsOpen: false });
    void openSession(session);
  };

  const chooseWorkspace = (group: ProjectGroup, expanded: boolean) => {
    if (consumeDragClick()) return;
    closeAllMenus();
    useAppStore.getState().patch({ page: "chat", settingsOpen: false, notificationsOpen: false });
    if (sameWorkspace(group.workspace, workspace)) updateWorkspaceExpanded(group.workspace, !expanded);
    else void selectWorkspace(group.workspace);
  };

  const requestSessionPreview = (session: SessionRow, row: HTMLElement) => {
    if (renameId === session.id) return;
    requestPreview({
      kind: "session",
      row,
      session,
      workspaceLabel: workspaceNameById.get(normalizePath(session.workspace)) ?? workspaceName(session.workspace),
    });
  };

  const requestWorkspacePreview = (group: ProjectGroup, row: HTMLElement) => {
    requestPreview({
      kind: "workspace",
      row,
      workspace: group,
      chatCount: workspaceChatCount(group.workspace),
      pinned: workspacePinned.get(normalizePath(group.workspace)) === true,
    });
  };

  const dragRows = (drag: SidebarDrag): HTMLElement[] => {
    if (drag.mode === "workspace") {
      return Array.from(document.querySelectorAll<HTMLElement>('.ws-row[data-drag-kind="workspace"]'));
    }
    const rows = Array.from(document.querySelectorAll<HTMLElement>(`.sess-row[data-drag-kind="${drag.mode}"]`));
    if (drag.mode !== "nested") return rows;
    const key = normalizePath(drag.workspace);
    return rows.filter((row) => row.dataset.dragWorkspace === key);
  };

  const measureDragRows = (rows: HTMLElement[]): DropRow[] => rows.map((row) => {
    const rect = row.getBoundingClientRect();
    return { top: rect.top, bottom: rect.bottom, left: rect.left, width: rect.width };
  }).filter((row) => row.bottom > row.top);

  const endDrag = () => {
    dragCleanupRef.current?.();
    dragCleanupRef.current = null;
    dragRef.current = null;
    setDropLine(null);
    document.body.classList.remove("sidebar-dragging");
  };

  const beginDrag = (
    event: ReactPointerEvent<HTMLDivElement>,
    dragMode: DragMode,
    id: string,
    dragWorkspace = "",
  ) => {
    if (event.button !== 0 || search.trim()) return;
    const target = event.target as HTMLElement;
    if (target.closest("input,textarea,select,[role='menu'],.menu-pop,.sess-actions,.ws-actions")) return;
    if (dragCleanupRef.current) endDrag();
    closeAllMenus();
    const session: SidebarDrag = {
      mode: dragMode,
      id,
      workspace: dragWorkspace,
      pointerId: event.pointerId,
      originY: event.clientY,
      active: false,
      placement: null,
    };
    dragRef.current = session;

    const onMove = (move: PointerEvent) => {
      if (move.pointerId !== session.pointerId) return;
      if (!session.active) {
        if (Math.abs(move.clientY - session.originY) <= 6) return;
        session.active = true;
        skipClickRef.current = true;
        hidePreview();
        document.body.classList.add("sidebar-dragging");
      }
      move.preventDefault();
      const rows = dragRows(session);
      const draggedIndex = rows.findIndex((row) => row.dataset.dragId === id);
      session.placement = dropPlacement(measureDragRows(rows), move.clientY, draggedIndex);
      setDropLine(session.placement
        ? { left: session.placement.left, top: session.placement.top, width: session.placement.width }
        : null);
    };

    const onFinish = (finish: PointerEvent) => {
      if (finish.pointerId !== session.pointerId) return;
      const placement = session.placement;
      const active = session.active;
      endDrag();
      if (!active) return;
      if (skipClickTimer.current) clearTimeout(skipClickTimer.current);
      skipClickTimer.current = setTimeout(() => { skipClickRef.current = false; }, 220);
      if (!placement) return;
      if (session.mode === "pinned") {
        const ids = pinned.map((item) => item.id);
        const from = ids.indexOf(session.id);
        if (from >= 0) setPinnedOrder(moveItem(ids, from, placement.index));
      } else if (session.mode === "nested") {
        moveSessionWithinWorkspace(session.id, session.workspace, placement.index);
      } else {
        moveWorkspace(session.workspace, placement.index);
      }
    };

    const cleanup = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onFinish);
      window.removeEventListener("pointercancel", onFinish);
    };
    dragCleanupRef.current = cleanup;
    window.addEventListener("pointermove", onMove, { passive: false });
    window.addEventListener("pointerup", onFinish);
    window.addEventListener("pointercancel", onFinish);
  };

  const renameTarget = (session: SessionRow) => {
    closeAllMenus();
    setRenameId(session.id);
    setRenameText(session.title);
  };

  const finishRename = async (session: SessionRow) => {
    const ok = await renameSession(session, renameText);
    if (ok) setRenameId(null);
  };

  const sessionRow = (session: SessionRow, nested = false) => {
    const active = page === "chat" && activeSession === session.id;
    const pinnedSession = isPinnedSession(session, pinnedIds);
    const editing = renameId === session.id;
    const menuOpen = rowMenu?.session.id === session.id;
    const dragMode: DragMode | null = nested
      ? (!pinnedSession ? "nested" : null)
      : (pinnedSession && pinnedSort === "manual" ? "pinned" : null);
    return (
      <div
        key={session.id}
        className={"sess-row" + (active ? " active" : "") + (nested ? " nested" : "") + (editing ? " editing" : "")}
        data-drag-kind={dragMode ?? undefined}
        data-drag-id={session.id}
        data-drag-workspace={nested ? normalizePath(session.workspace) : undefined}
        onPointerDown={dragMode && !editing ? (event) => beginDrag(event, dragMode, session.id, session.workspace) : undefined}
        onPointerEnter={(event) => requestSessionPreview(session, event.currentTarget)}
        onPointerLeave={leavePreviewRow}
        onContextMenu={(event) => {
          if (editing) return;
          event.preventDefault();
          hidePreview();
          closeTransientMenus();
          setRowMenu({ ...contextMenuPoint(event, event.currentTarget), session });
        }}
      >
        {editing ? (
          <>
            <input
              className="text-input sess-rename-input"
              autoFocus
              value={renameText}
              aria-label={T("重命名会话")}
              onFocus={(event) => event.currentTarget.select()}
              onChange={(event) => setRenameText(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void finishRename(session);
                } else if (event.key === "Escape") {
                  event.preventDefault();
                  setRenameId(null);
                }
              }}
            />
            <button
              className="icon-btn row-action"
              title={T("保存")}
              aria-label={T("保存")}
              onClick={() => void finishRename(session)}
            ><Icon name="check" size={12} /></button>
          </>
        ) : (
          <>
            <button
              className="sess-main"
              title={session.workspace || session.title}
              onClick={() => openSessionRow(session)}
            >
              {session.unread && <span className="unread-dot" aria-label={T("未读")} />}
              <span className="t">{session.title}</span>
            </button>
            <span className="sess-actions">
              <button
                className={"icon-btn row-action" + (pinnedSession ? " pinned" : "")}
                title={pinnedSession ? T("已置顶") : T("置顶聊天")}
                aria-label={pinnedSession ? T("已置顶") : T("置顶聊天")}
                onClick={() => togglePin(session.id)}
              ><Icon name="pin" size={11} /></button>
              <button
                className="icon-btn row-action"
                title={T("归档聊天")}
                aria-label={T("归档聊天")}
                onClick={() => { closeAllMenus(); void archiveSession(session, true); }}
              ><Icon name="archive" size={11} /></button>
              <button
                className="icon-btn row-action"
                title={T("更多")}
                aria-label={T("更多")}
                onClick={(event) => {
                  const anchor = event.currentTarget;
                  closeTransientMenus();
                  hidePreview();
                  if (!menuOpen) setRowMenu({ anchor, session });
                }}
              ><Icon name="dots" size={12} /></button>
            </span>
          </>
        )}
      </div>
    );
  };

  const sectionHead = (
    label: string,
    expanded: boolean,
    onToggle: () => void,
    actions: ReactNode,
    kind: "pinned" | "project" | "recent" = "pinned",
    alwaysChevron = false,
  ) => (
    <div className={"section-head-row " + kind}>
      <button className="section-head" onClick={onToggle}>
        <span>{label}</span>
        <span className={"section-chev" + (expanded ? "" : " collapsed") + (alwaysChevron ? " always" : "")}>
          <Icon name="chevD" size={10} />
        </span>
      </button>
      {actions && <span className="section-actions">{actions}</span>}
    </div>
  );

  const openProjectMenu = (anchor: HTMLElement) => {
    hidePreview();
    closeTransientMenus();
    if (projectMenuAnchor === anchor) return;
    setProjectMenuAnchor(anchor);
  };

  const openPinnedMenu = (anchor: HTMLElement) => {
    hidePreview();
    closeTransientMenus();
    if (pinnedMenuAnchor === anchor) return;
    setPinnedMenuAnchor(anchor);
  };

  const openWorkspaceMenu = (anchor: HTMLElement, group: ProjectGroup) => {
    hidePreview();
    closeTransientMenus();
    if (workspaceMenu?.anchor === anchor) return;
    setWorkspaceMenu({ anchor, workspace: group });
  };
  const notificationSessions = useMemo(
    () => notificationPageSessions(activeSessions, pinnedIds, notificationFilter),
    [activeSessions, notificationFilter, pinnedIds],
  );
  const displayedNotificationSessions = notificationsCleared ? [] : notificationSessions;
  const markAllNotificationsRead = () => {
    setNotificationsCleared(true);
    setNotificationMenuAnchor(null);
  };
  const archiveVisibleNotifications = () => {
    setNotificationMenuAnchor(null);
    for (const session of displayedNotificationSessions) void archiveSession(session, true);
  };

  // Keep the layout fixed while the panel clips; the 1px right border sits outside it.
  const innerWidth = Math.max(savedWidth, 238) - 1;

  return (
    <>
      <aside
        ref={rootRef}
        className={"sidebar" + (open ? "" : " closed")}
        style={{
          width: renderedWidth,
          flexBasis: renderedWidth,
          borderRightWidth: renderedWidth > 0.5 ? 1 : 0,
        }}
        aria-hidden={!open}
      >
        <div className="sidebar-inner" style={{ width: innerWidth }}>
          <div className="sb-top">
            <div className="product-wrap">
              <button ref={productButtonRef} className="product-btn" title={T("切换 Chat / Work")} aria-label={T("切换 Chat / Work")} aria-expanded={productOpen} onClick={() => { const next = !productOpen; closeTransientMenus(); setProductOpen(next); }}>
                <span>{mode === "chat" ? "Chat" : "Work"}</span><Icon name="chevD" size={10} />
              </button>
              {(productOpen || productPresence.mounted) && (
                <div className={"menu-pop product-menu" + (productPresence.closing ? " closing" : "")}>
                  <button className="menu-item mode-menu-item" onClick={() => { useAppStore.getState().setMode("chat"); setProductOpen(false); productButtonRef.current?.focus(); }}>
                    <span className="mode-menu-copy"><span className="mode-menu-title">Chat</span><span className="mode-menu-sub">{T("创建、学习和探索")}</span></span>
                    {mode === "chat" && <span className="sc"><Icon name="check" size={14} /></span>}
                  </button>
                  <button className="menu-item mode-menu-item" onClick={() => { useAppStore.getState().setMode("work"); setProductOpen(false); productButtonRef.current?.focus(); }}>
                    <span className="mode-menu-copy"><span className="mode-menu-title">Work</span><span className="mode-menu-sub">{T("构建、调试和发布")}</span></span>
                    {mode === "work" && <span className="sc"><Icon name="check" size={14} /></span>}
                  </button>
                </div>
              )}
            </div>
            <div className="sb-icons">
              <button
                className={"icon-btn" + (notificationsOpen ? " active" : "")}
                title={T("通知")}
                aria-label={T("通知")}
                onClick={() => {
                  const next = !notificationsOpen;
                  closeAllMenus();
                  useAppStore.getState().patch({ notificationsOpen: next });
                  if (next) { setSearchOpen(false); setNotificationsCleared(false); }
                }}
              ><Icon name="bell" size={12} /></button>
              <button
                className={"icon-btn" + (paletteOpen ? " active" : "")}
                title={T("搜索")}
                aria-label={T("搜索")}
                onClick={() => {
                  closeAllMenus();
                  useAppStore.getState().patch({ paletteOpen: true, notificationsOpen: false });
                }}
              ><Icon name="search" size={12} /></button>
            </div>
          </div>

          {searchOpen && (
            <div className="sb-search">
              <Icon name="search" size={13} />
              <input
                id="sidebar-search-input"
                value={search}
                placeholder={T("搜索会话")}
                onChange={(event) => setSearch(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key !== "Escape") return;
                  event.preventDefault();
                  if (search) setSearch("");
                  else setSearchOpen(false);
                }}
              />
              <button
                className="icon-btn"
                style={{ width: 22, height: 22 }}
                onClick={() => { setSearch(""); setSearchOpen(false); }}
              ><Icon name="x" size={10} /></button>
            </div>
          )}

          {!notificationsOpen && <div className="sb-nav">
            <button className="nav-row" onClick={() => { closeAllMenus(); void newSession(false); }}>
              <span className="ic"><Icon name="compose" size={12} /></span><span>{T("新聊天")}</span>
            </button>
            <button className={"nav-row" + (page === "library" ? " active" : "")} onClick={() => goPage("library")}>
              <span className="ic"><Icon name="library" size={14} /></span><span>{T("资料库")}</span>
            </button>
            <button className={"nav-row" + (page === "review" ? " active" : "")} onClick={() => goPage("review")}>
              <span className="ic"><Icon name="review" size={14} /></span><span>{T("代码审查")}</span>
            </button>
            <button className={"nav-row" + (page === "plugins" ? " active" : "")} onClick={() => goPage("plugins")}>
              <span className="ic"><Icon name="plugin" size={14} /></span><span>{T("插件")}</span>
            </button>
            <button
              ref={moreButtonRef}
              className={"nav-row" + ((page === "projects" || page === "automation") ? " active" : "") + (moreOpen ? " open" : "")}
              onPointerEnter={() => {
                moreHoveredRef.current = true;
                if (moreCloseTimer.current) clearTimeout(moreCloseTimer.current);
                if (!moreOpen && !morePinnedRef.current) {
                  if (moreOpenTimer.current) clearTimeout(moreOpenTimer.current);
                  moreOpenTimer.current = setTimeout(() => {
                    moreOpenTimer.current = undefined;
                    if (moreHoveredRef.current) setMoreOpen(true);
                  }, 400);
                }
              }}
              onPointerLeave={() => {
                moreHoveredRef.current = false;
                if (moreOpenTimer.current) clearTimeout(moreOpenTimer.current);
                moreOpenTimer.current = undefined;
                if (!morePinnedRef.current) scheduleMoreClose();
              }}
              onClick={() => {
                if (moreOpenTimer.current) clearTimeout(moreOpenTimer.current);
                moreOpenTimer.current = undefined;
                if (moreOpen && morePinnedRef.current) {
                  closeMore();
                  return;
                }
                morePinnedRef.current = true;
                setMoreOpen(true);
              }}
            >
              <span className="ic"><Icon name="dots" size={14} /></span><span>{T("更多")}</span>
            </button>
          </div>}

          {notificationsOpen ? (
            <div className="sb-notifications" onWheel={hidePreview}>
              <div className="sb-notif-head">
                <span className="sb-notif-title">{T("优先级")}</span>
                <button
                  className="row-action"
                  title={T("显示")}
                  aria-label={T("显示")}
                  aria-haspopup="menu"
                  onClick={(event) => {
                    const anchor = event.currentTarget;
                    setNotificationMenuAnchor(notificationMenuAnchor === anchor ? null : anchor);
                  }}
                ><Icon name="dots" size={11} /></button>
              </div>
              <div className="sb-notif-note">{T("部分未读聊天暂时不可用")}</div>
              <div className="sb-notif-list">
                {displayedNotificationSessions.map((session, index) => {
                  const group = notificationGroup(session.updatedAt || session.createdAt, lang);
                  const previous = index === 0
                    ? ""
                    : notificationGroup(
                      displayedNotificationSessions[index - 1].updatedAt || displayedNotificationSessions[index - 1].createdAt,
                      lang,
                    );
                  return (
                    <div key={session.id}>
                      {group !== previous && <div className="notif-group">{group}</div>}
                      <button
                        className="notif-session"
                        onClick={() => {
                          useAppStore.getState().patch({ notificationsOpen: false });
                          closeAllMenus();
                          void openSession(session);
                        }}
                      >
                        <span className="grow">
                          <span className="notif-title-row">
                            <span className="ttl">{session.title}</span>
                            <span className="ws">{workspaceName(session.workspace)}</span>
                          </span>
                          {session.preview && <span className="sub">{session.preview}</span>}
                        </span>
                      </button>
                    </div>
                  );
                })}
                {displayedNotificationSessions.length === 0 && (
                  <div className="sb-empty">{T("暂无通知")}</div>
                )}
              </div>
            </div>
          ) : (
            <div className="sb-scroll" onWheel={hidePreview}>
              {sectionHead(
                T("置顶"),
                pinnedOpen && pinned.length > 0,
                () => useAppStore.getState().patch({ pinnedOpen: !pinnedOpen }),
                <button
                  className="icon-btn row-action"
                  title={T("更多")}
                  aria-label={T("更多")}
                  onClick={(event) => openPinnedMenu(event.currentTarget)}
                ><Icon name="queue" size={12} /></button>,
                "pinned",
              )}
              <SidebarSection open={pinnedOpen && pinned.length > 0} motion={motionOn}>
                {pinned.map((session) => sessionRow(session))}
              </SidebarSection>

              {sidebarMode === "grouped" && (
                <>
                  {sectionHead(
                    T("项目"),
                    projectOpen,
                    () => useAppStore.getState().patch({ projectSectionOpen: !projectOpen }),
                    <>
                      <button
                        className="icon-btn row-action"
                        title={T("更多")}
                        aria-label={T("更多")}
                        onClick={(event) => openProjectMenu(event.currentTarget)}
                      ><Icon name="queue" size={12} /></button>
                      <button
                        className="icon-btn row-action"
                        title={T("打开文件夹")}
                        aria-label={T("打开文件夹")}
                        onClick={() => { closeAllMenus(); void openWorkspaceDialog(); }}
                      ><Icon name="plus" size={11} /></button>
                    </>,
                    "project",
                  )}
                  <SidebarSection open={projectOpen} motion={motionOn}>
                    <div className="sb-list">
                      {projectGroups.map((group) => {
                        const expanded = workspaceExpanded.get(normalizePath(group.workspace)) !== false;
                        return (
                          <div key={group.workspace}>
                            <div
                              className={"ws-row" + (sameWorkspace(group.workspace, workspace) ? " active" : "")}
                              data-drag-kind="workspace"
                              data-drag-id={normalizePath(group.workspace)}
                              onPointerDown={(event) => beginDrag(event, "workspace", normalizePath(group.workspace), group.workspace)}
                              onPointerEnter={(event) => requestWorkspacePreview(group, event.currentTarget)}
                              onPointerLeave={leavePreviewRow}
                              onContextMenu={(event) => {
                                event.preventDefault();
                                hidePreview();
                                closeTransientMenus();
                                setWorkspaceMenu({ ...contextMenuPoint(event, event.currentTarget), workspace: group });
                              }}
                            >
                              <button
                                className="ws-main"
                                title={group.workspace}
                                onClick={() => chooseWorkspace(group, expanded)}
                              >
                                <Icon name="workspaceFolder" size={14} />
                                <span className="ws-name">{group.name}</span>
                              </button>
                              <span className="ws-actions">
                                <button
                                  className="icon-btn row-action"
                                  title={T("更多")}
                                  aria-label={T("更多")}
                                  onClick={(event) => openWorkspaceMenu(event.currentTarget, group)}
                                ><Icon name="dots" size={12} /></button>
                                <button
                                  className="icon-btn row-action"
                                  title={T("编辑项目")}
                                  aria-label={T("编辑项目")}
                                  onClick={() => { closeAllMenus(); openWorkspaceRename(group.workspace); }}
                                ><Icon name="squarePen" size={12} /></button>
                              </span>
                            </div>
                            {expanded && (
                              <div className="ws-sessions">
                                {group.sessions.length === 0
                                  ? <div className="sb-empty">{T("暂无聊天")}</div>
                                  : group.sessions.map((session) => sessionRow(session, true))}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </SidebarSection>
                </>
              )}

              {sectionHead(
                T("最近"),
                recentOpen,
                () => useAppStore.getState().patch({ recentOpen: !recentOpen }),
                <>
                  <button
                    className="icon-btn row-action"
                    title={T("更多")}
                    aria-label={T("更多")}
                    onClick={(event) => openProjectMenu(event.currentTarget)}
                  ><Icon name="queue" size={12} /></button>
                  <button
                    className="icon-btn row-action"
                    title={T("新聊天")}
                    aria-label={T("新聊天")}
                    onClick={() => { closeAllMenus(); void newSession(false); }}
                  ><Icon name="compose" size={12} /></button>
                </>,
                "recent",
                true,
              )}
              <SidebarSection open={recentOpen} motion={motionOn}>
                {visibleRecent.length === 0
                  ? <div className="sb-empty">{search ? T("没有匹配的会话") : T("暂无会话")}</div>
                  : <div className="sb-list">{visibleRecent.map((session) => sessionRow(session))}</div>}
              </SidebarSection>
            </div>
          )}
          <div className="sb-footer">
            <button
              className="sb-footer-settings"
              title={T("设置")}
              aria-label={T("设置")}
              onClick={() => { closeAllMenus(); useAppStore.getState().openSettings(); }}
            >
              <span className="ic"><Icon name="gear" size={14} /></span>
              <span>{T("设置")}</span>
            </button>
            <button
              className="sb-footer-update"
              title={T("检查更新...")}
              aria-label={T("检查更新...")}
              onClick={() => { closeAllMenus(); void menuAction("help-updates"); }}
            >
              <Icon name="download" size={14} />
            </button>
          </div>
        </div>
      </aside>

      <NotificationMenu
        open={Boolean(notificationMenuAnchor)}
        anchor={notificationMenuAnchor}
        filter={notificationFilter}
        onFilter={(filter) => {
          useAppStore.getState().patch({ notificationFilter: filter });
          setNotificationsCleared(false);
          setNotificationMenuAnchor(null);
        }}
        onMarkAllRead={markAllNotificationsRead}
        onArchive={archiveVisibleNotifications}
        onClose={() => setNotificationMenuAnchor(null)}
      />

      <FloatingMenu
        open={Boolean(rowMenu)}
        anchor={rowMenu?.anchor ?? null}
        at={rowMenu && typeof rowMenu.x === "number" && typeof rowMenu.y === "number"
          ? { x: rowMenu.x, y: rowMenu.y }
          : null}
        onClose={() => setRowMenu(null)}
        className="ctx-menu row-menu-pop"
      >
        {rowMenu && (
          <>
            <button
              className="menu-item"
              role="menuitem"
              onClick={() => { const id = rowMenu.session.id; closeAllMenus(); markSessionUnread(id, true); }}
            >{T("标记为未读")}</button>
            <button className="menu-item" role="menuitem" onClick={() => renameTarget(rowMenu.session)}>{T("重命名")}</button>
            <button
              className="menu-item danger"
              role="menuitem"
              onClick={() => { const session = rowMenu.session; closeAllMenus(); openSessionDeleteDialog(session); }}
            >{T("删除")}</button>
          </>
        )}
      </FloatingMenu>

      <WorkspaceActionsMenu
        open={Boolean(workspaceMenu)}
        anchor={workspaceMenu?.anchor ?? null}
        at={workspaceMenu && typeof workspaceMenu.x === "number" && typeof workspaceMenu.y === "number"
          ? { x: workspaceMenu.x, y: workspaceMenu.y }
          : null}
        workspace={workspaceMenu?.workspace ?? null}
        chatCount={workspaceMenu ? workspaceChatCount(workspaceMenu.workspace.workspace) : 0}
        pinned={workspaceMenu ? workspacePinned.get(normalizePath(workspaceMenu.workspace.workspace)) === true : false}
        onClose={() => setWorkspaceMenu(null)}
      />

      <ProjectSectionMenu
        open={Boolean(projectMenuAnchor)}
        anchor={projectMenuAnchor}
        onClose={() => setProjectMenuAnchor(null)}
      />

      <FloatingMenu
        open={Boolean(pinnedMenuAnchor)}
        anchor={pinnedMenuAnchor}
        onClose={() => setPinnedMenuAnchor(null)}
        presenceMs={100}
        className="pinned-menu-pop"
      >
        <button
          className={"menu-item" + (pinnedSort === "recent" ? " active" : "")}
          role="menuitem"
          onClick={() => { useAppStore.getState().setPinnedSort("recent"); setPinnedMenuAnchor(null); }}
        >
          <Icon name="clock" size={14} /><span>{T("最近更新")}</span>
          {pinnedSort === "recent" && <span className="sc"><Icon name="check" size={14} /></span>}
        </button>
        <button
          className={"menu-item" + (pinnedSort === "manual" ? " active" : "")}
          role="menuitem"
          onClick={() => { useAppStore.getState().setPinnedSort("manual"); setPinnedMenuAnchor(null); }}
        >
          <Icon name="sliders" size={14} /><span>{T("手动排序")}</span>
          {pinnedSort === "manual" && <span className="sc"><Icon name="check" size={14} /></span>}
        </button>
      </FloatingMenu>

      <FloatingMenu
        open={moreOpen}
        anchor={moreButtonRef.current}
        onClose={closeMore}
        presenceMs={100}
        className="sidebar-more-menu"
        onMouseEnter={() => {
          moreHoveredRef.current = true;
          if (moreCloseTimer.current) clearTimeout(moreCloseTimer.current);
        }}
        onMouseLeave={() => {
          moreHoveredRef.current = false;
          scheduleMoreClose();
        }}
      >
        <button className="menu-item" role="menuitem" onClick={() => { closeMore(); goPage("automation"); }}>
          <Icon name="clock" size={14} /><span>{T("定时任务")}</span>
        </button>
        <button className="menu-item" role="menuitem" onClick={() => { closeMore(); goPage("projects"); }}>
          <Icon name="folder" size={14} /><span>{T("项目")}</span>
        </button>
        <div className="menu-sep" />
        <button className="menu-item" role="menuitem" onClick={() => { useAppStore.getState().setSidebarMode("grouped"); closeMore(); }}>
          <Icon name="folder" size={14} /><span>{T("分项目显示")}</span>
          {sidebarMode === "grouped" && <span className="sc"><Icon name="check" size={14} /></span>}
        </button>
        <button className="menu-item" role="menuitem" onClick={() => { useAppStore.getState().setSidebarMode("merged"); closeMore(); }}>
          <Icon name="queue" size={14} /><span>{T("合并显示")}</span>
          {sidebarMode === "merged" && <span className="sc"><Icon name="check" size={14} /></span>}
        </button>
        <div className="menu-sep" />
        <button className="menu-item" role="menuitem" onClick={() => { useAppStore.getState().setSessionSort("updated"); closeMore(); }}>
          <Icon name="clock" size={14} /><span>{T("最近更新")}</span>
          {sessionSort === "updated" && <span className="sc"><Icon name="check" size={14} /></span>}
        </button>
        <button className="menu-item" role="menuitem" onClick={() => { useAppStore.getState().setSessionSort("created"); closeMore(); }}>
          <Icon name="clock" size={14} /><span>{T("创建时间")}</span>
          {sessionSort === "created" && <span className="sc"><Icon name="check" size={14} /></span>}
        </button>
      </FloatingMenu>
      {previewPresence.mounted && renderedPreview && (
        <SidebarPreview
          key={renderedPreview.kind}
          preview={renderedPreview}
          lang={lang}
          closing={previewPresence.closing}
          onEnter={() => {
            previewHoveredRef.current = true;
            if (previewCloseTimer.current) clearTimeout(previewCloseTimer.current);
            previewCloseTimer.current = undefined;
          }}
          onLeave={() => {
            previewHoveredRef.current = false;
            leavePreviewRow();
          }}
          onEditWorkspace={(path) => {
            hidePreview();
            openWorkspaceRename(path);
          }}
        />
      )}

      {dropLine && createPortal(
        <div
          className="sidebar-drop-line"
          style={{ left: dropLine.left, top: dropLine.top, width: dropLine.width }}
          aria-hidden
        />,
        document.body,
      )}
    </>
  );
}
