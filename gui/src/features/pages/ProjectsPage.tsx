import { useMemo, useState } from "react";
import Icon from "../../components/Icon";
import SearchField from "../../components/SearchField";
import {
  normalizePath, projectGroupsForPage, relativeTime, sameWorkspace, visibleProjectSessions,
  type ProjectPageGroup,
} from "../../domain/sidebar";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import {
  openCreateProjectDialog, openSession, openWorkspaceRename, toggleWorkspacePinned,
} from "../app/actions/sessionActions";
import WorkspaceActionsMenu from "../shell/WorkspaceActionsMenu";

interface ProjectMenuState {
  anchor: HTMLElement;
  group: ProjectPageGroup;
}

export default function ProjectsPage() {
  const lang = useAppStore((state) => state.lang);
  const workspace = useAppStore((state) => state.workspace);
  const workspaces = useAppStore((state) => state.workspaces);
  const sessions = useAppStore((state) => state.sessions);
  const sessionSort = useAppStore((state) => state.sessionSort);
  const [query, setQuery] = useState("");
  const [ascending, setAscending] = useState(false);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [showAll, setShowAll] = useState<Set<string>>(() => new Set());
  const [menu, setMenu] = useState<ProjectMenuState | null>(null);
  const T = (zh: string) => t(zh, lang);

  const rows = useMemo(
    () => projectGroupsForPage(sessions, workspaces, query, ascending, sessionSort),
    [sessions, workspaces, query, ascending, sessionSort],
  );
  const pinnedByPath = useMemo(
    () => new Map(workspaces.map((item) => [normalizePath(item.path), item.isPinned === true])),
    [workspaces],
  );

  const toggleExpanded = (path: string) => {
    const key = normalizePath(path);
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const showAllFor = (path: string) => {
    const key = normalizePath(path);
    setShowAll((current) => new Set(current).add(key));
  };

  const openProjectMenu = (anchor: HTMLElement, group: ProjectPageGroup) => {
    setMenu((current) => current?.anchor === anchor ? null : { anchor, group });
  };

  return (
    <div className="page projects-page">
      <div className="projects-header">
        <h1 className="page-title">{T("项目")}</h1>
        <div className="projects-tools">
          <SearchField
            className="project-search"
            value={query}
            onChange={setQuery}
            placeholder={T("搜索项目")}
            clearLabel={T("清除")}
          />
          <button className="save-light pill project-create-btn" onClick={openCreateProjectDialog}>
            <Icon name="plus" size={12} />{T("创建")}
          </button>
        </div>
      </div>

      <div className="projects-list-head">
        <span>{T("名称")}</span>
        <button
          className="projects-sort-btn"
          title={T("更新时间")}
          aria-label={T("更新时间")}
          onClick={() => setAscending((value) => !value)}
        >
          <span>{T("更新时间")}</span>
          <Icon name={ascending ? "arrowUp" : "arrowDown"} size={10} />
        </button>
      </div>

      <div className="page-scroll projects-scroll">
        <div className="projects-list">
          {rows.length === 0 && (
            <div className="projects-empty">{query ? T("没有匹配的项目") : T("暂无项目")}</div>
          )}
          {rows.map((group) => {
            const key = normalizePath(group.workspace);
            const open = expanded.has(key);
            const all = showAll.has(key);
            const active = sameWorkspace(group.workspace, workspace);
            const pinned = pinnedByPath.get(key) === true;
            const visibleSessions = visibleProjectSessions(group, all);
            const hasMore = group.sessions.length > visibleSessions.length;
            const updatedAt = group.updatedAt
              ? new Date(group.updatedAt).toISOString()
              : new Date().toISOString();
            const updatedLabel = relativeTime(updatedAt, Date.now(), lang);
            return (
              <section key={group.workspace} className={"project-row-card" + (active ? " active" : "")}>
                <div className="project-row-main">
                  <button
                    className="project-row-toggle"
                    onClick={() => toggleExpanded(group.workspace)}
                    aria-expanded={open}
                  >
                    <span className="project-row-folder"><Icon name="folder" size={15} /></span>
                    <span className="project-row-name" title={group.name}>{group.name}</span>
                    <span className={"project-row-chevron" + (open ? " expanded" : "")}>
                      <Icon name={open ? "chevD" : "chevR"} size={11} />
                    </span>
                    <span className="project-row-time">{updatedLabel}</span>
                  </button>
                  <div className="project-row-actions">
                    <button
                      className="icon-btn row-action"
                      title={T("更多")}
                      aria-label={T("更多")}
                      onClick={(event) => openProjectMenu(event.currentTarget, group)}
                    ><Icon name="dots" size={12} /></button>
                    <button
                      className={"icon-btn row-action" + (pinned ? " pinned" : "")}
                      title={pinned ? T("已置顶") : T("置顶")}
                      aria-label={pinned ? T("已置顶") : T("置顶")}
                      onClick={() => toggleWorkspacePinned(group.workspace)}
                    ><Icon name="pin" size={12} /></button>
                    <button
                      className="icon-btn row-action"
                      title={T("重命名项目")}
                      aria-label={T("重命名项目")}
                      onClick={() => openWorkspaceRename(group.workspace)}
                    ><Icon name="compose" size={12} /></button>
                  </div>
                </div>

                {open && (
                  <div className="project-session-list">
                    {visibleSessions.map((session) => (
                      <button
                        key={session.id}
                        className="project-session-row"
                        onClick={() => void openSession(session)}
                      >
                        <span className="project-session-title">
                          {session.unread && <span className="unread-dot" />}
                          <span>{session.title}</span>
                        </span>
                        <span className="project-session-time">
                          {relativeTime(session.updatedAt || session.createdAt, Date.now(), lang)}
                        </span>
                      </button>
                    ))}
                    {hasMore && (
                      <button className="project-show-all" onClick={() => showAllFor(group.workspace)}>
                        {T("展开显示")}
                      </button>
                    )}
                  </div>
                )}
                <div className="project-row-sep" />
              </section>
            );
          })}
        </div>
      </div>

      <WorkspaceActionsMenu
        open={Boolean(menu)}
        anchor={menu?.anchor ?? null}
        workspace={menu?.group ?? null}
        chatCount={menu?.group.sessions.length ?? 0}
        pinned={menu ? pinnedByPath.get(normalizePath(menu.group.workspace)) === true : false}
        onClose={() => setMenu(null)}
      />
    </div>
  );
}