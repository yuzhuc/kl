import { coreReconnect, sessionTakeWriteLease } from "../../../core";
import { t } from "../../../i18n";
import { errText } from "../../../lib/model";
import { asRecord, num, str } from "../../../lib/parse";
import { useAppStore } from "../../../state/appStore";

export function ensureCoreWritable(): boolean {
  const state = useAppStore.getState();
  if (!state.coreReadOnly) return true;
  state.showToast(readOnlyBanner(state.lang), true);
  return false;
}

export function blockRemoteLocalPath(label: string): boolean {
  const state = useAppStore.getState();
  if (!state.remoteCoreEndpoint.trim()) return false;
  state.showToast(t("远程 KL Core 模式下{0}不可用（该操作只能作用于 Core 所在机器）。", state.lang, [t(label, state.lang)]), true);
  return true;
}

function readOnlyBanner(lang: "zh" | "en"): string {
  return t("另一客户端正在写入此会话；当前窗口为只读观察者。", lang);
}

export function applyCoreConnectionInfo(info: unknown, options: { includeWriter?: boolean } = {}): void {
  const row = asRecord(info);
  const state = useAppStore.getState();
  const version = str(row, "core_version", "coreVersion");
  const protocol = num(row.protocol_version, state.protocolVersion);
  const includeWriter = options.includeWriter !== false;
  const hasWriter = typeof row.is_writer === "boolean";
  const readOnly = includeWriter && hasWriter ? row.is_writer === false : state.coreReadOnly;
  state.patch({
    ...(version ? { coreVersion: version } : {}),
    ...(protocol ? { protocolVersion: protocol } : {}),
    ...(includeWriter ? {
      coreReadOnly: readOnly,
      coreBannerText: readOnly ? readOnlyBanner(state.lang) : "",
    } : {}),
  });
}

export async function reconnectCurrentCore(): Promise<void> {
  const state = useAppStore.getState();
  if (state.coreReconnecting) return;
  state.patch({
    coreReconnecting: true,
    coreBannerText: t("正在重新连接 KL Core…", state.lang),
  });
  try {
    const info = await coreReconnect();
    const hasSession = Boolean(state.activeSession || state.ephemeralSessionId);
    applyCoreConnectionInfo(info, { includeWriter: hasSession });
    useAppStore.getState().patch({
      connected: true,
      connectErr: "",
      coreReconnecting: false,
      ...(hasSession ? {} : { coreBannerText: "" }),
    });
  } catch (error) {
    const current = useAppStore.getState();
    current.patch({
      connected: false,
      connectErr: errText(error),
      coreReconnecting: false,
      coreBannerText: t("KL Core 连接失败：{0}", current.lang, [errText(error)]),
    });
  }
}

export async function takeOverCoreWrite(): Promise<void> {
  const state = useAppStore.getState();
  if (state.coreReconnecting) return;
  state.patch({ coreReconnecting: true });
  try {
    const result = await sessionTakeWriteLease();
    const current = useAppStore.getState();
    current.patch({
      coreReadOnly: !result.writer,
      coreBannerText: result.writer ? "" : t("另一客户端仍在写入此会话，请稍后再试。", current.lang),
    });
    if (result.writer) current.showToast(t("已接管该会话的写入。", current.lang));
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
  } finally {
    useAppStore.getState().patch({ coreReconnecting: false });
  }
}

