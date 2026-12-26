import {
  automationRunNow, configGet, configSetDefaultModel, coreConnect, doctor, fileReadOptional, fileWrite, listDir, openPath, pluginList, pluginReload,
  pluginSetEnabled, providerDelete, providerList, providerModels as providerModelsRpc, providerSetApiKey,
  providerSetEnabled, providerUpsert, skillList, stateRead,
  type ProviderModelsResult, type ProviderProtocolUrls,
} from "../../../core";
import {
  PROVIDER_PROTOCOLS, buildProviderProtocols, isHttpUrl, normalizeProviderId, parseProviderCatalog,
  toProviderModelInput, validateProviderWebsite,
} from "../../../domain/providerConfig";
import { t } from "../../../i18n";
import { asArray, asRecord, bool, str } from "../../../lib/parse";
import { normalizeUiState } from "../../../lib/uiState";
import {
  errText, type PluginRow, type ProviderModelConfig, type ProviderRow,
} from "../../../lib/model";
import { parsePluginManifest, type PluginManifestInfo } from "../../../domain/pluginManifest";
import { cachedProviderRows, normalizeProviderRows, parseProviderCache, serializeProviderCache } from "../../../domain/providerCache";
import { useAppStore } from "../../../state/appStore";
import { applyCoreConnectionInfo, blockRemoteLocalPath, ensureCoreWritable } from "./coreActions";
import { saveCurrentState } from "../../../state/runtime";
import { loadSessions } from "./sessionActions";

export interface ProviderForm {
  name: string;
  note: string;
  website: string;
  baseUrl: string;
  suffixIndex: number;
  apiKey: string;
}

export function emptyProviderForm(): ProviderForm {
  return { name: "", note: "", website: "", baseUrl: "", suffixIndex: 1, apiKey: "" };
}

// Core writes provider files in place; its live router refreshes on reconnect. Keep the
// just-written row visible until then, matching the old GUI's provider cache.
const providerOverrides = new Map<string, ProviderRow>();
const PROVIDER_REFRESH_CACHE_MS = 5 * 60 * 1000;
let providersRefreshedAt = 0;

function providerCachePath(): string {
  const klHome = useAppStore.getState().klHome.trim().replace(/[\\/]+$/, "");
  return klHome ? `${klHome}/gui/providers-cache.json` : "";
}

/** Shows the last credential-free cards before Core answers. */
export async function hydrateProviderCache(): Promise<void> {
  const path = providerCachePath();
  if (!path) return;
  const raw = await fileReadOptional(path).catch(() => null);
  const file = parseProviderCache(raw);
  if (!file) return;
  const state = useAppStore.getState();
  const rows = cachedProviderRows(file, state.providerProfiles);
  if (rows.length) state.patch({ providers: rows });
}

/** Cache persistence is best effort; refreshes still succeed when the file is unavailable. */
export async function saveProviderCache(): Promise<void> {
  const path = providerCachePath();
  if (!path) return;
  const state = useAppStore.getState();
  try {
    await fileWrite(path, serializeProviderCache(state.providers, state.providerProfiles));
  } catch {
    // Cache is display-only; Core remains the source of truth.
  }
}

function overlayProvider(row: ProviderRow): void {
  const id = row.id || row.name;
  if (!id) return;
  providerOverrides.set(id.toLowerCase(), row);
  const state = useAppStore.getState();
  const rows = [...state.providers];
  const index = rows.findIndex((item) => (item.id || item.name || "").toLowerCase() === id.toLowerCase());
  if (index >= 0) rows[index] = row;
  else rows.unshift(row);
  state.patch({ providers: normalizeProviderRows(rows) });
  void saveProviderCache();
}

function removeProviderOverride(id: string): void {
  providerOverrides.delete(id.toLowerCase());
}

function providerKey(provider: ProviderRow): string {
  return provider.id || provider.name || "";
}

