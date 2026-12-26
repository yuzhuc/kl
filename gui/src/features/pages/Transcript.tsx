import {
  useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState,
  type KeyboardEvent as ReactKeyboardEvent, type PointerEvent as ReactPointerEvent, type ReactNode,
} from "react";
import Icon from "../../components/Icon";
import { useCachedValue, usePresence } from "../../components/Presence";
import { collapseAttachmentPrompt } from "../../domain/attachments";
import { formatDiffLines } from "../../domain/diff";
import {
  RULER_HOVER_RADIUS, RULER_TICK_WIDTH, conversationTurnIndexes, formatDuration, formatMessageTimestamp, formatTurnLabel, groupTranscriptMessages,
  isNearBottom, jumpTargetTop, nearestTickIndex, previewForTick, rulerSampleIndexes, rulerTickTone,
  rulerTickTops, rulerTickWidth, showTurnLabel, toolCommandForMessage, toolKindForMessage,
  turnDetailLines, turnTiming, type ActivityKind,
} from "../../domain/chatTranscript";
import { t, type Lang } from "../../i18n";
import type { Msg } from "../../lib/model";
import { useAppStore, type PendingApproval } from "../../state/appStore";
import MarkdownView from "./MarkdownView";

type Translator = (zh: string) => string;

export interface TranscriptProps {
  msgs: Msg[];
  lang: Lang;
  busy: boolean;
  historyLoading: boolean;
  pendingApproval: PendingApproval | null;
  speakingIndex: number | null;
  emptyContent?: ReactNode;
  onCopy: (text: string) => Promise<boolean>;
  onEdit: (index: number, message: Msg) => void;
  onResend: (index: number, message: Msg) => void;
  onRegenerate: (assistantIndex: number, message: Msg) => void;
  onToggleLiked: (index: number) => void;
  onReadAloud: (index: number, message: Msg) => void;
  onRespondApproval: (decision: "deny" | "allow_session" | "allow") => Promise<void>;
  T: Translator;
}

interface PreviewState {
  tickIndex: number;
  messageIndex: number;
  pointerY: number;
}

const STICKY_DISTANCE = 90;
const PREVIEW_CLOSE_MS = 160;

function formatClock(line: string, lang: Lang): string {
  if (lang === "en" && line.startsWith("tokens ")) return line;
  return line;
}

