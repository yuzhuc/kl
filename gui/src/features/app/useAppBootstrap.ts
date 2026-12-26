import { useEffect, useRef } from "react";
import {
  autostartGet, coreConnect, fileReadOptional, homeDir, klHomeDir, launchFlags, notificationAttention, onAutomationRan,
  onAutomationStarted, onCloseRequested,
  onCoreDisconnected, onCoreEvent, stateRead, systemMotionEnabled, windowHide,
} from "../../core";
import { splitAttachmentPrompt } from "../../domain/attachments";
import { applyAppearanceToDocument } from "../../domain/appearance";
import { shouldRequestAttention, type AttentionKind } from "../../domain/attention";
import {
  appendAssistantDelta, appendReasoning, appendToolOutput, completeAssistant, completeTool, parseCoreEvent, settleRunningActivities, turnMeta,
  upsertToolStarted,
} from "../../lib/coreEvents";
import { errText, type Msg } from "../../lib/model";
import { asRecord, num, str } from "../../lib/parse";
import { normalizeUiState, type UiState } from "../../lib/uiState";
import { useAppStore, resolveEffectiveTheme } from "../../state/appStore";
import { rememberRawState, saveCurrentState, seqGuard, sessionRef, setTurnId, turnIdRef } from "../../state/runtime";
import { applyCoreConnectionInfo, reconnectCurrentCore } from "./actions/coreActions";
import { flushQueuedPrompt } from "./actions/chatActions";
import { resolveLanguage, t } from "../../i18n";
import { hydrateProviderCache, loadPlugins, loadModels, reloadStoredAutomations } from "./actions/settingsActions";
import { archiveStaleSessions, loadSessions, newSession, openSession, reloadActiveSessionHistory } from "./actions/sessionActions";

const PERSIST_KEYS: Array<keyof ReturnType<typeof useAppStore.getState>> = [
  "languagePreference", "themeMode", "fontSize", "codeFontSize", "uiFontIndex", "contentFontIndex", "codeFontIndex",
  "uiFontWeightIndex", "contentFontWeightIndex", "codeFontWeightIndex", "contrast", "separateThemeSettings",
  "accentColor", "lightAccentColor", "darkAccentColor", "lightContrast", "darkContrast", "translucentSidebar",
  "compressHistory", "usePointerCursor", "reduceMotion", "workspace", "workspaces", "mode", "sidebarOpen",
  "sidebarW", "rightOpen", "terminalPosition", "terminalPanelSize", "showTerminalPanelControl",
  "sessions", "activeSession", "endpoint", "model", "permissionMode", "effort", "modelChoice",
  "modelReasoningEfforts", "qualityMode", "agentPreset", "automations", "libraryItems", "reviewPrs",
  "providerProfiles", "pinnedIds", "pinnedSort", "sidebarMode", "sessionSort", "projectSectionOpen",
  "pinnedOpen", "recentOpen", "marketplaces", "fullAccessWarningDismissed",
  "notificationFilter", "sendShortcut", "closeWindowAction", "fileOpenTarget", "launchAtLogin", "autoArchiveDays",
  "turnNotifications", "approvalNotifications", "questionNotifications", "automationNotifications",
  "notificationSound", "showContextUsage", "numberShortcuts", "shortcutBindings", "diffMarkerMode",
  "terminalShell", "followUpMode", "reviewMode", "reviewFullFiles", "reviewInstructions", "worktreeRoot",
  "worktreeFetchBeforeCreate", "worktreeConfirmDelete", "gitBranchPrefix", "remoteCoreEndpoint",
  "remoteCoreTlsFingerprint", "lastSettingsPane",
];

function persistentChanged(
  state: ReturnType<typeof useAppStore.getState>,
  previous: ReturnType<typeof useAppStore.getState>,
): boolean {
  return PERSIST_KEYS.some((key) => state[key] !== previous[key]);
}

function tr(text: string): string {
  return t(text, useAppStore.getState().lang);
}

function requestAttention(kind: AttentionKind): void {
  const state = useAppStore.getState();
  if (!shouldRequestAttention(kind, state, document.hasFocus())) return;
  void notificationAttention(state.notificationSound).catch(() => undefined);
}

