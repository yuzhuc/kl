import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  fileRead, listDir, permissionsGet, permissionsSet, sessionRespondApproval, sessionRespondUserInput,
  sessionTurnCancel, sessionTurnStart, turnCancelForSession,
} from "../../../core";
import {
  MAX_ATTACHMENT_CHARACTERS, MAX_ATTACHMENT_COUNT, attachmentName,
  buildDisplayPrompt, buildModelPrompt, isSupportedAttachment,
} from "../../../domain/attachments";
import { settleRunningActivities } from "../../../lib/coreEvents";
import { errText } from "../../../lib/model";
import { asRecord, str } from "../../../lib/parse";
import { parseMarkdown } from "../../../domain/markdown";
import { t } from "../../../i18n";
import { useAppStore, type Attachment, type QueuedPrompt } from "../../../state/appStore";
import { sessionRef, setTurnId, turnIdRef } from "../../../state/runtime";
import { ensureCoreWritable } from "./coreActions";
import { ensureSession, loadSessions, reloadActiveSessionHistory } from "./sessionActions";

export interface SendOptions {
  rewindFromSeq?: number;
  replaceFromIndex?: number;
  modelPrompt?: string;
}

const MAX_EXPANDED_FILES = 1500;
const MAX_EXPAND_DEPTH = 4;

async function expandAttachmentPaths(paths: string[]): Promise<string[]> {
  const out: string[] = [];
  const seen = new Set<string>();
  const visit = async (path: string, depth: number): Promise<void> => {
    if (out.length >= MAX_EXPANDED_FILES) return;
    if (isSupportedAttachment(path)) {
      if (!seen.has(path)) {
        seen.add(path);
        out.push(path);
      }
      return;
    }
    if (depth >= MAX_EXPAND_DEPTH) return;
    const entries = await listDir(path).catch(() => null);
    if (!entries) return;
    for (const entry of entries) {
      if (out.length >= MAX_EXPANDED_FILES) break;
      if (entry.isDir) {
        if (!entry.name.startsWith(".") && entry.name !== "node_modules" && entry.name !== "target") {
          await visit(entry.path, depth + 1);
        }
      } else if (isSupportedAttachment(entry.path)) {
        await visit(entry.path, depth + 1);
      }
    }
  };
  for (const path of paths) await visit(path, 0);
  return out;
}

export async function attachFiles(paths: string[]): Promise<void> {
  const store = useAppStore.getState();
  const expanded = await expandAttachmentPaths(paths);
  const accepted: Attachment[] = [];
  const rejected: string[] = [];
  for (const path of expanded) {
    const current = [...store.attachments, ...accepted];
    if (current.length >= MAX_ATTACHMENT_COUNT) {
      rejected.push(`最多附加 ${MAX_ATTACHMENT_COUNT} 个文件`);
      break;
    }
    if (current.some((item) => item.path === path)) continue;
    try {
      let content = await fileRead(path);
      if (content.length > MAX_ATTACHMENT_CHARACTERS) {
        content = content.slice(0, MAX_ATTACHMENT_CHARACTERS) + "\n\n[文件内容已截断]";
      }
      accepted.push({ name: attachmentName(path), path, content, size: content.length });
    } catch (error) {
      rejected.push(`${attachmentName(path)}（${errText(error)}）`);
    }
  }
  if (accepted.length) {
    useAppStore.getState().patch({ attachments: [...store.attachments, ...accepted] });
  }
  if (rejected.length) {
    useAppStore.getState().showToast(`部分附件未添加：${rejected.join("；")}`, true);
  } else if (!accepted.length && store.attachments.length === 0) {
    useAppStore.getState().showToast("没有可添加的文本附件", true);
  }
}

export async function pickAttachments(): Promise<void> {
  const picked = await openDialog({ multiple: true }).catch(() => null);
  const paths = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
  if (paths.length) await attachFiles(paths);
}

export function removeAttachment(path: string): void {
  const store = useAppStore.getState();
  store.patch({ attachments: store.attachments.filter((item) => item.path !== path) });
}

export async function sendCurrent(options?: SendOptions): Promise<void> {
  const state = useAppStore.getState();
  if (!ensureCoreWritable()) return;
  const prompt = state.draft.trim();
  if (!prompt && state.attachments.length === 0) return;
  const attachments = state.attachments;
  if (state.busy) {
    if (state.followUpMode !== "queue") return;
    const queued: QueuedPrompt = { prompt, attachments };
    state.patch({
      draft: "",
      attachments: [],
      queuedPrompts: [...state.queuedPrompts, queued],
    });
    state.showToast(`${prompt.slice(0, 48) || attachments[0]?.name || "附件"} · 已排队`);
    return;
  }
  state.patch({ draft: "", attachments: [] });
  await sendPrompt(prompt, attachments, options);
}

