import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import HighlightText from "../../components/HighlightText";
import Icon, { type IconName } from "../../components/Icon";
import { usePresence } from "../../components/Presence";
import { fileRead } from "../../core";
import {
  eligiblePaletteTextFiles, matchPaletteContent, matchPalettePaths, paletteEmptyLabel,
  paletteShowsActions, paletteSessions, type PaletteFilter, type PaletteTextGroup,
} from "../../domain/palette";
import { relativeTime, workspaceName } from "../../domain/sidebar";
import { t } from "../../i18n";
import type { SessionRow } from "../../lib/model";
import { useAppStore } from "../../state/appStore";
import { newSession, openSession, openWorkspaceDialog } from "../app/actions/sessionActions";
import { focusComposer } from "../app/focusComposer";
import { loadWorkspaceFileEntries } from "../pages/workspaceFiles";

const FILTERS: Array<[PaletteFilter, string]> = [
  ["all", "全部"], ["actions", "操作"], ["chats", "聊天"], ["files", "文件"], ["text", "文本"],
];

function joinWorkspacePath(root: string, relative: string): string {
  const base = root.replace(/[\\/]+$/, "");
  const separator = base.includes("\\") && !base.includes("/") ? "\\" : "/";
  return base + separator + relative.replace(/\//g, separator);
}


interface PaletteRow {
  key: string;
  icon: IconName;
  label: ReactNode;
  detail?: ReactNode;
  shortcut?: string;
  title?: string;
  activate: () => void;
}

export default function CommandPalette() {
  const open = useAppStore((state) => state.paletteOpen);
  const lang = useAppStore((state) => state.lang);
  const workspace = useAppStore((state) => state.workspace);
  const home = useAppStore((state) => state.home);
  const sessions = useAppStore((state) => state.sessions);
  const activeSession = useAppStore((state) => state.activeSession);
  const msgs = useAppStore((state) => state.msgs);
  const { mounted, closing } = usePresence(open, 100);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<PaletteFilter>("all");
  const [fileMatches, setFileMatches] = useState<string[]>([]);
  const [textMatches, setTextMatches] = useState<PaletteTextGroup[]>([]);
  const [selected, setSelected] = useState(-1);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const focusReturn = useRef<HTMLElement | null>(null);
  const T = (zh: string) => t(zh, lang);
  const root = workspace || home;

  const closePalette = (restoreFocus = true) => {
    if (!restoreFocus) focusReturn.current = null;
    useAppStore.getState().patch({ paletteOpen: false });
  };

  useEffect(() => {
    if (!open) return;
    const active = document.activeElement;
    if (active instanceof HTMLElement && active !== document.body) focusReturn.current = active;
    setQuery("");
    setFilter("all");
    setSelected(-1);
    setFileMatches([]);
    setTextMatches([]);
    if (root) void loadWorkspaceFileEntries(root);
    const timer = globalThis.setTimeout(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    }, 0);
    return () => globalThis.clearTimeout(timer);
  }, [open, root]);

  useEffect(() => {
    if (!open && !mounted && focusReturn.current) {
      const target = focusReturn.current;
      focusReturn.current = null;
      if (target.isConnected) target.focus();
    }
  }, [open, mounted]);

  useEffect(() => {
    if (!open) return;
    const trimmed = query.trim();
    setFileMatches([]);
    setTextMatches([]);
    if (trimmed.length < 2) return;
    const wantsNames = filter === "all" || filter === "files";
    const wantsText = filter === "text";
    if (!wantsNames && !wantsText) return;
    let stopped = false;
    const timers: number[] = [];

    if (wantsNames) {
      timers.push(globalThis.setTimeout(() => {
        if (!root) return;
        void loadWorkspaceFileEntries(root).then((entries) => {
          if (!stopped) setFileMatches(matchPalettePaths(entries.map((entry) => entry.path), trimmed, 12));
        });
      }, 90));
    }

    if (wantsText) {
      timers.push(globalThis.setTimeout(() => {
        if (!root) return;
        void (async () => {
          const entries = eligiblePaletteTextFiles(await loadWorkspaceFileEntries(root));
          const groups: PaletteTextGroup[] = [];
          for (const entry of entries) {
            if (stopped || groups.length >= 6) break;
            try {
              const content = await fileRead(joinWorkspacePath(root, entry.path));
              if (stopped) return;
              const lines = matchPaletteContent(content, trimmed, 3);
              if (lines.length > 0) groups.push({ path: entry.path, lines });
            } catch {
              // Unreadable files do not interrupt the bounded palette search.
            }
          }
          if (!stopped) setTextMatches(groups);
        })();
      }, 220));
    }

    return () => {
      stopped = true;
      for (const timer of timers) globalThis.clearTimeout(timer);
    };
  }, [filter, open, query, root]);

  const activeTranscriptMatches = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return false;
    return msgs.some((message) => [message.text, message.meta, message.toolSummary, message.toolInput, message.toolOutput]
      .some((value) => value?.toLowerCase().includes(needle)));
  }, [msgs, query]);

  const sessionRows = useMemo(
    () => paletteSessions(sessions, query, activeTranscriptMatches, activeSession, 8),
    [activeSession, activeTranscriptMatches, query, sessions],
  );

  const activateMention = (path: string) => {
    const state = useAppStore.getState();
    const mention = `@${path.replace(/\\/g, "/")} `;
    const nextDraft = state.draft.trim() ? `${state.draft.trimEnd()} ${mention}` : mention;
    focusReturn.current = null;
    state.patch({ draft: nextDraft, page: "chat", settingsOpen: false, paletteOpen: false });
    globalThis.setTimeout(() => {
      const input = document.querySelector<HTMLTextAreaElement>(".composer textarea");
      input?.focus();
      input?.setSelectionRange(nextDraft.length, nextDraft.length);
    }, 0);
  };

  const openPaletteSession = (session: SessionRow) => {
    focusReturn.current = null;
    useAppStore.getState().patch({ page: "chat", settingsOpen: false, paletteOpen: false });
    void openSession(session).then(focusComposer);
  };

  const runAction = (action: "new" | "folder") => {
    focusReturn.current = null;
    useAppStore.getState().patch({ page: "chat", settingsOpen: false, paletteOpen: false });
    if (action === "new") void newSession(false).then(focusComposer);
    else void openWorkspaceDialog();
  };

  const showActions = paletteShowsActions(filter, query);
  const showChats = filter === "all" || filter === "chats";
  const showFiles = (filter === "all" || filter === "files") && fileMatches.length > 0;
  const showText = filter === "text" && textMatches.length > 0;
  const showEmpty = filter === "files"
    ? fileMatches.length === 0
    : filter === "text"
      ? textMatches.length === 0
      : filter === "actions"
        ? false
        : filter === "chats"
          ? sessionRows.length === 0
          : sessionRows.length === 0 && fileMatches.length === 0;

  const actionRows: PaletteRow[] = showActions
    ? [
      {
        key: "action-new",
        icon: "compose",
        label: T("新聊天"),
        shortcut: "Ctrl+N",
        activate: () => runAction("new"),
      },
      {
        key: "action-folder",
        icon: "folder",
        label: T("打开文件夹"),
        shortcut: "Ctrl+O",
        activate: () => runAction("folder"),
      },
    ]
    : [];
  const chatRows: PaletteRow[] = showChats
    ? sessionRows.map((session) => ({
      key: `session-${session.id}`,
      icon: "compose",
      label: session.title || T("新会话"),
      detail: `${workspaceName(session.workspace)} · ${relativeTime(session.updatedAt || session.createdAt || new Date().toISOString(), Date.now(), lang)}`,
      activate: () => openPaletteSession(session),
    }))
    : [];
  const fileRows: PaletteRow[] = showFiles
    ? fileMatches.map((path) => ({
      key: `file-${path}`,
      icon: "doc",
      label: <HighlightText text={path.split("/").pop() || path} query={query} />,
      detail: path.includes("/") ? <HighlightText text={path.slice(0, path.lastIndexOf("/"))} query={query} /> : T("根目录"),
      title: T("插入文件引用"),
      activate: () => activateMention(path),
    }))
    : [];
  const textRows: PaletteRow[] = showText
    ? textMatches.flatMap((group) => group.lines.map((line) => ({
      key: `text-${group.path}-${line.line}`,
      icon: "doc",
      label: <span className="palette-line"><span className="palette-line-no">{line.line}</span><HighlightText text={line.text} query={query} /></span>,
      title: T("插入文件引用"),
      activate: () => activateMention(group.path),
    })))
    : [];
  const rows = [...actionRows, ...chatRows, ...fileRows, ...textRows];
  const chatOffset = actionRows.length;
  const fileOffset = chatOffset + chatRows.length;
  const textOffset = fileOffset + fileRows.length;
  const moveSelection = (delta: number) => {
    if (rows.length === 0) {
      setSelected(-1);
      return;
    }
    setSelected((current) => current < 0
      ? (delta > 0 ? 0 : rows.length - 1)
      : (current + delta + rows.length) % rows.length);
  };

  const activateSelection = () => {
    if (rows.length === 0) return;
    const index = selected < 0 ? 0 : Math.max(0, Math.min(rows.length - 1, selected));
    setSelected(index);
    rows[index].activate();
  };

  if (!mounted) return null;

  const emptyText = t(paletteEmptyLabel(filter, query), lang);
  const rowButton = (row: PaletteRow, index: number) => (
    <button
      key={row.key}
      type="button"
      role="option"
      aria-selected={index === selected}
      title={row.title}
      className={"palette-row" + (index === selected ? " selected" : "")}
      onMouseEnter={() => setSelected(index)}
      onClick={row.activate}
    >
      <span className="palette-row-icon"><Icon name={row.icon} size={14} /></span>
      <span className="palette-row-copy">
        <span className="palette-row-title">{row.label}</span>
        {row.detail && <span className="palette-row-detail">{row.detail}</span>}
      </span>
      {row.shortcut && <span className="palette-row-shortcut">{row.shortcut}</span>}
    </button>
  );

  return (
    <div
      className={"palette-mask" + (closing ? " closing" : "")}
      onMouseDown={(event) => { if (event.target === event.currentTarget) closePalette(); }}
    >
      <div className="palette-card" role="dialog" aria-modal="true" aria-label={T("命令面板")}>
        <div className="palette-search-row">
          <Icon name="search" size={15} />
          <input
            ref={inputRef}
            value={query}
            placeholder={T("搜索聊天或运行命令")}
            aria-label={T("搜索聊天或运行命令")}
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => { setQuery(event.target.value); setSelected(-1); }}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.preventDefault();
                closePalette();
              } else if (event.key === "ArrowDown") {
                event.preventDefault();
                moveSelection(1);
              } else if (event.key === "ArrowUp") {
                event.preventDefault();
                moveSelection(-1);
              } else if (event.key === "Enter") {
                event.preventDefault();
                activateSelection();
              }
            }}
          />
        </div>
        <div className="palette-results" role="listbox">
          {showActions && (
            <section>
              <div className="palette-section-label">{T("快捷操作")}</div>
              {actionRows.map((row, index) => rowButton(row, index))}
            </section>
          )}
          {showChats && (
            <section>
              <div className="palette-section-label">{T("最近聊天")}</div>
              {chatRows.map((row, index) => rowButton(row, chatOffset + index))}
            </section>
          )}
          {showFiles && (
            <section>
              <div className="palette-section-label">{T("文件")}</div>
              {fileRows.map((row, index) => rowButton(row, fileOffset + index))}
            </section>
          )}
          {showText && (
            <section>
              <div className="palette-section-label">{T("文本")}</div>
              {textMatches.map((group, groupIndex) => {
                const groupOffset = textOffset + textMatches.slice(0, groupIndex).reduce((sum, item) => sum + item.lines.length, 0);
                return (
                  <div key={group.path} className="palette-text-group">
                    <div className="palette-text-path"><HighlightText text={group.path} query={query} /></div>
                    {group.lines.map((line, lineIndex) => rowButton(textRows[groupOffset + lineIndex], groupOffset + lineIndex))}
                  </div>
                );
              })}
            </section>
          )}
          {showEmpty && <div className="palette-empty">{emptyText}</div>}
        </div>
        <div className="palette-footer">
          {FILTERS.map(([value, label]) => (
            <button
              key={value}
              type="button"
              className={"palette-filter" + (filter === value ? " active" : "")}
              onClick={() => { setFilter(value); setSelected(-1); }}
            >
              {T(label)}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
