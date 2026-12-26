import { useEffect, useMemo, useState, type ReactNode } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import Icon from "../../components/Icon";
import SearchField from "../../components/SearchField";
import ToggleSwitch from "../../components/ToggleSwitch";
import { fileCreate, fileReadOptional, mcpList, openExternal, pluginInstall } from "../../core";
import { parseMcpTools, type McpToolRow } from "../../domain/settings";
import { t } from "../../i18n";
import { errText } from "../../lib/model";
import { useAppStore } from "../../state/appStore";
import { loadPlugins, reconnectCore, reloadPlugin, togglePlugin } from "../app/actions/settingsActions";
import { blockRemoteLocalPath, ensureCoreWritable } from "../app/actions/coreActions";
import { contextMenuPoint } from "../../lib/contextMenu";
import FloatingMenu from "../shell/FloatingMenu";

type TFn = (zh: string) => string;
type ToastFn = (text: string, err?: boolean) => void;

function PaneShell({ children }: { children: ReactNode }) {
  return <div className="set-card">{children}</div>;
}

function Line({ title, sub, children }: { title: string; sub?: string; children?: ReactNode }) {
  return (
    <div className="set-line">
      <div className="grow"><div className="ttl">{title}</div>{sub ? <div className="sub">{sub}</div> : null}</div>
      {children}
    </div>
  );
}

async function openDirectory(path: string, showToast: ToastFn): Promise<void> {
  if (!path) return;
  try {
    await fileCreate(path, true);
    await openExternal(path);
  } catch (error) {
    showToast(errText(error), true);
  }
}

