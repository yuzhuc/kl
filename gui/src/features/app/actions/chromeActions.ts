import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { appLogWrite, doctor, findReadme, openExternal, openNewWindow, windowExitBackground } from "../../../core";
import { errText } from "../../../lib/model";
import { asRecord, str } from "../../../lib/parse";
import { t } from "../../../i18n";
import { useAppStore } from "../../../state/appStore";
import { dismissFullAccessWarning } from "./chatActions";
import { newSession, openCreateProjectDialog, openSession, openWorkspaceDialog, selectAdjacentSession } from "./sessionActions";
import {
  activeBrowserId, backBrowser, cycleRightTab, focusBrowserAddress, forwardBrowser, navigateTab,
  newBrowserTab, reloadBrowser, toggleRightPanel, toggleTerminalPanel, toggleTerminalPosition,
} from "./rightPanelActions";
import { runDoctor } from "./settingsActions";

let lastEditable: HTMLInputElement | HTMLTextAreaElement | null = null;
let performanceTracing = false;

export function rememberEditable(event: FocusEvent): void {
  const target = event.target;
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
    lastEditable = target;
  }
}

function currentEditable(): HTMLInputElement | HTMLTextAreaElement | null {
  const active = document.activeElement;
  if (active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement) return active;
  return lastEditable && lastEditable.isConnected ? lastEditable : null;
}

function transcribe(text: string): string {
  return t(text, useAppStore.getState().lang);
}

export async function editAction(kind: "undo" | "redo" | "cut" | "copy" | "paste" | "delete" | "selectAll"): Promise<void> {
  const target = currentEditable();
  if (!target) return;
  target.focus();
  if (kind === "selectAll") {
    target.select();
    return;
  }
  if (kind === "undo" || kind === "redo") {
    document.execCommand(kind);
    return;
  }
  const start = target.selectionStart ?? 0;
  const end = target.selectionEnd ?? 0;
  if (kind === "delete") {
    if (start === end) return;
    target.setRangeText("", start, end, "end");
    target.dispatchEvent(new Event("input", { bubbles: true }));
    return;
  }
  if (kind === "copy") {
    if (start === end) return;
    const selected = target.value.slice(start, end);
    await navigator.clipboard.writeText(selected).catch(() => document.execCommand("copy"));
    return;
  }
  if (kind === "cut") {
    if (start === end) return;
    const selected = target.value.slice(start, end);
    await navigator.clipboard.writeText(selected).catch(() => document.execCommand("copy"));
    target.setRangeText("", start, end, "end");
    target.dispatchEvent(new Event("input", { bubbles: true }));
    return;
  }
  try {
    const text = await navigator.clipboard.readText();
    target.setRangeText(text, start, end, "end");
    target.dispatchEvent(new Event("input", { bubbles: true }));
  } catch {
    document.execCommand("paste");
  }
}

function activeBrowser(): string | null {
  return activeBrowserId();
}

async function runBrowserCommand(kind: "back" | "forward" | "reload"): Promise<void> {
  const id = activeBrowser();
  if (!id) {
    useAppStore.getState().showToast(transcribe("没有活动的浏览器标签页"), true);
    return;
  }
  if (kind === "back") await backBrowser(id);
  else if (kind === "forward") await forwardBrowser(id);
  else await reloadBrowser(id);
}

