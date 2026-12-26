import { reviewRun } from "../../../core";
import { parseReviewResult } from "../../../domain/review";
import { t } from "../../../i18n";
import { errText } from "../../../lib/model";
import { useAppStore } from "../../../state/appStore";

export async function runReview(): Promise<void> {
  const state = useAppStore.getState();
  if (state.reviewRunning) return;
  const workspace = state.workspace || state.home;
  const T = (zh: string, values?: Array<string | number>) => t(zh, state.lang, values);
  if (!workspace) {
    state.patch({ reviewStatus: T("当前项目路径不可用。") });
    return;
  }

  state.patch({ reviewRunning: true, reviewStatus: T("正在审查…") });
  try {
    const result = await reviewRun(workspace, {
      mode: state.reviewMode,
      instructions: state.reviewInstructions,
      fullFiles: state.reviewFullFiles,
    });
    const parsed = parseReviewResult(result);
    useAppStore.getState().patch({
      reviewFindings: parsed.findings,
      reviewStatus: parsed.summary || (parsed.findings.length === 0
        ? T("审查完成：没有发现问题。")
        : T("审查完成：{0} 个发现。", [parsed.findings.length])),
    });
  } catch (error) {
    useAppStore.getState().patch({
      reviewFindings: [],
      reviewStatus: T("审查失败：{0}", [errText(error)]),
    });
  } finally {
    useAppStore.getState().patch({ reviewRunning: false });
  }
}