export async function sendPrompt(prompt: string, attachments: Attachment[], options?: SendOptions): Promise<void> {
  const before = useAppStore.getState();
  if (!ensureCoreWritable()) return;
  if (before.busy) {
    if (before.followUpMode === "queue") {
      before.patch({ queuedPrompts: [...before.queuedPrompts, { prompt, attachments }] });
    }
    return;
  }
  if (!prompt && attachments.length === 0) return;
  const workspace = before.workspace || before.home || "";
  const prepared: Attachment[] = [];
  for (const attachment of attachments) {
    const content = attachment.content ?? await fileRead(attachment.path).catch(() => "");
    prepared.push({ ...attachment, content });
  }
  const display = buildDisplayPrompt(prompt, prepared);
  const modelPrompt = options?.modelPrompt ?? buildModelPrompt(prompt, prepared);
  const store = useAppStore.getState();
  const priorMsgs = store.msgs;
  const baseMsgs = options?.replaceFromIndex === undefined
    ? priorMsgs
    : priorMsgs.slice(0, Math.max(0, options.replaceFromIndex));
  const settledMsgs = baseMsgs.map((message) => message.pending ? { ...message, pending: false } : message);
  store.patch({
    msgs: [
      ...settledMsgs,
      {
        role: "user", text: display, apiText: modelPrompt, pending: true,
        attachments: prepared.map((item) => item.name), timestamp: new Date().toISOString(),
      },
      { role: "assistant", text: "" },
    ],
    busy: true,
    turnStartedAt: Date.now(),
    pendingApproval: null,
  });
  try {
    const sessionId = await ensureSession(workspace, prompt);
    const current = useAppStore.getState();
    const choice = current.modelChoice.split("/");
    const selected = choice.length === 2 && choice[0] && choice[1];
    const effort = current.effort;
    const started = await sessionTurnStart(modelPrompt, {
      provider: selected ? choice[0] : undefined,
      model: selected ? choice[1] : undefined,
      reasoningEffort: effort && effort !== "none" && effort !== "default" ? effort : undefined,
      agent: current.agentPreset || undefined,
      quality: current.qualityMode || undefined,
      sessionId,
      rewindFromSeq: options?.rewindFromSeq,
    });
    setTurnId(started.turn_id || null);
    await loadSessions();
  } catch (error) {
    const current = useAppStore.getState();
    current.patch({
      msgs: priorMsgs,
      busy: false,
      turnStartedAt: null,
      draft: current.draft || prompt,
      attachments: current.attachments.length ? current.attachments : attachments,
    });
    current.showToast(errText(error), true);
    if (options?.rewindFromSeq !== undefined) void reloadActiveSessionHistory();
  }
}

export async function flushQueuedPrompt(): Promise<void> {
  const state = useAppStore.getState();
  if (state.busy || state.queuedPrompts.length === 0) return;
  const [next, ...rest] = state.queuedPrompts;
  state.patch({ queuedPrompts: rest });
  await sendPrompt(next.prompt, next.attachments);
}

export async function stopTurn(): Promise<void> {
  const state = useAppStore.getState();
  const sessionId = sessionRef.current;
  state.patch({
    busy: false,
    turnStartedAt: null,
    queuedPrompts: [],
    msgs: settleRunningActivities(state.msgs, "cancelled"),
  });
  if (!sessionId) return;
  try {
    if (turnIdRef.current) await sessionTurnCancel(turnIdRef.current, sessionId);
    else await turnCancelForSession(sessionId);
  } catch {
    // Best effort cancellation; the UI resets immediately.
  }
  setTurnId(null);
}

export async function respondApproval(decision: "deny" | "allow_session" | "allow"): Promise<void> {
  if (!ensureCoreWritable()) return;
  const state = useAppStore.getState();
  const pending = state.pendingApproval;
  if (!pending) return;
  try {
    await sessionRespondApproval(pending.approval_id, decision, sessionRef.current || undefined);
    state.patch({
      pendingApproval: null,
      msgs: state.msgs.map((message) => message.action === "approval" && message.actionId === pending.approval_id
        ? { ...message, toolStatus: decision === "deny" ? "failed" : "done", toolSummary: decision }
        : message),
    });
  } catch (error) {
    state.showToast(errText(error), true);
  }
}

