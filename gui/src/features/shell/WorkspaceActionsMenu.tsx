import { useRef } from "react";
import Icon from "../../components/Icon";
import { openExternal } from "../../core";
import { workspaceFile, workspaceParentPath, type ProjectGroup } from "../../domain/sidebar";
import { t } from "../../i18n";
import { errText } from "../../lib/model";
import { useAppStore } from "../../state/appStore";
import { blockRemoteLocalPath } from "../app/actions/coreActions";
import {
  archiveWorkspaceChats, newWorkspaceSession, openAgentsEditor, openWorkspaceRename,
  removeWorkspace, toggleWorkspacePinned,
} from "../app/actions/sessionActions";
import FloatingMenu from "./FloatingMenu";

interface WorkspaceActionsMenuProps {
  open: boolean;
  anchor: HTMLElement | null;
  at?: { x: number; y: number } | null;
  workspace: ProjectGroup | null;
  chatCount: number;
  pinned: boolean;
  onClose: () => void;
}

/** Codex-style project card shared by the sidebar and Projects page. */
export default function WorkspaceActionsMenu({
  open,
  anchor,
  at,
  workspace,
  chatCount,
  pinned,
  onClose,
}: WorkspaceActionsMenuProps) {
  const lang = useAppStore((state) => state.lang);
  const T = (zh: string) => t(zh, lang);
  const lastWorkspace = useRef<ProjectGroup | null>(workspace);
  const lastCount = useRef(chatCount);
  const lastPinned = useRef(pinned);
  if (workspace) {
    lastWorkspace.current = workspace;
    lastCount.current = chatCount;
    lastPinned.current = pinned;
  }
  const activeWorkspace = workspace ?? lastWorkspace.current;
  const activeCount = workspace ? chatCount : lastCount.current;
  const activePinned = workspace ? pinned : lastPinned.current;
  if (!activeWorkspace) return null;
  const parentPath = workspaceParentPath(activeWorkspace.workspace);
  const run = (action: () => void) => {
    onClose();
    action();
  };
  const contextMenu = Boolean(at);
  const openFolder = () => {
    if (blockRemoteLocalPath(T("在资源管理器中打开"))) return;
    void openExternal(activeWorkspace.workspace).catch((error) => {
      useAppStore.getState().showToast(errText(error), true);
    });
  };
  const agentsHint = t("项目指令会附加到 {0} 的每次请求中，保存后下一个回合生效。", lang, [activeWorkspace.name]);

  if (contextMenu) {
    return (
      <FloatingMenu open={open} anchor={anchor} at={at} onClose={onClose} className="workspace-menu-pop ctx-menu">
        <button className="menu-item" role="menuitem" onClick={() => run(() => toggleWorkspacePinned(activeWorkspace.workspace))}>
          {T("置顶")}
        </button>
        <button className="menu-item" role="menuitem" onClick={() => run(() => openWorkspaceRename(activeWorkspace.workspace))}>
          {T("编辑")}
        </button>
        <button className="menu-item" role="menuitem" onClick={() => run(openFolder)}>
          {T("在资源管理器中打开")}
        </button>
        <button className="menu-item" role="menuitem" onClick={() => run(() => { void archiveWorkspaceChats(activeWorkspace.workspace); })}>
          {T("归档聊天")}
        </button>
        <button className="menu-item danger" role="menuitem" onClick={() => run(() => { void removeWorkspace(activeWorkspace.workspace); })}>
          {T("移除项目")}
        </button>
      </FloatingMenu>
    );
  }

  return (
    <FloatingMenu
      open={open}
      anchor={anchor}
      at={at}
      onClose={onClose}
      className="workspace-menu-pop"
      presenceMs={100}
    >
      <div className="workspace-menu-head">
        <Icon name="folder" size={14} />
        <span className="workspace-menu-title" title={activeWorkspace.name}>{activeWorkspace.name}</span>
        <button
          className={"icon-btn row-action" + (activePinned ? " pinned" : "")}
          title={activePinned ? T("已置顶") : T("置顶")}
          aria-label={activePinned ? T("已置顶") : T("置顶")}
          onClick={() => run(() => toggleWorkspacePinned(activeWorkspace.workspace))}
        ><Icon name="pin" size={13} /></button>
      </div>
      <div className="workspace-menu-meta">
        <Icon name="clock" size={13} />
        <span>{t("{0} 次聊天", lang, [activeCount])}</span>
      </div>
      <div className="menu-sep" />
      <div className="workspace-menu-path" title={activeWorkspace.workspace}>
        <Icon name="folder" size={13} />
        <span>{activeWorkspace.workspace}</span>
      </div>
      {parentPath && parentPath !== activeWorkspace.workspace && (
        <div className="workspace-menu-path" title={parentPath}>
          <Icon name="folder" size={13} />
          <span>{parentPath}</span>
        </div>
      )}
      <div className="menu-sep" />
      <button className="menu-item" role="menuitem" onClick={() => run(() => { void newWorkspaceSession(activeWorkspace.workspace); })}>
        <Icon name="compose" size={14} /><span>{T("新建聊天")}</span>
      </button>
      <button className="menu-item" role="menuitem" onClick={() => run(() => openWorkspaceRename(activeWorkspace.workspace))}>
        <Icon name="squarePen" size={14} /><span>{T("重命名项目")}</span>
      </button>
      <div className="menu-sep" />
      <button className="menu-item" role="menuitem" onClick={() => run(() => openWorkspaceRename(activeWorkspace.workspace))}>
        <Icon name="squarePen" size={14} /><span>{T("编辑项目")}</span>
      </button>
      <button className="menu-item" role="menuitem" onClick={() => run(() => { void openAgentsEditor(workspaceFile(activeWorkspace.workspace, "AGENTS.md"), agentsHint); })}>
        <Icon name="code" size={14} /><span>{T("项目 AGENTS.md")}</span>
      </button>
      <div className="menu-sep" />
      <button className="menu-item" role="menuitem" onClick={() => run(() => { void archiveWorkspaceChats(activeWorkspace.workspace); })}>
        <Icon name="archive" size={14} /><span>{T("归档聊天")}</span>
      </button>
      <button
        className="menu-item danger"
        role="menuitem"
        onClick={() => run(() => { void removeWorkspace(activeWorkspace.workspace); })}
      >
        <Icon name="trash" size={14} /><span>{T("移除项目")}</span>
      </button>
    </FloatingMenu>
  );
}
