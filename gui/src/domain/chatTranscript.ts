import type { Msg } from "../lib/model";

export const RULER_TICK_WIDTH = 6;
export const RULER_TICK_PITCH = 10;
export const RULER_EDGE_INSET = 18;
export const RULER_HOVER_RADIUS = 6;
export const RULER_WAVE_WIDTHS = [26, 20, 14, 10] as const;
export const JUMP_BOTTOM_THRESHOLD = 32;

export type RulerTickTone = "hover" | "selected" | "current" | "idle";

export function rulerTickWidth(tickIndex: number, waveIndex: number, selectedIndex = -1): number {
  const distance = waveIndex >= 0 ? Math.abs(tickIndex - waveIndex) : Number.MAX_SAFE_INTEGER;
  if (distance < RULER_WAVE_WIDTHS.length) return RULER_WAVE_WIDTHS[distance];
  return tickIndex >= 0 && tickIndex === selectedIndex ? 8 : RULER_TICK_WIDTH;
}

export function rulerTickTone(
  tickIndex: number,
  waveIndex: number,
  selectedIndex: number,
  currentIndex: number,
): RulerTickTone {
  if (tickIndex === waveIndex) return "hover";
  if (tickIndex === selectedIndex) return "selected";
  if (tickIndex === currentIndex) return "current";
  return "idle";
}

export function conversationTurnIndexes(messages: Msg[]): number[] {
  const turns = messages.flatMap((message, index) => message.role === "user" ? [index] : []);
  return turns.length > 0 ? turns : messages.length > 0 ? [0] : [];
}

export function rulerSampleIndexes(totalEntries: number, viewportHeight: number): number[] {
  if (totalEntries <= 0 || viewportHeight <= 44) return [];
  const usable = viewportHeight - 36;
  const capacity = Math.floor(usable / RULER_TICK_PITCH) + 1;
  const count = Math.min(totalEntries, Math.max(1, capacity));
  if (count <= 1) return [0];
  const step = (totalEntries - 1) / (count - 1);
  return Array.from({ length: count }, (_, index) => Math.round(index * step));
}

export function rulerTickTops(count: number, viewportHeight: number): number[] {
  if (count <= 0) return [];
  const usable = viewportHeight - 36;
  const total = (count - 1) * RULER_TICK_PITCH;
  const start = RULER_EDGE_INSET + Math.max(0, (usable - total) / 2);
  return Array.from({ length: count }, (_, index) => start + index * RULER_TICK_PITCH);
}

export function nearestTickIndex(
  ticksY: number[],
  pointerY: number,
  radius = Number.POSITIVE_INFINITY,
): number {
  let best = -1;
  let bestDistance = Number.POSITIVE_INFINITY;
  for (let index = 0; index < ticksY.length; index += 1) {
    const distance = Math.abs(ticksY[index] - pointerY);
    if (distance < bestDistance) {
      bestDistance = distance;
      best = index;
    }
  }
  return best >= 0 && bestDistance <= radius ? best : -1;
}

export function jumpTargetTop(itemTop: number, extent: number, viewport: number): number {
  return Math.min(Math.max(itemTop - 12, 0), Math.max(0, extent - viewport));
}

export function isNearBottom(
  scrollHeight: number,
  scrollTop: number,
  clientHeight: number,
  threshold = JUMP_BOTTOM_THRESHOLD,
): boolean {
  return scrollHeight - clientHeight - scrollTop <= threshold;
}

export interface ConversationSummary {
  turns: number;
  replies: number;
  totalDurationMs: number;
}

/** Mirrors the old session summary: user turns, regular assistant replies, and per-turn time. */
export function conversationSummary(messages: Msg[]): ConversationSummary {
  let turns = 0;
  let replies = 0;
  let totalDurationMs = 0;
  for (let index = 0; index < messages.length; index += 1) {
    const message = messages[index];
    if (message.role === "user") {
      turns += 1;
      let lastAssistant = -1;
      for (let cursor = index + 1; cursor < messages.length && messages[cursor].role !== "user"; cursor += 1) {
        if (messages[cursor].role === "assistant" && messages[cursor].kind !== "reasoning") lastAssistant = cursor;
      }
      if (lastAssistant >= 0) {
        totalDurationMs += turnTiming(messages, lastAssistant)?.durationMs ?? 0;
      }
    } else if (message.role === "assistant" && message.kind !== "reasoning") {
      replies += 1;
    }
  }
  return { turns, replies, totalDurationMs };
}

