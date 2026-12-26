import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type RefObject } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import Icon, { type IconName } from "../../components/Icon";
import { useCachedValue, usePresence } from "../../components/Presence";
import { onTtsEnded, ttsSpeak, ttsStop } from "../../core";
import { collapseAttachmentPrompt } from "../../domain/attachments";
import { activeAccent, blendHex } from "../../domain/appearance";
import { composerModelOptions, effortStateValue, resolveComposerEfforts, resolveComposerModelLabel, selectedComposerModel } from "../../domain/composerModels";
import { conversationSummary, formatDuration } from "../../domain/chatTranscript";
import { libraryTitle } from "../../domain/library";
import {
  filterSuggestionPaths, findSuggestionToken, replaceSuggestionToken, type SuggestionToken,
} from "../../domain/composerSuggestions";
import { errText, type Msg } from "../../lib/model";
import { asRecord, str } from "../../lib/parse";
import { useTweenedNumber } from "../../lib/tween";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import { focusComposer } from "../app/focusComposer";
import {
  attachFiles, dismissFullAccessWarning, pickAttachments, removeAttachment, respondApproval,
  sendCurrent, sendPrompt, setPermissionMode, stopTurn,
} from "../app/actions/chatActions";
import {
  compactActiveSession, exportActiveSession, forkActiveSession, newSession, openSessionDeleteDialog,
  openWorkspaceDialog, renameSession, shareActiveSession,
} from "../app/actions/sessionActions";
import { reconnectCurrentCore, takeOverCoreWrite } from "../app/actions/coreActions";
import { toggleRightPanel } from "../app/actions/rightPanelActions";
import { runReview } from "../app/actions/reviewActions";
import { runDoctor } from "../app/actions/settingsActions";
import ComposerModelFlyout from "./ComposerModelFlyout";
import RightPanel from "../shell/RightPanel";
import type { PaneEdgeState } from "../shell/usePaneLayout";
import Transcript from "./Transcript";
import { loadWorkspaceFiles } from "./workspaceFiles";

interface SuggestionItem {
  key: string;
  label: string;
  detail: string;
  insert?: string;
  run?: () => void | Promise<void>;
}

interface SuggestionState {
  token: SuggestionToken;
  items: SuggestionItem[];
  index: number;
}

export interface ChatPageProps {
  panelVisible: boolean;
  renderedPanelExtent: number;
  browserHostRef: RefObject<HTMLDivElement | null>;
  bottomEdge: PaneEdgeState;
}

function basename(path: string): string {
  return path.split("/").filter(Boolean).pop() || path;
}

function dirname(path: string): string {
  const parts = path.split("/");
  parts.pop();
  return parts.join("/");
}

