import { describe, expect, it } from "vitest";
import { isValidBranchPrefix, isValidWorktreeName, resolveWorktreeRoot, worktreeTargetPath } from "./worktree";

describe("worktree settings", () => {
  it("validates names and prefixes like Avalonia", () => {
    expect(isValidWorktreeName("feature_1-a.b")).toBe(true);
    expect(isValidWorktreeName(".")).toBe(false);
    expect(isValidWorktreeName("bad/name")).toBe(false);
    expect(isValidWorktreeName("")).toBe(false);
    expect(isValidBranchPrefix("kl/")).toBe(true);
    expect(isValidBranchPrefix("")).toBe(true);
    expect(isValidBranchPrefix("../bad")).toBe(false);
    expect(isValidBranchPrefix("-bad")).toBe(false);
    expect(isValidBranchPrefix("kl space/")).toBe(false);
  });

  it("resolves the default, home-relative, and user-profile roots", () => {
    expect(resolveWorktreeRoot("D:/repo", "", "C:/Users/me")).toBe("D:/repo/.kl/worktrees");
    expect(resolveWorktreeRoot("D:/repo", "~/trees", "C:/Users/me")).toBe("C:/Users/me/trees");
    expect(resolveWorktreeRoot("D:/repo", "%USERPROFILE%/trees", "C:/Users/me")).toBe("C:/Users/me/trees");
    expect(worktreeTargetPath("D:/repo", "~/trees", "feature", "C:/Users/me")).toBe("C:/Users/me/trees/feature");
  });
});