function toolInputString(value: unknown): string | undefined {
  if (value === undefined || value === null) return undefined;
  if (typeof value === "string") return value;
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}

function appendEvent(payload: unknown): void {
  const event = parseCoreEvent(payload);
  if (!event) return;
  const { sessionId, type, data, text } = event;
  if (sessionId && sessionId !== sessionRef.current) return;
  if (!seqGuard.accept(sessionId, event.seq)) return;
  const store = useAppStore.getState();
  const callId = str(data, "call_id", "callId");
  const name = str(data, "name", "tool") || "tool";

  switch (type) {
    case "user.message": {
      const pendingIndex = store.msgs.findIndex((message) => message.role === "user" && message.pending);
      if (pendingIndex >= 0) {
        const msgs = [...store.msgs];
        msgs[pendingIndex] = { ...msgs[pendingIndex], seq: event.seq, pending: false };
        store.patch({ msgs });
      } else if (!store.busy && text) {
        const prompt = splitAttachmentPrompt(text);
        store.patch({
          msgs: [...store.msgs, {
            role: "user", text: prompt.display, apiText: prompt.apiText,
            timestamp: new Date().toISOString(), seq: event.seq,
          }],
        });
      }
      break;
    }
    case "conversation.rewound":
      void reloadActiveSessionHistory();
      break;
    case "turn.delta":
      if (text) store.patch({ msgs: appendAssistantDelta(store.msgs, text), busy: true });
      break;
    case "turn.reasoning":
      if (text) store.patch({ msgs: appendReasoning(store.msgs, text) });
      break;
    case "tool.started":
      store.patch({
        msgs: callId
          ? upsertToolStarted(store.msgs, callId, name, toolInputString(data.input), str(data, "kind") || undefined)
          : [...store.msgs, { role: "tool", text: name, toolName: name, toolStatus: "running" }],
      });
      break;
    case "tool.output":
      if (callId) {
        const chunk = typeof data.chunk === "string" ? data.chunk : text;
        store.patch({ msgs: appendToolOutput(store.msgs, callId, chunk) });
      }
      break;
    case "tool.completed":
      if (callId) {
        store.patch({
          msgs: completeTool(store.msgs, callId, {
            ok: data.ok !== false,
            summary: str(data, "summary", "text"),
            output: typeof data.output === "string" ? data.output : undefined,
            diff: typeof data.diff === "string" ? data.diff : undefined,
          }),
        });
      }
      break;
    case "tool.approval.requested": {
      const approvalId = str(data, "approval_id", "approvalId");
      if (!approvalId) break;
      const tool = str(data, "tool", "name") || "tool";
      const action = str(data, "action");
      const resource = str(data, "resource");
      const reason = str(data, "reason", "summary", "title");
      const args = toolInputString(data.args) ?? "";
      const summary = [tool, action || resource || reason].filter(Boolean).join(" · ");
      store.patch({
        pendingApproval: { approval_id: approvalId, tool, action, resource, reason, args, summary },
        msgs: [...store.msgs, {
          role: "tool", kind: "approval", action: "approval", actionId: approvalId,
          toolName: tool, toolStatus: "running", text: reason || summary,
          toolInput: JSON.stringify({ action, resource, reason, args }),
        }],
      });
      requestAttention("approval");
      break;
    }
    case "tool.approval.resolved": {
      const approvalId = str(data, "approval_id", "approvalId");
      const decision = str(data, "decision");
      store.patch({
        pendingApproval: store.pendingApproval && (!approvalId || store.pendingApproval.approval_id === approvalId)
          ? null : store.pendingApproval,
        msgs: store.msgs.map((message) => message.action === "approval" && (!approvalId || message.actionId === approvalId)
          ? { ...message, toolStatus: decision === "deny" ? "failed" : "done", toolSummary: decision || message.toolSummary }
          : message),
      });
      break;
    }
    case "user.input.requested": {
      const requestId = str(data, "request_id", "requestId");
      if (!requestId) break;
      const questions = Array.isArray(data.questions) ? data.questions : [];
      store.patch({
        pendingInput: { request_id: requestId, title: str(data, "title"), questions: questions as never[] },
        inputAnswers: {},
      });
      requestAttention("question");
      break;
    }
    case "user.input.resolved":
      store.patch({ pendingInput: null, inputAnswers: {} });
      break;
    case "turn.completed": {
      const meta = turnMeta(data);
      const completedAt = Date.now();
      const startedAt = store.turnStartedAt;
      const dataRecord = asRecord(data);
      const turnInputTokens = num(dataRecord.input_tokens ?? dataRecord.inputTokens, 0);
      const turnOutputTokens = num(dataRecord.output_tokens ?? dataRecord.outputTokens, 0);
      let turnTools = 0;
      for (let index = store.msgs.length - 1; index >= 0; index -= 1) {
        const message = store.msgs[index];
        if (message.role === "user") break;
        if (message.role === "tool" && message.kind !== "reasoning") turnTools += 1;
      }
      let msgs = settleRunningActivities(store.msgs, str(data, "status") === "cancelled" ? "cancelled" : "done");
      msgs = completeAssistant(msgs, text, meta);
      for (let index = msgs.length - 1; index >= 0; index -= 1) {
        if (msgs[index].role !== "assistant") continue;
        msgs = msgs.map((message, messageIndex) => messageIndex === index
          ? {
            ...message,
            timestamp: message.timestamp || new Date(completedAt).toISOString(),
            durationMs: startedAt ? Math.max(0, completedAt - startedAt) : message.durationMs,
            turnStartedAt: startedAt ? new Date(startedAt).toISOString() : message.turnStartedAt,
            turnTools,
            turnInputTokens: turnInputTokens || message.turnInputTokens,
            turnOutputTokens: turnOutputTokens || message.turnOutputTokens,
          }
          : message);
        break;
      }
      store.recordUsage(sessionId || sessionRef.current || undefined, data);
      setTurnId(null);
      store.patch({
        busy: false,
        turnStartedAt: null,
        pendingApproval: null,
        msgs,
      });
      if (str(data, "status") !== "cancelled") requestAttention("turn");
      void flushQueuedPrompt();
      break;
    }
    case "turn.failed": {
      setTurnId(null);
      store.patch({
        busy: false, turnStartedAt: null, pendingApproval: null,
        msgs: [
          ...settleRunningActivities(store.msgs, "failed"),
          { role: "tool", toolName: "error", toolStatus: "failed", text: text || str(data, "message") || type },
        ],
      });
      requestAttention("turn");
      void flushQueuedPrompt();
      break;
    }
    case "error": {
      setTurnId(null);
      store.patch({
        busy: false, turnStartedAt: null, pendingApproval: null,
        msgs: [
          ...settleRunningActivities(store.msgs, "failed"),
          { role: "tool", toolName: "error", toolStatus: "failed", text: text || str(data, "message") || type },
        ],
      });
      void flushQueuedPrompt();
      break;
    }
    case "sandbox.violation":
      store.patch({
        msgs: [...store.msgs, {
          role: "tool", toolName: "sandbox", toolStatus: "failed",
          text: str(data, "message", "kind") || "sandbox",
        }],
      });
      break;
    case "context.compacted": {
      const omitted = typeof data.omitted_messages === "number" ? data.omitted_messages : 0;
      store.patch({
        msgs: [...store.msgs, {
          role: "tool", toolName: "context", toolStatus: "done",
          text: str(data, "summary") || `compacted ${omitted} messages`,
        }],
      });
      break;
    }
    default:
      if ((type === "assistant.message" || type === "turn.message") && text) {
        store.patch({ msgs: appendAssistantDelta(store.msgs, text) });
      }
      break;
  }
}

