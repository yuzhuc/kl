import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ProviderModelInput, ProviderProtocolUrls } from "./model";
import type { UiState } from "./uiState";

export interface CoreConnectionInfo {
  connected?: boolean;
  server_mode?: boolean;
  session_id?: string;
  core_version?: string;
  protocol_version?: number;
  is_writer?: boolean;
}

export interface CoreConnectOptions {
  endpoint?: string | null;
  token?: string | null;
  tlsFingerprint?: string | null;
}

export interface CoreEventEnvelope {
  session_id?: string;
  seq?: number;
  event?: { type?: string; data?: Record<string, unknown> };
}

async function rpc<T = unknown>(method: string, params?: Record<string, unknown>): Promise<T> {
  return invoke("core_request", { method, params: params ?? null }) as Promise<T>;
}

export async function coreConnect(opts?: CoreConnectOptions): Promise<CoreConnectionInfo> {
  return invoke("core_connect", {
    endpoint: opts?.endpoint ?? null,
    token: opts?.token ?? null,
    tlsFingerprint: opts?.tlsFingerprint ?? null,
  });
}

export async function coreTest(opts: CoreConnectOptions): Promise<Record<string, unknown>> {
  return invoke("core_test", {
    endpoint: opts.endpoint ?? null,
    token: opts.token ?? null,
    tlsFingerprint: opts.tlsFingerprint ?? null,
  });
}

export async function onCoreEvent(handler: (e: CoreEventEnvelope) => void): Promise<UnlistenFn> {
  return listen<CoreEventEnvelope>("core-event", (event) => handler(event.payload));
}

export function sessionList(): Promise<unknown> { return rpc("session.list"); }
export function sessionHistory(sessionId: string, limit = 100): Promise<unknown> {
  return rpc("session.history", { session_id: sessionId, limit });
}
export function sessionRename(sessionId: string, title: string): Promise<unknown> {
  return rpc("session.rename", { session_id: sessionId, title });
}
export function sessionArchive(sessionId: string, archived: boolean): Promise<unknown> {
  return rpc("session.archive", { session_id: sessionId, archived });
}
export function sessionDelete(sessionId: string): Promise<unknown> {
  return rpc("session.delete", { session_id: sessionId });
}
export function sessionFork(sessionId: string): Promise<unknown> {
  return rpc("session.fork", { session_id: sessionId });
}
export function sessionCompact(sessionId: string): Promise<unknown> {
  return rpc("session.compact", { session_id: sessionId });
}
export function turnCancelForSession(sessionId: string): Promise<unknown> {
  return rpc("turn.cancel", { session_id: sessionId });
}
export function permissionsGet(): Promise<unknown> { return rpc("permissions.get"); }
export function permissionsSet(uiMode: string): Promise<unknown> {
  const approvalMode = uiMode === "full" ? "dontAsk" : uiMode === "auto" ? "auto" : "ask";
  return rpc("permissions.set", { approval_mode: approvalMode });
}
export function doctor(): Promise<unknown> { return rpc("kl.doctor"); }
export function reviewRun(
  workspace: string,
  options: { mode?: string; instructions?: string; fullFiles?: boolean } = {},
): Promise<unknown> {
  const params: Record<string, unknown> = { workspace };
  if (options.mode) params.mode = options.mode;
  if (options.fullFiles) params.full_files = true;
  if (options.instructions?.trim()) params.instructions = options.instructions.trim();
  return rpc("review.run", params);
}
export function configGet(): Promise<unknown> { return rpc("config.get"); }
export function configSetDefaultModel(provider: string, model: string): Promise<unknown> {
  return rpc("config.set_default_model", { provider, model });
}
export function auditTail(limit = 100): Promise<unknown> { return rpc("audit.tail", { limit }); }
export function agentConfigGet(): Promise<unknown> { return rpc("agent.config.get"); }
export interface AgentConfigInput {
  reasoning_effort?: string;
  web_search?: boolean;
  network_access?: boolean;
  output_verbosity?: string;
  reasoning_summary?: string;
  memory_enabled?: boolean;
  plugins_enabled?: boolean;
  custom_instructions?: string;
  personal_style?: string;
  warmth?: string;
  enthusiasm?: string;
  emoji_usage?: string;
  visual_answers?: string;
  heading_style?: string;
  quick_answers?: boolean;
}

