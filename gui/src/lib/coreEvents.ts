import { splitAttachmentPrompt } from "../domain/attachments";

export interface CoreEventPayload {
  sessionId?: string;
  seq?: number;
  type: string;
  data: Record<string, unknown>;
  text: string;
}

export function parseCoreEvent(payload: unknown): CoreEventPayload | null {
  if (payload === null || typeof payload !== "object") return null;
  const root = payload as Record<string, unknown>;
  const params = (root.params ?? root) as Record<string, unknown>;
  const ev = params.event as Record<string, unknown> | undefined;
  if (!ev || typeof ev !== "object") return null;
  const data = (ev.data ?? {}) as Record<string, unknown>;
  const sessionId = typeof params.session_id === "string" ? params.session_id : undefined;
  const seq = typeof params.seq === "number" ? params.seq : undefined;
  const type = typeof ev.type === "string" ? ev.type : "";
  const text = typeof data.text === "string" ? data.text : "";
  return { sessionId, seq, type, data, text };
}

export class SequenceGuard {
  private readonly lastBySession = new Map<string, number>();

  accept(sessionId: string | undefined, seq: number | undefined): boolean {
    if (!sessionId || typeof seq !== "number") return true;
    const last = this.lastBySession.get(sessionId) ?? -1;
    if (seq <= last) return false;
    this.lastBySession.set(sessionId, seq);
    return true;
  }
}

export interface ChatMessageLike {
  role: string;
  text: string;
  apiText?: string;
  pending?: boolean;
  meta?: string;
  kind?: string;
  toolCallId?: string;
  toolName?: string;
  toolKind?: string;
  toolStatus?: string;
  toolInput?: string;
  toolOutput?: string;
  toolSummary?: string;
  toolDiff?: string;
  action?: string;
  actionId?: string;
}

export type ActivitySettlement = "done" | "failed" | "cancelled";

export function settleRunningActivities<T extends ChatMessageLike>(msgs: T[], status: ActivitySettlement): T[] {
  let changed = false;
  const next = msgs.map((message) => {
    if (message.toolStatus !== "running") return message;
    changed = true;
    return { ...message, toolStatus: status };
  });
  return changed ? next : msgs;
}

function finishRunningReasoning<T extends ChatMessageLike>(msgs: T[], status: ActivitySettlement = "done"): T[] {
  let changed = false;
  const next = msgs.map((message) => {
    if (message.kind !== "reasoning" || message.toolStatus !== "running") return message;
    changed = true;
    return { ...message, toolStatus: status };
  });
  return changed ? next : msgs;
}

export function appendAssistantDelta<T extends ChatMessageLike>(msgs: T[], text: string): T[] {
  if (!text) return msgs;
  const last = msgs[msgs.length - 1];
  if (last && last.role === "assistant" && last.kind !== "reasoning" && !last.meta) {
    const copy = [...msgs];
    copy[copy.length - 1] = { ...last, text: last.text + text };
    return copy;
  }
  return [...finishRunningReasoning(msgs), { role: "assistant", text } as T];
}

export function completeAssistant<T extends ChatMessageLike>(msgs: T[], text: string, meta: string): T[] {
  const copy = [...msgs];
  const last = copy[copy.length - 1];
  if (last && last.role === "assistant" && last.kind !== "reasoning") {
    copy[copy.length - 1] = { ...last, meta: meta || last.meta };
  } else if (text) {
    copy.push({ role: "assistant", text, meta: meta || undefined } as T);
  }
  return copy;
}

export function turnMeta(data: Record<string, unknown>): string {
  const parts = [data.status];
  if (data.input_tokens) parts.push(`in ${String(data.input_tokens)}`);
  if (data.output_tokens) parts.push(`out ${String(data.output_tokens)}`);
  return parts.filter(Boolean).join(" · ");
}

export const TOOL_OUTPUT_LIMIT = 8000;

function boundTail(text: string): string {
  return text.length > TOOL_OUTPUT_LIMIT ? text.slice(-TOOL_OUTPUT_LIMIT) : text;
}