export default function Transcript({
  msgs, lang, busy, historyLoading, pendingApproval, speakingIndex, emptyContent,
  onCopy, onEdit, onResend, onRegenerate, onToggleLiked, onReadAloud, onRespondApproval, T,
}: TranscriptProps) {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const previewRef = useRef<HTMLDivElement | null>(null);
  const itemRefs = useRef<Array<HTMLDivElement | null>>([]);
  const stuckToBottomRef = useRef(true);
  const lastCountRef = useRef(msgs.length);
  const previewCloseRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const jumpHighlightTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const [viewportHeight, setViewportHeight] = useState(0);
  const [atTop, setAtTop] = useState(true);
  const [showJump, setShowJump] = useState(false);
  const [focused, setFocused] = useState(false);
  const [waveIndex, setWaveIndex] = useState(-1);
  const [selectedIndex, setSelectedIndex] = useState(-1);
  const [currentIndex, setCurrentIndex] = useState(-1);
  const [keyboardIndex, setKeyboardIndex] = useState(-1);
  const [preview, setPreview] = useState<PreviewState | null>(null);
  const [previewTop, setPreviewTop] = useState(8);
  const [menuIndex, setMenuIndex] = useState<number | null>(null);
  const menuPresence = usePresence(Boolean(menuIndex), 100);
  const renderedMenuIndex = useCachedValue(menuIndex, Boolean(menuIndex));
  const [expandedDurations, setExpandedDurations] = useState<Record<number, boolean>>({});
  const [jumpHighlightIndex, setJumpHighlightIndex] = useState(-1);
  const [copiedIndex, setCopiedIndex] = useState<number | null>(null);

  const rows = useMemo(() => groupTranscriptMessages(msgs), [msgs]);
  const turnTargets = useMemo(() => conversationTurnIndexes(msgs), [msgs]);
  const tickTargets = useMemo(
    () => rulerSampleIndexes(turnTargets.length, viewportHeight).map((turnIndex) => turnTargets[turnIndex]),
    [turnTargets, viewportHeight],
  );
  const tickTops = useMemo(
    () => rulerTickTops(tickTargets.length, viewportHeight),
    [tickTargets.length, viewportHeight],
  );

  const lastAssistantIndex = useMemo(() => {
    for (let index = msgs.length - 1; index >= 0; index -= 1) {
      if (msgs[index].role === "assistant" && msgs[index].kind !== "reasoning" && msgs[index].text.trim()) return index;
    }
    return -1;
  }, [msgs]);

  const messageTop = useCallback((index: number): number => {
    const element = itemRefs.current[index];
    const scroll = scrollRef.current;
    if (!element || !scroll) return 0;
    return element.getBoundingClientRect().top - scroll.getBoundingClientRect().top + scroll.scrollTop;
  }, []);

  const findCurrentTick = useCallback((): number => {
    const scroll = scrollRef.current;
    if (!scroll || tickTargets.length === 0) return -1;
    let best = -1;
    let bestDistance = Number.POSITIVE_INFINITY;
    for (let index = 0; index < tickTargets.length; index += 1) {
      const distance = Math.abs(messageTop(tickTargets[index]) - scroll.scrollTop);
      if (distance < bestDistance) {
        bestDistance = distance;
        best = index;
      }
    }
    return best;
  }, [messageTop, tickTargets]);

  const syncScroll = useCallback(() => {
    const scroll = scrollRef.current;
    if (!scroll) return;
    const distance = scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight;
    setAtTop(scroll.scrollTop <= 1);
    setShowJump(msgs.length > 0 && !isNearBottom(scroll.scrollHeight, scroll.scrollTop, scroll.clientHeight));
    stuckToBottomRef.current = distance < STICKY_DISTANCE;
    setCurrentIndex(findCurrentTick());
  }, [findCurrentTick, msgs.length]);

  const clearPreviewTimer = useCallback(() => {
    if (previewCloseRef.current !== null) {
      globalThis.clearTimeout(previewCloseRef.current);
      previewCloseRef.current = null;
    }
  }, []);

  const hidePreview = useCallback(() => {
    clearPreviewTimer();
    setPreview(null);
    setWaveIndex(-1);
  }, [clearPreviewTimer]);

  const schedulePreviewClose = useCallback(() => {
    clearPreviewTimer();
    previewCloseRef.current = globalThis.setTimeout(() => {
      previewCloseRef.current = null;
      setPreview(null);
      setWaveIndex(-1);
    }, PREVIEW_CLOSE_MS);
  }, [clearPreviewTimer]);

  const showPreview = useCallback((index: number, pointerY: number) => {
    const scroll = scrollRef.current;
    if (!scroll || index < 0 || index >= tickTargets.length
      || scroll.scrollHeight <= scroll.clientHeight + 1) {
      hidePreview();
      return;
    }
    clearPreviewTimer();
    setWaveIndex(index);
    setKeyboardIndex(index);
    setPreview({ tickIndex: index, messageIndex: tickTargets[index], pointerY });
  }, [clearPreviewTimer, hidePreview, tickTargets]);

  const jumpToTick = useCallback((index: number) => {
    const scroll = scrollRef.current;
    const messageIndex = tickTargets[index];
    if (!scroll || messageIndex === undefined) return;
    scroll.scrollTop = jumpTargetTop(messageTop(messageIndex), scroll.scrollHeight, scroll.clientHeight);
    syncScroll();
    const userIndex = previewForTick(msgs, messageIndex).userIndex;
    if (jumpHighlightTimerRef.current) clearTimeout(jumpHighlightTimerRef.current);
    setJumpHighlightIndex(userIndex);
    if (userIndex >= 0) {
      jumpHighlightTimerRef.current = setTimeout(() => {
        jumpHighlightTimerRef.current = null;
        setJumpHighlightIndex(-1);
      }, 1600);
    }
    hidePreview();
  }, [hidePreview, messageTop, msgs, syncScroll, tickTargets]);

  useEffect(() => () => {
    clearPreviewTimer();
    if (jumpHighlightTimerRef.current) clearTimeout(jumpHighlightTimerRef.current);
    if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
  }, [clearPreviewTimer]);

  const copyMessage = useCallback((index: number, text: string) => {
    void onCopy(text).then((ok) => {
      if (!ok) return;
      if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
      setCopiedIndex(index);
      copyTimerRef.current = setTimeout(() => {
        copyTimerRef.current = null;
        setCopiedIndex(null);
      }, 1200);
    });
  }, [onCopy]);

  useLayoutEffect(() => {
    const wrap = wrapRef.current;
    if (!wrap) return;
    const measure = () => setViewportHeight(wrap.clientHeight);
    measure();
    const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    observer?.observe(wrap);
    return () => observer?.disconnect();
  }, []);

  useLayoutEffect(() => {
    const scroll = scrollRef.current;
    if (!scroll) return;
    const previousCount = lastCountRef.current;
    const switchedToEmpty = msgs.length === 0 && previousCount > 0;
    if (stuckToBottomRef.current || previousCount === 0 || switchedToEmpty) {
      scroll.scrollTop = scroll.scrollHeight;
      stuckToBottomRef.current = true;
    }
    lastCountRef.current = msgs.length;
    syncScroll();
  }, [busy, historyLoading, msgs.length, msgs[msgs.length - 1]?.text, syncScroll]);

  useEffect(() => {
    if (menuIndex === null) return;
    const close = (event: MouseEvent) => {
      if (!(event.target as HTMLElement).closest(".msg-more-wrap")) setMenuIndex(null);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      setMenuIndex(null);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [menuIndex]);

  useLayoutEffect(() => {
    if (!preview || !previewRef.current || !wrapRef.current) return;
    const height = previewRef.current.offsetHeight;
    const available = wrapRef.current.clientHeight;
    const next = Math.max(8, Math.min(preview.pointerY - height / 2, Math.max(8, available - height - 8)));
    setPreviewTop(next);
  }, [preview]);

  const previewData = useMemo(
    () => preview ? previewForTick(msgs, preview.messageIndex) : null,
    [msgs, preview],
  );

  const onRulerPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const index = nearestTickIndex(tickTops, event.clientY - rect.top, RULER_HOVER_RADIUS);
    if (index < 0) hidePreview();
    else showPreview(index, event.clientY - rect.top);
  };

  const onRulerPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const index = nearestTickIndex(tickTops, event.clientY - rect.top, RULER_HOVER_RADIUS);
    if (index < 0) return;
    event.preventDefault();
    event.currentTarget.focus();
    jumpToTick(index);
  };

  const onRulerKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (tickTops.length === 0) return;
    if (event.key === "ArrowUp" || event.key === "ArrowLeft"
      || event.key === "ArrowDown" || event.key === "ArrowRight") {
      const delta = event.key === "ArrowUp" || event.key === "ArrowLeft" ? -1 : 1;
      const next = keyboardIndex < 0
        ? 0
        : Math.max(0, Math.min(tickTops.length - 1, keyboardIndex + delta));
      event.preventDefault();
      setKeyboardIndex(next);
      showPreview(next, tickTops[next]);
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (keyboardIndex >= 0) jumpToTick(keyboardIndex);
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      hidePreview();
    }
  };

  const scrollToBottom = () => {
    const scroll = scrollRef.current;
    if (!scroll) return;
    scroll.scrollTop = scroll.scrollHeight;
    stuckToBottomRef.current = true;
    syncScroll();
  };

  return (
    <div className="transcript-wrap" ref={wrapRef}>
      <div
        className="chat-scroll"
        ref={scrollRef}
        tabIndex={0}
        role="region"
        aria-label={T("对话")}
        onScroll={syncScroll}
        onFocus={(event) => { if (event.currentTarget === event.target && document.documentElement.dataset.inputModality === "keyboard") setFocused(true); }}
        onBlur={(event) => { if (event.currentTarget === event.target) setFocused(false); }}
      >
        {msgs.length === 0 ? (
          historyLoading ? null : emptyContent
        ) : (
          <div className="msgs">
            {rows.map((row, rowIndex) => {
              if (row.type === "tool-group") {
                const groupRef = (node: HTMLDivElement | null) => {
                  for (const item of row.items) itemRefs.current[item.index] = node;
                };
                return (
                  <div
                    key={`tool-group-${row.kind}-${row.items[0]?.index ?? rowIndex}`}
                    ref={groupRef}
                    className="msg-block activity-group-block"
                    data-msg-index={row.items[0]?.index}
                  >
                    <ActivityGroup kind={row.kind} items={row.items.map((item) => item.message)} T={T} />
                  </div>
                );
              }
              const { index, message } = row;
              const ref = (node: HTMLDivElement | null) => { itemRefs.current[index] = node; };
              if (message.role === "user") {
                const showLabel = showTurnLabel(msgs, index);
                const timestamp = formatMessageTimestamp(message.timestamp ?? message.createdAt, lang);
                return (
                  <div
                    key={message.id ?? index}
                    ref={ref}
                    className={"msg-block user-block" + (jumpHighlightIndex === index ? " jump-highlight" : "")}
                    data-msg-index={index}
                  >
                    {showLabel && <div className="turn-label">{formatTurnLabel(message.timestamp, lang)}</div>}
                    <div className={"msg-user" + (jumpHighlightIndex === index ? " jump-highlight" : "")}>{collapseAttachmentPrompt(message.text)}</div>
                    <div className="msg-actions user-actions">
                      {timestamp && <span className="msg-time">{timestamp}</span>}
                      <button
                        className={"msg-action" + (copiedIndex === index ? " copied" : "")}
                        title={T(copiedIndex === index ? "已复制" : "复制")}
                        aria-label={T(copiedIndex === index ? "已复制" : "复制")}
                        onClick={() => copyMessage(index, collapseAttachmentPrompt(message.text))}
                      >
                        <Icon name={copiedIndex === index ? "check" : "copy"} size={13} />
                      </button>
                      <button className="msg-action" title={T("编辑")} disabled={busy} onClick={() => onEdit(index, message)}>
                        <Icon name="compose" size={13} />
                      </button>
                      <button className="msg-action" title={T("重新发送（会替换这条消息及其后的回复）")} aria-label={T("重新发送（会替换这条消息及其后的回复）")} disabled={busy} onClick={() => onResend(index, message)}>
                        <Icon name="refresh" size={13} />
                      </button>
                    </div>
                  </div>
                );
              }
              if (message.role === "tool") {
                return (
                  <div
                    key={message.id ?? message.toolCallId ?? index}
                    ref={ref}
                    className="msg-block tool-entry"
                    data-msg-index={index}
                  >
                    <ToolMessageView
                      message={message}
                      pendingApproval={pendingApproval}
                      T={T}
                      onRespond={onRespondApproval}
                    />
                  </div>
                );
              }
              if (message.kind === "reasoning") {
                return (
                  <div key={message.id ?? index} ref={ref} className="msg-block" data-msg-index={index}>
                    <ReasoningBox text={message.text} running={message.toolStatus === "running"} T={T} />
                  </div>
                );
              }

              const streaming = busy && index === msgs.length - 1 && !message.text;
              const timing = turnTiming(msgs, index);
              const showActions = Boolean(message.text.trim()) && !(busy && index === msgs.length - 1);
              const timestamp = formatMessageTimestamp(message.timestamp ?? message.createdAt, lang);
              const expanded = Boolean(expandedDurations[index]);
              const detailLines = expanded ? turnDetailLines(msgs, index, lang) : [];
              const isLatest = index === lastAssistantIndex;
              return (
                <div
                  key={message.id ?? index}
                  ref={ref}
                  className={"msg-block assistant-block" + (isLatest ? " latest" : "")}
                  data-msg-index={index}
                >
                  {streaming
                    ? <div className="typing-indicator"><span /><span /><span /></div>
                    : <div className="msg-ai markdown"><MarkdownView source={message.text} lang={lang} /></div>}
                  {!timing && message.meta && <div className="msg-meta">{message.meta}</div>}
                  {showActions && (
                    <div className="msg-actions assistant-actions">
                      <button
                        className={"msg-action" + (copiedIndex === index ? " copied" : "")}
                        title={T(copiedIndex === index ? "已复制" : "复制回复")}
                        aria-label={T(copiedIndex === index ? "已复制" : "复制回复")}
                        onClick={() => copyMessage(index, message.text)}
                      >
                        <Icon name={copiedIndex === index ? "check" : "copy"} size={13} />
                      </button>
                      <button
                        className={"msg-action" + (message.liked ? " active" : "")}
                        title={T("点赞")}
                        onClick={() => onToggleLiked(index)}
                      >
                        <Icon name="thumbUp" size={13} />
                      </button>
                      <button
                        className={"msg-action" + (speakingIndex === index ? " active speaking" : "")}
                        title={T("朗读")}
                        aria-pressed={speakingIndex === index}
                        onClick={() => onReadAloud(index, message)}
                      >
                        <Icon name="speaker" size={13} />
                      </button>
                      <div className="msg-more-wrap">
                        <button
                          className="msg-action"
                          title={T("更多")}
                          aria-label={T("更多")}
                          aria-expanded={menuIndex === index}
                          onClick={() => setMenuIndex(menuIndex === index ? null : index)}
                        >
                          <Icon name="dots" size={13} />
                        </button>
                        {renderedMenuIndex === index && (
                          <div className={"menu-pop ctx-menu msg-more-menu" + (menuPresence.closing ? " closing" : "")} role="menu">
                            <button className="menu-item" role="menuitem" onClick={() => { setMenuIndex(null); copyMessage(index, message.text); }}>
                              {T("复制回复")}
                            </button>
                            <button
                              className="menu-item"
                              role="menuitem"
                              disabled={busy}
                              onClick={() => { setMenuIndex(null); onRegenerate(index, message); }}
                            >
                              {T("重新生成（不会撤销已执行的工具改动）")}
                            </button>
                          </div>
                        )}
                      </div>
                      {timestamp && <span className="msg-time">{timestamp}</span>}
                    </div>
                  )}
                  {timing && (
                    <>
                      <button
                        className="turn-duration"
                        aria-expanded={expanded}
                        onClick={() => setExpandedDurations((current) => ({ ...current, [index]: !current[index] }))}
                      >
                        {t("用时 {0}", lang, [formatDuration(timing.durationMs)])}
                      </button>
                      {expanded && detailLines.length > 0 && (
                        <div className="turn-detail">
                          {detailLines.map((line) => <div key={line}>{formatClock(line, lang)}</div>)}
                        </div>
                      )}
                    </>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {historyLoading && msgs.length === 0 && (
        <div className="history-skeleton" aria-hidden="true">
          <div className="skeleton-bar wide"><span className="skeleton-shimmer" /></div>
          <div className="skeleton-bar narrow"><span className="skeleton-shimmer" /></div>
        </div>
      )}
      {msgs.length > 0 && <div className={"transcript-top-shadow" + (atTop ? "" : " visible")} />}
      {msgs.length > 0 && <div className={"transcript-focus-ring" + (focused ? " visible" : "")} />}

      {msgs.length > 0 && (
        <div
          className="ruler-strip"
          tabIndex={0}
          role="slider"
          aria-label={T("对话标尺")}
          aria-orientation="vertical"
          aria-valuemin={0}
          aria-valuemax={Math.max(0, tickTops.length - 1)}
          aria-valuenow={waveIndex >= 0 ? waveIndex : keyboardIndex}
          onPointerMove={onRulerPointerMove}
          onPointerLeave={schedulePreviewClose}
          onPointerDown={onRulerPointerDown}
          onKeyDown={onRulerKeyDown}
          onBlur={schedulePreviewClose}
        >
          <div className="ruler-ticks" aria-hidden="true">
            {tickTargets.map((_, index) => {
              const width = rulerTickWidth(index, waveIndex, selectedIndex);
              const tone = rulerTickTone(index, waveIndex, selectedIndex, currentIndex);
              return (
                <span
                  key={`${index}-${tickTargets[index]}`}
                  className={"ruler-tick " + tone}
                  style={{ top: Math.max(0, (tickTops[index] ?? 0) - 1), width: RULER_TICK_WIDTH, left: 10, transform: `scaleX(${width / RULER_TICK_WIDTH})` }}
                />
              );
            })}
            {selectedIndex >= 0 && tickTops[selectedIndex] !== undefined && (
              <span
                className={"ruler-marker" + (waveIndex === selectedIndex ? " hover" : "")}
                style={{
                  top: Math.max(0, tickTops[selectedIndex] - 1),
                  left: 10 + rulerTickWidth(selectedIndex, waveIndex, selectedIndex) + 2,
                }}
              />
            )}
          </div>
        </div>
      )}

      {preview && previewData && (
        <div
          ref={previewRef}
          className="ruler-preview"
          style={{ top: previewTop }}
          onMouseEnter={clearPreviewTimer}
          onMouseLeave={schedulePreviewClose}
          role="dialog"
          aria-label={T("标记该轮对话")}
        >
          <div className="ruler-preview-head">
            <span className="ruler-preview-title">{previewData.title}</span>
            <button
              className={"ruler-preview-icon" + (selectedIndex === preview.tickIndex ? " active" : "")}
              title={T("标记该轮对话")}
              aria-label={T("标记该轮对话")}
              aria-pressed={selectedIndex === preview.tickIndex}
              onClick={() => setSelectedIndex((current) => current === preview.tickIndex ? -1 : preview.tickIndex)}
            >
              <Icon name="pin" size={13} />
            </button>
          </div>
          {previewData.body && <div className="ruler-preview-body">{previewData.body}</div>}
          {previewData.bullet && (
            <div className="ruler-preview-bullet">
              <span>•</span><span>{previewData.bullet}</span>
            </div>
          )}
        </div>
      )}

      {msgs.length > 0 && (
        <button
          className={"jump-bottom" + (showJump ? " visible" : "")}
          title={T("跳到底部")}
          aria-label={T("跳到底部")}
          tabIndex={showJump ? 0 : -1}
          onClick={scrollToBottom}
        >
          <Icon name="arrowDown" size={13} />
        </button>
      )}
    </div>
  );
}

function activityPrefixText(kind: ActivityKind, T: Translator): string {
  switch (kind) {
    case "Shell": return T("运行了命令");
    case "Image": return T("已查看图像");
    case "Edit": return T("已编辑文件");
    case "Read": return T("已读取文件");
    case "Search": return T("已搜索文件");
    case "Web": return T("已搜索网页");
    case "Todo": return T("已更新计划");
    case "Context": return T("上下文已压缩");
    default: return T("工具调用");
  }
}

function activityStatusText(status: Msg["toolStatus"], T: Translator): string {
  if (status === "done") return T("完成");
  if (status === "failed") return T("失败");
  if (status === "cancelled") return T("已停止");
  return T("运行中");
}

function ToolMessageView({
  message,
  pendingApproval,
  T,
  onRespond,
  compact = false,
}: {
  message: Msg;
  pendingApproval?: PendingApproval | null;
  T: Translator;
  onRespond?: (decision: "deny" | "allow_session" | "allow") => Promise<void>;
  compact?: boolean;
}) {
  const approval = message.action === "approval";
  const diffMarkers = useAppStore((state) => state.diffMarkerMode === "markers");
  const running = !message.toolStatus || message.toolStatus === "running";
  const [open, setOpen] = useState(() => !approval && running);
  const wasRunning = useRef(running);
  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (approval) return;
    if (running && !wasRunning.current) setOpen(true);
    else if (!running && wasRunning.current) setOpen(false);
    wasRunning.current = running;
  }, [approval, running]);

  if (approval) {
    const matches = pendingApproval && (!message.actionId || pendingApproval.approval_id === message.actionId);
    if (matches && pendingApproval) {
      return (
        <div className="approval-card">
          <div className="approval-card-head">
            <span className="approval-label">{T("工具调用审批")}</span>
            <span className="approval-tool">{pendingApproval.tool || message.toolName || T("工具")}</span>
          </div>
          <div className="approval-grid">
            <span>{T("动作")}</span><span>{pendingApproval.action || "—"}</span>
            <span>{T("资源")}</span><span>{pendingApproval.resource || "—"}</span>
            <span>{T("原因")}</span><span>{pendingApproval.reason || "—"}</span>
          </div>
          {pendingApproval.args && (
            <>
              <div className="approval-args-label">{T("参数")}</div>
              <pre className="approval-args">{pendingApproval.args}</pre>
            </>
          )}
          <div className="approval-actions">
            <button className="small-btn" onClick={() => void onRespond?.("deny")}>{T("拒绝")}</button>
            <button className="small-btn" onClick={() => void onRespond?.("allow_session")}>{T("本会话允许")}</button>
            <button className="small-btn light" onClick={() => void onRespond?.("allow")}>{T("允许一次")}</button>
          </div>
        </div>
      );
    }
    const resolved = message.toolStatus === "failed" ? T("已拒绝") : T("已处理");
    return (
      <div className="tool-card approval-resolved" data-status={message.toolStatus ?? "done"}>
        <div className="tool-head">
          <span className="tool-name">{message.toolName || T("批准请求")}</span>
          {message.toolSummary && <span className="muted tool-summary">{message.toolSummary}</span>}
          <span className="pill tool-status">{resolved}</span>
        </div>
      </div>
    );
  }

  if (!message.toolCallId && !message.toolName) {
    return <div className="muted tool-inline">⚙ {message.text}</div>;
  }

  const kind = toolKindForMessage(message);
  const command = kind === "Shell" ? toolCommandForMessage(message) : "";
  const prefix = activityPrefixText(kind, T);
  const label = compact ? (command || prefix) : (command ? T("已运行") : prefix);
  const status = message.toolStatus;
  const failed = status === "failed" || status === "cancelled";
  const hasPanel = Boolean(
    message.toolInput || message.toolOutput || message.toolDiff || message.toolSummary || status
    || (!message.toolCallId && message.text && message.text !== message.toolName),
  );

  const toggle = () => {
    setOpen((current) => {
      const next = !current;
      if (next) {
        globalThis.requestAnimationFrame?.(() => panelRef.current?.scrollIntoView({ block: "nearest" }));
      }
      return next;
    });
  };

  return (
    <div className={"activity" + (compact ? " compact" : "")}>
      <button
        type="button"
        className={"activity-row" + (compact ? " compact" : "") + (open ? " expanded" : "")}
        aria-expanded={hasPanel ? open : undefined}
        onClick={toggle}
      >
        <span className="activity-icon">
          <Icon name={kind === "Image" ? "image" : "tool"} size={14} />
        </span>
        <span className={"activity-label" + (compact ? " activity-command" : "")}>{label}</span>
        {!compact && command && <span className="activity-label activity-command">{command}</span>}
        {!compact && running && <span className="activity-status running-pulse">{T("运行中")}</span>}
        <span className="activity-chevron"><Icon name="chevD" size={11} /></span>
      </button>

      {hasPanel && (
        <div ref={panelRef} className={"tool-body-wrap activity-panel" + (open ? " open" : "")} aria-hidden={!open}>
          <div className="tool-body-clip">
            <div className="tool-body">
              {message.toolName && <div className="activity-tool-name">{message.toolName}</div>}
              {message.toolInput && (
                <div className="tool-section">
                  <div className="tool-section-label">{T("输入")}</div>
                  <pre className="log tool-output">{message.toolInput}</pre>
                </div>
              )}
              {message.toolDiff && (
                <div className="tool-section">
                  <div className="tool-section-label">{T("差异")}</div>
                  <pre className="tool-diff diff-lines">
                    {formatDiffLines(message.toolDiff, diffMarkers).map((line, index) => (
                      <span key={index} className={"diff-line " + line.kind}>{line.text + "\n"}</span>
                    ))}
                  </pre>
                </div>
              )}
              {message.toolOutput && (
                <div className="tool-section">
                  <div className="tool-section-label">{T("输出")}</div>
                  <pre className="log tool-output">{message.toolOutput}</pre>
                </div>
              )}
              {message.toolSummary && <div className="activity-summary">{message.toolSummary}</div>}
              {!message.toolCallId && message.toolName && message.text && message.text !== message.toolName && (
                <div className="activity-summary">{message.text}</div>
              )}
              {status && !running && (
                <div className={"activity-result" + (failed ? " err" : "")}>
                  <Icon name={failed ? "x" : "check"} size={12} />
                  <span>{activityStatusText(status, T)}</span>
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function ActivityGroup({ kind, items, T }: { kind: ActivityKind; items: Msg[]; T: Translator }) {
  const [open, setOpen] = useState(false);
  const panelRef = useRef<HTMLDivElement | null>(null);
  const toggle = () => {
    setOpen((value) => {
      const next = !value;
      if (next) {
        globalThis.requestAnimationFrame?.(() => panelRef.current?.scrollIntoView({ block: "nearest" }));
      }
      return next;
    });
  };
  return (
    <div className="activity-group">
      <button
        type="button"
        className={"activity-row" + (open ? " expanded" : "")}
        aria-expanded={open}
        onClick={toggle}
      >
        <span className="activity-icon"><Icon name={kind === "Image" ? "image" : "tool"} size={14} /></span>
        <span className="activity-label">{activityPrefixText(kind, T)}</span>
        <span className="activity-chevron"><Icon name="chevD" size={11} /></span>
      </button>
      <div ref={panelRef} className={"tool-body-wrap activity-group-panel" + (open ? " open" : "")} aria-hidden={!open}>
        <div className="tool-body-clip">
          <div className="activity-children">
            {items.map((message, index) => (
              <ToolMessageView
                key={message.id ?? message.toolCallId ?? index}
                message={message}
                T={T}
                compact
              />
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

function ReasoningBox({ text, running, T }: { text: string; running: boolean; T: Translator }) {
  const [open, setOpen] = useState(running);
  const wasRunning = useRef(running);
  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (running && !wasRunning.current) setOpen(true);
    else if (!running && wasRunning.current) setOpen(false);
    wasRunning.current = running;
  }, [running]);

  const toggle = () => {
    setOpen((current) => {
      const next = !current;
      if (next) {
        globalThis.requestAnimationFrame?.(() => panelRef.current?.scrollIntoView({ block: "nearest" }));
      }
      return next;
    });
  };

  return (
    <div className="activity reasoning-activity">
      <button type="button" className={"activity-row" + (open ? " expanded" : "")} aria-expanded={open} onClick={toggle}>
        <span className="activity-icon"><Icon name="sparkles" size={14} /></span>
        <span className="activity-label">{T(running ? "思考中" : "思考完成")}</span>
        {running && <span className="activity-status running-pulse">{T("运行中")}</span>}
        <span className="activity-chevron"><Icon name="chevD" size={11} /></span>
      </button>
      <div ref={panelRef} className={"reasoning-panel activity-panel" + (open ? " open" : "")} aria-hidden={!open}>
        <div className="reasoning-panel-clip">
          <div className="msg-ai reasoning-text">{text}</div>
        </div>
      </div>
    </div>
  );
}