export function useAppBootstrap(options: {
  onHydrated?: (ui: UiState) => void;
} = {}): void {
  const { onHydrated } = options;
  const hydratedRef = useRef(false);
  const reduceMotion = useAppStore((state) => state.reduceMotion);
  const themeMode = useAppStore((state) => state.themeMode);

  useEffect(() => {
    let cancelled = false;
    let unlistenCore: (() => void) | undefined;
    let unlistenDisconnect: (() => void) | undefined;
    let unlistenClose: (() => void) | undefined;
    let unlistenAutomation: (() => void) | undefined;
    let unlistenAutomationStarted: (() => void) | undefined;
    let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
    const dismissSplash = () => {
      if (cancelled) return;
      useAppStore.getState().patch({ splashDone: true });
      globalThis.setTimeout(() => {
        if (!cancelled) useAppStore.getState().patch({ splashOn: false });
      }, 320);
    };

    void launchFlags().then((flags) => {
      if (flags.smoke || flags.tray || flags.capture) useAppStore.getState().patch({ splashOn: false });
    }).catch(() => undefined);

    void (async () => {
      try {
        const [home, resolvedKlHome] = await Promise.all([homeDir(), klHomeDir().catch(() => "")]);
        if (cancelled) return;
        const klHome = resolvedKlHome || (home ? home + "/.kl" : "");
        useAppStore.getState().patch({ home, klHome });
        const savedRaw = await stateRead().catch(() => null);
        const ui = normalizeUiState(savedRaw);
        if (cancelled) return;
        rememberRawState(ui);
        useAppStore.getState().hydrate(ui);
        hydratedRef.current = true;
        await hydrateProviderCache();
        onHydrated?.(ui);
        useAppStore.getState().patch({ bootStage: 1 });
        const savedHome = ui.workspace || "";
        if (!savedHome) {
          useAppStore.getState().patch({ workspace: home });
          useAppStore.getState().upsertWorkspace({
            id: home, name: home.split(/[/\\]/).filter(Boolean).pop() || home, path: home, isExpanded: true, sessions: [],
          });
        }
        useAppStore.getState().patch({ bootStage: 2 });
        const coreToken = klHome
          ? (await fileReadOptional(`${klHome}/credentials/core.token`).catch(() => null))?.trim() || null
          : null;
        const coreInfo = await coreConnect({
          endpoint: ui.remoteCoreEndpoint ?? null,
          token: coreToken,
          tlsFingerprint: ui.remoteCoreTlsFingerprint ?? null,
        });
        if (cancelled) return;
        autostartGet().then((enabled) => useAppStore.getState().patch({ launchAtLogin: enabled })).catch(() => undefined);
        useAppStore.getState().patch({ connected: true, connectErr: "" });
        applyCoreConnectionInfo(coreInfo, { includeWriter: false });
        unlistenCore = await onCoreEvent(appendEvent);
        unlistenDisconnect = await onCoreDisconnected(() => {
          const current = useAppStore.getState();
          current.patch({
            coreBannerText: t("与 KL Core 的连接已断开，正在重连（第 {0} 次）…", current.lang, [1]),
          });
          if (reconnectTimer) globalThis.clearTimeout(reconnectTimer);
          reconnectTimer = globalThis.setTimeout(() => {
            reconnectTimer = undefined;
            if (!cancelled) void reconnectCurrentCore();
          }, 250);
        });
        await Promise.all([
          loadSessions(),
          loadModels({ force: true }),
        ]);
        if (cancelled) return;
        await archiveStaleSessions(useAppStore.getState().autoArchiveDays);
        const state = useAppStore.getState();
        if (state.activeSession && state.msgs.length === 0) {
          const active = state.sessions.find((session) => session.id === state.activeSession);
          if (active) void openSession(active, { focus: false });
        }
        if (state.workspace) void loadPlugins(state.workspace);
        useAppStore.getState().patch({ bootStage: 3 });
        dismissSplash();
      } catch (error) {
        if (cancelled) return;
        const message = errText(error);
        useAppStore.getState().patch({ connected: false, connectErr: message });
        useAppStore.getState().showToast(message, true);
        dismissSplash();
      }
    })();

    void onCloseRequested(() => {
      const state = useAppStore.getState();
      if (state.closeWindowAction === "always") state.patch({ closeConfirm: true });
      else void windowHide().catch(() => undefined);
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else unlistenClose = unlisten;
    }).catch(() => undefined);

    void onAutomationStarted((payload) => {
      const current = useAppStore.getState();
      if (!current.automations.some((item) => item.id === payload.id)) return;
      current.patch({
        automations: current.automations.map((item) =>
          item.id === payload.id ? { ...item, lastStatus: "running" } : item),
      });
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else unlistenAutomationStarted = unlisten;
    }).catch(() => undefined);

    void onAutomationRan((payload) => {
      void (async () => {
        await reloadStoredAutomations();
        if (payload.notify !== "muted") requestAttention("automation");
      })();
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else unlistenAutomation = unlisten;
    }).catch(() => undefined);

    return () => {
      cancelled = true;
      unlistenCore?.();
      unlistenDisconnect?.();
      if (reconnectTimer) globalThis.clearTimeout(reconnectTimer);
      unlistenClose?.();
      unlistenAutomation?.();
      unlistenAutomationStarted?.();
    };
  }, [onHydrated]);

  // Follow the OS language while the preference is "system".
  useEffect(() => {
    const apply = () => {
      const state = useAppStore.getState();
      if (state.languagePreference !== "system") return;
      const next = resolveLanguage("system", navigator.language || "");
      if (next !== state.lang) state.patch({ lang: next });
    };
    window.addEventListener("languagechange", apply);
    return () => window.removeEventListener("languagechange", apply);
  }, []);

  // System theme follows the OS media query.
  useEffect(() => {
    const media = typeof window !== "undefined" && "matchMedia" in window
      ? window.matchMedia("(prefers-color-scheme: light)")
      : null;
    const applyTheme = () => {
      const state = useAppStore.getState();
      const effective = resolveEffectiveTheme(state.themeMode, media?.matches ?? false);
      if (effective !== state.effectiveTheme) state.patch({ effectiveTheme: effective });
    };
    applyTheme();
    media?.addEventListener?.("change", applyTheme);
    return () => media?.removeEventListener?.("change", applyTheme);
  }, [themeMode]);

  // Motion mode is derived state; re-evaluate after hydration and whenever the setting changes.
  useEffect(() => {
    let cancelled = false;
    const applyMotion = () => {
      const state = useAppStore.getState();
      if (state.reduceMotion !== "system") {
        const motionOn = state.reduceMotion === "off";
        if (motionOn !== state.motionOn) state.patch({ motionOn });
        return;
      }
      void systemMotionEnabled().then((enabled) => {
        if (cancelled) return;
        const latest = useAppStore.getState();
        if (latest.reduceMotion === "system" && latest.motionOn !== enabled) latest.patch({ motionOn: enabled });
      }).catch(() => undefined);
    };
    applyMotion();
    return () => { cancelled = true; };
  }, [reduceMotion]);

  // Apply appearance to document and persist only when a durable field changes.
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let first = true;
    const apply = (state: ReturnType<typeof useAppStore.getState>) => {
      applyAppearanceToDocument({
        effectiveTheme: state.effectiveTheme,
        separateThemeSettings: state.separateThemeSettings,
        accentColor: state.accentColor,
        lightAccentColor: state.lightAccentColor,
        darkAccentColor: state.darkAccentColor,
        contrast: state.contrast,
        lightContrast: state.lightContrast,
        darkContrast: state.darkContrast,
        fontSize: state.fontSize,
        codeFontSize: state.codeFontSize,
        uiFontIndex: state.uiFontIndex,
        contentFontIndex: state.contentFontIndex,
        codeFontIndex: state.codeFontIndex,
        uiFontWeightIndex: state.uiFontWeightIndex,
        contentFontWeightIndex: state.contentFontWeightIndex,
        codeFontWeightIndex: state.codeFontWeightIndex,
        translucentSidebar: state.translucentSidebar,
        usePointerCursor: state.usePointerCursor,
        diffMarkerMode: state.diffMarkerMode,
        motionOn: state.motionOn,
      });
    };
    const initialState = useAppStore.getState();
    if (hydratedRef.current) apply(initialState);
    const unsubscribe = useAppStore.subscribe((state, previous) => {
      apply(state);
      if (!state.connected) return;
      if (first) {
        first = false;
        void saveCurrentState().catch(() => undefined);
        return;
      }
      if (!persistentChanged(state, previous)) return;
      if (timer) globalThis.clearTimeout(timer);
      timer = globalThis.setTimeout(() => { void saveCurrentState().catch(() => undefined); }, 700);
    });
    const onBlur = () => { if (useAppStore.getState().connected) void saveCurrentState().catch(() => undefined); };
    window.addEventListener("blur", onBlur);
    return () => {
      if (timer) globalThis.clearTimeout(timer);
      unsubscribe();
      window.removeEventListener("blur", onBlur);
    };
  }, []);
}
