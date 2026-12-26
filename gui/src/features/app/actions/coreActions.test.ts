import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  coreReconnect: vi.fn(),
  sessionTakeWriteLease: vi.fn(),
}));

vi.mock("../../../core", () => ({
  coreReconnect: mocks.coreReconnect,
  sessionTakeWriteLease: mocks.sessionTakeWriteLease,
}));

import { useAppStore } from "../../../state/appStore";
import { applyCoreConnectionInfo, blockRemoteLocalPath, ensureCoreWritable, takeOverCoreWrite } from "./coreActions";

describe("Core connection actions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useAppStore.setState({
      lang: "zh", connected: true, coreVersion: "", protocolVersion: 0,
      coreReadOnly: false, coreBannerText: "", coreReconnecting: false,
      remoteCoreEndpoint: "", activeSession: null, ephemeralSessionId: null,
    });
  });

  it("tracks Core version and read-only writer state from a session snapshot", () => {
    applyCoreConnectionInfo({ core_version: "1.2.3", protocol_version: 1, is_writer: false });
    expect(useAppStore.getState()).toMatchObject({
      coreVersion: "1.2.3", protocolVersion: 1, coreReadOnly: true,
    });
    expect(useAppStore.getState().coreBannerText).toContain("只读观察者");
    applyCoreConnectionInfo({ is_writer: true });
    expect(useAppStore.getState()).toMatchObject({ coreReadOnly: false, coreBannerText: "" });
  });

  it("keeps session writer state unchanged during a detached reconnect", () => {
    useAppStore.setState({ coreReadOnly: true, coreBannerText: "observer" });
    applyCoreConnectionInfo({ core_version: "2.0.0", is_writer: false }, { includeWriter: false });
    expect(useAppStore.getState()).toMatchObject({
      coreVersion: "2.0.0", coreReadOnly: true, coreBannerText: "observer",
    });
  });

  it("denies Core writes for an observer and restores them after takeover", () => {
    useAppStore.setState({ coreReadOnly: true });
    const toast = vi.spyOn(useAppStore.getState(), "showToast").mockImplementation(() => undefined);
    expect(ensureCoreWritable()).toBe(false);
    expect(toast).toHaveBeenCalledWith(expect.stringContaining("另一客户端"), true);
    useAppStore.setState({ coreReadOnly: false });
    expect(ensureCoreWritable()).toBe(true);
  });

  it("blocks local path actions only while Core is remote", () => {
    const toast = vi.spyOn(useAppStore.getState(), "showToast").mockImplementation(() => undefined);
    expect(blockRemoteLocalPath("打开插件目录")).toBe(false);
    useAppStore.setState({ remoteCoreEndpoint: "tcp://127.0.0.1:8787" });
    expect(blockRemoteLocalPath("打开插件目录")).toBe(true);
    expect(toast).toHaveBeenCalledWith(expect.stringContaining("远程 KL Core 模式下打开插件目录不可用"), true);
  });

  it("takes over the write lease and updates the observer banner", async () => {
    useAppStore.setState({ coreReadOnly: true, coreBannerText: "observer" });
    mocks.sessionTakeWriteLease.mockResolvedValue({ writer: true });
    const toast = vi.spyOn(useAppStore.getState(), "showToast").mockImplementation(() => undefined);
    await takeOverCoreWrite();
    expect(useAppStore.getState()).toMatchObject({ coreReadOnly: false, coreBannerText: "", coreReconnecting: false });
    expect(toast).toHaveBeenCalledWith("已接管该会话的写入。");
  });
});