function providerProtocols(provider: ProviderRow): ProviderProtocolUrls {
  const protocols: ProviderProtocolUrls = { ...(provider.protocols ?? {}) };
  for (const protocol of PROVIDER_PROTOCOLS) {
    if (protocols[protocol.id]?.trim()) continue;
    const model = provider.configuredModels?.find((item) => item.protocol === protocol.id && item.url);
    if (model?.url) protocols[protocol.id] = model.url;
  }
  return protocols;
}

function withModels(provider: ProviderRow, models: ProviderModelConfig[]): ProviderRow {
  return {
    ...provider,
    configuredModels: models,
    models: models.map((model) => model.model),
  };
}

async function persistProvider(provider: ProviderRow, protocols: ProviderProtocolUrls, models: ProviderModelConfig[]): Promise<void> {
  await providerUpsert({
    id: providerKey(provider),
    enabled: provider.enabled !== false,
    protocols,
    models: models.map(toProviderModelInput),
  });
}

export async function loadModels(options: { force?: boolean } = {}): Promise<void> {
  if (!options.force && providersRefreshedAt > 0
    && Date.now() - providersRefreshedAt < PROVIDER_REFRESH_CACHE_MS) return;
  const state = useAppStore.getState();
  try {
    let configRead = true;
    const [result, config] = await Promise.all([
      providerList(),
      configGet().catch(() => { configRead = false; return null; }),
    ]);
    const parsed = parseProviderCatalog(result, config);
    const providers = new Map(parsed.providers.map((row) => [(row.id || row.name || "").toLowerCase(), row]));
    for (const [id, override] of providerOverrides) providers.set(id, override);
    state.patch({
      allModels: parsed.models,
      providers: normalizeProviderRows([...providers.values()]),
      ...(!state.modelChoice && parsed.activeProvider && parsed.activeModel
        ? { modelChoice: `${parsed.activeProvider}/${parsed.activeModel}` }
        : {}),
    });
    providersRefreshedAt = Date.now();
    if (configRead) void saveProviderCache();
  } catch {
    // Keep cached cards when Core is temporarily unavailable.
  }
}

export async function providerToggle(row: ProviderRow): Promise<void> {
  if (!ensureCoreWritable()) return;
  const id = providerKey(row);
  if (!id) return;
  const enabled = row.enabled === false;
  try {
    await providerSetEnabled(id, enabled);
    overlayProvider({ ...row, enabled });
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
  }
}

export async function providerRemove(row: ProviderRow): Promise<void> {
  if (!ensureCoreWritable()) return;
  const id = providerKey(row);
  if (!id) return;
  const state = useAppStore.getState();
  const previous = [...state.providers];
  removeProviderOverride(id);
  const profiles = { ...state.providerProfiles };
  delete profiles[id.toLowerCase()];
  state.patch({ providers: previous.filter((item) => providerKey(item).toLowerCase() !== id.toLowerCase()), providerProfiles: profiles });
  try {
    await providerDelete(id);
    void saveProviderCache();
  } catch (error) {
    state.patch({ providers: previous, providerProfiles: state.providerProfiles });
    useAppStore.getState().showToast(errText(error), true);
  }
}

export async function providerSetDefault(provider: string, model: string): Promise<void> {
  if (!ensureCoreWritable()) return;
  try {
    await configSetDefaultModel(provider, model);
    useAppStore.getState().patch({ modelChoice: `${provider}/${model}` });
    useAppStore.getState().showToast(`${provider}/${model}`);
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
  }
}

