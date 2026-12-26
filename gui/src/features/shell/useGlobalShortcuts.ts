import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { windowExitBackground } from "../../core";
import { sameWorkspace, sortSessions, workspaceName } from "../../domain/sidebar";
import { t } from "../../i18n";
import {
  formatCombo, isModifierOnlyKey, matchShortcutAction, shortcutConflict, shortcutGesture,
  type ShortcutAction,
} from "../../lib/hotkeys";
import { useAppStore } from "../../state/appStore";
import { copyLastCodeBlock, respondApproval } from "../app/actions/chatActions";
import {
  activeBrowserId, cycleRightTab, newBrowserTab, reloadBrowser, toggleTerminalPanel,
} from "../app/actions/rightPanelActions";
import {
  archiveSession, markSessionUnread, newSession, openSession, openWorkspaceDialog,
  selectAdjacentSession, togglePin,
} from "../app/actions/sessionActions";

function numericKey(event: KeyboardEvent): number | null {
  if (/^[0-9]$/.test(event.key)) return Number(event.key);
  if (event.code?.startsWith("Digit")) return Number(event.code.slice(5));
  if (event.code?.startsWith("Numpad")) return Number(event.code.slice(6));
  return null;
}

async function runSessionSlot(slot: number): Promise<void> {
  const state = useAppStore.getState();
  const sorted = sortSessions(state.sessions.filter((session) => !session.archived), state.sessionSort);
  const inWorkspace = sorted.filter((session) => sameWorkspace(session.workspace, state.workspace));
  const visible = inWorkspace.length > 0 ? inWorkspace : sorted;
  const session = visible[slot];
  if (session) await openSession(session);
}

async function handleShortcut(action: ShortcutAction): Promise<void> {
  const state = useAppStore.getState();
  const win = getCurrentWindow();
  switch (action) {
    case "newChat":
      await newSession(false);
      break;
    case "newEphemeral":
      await newSession(true);
      break;
    case "archiveChat": {
      const active = state.sessions.find((session) => session.id === state.activeSession);
      if (active) await archiveSession(active, true);
      break;
    }
    case "copyLastCodeBlock":
      await copyLastCodeBlock();
      break;
    case "markUnread": {
      const active = state.sessions.find((session) => session.id === state.activeSession);
      if (active) markSessionUnread(active.id, !active.unread);
      break;
    }
    case "togglePin":
      if (state.activeSession) togglePin(state.activeSession);
      break;
    case "searchSessions":
      if (state.settingsOpen) document.getElementById("settings-search")?.focus();
      else if (state.page === "plugins") {
        (document.getElementById("plugin-search") ?? document.getElementById("skill-search"))?.focus();
      }
      else globalThis.dispatchEvent(new CustomEvent("kl-focus-session-search"));
      break;
    case "openSettings":
      state.openSettings();
      break;
    case "showShortcuts":
      state.openSettings("Shortcuts");
      break;
    case "toggleTerminal":
      toggleTerminalPanel();
      break;
    case "closeWindow":
      if (state.closeWindowAction === "shortcut") state.patch({ closeConfirm: true });
      else await win.close().catch(() => undefined);
      break;
    case "quit":
      await windowExitBackground().catch(() => undefined);
      break;
    case "openFolder":
      await openWorkspaceDialog();
      break;
    case "toggleSidebar":
    case "toggleNavPanel":
      state.toggleSidebar();
      break;
    case "switchChatWork":
      state.setMode(state.mode === "chat" ? "work" : "chat");
      break;
    case "browserNewTab":
      newBrowserTab();
      break;
    case "browserReload": {
      const id = activeBrowserId();
      if (id) await reloadBrowser(id);
      break;
    }
    case "previousSidebarItem":
      await selectAdjacentSession(-1);
      break;
    case "nextSidebarItem":
      await selectAdjacentSession(1);
      break;
    case "previousTab":
      cycleRightTab(-1);
      break;
    case "nextTab":
      cycleRightTab(1);
      break;
    case "zoomIn":
      state.patch({ fontSize: Math.min(20, state.fontSize + 1) });
      break;
    case "zoomOut":
      state.patch({ fontSize: Math.max(12, state.fontSize - 1) });
      break;
    case "zoomReset":
      state.patch({ fontSize: 14 });
      break;
    case "fullscreen": {
      const fullscreen = await win.isFullscreen().catch(() => false);
      await win.setFullscreen(!fullscreen).catch(() => undefined);
      break;
    }
  }
}

export function useGlobalShortcuts(): void {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.defaultPrevented || event.isComposing || event.repeat) return;
      const state = useAppStore.getState();
      const T = (zh: string) => t(zh, state.lang);

      if (event.key === "Escape" && state.closeConfirm) {
        event.preventDefault();
        state.patch({ closeConfirm: false });
        return;
      }

      if (event.key === "Escape" && (state.workspaceRename || state.agentsEditor || state.createProjectOpen || state.cleanupOpen || state.sessionDeleteTarget || state.paletteOpen)) {
        event.preventDefault();
        if (state.sessionDeleteTarget) state.patch({ sessionDeleteTarget: null });
        else if (state.agentsEditor) state.patch({ agentsEditor: null });
        else if (state.cleanupOpen) state.patch({ cleanupOpen: false });
        else if (state.createProjectOpen) state.patch({ createProjectOpen: false });
        else if (state.workspaceRename) state.patch({ workspaceRename: null });
        else state.patch({ paletteOpen: false });
        return;
      }

      if (state.shortcutCapture) {
        event.preventDefault();
        if (event.key === "Escape") {
          state.patch({ shortcutCapture: null, shortcutCaptureStatus: "" });
          return;
        }
        if (isModifierOnlyKey(event.key)) return;
        const combo = formatCombo(event);
        if (!combo) return;
        const conflict = shortcutConflict(state.shortcutCapture as ShortcutAction, combo, state.shortcutBindings);
        if (conflict) {
          state.patch({ shortcutCaptureStatus: `${combo} ${T("已用于")} “${state.lang === "en" ? conflict.en : conflict.zh}”` });
          return;
        }
        state.patch({
          shortcutBindings: { ...state.shortcutBindings, [state.shortcutCapture]: combo },
          shortcutCapture: null,
          shortcutCaptureStatus: "",
        });
        return;
      }

      if (event.key === "Escape") {
        if (state.pendingApproval) {
          event.preventDefault();
          void respondApproval("deny");
          return;
        }
        if (state.settingsOpen) {
          event.preventDefault();
          if (state.settingsSearch) state.patch({ settingsSearch: "" });
          else state.closeSettings();
          return;
        }
        if (state.notificationsOpen) {
          event.preventDefault();
          state.patch({ notificationsOpen: false });
          return;
        }
      }

      const slot = numericKey(event);
      if (state.numberShortcuts && slot !== null) {
        const ctrlOnly = (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey;
        const altOnly = event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey;
        if (ctrlOnly && slot >= 1 && slot <= 5) {
          event.preventDefault();
          const page = (["chat", "library", "plugins", "automation", "projects"] as const)[slot - 1];
          state.patch({ settingsOpen: false, page });
          return;
        }
        if (altOnly && slot >= 1 && slot <= 9) {
          event.preventDefault();
          void runSessionSlot(slot - 1);
          return;
        }
      }

      const action = matchShortcutAction(event, state.shortcutBindings);
      if (!action) return;
      event.preventDefault();
      void handleShortcut(action);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);
}

export function shortcutDisplayGesture(action: ShortcutAction, overrides: Record<string, string>): string {
  return shortcutGesture(action, overrides);
}

export function workspaceLabel(path: string): string {
  return workspaceName(path);
}
