import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  appLogWrite: vi.fn(),
  doctor: vi.fn(),
  findReadme: vi.fn(),
  openExternal: vi.fn(),
  openNewWindow: vi.fn(),
  runDoctor: vi.fn(),
  windowExitBackground: vi.fn(),
  getVersion: vi.fn(),
}));

vi.mock("@tauri-apps/api/app", () => ({ getVersion: mocks.getVersion }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    isFullscreen: vi.fn().mockResolvedValue(false),
    setFullscreen: vi.fn().mockResolvedValue(undefined),
  }),
}));
vi.mock("../../../core", () => ({
  appLogWrite: mocks.appLogWrite,
  doctor: mocks.doctor,
  findReadme: mocks.findReadme,
  openExternal: mocks.openExternal,
  openNewWindow: mocks.openNewWindow,
  windowExitBackground: mocks.windowExitBackground,
}));
vi.mock("./chatActions", () => ({ dismissFullAccessWarning: vi.fn() }));
vi.mock("./sessionActions", () => ({
  newSession: vi.fn(),
  openCreateProjectDialog: vi.fn(),
  openSession: vi.fn(),
  openWorkspaceDialog: vi.fn(),
  selectAdjacentSession: vi.fn(),
}));
vi.mock("./rightPanelActions", () => ({
  activeBrowserId: vi.fn(),
  backBrowser: vi.fn(),
  cycleRightTab: vi.fn(),
  focusBrowserAddress: vi.fn(),
  forwardBrowser: vi.fn(),
  navigateTab: vi.fn(),
  newBrowserTab: vi.fn(),
  reloadBrowser: vi.fn(),
  toggleRightPanel: vi.fn(),
  toggleTerminalPanel: vi.fn(),
  toggleTerminalPosition: vi.fn(),
}));
vi.mock("./settingsActions", () => ({ runDoctor: mocks.runDoctor }));

import { useAppStore } from "../../../state/appStore";
import { menuAction } from "./chromeActions";

describe("title-bar menu actions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.appLogWrite.mockResolvedValue(undefined);
    mocks.doctor.mockResolvedValue(null);
    mocks.findReadme.mockResolvedValue(null);
    mocks.openExternal.mockResolvedValue(undefined);
    mocks.openNewWindow.mockResolvedValue(undefined);
    mocks.runDoctor.mockResolvedValue({ ok: true });
    mocks.windowExitBackground.mockResolvedValue(undefined);
    mocks.getVersion.mockResolvedValue("0.1.0");
    useAppStore.setState({ lang: "zh", workspace: "D:/repo", remoteCoreEndpoint: "" });
  });

  afterEach(() => vi.restoreAllMocks());

  it("opens the discovered local README for Help > Docs", async () => {
    mocks.findReadme.mockResolvedValue("D:/repo/README.md");
    await menuAction("help-docs");
    expect(mocks.findReadme).toHaveBeenCalledWith("D:/repo");
    expect(mocks.openExternal).toHaveBeenCalledWith("D:/repo/README.md");
  });

  it("blocks local Help > Docs paths under remote Core", async () => {
    useAppStore.setState({ remoteCoreEndpoint: "tcp://127.0.0.1:9000" });
    const toast = vi.spyOn(useAppStore.getState(), "showToast").mockImplementation(() => undefined);
    await menuAction("help-docs");
    expect(mocks.findReadme).not.toHaveBeenCalled();
    expect(mocks.openExternal).not.toHaveBeenCalled();
    expect(toast).toHaveBeenCalledWith(expect.stringContaining("远程 KL Core 模式下"), true);
  });

  it("opens the latest release for Help > Updates", async () => {
    await menuAction("help-updates");
    expect(mocks.openExternal).toHaveBeenCalledWith("https://github.com/yuzhuc/kl/releases/latest");
  });

  it("opens Models and shares the full doctor result for Help > Troubleshooting", async () => {
    await menuAction("help-troubleshoot");
    expect(mocks.runDoctor).toHaveBeenCalledTimes(1);
    expect(useAppStore.getState()).toMatchObject({ settingsOpen: true, pane: "Models", lastSettingsPane: "Models" });
  });

  it("reports GUI and Core versions in a toast like Avalonia", async () => {
    mocks.getVersion.mockResolvedValue("0.1.0");
    mocks.doctor.mockResolvedValue({ core_version: "1.2.3" });
    const toast = vi.spyOn(useAppStore.getState(), "showToast").mockImplementation(() => undefined);
    await menuAction("help-about");
    expect(toast).toHaveBeenCalledWith("KL GUI 0.1.0 · KL Core 1.2.3");
  });
});
