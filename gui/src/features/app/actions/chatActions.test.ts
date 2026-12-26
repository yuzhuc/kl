import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  permissionsGet: vi.fn(),
  permissionsSet: vi.fn(),
  sessionList: vi.fn(),
  sessionTurnStart: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("../../../core", () => ({
  directoryExists: vi.fn(), fileRead: vi.fn(), fileReadOptional: vi.fn(), fileWrite: vi.fn(),
  listDir: vi.fn(), permissionsGet: mocks.permissionsGet, permissionsSet: mocks.permissionsSet,
  sessionArchive: vi.fn(), sessionCompact: vi.fn(), sessionCreate: vi.fn(), sessionDelete: vi.fn(),
  sessionFork: vi.fn(), sessionHistory: vi.fn(), sessionList: mocks.sessionList, sessionRename: vi.fn(),
  sessionRespondApproval: vi.fn(), sessionRespondUserInput: vi.fn(), sessionSwitch: vi.fn(),
  sessionTurnCancel: vi.fn(), sessionTurnStart: mocks.sessionTurnStart, turnCancelForSession: vi.fn(),
}));

import { useAppStore } from "../../../state/appStore";
import { setActiveSessionId } from "../../../state/runtime";
import { sendPrompt, setPermissionMode } from "./chatActions";

describe("permission mode synchronization", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useAppStore.setState({ lang: "zh", coreReadOnly: false, permissionMode: "ask", showFullWarn: false });
  });

  it("restores the Core-authoritative mode when permissions.set fails", async () => {
    mocks.permissionsSet.mockRejectedValueOnce(new Error("permission write failed"));
    mocks.permissionsGet.mockResolvedValueOnce({ approval_mode: "ask" });
    const toast = vi.spyOn(useAppStore.getState(), "showToast").mockImplementation(() => undefined);

    await setPermissionMode("auto");

    expect(useAppStore.getState().permissionMode).toBe("ask");
    expect(toast).toHaveBeenCalledWith(expect.stringContaining("permission write failed"), true);
  });

  it("does not rewrite an observer's permission mode", async () => {
    useAppStore.setState({ coreReadOnly: true });
    const toast = vi.spyOn(useAppStore.getState(), "showToast").mockImplementation(() => undefined);

    await setPermissionMode("full");

    expect(useAppStore.getState().permissionMode).toBe("ask");
    expect(mocks.permissionsSet).not.toHaveBeenCalled();
    expect(toast).toHaveBeenCalledWith(expect.stringContaining("另一客户端"), true);
  });
});


describe("chat prompt rewrites", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setActiveSessionId(null);
    mocks.sessionList.mockResolvedValue({ sessions: [] });
    mocks.sessionTurnStart.mockResolvedValue({ turn_id: "t1" });
  });

  it("sends the preserved model prompt while keeping the displayed attachment summary", async () => {
    setActiveSessionId("s1");
    useAppStore.setState({
      lang: "zh", coreReadOnly: false, busy: false, workspace: "D:/repo", modelChoice: "p/m",
      effort: "high", agentPreset: "", qualityMode: "",
      msgs: [
        { role: "user", text: "fix\n\n附件：main.ts", seq: 4 },
        { role: "assistant", text: "old reply" },
      ],
      draft: "", attachments: [],
    });
    const modelPrompt = 'fix\n\n<attachment name="main.ts" path="D:\\work\\main.ts">const x = 1;</attachment>';

    await sendPrompt("fix\n\n附件：main.ts", [], {
      replaceFromIndex: 0,
      rewindFromSeq: 4,
      modelPrompt,
    });

    expect(mocks.sessionTurnStart).toHaveBeenCalledWith(modelPrompt, expect.objectContaining({
      provider: "p", model: "m", reasoningEffort: "high", rewindFromSeq: 4,
    }));
    expect(useAppStore.getState().msgs[0]).toMatchObject({
      role: "user", text: "fix\n\n附件：main.ts", apiText: modelPrompt, pending: true,
    });
  });
});