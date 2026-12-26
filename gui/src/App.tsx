import { useCallback, useEffect, useRef } from "react";
import { clampedTerminalSize, type TerminalPosition } from "./domain/layout";
import { t } from "./i18n";
import type { UiState } from "./lib/uiState";
import { useAppStore } from "./state/appStore";
import { useAppBootstrap } from "./features/app/useAppBootstrap";
import { setRightPanelOpen } from "./features/app/actions/rightPanelActions";
import { focusComposer } from "./features/app/focusComposer";
import MainPages from "./features/pages/MainPages";
import AppModals from "./features/shell/AppModals";
import CommandPalette from "./features/shell/CommandPalette";
import ContentTopBar from "./features/shell/ContentTopBar";
import PaneSplitter from "./features/shell/PaneSplitter";
import SettingsShell from "./features/shell/SettingsShell";
import Sidebar from "./features/shell/Sidebar";
import TitleBar from "./features/shell/TitleBar";
import { useBrowserSurface } from "./features/shell/useBrowserSurface";
import { useGlobalShortcuts } from "./features/shell/useGlobalShortcuts";
import { usePaneLayout } from "./features/shell/usePaneLayout";
import WindowResizeHandles from "./features/shell/WindowResizeHandles";

function titleForWorkspace(path: string): string {
  const name = path.split(/[/\\]/).filter(Boolean).pop();
  return name ? `KL — ${name}` : "KL";
}

export default function App() {
  const lang = useAppStore((state) => state.lang);
  const page = useAppStore((state) => state.page);
  const connected = useAppStore((state) => state.connected);
  const connectErr = useAppStore((state) => state.connectErr);
  const bootStage = useAppStore((state) => state.bootStage);
  const splashOn = useAppStore((state) => state.splashOn);
  const splashDone = useAppStore((state) => state.splashDone);
  const motionOn = useAppStore((state) => state.motionOn);
  const settingsOpen = useAppStore((state) => state.settingsOpen);
  const sidebarOpen = useAppStore((state) => state.sidebarOpen);
  const sidebarW = useAppStore((state) => state.sidebarW);
  const rightOpen = useAppStore((state) => state.rightOpen);
  const terminalPosition = useAppStore((state) => state.terminalPosition);
  const terminalPanelSize = useAppStore((state) => state.terminalPanelSize);
  const remoteCoreEndpoint = useAppStore((state) => state.remoteCoreEndpoint);
  const closeConfirm = useAppStore((state) => state.closeConfirm);
  const pendingInput = useAppStore((state) => state.pendingInput);
  const workspaceRename = useAppStore((state) => state.workspaceRename);
  const agentsEditor = useAppStore((state) => state.agentsEditor);
  const paletteOpen = useAppStore((state) => state.paletteOpen);
  const createProjectOpen = useAppStore((state) => state.createProjectOpen);
  const cleanupOpen = useAppStore((state) => state.cleanupOpen);
  const sessionDeleteTarget = useAppStore((state) => state.sessionDeleteTarget);
  const workspace = useAppStore((state) => state.workspace);
  const browserHostRef = useRef<HTMLDivElement | null>(null);
  const T = (zh: string) => t(zh, lang);

  const onHydrated = useCallback((ui: UiState) => {
    document.title = titleForWorkspace(ui.workspace ?? "");
  }, []);
  useAppBootstrap({ onHydrated });
  useGlobalShortcuts();

  useEffect(() => {
    document.title = titleForWorkspace(workspace);
  }, [workspace]);

  const panelPosition: TerminalPosition = terminalPosition;
  const layout = usePaneLayout({
    ready: connected,
    motionOn,
    panelActive: page === "chat" && !remoteCoreEndpoint.trim(),
    sidebarOpen,
    sidebarW,
    panelPosition,
    panelOpen: rightOpen,
    panelSize: terminalPanelSize,
    onSidebarOpenChange: (open) => useAppStore.getState().patch({ sidebarOpen: open }),
    onSidebarWChange: (width) => useAppStore.getState().patch({ sidebarW: width }),
    onPanelOpenChange: setRightPanelOpen,
    onPanelSizeChange: (size) => useAppStore.getState().patch({
      terminalPanelSize: clampedTerminalSize(panelPosition, size),
    }),
  });

  const browserBlocked = layout.panelAnimating || settingsOpen || Boolean(pendingInput) || closeConfirm || Boolean(workspaceRename) || Boolean(agentsEditor) || paletteOpen || createProjectOpen || cleanupOpen || Boolean(sessionDeleteTarget);
  useBrowserSurface(browserHostRef, browserBlocked);

  const settingsReturnRef = useRef<HTMLElement | null>(null);
  const settingsWasOpenRef = useRef(false);
  useEffect(() => {
    const wasOpen = settingsWasOpenRef.current;
    if (settingsOpen && !wasOpen) {
      const active = document.activeElement;
      settingsReturnRef.current = active instanceof HTMLElement && active !== document.body ? active : null;
    } else if (!settingsOpen && wasOpen) {
      const target = settingsReturnRef.current;
      settingsReturnRef.current = null;
      if (target?.isConnected && !target.closest(".settings")) target.focus();
      else if (page === "chat") focusComposer();
    }
    settingsWasOpenRef.current = settingsOpen;
  }, [page, settingsOpen]);

  const splashText = bootStage === 0
    ? T("GUI 加载中")
    : bootStage === 1
      ? T("界面加载中")
      : bootStage === 2
        ? (connectErr || T("连接中…"))
        : T("就绪");

  return (
    <div className="app">
      {splashOn && (
        <div className={"splash" + (splashDone ? " done" : "")} aria-hidden={splashDone}>
          <div className="splash-title">KL</div>
          <div className="splash-status">{splashText}</div>
          <div className="splash-bar"><span style={{ width: `${Math.min(100, (bootStage + 1) * 25)}%` }} /></div>
        </div>
      )}

      <TitleBar />

      <div className="body" ref={layout.bodyRef}>
        <Sidebar renderedWidth={layout.renderedSidebarW} savedWidth={layout.sidebarW} open={sidebarOpen} />

        <div className="main-column">
          {page !== "chat" && !settingsOpen && <ContentTopBar />}
          <div className="main-pages">
            <MainPages
              panelVisible={layout.panelVisible}
              renderedPanelExtent={layout.renderedPanelExtent}
              browserHostRef={browserHostRef}
              bottomEdge={layout.bottomEdge}
            />
          </div>
        </div>

        {settingsOpen && <SettingsShell width={layout.settingsSidebarW} edge={layout.settingsEdge} />}

        {!settingsOpen && (
          <>
            <PaneSplitter side="left" edge={layout.leftEdge} title={T("拖动调整侧边栏")} />
            {panelPosition === "right" && <PaneSplitter side="right" edge={layout.rightEdge} title={T("拖动调整右侧面板")} />}
          </>
        )}
      </div>

      <CommandPalette />
      <AppModals />
      <WindowResizeHandles />
    </div>
  );
}