export default function ChatPage({ panelVisible, renderedPanelExtent, browserHostRef, bottomEdge }: ChatPageProps) {
  const store = useAppStore();
  const {
    lang, mode, connected, connectErr, workspace, home, libraryItems, msgs, draft, busy,
    attachments, queuedPrompts, pendingApproval, permissionMode, effort, model, modelChoice, modelReasoningEfforts, allModels,
    historyLoading,
    sendShortcut, followUpMode, showFullWarn, activeSession, ephemeralDraft,
    sessions, settingsOpen, showTerminalPanelControl, rightOpen, terminalPosition, remoteCoreEndpoint,
    coreReadOnly, coreBannerText, coreReconnecting, patch, showToast,
  } = store;
  const T = (zh: string) => t(zh, lang);
  const activeWorkspace = workspace || home;
  const activeRow = sessions.find((session) => session.id === activeSession);
  const homeSuggestions = libraryItems.slice(0, 4);
  const canCompose = !coreReadOnly && Boolean(draft.trim() || attachments.length > 0);
  const connectionBanner = coreBannerText
    || (!connected && connectErr ? t("KL Core 连接失败：{0}", lang, [connectErr]) : "");

  const composerRef = useRef<HTMLTextAreaElement | null>(null);
  const suggestionTokenRef = useRef<SuggestionToken | null>(null);
  const speakingRef = useRef<{ index: number; label: string } | null>(null);
  const shareTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const titleButtonRef = useRef<HTMLButtonElement | null>(null);
  const summaryButtonRef = useRef<HTMLButtonElement | null>(null);
  const overflowButtonRef = useRef<HTMLButtonElement | null>(null);
  const permissionButtonRef = useRef<HTMLButtonElement | null>(null);
  const reasoningButtonRef = useRef<HTMLButtonElement | null>(null);

  const [permOpen, setPermOpen] = useState(false);
  const [modelOpen, setModelOpen] = useState(false);
  const [effortPreview, setEffortPreview] = useState<{ effort: string; fraction: number; immediate: boolean } | null>(null);
  const [titleMenu, setTitleMenu] = useState(false);
  const [overflowOpen, setOverflowOpen] = useState(false);
  const [summaryOpen, setSummaryOpen] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [renameText, setRenameText] = useState("");
  const [editIndex, setEditIndex] = useState<number | null>(null);
  const [suggestion, setSuggestion] = useState<SuggestionState | null>(null);
  const [dragActive, setDragActive] = useState(false);
  const [speakingIndex, setSpeakingIndex] = useState<number | null>(null);
  const [shareCopied, setShareCopied] = useState(false);
  const permPresence = usePresence(permOpen, 100);
  const titlePresence = usePresence(titleMenu, 100);
  const overflowPresence = usePresence(overflowOpen, 100);
  const summaryPresence = usePresence(summaryOpen, 100);
  const suggestionPresence = usePresence(Boolean(suggestion), 100);
  const renderedSuggestion = useCachedValue(suggestion, Boolean(suggestion));

  const selectedModel = useMemo(
    () => selectedComposerModel(allModels, modelChoice),
    [allModels, modelChoice],
  );
  const modelOptions = useMemo(() => composerModelOptions(allModels), [allModels]);
  const modelLabel = resolveComposerModelLabel(allModels, modelChoice, model, T("模型"));
  const effortIds = useMemo(() => {
    const saved = modelReasoningEfforts[modelChoice.toLowerCase()];
    return resolveComposerEfforts(
      selectedModel?.reasoningEfforts,
      selectedModel?.reasoningEffort,
      saved ?? (effort || undefined),
    ).ids;
  }, [effort, modelChoice, modelReasoningEfforts, selectedModel]);
  const currentEffort = useMemo(() => {
    const saved = modelReasoningEfforts[modelChoice.toLowerCase()];
    return resolveComposerEfforts(
      selectedModel?.reasoningEfforts,
      selectedModel?.reasoningEffort,
      saved ?? (effort || undefined),
    ).current;
  }, [effort, modelChoice, modelReasoningEfforts, selectedModel]);
  const effortIndex = Math.max(0, effortIds.indexOf(currentEffort));
  const effortFraction = effortIds.length > 1 ? effortIndex / (effortIds.length - 1) : 0;
  const shownEffort = effortPreview?.effort ?? currentEffort;
  const shownEffortFraction = effortPreview?.fraction ?? effortFraction;
  const animatedEffortFraction = useTweenedNumber(
    shownEffortFraction,
    effortPreview?.immediate || !store.motionOn ? 0 : 260,
  );
  const effortColor = blendHex(
    activeAccent(store),
    store.effectiveTheme === "light" ? "#7C3AED" : "#9333EA",
    Math.pow(Math.max(0, Math.min(1, animatedEffortFraction)), 0.8),
  );
  const title = activeRow?.title || T("新会话");
  const usage = activeRow
    ? { input: activeRow.inputTokens ?? 0, output: activeRow.outputTokens ?? 0, cost: activeRow.costUsd ?? 0 }
    : null;
  const summary = useMemo(() => conversationSummary(msgs), [msgs]);
  const summaryLines = useMemo(() => {
    const lines = [t("{0} 轮 · {1} 条消息", lang, [summary.turns, summary.replies])];
    if (usage && (usage.input > 0 || usage.output > 0)) {
      lines.push(`tokens ${usage.input}/${usage.output}${usage.cost > 0 ? ` · $${usage.cost.toFixed(6)}` : ""}`);
    }
    if (summary.totalDurationMs > 0) lines.push(t("总用时 {0}", lang, [formatDuration(summary.totalDurationMs)]));
    return lines;
  }, [lang, summary, usage]);

  const runSlash = (label: string): (() => void | Promise<void>) | undefined => {
    switch (label) {
      case "new": return () => newSession(false);
      case "compact": return () => compactActiveSession();
      case "fork": return () => forkActiveSession();
      case "settings": return () => useAppStore.getState().openSettings();
      case "plugins": return () => useAppStore.getState().patch({ page: "plugins", settingsOpen: false });
      case "library": return () => useAppStore.getState().patch({ page: "library", settingsOpen: false });
      case "projects": return () => useAppStore.getState().patch({ page: "projects", settingsOpen: false });
      case "doctor": return async () => {
        const result = await runDoctor();
        const state = useAppStore.getState();
        if (state.doctorError) {
          showToast(t("诊断失败：{0}", state.lang, [state.doctorError]), true);
          return;
        }
        const summary = asRecord(result).ok === true ? T("诊断通过。") : T("诊断发现问题。");
        const version = str(asRecord(result), "core_version", "coreVersion");
        showToast(version ? `${summary} Core ${version}` : summary);
      };
      case "review": return () => { useAppStore.getState().openSettings("CodeReview"); return runReview(); };
      default: return undefined;
    }
  };

  const slashCommands = useMemo<SuggestionItem[]>(() => {
    const defs: Array<[string, string]> = [
      ["new", T("新建会话")], ["compact", T("压缩当前会话的上下文")], ["fork", T("把当前会话复制为分支")],
      ["settings", T("打开设置")], ["plugins", T("打开插件页")], ["library", T("打开资料库")],
      ["projects", T("打开项目页")], ["doctor", T("运行 KL Core 诊断")], ["review", T("运行代码审查")],
    ];
    return defs.map(([label, detail]) => ({ key: label, label, detail, run: runSlash(label) }));
  }, [lang]); // eslint-disable-line react-hooks/exhaustive-deps

  const refreshSuggestions = (text: string, caret: number): void => {
    const token = findSuggestionToken(text, caret);
    suggestionTokenRef.current = token;
    if (!token) {
      setSuggestion(null);
      return;
    }
    if (token.trigger === "/") {
      const query = token.query.trim().toLowerCase();
      const items = slashCommands.filter((item) => !query
        || item.label.toLowerCase().includes(query)
        || item.detail.toLowerCase().includes(query));
      setSuggestion({ token, items, index: items.length ? 0 : -1 });
      return;
    }
    const root = workspace || home;
    if (!root) {
      setSuggestion({ token, items: [], index: -1 });
      return;
    }
    void loadWorkspaceFiles(root).then((files) => {
      const current = suggestionTokenRef.current;
      if (!current || current.trigger !== "@" || current.start !== token.start || current.query !== token.query) return;
      const items = filterSuggestionPaths(files, token.query, 40).map((path) => ({
        key: path,
        label: basename(path),
        detail: dirname(path) || T("根目录"),
        insert: `@${path}`,
      }));
      setSuggestion({ token, items, index: items.length ? 0 : -1 });
    });
  };

  const commitSuggestion = (item: SuggestionItem): void => {
    const current = suggestion;
    if (!current) return;
    if (item.run) {
      const before = draft.slice(0, current.token.start).replace(/\s+$/, "");
      patch({ draft: before });
      setSuggestion(null);
      suggestionTokenRef.current = null;
      void item.run();
      return;
    }
    const next = replaceSuggestionToken(draft, current.token.end, item.insert ?? item.label);
    patch({ draft: next.text });
    setSuggestion(null);
    suggestionTokenRef.current = null;
    requestAnimationFrame(() => {
      composerRef.current?.focus();
      composerRef.current?.setSelectionRange(next.caret, next.caret);
    });
  };

  const submit = async (): Promise<void> => {
    if (!canCompose || (busy && followUpMode !== "queue")) return;
    const options = editIndex !== null
      ? { replaceFromIndex: editIndex, rewindFromSeq: msgs[editIndex]?.seq }
      : undefined;
    setEditIndex(null);
    setSuggestion(null);
    suggestionTokenRef.current = null;
    await sendCurrent(options);
    focusComposer();
  };

  useLayoutEffect(() => {
    const el = composerRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = Math.min(180, Math.max(45, el.scrollHeight)) + "px";
  }, [draft]);



  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void getCurrentWebview().onDragDropEvent((event) => {
      if (cancelled) return;
      const payload = event.payload;
      if (payload.type === "enter" || payload.type === "over") {
        setDragActive(true);
      } else if (payload.type === "drop") {
        setDragActive(false);
        if (payload.paths.length) void attachFiles(payload.paths);
      } else {
        setDragActive(false);
      }
    }).then((cleanup) => { if (cancelled) cleanup(); else unlisten = cleanup; }).catch(() => undefined);
    return () => { cancelled = true; unlisten?.(); };
  }, []);

  useEffect(() => {
    const onClick = (event: MouseEvent) => {
      const target = event.target as HTMLElement;
      if (!target.closest(".composer")) {
        setPermOpen(false);
        setModelOpen(false);
        setSuggestion(null);
        suggestionTokenRef.current = null;
      }
      if (!target.closest(".chat-head") && !target.closest(".conversation-summary")) {
        setTitleMenu(false);
        setOverflowOpen(false);
        setSummaryOpen(false);
      }
    };
    document.addEventListener("mousedown", onClick);
    return () => document.removeEventListener("mousedown", onClick);
  }, []);

  useEffect(() => {
    const onBlur = () => {
      setSuggestion(null);
      setDragActive(false);
      setPermOpen(false);
      setModelOpen(false);
      setTitleMenu(false);
      setOverflowOpen(false);
      setSummaryOpen(false);
    };
    window.addEventListener("blur", onBlur);
    return () => window.removeEventListener("blur", onBlur);
  }, []);
  useEffect(() => {
    if (!permOpen && !modelOpen && !titleMenu && !overflowOpen && !summaryOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      const returnFocus = permOpen
        ? permissionButtonRef.current
        : modelOpen
          ? reasoningButtonRef.current
          : titleMenu
            ? titleButtonRef.current
            : summaryOpen
              ? summaryButtonRef.current
              : overflowButtonRef.current;
      setPermOpen(false);
      setModelOpen(false);
      setTitleMenu(false);
      setOverflowOpen(false);
      setSummaryOpen(false);
      returnFocus?.focus();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [modelOpen, overflowOpen, permOpen, summaryOpen, titleMenu]);

  useEffect(() => {
    if (!modelOpen) setEffortPreview(null);
  }, [modelOpen]);

  useEffect(() => {
    if (!selectedModel && allModels.length === 0) return;
    const state = useAppStore.getState();
    const saved = state.modelReasoningEfforts[state.modelChoice.toLowerCase()];
    const resolved = resolveComposerEfforts(
      selectedModel?.reasoningEfforts,
      selectedModel?.reasoningEffort,
      saved ?? (state.effort || undefined),
    );
    const next = effortStateValue(resolved.current);
    if (state.effort !== next) state.patch({ effort: next });
  }, [allModels.length, modelChoice, selectedModel]);

  useEffect(() => () => {
    if (shareTimerRef.current) clearTimeout(shareTimerRef.current);
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void onTtsEnded((event) => {
      if (speakingRef.current?.label !== event.label) return;
      speakingRef.current = null;
      setSpeakingIndex(null);
    }).then((cleanup) => {
      if (cancelled) cleanup();
      else unlisten = cleanup;
    }).catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
      if (speakingRef.current) {
        speakingRef.current = null;
        void ttsStop().catch(() => undefined);
      }
    };
  }, []);

  useEffect(() => {
    if (!speakingRef.current) return;
    speakingRef.current = null;
    setSpeakingIndex(null);
    void ttsStop().catch(() => undefined);
  }, [activeSession]);

  const copyText = async (value: string): Promise<boolean> => {
    try {
      await navigator.clipboard.writeText(value);
      showToast(T("已复制"));
      return true;
    } catch (error) {
      showToast(errText(error), true);
      return false;
    }
  };

  const beginEdit = (index: number, message: Msg): void => {
    if (busy) return;
    setEditIndex(index);
    patch({ draft: collapseAttachmentPrompt(message.text), attachments: [] });
    setSuggestion(null);
    suggestionTokenRef.current = null;
    globalThis.setTimeout(() => {
      composerRef.current?.focus();
      composerRef.current?.setSelectionRange(composerRef.current.value.length, composerRef.current.value.length);
    }, 20);
  };

  const resendFrom = (index: number, message: Msg): void => {
    if (busy) return;
    const display = collapseAttachmentPrompt(message.text);
    void sendPrompt(display, [], {
      replaceFromIndex: index,
      rewindFromSeq: message.seq,
      modelPrompt: message.apiText || display,
    });
  };

  const regenerateFrom = (assistantIndex: number): void => {
    if (busy) return;
    for (let index = Math.min(assistantIndex, msgs.length - 1); index >= 0; index -= 1) {
      if (msgs[index].role === "user") {
        resendFrom(index, msgs[index]);
        return;
      }
    }
  };

  const toggleReadAloud = (index: number, message: Msg): void => {
    if (speakingRef.current?.index === index) {
      speakingRef.current = null;
      setSpeakingIndex(null);
      void ttsStop().catch(() => undefined);
      return;
    }
    if (!message.text.trim()) return;
    const label = `tts-${activeSession ?? "draft"}-${index}-${Date.now()}`;
    speakingRef.current = { index, label };
    setSpeakingIndex(index);
    void ttsSpeak(message.text, label).catch((error) => {
      if (speakingRef.current?.label === label) {
        speakingRef.current = null;
        setSpeakingIndex(null);
      }
      showToast(errText(error), true);
    });
  };

  const selectComposerModel = (id: string): void => {
    const state = useAppStore.getState();
    const model = selectedComposerModel(state.allModels, id);
    const resolved = resolveComposerEfforts(
      model?.reasoningEfforts,
      model?.reasoningEffort,
      state.modelReasoningEfforts[id.toLowerCase()],
    );
    state.patch({ modelChoice: id, effort: effortStateValue(resolved.current) });
    setModelOpen(false);
  };

  const selectComposerEffort = (selected: string): void => {
    const state = useAppStore.getState();
    const key = state.modelChoice.toLowerCase();
    state.patch({
      effort: effortStateValue(selected),
      modelReasoningEfforts: key
        ? { ...state.modelReasoningEfforts, [key]: selected }
        : state.modelReasoningEfforts,
    });
  };

  const toggleLiked = (index: number): void => {
    const copy = [...msgs];
    copy[index] = { ...copy[index], liked: !copy[index].liked };
    patch({ msgs: copy });
  };

  const renderHeader = () => {
    if (msgs.length === 0) return null;
    return (
      <div className="chat-head">
        <div className="chat-title-wrap">
          {renaming ? (
            <input
              className="text-input chat-rename"
              autoFocus
              value={renameText}
              onChange={(event) => setRenameText(event.target.value)}
              onBlur={() => setRenaming(false)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && activeRow) {
                  void renameSession(activeRow, renameText).then((ok) => { if (ok) setRenaming(false); });
                } else if (event.key === "Escape") {
                  setRenaming(false);
                }
              }}
            />
          ) : (
            <button ref={titleButtonRef} className="chat-title" onClick={() => { setTitleMenu((open) => !open); setOverflowOpen(false); setSummaryOpen(false); }}>
              <Icon name="folder" size={14} />
              <span>{title}</span>
              <Icon name="chevD" size={8} />
            </button>
          )}
          {(titleMenu || titlePresence.mounted) && (
            <div className={"menu-pop chat-title-menu" + (titlePresence.closing ? " closing" : "")}>
              <button className="menu-item" disabled={!activeRow} onClick={() => { setTitleMenu(false); setRenaming(true); setRenameText(title); }}>{T("重命名当前会话")}</button>
              <button className="menu-item" onClick={() => { setTitleMenu(false); void forkActiveSession(); }}>{T("复制为新会话（分支）")}</button>
              <button className="menu-item" onClick={() => { setTitleMenu(false); void compactActiveSession(); }}>{T("压缩上下文")}</button>
              <div className="menu-sep" />
              <button
                className="menu-item danger"
                disabled={!activeRow}
                onClick={() => { const row = activeRow; setTitleMenu(false); if (row) openSessionDeleteDialog(row); }}
              >{T("删除当前会话")}</button>
            </div>
          )}
        </div>

        <div className="chat-head-actions">
          <div className="chat-overflow-wrap">
            <button
              ref={overflowButtonRef}
              className="icon-btn"
              title={T("会话操作")}
              aria-label={T("会话操作")}
              onClick={() => { setOverflowOpen((open) => !open); setTitleMenu(false); setSummaryOpen(false); }}
            ><Icon name="dots" size={14} /></button>
            {(overflowOpen || overflowPresence.mounted) && (
              <div className={"menu-pop chat-overflow-menu" + (overflowPresence.closing ? " closing" : "")}>
                <button className="menu-item" disabled={!activeRow} onClick={() => { setOverflowOpen(false); setRenaming(true); setRenameText(title); }}>{T("重命名当前会话")}</button>
                <button className="menu-item" onClick={() => { setOverflowOpen(false); void forkActiveSession(); }}>{T("复制为新会话（分支）")}</button>
                <button className="menu-item" onClick={() => { setOverflowOpen(false); void compactActiveSession(); }}>{T("压缩上下文")}</button>
                <button className="menu-item" onClick={() => { setOverflowOpen(false); void exportActiveSession(); }}>{T("导出为 Markdown…")}</button>
                <div className="menu-sep" />
                <button
                  className="menu-item danger"
                  disabled={!activeRow}
                  onClick={() => { const row = activeRow; setOverflowOpen(false); if (row) openSessionDeleteDialog(row); }}
                >{T("删除当前会话")}</button>
              </div>
            )}
          </div>
          <button
            className={"icon-btn share-btn" + (shareCopied ? " copied" : "")}
            title={T("复制会话")}
            aria-label={T("复制会话")}
            onClick={() => {
              void shareActiveSession().then((ok) => {
                if (!ok) return;
                setShareCopied(true);
                if (shareTimerRef.current) clearTimeout(shareTimerRef.current);
                shareTimerRef.current = setTimeout(() => {
                  shareTimerRef.current = null;
                  setShareCopied(false);
                }, 1200);
              });
            }}
          ><Icon name={shareCopied ? "check" : "share"} size={14} /></button>
          <div className="chat-summary-wrap">
            <button
              ref={summaryButtonRef}
              className={"icon-btn" + (summaryOpen ? " active" : "")}
              title={T("摘要")}
              aria-label={T("摘要")}
              onClick={() => { setSummaryOpen((open) => !open); setTitleMenu(false); setOverflowOpen(false); }}
            ><Icon name="sliders" size={14} /></button>
            {(summaryOpen || summaryPresence.mounted) && (
              <div className={"menu-pop conversation-summary" + (summaryPresence.closing ? " closing" : "")}>
                <div className="summary-title">{T("会话摘要")}</div>
                <div className="summary-lines">
                  {summaryLines.map((line) => <div key={line}>{line}</div>)}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    );
  };

  const emptyContent = (
    <div className="empty-hero">
      <span className="hero-icon"><Icon name="hero" size={48} /></span>
      {mode === "chat" ? (
        <h1>{T("我们要做什么?")}</h1>
      ) : (
        <h1>
          {T("我们应该在")}
          <button className="ws-name-link" title={T("切换工作区")} onClick={() => void openWorkspaceDialog()}>
            {activeWorkspace.split(/[/\\]/).filter(Boolean).pop() || "kl"}
          </button>
          {T("中做些什么?")}
        </h1>
      )}
      {homeSuggestions.length > 0 && (
        <div className="hero-suggestions">
          {homeSuggestions.map((item) => {
            const title = libraryTitle(item, T("未命名条目"));
            return (
              <button
                key={item.id}
                className="chip suggest-chip"
                title={title}
                onClick={() => {
                  patch({ draft: draft.trim() ? `${draft}\n${item.content}` : item.content });
                  showToast(T("已插入输入框"));
                  globalThis.setTimeout(() => composerRef.current?.focus(), 20);
                }}
              >{title}</button>
            );
          })}
        </div>
      )}
      {!connected && <p>{connectErr || T("连接中…")}</p>}
    </div>
  );

  return (
    <div className={"page chat-page" + (msgs.length === 0 ? " empty" : "") + (mode === "chat" ? " chat-mode" : " work-mode")} data-dock={terminalPosition}>
      {showTerminalPanelControl && !settingsOpen && !remoteCoreEndpoint.trim() && (
        <button
          className={"chat-panel-toggle icon-btn header-action" + (rightOpen ? " active" : "")}
          title={T("切换侧边面板")}
          aria-label={T("切换侧边面板")}
          aria-pressed={rightOpen}
          onClick={() => toggleRightPanel()}
        ><Icon name="panelRight" size={14} /></button>
      )}
      {dragActive && <div className="chat-drop-overlay"><Icon name="paperclip" size={24} /><span>{T("松开以添加附件")}</span></div>}
      {renderHeader()}
      <div className="chat-content">
      <Transcript
        msgs={msgs}
        lang={lang}
        busy={busy}
        historyLoading={historyLoading}
        pendingApproval={pendingApproval}
        speakingIndex={speakingIndex}
        emptyContent={emptyContent}
        onCopy={copyText}
        onEdit={beginEdit}
        onResend={resendFrom}
        onRegenerate={regenerateFrom}
        onToggleLiked={toggleLiked}
        onReadAloud={toggleReadAloud}
        onRespondApproval={respondApproval}
        T={T}
      />
      {pendingApproval && !msgs.some((message) => message.action === "approval" && (!message.actionId || message.actionId === pendingApproval.approval_id)) && (
        <div className="approval-bar">
          <span className="grow">{pendingApproval.summary || T("允许")}</span>
          <button className="small-btn" onClick={() => void respondApproval("deny")}>{T("拒绝")}</button>
          <button className="small-btn" onClick={() => void respondApproval("allow_session")}>{T("本会话允许")}</button>
          <button className="small-btn light" onClick={() => void respondApproval("allow")}>{T("允许一次")}</button>
        </div>
      )}

      </div>

      {!settingsOpen && bottomEdge.active && (
        <div
          className="resize-edge bottom chat-bottom-splitter"
          data-open={bottomEdge.open ? "true" : "false"}
          data-dragging={bottomEdge.dragging ? "true" : "false"}
          data-suppress={bottomEdge.suppressHover ? "true" : "false"}
          title={T("拖动调整底部面板")}
          role="separator"
          aria-orientation="horizontal"
          aria-label={T("拖动调整底部面板")}
          {...bottomEdge.handlers}
        >
          <div className="resize-line" />
        </div>
      )}

      <RightPanel
        panelVisible={panelVisible}
        renderedExtent={renderedPanelExtent}
        position={terminalPosition}
        browserHostRef={browserHostRef}
      />

      <div className="composer-wrap">
        <div className="composer-col">
          {queuedPrompts.length > 0 && (
            <div className="queue-strip">
              <div className="queue-label"><Icon name="queue" size={12} /><span>{T("已排队")} {queuedPrompts.length} {T("条；回复完成后自动发送")}</span></div>
              <div className="queue-items">
                {queuedPrompts.map((item, index) => (
                  <span key={index} className="chip">
                    <span>{item.prompt.slice(0, 42) || item.attachments[0]?.name || T("附件")}</span>
                    <button
                      aria-label={T("移除")}
                      onClick={() => patch({ queuedPrompts: queuedPrompts.filter((_, itemIndex) => itemIndex !== index) })}
                    ><Icon name="x" size={10} /></button>
                  </span>
                ))}
              </div>
            </div>
          )}
          {editIndex !== null && (
            <div className="edit-strip">
              <Icon name="compose" size={12} />
              <span>{T("正在编辑消息：发送后会替换这条消息及其后的回复。工具的改动不会被撤销。")}</span>
              <button className="linkish" onClick={() => { setEditIndex(null); patch({ draft: "" }); }}>
                {T("取消编辑")}
              </button>
            </div>
          )}
          {coreBannerText && (
            <div className="core-banner" role="alert">
              <Icon name="alert" size={14} />
              <span className="grow">{coreBannerText}</span>
              <button
                className="small-btn"
                disabled={coreReconnecting}
                onClick={() => void (coreReadOnly ? takeOverCoreWrite() : reconnectCurrentCore())}
              >{coreReadOnly ? T("接管写入") : T("重试")}</button>
            </div>
          )}
          {showFullWarn && (
            <div className="fullwarn-card">
              <Icon name="alert" size={18} />
              <div className="grow">
                <div className="ttl">{T("完整访问权限已开启")}</div>
                <div className="sub2">{T("KL 可以在未经你批准的情况下编辑任何文件，并通过互联网访问权限运行命令。这会增加数据丢失、信息暴露和意外更改的风险。了解更多关于风险升高的信息。")}</div>
              </div>
              <button className="small-btn light" onClick={() => dismissFullAccessWarning(true)}>{T("不再显示")}</button>
              <button className="icon-btn" style={{ width: 26, height: 26 }} onClick={() => dismissFullAccessWarning(false)}><Icon name="x" size={12} /></button>
            </div>
          )}
          {msgs.length === 0 && (
            <div className="composer-strip">
              <button
                className={mode === "chat" ? "strip-btn" : "strip-workspace"}
                title={activeWorkspace}
                onClick={() => void openWorkspaceDialog()}
              >
                <Icon name="folder" size={16} /><span>{activeWorkspace.split(/[/\\]/).filter(Boolean).pop() || T("工作区")}</span>
              </button>
              {mode === "chat" && (
                <button className="strip-btn" onClick={() => patch({ page: "plugins", settingsOpen: false })}>
                  <Icon name="railPlugin" size={16} /><span>{T("插件")}</span>
                </button>
              )}
            </div>
          )}

          <div
            className="composer"
            onDragOver={(event) => { event.preventDefault(); setDragActive(true); }}
            onDragLeave={() => setDragActive(false)}
            onDrop={(event) => {
              event.preventDefault();
              setDragActive(false);
              const paths = Array.from(event.dataTransfer.files)
                .map((file) => (file as File & { path?: string }).path)
                .filter((path): path is string => Boolean(path));
              if (paths.length) void attachFiles(paths);
            }}
          >
            {(suggestion || suggestionPresence.mounted) && renderedSuggestion && (
              <div className={"composer-suggestions" + (suggestionPresence.closing ? " closing" : "")} role="listbox">
                <div className="suggestion-head">{renderedSuggestion.token.trigger === "/" ? T("命令") : T("文件")}</div>
                <div className="suggestion-list">
                  {renderedSuggestion.items.length === 0 && <div className="suggestion-empty">{T("没有匹配项")}</div>}
                  {renderedSuggestion.items.map((item, index) => (
                    <button
                      key={item.key}
                      role="option"
                      aria-selected={index === renderedSuggestion.index}
                      className={"suggestion-row" + (index === renderedSuggestion.index ? " active" : "")}
                      onMouseEnter={() => setSuggestion((current) => current ? { ...current, index } : current)}
                      onClick={() => commitSuggestion(item)}
                    >
                      <span className="suggestion-label">{item.label}</span>
                      <span className="suggestion-detail">{item.detail}</span>
                    </button>
                  ))}
                </div>
                <div className="suggestion-foot">{T("↑↓ 选择 · Enter 确认 · Esc 关闭")}</div>
              </div>
            )}
            {attachments.length > 0 && (
              <div className="attachment-row">
                {attachments.map((attachment) => (
                  <span key={attachment.path} className="chip">
                    <Icon name="paperclip" size={11} />
                    <span>{attachment.name}</span>
                    <button title={T("移除附件")} aria-label={T("移除附件")} onClick={() => removeAttachment(attachment.path)}><Icon name="x" size={10} /></button>
                  </span>
                ))}
              </div>
            )}
            <textarea
              ref={composerRef}
              rows={1}
              value={draft}
              placeholder={queuedPrompts.length > 0
                ? `${T("已排队")} ${queuedPrompts.length} ${T("条；回复完成后自动发送")}`
                : msgs.length === 0
                  ? (mode === "chat" ? T("使用 Chat") : T("随心输入"))
                  : (mode === "chat" ? T("和 kl 一起聊天") : T("和 kl 一起工作"))}
              onChange={(event) => {
                const next = event.target.value;
                patch({ draft: next });
                refreshSuggestions(next, event.target.selectionStart ?? next.length);
              }}
              onKeyDown={(event: ReactKeyboardEvent<HTMLTextAreaElement>) => {
                if (suggestion) {
                  if (suggestion.items.length > 0) {
                    if (event.key === "ArrowDown") {
                      event.preventDefault();
                      setSuggestion({ ...suggestion, index: (suggestion.index + 1) % suggestion.items.length });
                      return;
                    }
                    if (event.key === "ArrowUp") {
                      event.preventDefault();
                      setSuggestion({ ...suggestion, index: (suggestion.index - 1 + suggestion.items.length) % suggestion.items.length });
                      return;
                    }
                    if (event.key === "Enter" || event.key === "Tab") {
                      event.preventDefault();
                      commitSuggestion(suggestion.items[Math.max(0, suggestion.index)]);
                      return;
                    }
                  }
                  if (event.key === "Escape") {
                    event.preventDefault();
                    setSuggestion(null);
                    suggestionTokenRef.current = null;
                    return;
                  }
                }
                if (event.key === "Escape" && editIndex !== null) {
                  setEditIndex(null);
                  patch({ draft: "" });
                  return;
                }
                if (event.key !== "Enter") return;
                const ctrl = event.ctrlKey || event.metaKey;
                const shouldSend = ctrl || (sendShortcut === "enter" && !event.shiftKey && !event.altKey);
                if (shouldSend) {
                  event.preventDefault();
                  void submit();
                }
              }}
              onPaste={(event) => {
                const paths = Array.from(event.clipboardData.files)
                  .map((file) => (file as File & { path?: string }).path)
                  .filter((path): path is string => Boolean(path));
                if (paths.length) {
                  event.preventDefault();
                  void attachFiles(paths);
                }
              }}
            />
            <div className="composer-bar">
              <button className="cbtn cbtn-icon" title={T("添加文本或代码附件")} aria-label={T("添加文本或代码附件")} onClick={() => void pickAttachments()}>
                <Icon name="plus" size={14} strokeWidth={1.5} />
              </button>
              <div className="composer-anchor perm">
                <button
                  ref={permissionButtonRef}
                  className="cbtn"
                  title={T("权限模式")}
                  onClick={() => { setPermOpen((open) => !open); setModelOpen(false); }}
                >
                  <span>
                    {permissionMode === "full" ? T("完全访问") : permissionMode === "auto" ? T("帮我批准") : T("请求批准")}
                  </span>
                </button>
                {(permOpen || permPresence.mounted) && (
                  <div className={"menu-pop perm-flyout" + (permPresence.closing ? " closing" : "")}>
                    <div className="perm-head">
                      <span>{T("应如何批准操作？")}</span>
                      <button className="linkish" onClick={() => { setPermOpen(false); useAppStore.getState().openSettings("General"); }}>{T("了解更多")}</button>
                    </div>
                    {([
                      { code: "ask" as const, icon: "shield" as IconName, title: T("请求批准"), desc: T("编辑外部文件和使用互联网时始终询问") },
                      { code: "auto" as const, icon: "clock" as IconName, title: T("帮我批准"), desc: T("仅对检测到的风险操作请求批准") },
                      { code: "full" as const, icon: "alert" as IconName, title: T("完全访问"), desc: T("可不受限制地访问互联网和你电脑上的任何文件") },
                    ]).map((option) => (
                      <button
                        key={option.code}
                        className={"perm-row" + (permissionMode === option.code ? " sel" : "")}
                        onClick={() => { void setPermissionMode(option.code); setPermOpen(false); }}
                      >
                        <Icon name={option.icon} size={18} />
                        <span className="grow"><span className="ttl">{option.title}</span><span className="sub2">{option.desc}</span></span>
                        {permissionMode === option.code && <span style={{ color: "var(--warn)" }}><Icon name="check" size={14} strokeWidth={1.7} /></span>}
                      </button>
                    ))}
                  </div>
                )}
              </div>
              <span style={{ flex: 1 }} />
              <div className="composer-anchor">
                <button
                  ref={reasoningButtonRef}
                  className={"cbtn reasoning-chip" + (modelOpen ? " open" : "")}
                  title={T("模型与推理强度")}
                  aria-expanded={modelOpen}
                  onClick={() => { setModelOpen((open) => !open); setPermOpen(false); }}
                >
                  <span className="reasoning-chip-states">
                    <span className="reasoning-chip-selection">
                      <span className="reasoning-chip-model">{modelLabel}</span>
                      <span className="chip-effort" style={{ color: effortColor }}>{shownEffort}</span>
                    </span>
                    <span className="reasoning-chip-open-label">{T("选择模型与强度")}</span>
                  </span>
                </button>
                <ComposerModelFlyout
                  open={modelOpen}
                  models={allModels}
                  modelChoice={modelChoice}
                  modelLabel={modelLabel}
                  efforts={effortIds}
                  currentEffort={currentEffort}
                  onSelectModel={selectComposerModel}
                  onSelectEffort={selectComposerEffort}
                  onPreviewEffort={(effort, fraction, immediate) => {
                    setEffortPreview(effort && typeof fraction === "number"
                      ? { effort, fraction, immediate: immediate === true }
                      : null);
                  }}
                  T={T}
                />
              </div>

              {busy && (
                <button className="stop-btn" title={T("停止生成")} aria-label={T("停止生成")} onClick={() => void stopTurn()}>
                  <Icon name="square" size={12} strokeWidth={2.4} />
                </button>
              )}
              {busy && followUpMode === "queue" && canCompose && (
                <button className="send-btn ready" title={T("排队发送；当前回复完成后自动发送")} aria-label={T("排队发送；当前回复完成后自动发送")} onClick={() => void submit()}>
                  <Icon name="queue" size={13} strokeWidth={1.9} />
                </button>
              )}
              {!busy && (
                <button
                  className={"send-btn" + (canCompose ? " ready" : "")}
                  disabled={!canCompose}
                  title={T("发送 Ctrl+Enter")}
                  aria-label={T("发送 Ctrl+Enter")}
                  onClick={() => void submit()}
                >
                  <Icon name="arrowUp" size={13} strokeWidth={1.9} />
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