/** Plain-text share format used by the legacy header share button. */
export function buildConversationShareText(
  messages: Msg[],
  userPrefix = "用户：",
  assistantPrefix = "KL：",
): string {
  const lines: string[] = [];
  for (const message of messages) {
    if (!message.text.trim()) continue;
    lines.push(message.role === "user" ? userPrefix : assistantPrefix, message.text, "");
  }
  return lines.join("\n");
}

export function stripPreviewMarkdown(text: string): string {
  return text.replace(/\*\*/g, "").replace(/`/g, "").replace(/\r\n/g, "\n");
}

export function firstPreviewLine(text: string | undefined, maxLength = 60): string {
  if (!text || !text.trim()) return "";
  const line = stripPreviewMarkdown(text)
    .split("\n")
    .map((value) => value.trim())
    .find((value) => value.length > 0) ?? "";
  return line.length <= maxLength ? line : line.slice(0, maxLength).trimEnd() + "…";
}

export function buildPreviewText(
  text: string,
  bodyLimit = 140,
  bulletLimit = 44,
): { body: string; bullet: string } {
  if (!text.trim()) return { body: "", bullet: "" };
  const lines = stripPreviewMarkdown(text)
    .split("\n")
    .map((value) => value.trim())
    .filter((value) => value.length > 0);
  const parts: string[] = [];
  let bullet = "";
  for (const line of lines) {
    if (line.startsWith("- ") || line.startsWith("* ")) {
      if (!bullet) bullet = line.slice(2).trim();
      continue;
    }
    if (bullet) continue;
    parts.push(line);
    if (parts.join(" ").length > 150) break;
  }
  const body = parts.join(" ");
  return {
    body: body.length <= bodyLimit ? body : body.slice(0, bodyLimit).trimEnd() + "…",
    bullet: bullet.length <= bulletLimit ? bullet : bullet.slice(0, bulletLimit).trimEnd() + "…",
  };
}

export function previewForTick(messages: Msg[], tickIndex: number): {
  userIndex: number;
  title: string;
  body: string;
  bullet: string;
} {
  if (messages.length === 0) return { userIndex: -1, title: "", body: "", bullet: "" };
  const clamped = Math.min(Math.max(tickIndex, 0), messages.length - 1);
  let userIndex = -1;
  for (let index = clamped; index >= 0; index -= 1) {
    if (messages[index].role === "user") {
      userIndex = index;
      break;
    }
  }
  if (userIndex < 0) {
    userIndex = messages.findIndex((message) => message.role === "user");
    if (userIndex < 0) {
      return { userIndex: -1, title: firstPreviewLine(messages[clamped].text, 60), body: "", bullet: "" };
    }
  }
  const reply: string[] = [];
  for (let index = userIndex + 1; index < messages.length; index += 1) {
    const message = messages[index];
    if (message.role === "user") break;
    if (message.role === "assistant" && message.kind !== "reasoning" && message.text.trim()) {
      reply.push(message.text);
    }
  }
  const { body, bullet } = buildPreviewText(reply.join("\n"));
  return { userIndex, title: firstPreviewLine(messages[userIndex].text, 60), body, bullet };
}

function parseDate(iso: string | undefined): Date | null {
  if (!iso) return null;
  const date = new Date(iso);
  return Number.isFinite(date.getTime()) ? date : null;
}

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

export function formatTimestamp(iso: string | undefined, lang: "zh" | "en", now = new Date()): string {
  const date = parseDate(iso);
  if (!date) return "";
  const sameDay = date.getFullYear() === now.getFullYear()
    && date.getMonth() === now.getMonth()
    && date.getDate() === now.getDate();
  if (lang === "en") {
    const month = date.toLocaleDateString("en-US", { month: "short" });
    return sameDay ? `${date.getHours()}:${pad2(date.getMinutes())}` : `${month} ${date.getDate()}, ${date.getHours()}:${pad2(date.getMinutes())}`;
  }
  return sameDay
    ? `${date.getHours()}:${pad2(date.getMinutes())}`
    : `${date.getMonth() + 1}月${date.getDate()}日 ${date.getHours()}:${pad2(date.getMinutes())}`;
}

export function formatMessageTimestamp(iso: string | undefined, lang: "zh" | "en", now = new Date()): string {
  const date = parseDate(iso);
  if (!date) return "";
  const sameDay = date.getFullYear() === now.getFullYear()
    && date.getMonth() === now.getMonth()
    && date.getDate() === now.getDate();
  if (lang === "en") {
    return sameDay
      ? `${date.getHours()}:${pad2(date.getMinutes())}`
      : `${date.toLocaleDateString("en-US", { month: "short" })} ${date.getDate()}, ${date.getHours()}:${pad2(date.getMinutes())}`;
  }
  return sameDay
    ? `${date.getHours()}:${pad2(date.getMinutes())}`
    : `${date.getMonth() + 1}月${date.getDate()}日 ${date.getHours()}:${pad2(date.getMinutes())}`;
}

export function formatTurnLabel(iso: string | undefined, lang: "zh" | "en", now = new Date()): string {
  const date = parseDate(iso);
  if (!date) return "";
  const sameDay = date.getFullYear() === now.getFullYear()
    && date.getMonth() === now.getMonth()
    && date.getDate() === now.getDate();
  if (lang === "en") {
    const weekday = date.toLocaleDateString("en-US", { weekday: "short" });
    return `${weekday}, ${date.toLocaleDateString("en-US", { month: "short" })} ${date.getDate()} ${date.getHours()}:${pad2(date.getMinutes())}`;
  }
  return sameDay
    ? `今天 ${date.getHours()}:${pad2(date.getMinutes())}`
    : `${date.getMonth() + 1}月${date.getDate()}日${date.toLocaleDateString("zh-CN", { weekday: "short" })} ${date.getHours()}:${pad2(date.getMinutes())}`;
}

export function showTurnLabel(messages: Msg[], index: number): boolean {
  const current = messages[index];
  if (!current || current.role !== "user") return false;
  if (!parseDate(current.timestamp)) return false;
  for (let cursor = index - 1; cursor >= 0; cursor -= 1) {
    if (messages[cursor].role !== "user") continue;
    const previous = parseDate(messages[cursor].timestamp);
    const now = parseDate(current.timestamp);
    if (!previous || !now) return true;
    return previous.getFullYear() !== now.getFullYear()
      || previous.getMonth() !== now.getMonth()
      || previous.getDate() !== now.getDate();
  }
  return true;
}

export function formatDuration(ms: number): string {
  const value = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(value / 3600);
  const minutes = Math.floor((value % 3600) / 60);
  const seconds = value % 60;
  const parts: string[] = [];
  if (hours > 0) parts.push(`${hours}h`);
  if (minutes > 0) parts.push(`${minutes}m`);
  parts.push(`${seconds}s`);
  return parts.join(" ");
}

export function formatClockSeconds(iso: string | undefined): string {
  const date = parseDate(iso);
  if (!date) return "";
  return `${date.getHours()}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
}

export interface TurnTiming {
  durationMs: number;
  startIso?: string;
  endIso?: string;
  toolCount: number;
  inputTokens: number;
  outputTokens: number;
}

export function turnTiming(messages: Msg[], assistantIndex: number): TurnTiming | null {
  const assistant = messages[assistantIndex];
  if (!assistant || assistant.role !== "assistant") return null;
  let userIndex = -1;
  for (let index = assistantIndex - 1; index >= 0; index -= 1) {
    if (messages[index].role === "user") {
      userIndex = index;
      break;
    }
  }
  let turnEnd = assistantIndex;
  for (let index = assistantIndex + 1; index < messages.length; index += 1) {
    if (messages[index].role === "user") break;
    if (messages[index].role === "assistant" && messages[index].text.trim()) break;
    turnEnd = index;
  }
  let toolCount = assistant.turnTools ?? 0;
  if (!assistant.turnTools && userIndex >= 0) {
    toolCount = 0;
    for (let index = userIndex + 1; index <= turnEnd; index += 1) {
      if (messages[index].role === "tool" && messages[index].kind !== "reasoning") toolCount += 1;
    }
  }
  const startIso = assistant.turnStartedAt ?? (userIndex >= 0 ? messages[userIndex].timestamp : undefined);
  const endIso = assistant.timestamp;
  const start = parseDate(startIso);
  const end = parseDate(endIso);
  let durationMs = typeof assistant.durationMs === "number" && assistant.durationMs >= 0
    ? assistant.durationMs
    : NaN;
  if (!Number.isFinite(durationMs) && start && end) {
    durationMs = Math.max(0, end.getTime() - start.getTime());
  }
  if (!Number.isFinite(durationMs)) return null;
  return {
    durationMs,
    startIso,
    endIso,
    toolCount,
    inputTokens: assistant.turnInputTokens ?? 0,
    outputTokens: assistant.turnOutputTokens ?? 0,
  };
}

export function turnDetailLines(messages: Msg[], assistantIndex: number, lang: "zh" | "en"): string[] {
  const assistant = messages[assistantIndex];
  if (!assistant) return [];
  if (assistant.turnDetail) return assistant.turnDetail.split("\n").filter(Boolean);
  const timing = turnTiming(messages, assistantIndex);
  if (!timing) return [];
  const lines: string[] = [];
  if (timing.startIso && timing.endIso) {
    const start = formatClockSeconds(timing.startIso);
    const end = formatClockSeconds(timing.endIso);
    if (start && end) lines.push(`${start} -> ${end}`);
  }
  if (timing.toolCount > 0) {
    lines.push(lang === "en"
      ? `${timing.toolCount} tool call${timing.toolCount === 1 ? "" : "s"}`
      : `${timing.toolCount} 个工具调用`);
  }
  if (timing.inputTokens > 0 || timing.outputTokens > 0) {
    lines.push(`tokens ${timing.inputTokens}/${timing.outputTokens}`);
  }
  if (assistant.meta) lines.push(assistant.meta);
  return lines;
}

export type ActivityKind = "Shell" | "Image" | "Edit" | "Read" | "Search" | "Web" | "Todo" | "Context" | "Tool";

export interface TranscriptMessageRow {
  type: "message";
  index: number;
  message: Msg;
}

export interface TranscriptToolGroupRow {
  type: "tool-group";
  kind: ActivityKind;
  items: Array<{ index: number; message: Msg }>;
}

export type TranscriptRow = TranscriptMessageRow | TranscriptToolGroupRow;

function classifyTool(value: string): ActivityKind {
  const lower = value.trim().toLowerCase();
  if (!lower) return "Tool";
  if (lower.includes("context") || lower.includes("compact")) return "Context";
  if (lower.includes("shell") || lower.includes("exec") || lower.includes("command")
    || lower.includes("bash") || lower.includes("terminal") || lower.includes("run")) return "Shell";
  if (lower.includes("image") || lower.includes("screenshot") || lower.includes("photo")) return "Image";
  if (lower.includes("write") || lower.includes("edit") || lower.includes("patch") || lower.includes("apply")) return "Edit";
  if (lower.includes("read") || lower.includes("view") || lower.includes("open")) return "Read";
  if (lower.includes("glob") || lower.includes("grep") || lower.includes("search")
    || lower.includes("list") || lower.includes("find")) return "Search";
  if (lower.includes("web") || lower.includes("fetch") || lower.includes("browse")) return "Web";
  if (lower.includes("todo") || lower.includes("plan")) return "Todo";
  return "Tool";
}

/** Maps live/history tool metadata to Avalonia's semantic activity kind. */
export function toolKindForMessage(message: Pick<Msg, "toolKind" | "toolName" | "text">): ActivityKind {
  const explicit = classifyTool(message.toolKind ?? "");
  if (explicit !== "Tool") return explicit;
  return classifyTool(message.toolName || message.text);
}

/** Extracts the executable command from tool JSON the same way ChatItemViewModel.ExtractCommand does. */
export function toolCommandForMessage(message: Pick<Msg, "toolInput" | "toolName" | "text">): string {
  const raw = message.toolInput?.trim()
    || (message.text && message.text !== message.toolName ? message.text.trim() : "");
  if (!raw.startsWith("{")) return raw;
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    for (const key of ["command", "cmd", "script", "code", "args", "input"]) {
      if (!(key in parsed)) continue;
      const value = parsed[key];
      if (typeof value === "string") return value;
      return JSON.stringify(value);
    }
  } catch {
    // Keep the raw arguments when the tool sent malformed JSON.
  }
  return raw;
}

/**
 * Codex groups only repeated consecutive calls of the same tool kind. Single
 * calls stay as inline activity rows; approvals and errors keep their own UI.
 */
export function groupTranscriptMessages(messages: Msg[]): TranscriptRow[] {
  const rows: TranscriptRow[] = [];
  const buffer: Array<{ index: number; message: Msg }> = [];
  let bufferKind: ActivityKind | null = null;

  const flush = () => {
    if (buffer.length === 1) rows.push({ type: "message", ...buffer[0] });
    else if (buffer.length > 1 && bufferKind) rows.push({ type: "tool-group", kind: bufferKind, items: [...buffer] });
    buffer.length = 0;
    bufferKind = null;
  };

  messages.forEach((message, index) => {
    const kind = message.role === "tool" ? toolKindForMessage(message) : null;
    const groupable = message.role === "tool"
      && message.action !== "approval"
      && message.toolName?.toLowerCase() !== "error"
      && kind !== "Context";
    if (!groupable || !kind) {
      flush();
      rows.push({ type: "message", index, message });
      return;
    }
    if (buffer.length > 0 && bufferKind !== kind) flush();
    if (buffer.length === 0) bufferKind = kind;
    buffer.push({ index, message });
  });
  flush();
  return rows;
}