export function upsertToolStarted<T extends ChatMessageLike>(
  msgs: T[],
  callId: string,
  name: string,
  input?: string,
  kind?: string,
): T[] {
  const base = finishRunningReasoning(msgs);
  const idx = base.findIndex((m) => m.toolCallId === callId);
  if (idx >= 0) {
    const copy = [...base];
    copy[idx] = { ...copy[idx], toolName: name, toolStatus: "running", toolInput: input ?? copy[idx].toolInput, toolKind: kind ?? copy[idx].toolKind };
    return copy;
  }
  return [...base, {
    role: "tool",
    text: name,
    toolCallId: callId,
    toolName: name,
    toolKind: kind,
    toolInput: input,
    toolStatus: "running",
    toolOutput: "",
  } as T];
}

export function appendToolOutput<T extends ChatMessageLike>(msgs: T[], callId: string, chunk: string): T[] {
  if (!chunk) return msgs;
  const idx = msgs.findIndex((m) => m.toolCallId === callId);
  if (idx < 0) return msgs;
  const copy = [...msgs];
  copy[idx] = { ...copy[idx], toolOutput: boundTail((copy[idx].toolOutput ?? "") + chunk) };
  return copy;
}

export interface ToolCompletion {
  ok: boolean;
  summary: string;
  output?: string;
  diff?: string;
}

export function completeTool<T extends ChatMessageLike>(msgs: T[], callId: string, info: ToolCompletion): T[] {
  const idx = msgs.findIndex((m) => m.toolCallId === callId);
  if (idx < 0) return msgs;
  const copy = [...msgs];
  const prev = copy[idx];
  copy[idx] = {
    ...prev,
    toolStatus: info.ok ? "done" : "failed",
    toolSummary: info.summary || prev.toolSummary,
    toolOutput: info.output ? boundTail((prev.toolOutput ?? "") + info.output) : prev.toolOutput,
    toolDiff: info.diff ?? prev.toolDiff,
    text: info.summary || prev.text,
  };
  return copy;
}

export function appendReasoning<T extends ChatMessageLike>(msgs: T[], text: string): T[] {
  if (!text) return msgs;
  const last = msgs[msgs.length - 1];
  if (last && last.kind === "reasoning") {
    const copy = [...msgs];
    copy[copy.length - 1] = { ...last, text: last.text + text, toolStatus: "running" };
    return copy;
  }
  return [...finishRunningReasoning(msgs), { role: "assistant", kind: "reasoning", text, toolStatus: "running" } as T];
}

function objectValue(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" ? value as Record<string, unknown> : {};
}

function stringValue(...values: unknown[]): string {
  for (const value of values) {
    if (typeof value === "string" && value) return value;
  }
  return "";
}

