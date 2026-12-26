import { browserBack, browserClose, browserForward, browserHistory, browserReload } from "../../../core";
import {
  browserLabel, browserTabTitle, parseBrowserAddress, rememberBrowserRecent,
} from "../../../domain/browser";
import { clampedTerminalSize, terminalSizeForPositionChange } from "../../../domain/layout";
import { t } from "../../../i18n";
import { errText, type RightPanelTab } from "../../../lib/model";
import { closeTerminalSession } from "../../../components/terminalSessionCache";
import { useAppStore } from "../../../state/appStore";

export function openBrowserTab(url?: string): RightPanelTab | null {
  const state = useAppStore.getState();
  if (remotePanelUnavailable(state)) return null;
  return state.addRightTab("browser", {
    kind: "browser",
    title: url ? browserTabTitle(url) : "新标签页",
    url,
    navigationId: url ? 1 : 0,
    loading: Boolean(url),
  });
}

export function newBrowserTab(): RightPanelTab | null {
  const state = useAppStore.getState();
  if (remotePanelUnavailable(state)) return null;
  setTerminalPosition("right");
  const tab = openBrowserTab();
  if (!tab) return null;
  globalThis.setTimeout(() => { if (typeof document !== "undefined") document.getElementById("browser-address")?.focus(); }, 60);
  return tab;
}

export function openTerminalTab(shell?: string): RightPanelTab | null {
  const state = useAppStore.getState();
  if (remotePanelUnavailable(state)) return null;
  return state.addRightTab("terminal", {
    shell: shell ?? state.terminalShell,
    cwd: state.workspace || state.home,
  });
}

export function closeRightTab(id: string): void {
  const state = useAppStore.getState();
  const tab = state.rightTabs.find((item) => item.id === id);
  if (tab?.kind === "browser") void browserClose(browserLabel(tab.id)).catch(() => undefined);
  if (tab?.kind === "terminal") void closeTerminalSession(tab.id);
  state.closeRightTab(id);
}

export function activateRightTab(id: string): void {
  useAppStore.getState().activateRightTab(id);
}

export function cycleRightTab(delta: number): void {
  useAppStore.getState().cycleRightTab(delta);
}

function remotePanelUnavailable(state: ReturnType<typeof useAppStore.getState>): boolean {
  if (!state.remoteCoreEndpoint.trim()) return false;
  state.showToast(
    t("远程 KL Core 模式下{0}不可用（该操作只能作用于 Core 所在机器）。", state.lang, [t("本地终端", state.lang)]),
    true,
  );
  return true;
}

export function toggleRightPanel(): void {
  const state = useAppStore.getState();
  if (remotePanelUnavailable(state)) return;
  state.toggleRightPanel();
}

export function setRightPanelOpen(open: boolean): void {
  const state = useAppStore.getState();
  if (!open) {
    state.patch({ rightOpen: false });
    return;
  }
  if (remotePanelUnavailable(state)) return;
  if (state.rightTabs.length === 0) {
    openBrowserTab();
    return;
  }
  const active = state.rightTabs.find((tab) => tab.id === state.activeRightTabId) ?? state.rightTabs[0];
  state.patch({ rightOpen: true, activeRightTabId: active.id });
}

export function toggleTerminalPanel(): void {
  const state = useAppStore.getState();
  if (remotePanelUnavailable(state)) return;
  if (state.page !== "chat" || state.settingsOpen) {
    // Like Avalonia: navigating from another page only opens the dock if it is
    // closed; an already-open dock keeps its tabs and position.
    state.patch({ page: "chat", settingsOpen: false });
    if (!state.rightOpen) {
      if (state.rightTabs.length === 0) openBrowserTab();
      else useAppStore.getState().patch({ rightOpen: true });
    }
    return;
  }
  if (state.rightOpen) {
    state.patch({ rightOpen: false });
    return;
  }
  if (state.rightTabs.length === 0) openBrowserTab();
  else state.patch({ rightOpen: true });
}

export function setTerminalPosition(position: "right" | "bottom"): void {
  const state = useAppStore.getState();
  state.patch({
    terminalPosition: position,
    terminalPanelSize: terminalSizeForPositionChange(state.terminalPosition, position, state.terminalPanelSize),
  });
}

export function toggleTerminalPosition(): void {
  const state = useAppStore.getState();
  if (remotePanelUnavailable(state)) return;
  if (!state.rightOpen) {
    state.toggleRightPanel();
    return;
  }
  setTerminalPosition(state.terminalPosition === "right" ? "bottom" : "right");
}

export function updateRightTab(id: string, patch: Partial<RightPanelTab>): void {
  useAppStore.getState().updateRightTab(id, patch);
}