export function PluginSettingsHeaderActions({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const klHome = useAppStore((state) => state.klHome);
  const remoteCoreEndpoint = useAppStore((state) => state.remoteCoreEndpoint);
  const coreReadOnly = useAppStore((state) => state.coreReadOnly);
  const activeWorkspace = useAppStore((state) => state.workspace || state.home);
  const remote = Boolean(remoteCoreEndpoint.trim());
  const writesDisabled = remote || coreReadOnly;
  const pluginsDir = klHome ? `${klHome.replace(/[\\/]+$/, "")}/plugins` : "";
  const [installing, setInstalling] = useState(false);
  const [addMenu, setAddMenu] = useState<{ anchor?: HTMLElement; at?: { x: number; y: number } } | null>(null);

  const closeMenu = () => setAddMenu(null);

  const createPlugin = async (): Promise<void> => {
    closeMenu();
    if (blockRemoteLocalPath(T("创建插件"))) return;
    await openDirectory(pluginsDir, showToast);
    showToast(T("在插件目录中创建插件后点击刷新。"));
  };

  const addMarketplace = (): void => {
    closeMenu();
    showToast(T("暂不支持添加插件市场。"));
  };

  const uploadArchive = async (): Promise<void> => {
    closeMenu();
    if (writesDisabled || installing || !ensureCoreWritable()) return;
    const picked = await openDialog({ multiple: false }).catch(() => null);
    if (typeof picked !== "string" || !picked) return;
    setInstalling(true);
    try {
      await pluginInstall(picked);
      await loadPlugins(activeWorkspace);
      showToast(T("插件已载入 KL Core。"));
    } catch (error) {
      showToast(errText(error), true);
    } finally {
      setInstalling(false);
    }
  };

  const addMcpServer = (): void => {
    closeMenu();
    showToast(T("MCP 服务器请在设置中配置。"));
  };

  return (
    <>
      <button className="small-btn" disabled={remote || !pluginsDir} onClick={() => {
        if (blockRemoteLocalPath(T("打开插件目录"))) return;
        void openDirectory(pluginsDir, showToast);
      }}>
        {T("打开插件目录")}
      </button>
      <button
        className="small-btn light"
        aria-haspopup="menu"
        aria-expanded={Boolean(addMenu)}
        onClick={(event) => setAddMenu(addMenu ? null : { anchor: event.currentTarget })}
        onContextMenu={(event) => { event.preventDefault(); setAddMenu({ at: contextMenuPoint(event, event.currentTarget) }); }}
      >
        {T("添加")}<Icon name="chevD" size={10} />
      </button>
      <FloatingMenu
        open={Boolean(addMenu)}
        anchor={addMenu?.anchor ?? null}
        at={addMenu?.at ?? null}
        onClose={closeMenu}
        className="plugin-add-menu"
        placement="below-start"
      >
        <button className="menu-item" disabled={remote} onClick={() => void createPlugin()}>
          <Icon name="plugin" size={13} /><span>{T("创建插件")}</span>
        </button>
        <button className="menu-item" onClick={addMarketplace}>
          <Icon name="folder" size={13} /><span>{T("添加插件市场")}</span>
        </button>
        <button className="menu-item" disabled={writesDisabled} onClick={() => void uploadArchive()}>
          <Icon name="download" size={13} /><span>{T("上传插件压缩包")}</span>
        </button>
        <button className="menu-item" onClick={addMcpServer}>
          <Icon name="server" size={13} /><span>{T("添加自定义 MCP 服务器")}</span>
        </button>
      </FloatingMenu>
    </>
  );
}

export function PasswordsPane({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const providers = useAppStore((state) => state.providers);
  const klHome = useAppStore((state) => state.klHome);
  const patch = useAppStore((state) => state.patch);
  const [remoteTokenSaved, setRemoteTokenSaved] = useState(false);
  const credentialsDir = klHome ? `${klHome.replace(/[\\/]+$/, "")}/credentials` : "";
  const tokenPath = credentialsDir ? `${credentialsDir}/core.token` : "";
  const providerKeyConfigured = providers.some((provider) => provider.keyConfigured === true);

  const refreshCredentials = async () => {
    if (!tokenPath) return;
    try {
      const token = await fileReadOptional(tokenPath);
      setRemoteTokenSaved(token !== null);
    } catch {
      setRemoteTokenSaved(false);
    }
  };

  useEffect(() => { void refreshCredentials(); }, [tokenPath]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <>
      <div className="settings-section-title">{T("KL 凭据")}</div>
      <PaneShell>
        <Line
          title="Provider API Key"
          sub={providerKeyConfigured
            ? T("API Key 已配置（由 KL Core 管理）")
            : T("未配置 API Key（在 KL Core 配置中设置）")}
        >
          <button
            className="small-btn"
            onClick={() => patch({ pane: "Models", lastSettingsPane: "Models" })}
          >{T("管理")}</button>
        </Line>
        <Line title={T("远程 Core 访问令牌")} sub={remoteTokenSaved ? T("已保存") : T("未保存")}>
          <button className="small-btn" onClick={() => void refreshCredentials()}>{T("刷新")}</button>
          <button
            className="small-btn"
            disabled={!credentialsDir}
            onClick={() => void openDirectory(credentialsDir, showToast)}
          >{T("打开目录")}</button>
        </Line>
      </PaneShell>
    </>
  );
}

export function PluginsSettingsPane({ T }: { T: TFn }) {
  const lang = useAppStore((state) => state.lang);
  const plugins = useAppStore((state) => state.plugins);
  const connected = useAppStore((state) => state.connected);
  const remoteCoreEndpoint = useAppStore((state) => state.remoteCoreEndpoint);
  const coreReadOnly = useAppStore((state) => state.coreReadOnly);
  const patch = useAppStore((state) => state.patch);
  const remote = Boolean(remoteCoreEndpoint.trim());
  const writesDisabled = remote || coreReadOnly;
  const [tab, setTab] = useState<"plugins" | "mcp">("plugins");
  const [search, setSearch] = useState("");
  const [mcpTools, setMcpTools] = useState<McpToolRow[]>([]);
  const [mcpStatus, setMcpStatus] = useState(T("打开此页时从 KL Core 读取。"));
  const [mcpLoading, setMcpLoading] = useState(false);
  const query = search.trim().toLowerCase();
  const filteredPlugins = useMemo(() => plugins.filter((plugin) => {
    if (!query) return true;
    return `${plugin.name} ${plugin.id ?? ""} ${plugin.description ?? ""}`.toLowerCase().includes(query);
  }), [plugins, query]);

  const refreshMcpTools = async () => {
    if (mcpLoading) return;
    setMcpLoading(true);
    setMcpStatus(T("正在读取…"));
    try {
      const rows = parseMcpTools(await mcpList());
      setMcpTools(rows);
      setMcpStatus(rows.length === 0
        ? T("Core 当前没有可用的 MCP 工具。")
        : t("共 {0} 个 MCP 工具", lang, [rows.length]));
    } catch (error) {
      setMcpTools([]);
      setMcpStatus(t("无法读取 MCP 列表：{0}", lang, [errText(error)]));
    } finally {
      setMcpLoading(false);
    }
  };

  useEffect(() => {
    if (tab === "mcp" && connected) void refreshMcpTools();
  }, [tab, connected]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <>
      {remote && (
        <PaneShell>
          <Line title={T("远程 KL Core：Git、worktree、导入和插件导入只会在本机执行，已禁用；请在 Core 所在机器上操作。")} />
        </PaneShell>
      )}
      <div className="settings-pane-switcher">
        <div className="set-tabs" role="tablist" aria-label={T("插件")}>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "plugins"}
            className={"set-tab" + (tab === "plugins" ? " active" : "")}
            onClick={() => setTab("plugins")}
          >{T("插件")} <span className="tab-count">{plugins.length}</span></button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "mcp"}
            className={"set-tab" + (tab === "mcp" ? " active" : "")}
            onClick={() => setTab("mcp")}
          >MCP <span className="tab-count">{mcpTools.length}</span></button>
        </div>
        <SearchField value={search} onChange={setSearch} placeholder={T("搜索插件")} clearLabel={T("清除")} />
      </div>

      {tab === "plugins" ? (
        <PaneShell>
          {plugins.length === 0 && <Line title={T("还没有安装插件")} />}
          {plugins.length > 0 && filteredPlugins.length === 0 && <Line title={T("没有匹配的插件")} />}
          {filteredPlugins.map((plugin) => {
            const healthy = plugin.healthy !== false;
            const loaded = plugin.loaded !== false;
            const status = !loaded
              ? T("Core 未加载")
              : plugin.enabled
                ? (healthy ? T("已启用") : T("运行异常"))
                : T("已停用");
            return (
              <Line
                key={plugin.id || plugin.name}
                title={plugin.name}
                sub={[plugin.description, plugin.version].filter(Boolean).join(" · ") || plugin.detail || "—"}
              >
                <span className={"pill" + (loaded && plugin.enabled && healthy ? "" : " pill-err")}>{status}</span>
                <button className="small-btn" disabled={!connected || writesDisabled || !loaded} onClick={() => void reloadPlugin(plugin)}>{T("重新载入")}</button>
                <ToggleSwitch
                  checked={plugin.enabled}
                  disabled={!connected || writesDisabled || !loaded}
                  label={plugin.name}
                  onChange={() => void togglePlugin(plugin)}
                />
              </Line>
            );
          })}
        </PaneShell>
      ) : (
        <PaneShell>
          <Line title={T("已连接的工具")} sub={mcpStatus}>
            <button className="small-btn" disabled={mcpLoading || !connected} onClick={() => void refreshMcpTools()}>{T("刷新")}</button>
          </Line>
          {mcpTools.map((tool) => (
            <Line key={tool.name} title={tool.name} sub={tool.description || "—"} />
          ))}
        </PaneShell>
      )}
    </>
  );
}

