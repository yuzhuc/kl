import { useEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Icon from "../../components/Icon";
import { usePresence } from "../../components/Presence";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import { menuAction } from "../app/actions/chromeActions";
import CaptionButtons from "./CaptionButtons";

type MenuId = "file" | "edit" | "view" | "help";

interface MenuItemDef {
  label: string;
  action?: string;
  shortcut?: string;
  separator?: boolean;
  disabled?: boolean;
  children?: MenuItemDef[];
}

export default function TitleBar() {
  const lang = useAppStore((state) => state.lang);
  const page = useAppStore((state) => state.page);
  const settingsOpen = useAppStore((state) => state.settingsOpen);
  const rightTabs = useAppStore((state) => state.rightTabs);
  const activeRightTabId = useAppStore((state) => state.activeRightTabId);
  const remoteCoreEndpoint = useAppStore((state) => state.remoteCoreEndpoint);
  const [openMenu, setOpenMenu] = useState<MenuId | null>(null);
  const menuPresence = usePresence(Boolean(openMenu), 100);
  const lastMenu = useRef<MenuId>("file");
  const [submenu, setSubmenu] = useState(false);
  const submenuPresence = usePresence(submenu, 100);
  const submenuTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const menuButtonRefs = useRef<Record<MenuId, HTMLButtonElement | null>>({ file: null, edit: null, view: null, help: null });
  const win = getCurrentWindow();
  const T = (zh: string) => t(zh, lang);

  if (openMenu) lastMenu.current = openMenu;
  const visibleMenu = openMenu ?? (menuPresence.mounted ? lastMenu.current : null);
  const activeTab = rightTabs.find((tab) => tab.id === activeRightTabId);
  const browserOn = page === "chat" && !settingsOpen && !remoteCoreEndpoint.trim() && activeTab?.kind === "browser";

  useEffect(() => {
    if (!openMenu) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (submenu) setSubmenu(false);
      else {
        const returnFocus = menuButtonRefs.current[openMenu];
        setOpenMenu(null);
        returnFocus?.focus();
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [openMenu, submenu]);

  useEffect(() => {
    const onPointerDown = (event: MouseEvent) => {
      if (!(event.target as HTMLElement).closest(".tb-menus")) {
        setOpenMenu(null);
        setSubmenu(false);
      }
    };
    const onBlur = () => {
      setOpenMenu(null);
      setSubmenu(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("blur", onBlur);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("blur", onBlur);
      if (submenuTimer.current) clearTimeout(submenuTimer.current);
    };
  }, []);

  const run = (action: string) => {
    setOpenMenu(null);
    setSubmenu(false);
    void menuAction(action);
  };

  const item = (label: string, action: string, shortcut?: string, disabled?: boolean): MenuItemDef => ({
    label: T(label), action, shortcut, disabled,
  });
  const separator = (): MenuItemDef => ({ label: "", separator: true });

  const menus: Record<MenuId, MenuItemDef[]> = {
    file: [
      item("新建窗口", "new-window"),
      item("新聊天", "new-session", "Ctrl+N"),
      item("新建临时聊天", "new-ephemeral", "Ctrl+Shift+N"),
      item("新建项目...", "new-project"),
      separator(),
      item("打开文件夹", "open-folder", "Ctrl+O"),
      separator(),
      item("退出", "exit", "Ctrl+Q"),
    ],
    edit: [
      item("撤销", "undo", "Ctrl+Z"),
      item("重做", "redo", "Ctrl+Y"),
      separator(),
      item("剪切", "cut", "Ctrl+X"),
      item("复制", "copy", "Ctrl+C"),
      item("粘贴", "paste", "Ctrl+V"),
      item("删除", "delete"),
      separator(),
      item("全选", "select-all", "Ctrl+A"),
      separator(),
      item("设置", "settings", "Ctrl+,"),
    ],
    view: [
      item("显示/隐藏侧边栏", "toggle-sidebar", "Ctrl+Shift+S"),
      item("切换摘要面板固定状态", "toggle-panel"),
      item("打开终端", "toggle-terminal", "Ctrl+`"),
      item("显示/隐藏导航面板", "toggle-nav", "Ctrl+Shift+E"),
      item("切换 Chat/Work", "switch-mode", "Ctrl+Alt+B"),
      separator(),
      { label: T("浏览器"), children: [
        item("新建标签页", "browser-new", "Ctrl+T"),
        item("聚焦浏览器地址栏", "browser-focus", undefined, !browserOn),
        item("重新加载页面", "browser-reload", "Ctrl+R", !browserOn),
      ] },
      separator(),
      item("查找", "find", "Ctrl+F"),
      separator(),
      item("返回", "browser-back", "Ctrl+[", !browserOn),
      item("前进", "browser-forward", undefined, !browserOn),
      separator(),
      item("上一个侧边栏项目", "prev-session", "Ctrl+Alt+["),
      item("下一个侧边栏项目", "next-session", "Ctrl+Alt+]"),
      separator(),
      item("上一个标签页", "prev-tab", "Ctrl+Shift+["),
      item("下一个标签页", "next-tab", "Ctrl+Shift+]"),
      separator(),
      item("放大", "zoom-in", "Ctrl+Shift+="),
      item("缩小", "zoom-out", "Ctrl+-"),
      item("实际大小", "zoom-reset", "Ctrl+0"),
      separator(),
      item("切换全屏", "fullscreen", "F11"),
    ],
    help: [
      item("文档", "help-docs"),
      item("显示键盘快捷键", "help-shortcuts", "Ctrl+/"),
      item("新功能", "help-new"),
      separator(),
      item("故障排除", "help-troubleshoot"),
      item("系统状态", "help-status"),
      item("反馈", "help-feedback"),
      separator(),
      item("任务管理器", "help-taskmgr"),
      item("开始性能跟踪", "help-perf"),
      separator(),
      item("检查更新...", "help-updates"),
      item("关于 KL", "help-about"),
    ],
  };

  const renderItem = (entry: MenuItemDef, index: number): ReactNode => {
    if (entry.separator) return <div key={`sep-${index}`} className="menu-sep" />;
    if (entry.children) {
      return (
        <div
          key={entry.label}
          style={{ position: "relative" }}
          onMouseEnter={() => {
            if (submenuTimer.current) clearTimeout(submenuTimer.current);
            setSubmenu(true);
          }}
          onMouseLeave={() => {
            submenuTimer.current = setTimeout(() => setSubmenu(false), 180);
          }}
        >
          <button className={"menu-item" + (submenu ? " sub-open" : "")} onClick={() => setSubmenu((open) => !open)}>
            <span>{entry.label}</span><span className="arr">›</span>
          </button>
          {submenuPresence.mounted && (
            <div className={"menu-sub" + (submenuPresence.closing ? " closing" : "")}>
              {entry.children.map(renderItem)}
            </div>
          )}
        </div>
      );
    }
    return (
      <button
        key={`${entry.action}-${entry.label}`}
        className="menu-item"
        disabled={entry.disabled}
        onClick={() => entry.action && run(entry.action)}
      >
        <span>{entry.label}</span>
        {entry.shortcut ? <span className="sc">{entry.shortcut}</span> : null}
      </button>
    );
  };

  const menuButton = (id: MenuId, label: string) => (
    <div className={"tb-menu" + (openMenu === id ? " open" : "")}>
      <button
        ref={(element) => { menuButtonRefs.current[id] = element; }}
        onMouseEnter={() => { if (openMenu && openMenu !== id) { setOpenMenu(id); setSubmenu(false); } }}
        onClick={() => { setOpenMenu(openMenu === id ? null : id); setSubmenu(false); }}
      >{label}</button>
      {visibleMenu === id && <div className={"menu-pop" + (menuPresence.closing ? " closing" : "")}>{menus[id].map(renderItem)}</div>}
    </div>
  );

  const caption = (kind: "minimize" | "maximize" | "close") => {
    if (kind === "minimize") void win.minimize().catch(() => undefined);
    else if (kind === "maximize") void win.toggleMaximize().catch(() => undefined);
    else void win.close().catch(() => undefined);
  };

  const toggleMaximize = (target: EventTarget) => {
    if ((target as HTMLElement).closest(".tb-menus,.caption-group,.icon-btn")) return;
    void win.toggleMaximize().catch(() => undefined);
  };

  return (
    <header className="titlebar" onDoubleClick={(event) => toggleMaximize(event.target)}>
      <div className="tb-left">
        <button
          className="icon-btn"
          title={T("切换侧边栏")}
          aria-label={T("切换侧边栏")}
          onClick={() => useAppStore.getState().toggleSidebar()}
        ><Icon name="panelLeft" size={14} /></button>
        <button className="icon-btn" disabled title={T("后退")}><Icon name="chevL" size={12} /></button>
        <button className="icon-btn" disabled title={T("前进")}><Icon name="chevR" size={12} /></button>
      </div>
      <nav className="tb-menus" aria-label={T("应用菜单")}>
        {menuButton("file", T("文件"))}
        {menuButton("edit", T("编辑"))}
        {menuButton("view", T("视图"))}
        {menuButton("help", T("帮助"))}
      </nav>
      <div
        className="tb-drag"
        data-tauri-drag-region
        onMouseDown={(event) => {
          if (event.button === 0) void win.startDragging().catch(() => undefined);
        }}
      />
      <CaptionButtons
        onMinimize={() => caption("minimize")}
        onMaximize={() => caption("maximize")}
        onClose={() => caption("close")}
        labels={{ minimize: T("最小化"), maximize: T("最大化"), close: T("关闭") }}
      />
    </header>
  );
}
