import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ reviewRun: vi.fn() }));

vi.mock("../../../core", () => ({ reviewRun: mocks.reviewRun }));

import { useAppStore } from "../../../state/appStore";
import { runReview } from "./reviewActions";

describe("code review action", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useAppStore.setState({
      lang: "zh", workspace: "D:/project", home: "D:/home", connected: true,
      reviewMode: "strict", reviewInstructions: "check auth", reviewFullFiles: true,
      reviewRunning: false, reviewStatus: "", reviewFindings: [],
    });
  });

  it("runs review with saved preferences and stores findings", async () => {
    mocks.reviewRun.mockResolvedValueOnce({
      summary: "审查完成",
      findings: [{ severity: "high", file: "src/a.ts", line: 7, rule: "auth", evidence: "missing", recommendation: "fix" }],
    });

    await runReview();

    expect(mocks.reviewRun).toHaveBeenCalledWith("D:/project", {
      mode: "strict", instructions: "check auth", fullFiles: true,
    });
    expect(useAppStore.getState()).toMatchObject({
      reviewRunning: false,
      reviewStatus: "审查完成",
      reviewFindings: [{ severity: "high", location: "src/a.ts:7", rule: "auth", evidence: "missing", recommendation: "fix" }],
    });
  });

  it("does not issue a duplicate review while one is running", async () => {
    useAppStore.setState({ reviewRunning: true });
    await runReview();
    expect(mocks.reviewRun).not.toHaveBeenCalled();
  });
});
