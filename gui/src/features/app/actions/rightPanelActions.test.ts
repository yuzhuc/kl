import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  browserHistory: vi.fn(),
}));

vi.mock("../../../core", () => ({
  browserBack: vi.fn(),
  browserClose: vi.fn(),
  browserForward: vi.fn(),
  browserHistory: mocks.browserHistory,
  browserReload: vi.fn(),
  onTermExit: vi.fn(),
  onTermOutput: vi.fn(),
  termClose: vi.fn(),
  termCreate: vi.fn(),
  termResize: vi.fn(),
  termWrite: vi.fn(),
}));

import { useAppStore } from "../../../state/appStore";
import {
  applyBrowserError, applyBrowserLoading, applyBrowserNavigation, applyBrowserTitle, cycleRightTab, focusBrowserAddress,
  navigateTab, newBrowserTab, openTerminalTab, refreshBrowserHistory, setRightPanelOpen,
  setTerminalPosition, toggleRightPanel, toggleTerminalPosition,
} from "./rightPanelActions";

describe("browser navigation state", () => {
  beforeEach(() => {
    mocks.browserHistory.mockReset();
    useAppStore.setState({
      rightOpen: false, rightTabs: [], activeRightTabId: "", browserHistory: {},
      remoteCoreEndpoint: "", terminalPosition: "bottom", terminalPanelSize: 260,
    });
  });

  it("creates a browser tab when dragging the empty panel open", () => {
    setRightPanelOpen(true);
    const state = useAppStore.getState();
    expect(state.rightOpen).toBe(true);
    expect(state.rightTabs).toHaveLength(1);
    expect(state.rightTabs[0]?.kind).toBe("browser");
    expect(state.activeRightTabId).toBe(state.rightTabs[0]?.id);
  });

  it("switches an uncustomized panel to the right dock default width", () => {
    useAppStore.setState({ terminalPosition: "bottom", terminalPanelSize: 260, rightOpen: false, rightTabs: [] });
    setTerminalPosition("right");
    expect(useAppStore.getState()).toMatchObject({ terminalPosition: "right", terminalPanelSize: 462 });
    toggleRightPanel();
    expect(useAppStore.getState().rightOpen).toBe(true);
    expect(useAppStore.getState().terminalPanelSize).toBe(462);
  });

  it("does not open the local panel when remote Core is configured", () => {
    useAppStore.setState({ remoteCoreEndpoint: "tcp://127.0.0.1:9000", rightOpen: false, rightTabs: [], terminalPosition: "bottom" });
    toggleRightPanel();
    toggleTerminalPosition();
    expect(newBrowserTab()).toBeNull();
    expect(openTerminalTab()).toBeNull();
    focusBrowserAddress();
    setRightPanelOpen(true);
    expect(useAppStore.getState()).toMatchObject({
      rightOpen: false, rightTabs: [], terminalPosition: "bottom",
    });
  });

  it("opens a closed right panel when cycling tabs", () => {
    const first = useAppStore.getState().addRightTab("browser", { url: "https://first.example/" });
    const second = useAppStore.getState().addRightTab("browser", { url: "https://second.example/" });
    useAppStore.setState({ rightOpen: false, activeRightTabId: first.id });
    cycleRightTab(1);
    expect(useAppStore.getState()).toMatchObject({
      rightOpen: true, activeRightTabId: second.id,
    });
  });

  it("opens the right panel when focusing an existing browser tab", () => {
    const tab = useAppStore.getState().addRightTab("browser", { url: "https://example.com/" });
    useAppStore.setState({ rightOpen: false });
    focusBrowserAddress();
    expect(useAppStore.getState()).toMatchObject({ rightOpen: true, activeRightTabId: tab.id });
  });

  it("bumps explicit navigation without rewriting it when the webview reports a URL", () => {
    const tab = useAppStore.getState().addRightTab("browser", { url: "https://example.com/" });
    expect(tab.navigationId).toBe(1);

    navigateTab(tab.id, "https://example.com/docs");
    let current = useAppStore.getState().rightTabs.find((item) => item.id === tab.id);
    expect(current).toMatchObject({ url: "https://example.com/docs", navigationId: 2 });

    applyBrowserNavigation(tab.id, "https://example.com/next");
    current = useAppStore.getState().rightTabs.find((item) => item.id === tab.id);
    expect(current).toMatchObject({ url: "https://example.com/next", navigationId: 2 });

    applyBrowserTitle(tab.id, "  Next page  ");
    current = useAppStore.getState().rightTabs.find((item) => item.id === tab.id);
    expect(current?.title).toBe("Next page");
  });

  it("tracks browser loading and errors independently", () => {
    const tab = useAppStore.getState().addRightTab("browser", { url: "https://example.com/" });
    applyBrowserError(tab.id, "https://example.com/");
    expect(useAppStore.getState().rightTabs.find((item) => item.id === tab.id)).toMatchObject({
      loading: false,
      browserError: "https://example.com/",
    });

    applyBrowserLoading(tab.id, true);
    expect(useAppStore.getState().rightTabs.find((item) => item.id === tab.id)).toMatchObject({
      loading: true,
      browserError: undefined,
    });

    applyBrowserLoading(tab.id, false);
    expect(useAppStore.getState().rightTabs.find((item) => item.id === tab.id)).toMatchObject({ loading: false });
  });

  it("refreshes history flags without overwriting the tab URL", async () => {
    const tab = useAppStore.getState().addRightTab("browser", { url: "https://example.com/" });
    applyBrowserNavigation(tab.id, "https://example.com/current");
    mocks.browserHistory.mockResolvedValue({
      canGoBack: true,
      canGoForward: false,
      url: "https://example.com/stale",
    });

    await refreshBrowserHistory(tab.id);

    const state = useAppStore.getState();
    expect(state.rightTabs.find((item) => item.id === tab.id)?.url).toBe("https://example.com/current");
    expect(state.browserHistory[tab.id]).toMatchObject({ canGoBack: true, canGoForward: false });
  });

  it("ignores history results for a closed tab", async () => {
    const tab = useAppStore.getState().addRightTab("browser", { url: "https://example.com/" });
    useAppStore.getState().closeRightTab(tab.id);
    mocks.browserHistory.mockResolvedValue({ canGoBack: true, canGoForward: true, url: "https://example.com/" });

    await refreshBrowserHistory(tab.id);

    expect(useAppStore.getState().browserHistory[tab.id]).toBeUndefined();
  });
});