export async function menuAction(id: string): Promise<void> {
  const state = useAppStore.getState();
  const win = getCurrentWindow();
  switch (id) {
    case "new-window":
      await openNewWindow().catch((error) => state.showToast(errText(error), true));
      break;
    case "new-session":
      await newSession(false);
      break;
    case "new-ephemeral":
      await newSession(true);
      break;
    case "new-project":
      openCreateProjectDialog();
      break;
    case "open-folder":
      await openWorkspaceDialog();
      break;
    case "exit":
      await windowExitBackground().catch((error) => state.showToast(errText(error), true));
      break;
    case "undo": case "redo": case "cut": case "copy": case "paste": case "delete": case "select-all":
      await editAction(id === "select-all" ? "selectAll" : id as "undo");
      break;
    case "settings":
      state.openSettings();
      break;
    case "toggle-sidebar":
    case "toggle-nav":
      state.toggleSidebar();
      break;
    case "toggle-panel":
      toggleTerminalPosition();
      break;
    case "toggle-terminal":
      toggleTerminalPanel();
      break;
    case "switch-mode":
      state.setMode(state.mode === "chat" ? "work" : "chat");
      break;
    case "browser-new":
      newBrowserTab();
      break;
    case "browser-focus":
      focusBrowserAddress();
      break;
    case "browser-reload":
      await runBrowserCommand("reload");
      break;
    case "browser-back":
      await runBrowserCommand("back");
      break;
    case "browser-forward":
      await runBrowserCommand("forward");
      break;
    case "find":
      if (state.settingsOpen) {
        document.getElementById("settings-search")?.focus();
      } else {
        globalThis.dispatchEvent(new CustomEvent("kl-focus-session-search"));
      }
      break;
    case "prev-session":
      await selectAdjacentSession(-1);
      break;
    case "next-session":
      await selectAdjacentSession(1);
      break;
    case "prev-tab":
      cycleRightTab(-1);
      break;
    case "next-tab":
      cycleRightTab(1);
      break;
    case "zoom-in":
      state.patch({ fontSize: Math.min(20, state.fontSize + 1) });
      break;
    case "zoom-out":
      state.patch({ fontSize: Math.max(12, state.fontSize - 1) });
      break;
    case "zoom-reset":
      state.patch({ fontSize: 14 });
      break;
    case "fullscreen": {
      const full = await win.isFullscreen().catch(() => false);
      await win.setFullscreen(!full).catch(() => undefined);
      break;
    }
    case "help-docs": {
      if (state.remoteCoreEndpoint.trim()) {
        state.showToast(t("远程 KL Core 模式下{0}不可用（该操作只能作用于 Core 所在机器）。", state.lang, [t("文档", state.lang)]), true);
        break;
      }
      const readme = await findReadme(state.workspace).catch(() => null);
      await openExternal(readme || "https://github.com/yuzhuc/kl").catch((error) => state.showToast(errText(error), true));
      break;
    }
    case "help-shortcuts":
      state.openSettings("Shortcuts");
      break;
    case "help-new":
      await openExternal("https://github.com/yuzhuc/kl/releases").catch((error) => state.showToast(errText(error), true));
      break;
    case "help-troubleshoot":
      state.openSettings("Models");
      await runDoctor();
      break;
    case "help-status":
      state.openSettings("Models");
      break;
    case "help-feedback":
      await openExternal("https://github.com/yuzhuc/kl/issues/new").catch((error) => state.showToast(errText(error), true));
      break;
    case "help-taskmgr":
      await openExternal("taskmgr.exe").catch((error) => state.showToast(errText(error), true));
      break;
    case "help-perf":
      performanceTracing = !performanceTracing;
      await appLogWrite(performanceTracing ? "performance trace started" : "performance trace stopped").catch(() => undefined);
      state.showToast(transcribe(performanceTracing ? "性能跟踪已开始，日志将写入 KL Home 的 log 目录。" : "性能跟踪已停止。"));
      break;
    case "help-updates":
      await openExternal("https://github.com/yuzhuc/kl/releases/latest").catch((error) => state.showToast(errText(error), true));
      break;
    case "help-about": {
      const [guiVersion, report] = await Promise.all([
        getVersion().catch(() => ""),
        doctor().catch(() => null),
      ]);
      const coreVersion = report ? str(asRecord(report), "core_version", "coreVersion") : "";
      state.showToast(t("KL GUI {0} · KL Core {1}", state.lang, [guiVersion || "—", coreVersion || "—"]));
      break;
    }
    case "dismiss-full-warning":
      dismissFullAccessWarning(true);
      break;
  }
}

export function openSessionFromSearch(sessionId: string): void {
  const session = useAppStore.getState().sessions.find((item) => item.id === sessionId);
  if (session) void openSession(session);
}

export function navigateBrowserInput(input: string): void {
  const id = activeBrowser();
  if (id) navigateTab(id, input);
}
