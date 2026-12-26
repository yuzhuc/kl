import { describe, expect, it } from "vitest";
import { normalizeUiState } from "../lib/uiState";
import { toUiState } from "./persistence";
import { useAppStore } from "./appStore";

describe("state compatibility", () => {
  it("hydrates Avalonia PascalCase workspaces and starts with the right panel closed", () => {
    const raw = normalizeUiState({
      Language: "en",
      ThemeMode: "light",
      Workspaces: [{
        Id: "w1",
        Name: "kl",
        Path: "D:\\kl",
        Sessions: [{ Id: "s1", Title: "hello", IsPinned: true, InputTokens: 10 }],
      }],
      ActiveWorkspaceId: "w1",
      ActiveSessionId: "s1",
      TerminalPanelOpen: true,
      TerminalPosition: "right",
      TerminalPanelSize: 420,
      PinnedIds: ["s1"],
      FutureField: { kept: true },
    });
    useAppStore.getState().hydrate(raw);
    const state = useAppStore.getState();
    expect(state.lang).toBe("en");
    expect(state.effectiveTheme).toBe("light");
    expect(state.workspace).toBe("D:\\kl");
    expect(state.sessions).toHaveLength(1);
    expect(state.sessions[0]).toMatchObject({ id: "s1", workspace: "D:\\kl", pinned: true, inputTokens: 10 });
    expect(state.activeSession).toBe("s1");
    expect(state.rightOpen).toBe(false);
    expect(state.rightTabs).toHaveLength(0);
    expect(state.activeRightTabId).toBe("");
    expect(state.terminalPosition).toBe("right");
    expect(state.terminalPanelSize).toBe(420);
  });

  it("writes sessions back under workspaces and keeps unknown raw fields", () => {
    const state = useAppStore.getState();
    const written = toUiState(state, { FutureField: { kept: true } } as never);
    expect(written.workspaces?.[0].sessions?.[0]).toMatchObject({ id: "s1", workspace: "D:\\kl" });
    expect((written.FutureField as { kept: boolean }).kept).toBe(true);
    expect(written.activeSessionId).toBe("s1");
    expect(written.terminalPanelOpen).toBe(false);
  });

  it("preserves untitled Avalonia library notes so their first line remains the title", () => {
    const raw = normalizeUiState({
      LibraryItems: [{
        Id: "note-1",
        Title: "",
        Content: "First line\nbody",
        CreatedAt: "2026-01-01T00:00:00Z",
        UpdatedAt: "2026-01-02T00:00:00Z",
        IsStarred: true,
        IsUploaded: false,
      }],
    });
    expect(raw.libraryItems?.[0]).toMatchObject({ id: "note-1", title: "", content: "First line\nbody", isStarred: true });
    useAppStore.getState().hydrate(raw);
    expect(toUiState(useAppStore.getState()).libraryItems?.[0].title).toBe("");
  });
  it("supports multiple browser and terminal tabs with stable activation", () => {
    const store = useAppStore.getState();
    store.hydrate({});
    const browser = useAppStore.getState().addRightTab("browser");
    const terminal = useAppStore.getState().addRightTab("terminal", { shell: "cmd" });
    expect(useAppStore.getState().rightTabs.map((tab) => tab.kind)).toEqual(["browser", "terminal"]);
    expect(useAppStore.getState().activeRightTabId).toBe(terminal.id);
    useAppStore.getState().closeRightTab(terminal.id);
    expect(useAppStore.getState().activeRightTabId).toBe(browser.id);
    useAppStore.getState().closeRightTab(browser.id);
    expect(useAppStore.getState().rightOpen).toBe(false);
  });
});