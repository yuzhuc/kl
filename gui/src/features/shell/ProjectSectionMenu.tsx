import { useEffect, useRef, useState } from "react";
import Icon from "../../components/Icon";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import FloatingMenu from "./FloatingMenu";

type Submenu = "organize" | "sort" | null;

export default function ProjectSectionMenu({
  open,
  anchor,
  onClose,
}: {
  open: boolean;
  anchor: HTMLElement | null;
  onClose: () => void;
}) {
  const lang = useAppStore((state) => state.lang);
  const sidebarMode = useAppStore((state) => state.sidebarMode);
  const sessionSort = useAppStore((state) => state.sessionSort);
  const [submenu, setSubmenu] = useState<Submenu>(null);
  const closeTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const T = (zh: string) => t(zh, lang);

  const cancelClose = () => {
    if (closeTimer.current) clearTimeout(closeTimer.current);
    closeTimer.current = undefined;
  };
  const showSubmenu = (next: Exclude<Submenu, null>) => {
    cancelClose();
    setSubmenu(next);
  };
  const scheduleClose = () => {
    cancelClose();
    closeTimer.current = setTimeout(() => setSubmenu(null), 180);
  };

  useEffect(() => () => {
    if (closeTimer.current) clearTimeout(closeTimer.current);
  }, []);

  const pickMode = (mode: "grouped" | "merged") => {
    useAppStore.getState().setSidebarMode(mode);
    onClose();
  };
  const pickSort = (sort: "updated" | "created") => {
    useAppStore.getState().setSessionSort(sort);
    onClose();
  };

  return (
    <FloatingMenu open={open} anchor={anchor} onClose={onClose} className="section-menu-anchor">
      <div className="section-menu-shell">
        <div className="section-menu-card" onMouseLeave={scheduleClose}>
          <button
            className={"menu-item" + (submenu === "organize" ? " active" : "")}
            role="menuitem"
            onMouseEnter={() => showSubmenu("organize")}
            onClick={() => showSubmenu("organize")}
          >
            <Icon name="panelLeft" size={14} />
            <span>{T("整理侧边栏")}</span>
            <span className="sc"><Icon name="chevR" size={9} /></span>
          </button>
          <button
            className={"menu-item" + (submenu === "sort" ? " active" : "")}
            role="menuitem"
            onMouseEnter={() => showSubmenu("sort")}
            onClick={() => showSubmenu("sort")}
          >
            <Icon name="queue" size={14} />
            <span>{T("聊天排序方式")}</span>
            <span className="sc"><Icon name="chevR" size={9} /></span>
          </button>
        </div>
        {submenu && (
          <div
            className={"section-submenu-card " + submenu}
            role="menu"
            onMouseEnter={cancelClose}
            onMouseLeave={scheduleClose}
          >
            {submenu === "organize" ? (
              <>
                <button className="menu-item" role="menuitem" onClick={() => pickMode("grouped")}>
                  <Icon name="folder" size={14} /><span>{T("分项目显示")}</span>
                  {sidebarMode === "grouped" && <span className="sc"><Icon name="check" size={14} /></span>}
                </button>
                <button className="menu-item" role="menuitem" onClick={() => pickMode("merged")}>
                  <Icon name="queue" size={14} /><span>{T("合并显示")}</span>
                  {sidebarMode === "merged" && <span className="sc"><Icon name="check" size={14} /></span>}
                </button>
              </>
            ) : (
              <>
                <button className="menu-item" role="menuitem" onClick={() => pickSort("updated")}>
                  <Icon name="clock" size={14} /><span>{T("最近更新")}</span>
                  {sessionSort === "updated" && <span className="sc"><Icon name="check" size={14} /></span>}
                </button>
                <button className="menu-item" role="menuitem" onClick={() => pickSort("created")}>
                  <Icon name="clock" size={14} /><span>{T("创建时间")}</span>
                  {sessionSort === "created" && <span className="sc"><Icon name="check" size={14} /></span>}
                </button>
              </>
            )}
          </div>
        )}
      </div>
    </FloatingMenu>
  );
}
