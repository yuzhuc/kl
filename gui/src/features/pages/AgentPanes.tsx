import { useEffect, useState } from "react";
import Icon from "../../components/Icon";
import ToggleSwitch from "../../components/ToggleSwitch";
import ModalLayer from "../../components/ModalLayer";
import {
  agentConfigGet, agentConfigSet, agentList, configGet, configSetDefaultModel, memoryDelete, memoryList,
  memoryRead, memoryWrite, providerSetApiKey,
} from "../../core";
import {
  DEFAULT_AGENT_SETTINGS, agentSettingsPatch, parseAgentSettings,
  type AgentSettings, type EmojiUsage, type HeadingStyle, type OutputVerbosity, type PersonalStyle,
  type ReasoningSummary, type ToneLevel, type VisualAnswers,
} from "../../domain/agentConfig";
import { t } from "../../i18n";
import { errText } from "../../lib/model";
import { workspaceName } from "../../domain/sidebar";
import { asArray, asRecord, str } from "../../lib/parse";
import { flattenConfig } from "../../lib/usage";
import { useAppStore } from "../../state/appStore";
import { setPermissionMode } from "../app/actions/chatActions";
import { ensureCoreWritable } from "../app/actions/coreActions";
import { openConfiguredPath, runDoctor as runCoreDoctor } from "../app/actions/settingsActions";

type TFn = (zh: string) => string;
type ToastFn = (text: string, err?: boolean) => void;

function PaneShell({ children }: { children: React.ReactNode }) {
  return <div className="set-card">{children}</div>;
}

function Line({ title, sub, children }: { title: React.ReactNode; sub?: React.ReactNode; children?: React.ReactNode }) {
  return (
    <div className="set-line">
      <div className="grow"><div className="ttl">{title}</div>{sub ? <div className="sub">{sub}</div> : null}</div>
      {children}
    </div>
  );
}

