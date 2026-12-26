import { useEffect, useMemo, useState, type ReactNode } from "react";
import ToggleSwitch from "../../components/ToggleSwitch";
import { openExternal, type ProviderModelsResult } from "../../core";
import {
  DEFAULT_REASONING_LEVELS, PROVIDER_PROTOCOLS, REASONING_LEVELS, isHttpUrl, normalizeProviderId, protocolUrl,
  reasoningDefault, validateProviderModel, validateProviderWebsite, type ProviderModelDraft,
} from "../../domain/providerConfig";
import { validateProviderProfile } from "../../domain/providerProfile";
import { t } from "../../i18n";
import type { ProviderModelConfig, ProviderProtocol, ProviderProtocolUrls, ProviderRow } from "../../lib/model";
import { useAppStore } from "../../state/appStore";
import {
  emptyProviderForm, providerCreate, providerFetchModels, providerRemove, providerRemoveModel, providerSaveConnection, saveProviderCache,
  providerSaveKey, providerSaveModel, providerSetModelEnabled, providerToggle, type ProviderForm,
} from "../app/actions/settingsActions";

function Line({ title, sub, children }: { title: ReactNode; sub?: ReactNode; children?: ReactNode }) {
  return (
    <div className="set-line">
      <div className="grow"><div className="ttl">{title}</div>{sub ? <div className="sub">{sub}</div> : null}</div>
      {children}
    </div>
  );
}

function providerLabel(protocol: string): string {
  return PROVIDER_PROTOCOLS.find((item) => item.id === protocol)?.label ?? protocol;
}

function formatTokens(value: number): string {
  if (value < 1000) return String(value);
  return `${Number((value / 1000).toFixed(1))}k`;
}

function profileFor(row: ProviderRow, profiles: ReturnType<typeof useAppStore.getState>["providerProfiles"]) {
  const key = (row.id || row.name || "").toLowerCase();
  const profile = profiles[key] ?? profiles[row.id ?? ""] ?? profiles[row.name ?? ""];
  return {
    name: profile?.displayName.trim() || row.name || row.id || "provider",
    note: profile ? profile.note.trim() : (row.note?.trim() || ""),
    website: profile ? profile.website.trim() : (row.website?.trim() || ""),
  };
}

function addProviderError(form: ProviderForm, T: (zh: string) => string): string {
  if (!form.name.trim()) return T("请填写提供商名称。");
  if (!validateProviderWebsite(form.website)) return T("官网链接必须是完整的 http:// 或 https:// 地址。");
  if (!form.baseUrl.trim()) return T("请填写请求地址。");
  if (!isHttpUrl(form.baseUrl)) return T("请求地址必须是完整的 http:// 或 https:// 地址。");
  return "";
}

function modelErrorMessage(code: string | null, T: (zh: string) => string): string {
  switch (code) {
    case "model-id-required": return T("请填写模型 ID。");
    case "model-url-invalid": return T("模型 URL 必须是完整的 http:// 或 https:// 地址。");
    case "context-invalid": return T("上下文窗口必须是正整数。");
    case "threshold-invalid": return T("压缩阈值必须在 0 到 1 之间。");
    case "output-invalid": return T("最大输出 tokens 必须是正整数。");
    case "model-duplicate": return T("这个提供商下已经有同名模型。");
    case "reasoning-required": return T("请至少启用一个思考等级。");
    default: return "";
  }
}

