import { useEffect, useMemo, useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import Icon, { type IconName } from "../../components/Icon";
import ModalLayer from "../../components/ModalLayer";
import { useCachedValue, usePresence } from "../../components/Presence";
import SearchField from "../../components/SearchField";
import FloatingMenu from "../shell/FloatingMenu";
import { fileRead, fileWrite } from "../../core";
import {
  libraryItemKind, libraryTitle, selectLibraryItems, type LibraryItemKind, type LibrarySort,
  type LibrarySourceFilter, type LibraryTab, type LibraryTypeFilter,
} from "../../domain/library";
import { t } from "../../i18n";
import { contextMenuPoint } from "../../lib/contextMenu";
import { errText } from "../../lib/model";
import type { LibraryItemState } from "../../lib/uiState";
import { useAppStore } from "../../state/appStore";
import { focusComposer } from "../app/focusComposer";

type LibraryView = "list" | "grid";
type LibraryMenu = "filter" | "sort" | "new";
type ToolbarMenu = { kind: LibraryMenu; anchor?: HTMLElement; at?: { x: number; y: number } } | null;

const TYPE_FILTERS: Array<[LibraryTypeFilter, string, IconName]> = [
  ["images", "图像", "image"], ["docs", "文档", "doc"], ["sheets", "电子表格", "sheet"],
  ["slides", "演示文稿", "slides"], ["pdf", "PDF文件", "pdf"],
];
const SOURCE_FILTERS: Array<[LibrarySourceFilter, string, IconName]> = [
  ["uploaded", "已上传", "download"], ["created", "生成的文件", "compose"],
];
const SORT_LABELS: Array<[LibrarySort, string]> = [
  ["activity", "最近活动时间"], ["name", "名称"], ["created", "创建时间"],
];
const KIND_ICONS: Record<LibraryItemKind, IconName> = {
  image: "image", doc: "doc", sheet: "sheet", slides: "slides", pdf: "pdf", note: "compose",
};

function newId(): string {
  return globalThis.crypto?.randomUUID?.() ?? `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

function withinMenu(target: EventTarget | null): boolean {
  return target instanceof Element && Boolean(target.closest(".lib-menu-wrap"));
}

function activityLabel(item: LibraryItemState, lang: "zh" | "en", T: (text: string) => string): string {
  const timestamp = Date.parse(item.updatedAt) || Date.parse(item.createdAt);
  if (!Number.isFinite(timestamp)) return T("修改");
  const minutes = Math.max(0, Math.floor((Date.now() - timestamp) / 60_000));
  if (minutes < 1) return `${T("刚刚")}${T("修改")}`;
  if (minutes < 60) return `${t("{0} 分钟前", lang, [minutes])}${T("修改")}`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${t("{0} 小时前", lang, [hours])}${T("修改")}`;
  const days = Math.floor(hours / 24);
  if (days === 1) return `${T("昨天")}${T("修改")}`;
  if (days < 7) return `${t("{0} 天前", lang, [days])}${T("修改")}`;
  return new Date(timestamp).toLocaleDateString(lang === "en" ? "en-US" : "zh-CN", { month: "2-digit", day: "2-digit" });
}

function itemIcon(item: LibraryItemState, title: string): IconName {
  return KIND_ICONS[libraryItemKind(item, title)];
}

export default function LibraryPage() {
  const lang = useAppStore((state) => state.lang);
  const libraryItems = useAppStore((state) => state.libraryItems);
  const draft = useAppStore((state) => state.draft);
  const T = (text: string) => t(text, lang);

  const [tab, setTab] = useState<LibraryTab>("recommended");
  const [view, setView] = useState<LibraryView>("list");
  const [sort, setSort] = useState<LibrarySort>("activity");
  const [descending, setDescending] = useState(true);
  const [search, setSearch] = useState("");
  const [typeFilter, setTypeFilter] = useState<LibraryTypeFilter>("all");
  const [sourceFilter, setSourceFilter] = useState<LibrarySourceFilter>("all");
  const [toolbarMenu, setToolbarMenu] = useState<ToolbarMenu>(null);
  const [rowMenu, setRowMenu] = useState<string | null>(null);
  const rowMenuPresence = usePresence(Boolean(rowMenu), 100);
  const renderedRowMenu = useCachedValue(rowMenu, Boolean(rowMenu));
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number; item: LibraryItemState } | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [viewerId, setViewerId] = useState<string | null>(null);
  const [viewerQuestion, setViewerQuestion] = useState("");
  const [noteOpen, setNoteOpen] = useState(false);
  const [noteTitle, setNoteTitle] = useState("");
  const [noteContent, setNoteContent] = useState("");

  const items = useMemo(() => selectLibraryItems(libraryItems, {
    tab, query: search, typeFilter, sourceFilter, sort, descending,
  }, T("未命名条目")), [descending, libraryItems, search, sort, sourceFilter, tab, typeFilter, lang]);
  const visibleIds = useMemo(() => new Set(items.map((item) => item.id)), [items]);
  const selectedCount = [...selectedIds].filter((id) => visibleIds.has(id)).length;
  const viewer = viewerId ? libraryItems.find((item) => item.id === viewerId) ?? null : null;

  useEffect(() => {
    const close = (event: MouseEvent) => {
      if (!withinMenu(event.target)) {
        setRowMenu(null);
      }
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, []);

  useEffect(() => {
    if (!rowMenu) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      setRowMenu(null);
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [rowMenu]);

  useEffect(() => {
    if (!noteOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      setNoteOpen(false);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [noteOpen]);

  const patchItems = (next: LibraryItemState[]) => useAppStore.getState().patch({ libraryItems: next });

  const toggleStar = (id: string) => {
    patchItems(libraryItems.map((item) => item.id === id ? { ...item, isStarred: !item.isStarred } : item));
  };

  const removeItem = (id: string) => {
    patchItems(libraryItems.filter((item) => item.id !== id));
    setSelectedIds((current) => {
      const next = new Set(current);
      next.delete(id);
      return next;
    });
    setRowMenu(null);
    setContextMenu(null);
    if (viewerId === id) setViewerId(null);
  };

  const removeSelected = () => {
    patchItems(libraryItems.filter((item) => !selectedIds.has(item.id)));
    setSelectedIds(new Set());
  };

  const toggleSelected = (id: string, checked: boolean) => {
    setSelectedIds((current) => {
      const next = new Set(current);
      if (checked) next.add(id);
      else next.delete(id);
      return next;
    });
  };

  const copyText = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      useAppStore.getState().showToast(T("已复制"));
    } catch (reason) {
      useAppStore.getState().showToast(errText(reason), true);
    }
  };

  const downloadItem = async (item: LibraryItemState) => {
    const path = await saveDialog({ title: T("保存文件"), defaultPath: libraryTitle(item, T("未命名条目")) }).catch(() => null);
    if (!path) return;
    try {
      await fileWrite(path, item.content);
      useAppStore.getState().showToast(T("已保存"));
    } catch (reason) {
      useAppStore.getState().showToast(errText(reason), true);
    }
  };

  const askAbout = (item: LibraryItemState) => {
    const question = viewerQuestion.trim();
    const text = question ? `${item.content}\n\n${question}` : item.content;
    useAppStore.getState().patch({
      draft: draft.trim() ? `${draft}\n${text}` : text,
      page: "chat",
      settingsOpen: false,
    });
    setViewerId(null);
    setViewerQuestion("");
    focusComposer();
  };

  const saveNote = () => {
    const content = noteContent.trim();
    if (!content) return;
    const now = new Date().toISOString();
    patchItems([{
      id: newId(), title: noteTitle.trim(), content, createdAt: now, updatedAt: now, isStarred: false, isUploaded: false,
    }, ...libraryItems]);
    setNoteTitle("");
    setNoteContent("");
    setNoteOpen(false);
    useAppStore.getState().showToast(T("已保存"));
  };

  const importFiles = async () => {
    setToolbarMenu(null);
    const picked = await openDialog({ title: T("上传文件"), multiple: true }).catch(() => null);
    const paths = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (paths.length === 0) return;
    const imported: LibraryItemState[] = [];
    for (const path of paths) {
      try {
        const content = (await fileRead(path)).slice(0, 100_000);
        if (!content.trim()) continue;
        const now = new Date().toISOString();
        imported.push({
          id: newId(),
          title: path.split(/[\\/]/).pop() || path,
          content,
          createdAt: now,
          updatedAt: now,
          isStarred: false,
          isUploaded: true,
        });
      } catch (reason) {
        useAppStore.getState().showToast(`${path}: ${errText(reason)}`, true);
      }
    }
    if (imported.length > 0) patchItems([...imported, ...libraryItems]);
  };

  const headerActions = (
    <div className="lib-head-actions">
      <button
        className={"icon-btn lib-viewbtn" + (typeFilter !== "all" || sourceFilter !== "all" ? " active" : "")}
        title={T("筛选")}
        aria-label={T("筛选")}
        aria-haspopup="menu"
        aria-expanded={toolbarMenu?.kind === "filter"}
        onClick={(event) => setToolbarMenu(toolbarMenu?.kind === "filter" ? null : { kind: "filter", anchor: event.currentTarget })}
        onContextMenu={(event) => {
          event.preventDefault();
          setRowMenu(null);
          setContextMenu(null);
          setToolbarMenu({ kind: "filter", at: contextMenuPoint(event, event.currentTarget) });
        }}
      ><Icon name="filter" size={14} /></button>
      <button className={"icon-btn lib-viewbtn" + (view === "grid" ? " active" : "")} title={T("网格视图")} aria-label={T("网格视图")} onClick={() => setView("grid")}>
        <Icon name="grid" size={14} />
      </button>
      <button className={"icon-btn lib-viewbtn" + (view === "list" ? " active" : "")} title={T("列表视图")} aria-label={T("列表视图")} onClick={() => setView("list")}>
        <Icon name="list" size={14} />
      </button>
      <SearchField
        className="lib-search"
        value={search}
        onChange={setSearch}
        placeholder={T("搜索资料库")}
        clearLabel={T("清除")}
      />
      <button
        className="save-light pill lib-new-btn"
        aria-haspopup="menu"
        aria-expanded={toolbarMenu?.kind === "new"}
        onClick={(event) => setToolbarMenu(toolbarMenu?.kind === "new" ? null : { kind: "new", anchor: event.currentTarget })}
        onContextMenu={(event) => {
          event.preventDefault();
          setRowMenu(null);
          setContextMenu(null);
          setToolbarMenu({ kind: "new", at: contextMenuPoint(event, event.currentTarget) });
        }}
      >
        <span>{T("创建新内容")}</span>
        <Icon name="chevD" size={10} />
      </button>
      <button
        className="icon-btn lib-viewbtn"
        title={T("排序")}
        aria-label={T("排序")}
        aria-haspopup="menu"
        aria-expanded={toolbarMenu?.kind === "sort"}
        onClick={(event) => setToolbarMenu(toolbarMenu?.kind === "sort" ? null : { kind: "sort", anchor: event.currentTarget })}
        onContextMenu={(event) => {
          event.preventDefault();
          setRowMenu(null);
          setContextMenu(null);
          setToolbarMenu({ kind: "sort", at: contextMenuPoint(event, event.currentTarget) });
        }}
      ><Icon name="sliders" size={14} /></button>
      <FloatingMenu
        open={Boolean(toolbarMenu)}
        anchor={toolbarMenu?.anchor ?? null}
        at={toolbarMenu?.at ?? null}
        onClose={() => setToolbarMenu(null)}
        className="lib-floating-menu"
        placement="below-start"
      >
        {toolbarMenu?.kind === "filter" && (
          <>
            <div className="menu-label">{T("文件类型")}</div>
            {TYPE_FILTERS.map(([value, label, icon]) => (
              <button key={value} className={"menu-item" + (typeFilter === value ? " active" : "")} role="menuitemradio" aria-checked={typeFilter === value}
                onClick={() => { setTypeFilter(typeFilter === value ? "all" : value); setToolbarMenu(null); }}>
                <Icon name={icon} size={13} /><span>{T(label)}</span>
              </button>
            ))}
            <div className="menu-sep" />
            <div className="menu-label">{T("来源")}</div>
            {SOURCE_FILTERS.map(([value, label, icon]) => (
              <button key={value} className={"menu-item" + (sourceFilter === value ? " active" : "")} role="menuitemradio" aria-checked={sourceFilter === value}
                onClick={() => { setSourceFilter(sourceFilter === value ? "all" : value); setToolbarMenu(null); }}>
                <Icon name={icon} size={13} /><span>{T(label)}</span>
              </button>
            ))}
          </>
        )}
        {toolbarMenu?.kind === "new" && (
          <>
            <button className="menu-item" onClick={() => { setToolbarMenu(null); setNoteOpen(true); }}><Icon name="compose" size={13} /><span>{T("笔记")}</span></button>
            <button className="menu-item" onClick={() => void importFiles()}><Icon name="download" size={13} /><span>{T("上传文件")}</span></button>
          </>
        )}
        {toolbarMenu?.kind === "sort" && SORT_LABELS.map(([value, label]) => (
          <button key={value} className={"menu-item" + (sort === value ? " active" : "")} role="menuitemradio" aria-checked={sort === value}
            onClick={() => { setSort(value); if (sort === value) setDescending((current) => !current); setToolbarMenu(null); }}><span>{T(label)}</span></button>
        ))}
      </FloatingMenu>
    </div>
  );

  const renderViewer = () => {
    if (!viewer) return null;
    const title = libraryTitle(viewer, T("未命名条目"));
    return (
      <div className="lib-viewer">
        <div
          className="lib-viewer-head"
          onContextMenu={(event) => {
            event.preventDefault();
            setRowMenu(null);
            setContextMenu({ ...contextMenuPoint(event, event.currentTarget), item: viewer });
          }}
        >
          <strong className="lib-viewer-title" title={title}>{title}</strong>
          <div className="lib-viewer-actions">
            <button className="icon-btn" title={T("下载")} aria-label={T("下载")} onClick={() => void downloadItem(viewer)}><Icon name="download" size={14} /></button>
            <button className="icon-btn" title={T("分享")} aria-label={T("分享")} onClick={() => void copyText(viewer.content)}><Icon name="share" size={14} /></button>
            <div className="lib-menu-wrap">
              <button className="icon-btn" title={T("更多操作")} aria-label={T("更多操作")} aria-haspopup="menu" aria-expanded={rowMenu === viewer.id}
                onClick={() => setRowMenu(rowMenu === viewer.id ? null : viewer.id)}><Icon name="dots" size={14} /></button>
              {renderedRowMenu === viewer.id && (
                <div className={"menu-pop lib-toolbar-menu lib-toolbar-menu-right" + (rowMenuPresence.closing ? " closing" : "")} role="menu">
                  <button className="menu-item" onClick={() => { toggleStar(viewer.id); setRowMenu(null); }}>
                    <span>{viewer.isStarred ? T("取消收藏") : T("收藏")}</span>
                  </button>
                  <button className="menu-item danger" onClick={() => removeItem(viewer.id)}><span>{T("删除")}</span></button>
                </div>
              )}
            </div>
            <button className="icon-btn" title={T("关闭")} aria-label={T("关闭")} onClick={() => { setViewerId(null); setRowMenu(null); setViewerQuestion(""); }}><Icon name="x" size={12} /></button>
          </div>
        </div>
        <div className="page-scroll lib-viewer-scroll">
          {libraryItemKind(viewer, title) === "image"
            ? <div className="lib-viewer-image"><Icon name="image" size={48} strokeWidth={1.2} /><span>{activityLabel(viewer, lang, T)}</span></div>
            : <pre className="lib-viewer-content">{viewer.content}</pre>}
        </div>
        <div className="lib-ask-bar">
          <input value={viewerQuestion} placeholder={T("询问此文件")} aria-label={T("询问此文件")}
            onChange={(event) => setViewerQuestion(event.target.value)}
            onKeyDown={(event) => { if (event.key === "Enter" && !event.nativeEvent.isComposing) { event.preventDefault(); askAbout(viewer); } }} />
          <button className="icon-btn" title={T("发送")} aria-label={T("发送")} onClick={() => askAbout(viewer)}><Icon name="arrowUp" size={14} /></button>
        </div>
      </div>
    );
  };

  return (
    <div className="page lib-page">
      <div className="lib-head">
        <h1 className="page-title">{T("资料库")}</h1>
        {headerActions}
      </div>
      {!viewer && (
        <div className="lib-tabs">
          {(["recommended", "favorites", "folders", "images", "all"] as LibraryTab[]).map((value) => (
            <button key={value} className={"browse-pill" + (tab === value ? " active" : "")} onClick={() => setTab(value)}>
              {T(value === "recommended" ? "推荐" : value === "favorites" ? "收藏" : value === "folders" ? "文件夹" : value === "images" ? "图像" : "全部")}
            </button>
          ))}
        </div>
      )}

      {viewer ? renderViewer() : (
        <div className="page-scroll lib-body">
          {items.length === 0 && (
            <div className="page-empty lib-empty">
              {tab === "favorites" ? T("暂无收藏") : tab === "folders" ? T("暂无文件夹") : tab === "images" ? T("暂无图像") : T("资料库还没有条目。保存常用提示词或规范，之后可一键插入输入框。")}
            </div>
          )}
          {view === "list" && items.length > 0 && (
            <>
              <div className="lib-colhead">
                <span>{T("名称")}</span>
                <button className="lib-sort-link" onClick={() => { setSort("activity"); setDescending((value) => !value); }}>
                  <span>{T("最近活动时间")}</span>
                  <Icon name={descending ? "arrowDown" : "arrowUp"} size={10} />
                </button>
              </div>
              <div className="lib-list-wrap">
                <div className="lib-note-list">
                  {items.map((item) => {
                    const title = libraryTitle(item, T("未命名条目"));
                    return (
                      <div
                        className="lib-row-container lib-note-row"
                        key={item.id}
                        onContextMenu={(event) => {
                          event.preventDefault();
                          setToolbarMenu(null);
                          setRowMenu(null);
                          setContextMenu({ ...contextMenuPoint(event, event.currentTarget), item });
                        }}
                      >
                        <button className="lib-row-button" onClick={() => { setViewerQuestion(""); setViewerId(item.id); }}>
                          <span className="lib-row-icon"><Icon name={itemIcon(item, title)} size={14} /></span>
                          <span className="lib-row-title">{title}</span>
                          <span className="lib-row-time">{activityLabel(item, lang, T)}</span>
                        </button>
                        <input
                          type="checkbox"
                          className="lib-check"
                          aria-label={title}
                          checked={selectedIds.has(item.id)}
                          onChange={(event) => toggleSelected(item.id, event.target.checked)}
                        />
                        <div className="lib-menu-wrap lib-row-menu-wrap">
                          <button className={"icon-btn lib-row-action" + (rowMenu === item.id ? " open" : "")}
                            title={T("更多操作")} aria-label={T("更多操作")} aria-haspopup="menu" aria-expanded={rowMenu === item.id}
                            onClick={() => setRowMenu(rowMenu === item.id ? null : item.id)}>
                            <Icon name="dots" size={11} />
                          </button>
                          {renderedRowMenu === item.id && (
                            <div className={"menu-pop lib-row-menu" + (rowMenuPresence.closing ? " closing" : "")} role="menu">
                              <button className="menu-item" onClick={() => { toggleStar(item.id); setRowMenu(null); }}>
                                <span>{item.isStarred ? T("取消收藏") : T("收藏")}</span>
                              </button>
                              <button className="menu-item" onClick={() => { void copyText(item.content); setRowMenu(null); }}>
                                <span>{T("复制内容")}</span>
                              </button>
                              <button className="menu-item danger" onClick={() => removeItem(item.id)}>
                                <span>{T("删除")}</span>
                              </button>
                            </div>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            </>
          )}
          {view === "grid" && items.length > 0 && (
            <div className="lib-list-wrap">
              <div className="lib-grid">
                {items.map((item) => {
                  const title = libraryTitle(item, T("未命名条目"));
                  return (
                    <button
                      key={item.id}
                      className="lib-card-button"
                      onClick={() => { setViewerQuestion(""); setViewerId(item.id); }}
                      onContextMenu={(event) => {
                        event.preventDefault();
                        setToolbarMenu(null);
                        setRowMenu(null);
                        setContextMenu({ ...contextMenuPoint(event, event.currentTarget), item });
                      }}
                    >
                      <span className="lib-card-thumb"><Icon name={itemIcon(item, title)} size={26} strokeWidth={1.3} /></span>
                      <span className="lib-card-title">{title}</span>
                      <span className="lib-card-time">{activityLabel(item, lang, T)}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}

      {selectedCount > 0 && !viewer && (
        <div className="lib-batch-bar">
          <span>{t("已选 {0} 项", lang, [selectedCount])}</span>
          <button className="subtle-btn" onClick={removeSelected}>{T("删除")}</button>
        </div>
      )}

      <FloatingMenu
        open={Boolean(contextMenu)}
        at={contextMenu ? { x: contextMenu.x, y: contextMenu.y } : null}
        onClose={() => setContextMenu(null)}
        className="ctx-menu"
      >
        {contextMenu && (
          <>
            <button className="menu-item" onClick={() => { toggleStar(contextMenu.item.id); setContextMenu(null); }}>
              <span>{contextMenu.item.isStarred ? T("取消收藏") : T("收藏")}</span>
            </button>
            <button className="menu-item" onClick={() => { void copyText(contextMenu.item.content); setContextMenu(null); }}>
              <span>{T("复制内容")}</span>
            </button>
            <button className="menu-item danger" onClick={() => removeItem(contextMenu.item.id)}>
              <span>{T("删除")}</span>
            </button>
          </>
        )}
      </FloatingMenu>

      <ModalLayer open={noteOpen} onBackdrop={() => setNoteOpen(false)}>
        <div className="modal lib-note-dialog" role="dialog" aria-modal="true" aria-labelledby="library-note-title" onMouseDown={(event) => event.stopPropagation()}>
          <h3 id="library-note-title">{T("新建笔记")}</h3>
          <input className="text-input" autoFocus value={noteTitle} placeholder={T("标题（可选）")} onChange={(event) => setNoteTitle(event.target.value)} />
          <textarea value={noteContent} placeholder={T("写点什么…")} onChange={(event) => setNoteContent(event.target.value)} />
          <div className="acts">
            <button className="subtle-btn" onClick={() => setNoteOpen(false)}>{T("取消")}</button>
            <button className="save-light pill" disabled={!noteContent.trim()} onClick={saveNote}>{T("保存")}</button>
          </div>
        </div>
      </ModalLayer>
    </div>
  );
}