export function navigateTab(id: string, input: string): void {
  const state = useAppStore.getState();
  const tab = state.rightTabs.find((item) => item.id === id && item.kind === "browser");
  const target = parseBrowserAddress(input, state.workspace || state.home);
  if (!tab || !target) return;
  state.updateRightTab(id, {
    url: target.url,
    title: browserTabTitle(target.url, target.kind === "search" ? input : "新标签页"),
    navigationId: (tab.navigationId ?? 0) + 1,
    loading: true,
    browserError: undefined,
  });
}

export function navigateUrl(id: string, url: string): void {
  const state = useAppStore.getState();
  const tab = state.rightTabs.find((item) => item.id === id && item.kind === "browser");
  if (!tab) return;
  state.updateRightTab(id, {
    url,
    title: browserTabTitle(url),
    navigationId: (tab.navigationId ?? 0) + 1,
    loading: true,
    browserError: undefined,
  });
}

export async function reloadBrowser(id: string): Promise<void> {
  useAppStore.getState().updateRightTab(id, { loading: true, browserError: undefined });
  await browserReload(browserLabel(id)).catch((error) => {
    useAppStore.getState().updateRightTab(id, { loading: false, browserError: errText(error) });
  });
}

export async function backBrowser(id: string): Promise<void> {
  useAppStore.getState().updateRightTab(id, { loading: true, browserError: undefined });
  await browserBack(browserLabel(id)).catch(() => useAppStore.getState().updateRightTab(id, { loading: false }));
  globalThis.setTimeout(() => void refreshBrowserHistory(id), 300);
}

export async function forwardBrowser(id: string): Promise<void> {
  useAppStore.getState().updateRightTab(id, { loading: true, browserError: undefined });
  await browserForward(browserLabel(id)).catch(() => useAppStore.getState().updateRightTab(id, { loading: false }));
  globalThis.setTimeout(() => void refreshBrowserHistory(id), 300);
}

export function applyBrowserNavigation(id: string, url: string): void {
  if (!/^(https?|file):\/\//i.test(url)) return;
  const state = useAppStore.getState();
  const tab = state.rightTabs.find((item) => item.id === id && item.kind === "browser");
  if (!tab) return;
  rememberBrowserRecent(url, tab.title);
  if (tab.url === url) return;
  state.updateRightTab(id, { url, title: browserTabTitle(url, "新标签页") });
}

export function applyBrowserTitle(id: string, title: string): void {
  const next = title.trim();
  if (!next) return;
  const state = useAppStore.getState();
  const tab = state.rightTabs.find((item) => item.id === id && item.kind === "browser");
  if (!tab) return;
  rememberBrowserRecent(tab.url, next);
  if (tab.title === next) return;
  state.updateRightTab(id, { title: next });
}

export function applyBrowserLoading(id: string, loading: boolean): void {
  const state = useAppStore.getState();
  const tab = state.rightTabs.find((item) => item.id === id && item.kind === "browser");
  if (!tab) return;
  state.updateRightTab(id, loading
    ? { loading: true, browserError: undefined }
    : { loading: false });
}

export function applyBrowserError(id: string, url: string): void {
  const state = useAppStore.getState();
  const tab = state.rightTabs.find((item) => item.id === id && item.kind === "browser");
  if (!tab) return;
  state.updateRightTab(id, { loading: false, browserError: url || "load_failed" });
}

export async function refreshBrowserHistory(id: string): Promise<void> {
  try {
    const history = await browserHistory(browserLabel(id));
    const state = useAppStore.getState();
    if (!state.rightTabs.some((item) => item.id === id && item.kind === "browser")) return;
    state.patch({ browserHistory: { ...state.browserHistory, [id]: history } });
  } catch {
    // A tab that has not opened its CEF view yet has no history.
  }
}

export function activeBrowserId(): string | null {
  const state = useAppStore.getState();
  if (!state.rightOpen) return null;
  const tab = state.rightTabs.find((item) => item.id === state.activeRightTabId);
  return tab?.kind === "browser" ? tab.id : null;
}

export function focusBrowserAddress(): void {
  const state = useAppStore.getState();
  if (remotePanelUnavailable(state)) return;
  setTerminalPosition("right");
  const active = state.rightTabs.find((tab) => tab.id === state.activeRightTabId);
  let browser = active?.kind === "browser" ? active : state.rightTabs.find((tab) => tab.kind === "browser");
  if (!browser) browser = openBrowserTab() ?? undefined;
  if (!browser) return;
  useAppStore.getState().patch({ rightOpen: true, activeRightTabId: browser.id });
  globalThis.setTimeout(() => { if (typeof document !== "undefined") document.getElementById("browser-address")?.focus(); }, 60);
}