function OptionSelect<T extends string>({ value, options, onChange, disabled = false }: {
  value: T;
  options: Array<[T, string]>;
  onChange: (value: T) => void;
  disabled?: boolean;
}) {
  return (
    <select className="text-input" value={value} disabled={disabled} onChange={(event) => onChange(event.target.value as T)}>
      {options.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
    </select>
  );
}

function DoctorChecks({ result }: { result: unknown }) {
  const root = asRecord(result);
  const checks = asArray(root, "checks").map((item) => {
    const row = asRecord(item);
    return { name: str(row, "name"), ok: row.ok === true, detail: str(row, "detail") };
  });
  if (checks.length === 0) return null;
  return <div className="settings-check-list">{checks.map((check) => (
    <div key={check.name} className="settings-check-row">
      <span className={check.ok ? "check-ok" : "check-fail"}>{check.ok ? "✓" : "✕"}</span>
      <span>{check.name}{check.detail ? ` — ${check.detail}` : ""}</span>
    </div>
  ))}</div>;
}

function doctorVersion(result: unknown): string {
  const root = asRecord(result);
  return str(root, "core_version", "coreVersion");
}

function doctorSummary(result: unknown, T: TFn, error = ""): string {
  if (error) return T("诊断失败：{0}").replace("{0}", error);
  if (!result) return "";
  const root = asRecord(result);
  let summary = root.ok === true ? T("诊断通过。") : T("诊断发现问题。");
  const version = doctorVersion(result);
  if (version) summary += ` Core ${version}`;
  return summary;
}

function useAgentSettings(T: TFn, showToast: ToastFn) {
  const canWrite = useAppStore((state) => !state.coreReadOnly);
  const [settings, setSettings] = useState<AgentSettings>(DEFAULT_AGENT_SETTINGS);
  const [loaded, setLoaded] = useState(false);
  const reload = async () => {
    try {
      setSettings(parseAgentSettings(await agentConfigGet()));
      setLoaded(true);
    } catch (error) {
      showToast(errText(error), true);
      setLoaded(true);
    }
  };
  useEffect(() => { void reload(); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const update = async (changes: Partial<AgentSettings>): Promise<boolean> => {
    if (!canWrite || !ensureCoreWritable()) return false;
    const previous = settings;
    const next = { ...settings, ...changes };
    setSettings(next);
    try {
      await agentConfigSet(agentSettingsPatch(changes));
      showToast(T("已保存"));
      return true;
    } catch (error) {
      setSettings(previous);
      showToast(errText(error), true);
      return false;
    }
  };
  return { settings, loaded, reload, update, canWrite };
}

export function ModelsPane({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const state = useAppStore();
  const { allModels, modelChoice, qualityMode, agentPreset, patch, doctorResult, doctorRunning, doctorError } = state;
  const { settings, update, canWrite } = useAgentSettings(T, showToast);
  const [selectedModel, setSelectedModel] = useState(modelChoice);
  const [apiKey, setApiKey] = useState("");
  const [providerId, setProviderId] = useState("");
  const [status, setStatus] = useState("");
  const [configPath, setConfigPath] = useState("");
  const [presets, setPresets] = useState<Array<{ id: string; name: string }>>([]);
  const [testing, setTesting] = useState(false);

  useEffect(() => {
    if (!selectedModel && modelChoice) setSelectedModel(modelChoice);
  }, [modelChoice, selectedModel]);

  useEffect(() => {
    void configGet().then((result) => setConfigPath(str(asRecord(result), "path"))).catch(() => undefined);
    void agentList().then((result) => {
      const rows = asArray(asRecord(result), "agents").map((raw) => {
        const row = asRecord(raw);
        return { id: str(row, "id"), name: str(row, "name") || str(row, "id") };
      }).filter((row) => row.id);
      setPresets(rows);
    }).catch(() => undefined);
  }, []);

  useEffect(() => {
    const provider = selectedModel.includes("/") ? selectedModel.split("/")[0] : "";
    setProviderId(provider || state.providers.find((row) => row.isDefault)?.id || state.providers[0]?.id || "");
  }, [selectedModel, state.providers]);

  const saveDefault = async () => {
    if (!ensureCoreWritable()) return;
    const separator = selectedModel.indexOf("/");
    if (separator <= 0) {
      setStatus(T("请选择要设为默认的模型。"));
      return;
    }
    const provider = selectedModel.slice(0, separator);
    const model = selectedModel.slice(separator + 1);
    try {
      await configSetDefaultModel(provider, model);
      patch({ modelChoice: selectedModel });
      setStatus(t("默认模型已切换为 {0} / {1}。", state.lang, [provider, model]));
    } catch (error) {
      setStatus(t("切换模型失败：{0}", state.lang, [errText(error)]));
    }
  };

  const saveKey = async () => {
    if (!ensureCoreWritable()) return;
    if (!apiKey.trim()) {
      setStatus(T("请先输入 API Key。"));
      return;
    }
    if (!providerId) {
      setStatus(T("KL Core 尚未报告可用的 Provider。"));
      return;
    }
    try {
      await providerSetApiKey(providerId, apiKey.trim());
      setApiKey("");
      setStatus(t("已把 {0} 的 API Key 写入 KL Core。", state.lang, [providerId]));
    } catch (error) {
      setStatus(t("保存 API Key 失败：{0}", state.lang, [errText(error)]));
    }
  };

  const runDoctor = async () => {
    if (testing || doctorRunning) return;
    setTesting(true);
    try {
      const result = await runCoreDoctor();
      const current = useAppStore.getState();
      if (current.doctorError) setStatus(t("诊断失败：{0}", state.lang, [current.doctorError]));
      else setStatus(asRecord(result).ok === true ? T("诊断通过。") : T("诊断发现问题。"));
    } catch (error) {
      setStatus(t("诊断失败：{0}", state.lang, [errText(error)]));
    } finally {
      setTesting(false);
    }
  };

  const testConnection = async () => {
    if (testing || doctorRunning) return;
    setTesting(true);
    try {
      const result = await runCoreDoctor();
      const version = doctorVersion(result);
      setStatus(version ? t("当前 Core 可用：{0}", state.lang, [version]) : T("当前 Core 可用。"));
    } catch (error) {
      setStatus(t("当前 Core 连接失败：{0}", state.lang, [errText(error)]));
    } finally {
      setTesting(false);
    }
  };

  const diagnosis = doctorSummary(doctorResult, T, doctorError);

  return (
    <>
      <div className="settings-section-title">{T("模型")}</div>
      <PaneShell>
        <Line title={T("默认模型")} sub={T("新聊天使用的 Provider 和模型，由 KL Core 执行。")}>
          <select className="text-input" style={{ width: 250 }} disabled={!canWrite} value={selectedModel} onChange={(event) => setSelectedModel(event.target.value)}>
            {!selectedModel && <option value="">{T("跟随 Core 默认")}</option>}
            {allModels.map((model) => {
              const choice = `${model.provider}/${model.model}`;
              return <option key={choice} value={choice}>{model.name || model.model} · {model.provider}</option>;
            })}
          </select>
          <button className="small-btn light" disabled={!canWrite} onClick={() => void saveDefault()}>{T("保存")}</button>
        </Line>
        <Line title={T("推理强度")} sub={T("KL Core 默认使用的推理强度；模型控件仍可临时覆盖。")}>
          <OptionSelect value={settings.reasoningEffort} disabled={!canWrite} onChange={(value) => void update({ reasoningEffort: value })} options={[
            ["default", "default"], ["none", "none"], ["minimal", "minimal"], ["low", "low"], ["medium", "medium"],
            ["high", "high"], ["xhigh", "xhigh"], ["max", "max"], ["ultra", "ultra"],
          ]} />
        </Line>
        <Line title={T("质量模式")} sub={T("每回合传给 Core 的质量模式；跟随默认时由 Core 配置决定。")}>
          <OptionSelect value={qualityMode} disabled={!canWrite} onChange={(value) => { if (ensureCoreWritable()) patch({ qualityMode: value }); }} options={[
            ["", T("跟随 Core 默认")], ["fast", "fast"], ["balanced", "balanced"], ["deep", "deep"],
          ]} />
        </Line>
        <Line title={T("智能体预设")} sub={T("由 Core 的 agent.list 提供；对后续回合生效。")}>
          <select className="text-input" disabled={!canWrite} value={agentPreset} onChange={(event) => { if (ensureCoreWritable()) patch({ agentPreset: event.target.value }); }}>
            <option value="">{T("跟随 Core 默认")}</option>
            {presets.map((preset) => <option key={preset.id} value={preset.id}>{preset.name === preset.id ? preset.id : `${preset.name} (${preset.id})`}</option>)}
          </select>
        </Line>
        <Line title={T("API Key")} sub={providerId ? `${providerId} · ${T("密钥只写入 Core，不会回显")}` : "—"}>
          <input className="text-input" type="password" style={{ width: 220 }} disabled={!canWrite} placeholder={T("输入新的 API Key")} value={apiKey} onChange={(event) => setApiKey(event.target.value)} />
          <button className="small-btn" disabled={!canWrite} onClick={() => void saveKey()}>{T("保存 Key")}</button>
        </Line>
        {status && <div className="provider-status" style={{ padding: "0 18px 12px" }}>{status}</div>}
      </PaneShell>

      <div className="settings-section-title">{T("连接状态")}</div>
      <PaneShell>
        <Line title="KL Core" sub={state.connected ? T("已连接") : (state.connectErr || T("未连接"))}>
          <button className="small-btn" disabled={testing} onClick={() => void testConnection()}>{testing ? T("测试中…") : T("测试连接")}</button>
        </Line>
        <Line title={T("版本")} sub={doctorVersion(doctorResult) || state.endpoint || "—"}>
          <button className="small-btn" disabled={testing || doctorRunning} onClick={() => void runDoctor()}>{testing || doctorRunning ? T("正在运行诊断…") : T("诊断")}</button>
        </Line>
        <Line title={T("配置文件")} sub={configPath || "—"}>
          <button className="small-btn" disabled={!configPath} onClick={() => configPath && void openConfiguredPath(configPath, state.klHome, T("打开 config.toml")).catch((error) => showToast(errText(error), true))}>{T("打开 config.toml")}</button>
        </Line>
        {diagnosis && <div className="doctor-summary">{diagnosis}</div>}
        <DoctorChecks result={doctorResult} />
      </PaneShell>

      <PaneShell>
        {allModels.length === 0 && <Line title={T("暂无模型")} />}
        {allModels.map((item) => {
          const choice = `${item.provider}/${item.model}`;
          return (
            <Line key={choice} title={item.name || item.model} sub={`${item.provider} · ${item.model}`}>
              <span className="pill">{item.enabled ? T("已启用") : T("已禁用")}</span>
              <button className="small-btn light" disabled={!canWrite || modelChoice === choice} onClick={() => { if (ensureCoreWritable()) void configSetDefaultModel(item.provider, item.model).then(() => patch({ modelChoice: choice })).catch((error) => showToast(errText(error), true)); }}>
                {modelChoice === choice ? T("当前默认") : T("设为默认")}
              </button>
            </Line>
          );
        })}
      </PaneShell>
    </>
  );
}

interface MemoryEntry { name: string; sizeBytes: number; }

function memoryEntries(result: unknown): MemoryEntry[] {
  return asArray(asRecord(result), "entries").map((raw) => {
    const row = asRecord(raw);
    return { name: str(row, "name"), sizeBytes: typeof row.size_bytes === "number" ? row.size_bytes : 0 };
  }).filter((row) => row.name);
}

export function PersonalizationPane({ T, showToast, onOpenMemory, onOpenAgents }: {
  T: TFn;
  showToast: ToastFn;
  onOpenMemory: () => void;
  onOpenAgents: () => void;
}) {
  const state = useAppStore();
  const { settings, update, canWrite } = useAgentSettings(T, showToast);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [memoryStatus, setMemoryStatus] = useState("");
  const [instructions, setInstructions] = useState("");
  const [savingInstructions, setSavingInstructions] = useState(false);

  useEffect(() => { setInstructions(settings.customInstructions); }, [settings.customInstructions]);

  useEffect(() => {
    if (!confirmDelete) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      setConfirmDelete(false);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [confirmDelete]);

  const deleteAll = async () => {
    if (!ensureCoreWritable()) return;
    setConfirmDelete(false);
    const sessionId = state.activeSession || state.ephemeralSessionId || state.sessions[0]?.id || "";
    if (!sessionId) {
      setMemoryStatus(T("先打开一个聊天会话，然后重试。"));
      return;
    }
    try {
      const entries = memoryEntries(await memoryList(sessionId, "user"));
      for (const entry of entries) await memoryDelete(sessionId, entry.name, "user");
      setMemoryStatus(t("已删除 {0} 条记忆", state.lang, [entries.length]));
      showToast(t("已删除 {0} 条记忆", state.lang, [entries.length]));
    } catch (error) {
      setMemoryStatus(t("无法删除记忆：{0}", state.lang, [errText(error)]));
    }
  };

  const saveInstructions = async () => {
    if (savingInstructions) return;
    setSavingInstructions(true);
    const ok = await update({ customInstructions: instructions });
    setSavingInstructions(false);
    if (ok) showToast(T("已保存。下一个回合生效。"));
  };

  const styleRow = (title: string, value: string, options: Array<[string, string]>, onChange: (value: string) => void) => (
    <Line title={title}>
      <OptionSelect value={value} disabled={!canWrite} options={options} onChange={onChange} />
    </Line>
  );

  return (
    <>
      <div className="settings-section-title">{T("KL 记忆")}</div>
      <div className="settings-desc-line">{T("配置 KL 如何管理记忆")}</div>
      <PaneShell>
        <Line title={T("记忆摘要")} sub={T("查看 KL 对你的了解概览。对于希望它始终记住的信息，可以使用自定义指令。")}>
          <button className="small-btn" onClick={onOpenMemory}>{T("管理")}</button>
        </Line>
        <Line title={T("启用 KL 记忆功能")} sub={T("根据本机上的聊天创建记忆，并使用这些记忆为此后的本地聊天提供个性化体验")}>
          <ToggleSwitch checked={settings.memoryEnabled} disabled={!canWrite} label={T("启用 KL 记忆功能")} onChange={(value) => void update({ memoryEnabled: value })} />
        </Line>
        <Line title={T("删除 KL 记忆")} sub={T("删除本机上的全部 KL 记忆")}>
          <button className="small-btn danger" disabled={!canWrite} onClick={() => setConfirmDelete(true)}>{T("删除")}</button>
        </Line>
        <div className="provider-status" style={{ padding: "0 18px 12px" }}>{T("KL 可能会使用记忆功能，对发送给搜索服务的查询进行个性化处理。")}</div>
        {memoryStatus && <div className="provider-status" style={{ padding: "0 18px 12px" }}>{memoryStatus}</div>}
      </PaneShell>

      <div className="settings-section-title">{T("配置 KL 在本机管理记忆的方式")}</div>
      <PaneShell>
        <div className="settings-section-heading">{T("基础风格和语气")}</div>
        {styleRow(T("基础风格和语气"), settings.personalStyle, [
          ["default", T("默认")], ["friendly", T("亲切")], ["professional", T("专业")],
        ], (value) => void update({ personalStyle: value as PersonalStyle }))}
        {styleRow(T("亲切程度"), settings.warmth, [
          ["default", T("默认")], ["low", T("低")], ["high", T("高")],
        ], (value) => void update({ warmth: value as ToneLevel }))}
        {styleRow(T("热情程度"), settings.enthusiasm, [
          ["default", T("默认")], ["low", T("低")], ["high", T("高")],
        ], (value) => void update({ enthusiasm: value as ToneLevel }))}
        {styleRow(T("表情符号"), settings.emojiUsage, [
          ["default", T("默认")], ["less", T("少用")], ["more", T("多用")],
        ], (value) => void update({ emojiUsage: value as EmojiUsage }))}
        {styleRow(T("可视化回答"), settings.visualAnswers, [
          ["default", T("默认")], ["off", T("关闭")], ["on", T("开启")],
        ], (value) => void update({ visualAnswers: value as VisualAnswers }))}
        {styleRow(T("标题和列表"), settings.headingStyle, [
          ["default", T("默认")], ["concise", T("简洁")], ["detailed", T("详细")],
        ], (value) => void update({ headingStyle: value as HeadingStyle }))}
      </PaneShell>

      <div className="settings-section-title">{T("自定义指令")}</div>
      <PaneShell>
        <Line title="AGENTS.md" sub={T("编辑所选机器上的 AGENTS.md 文件。代码仓库的说明也可能适用。")}>
          <button className="icon-btn" title={T("编辑 AGENTS.md")} aria-label={T("编辑 AGENTS.md")} onClick={onOpenAgents}>
            <Icon name="chevR" size={10} />
          </button>
        </Line>
        <div className="settings-textarea-row">
          <div className="ttl">{T("自定义指令")}</div>
          <div className="sub">{T("为 KL 提供适用于所有聊天的额外指令")}</div>
          <textarea className="text-input" value={instructions} onChange={(event) => setInstructions(event.target.value)} placeholder={T("为 KL 提供适用于所有聊天的额外指令")} />
          <div className="settings-row-actions">
            <button className="small-btn light" disabled={!canWrite || savingInstructions} onClick={() => void saveInstructions()}>{T("保存指令")}</button>
          </div>
        </div>
      </PaneShell>

      <ModalLayer open={confirmDelete} onBackdrop={() => setConfirmDelete(false)}>
        <div className="modal" role="alertdialog" aria-modal="true" onMouseDown={(event) => event.stopPropagation()}>
          <h3>{T("删除 KL 记忆")}</h3>
          <p>{T("删除本机上的全部 KL 记忆")}</p>
          <div className="acts">
            <button className="small-btn" onClick={() => setConfirmDelete(false)}>{T("取消")}</button>
            <button className="small-btn danger" disabled={!canWrite} onClick={() => void deleteAll()}>{T("删除")}</button>
          </div>
        </div>
      </ModalLayer>
    </>
  );
}

export function MemoryPane({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const state = useAppStore();
  const canWrite = !state.coreReadOnly;
  const [scope, setScope] = useState<"workspace" | "user">("workspace");
  const [entries, setEntries] = useState<MemoryEntry[]>([]);
  const [name, setName] = useState("");
  const [content, setContent] = useState("");
  const [status, setStatus] = useState(T("打开此页时从 KL Core 读取。"));
  const sessionId = state.activeSession || state.ephemeralSessionId || state.sessions[0]?.id || "";

  const refresh = async () => {
    if (!sessionId) {
      setEntries([]);
      setStatus(T("先打开一个聊天会话，然后点刷新。"));
      return;
    }
    try {
      const next = memoryEntries(await memoryList(sessionId, scope));
      setEntries(next);
      setStatus(next.length === 0 ? T("还没有记忆条目。") : t("共 {0} 条记忆", state.lang, [next.length]));
    } catch (error) {
      setStatus(t("无法读取记忆：{0}", state.lang, [errText(error)]));
    }
  };

  useEffect(() => { void refresh(); }, [sessionId, scope]); // eslint-disable-line react-hooks/exhaustive-deps

  const load = async (entryName: string) => {
    if (!sessionId) return;
    try {
      const result = asRecord(await memoryRead(sessionId, entryName, scope));
      setName(entryName);
      setContent(str(result, "content"));
      setStatus(t("已载入 {0}", state.lang, [entryName]));
    } catch (error) {
      setStatus(t("无法读取 {0}：{1}", state.lang, [entryName, errText(error)]));
    }
  };

  const save = async () => {
    if (!ensureCoreWritable()) return;
    const entryName = name.trim();
    if (!entryName) { setStatus(T("先填写条目名称。")); return; }
    if (!sessionId) { setStatus(T("先打开一个聊天会话，然后点刷新。")); return; }
    try {
      await memoryWrite(sessionId, entryName, content, scope);
      setStatus(t("已保存 {0}", state.lang, [entryName]));
      showToast(t("已保存 {0}", state.lang, [entryName]));
      await refresh();
    } catch (error) {
      setStatus(t("无法保存：{0}", state.lang, [errText(error)]));
    }
  };

  const remove = async () => {
    if (!ensureCoreWritable()) return;
    const entryName = name.trim();
    if (!entryName) { setStatus(T("先选择或填写要删除的条目。")); return; }
    if (!sessionId) { setStatus(T("先打开一个聊天会话，然后点刷新。")); return; }
    try {
      await memoryDelete(sessionId, entryName, scope);
      setName("");
      setContent("");
      setStatus(t("已删除 {0}", state.lang, [entryName]));
      await refresh();
    } catch (error) {
      setStatus(t("无法删除：{0}", state.lang, [errText(error)]));
    }
  };

  return (
    <>
      <PaneShell>
        <div className="set-line">
          <div className="grow">
            <div className="ttl">{T("记忆条目")}</div>
            <div className="sub">{status}</div>
          </div>
          <div className="seg">
            <button className={scope === "user" ? "on" : ""} onClick={() => setScope("user")}>{T("用户")}</button>
            <button className={scope === "workspace" ? "on" : ""} onClick={() => setScope("workspace")}>{T("工作区")}</button>
          </div>
          <button className="small-btn" onClick={() => void refresh()}>{T("刷新")}</button>
          <button className="small-btn" onClick={() => { setName(""); setContent(""); setStatus(T("输入名称与内容后保存。")); }}>{T("新建")}</button>
        </div>
        <div className="sub" style={{ padding: "0 18px 12px" }}>
          {scope === "user" ? T("用户记忆保存在 KL Home，对所有项目生效。") : T("工作区记忆保存在当前项目，只在该项目内生效。")}
        </div>
        {entries.length === 0 && <div className="provider-status" style={{ padding: "0 18px 12px" }}>{T("还没有记忆条目")}</div>}
        {entries.map((entry) => (
          <button key={entry.name} className="memory-entry-row" onClick={() => void load(entry.name)}>
            <span>{entry.name}</span>
            <span className="muted">{entry.sizeBytes ? `${entry.sizeBytes} B` : "—"}</span>
          </button>
        ))}
      </PaneShell>

      <div className="settings-section-title">{T("编辑条目")}</div>
      <PaneShell>
        <div className="provider-section-title" style={{ margin: "0 0 6px" }}>{T("编辑条目")}</div>
        <div className="settings-textarea-row">
          <input className="text-input" placeholder={T("条目名称")} value={name} onChange={(event) => setName(event.target.value)} />
          <textarea className="text-input" value={content} onChange={(event) => setContent(event.target.value)} placeholder={T("记忆内容")} />
          <div className="settings-row-actions">
            <button className="small-btn danger" disabled={!canWrite} onClick={() => void remove()}>{T("删除条目")}</button>
            <button className="small-btn light" disabled={!canWrite} onClick={() => void save()}>{T("保存")}</button>
          </div>
        </div>
      </PaneShell>
    </>
  );
}

export function ConfigPane({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const state = useAppStore();
  const { settings, update, canWrite } = useAgentSettings(T, showToast);
  const [path, setPath] = useState("");
  const [rows, setRows] = useState<Array<[string, string]>>([]);
  const [sandbox, setSandbox] = useState("—");
  const [status, setStatus] = useState(T("打开此页时从 KL Core 读取。"));
  const { doctorResult, doctorRunning, doctorError } = state;
  const [busy, setBusy] = useState(false);

  const refresh = async () => {
    if (busy) return;
    setBusy(true);
    setStatus(T("正在读取…"));
    try {
      const result = asRecord(await configGet());
      const config = asRecord(result.config);
      setPath(str(result, "path"));
      setRows(flattenConfig(config));
      setSandbox(config.sandbox === undefined ? "—" : flattenConfig(config.sandbox).map(([key, value]) => `${key}=${value}`).join(" · ") || "—");
      setStatus(T("打开此页时从 KL Core 读取。"));
    } catch (error) {
      setStatus(t("无法读取配置：{0}", state.lang, [errText(error)]));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => { void refresh(); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const runDoctor = async () => {
    if (busy || doctorRunning) return;
    setBusy(true);
    try {
      const result = await runCoreDoctor();
      const current = useAppStore.getState();
      if (current.doctorError) setStatus(t("诊断失败：{0}", state.lang, [current.doctorError]));
      else setStatus(asRecord(result).ok === true ? T("诊断通过。") : T("诊断发现问题。"));
    } catch (error) {
      setStatus(t("诊断失败：{0}", state.lang, [errText(error)]));
    } finally {
      setBusy(false);
    }
  };

  const diagnosis = doctorSummary(doctorResult, T, doctorError);
  const configFilePath = path || (state.klHome ? `${state.klHome.replace(/[\\/]+$/, "")}/config.toml` : "");
  const openConfig = () => {
    if (configFilePath) void openConfiguredPath(configFilePath, state.klHome, T("打开 config.toml")).catch((error) => showToast(errText(error), true));
  };
  return (
    <>
      <div className="settings-section-title">{T("智能体默认设置")}</div>
      <div className="config-workspace-row">
        <span>{state.workspace ? workspaceName(state.workspace) : "—"}</span>
        <button className="subtle-link" disabled={!configFilePath} onClick={openConfig}>{T("打开 config.toml ↗")}</button>
      </div>
      <PaneShell>
        <Line title={T("批准策略")} sub={T("选择 KL 何时请求批准")}>
          <OptionSelect value={state.permissionMode} disabled={!canWrite} onChange={(value) => void setPermissionMode(value)} options={[
            ["ask", T("请求批准")], ["auto", T("帮我批准")], ["full", T("完全访问")],
          ]} />
        </Line>
        <Line title={T("沙盒设置")} sub={T("选择 KL 运行命令时的权限范围")}>
          <span className="set-value" title={T("由 KL Core 的 config.toml 决定")}>{sandbox}</span>
        </Line>
        <Line title={T("允许网络访问")} sub={T("当沙盒设为工作空间写入时允许网络访问")}>
          <ToggleSwitch checked={settings.networkAccess} disabled={!canWrite} label={T("允许网络访问")} onChange={(value) => void update({ networkAccess: value })} />
        </Line>
        <Line title={T("网页搜索")} sub={T("选择 KL 访问网络的方式")}>
          <ToggleSwitch checked={settings.webSearch} disabled={!canWrite} label={T("网页搜索")} onChange={(value) => void update({ webSearch: value })} />
        </Line>
        <Line title={T("输出详细程度")} sub={T("选择 KL 回复包含细节的详细程度")}>
          <OptionSelect value={settings.outputVerbosity} disabled={!canWrite} onChange={(value) => void update({ outputVerbosity: value as OutputVerbosity })} options={[
            ["default", T("模型默认")], ["concise", T("简洁")], ["detailed", T("详细")],
          ]} />
        </Line>
        <Line title={T("推理摘要")} sub={T("选择 KL 总结其推理的方式")}>
          <OptionSelect value={settings.reasoningSummary} disabled={!canWrite} onChange={(value) => void update({ reasoningSummary: value as ReasoningSummary })} options={[
            ["auto", T("自动")], ["off", T("关闭")], ["detailed", T("详细")],
          ]} />
        </Line>
      </PaneShell>

      <div className="settings-section-title">{T("工作空间依赖项")}</div>
      <PaneShell>
        <Line title={T("诊断工作空间中的问题")} sub={T("检查当前捆绑包并记录诊断日志")}>
          <button className="small-btn" disabled={busy || doctorRunning} onClick={() => void runDoctor()}>{busy || doctorRunning ? T("正在运行诊断…") : T("诊断")}</button>
        </Line>
        <Line title={T("当前版本")} sub={doctorVersion(doctorResult) || "—"} />
      </PaneShell>

      <div className="settings-section-title settings-section-title-row">
        <span>{T("KL Core 配置")}</span>
        <button className="small-btn" disabled={busy} onClick={() => void refresh()}>{T("刷新")}</button>
      </div>
      <div className="settings-desc-line">{status}</div>
      <PaneShell>
        <div className="config-value-row">
          <span>{T("配置文件")}</span>
          <span title={configFilePath}>{configFilePath || "—"}</span>
        </div>
        {rows.length === 0 && <div className="config-empty">{T("点击刷新，从 KL Core 读取配置。")}</div>}
        {rows.map(([key, value]) => (
          <div key={key} className="config-value-row">
            <span>{key}</span>
            <span title={value}>{value || "—"}</span>
          </div>
        ))}
        {diagnosis && <div className="doctor-summary">{diagnosis}</div>}
        <DoctorChecks result={doctorResult} />
      </PaneShell>
    </>
  );
}

export function GeneralAgentCard({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const { settings, update, canWrite } = useAgentSettings(T, showToast);
  return (
    <>
      <div className="set-line">
        <div className="grow"><div className="ttl">{T("可用推理强度")}</div><div className="sub">{T("选择在模型控件中显示哪些推理强度级别。可用性因模型而异。")}</div></div>
        <button className="small-btn" onClick={() => useAppStore.getState().patch({ pane: "Models", lastSettingsPane: "Models" })}>{T("管理")}</button>
      </div>
      <div className="set-line">
        <div className="grow"><div className="ttl">{T("插件")}</div><div className="sub">{T("允许 KL 使用已安装的插件")}</div></div>
        <ToggleSwitch checked={settings.pluginsEnabled} disabled={!canWrite} label={T("插件")} onChange={(value) => void update({ pluginsEnabled: value })} />
      </div>
    </>
  );
}