export async function providerCreate(form: ProviderForm): Promise<boolean> {
  if (!ensureCoreWritable()) return false;
  const show = useAppStore.getState();
  const name = form.name.trim();
  const website = form.website.trim();
  const baseUrl = form.baseUrl.trim();
  if (!name) {
    show.showToast("请填写提供商名称。", true);
    return false;
  }
  if (!validateProviderWebsite(website)) {
    show.showToast("官网链接必须是完整的 http:// 或 https:// 地址。", true);
    return false;
  }
  if (!baseUrl || !isHttpUrl(baseUrl)) {
    show.showToast(baseUrl ? "请求地址必须是完整的 http:// 或 https:// 地址。" : "请填写请求地址。", true);
    return false;
  }

  const id = normalizeProviderId(name);
  const existing = show.providers.find((row) => providerKey(row).toLowerCase() === id);
  if (existing) {
    show.showToast("这个提供商已存在，请从列表中编辑它。", true);
    return false;
  }

  const protocols = buildProviderProtocols(baseUrl, form.suffixIndex);
  try {
    await providerUpsert({ id, enabled: true, protocols, models: [] });
    if (form.apiKey.trim()) await providerSetApiKey(id, form.apiKey.trim());
    const current = useAppStore.getState();
    current.patch({
      providerProfiles: {
        ...current.providerProfiles,
        [id]: { displayName: name, note: form.note.trim(), website },
      },
    });
    overlayProvider({
      id,
      name,
      enabled: true,
      models: [],
      configuredModels: [],
      protocols,
      keyConfigured: Boolean(form.apiKey.trim()),
    });
    await loadSessions();
    return true;
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
    return false;
  }
}

export async function providerSaveConnection(provider: ProviderRow, protocols: ProviderProtocolUrls): Promise<boolean> {
  if (!ensureCoreWritable()) return false;
  const id = providerKey(provider);
  const clean: ProviderProtocolUrls = {};
  for (const protocol of PROVIDER_PROTOCOLS) {
    const url = protocols[protocol.id]?.trim();
    if (!url) continue;
    if (!isHttpUrl(url)) {
      useAppStore.getState().showToast(`${protocol.label} 的请求地址必须是完整的 http:// 或 https:// 地址。`, true);
      return false;
    }
    clean[protocol.id] = url;
  }
  if (Object.keys(clean).length === 0) {
    useAppStore.getState().showToast("请至少启用一种协议。", true);
    return false;
  }
  try {
    const models = provider.configuredModels ?? [];
    await persistProvider(provider, clean, models);
    overlayProvider({ ...withModels(provider, models), protocols: clean });
    return true;
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
    return false;
  }
}

export async function providerSaveModel(
  provider: ProviderRow,
  model: ProviderModelConfig,
  previousId?: string,
): Promise<boolean> {
  if (!ensureCoreWritable()) return false;
  const models = [...(provider.configuredModels ?? [])];
  const index = previousId
    ? models.findIndex((item) => item.model.toLowerCase() === previousId.toLowerCase())
    : -1;
  if (index >= 0) models[index] = model;
  else models.push(model);
  try {
    await persistProvider(provider, providerProtocols(provider), models);
    overlayProvider(withModels(provider, models));
    return true;
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
    return false;
  }
}

export async function providerSetModelEnabled(provider: ProviderRow, modelId: string, enabled: boolean): Promise<boolean> {
  if (!ensureCoreWritable()) return false;
  const models = (provider.configuredModels ?? []).map((model) =>
    model.model.toLowerCase() === modelId.toLowerCase() ? { ...model, enabled } : model);
  try {
    await persistProvider(provider, providerProtocols(provider), models);
    overlayProvider(withModels(provider, models));
    return true;
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
    return false;
  }
}

export async function providerRemoveModel(provider: ProviderRow, modelId: string): Promise<boolean> {
  if (!ensureCoreWritable()) return false;
  const models = (provider.configuredModels ?? []).filter((model) => model.model.toLowerCase() !== modelId.toLowerCase());
  try {
    await persistProvider(provider, providerProtocols(provider), models);
    overlayProvider(withModels(provider, models));
    return true;
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
    return false;
  }
}

export async function providerFetchModels(id: string): Promise<ProviderModelsResult> {
  const raw = asRecord(await providerModelsRpc(id));
  return {
    provider: str(raw, "provider") || id,
    protocol: str(raw, "protocol") || "openai-chat",
    url: str(raw, "url"),
    models: asArray(raw, "models").filter((item): item is string => typeof item === "string" && item.length > 0),
  };
}

export async function providerSaveKey(provider: ProviderRow, key: string): Promise<boolean> {
  if (!ensureCoreWritable()) return false;
  const id = providerKey(provider);
  try {
    await providerSetApiKey(id, key);
    overlayProvider({ ...provider, keyConfigured: true });
    return true;
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
    return false;
  }
}
interface LocalPluginManifest {
  folderName: string;
  manifestPath: string;
  info: PluginManifestInfo;
}