export function CloudPcPane({ T, showToast }: { T: TFn; showToast: ToastFn }) {
  const state = useAppStore();
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const endpoint = state.remoteCoreEndpoint.trim();

  const reconnect = async () => {
    if (busy) return;
    setBusy(true);
    setStatus(T("正在连接…"));
    try {
      const tokenPath = state.klHome ? `${state.klHome.replace(/[\\/]+$/, "")}/credentials/core.token` : "";
      const token = tokenPath ? (await fileReadOptional(tokenPath).catch(() => null))?.trim() || "" : "";
      const ok = await reconnectCore(endpoint, state.remoteCoreTlsFingerprint, token);
      if (!ok) {
        setStatus(T("连接失败。"));
        return;
      }
      setStatus(T("已重新连接。"));
      showToast(T("已重新连接。"));
    } catch (error) {
      const message = errText(error);
      setStatus(message);
      showToast(message, true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="settings-section-title">{T("远程 KL Core")}</div>
      <div className="settings-desc-line">{T("把 KL Core 部署到另一台电脑（或云电脑），通过 IP + 端口连接；回合和工具都在那台机器上执行。")}</div>
      <PaneShell>
        <Line title={T("当前连接")} sub={endpoint || T("本机 Core（未配置远程）")}>
          <button className="small-btn" disabled={busy} onClick={() => void reconnect()}>
            {busy ? T("连接中…") : T("重连")}
          </button>
          <button className="small-btn" onClick={() => state.patch({ pane: "Connections", lastSettingsPane: "Connections" })}>
            {T("配置")}
          </button>
        </Line>
        {status && <Line title={status} />}
      </PaneShell>
    </>
  );
}