export function agentConfigSet(input: AgentConfigInput): Promise<unknown> {
  const params: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(input)) {
    if (value !== undefined) params[key] = value;
  }
  return rpc("agent.config.set", params);
}
export function agentList(): Promise<unknown> { return rpc("agent.list"); }
export function hookList(event?: string): Promise<unknown> {
  return rpc("hook.list", event ? { event } : {});
}
export function mcpList(): Promise<unknown> { return rpc("mcp.list"); }
export function memoryList(sessionId: string, scope?: string): Promise<unknown> {
  return rpc("memory.list", { session_id: sessionId, ...(scope ? { scope } : {}) });
}
export function memoryRead(sessionId: string, name: string, scope?: string): Promise<unknown> {
  return rpc("memory.read", { session_id: sessionId, name, ...(scope ? { scope } : {}) });
}
export function memoryWrite(sessionId: string, name: string, content: string, scope?: string): Promise<unknown> {
  return rpc("memory.write", { session_id: sessionId, name, content, ...(scope ? { scope } : {}) });
}
export function memoryDelete(sessionId: string, name: string, scope?: string): Promise<unknown> {
  return rpc("memory.delete", { session_id: sessionId, name, ...(scope ? { scope } : {}) });
}
export function providerList(): Promise<unknown> { return rpc("provider.list"); }
export function providerSetEnabled(id: string, enabled: boolean): Promise<unknown> {
  return rpc("provider.set_enabled", { id, enabled });
}
export function providerDelete(id: string): Promise<unknown> { return rpc("provider.delete", { id }); }
export function providerSetApiKey(id: string, key: string): Promise<unknown> {
  return rpc("provider.set_api_key", { id, key });
}
export type { ProviderModelInput, ProviderModelsResult, ProviderProtocolUrls } from "./model";

export interface ProviderUpsertInput {
  id: string;
  enabled: boolean;
  protocols: ProviderProtocolUrls;
  models: ProviderModelInput[];
  api_key_env?: string;
}


export function providerUpsert(input: ProviderUpsertInput): Promise<unknown> {
  return rpc("provider.upsert", {
    id: input.id,
    enabled: input.enabled,
    protocols: input.protocols,
    models: input.models,
    ...(input.api_key_env ? { api_key_env: input.api_key_env } : {}),
  });
}

export function providerModels(id: string): Promise<unknown> {
  return rpc("provider.models", { id });
}

export function pluginList(workspace: string): Promise<unknown> { return rpc("plugin.list", { workspace }); }
export function pluginInstall(path: string): Promise<unknown> { return rpc("plugin.install", { path }); }
export function pluginReload(id: string): Promise<unknown> { return rpc("plugin.reload", { id }); }
export function pluginSetEnabled(id: string, enabled: boolean): Promise<unknown> {
  return rpc(enabled ? "plugin.enable" : "plugin.disable", { id });
}

export interface SkillItem { name: string; description?: string; path?: string; isSystem?: boolean; }

function asRecord(v: unknown): Record<string, unknown> {
  return v !== null && typeof v === "object" ? (v as Record<string, unknown>) : {};
}

export async function skillList(workspace: string): Promise<SkillItem[]> {
  const r = asRecord(await rpc("skill.list", { workspace }));
  const arr = Array.isArray(r) ? r : Array.isArray(r.skills) ? r.skills : Array.isArray(r.items) ? r.items : [];
  return (arr as unknown[]).map((x) => {
    const row = asRecord(x);
    const path = typeof row.path === "string" ? row.path : undefined;
    const source = typeof row.source === "string" ? row.source.toLowerCase() : "";
    return {
      name: String(row.name ?? row.id ?? "skill"),
      description: typeof row.description === "string" ? row.description : undefined,
      path,
      isSystem: row.system === true
        || row.builtin === true
        || source === "system"
        || /[\\/]\.system[\\/]/i.test(path ?? ""),
    };
  });
}

export async function skillGet(sessionId: string, name: string): Promise<string> {
  const r = await rpc<unknown>("skill.get", { session_id: sessionId, name });
  if (typeof r === "string") return r;
  const row = asRecord(r);
  return String(row.content ?? row.text ?? JSON.stringify(r, null, 2));
}

export async function stateRead(): Promise<UiState | null> {
  return invoke<UiState | null>("state_read");
}

export async function stateWrite(value: UiState): Promise<void> {
  await invoke("state_write", { value });
}

export async function autostartSet(enabled: boolean): Promise<void> {
  await invoke("autostart_set", { enabled });
}

export async function autostartGet(): Promise<boolean> {
  return invoke<boolean>("autostart_get");
}

export async function systemMotionEnabled(): Promise<boolean> {
  return invoke<boolean>("system_motion_enabled");
}