function parentFolderName(path: string): string {
  return path.replace(/[\\/][^\\/]+$/, "").split(/[\\/]/).filter(Boolean).pop() ?? "";
}

async function loadLocalPluginManifests(root: string): Promise<LocalPluginManifest[]> {
  if (!root) return [];
  const found: LocalPluginManifest[] = [];
  const walk = async (directory: string, depth: number): Promise<void> => {
    if (depth > 4) return;
    const entries = await listDir(directory).catch(() => []);
    const manifestFiles = entries.filter((entry) => !entry.isDir && /^(plugin|manifest)\.json$/i.test(entry.name));
    const manifests = await Promise.all(manifestFiles.map(async (entry) => {
      const raw = await fileReadOptional(entry.path).catch(() => null);
      if (raw === null) return null;
      const folderName = parentFolderName(entry.path);
      const info = parsePluginManifest(raw, folderName);
      return info ? { folderName, manifestPath: entry.path, info } : null;
    }));
    found.push(...manifests.filter((item): item is LocalPluginManifest => item !== null));
    await Promise.all(entries.filter((entry) => entry.isDir).map((entry) => walk(entry.path, depth + 1)));
  };
  await walk(root, 0);
  return found;
}

function samePluginManifest(plugin: PluginRow, manifest: LocalPluginManifest): boolean {
  const id = (plugin.id || plugin.name).toLowerCase();
  return manifest.info.name.toLowerCase() === id
    || manifest.folderName.toLowerCase() === id
    || manifest.info.name.toLowerCase() === plugin.name.toLowerCase();
}

export async function loadPlugins(workspace: string): Promise<void> {
  const state = useAppStore.getState();
  try {
    const remote = Boolean(state.remoteCoreEndpoint.trim());
    const pluginsDir = state.klHome ? `${state.klHome.replace(/[\\/]+$/, "")}/plugins` : "";
    const [pluginResult, skills, localManifests] = await Promise.all([
      pluginList(workspace),
      skillList(workspace).catch(() => []),
      remote ? Promise.resolve([]) : loadLocalPluginManifests(pluginsDir),
    ]);
    const corePlugins: PluginRow[] = asArray(pluginResult, "plugins").map((raw) => {
      const row = asRecord(raw);
      const id = str(row, "id", "name") || "plugin";
      const healthy = typeof row.healthy === "boolean" ? row.healthy : true;
      return {
        id,
        name: str(row, "name", "id") || "plugin",
        enabled: bool(row, "enabled", true),
        loaded: true,
        healthy,
        description: str(row, "description", "detail") || undefined,
        version: str(row, "version") || undefined,
        status: str(row, "status") || undefined,
        kind: str(row, "kind") || undefined,
        detail: str(row, "detail") || undefined,
      };
    });
    const matched = new Set<LocalPluginManifest>();
    const plugins = corePlugins.map((plugin) => {
      const manifest = localManifests.find((candidate) => !matched.has(candidate) && samePluginManifest(plugin, candidate));
      if (!manifest) return plugin;
      matched.add(manifest);
      return {
        ...plugin,
        name: manifest.info.name || plugin.name,
        description: manifest.info.description || plugin.description,
        version: manifest.info.version || plugin.version,
        manifestPath: manifest.manifestPath,
        author: manifest.info.author || undefined,
        category: manifest.info.category || undefined,
        website: manifest.info.website || undefined,
        capabilities: manifest.info.capabilities || undefined,
        hasHooks: manifest.info.hasHooks,
      };
    });
    for (const manifest of localManifests.filter((candidate) => !matched.has(candidate))) {
      plugins.push({
        id: manifest.info.name,
        name: manifest.info.name,
        enabled: false,
        loaded: false,
        healthy: true,
        status: "Core 未加载",
        kind: "插件",
        description: manifest.info.description || t("未提供说明", state.lang),
        version: manifest.info.version || t("未标注版本", state.lang),
        manifestPath: manifest.manifestPath,
        author: manifest.info.author || undefined,
        category: manifest.info.category || undefined,
        website: manifest.info.website || undefined,
        capabilities: manifest.info.capabilities || undefined,
        hasHooks: manifest.info.hasHooks,
      });
    }
    state.patch({ plugins, skills });
  } catch (error) {
    state.showToast(errText(error), true);
  }
}
export async function togglePlugin(plugin: PluginRow): Promise<void> {
  if (!ensureCoreWritable()) return;
  const id = plugin.id || plugin.name;
  if (plugin.loaded === false) {
    const state = useAppStore.getState();
    state.showToast(t("Core 未加载", state.lang), true);
    return;
  }
  try {
    await pluginSetEnabled(id, !plugin.enabled);
    await loadPlugins(useAppStore.getState().workspace);
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
  }
}