export default function ProvidersPane() {
  const state = useAppStore();
  const { providers, providerProfiles, lang, patch, showToast, coreReadOnly } = state;
  const T = (zh: string) => t(zh, lang);
  const [selectedId, setSelectedId] = useState("");
  const [addOpen, setAddOpen] = useState(false);
  const [addBusy, setAddBusy] = useState(false);
  const [addError, setAddError] = useState("");
  const [form, setForm] = useState<ProviderForm>(emptyProviderForm);
  const selected = providers.find((row) => (row.id || row.name || "").toLowerCase() === selectedId);

  useEffect(() => {
    if (!addOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      setAddOpen(false);
      setAddError("");
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [addOpen]);

  if (selected) {
    return <ProviderDetail
      key={selectedId}
      provider={selected}
      onBack={() => setSelectedId("")}
      onDeleted={() => setSelectedId("")}
    />;
  }

  const openDetail = (row: ProviderRow) => {
    const key = (row.id || row.name || "").toLowerCase();
    if (!key) return;
    setAddOpen(false);
    setSelectedId(key);
  };

  const saveProvider = async () => {
    const error = addProviderError(form, T);
    setAddError(error);
    if (error || addBusy) return;
    setAddBusy(true);
    const id = normalizeProviderId(form.name);
    const ok = await providerCreate(form);
    setAddBusy(false);
    if (!ok) return;
    setAddOpen(false);
    setForm(emptyProviderForm());
    setAddError("");
    showToast(t("已写入 {0}；可在提供商详情中继续添加模型。", lang, [id]));
  };

  const summary = providers.length === 0
    ? T("尚未接入模型提供商。")
    : t("已接入 {0} 个提供商 · 支持同时启用多个模型提供商", lang, [providers.length]);

  return (
    <>
      <div className="set-card">
        <div className="set-line">
          <div className="grow">
            <div className="ttl">{T("提供商连接")}</div>
            <div className="sub">{summary}</div>
          </div>
          <button
            className="small-btn light"
            onClick={() => { setAddError(""); setAddOpen((open) => !open); }}
          >{T("添加提供商")}</button>
        </div>
        {addOpen && (
          <div className="provider-inline-card">
            <div className="provider-form-head">
              <div>
                <div className="provider-form-title">{T("接入新的模型提供商")}</div>
                <div className="sub2">{T("填写基础请求地址并选择后缀；保存时会为三种协议自动生成完整地址。")}</div>
              </div>
              <button className="subtle-btn" onClick={() => { setAddOpen(false); setAddError(""); }}>{T("取消")}</button>
            </div>
            <div className="provider-grid-2">
              <label className="provider-field">
                <span>{T("名称")}</span>
                <input className="text-input" placeholder="DeepSeek" value={form.name} onChange={(event) => setForm({ ...form, name: event.target.value })} />
              </label>
              <label className="provider-field">
                <span>{T("备注（可选）")}</span>
                <input className="text-input" placeholder={T("例如：团队共享额度")} value={form.note} onChange={(event) => setForm({ ...form, note: event.target.value })} />
              </label>
            </div>
            <label className="provider-field">
              <span>{T("官网链接（可选）")}</span>
              <input className="text-input" placeholder="https://www.deepseek.com" value={form.website} onChange={(event) => setForm({ ...form, website: event.target.value })} />
            </label>
            <div className="provider-field">
              <span>{T("请求地址")}</span>
              <div className="provider-url-row">
                <input className="text-input" placeholder="https://api.deepseek.com" value={form.baseUrl} onChange={(event) => setForm({ ...form, baseUrl: event.target.value })} />
                <select className="text-input" value={form.suffixIndex} onChange={(event) => setForm({ ...form, suffixIndex: Number(event.target.value) })}>
                  <option value={0}>null</option>
                  <option value={1}>/xxx</option>
                  <option value={2}>/v1/xxx</option>
                </select>
              </div>
              <span className="provider-hint">{T("null 原样保存；/xxx 和 /v1/xxx 会按协议自动补全三种地址。")}</span>
            </div>
            <div className="provider-key-row">
              <label className="provider-field grow">
                <span>{T("API Key（可选）")}</span>
                <input className="text-input" type="password" placeholder={T("只保存在本机凭据目录")} value={form.apiKey} onChange={(event) => setForm({ ...form, apiKey: event.target.value })} />
              </label>
              <button className="small-btn light provider-submit" disabled={coreReadOnly || addBusy} onClick={() => void saveProvider()}>
                {addBusy ? T("保存中…") : T("接入提供商")}
              </button>
            </div>
            {addError && <div className="provider-error">{addError}</div>}
          </div>
        )}
      </div>

      {providers.length > 0 ? (
        <div className="set-card">
          {providers.map((provider) => {
            const key = (provider.id || provider.name || "").toLowerCase();
            const profile = profileFor(provider, providerProfiles);
            const modelNames = provider.models ?? [];
            return (
              <Line
                key={key}
                title={profile.name}
                sub={`${profile.note || T("已接入的模型提供商")} · ${modelNames.join(" · ") || "—"}`}
              >
                {profile.website && (
                  <button className="small-btn" onClick={() => void openExternal(profile.website).catch((error) => showToast(String(error), true))}>
                    {T("官网链接")}
                  </button>
                )}
                <button className="small-btn" onClick={() => openDetail(provider)}>{T("编辑")}</button>
                <ToggleSwitch
                  checked={provider.enabled !== false}
                  disabled={coreReadOnly}
                  label={T("启用或停用此提供商")}
                  onChange={(enabled) => { if (enabled !== (provider.enabled !== false)) void providerToggle(provider); }}
                />
              </Line>
            );
          })}
        </div>
      ) : (
        <div className="set-card provider-empty">
          <div className="ttl">{T("尚未接入模型提供商")}</div>
          <div className="sub">{T("添加任意兼容的模型提供商，保存后会自动出现在这里。")}</div>
        </div>
      )}
    </>
  );
}

function ProviderDetail({ provider, onBack, onDeleted }: {
  provider: ProviderRow;
  onBack: () => void;
  onDeleted: () => void;
}) {
  const state = useAppStore();
  const { providerProfiles, lang, patch, showToast, coreReadOnly } = state;
  const T = (zh: string) => t(zh, lang);
  const id = provider.id || provider.name || "";
  const profile = profileFor(provider, providerProfiles);
  const [edit, setEdit] = useState({ displayName: profile.name, note: profile.note, website: profile.website });
  const [editError, setEditError] = useState("");
  const [detailStatus, setDetailStatus] = useState("");
  const [connectionStatus, setConnectionStatus] = useState("");
  const [connection, setConnection] = useState(() => {
    const urls = {} as Record<ProviderProtocol, string>;
    for (const protocol of PROVIDER_PROTOCOLS) {
      urls[protocol.id] = provider.protocols?.[protocol.id]
        ?? provider.configuredModels?.find((model) => model.protocol === protocol.id && model.url)?.url
        ?? "";
    }
    return {
      urls,
      enabled: Object.fromEntries(PROVIDER_PROTOCOLS.map((protocol) => [protocol.id, Boolean(urls[protocol.id])])) as Record<ProviderProtocol, boolean>,
    };
  });
  const [modelFormOpen, setModelFormOpen] = useState(false);
  const [editingModel, setEditingModel] = useState<ProviderModelConfig | null>(null);
  const [modelDraft, setModelDraft] = useState<ProviderModelDraft>({
    id: "", protocol: "openai-chat", url: "", contextWindow: "128000", compactThreshold: "0.8",
    maxOutputTokens: "8192", reasoningEfforts: [...DEFAULT_REASONING_LEVELS],
  });
  const [modelDefault, setModelDefault] = useState("medium");
  const [modelError, setModelError] = useState("");
  const [fetchStatus, setFetchStatus] = useState("");
  const [fetching, setFetching] = useState(false);
  const [fetched, setFetched] = useState<ProviderModelsResult | null>(null);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [keyDraft, setKeyDraft] = useState("");
  const models = provider.configuredModels ?? [];

  useEffect(() => {
    if (!modelFormOpen && !deleteOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      if (modelFormOpen) {
        setModelFormOpen(false);
        setEditingModel(null);
      } else {
        setDeleteOpen(false);
        setDetailStatus("");
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [deleteOpen, modelFormOpen]);

  const saveProfile = () => {
    const error = validateProviderProfile(edit);
    if (error) {
      setEditError(T(error === "name-required" ? "请填写供应商名称。" : "官网链接必须是完整的 http:// 或 https:// 地址。"));
      return;
    }
    const key = id.toLowerCase();
    patch({
      providerProfiles: {
        ...state.providerProfiles,
        [key]: { displayName: edit.displayName.trim(), note: edit.note.trim(), website: edit.website.trim() },
      },
    });
    void saveProviderCache();
    setEditError("");
    setDetailStatus(t("已保存 {0} 的显示信息。", lang, [edit.displayName.trim()]));
  };

  const saveConnection = async () => {
    const protocols: ProviderProtocolUrls = {};
    for (const protocol of PROVIDER_PROTOCOLS) {
      if (!connection.enabled[protocol.id]) continue;
      const url = connection.urls[protocol.id]?.trim() ?? "";
      if (!url) {
        setConnectionStatus(T("请填写请求地址。"));
        return;
      }
      if (!isHttpUrl(url)) {
        setConnectionStatus(t("{0} 的请求地址必须是完整的 http:// 或 https:// 地址。", lang, [protocol.label]));
        return;
      }
      protocols[protocol.id] = url;
    }
    if (Object.keys(protocols).length === 0) {
      setConnectionStatus(T("请至少启用一种协议。"));
      return;
    }
    const ok = await providerSaveConnection(provider, protocols);
    if (ok) setConnectionStatus(T("连接配置已写入 KL Core；重新连接后应用到聊天。"));
  };

  const openAddModel = () => {
    setEditingModel(null);
    const firstEnabled = PROVIDER_PROTOCOLS.find((protocol) => connection.enabled[protocol.id]) ?? PROVIDER_PROTOCOLS[0];
    setModelDraft({
      id: "", protocol: firstEnabled.id, url: connection.urls[firstEnabled.id] || protocolUrl(provider.protocols ?? {}, firstEnabled.id),
      contextWindow: "128000", compactThreshold: "0.8", maxOutputTokens: "8192",
      reasoningEfforts: [...DEFAULT_REASONING_LEVELS],
    });
    setModelDefault("medium");
    setModelError("");
    setFetchStatus("");
    setFetched(null);
    setModelFormOpen(true);
  };

  const openEditModel = (model: ProviderModelConfig) => {
    const protocol = PROVIDER_PROTOCOLS.find((item) => item.id === model.protocol)?.id ?? "openai-chat";
    const efforts = model.reasoningEfforts.length > 0 ? model.reasoningEfforts : [...DEFAULT_REASONING_LEVELS];
    const configuredUrl = connection.urls[protocol] || protocolUrl(provider.protocols ?? {}, protocol);
    setEditingModel(model);
    setModelDraft({
      id: model.model,
      protocol,
      url: model.url || configuredUrl,
      contextWindow: String(model.contextWindow),
      compactThreshold: String(model.compactThreshold),
      maxOutputTokens: String(model.maxOutputTokens),
      reasoningEfforts: efforts,
    });
    setModelDefault(reasoningDefault(efforts, model.reasoningEffort));
    setModelError("");
    setFetchStatus("");
    setFetched(null);
    setModelFormOpen(true);
  };

  const changeModelProtocol = (protocol: ProviderProtocol) => {
    setModelDraft((draft) => ({
      ...draft,
      protocol,
      url: connection.urls[protocol] || protocolUrl(provider.protocols ?? {}, protocol) || draft.url,
    }));
  };

  const toggleReasoning = (level: string) => {
    const exists = modelDraft.reasoningEfforts.includes(level);
    const reasoningEfforts = exists
      ? modelDraft.reasoningEfforts.filter((item) => item !== level)
      : REASONING_LEVELS.filter((item) => item === level || modelDraft.reasoningEfforts.includes(item));
    setModelDraft({ ...modelDraft, reasoningEfforts });
    setModelDefault(reasoningDefault(reasoningEfforts, modelDefault));
  };

  const fetchModels = async () => {
    if (fetching) return;
    setFetching(true);
    setFetchStatus(T("正在从 /models 获取模型…"));
    try {
      const result = await providerFetchModels(id);
      setFetched(result);
      if (result.models.length === 0) {
        setFetchStatus(T("提供商没有返回模型。"));
        return;
      }
      if (!editingModel) {
        const protocol = PROVIDER_PROTOCOLS.find((item) => item.id === result.protocol)?.id ?? modelDraft.protocol;
        setModelDraft((draft) => ({ ...draft, protocol, id: result.models[0], url: result.url || draft.url }));
      }
      setFetchStatus(t("已获取 {0} 个模型；选择后自动填入模型 ID。", lang, [result.models.length]));
    } catch (error) {
      setFetchStatus(t("获取模型列表失败：{0}", lang, [String(error)]));
    } finally {
      setFetching(false);
    }
  };

  const saveModel = async () => {
    const error = validateProviderModel(modelDraft, models, editingModel?.model);
    if (error) {
      setModelError(modelErrorMessage(error, T));
      return;
    }
    const model: ProviderModelConfig = {
      provider: id,
      model: modelDraft.id.trim(),
      name: editingModel?.name ?? "",
      protocol: modelDraft.protocol,
      url: modelDraft.url.trim(),
      contextWindow: Number(modelDraft.contextWindow),
      compactThreshold: Number(modelDraft.compactThreshold),
      maxOutputTokens: Number(modelDraft.maxOutputTokens),
      enabled: editingModel?.enabled ?? true,
      reasoningEffort: reasoningDefault(modelDraft.reasoningEfforts, modelDefault),
      reasoningEfforts: modelDraft.reasoningEfforts,
      capabilities: editingModel?.capabilities ?? [],
      keyConfigured: Boolean(provider.keyConfigured),
      available: editingModel?.available ?? true,
      detail: editingModel?.detail ?? "",
    };
    const ok = await providerSaveModel(provider, model, editingModel?.model);
    if (!ok) return;
    setModelFormOpen(false);
    setEditingModel(null);
    setModelError("");
    showToast(T("已保存"));
  };

  const removeModel = async (model: ProviderModelConfig) => {
    setDetailStatus("");
    const ok = await providerRemoveModel(provider, model.model);
    if (ok) setDetailStatus(T("已保存"));
  };

  const saveKey = async () => {
    const key = keyDraft.trim();
    if (!key) {
      setDetailStatus(T("请先输入 API Key。"));
      return;
    }
    setDetailStatus("");
    if (await providerSaveKey(provider, key)) {
      setKeyDraft("");
      showToast(T("已保存"));
    }
  };

  const confirmDelete = async () => {
    setDeleteOpen(false);
    await providerRemove(provider);
    onDeleted();
  };

  const activeModelProtocol = useMemo(
    () => PROVIDER_PROTOCOLS.find((protocol) => protocol.id === modelDraft.protocol) ?? PROVIDER_PROTOCOLS[0],
    [modelDraft.protocol],
  );

  return (
    <div className="provider-detail-page">
      <button className="provider-back" onClick={onBack}>{T("← 返回提供商列表")}</button>
      <div className="provider-detail-head">
        <div>
          <h2>{profile.name}</h2>
          <div className="sub2">{id}</div>
          {profile.website && (
            <button className="provider-link" onClick={() => void openExternal(profile.website).catch((error) => showToast(String(error), true))}>
              {profile.website}
            </button>
          )}
        </div>
        <div className="provider-detail-actions">
          {!deleteOpen && <button className="small-btn danger" disabled={coreReadOnly} onClick={() => { setDetailStatus(""); setDeleteOpen(true); }}>{T("删除提供商")}</button>}
          <button className="small-btn" onClick={onBack}>{T("返回列表")}</button>
        </div>
      </div>

      {deleteOpen && (
        <div className="provider-delete-confirm" role="alert">
          <div className="provider-delete-warning">{T("删除后无法恢复。确定要删除此提供商吗？")}</div>
          <div className="provider-delete-note">{T("会从 KL Core 配置中移除该提供商，并删除本机保存的 API Key。")}</div>
          <div className="provider-delete-actions">
            <button className="small-btn" onClick={() => { setDeleteOpen(false); setDetailStatus(""); }}>{T("取消")}</button>
            <button className="small-btn danger" disabled={coreReadOnly} onClick={() => void confirmDelete()}>{T("确认删除")}</button>
          </div>
        </div>
      )}

      {detailStatus && <div className="provider-status">{detailStatus}</div>}

      <div className="provider-section-title">{T("提供商信息")}</div>
      <div className="set-card provider-card-body">
        <div className="provider-grid-2">
          <label className="provider-field">
            <span>{T("供应商名称")}</span>
            <input className="text-input" placeholder="DeepSeek" value={edit.displayName} onChange={(event) => setEdit({ ...edit, displayName: event.target.value })} />
          </label>
          <label className="provider-field">
            <span>{T("备注")}</span>
            <input className="text-input" placeholder={T("例如：团队共享额度")} value={edit.note} onChange={(event) => setEdit({ ...edit, note: event.target.value })} />
          </label>
        </div>
        <label className="provider-field">
          <span>{T("官网链接")}</span>
          <input className="text-input" placeholder="https://www.deepseek.com" value={edit.website} onChange={(event) => setEdit({ ...edit, website: event.target.value })} />
        </label>
        <div className="provider-card-foot">
          <span className="provider-hint">{T("名称、备注和官网链接只保存在本机。")}</span>
          <button className="small-btn light" onClick={saveProfile}>{T("保存信息")}</button>
        </div>
        {editError && <div className="provider-error">{editError}</div>}
      </div>

      <div className="provider-section-title">{T("连接配置")}</div>
      <div className="set-card provider-card-body">
        <div className="provider-hint">{T("为每种协议填写完整请求地址，打开右侧开关后启用；保存只更新协议地址，已有模型保持不变。")}</div>
        {PROVIDER_PROTOCOLS.map((protocol) => (
          <div className="provider-protocol-row" key={protocol.id}>
            <span>{protocol.label}</span>
            <input
              className="text-input"
              placeholder={protocol.placeholder}
              disabled={coreReadOnly}
              value={connection.urls[protocol.id] ?? ""}
              onChange={(event) => setConnection((current) => ({
                ...current,
                urls: { ...current.urls, [protocol.id]: event.target.value },
              }))}
            />
            <ToggleSwitch
              checked={Boolean(connection.enabled[protocol.id])}
              disabled={coreReadOnly}
              label={protocol.label}
              onChange={(enabled) => setConnection((current) => ({
                ...current,
                enabled: { ...current.enabled, [protocol.id]: enabled },
              }))}
            />
          </div>
        ))}
        <div className="provider-card-foot">
          <span className="provider-hint">{T("地址原样写入；打开右侧开关后启用对应协议。")}</span>
          <button className="small-btn light" disabled={coreReadOnly} onClick={() => void saveConnection()}>{T("保存连接")}</button>
        </div>
        {connectionStatus && <div className="provider-status">{connectionStatus}</div>}
      </div>

      <div className="provider-models-head">
        <div className="provider-section-title">{T("模型")}</div>
        <button className="small-btn" onClick={openAddModel}>{T("添加模型")}</button>
      </div>
      <div className="set-card">
        {models.length === 0 ? (
          <div className="provider-empty-inline">
            <div className="ttl">{T("这个提供商还没有模型")}</div>
            <div className="sub">{T("添加模型后，KL 才能在聊天中选择它。")}</div>
          </div>
        ) : models.map((model) => (
          <div className="provider-model-row" key={model.model}>
            <div className="grow">
              <div className="ttl">{model.name || model.model}</div>
              <div className="sub">
                {t("{0} · {1} · {2} 上下文 · {3} 输出", lang, [
                  providerLabel(model.protocol), model.reasoningEffort || "default",
                  formatTokens(model.contextWindow), formatTokens(model.maxOutputTokens),
                ])}
              </div>
            </div>
            <ToggleSwitch
              checked={model.enabled}
              disabled={coreReadOnly}
              label={T("启用或停用此模型")}
              onChange={(enabled) => void providerSetModelEnabled(provider, model.model, enabled)}
            />
            <button className="small-btn" onClick={() => openEditModel(model)}>{T("编辑")}</button>
            <button className="small-btn danger" disabled={coreReadOnly} onClick={() => void removeModel(model)}>{T("删除")}</button>
          </div>
        ))}
        {modelFormOpen && (
          <div className="provider-inline-card">
            <div className="provider-form-head">
              <div>
                <div className="provider-form-title">{editingModel ? T("编辑模型") : T("添加模型")}</div>
                <div className="sub2">{T("模型 URL 使用完整的 chat/completions、messages 或 responses 地址。")}</div>
              </div>
              <button className="subtle-btn" onClick={() => { setModelFormOpen(false); setEditingModel(null); }}>{T("取消")}</button>
            </div>
            <div className="provider-grid-2">
              <label className="provider-field">
                <span>{T("模型 ID")}</span>
                <input className="text-input" placeholder="deepseek-chat" value={modelDraft.id} onChange={(event) => setModelDraft({ ...modelDraft, id: event.target.value })} />
              </label>
              <label className="provider-field">
                <span>{T("接口协议")}</span>
                <select className="text-input" value={modelDraft.protocol} onChange={(event) => changeModelProtocol(event.target.value as ProviderProtocol)}>
                  {PROVIDER_PROTOCOLS.map((protocol) => <option key={protocol.id} value={protocol.id}>{protocol.label}</option>)}
                </select>
              </label>
            </div>
            <div className="provider-fetch-row">
              <span className="provider-hint">{T("从提供商支持的 /models 地址读取可用模型（失败时会尝试 /modul）。")}</span>
              <button className="small-btn" disabled={fetching} onClick={() => void fetchModels()}>
                {fetching ? T("正在获取…") : T("从 /models 获取")}
              </button>
            </div>
            {fetched && fetched.models.length > 0 && (
              <label className="provider-field">
                <span>{T("获取到的模型")}</span>
                <select className="text-input" value={modelDraft.id} onChange={(event) => setModelDraft({ ...modelDraft, id: event.target.value })}>
                  {fetched.models.map((model) => <option key={model} value={model}>{model}</option>)}
                </select>
              </label>
            )}
            {fetchStatus && <div className="provider-status">{fetchStatus}</div>}
            <label className="provider-field">
              <span>{T("模型 URL")}</span>
              <input className="text-input" placeholder={activeModelProtocol.placeholder} value={modelDraft.url} onChange={(event) => setModelDraft({ ...modelDraft, url: event.target.value })} />
            </label>
            <div className="provider-grid-3">
              <label className="provider-field">
                <span>{T("上下文窗口")}</span>
                <input className="text-input" inputMode="numeric" value={modelDraft.contextWindow} onChange={(event) => setModelDraft({ ...modelDraft, contextWindow: event.target.value })} />
              </label>
              <label className="provider-field">
                <span>{T("压缩阈值")}</span>
                <input className="text-input" inputMode="decimal" value={modelDraft.compactThreshold} onChange={(event) => setModelDraft({ ...modelDraft, compactThreshold: event.target.value })} />
              </label>
              <label className="provider-field">
                <span>{T("最大输出 tokens")}</span>
                <input className="text-input" inputMode="numeric" value={modelDraft.maxOutputTokens} onChange={(event) => setModelDraft({ ...modelDraft, maxOutputTokens: event.target.value })} />
              </label>
            </div>
            <div className="provider-field">
              <span>{T("可用推理强度")}</span>
              <div className="provider-hint">{T("选择在模型控件中显示哪些推理强度级别。可用性因模型而异。")}</div>
              <div className="provider-reasoning-grid">
                {REASONING_LEVELS.map((level) => (
                  <label key={level} className="provider-check">
                    <input type="checkbox" checked={modelDraft.reasoningEfforts.includes(level)} onChange={() => toggleReasoning(level)} />
                    <span>{level}</span>
                  </label>
                ))}
              </div>
              <div className="provider-default-reasoning">
                <span>{T("推理强度")}</span>
                <select className="text-input" value={modelDefault} onChange={(event) => setModelDefault(event.target.value)}>
                  {modelDraft.reasoningEfforts.map((level) => <option key={level} value={level}>{level}</option>)}
                </select>
              </div>
            </div>
            <div className="provider-card-foot">
              <span className="provider-hint">{T("保存会写入 KL Core 配置。")}</span>
              <button className="small-btn light" disabled={coreReadOnly} onClick={() => void saveModel()}>{T("保存模型")}</button>
            </div>
            {modelError && <div className="provider-error">{modelError}</div>}
          </div>
        )}
      </div>

      <div className="provider-section-title">{T("供应商凭据")}</div>
      <div className="set-card provider-card-body">
        <div>
          <div className="ttl">{T("供应商凭据")}</div>
          <div className="sub2">{provider.keyConfigured ? T("API Key 已配置") : T("API Key 未配置")}</div>
        </div>
        <div className="provider-key-row">
          <input className="text-input grow" type="password" disabled={coreReadOnly} placeholder={T("输入新的 API Key")} value={keyDraft} onChange={(event) => setKeyDraft(event.target.value)} />
          <button className="small-btn" disabled={coreReadOnly} onClick={() => void saveKey()}>{T("保存 Key")}</button>
        </div>
        <div className="provider-hint">{T("密钥由 Core 保存在本机凭据目录，GUI 不读取；不会写入 config.toml。")}</div>
      </div>

    </div>
  );
}