/** Converts a session.history array into the same message shape used by live events. */
export function historyToMessages<T extends ChatMessageLike & { role: string; text: string }>(events: unknown[]): T[] {
  let built: T[] = [];
  for (const raw of events) {
    if (!raw || typeof raw !== "object") continue;
    const root = raw as Record<string, unknown>;
    const ev = objectValue(root.event ?? root);
    const type = stringValue(ev.type, root.type);
    const data = objectValue(ev.data ?? root.data);
    const text = stringValue(data.text, data.message, root.text);
    const callId = stringValue(data.call_id);
    switch (type) {
      case "user.message": {
        const prompt = splitAttachmentPrompt(text);
        built = [...built, {
          role: "user", text: prompt.display, apiText: prompt.apiText, createdAt: data.created_at,
        } as unknown as T];
        break;
      }
      case "turn.delta":
        built = appendAssistantDelta(built, text);
        break;
      case "turn.reasoning":
        built = appendReasoning(built, text);
        break;
      case "tool.started":
        if (callId) {
          const args = typeof data.args === "string" ? data.args : data.args ? JSON.stringify(data.args) : undefined;
          built = upsertToolStarted(built, callId, stringValue(data.name, data.tool, "tool"), args);
        } else {
          built = [...built, { role: "tool", text: stringValue(data.name, data.tool, "tool"), toolStatus: "running" } as unknown as T];
        }
        break;
      case "tool.output":
        if (callId) built = appendToolOutput(built, callId, stringValue(data.chunk, data.text, text));
        break;
      case "tool.completed":
        if (callId) {
          built = completeTool(built, callId, {
            ok: data.ok !== false,
            summary: stringValue(data.summary, text),
            output: typeof data.output === "string" ? data.output : undefined,
            diff: typeof data.diff === "string" ? data.diff : undefined,
          });
        }
        break;
      case "sandbox.violation":
        built = [...built, { role: "tool", text: stringValue(data.message, data.kind, "sandbox"), toolName: "sandbox", toolStatus: "failed" } as unknown as T];
        break;
      case "context.compacted":
        built = [...built, { role: "tool", text: stringValue(data.summary, text, "context compacted"), toolName: "context", toolStatus: "done" } as unknown as T];
        break;
      case "tool.approval.requested": {
        const approvalId = stringValue(data.approval_id);
        built = [...built, {
          role: "tool",
          kind: "approval",
          action: "approval",
          actionId: approvalId,
          toolName: stringValue(data.name, data.tool, "approval"),
          toolStatus: "running",
          text: stringValue(data.reason, data.summary, data.action, "approval"),
          toolInput: JSON.stringify({
            action: data.action, resource: data.resource, reason: data.reason, args: data.args,
          }),
        } as unknown as T];
        break;
      }
      case "tool.approval.resolved": {
        const approvalId = stringValue(data.approval_id);
        const decision = stringValue(data.decision);
        built = built.map((message) => message.action === "approval" && (!approvalId || message.actionId === approvalId)
          ? { ...message, toolStatus: decision === "deny" ? "failed" : "done", text: decision || message.text }
          : message);
        break;
      }
      case "turn.completed": {
        const meta = turnMeta(data);
        built = settleRunningActivities(built, data.status === "cancelled" ? "cancelled" : "done");
        built = completeAssistant(built, text, meta);
        break;
      }
      case "turn.failed":
      case "error":
        built = [
          ...settleRunningActivities(built, "failed"),
          { role: "tool", text: stringValue(data.message, text, type), toolName: "error", toolStatus: "failed" } as unknown as T,
        ];
        break;
      default:
        if ((type === "assistant.message" || root.role === "assistant") && text) {
          built = [...built, { role: "assistant", text } as unknown as T];
        }
        break;
    }
  }
  return built;
}
interface StructuredHistoryMessage {
  role?: unknown;
  text?: unknown;
  timestamp?: unknown;
  seq?: unknown;
  reasoning?: unknown;
  tool?: unknown;
  attachments?: unknown;
}

/** Accepts both the structured session.history payload and the legacy event array. */
export function parseHistoryMessages<T extends ChatMessageLike & { role: string; text: string }>(result: unknown): T[] {
  if (Array.isArray(result)) return historyToMessages<T>(result);
  const root = objectValue(result);
  if (Array.isArray(root.messages)) {
    const output: T[] = [];
    for (const raw of root.messages as StructuredHistoryMessage[]) {
      const role = stringValue(raw.role, "assistant");
      const text = stringValue(raw.text);
      const timestamp = stringValue(raw.timestamp) || undefined;
      const seq = typeof raw.seq === "number" && Number.isFinite(raw.seq) ? raw.seq : undefined;
      const reasoning = stringValue(raw.reasoning);
      if (reasoning) {
        output.push({ role: "assistant", kind: "reasoning", text: reasoning, toolStatus: "done", timestamp, seq } as unknown as T);
      }
      if (role === "user") {
        const prompt = splitAttachmentPrompt(text);
        output.push({
          role: "user", text: prompt.display, apiText: prompt.apiText, timestamp, seq,
        } as unknown as T);
        continue;
      }
      if (role === "tool") {
        const tool = objectValue(raw.tool);
        const name = stringValue(tool.name, "tool");
        const ok = tool.ok !== false;
        output.push({
          role: "tool",
          text: stringValue(tool.summary, name),
          toolName: name,
          toolStatus: ok ? "done" : "failed",
          toolSummary: stringValue(tool.summary),
          toolOutput: stringValue(tool.output),
          toolDiff: stringValue(tool.diff) || undefined,
          timestamp,
          seq,
        } as unknown as T);
        continue;
      }
      if (text) output.push({ role: "assistant", text, timestamp, seq } as unknown as T);
    }
    return output;
  }
  if (Array.isArray(root.events)) return historyToMessages<T>(root.events as unknown[]);
  return [];
}