export async function reloadPlugin(plugin: PluginRow): Promise<void> {
  if (!ensureCoreWritable()) return;
  if (plugin.loaded === false) {
    const state = useAppStore.getState();
    state.showToast(t("Core 未加载", state.lang), true);
    return;
  }
  try {
    await pluginReload(plugin.id || plugin.name);
    await loadPlugins(useAppStore.getState().workspace);
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
  }
}

export async function runDoctor(): Promise<unknown | null> {
  const state = useAppStore.getState();
  if (state.doctorRunning) return state.doctorResult;
  state.patch({ doctorRunning: true, doctorError: "" });
  try {
    const result = await doctor();
    useAppStore.getState().patch({ doctorResult: result });
    return result;
  } catch (error) {
    useAppStore.getState().patch({ doctorResult: null, doctorError: errText(error) });
    return null;
  } finally {
    useAppStore.getState().patch({ doctorRunning: false });
  }
}

export async function runAutomation(id: string): Promise<boolean> {
  try {
    await saveCurrentState();
    await automationRunNow(id);
    return true;
  } catch (error) {
    useAppStore.getState().showToast(errText(error), true);
    return false;
  }
}

export async function reloadStoredAutomations(): Promise<void> {
  const saved = await stateRead().catch(() => null);
  if (saved) {
    const normalized = normalizeUiState(saved);
    if (Array.isArray(normalized.automations)) useAppStore.getState().patch({ automations: normalized.automations });
  }
  await loadSessions();
}

export async function openConfiguredPath(path: string, fallbackDirectory = "", remoteLabel = ""): Promise<void> {
  if (remoteLabel && blockRemoteLocalPath(remoteLabel)) return;
  if (fallbackDirectory) {
    const content = await fileReadOptional(path).catch(() => null);
    if (content === null) {
      await openPath(fallbackDirectory, "system");
      return;
    }
  }
  const target = useAppStore.getState().fileOpenTarget;
  try {
    await openPath(path, target);
  } catch (error) {
    if (!fallbackDirectory) throw error;
    await openPath(fallbackDirectory, "system");
  }
}

export function setTerminalShell(shell: string): void {
  const state = useAppStore.getState();
  state.patch({ terminalShell: shell });
  const active = state.rightTabs.find((tab) => tab.id === state.activeRightTabId);
  if (active?.kind === "terminal") state.updateRightTab(active.id, { shell });
}

export async function reconnectCore(endpoint: string, tlsFingerprint: string, token = ""): Promise<boolean> {
  providerOverrides.clear();
  const state = useAppStore.getState();
  try {
    const info = await coreConnect({ endpoint: endpoint || null, token: token.trim() || null, tlsFingerprint: tlsFingerprint || null });
    state.patch({ connected: true, connectErr: "", remoteCoreEndpoint: endpoint, remoteCoreTlsFingerprint: tlsFingerprint });
    applyCoreConnectionInfo(info, { includeWriter: Boolean(state.activeSession || state.ephemeralSessionId) });
    await Promise.all([loadModels({ force: true }), loadSessions()]);
    return true;
  } catch (error) {
    state.patch({ connected: false, connectErr: errText(error) });
    state.showToast(errText(error), true);
    return false;
  }
}