export async function submitUserInput(): Promise<void> {
  if (!ensureCoreWritable()) return;
  const state = useAppStore.getState();
  const pending = state.pendingInput;
  if (!pending) return;
  const answers: Record<string, unknown> = {};
  for (let index = 0; index < pending.questions.length; index += 1) {
    const question = pending.questions[index];
    const id = String(question.id ?? index);
    const selected = state.inputAnswers[id] ?? [];
    answers[id] = question.multiple ? selected : (selected[0] ?? "");
  }
  try {
    await sessionRespondUserInput(pending.request_id, "submit", answers, sessionRef.current || undefined);
    state.patch({ pendingInput: null, inputAnswers: {} });
  } catch (error) {
    state.showToast(errText(error), true);
  }
}

export async function declineUserInput(): Promise<void> {
  if (!ensureCoreWritable()) return;
  const state = useAppStore.getState();
  const pending = state.pendingInput;
  if (!pending) return;
  try {
    await sessionRespondUserInput(pending.request_id, "cancel", {}, sessionRef.current || undefined);
  } catch {
    // Dismiss locally even if Core already resolved the request.
  }
  state.patch({ pendingInput: null, inputAnswers: {} });
}

let permissionModeVersion = 0;

function permissionModeFromCore(value: unknown): "ask" | "auto" | "full" | null {
  const root = asRecord(value);
  const mode = str(root, "approval_mode", "approvalMode") || (typeof value === "string" ? value : "");
  return mode === "dontAsk" ? "full" : mode === "auto" ? "auto" : mode === "ask" ? "ask" : null;
}

export async function setPermissionMode(mode: "ask" | "auto" | "full"): Promise<void> {
  if (!ensureCoreWritable()) return;
  const state = useAppStore.getState();
  if (state.permissionMode === mode) return;
  const previous = state.permissionMode;
  const version = ++permissionModeVersion;
  state.patch({ permissionMode: mode, showFullWarn: mode === "full" && !state.fullAccessWarningDismissed });
  try {
    await permissionsSet(mode);
  } catch (error) {
    const current = useAppStore.getState();
    if (current.permissionMode === mode && permissionModeVersion === version) {
      let authoritative: "ask" | "auto" | "full" | null = null;
      try {
        authoritative = permissionModeFromCore(await permissionsGet());
      } catch { /* The write itself failed; re-read is best effort. */ }
      if (authoritative) {
        current.patch({
          permissionMode: authoritative,
          showFullWarn: authoritative === "full" && !current.fullAccessWarningDismissed,
        });
      } else {
        try {
          await permissionsSet(previous);
          useAppStore.getState().patch({ permissionMode: previous });
        } catch { /* Keep the last Core-authoritative value if rollback also fails. */ }
      }
    }
    useAppStore.getState().showToast(t("审批模式未能同步到 KL Core：{0}", current.lang, [errText(error)]), true);
  }
}

export function dismissFullAccessWarning(dismissForever: boolean): void {
  const state = useAppStore.getState();
  state.patch({
    showFullWarn: false,
    fullAccessWarningDismissed: dismissForever ? true : state.fullAccessWarningDismissed,
  });
}

export function patchLastAssistantMeta(meta: string): void {
  const state = useAppStore.getState();
  const msgs = [...state.msgs];
  const last = msgs[msgs.length - 1];
  if (last && last.role === "assistant") msgs[msgs.length - 1] = { ...last, meta: meta || last.meta };
  state.patch({ msgs });
}

export function addToolMessage(message: { role: "tool"; text: string; toolName?: string; toolStatus?: "running" | "done" | "failed" | "cancelled"; toolSummary?: string }): void {
  const state = useAppStore.getState();
  state.patch({ msgs: [...state.msgs, message] });
}
export async function copyLastCodeBlock(): Promise<void> {
  const state = useAppStore.getState();
  let code = "";
  for (let index = state.msgs.length - 1; index >= 0 && !code; index -= 1) {
    const message = state.msgs[index];
    if (message.role !== "assistant" || message.kind === "reasoning" || !message.text) continue;
    const blocks = parseMarkdown(message.text);
    for (let blockIndex = blocks.length - 1; blockIndex >= 0; blockIndex -= 1) {
      const block = blocks[blockIndex];
      if (block.type === "code") {
        code = block.code;
        break;
      }
    }
  }
  if (!code) {
    state.showToast(t("当前聊天没有可复制的代码块。", state.lang), true);
    return;
  }
  try {
    await navigator.clipboard.writeText(code);
    state.showToast(t("已复制代码块", state.lang));
  } catch (error) {
    state.showToast(errText(error), true);
  }
}




