import { useEffect, useMemo, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import Icon from "../../components/Icon";
import ModalLayer from "../../components/ModalLayer";
import { useCachedValue, usePresence } from "../../components/Presence";
import SearchField from "../../components/SearchField";
import MarkdownView from "./MarkdownView";
import { fileCreate, openExternal, pluginInstall, sessionCreate, sessionDelete, skillGet } from "../../core";
import { sameWorkspace } from "../../domain/sidebar";
import {
  marketplaceSections, pluginGlyph, tileColor, unmatchedInstalledPlugins,
  type MarketRow,
} from "../../domain/pluginMarketplace";
import { contextMenuPoint } from "../../lib/contextMenu";
import { errText, type PluginRow } from "../../lib/model";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import { focusComposer } from "../app/focusComposer";
import { loadPlugins, reloadPlugin, togglePlugin } from "../app/actions/settingsActions";
import { blockRemoteLocalPath, ensureCoreWritable } from "../app/actions/coreActions";
import FloatingMenu from "../shell/FloatingMenu";

type PluginTab = "plugins" | "skills";

interface PluginDetail {
  name: string;
  description?: string;
  pluginId?: string;
}

interface SkillDetail {
  name: string;
  description?: string;
  content: string;
}

export default function PluginsPage() {
  const lang = useAppStore((state) => state.lang);
  const workspace = useAppStore((state) => state.workspace);
  const home = useAppStore((state) => state.home);
  const klHome = useAppStore((state) => state.klHome);
  const connected = useAppStore((state) => state.connected);
  const coreReadOnly = useAppStore((state) => state.coreReadOnly);
  const remoteCoreEndpoint = useAppStore((state) => state.remoteCoreEndpoint);
  const plugins = useAppStore((state) => state.plugins);
  const skills = useAppStore((state) => state.skills);
  const [tab, setTab] = useState<PluginTab>("plugins");
  const [search, setSearch] = useState("");
  const [addMenu, setAddMenu] = useState<{ anchor?: HTMLElement; at?: { x: number; y: number } } | null>(null);
  const [detail, setDetail] = useState<PluginDetail | null>(null);
  const [detailMenuOpen, setDetailMenuOpen] = useState(false);
  const detailMenuPresence = usePresence(detailMenuOpen, 100);
  const [selectedSkill, setSelectedSkill] = useState<SkillDetail | null>(null);
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [marketMenu, setMarketMenu] = useState<string | null>(null);
  const marketMenuPresence = usePresence(Boolean(marketMenu), 100);
  const renderedMarketMenu = useCachedValue(marketMenu, Boolean(marketMenu));
  const [marketContext, setMarketContext] = useState<{
    x: number; y: number; plugin: PluginRow; detailAction: () => void;
  } | null>(null);
  const [detailContext, setDetailContext] = useState<{ x: number; y: number } | null>(null);
  const [systemSkillsExpanded, setSystemSkillsExpanded] = useState(true);
  const activeWorkspace = workspace || home || ".";
  const remote = Boolean(remoteCoreEndpoint.trim());
  const writesDisabled = coreReadOnly || remote;
  const T = (zh: string) => t(zh, lang);
  const query = search.trim().toLowerCase();

  useEffect(() => {
    if (connected) void loadPlugins(activeWorkspace);
  }, [activeWorkspace, connected]);

  useEffect(() => {
    const close = (event: MouseEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (!target?.closest(".market-row-menu-wrap")) setMarketMenu(null);
      if (!target?.closest(".plugin-detail-actions")) setDetailMenuOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "f"
        && !useAppStore.getState().settingsOpen) {
        event.preventDefault();
        document.getElementById(tab === "plugins" ? "plugin-search" : "skill-search")?.focus();
        return;
      }
      if (event.key !== "Escape") return;
      if (marketContext) setMarketContext(null);
      else if (detailContext) setDetailContext(null);
      else if (selectedSkill) setSelectedSkill(null);
      else if (detail) { setDetail(null); setDetailMenuOpen(false); }
      else if (marketMenu) setMarketMenu(null);
      else if (addMenu) setAddMenu(null);
      else if (search) setSearch("");
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [addMenu, detail, detailContext, marketContext, marketMenu, search, selectedSkill, tab]);

  const sections = useMemo(() => marketplaceSections(plugins, search), [plugins, search]);
  const extraPlugins = useMemo(() => unmatchedInstalledPlugins(plugins, search), [plugins, search]);
  const matchingSkills = useMemo(
    () => skills.filter((skill) => !query
      || skill.name.toLowerCase().includes(query)
      || (skill.description ?? "").toLowerCase().includes(query)),
    [query, skills],
  );
  const installedSkills = useMemo(() => matchingSkills.filter((skill) => !skill.isSystem), [matchingSkills]);
  const systemSkills = useMemo(() => matchingSkills.filter((skill) => skill.isSystem), [matchingSkills]);
  const selectedPlugin = useMemo(() => {
    if (!detail) return null;
    return plugins.find((plugin) => {
      const id = plugin.id || plugin.name;
      return (detail.pluginId && id === detail.pluginId)
        || plugin.name.toLowerCase() === detail.name.toLowerCase()
        || id.toLowerCase() === detail.name.toLowerCase();
    }) ?? null;
  }, [detail, plugins]);
  const detailSkills = useMemo(() => {
    if (!selectedPlugin) return [];
    const name = selectedPlugin.name.trim().toLowerCase();
    return skills.filter((skill) => {
      const skillName = skill.name.toLowerCase();
      return skillName.includes(name) || name.includes(skillName);
    });
  }, [selectedPlugin, skills]);
  const allCollapsed = sections.length > 0 && sections.every((section) => collapsed.has(section.title));

  const installPluginByName = async (name: string): Promise<void> => {
    if (writesDisabled || !ensureCoreWritable()) return;
    const state = useAppStore.getState();
    const local = state.plugins.find((plugin) => plugin.loaded === false
      && plugin.manifestPath
      && (plugin.name.toLowerCase() === name.toLowerCase() || (plugin.id ?? "").toLowerCase() === name.toLowerCase()));
    if (!local?.manifestPath) {
      state.showToast(t("“{0}”需要从插件市场安装。", lang, [name]));
      return;
    }
    const directory = local.manifestPath.replace(/[\\/][^\\/]+$/, "");
    try {
      await pluginInstall(directory);
      await loadPlugins(activeWorkspace);
      useAppStore.getState().showToast(T("插件已载入 KL Core。"));
    } catch (reason) {
      useAppStore.getState().showToast(errText(reason), true);
    }
  };

  const openPluginsDirectory = async (message?: string): Promise<void> => {
    if (blockRemoteLocalPath(T("打开插件目录"))) return;
    setAddMenu(null);
    const directory = klHome ? `${klHome.replace(/[\\/]+$/, "")}/plugins` : "";
    if (!directory) return;
    try {
      await fileCreate(directory, true);
      await openExternal(directory);
      if (message) useAppStore.getState().showToast(T(message));
    } catch (reason) {
      useAppStore.getState().showToast(errText(reason), true);
    }
  };

  const uploadArchive = async (): Promise<void> => {
    if (writesDisabled || !ensureCoreWritable()) return;
    setAddMenu(null);
    const picked = await openDialog({ multiple: false }).catch(() => null);
    if (typeof picked !== "string" || !picked) return;
    try {
      await pluginInstall(picked);
      await loadPlugins(activeWorkspace);
      useAppStore.getState().showToast(T("插件已载入 KL Core。"));
    } catch (reason) {
      useAppStore.getState().showToast(errText(reason), true);
    }
  };

  const addMarketplace = (): void => {
    setAddMenu(null);
    useAppStore.getState().showToast(T("暂不支持添加插件市场。"));
  };

  const openMcpSettings = (): void => {
    setAddMenu(null);
    useAppStore.getState().openSettings("Plugins");
    useAppStore.getState().showToast(T("MCP 服务器请在设置中配置。"));
  };

  const openSkill = async (name: string): Promise<void> => {
    const skill = skills.find((item) => item.name === name);
    const state = useAppStore.getState();
    const activeRow = state.activeSession
      ? state.sessions.find((session) => session.id === state.activeSession)
      : undefined;
    let sessionId = activeRow && sameWorkspace(activeRow.workspace, activeWorkspace)
      ? activeRow.id
      : state.ephemeralSessionId && (!state.workspace || sameWorkspace(state.workspace, activeWorkspace))
        ? state.ephemeralSessionId
        : state.sessions.find((session) => !session.archived && sameWorkspace(session.workspace, activeWorkspace))?.id;
    let temporarySession = false;
    try {
      if (!sessionId) {
        const created = await sessionCreate(activeWorkspace);
        if (!created.session_id) throw new Error("session.create: missing session_id");
        sessionId = created.session_id;
        temporarySession = true;
      }
      const content = await skillGet(sessionId, name);
      setSelectedSkill({ name, description: skill?.description, content });
    } catch (reason) {
      useAppStore.getState().showToast(errText(reason), true);
    } finally {
      if (temporarySession && sessionId) await sessionDelete(sessionId).catch(() => undefined);
    }
  };

  const tryPlugin = (name?: string): void => {
    const value = (name ?? selectedPlugin?.name ?? detail?.name ?? "").trim();
    if (!value) return;
    const mention = `/${value.replace(/\s+/g, "-")} `;
    const state = useAppStore.getState();
    const draft = state.draft.trim() ? `${state.draft}\n${mention}` : mention;
    setDetail(null);
    setSelectedSkill(null);
    state.patch({ draft, page: "chat", settingsOpen: false, notificationsOpen: false });
    focusComposer();
  };

  const openDetail = (name: string, description?: string, pluginId?: string): void => {
    setMarketMenu(null);
    setDetailMenuOpen(false);
    setDetail({ name, description, pluginId });
  };

  const toggleSection = (title: string): void => {
    setCollapsed((current) => {
      const next = new Set(current);
      if (next.has(title)) next.delete(title);
      else next.add(title);
      return next;
    });
  };

  const toggleAllSections = (): void => {
    setCollapsed(allCollapsed ? new Set() : new Set(sections.map((section) => section.title)));
  };

  const openMarketRow = (row: MarketRow): void => {
    openDetail(row.name, row.description, row.installed?.id || row.installed?.name);
  };

  const renderRowMenu = (plugin: PluginRow, key: string, detailAction: () => void) => (
    renderedMarketMenu === key && (
      <div className={"menu-pop market-row-menu" + (marketMenuPresence.closing ? " closing" : "")} role="menu">
        <button className="menu-item" onClick={() => { setMarketMenu(null); detailAction(); }}>
          <Icon name="plugin" size={13} /><span>{T("查看详情")}</span>
        </button>
        <button className="menu-item" disabled={writesDisabled || plugin.loaded === false} onClick={() => { setMarketMenu(null); void togglePlugin(plugin); }}>
          <span>{plugin.enabled ? T("停用") : T("启用")}</span>
        </button>
        <button className="menu-item" disabled={writesDisabled || plugin.loaded === false} onClick={() => { setMarketMenu(null); void reloadPlugin(plugin); }}>
          <Icon name="refresh" size={13} /><span>{T("重新载入")}</span>
        </button>
        <button className="menu-item" disabled={remote} onClick={() => { setMarketMenu(null); void openPluginsDirectory(); }}>
          <Icon name="folder" size={13} /><span>{T("打开插件目录")}</span>
        </button>
      </div>
    )
  );

  const renderSkill = (name: string, description: string | undefined, index: number, withCheck = true) => (
    <button key={`${name}-${index}`} className="market-row skill-row" onClick={() => void openSkill(name)}>
      <span className="skill-tile"><Icon name="sparkles" size={16} strokeWidth={1.2} /></span>
      <span className="market-row-text">
        <span className="market-row-name">{name}</span>
        {description && <span className="market-row-desc">{description}</span>}
      </span>
      {withCheck && <span className="skill-check"><Icon name="check" size={16} strokeWidth={1.6} /></span>}
    </button>
  );

  const skillModal = selectedSkill ? (
    <div className="skill-detail-modal" role="dialog" aria-modal="true" aria-labelledby="skill-detail-title">
        <div className="skill-detail-head">
          <span className="skill-detail-icon"><Icon name="sparkles" size={18} strokeWidth={1.2} /></span>
          <button
            className="icon-btn skill-detail-close"
            title={T("关闭")}
            aria-label={T("关闭")}
            onClick={() => setSelectedSkill(null)}
          >
            <Icon name="x" size={12} />
          </button>
        </div>
        <div className="skill-detail-title">
          <h2 id="skill-detail-title">{selectedSkill.name}</h2>
          <span>Skill</span>
        </div>
        {selectedSkill.description && <p className="skill-detail-desc">{selectedSkill.description}</p>}
        <div className="skill-detail-content">
          <MarkdownView source={selectedSkill.content} lang={lang} />
        </div>
        <div className="skill-detail-actions">
          <button className="save-light pill" onClick={() => tryPlugin(selectedSkill.name)}>{T("立即试用")}</button>
        </div>
    </div>
  ) : null;

  if (detail) {
    const name = selectedPlugin?.name || detail.name;
    const description = selectedPlugin?.description || detail.description || "";
    const byline = selectedPlugin?.author
      ? t("由 {0} 发布 · {1}", lang, [selectedPlugin.author, description])
      : description;
    const capabilityText = selectedPlugin?.capabilities || selectedPlugin?.kind || T("插件");
    const pluginLoaded = selectedPlugin?.loaded !== false;
    return (
      <div className="page plugins-page">
        <div className="plugin-detail-head">
          <button className="breadcrumb-link" onClick={() => { setDetail(null); setDetailMenuOpen(false); }}>{T("插件")}</button>
          <span className="breadcrumb-sep">›</span><span className="plugin-detail-name">{name}</span>
        </div>
        <div className="page-scroll plugin-scroll">
          <div className="plugin-market plugin-detail-body">
            <div
              className="plugin-detail-hero"
              onContextMenu={(event) => {
                if (!selectedPlugin) return;
                event.preventDefault();
                setDetailMenuOpen(false);
                setDetailContext(contextMenuPoint(event, event.currentTarget));
              }}
            >
              <span className="plugin-detail-tile">{pluginGlyph(name)}</span>
              <div className="grow">
                <h2>{name}</h2>
                <p>{byline || T("插件")}</p>
              </div>
              <div className="plugin-detail-actions">
                {selectedPlugin && (
                  <div className="plugin-detail-menu-wrap">
                    <button className={"icon-btn" + (detailMenuOpen ? " active" : "")} title={T("更多操作")} aria-label={T("更多操作")}
                      aria-haspopup="menu" aria-expanded={detailMenuOpen} onClick={() => setDetailMenuOpen((open) => !open)}>
                      <Icon name="dots" size={15} />
                    </button>
                    {detailMenuPresence.mounted && (
                      <div className={"menu-pop market-row-menu plugin-detail-menu" + (detailMenuPresence.closing ? " closing" : "")} role="menu">
                        <button className="menu-item" disabled={writesDisabled || !pluginLoaded} onClick={() => { setDetailMenuOpen(false); void togglePlugin(selectedPlugin); }}>
                          <span>{selectedPlugin.enabled ? T("停用") : T("启用")}</span>
                        </button>
                        <button className="menu-item" disabled={writesDisabled || !pluginLoaded} onClick={() => { setDetailMenuOpen(false); void reloadPlugin(selectedPlugin); }}>
                          <Icon name="refresh" size={13} /><span>{T("重新载入")}</span>
                        </button>
                        <button className="menu-item" disabled={remote} onClick={() => void openPluginsDirectory()}>
                          <Icon name="folder" size={13} /><span>{T("打开插件目录")}</span>
                        </button>
                      </div>
                    )}
                  </div>
                )}
                {selectedPlugin ? (
                  <button className="save-light pill" onClick={() => tryPlugin(detailSkills[0]?.name ?? selectedPlugin.name)}>{T("立即试用")}</button>
                ) : (
                  <button className="save-light pill" disabled={writesDisabled} onClick={() => void installPluginByName(name)}>
                    <Icon name="plus" size={12} />{T("安装插件")}
                  </button>
                )}
              </div>
            </div>

            {selectedPlugin && detailSkills.length > 0 && (
              <div className="plugin-hero-card">
                {detailSkills.slice(0, 3).map((skill, index) => (
                  <button key={`${skill.name}-${index}`} className="plugin-hero-pill" onClick={() => tryPlugin(skill.name)}>
                    <span>{skill.name}</span>
                    {skill.description && <span className="plugin-hero-desc">{skill.description}</span>}
                    <Icon name="chevR" size={12} />
                  </button>
                ))}
              </div>
            )}

            {description && <div className="plugin-description">{description}</div>}

            {selectedPlugin && detailSkills.length > 0 && (
              <section className="plugin-detail-section">
                <h3>{T("技能")} <span>{detailSkills.length}</span></h3>
                <div className="plugin-skill-list">
                  {detailSkills.map((skill, index) => renderSkill(skill.name, skill.description, index, false))}
                </div>
              </section>
            )}

            {selectedPlugin?.hasHooks && (
              <section className="plugin-detail-section">
                <h3>{T("钩子")}</h3>
                <div className="plugin-hooks-card">
                  <span className="plugin-hooks-icon"><Icon name="plug" size={16} /></span>
                  <div className="grow">
                    <div className="ttl">{T("钩子")}</div>
                    <div className="sub">{T("在任务生命周期内运行确定性脚本")}</div>
                  </div>
                  <button className="icon-btn" title={T("插件设置")} aria-label={T("插件设置")}
                    onClick={() => useAppStore.getState().openSettings("Plugins")}>
                    <Icon name="gear" size={15} />
                  </button>
                </div>
              </section>
            )}

            <section className="plugin-detail-section">
              <h3>{T("信息")}</h3>
              <div className="plugin-info-grid">
                <span>{T("功能")}</span><span>{selectedPlugin ? capabilityText : T("插件")}</span>
                {selectedPlugin?.author && <><span>{T("开发者")}</span><span>{selectedPlugin.author}</span></>}
                {selectedPlugin?.category && <><span>{T("类别")}</span><span>{selectedPlugin.category}</span></>}
                {selectedPlugin?.version && <><span>{T("版本")}</span><span>{selectedPlugin.version}</span></>}
                {selectedPlugin && <><span>{T("状态")}</span><span>{!pluginLoaded ? T("Core 未加载") : selectedPlugin.enabled ? T("已启用") : T("已暂停")}</span></>}
                {selectedPlugin?.website && (
                  <><span>{T("网站")}</span><span><button className="linkish" onClick={() => void openExternal(selectedPlugin.website!).catch((reason) => useAppStore.getState().showToast(errText(reason), true))}>{selectedPlugin.website}</button></span></>
                )}
              </div>
            </section>
          </div>
        </div>
        <FloatingMenu
          open={Boolean(detailContext)}
          at={detailContext ? { x: detailContext.x, y: detailContext.y } : null}
          onClose={() => setDetailContext(null)}
          className="ctx-menu"
        >
          {selectedPlugin && (
            <>
              <button className="menu-item" disabled={!pluginLoaded} onClick={() => { setDetailContext(null); void togglePlugin(selectedPlugin); }}>
                <span>{selectedPlugin.enabled ? T("停用") : T("启用")}</span>
              </button>
              <button className="menu-item" disabled={!pluginLoaded} onClick={() => { setDetailContext(null); void reloadPlugin(selectedPlugin); }}>
                <Icon name="refresh" size={13} /><span>{T("重新载入")}</span>
              </button>
              <button className="menu-item" onClick={() => { setDetailContext(null); void openPluginsDirectory(); }}>
                <Icon name="folder" size={13} /><span>{T("打开插件目录")}</span>
              </button>
            </>
          )}
        </FloatingMenu>
        <ModalLayer open={Boolean(selectedSkill)} className="skill-detail-mask" onBackdrop={() => setSelectedSkill(null)}>
          {skillModal}
        </ModalLayer>
      </div>
    );
  }

  return (
    <div className="page plugins-page">
      <div className="plugin-head">
        <h1 className="page-title">{T("插件")}</h1>
        <div className="lib-head-actions">
          <SearchField
            id={tab === "plugins" ? "plugin-search" : "skill-search"}
            className="plugin-search"
            value={search}
            onChange={setSearch}
            placeholder={tab === "plugins" ? T("搜索插件") : T("搜索技能")}
            clearLabel={T("清除")}
          />
          <button className="icon-btn plugin-head-icon" title={T("刷新")} aria-label={T("刷新")} onClick={() => void loadPlugins(activeWorkspace)}>
            <Icon name="refresh" size={15} />
          </button>
          <div className="plugin-add-wrap">
            <button
              className="save-light pill plugin-add-btn"
              disabled={writesDisabled}
              title={T("添加")}
              aria-haspopup="menu"
              aria-expanded={Boolean(addMenu)}
              onClick={(event) => setAddMenu(addMenu ? null : { anchor: event.currentTarget })}
              onContextMenu={(event) => {
                event.preventDefault();
                setAddMenu({ at: contextMenuPoint(event, event.currentTarget) });
              }}
            >
              <span>{T("添加")}</span>
              {tab === "plugins" && <Icon name="chevD" size={10} />}
            </button>
          </div>
          <FloatingMenu
            open={Boolean(addMenu)}
            anchor={addMenu?.anchor ?? null}
            at={addMenu?.at ?? null}
            onClose={() => setAddMenu(null)}
            className="plugin-add-menu"
            placement="below-start"
          >
            <button className="menu-item" disabled={remote} onClick={() => void openPluginsDirectory("在插件目录中创建插件后点击刷新。")}>
              <Icon name="plugin" size={13} /><span>{T("创建插件")}</span>
            </button>
            <button className="menu-item" onClick={addMarketplace}>
              <Icon name="folder" size={13} /><span>{T("添加插件市场")}</span>
            </button>
            <button className="menu-item" disabled={writesDisabled} onClick={() => void uploadArchive()}>
              <Icon name="download" size={13} /><span>{T("上传插件压缩包")}</span>
            </button>
            <button className="menu-item" onClick={openMcpSettings}>
              <Icon name="server" size={13} /><span>{T("添加自定义 MCP 服务器")}</span>
            </button>
          </FloatingMenu>
        </div>
      </div>

      <div className="plugin-tabs-row">
        <div className="plugin-tabs">
          <button className={"browse-pill" + (tab === "plugins" ? " active" : "")} onClick={() => { setTab("plugins"); setSearch(""); }}>{T("插件")}</button>
          <button className={"browse-pill" + (tab === "skills" ? " active" : "")} onClick={() => { setTab("skills"); setSearch(""); }}>{T("技能")}</button>
        </div>
        <div className="plugin-tab-actions">
          <button className="linkish plugin-manage-link" onClick={() => useAppStore.getState().openSettings("Plugins")}>{T("管理")} ↗</button>
          {tab === "plugins" && <span className="plugin-tab-divider" />}
          {tab === "plugins" && (
            <button className="icon-btn" title={T("全部展开/折叠")} aria-label={T("全部展开/折叠")} onClick={toggleAllSections}>
              <Icon name="filterLines" size={14} />
            </button>
          )}
        </div>
      </div>

      <div className="page-scroll plugin-scroll">
        <div className="plugin-market">
          {tab === "plugins" && (
            <>
              {extraPlugins.length > 0 && (
                <section className="market-section">
                  <button className="market-section-toggle" onClick={() => toggleSection("__installed")}>
                    <span>{T("已安装")}</span><Icon name="chevR" size={11} />
                  </button>
                  {!collapsed.has("__installed") && (
                    <div className="market-grid">
                      {extraPlugins.map((plugin) => {
                        const id = plugin.id || plugin.name;
                        const key = `installed:${id}`;
                        return (
                          <div key={id} className="market-row" role="button" tabIndex={0}
                            onClick={() => openDetail(plugin.name, plugin.description, id)}
                            onContextMenu={(event) => {
                              event.preventDefault();
                              setMarketMenu(null);
                              setMarketContext({
                                ...contextMenuPoint(event, event.currentTarget),
                                plugin,
                                detailAction: () => openDetail(plugin.name, plugin.description, id),
                              });
                            }}
                            onKeyDown={(event) => {
                              if (event.target !== event.currentTarget) return;
                              if (event.key === "Enter" || event.key === " ") { event.preventDefault(); openDetail(plugin.name, plugin.description, id); }
                            }}>
                            <span className="market-tile" style={{ background: tileColor(plugin.name) }}>{pluginGlyph(plugin.name)}</span>
                            <span className="market-row-text">
                              <span className="market-row-name">{plugin.name}</span>
                              {plugin.description && <span className="market-row-desc">{plugin.description}</span>}
                            </span>
                            <div className="market-row-menu-wrap">
                              <button className="icon-btn market-row-action" title={T("更多操作")} aria-label={T("更多操作")} aria-haspopup="menu"
                                onClick={(event) => { event.stopPropagation(); setMarketMenu(marketMenu === key ? null : key); }}>
                                <Icon name="dots" size={14} />
                              </button>
                              {renderRowMenu(plugin, key, () => openDetail(plugin.name, plugin.description, id))}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </section>
              )}
              {sections.length === 0 && <div className="plugin-empty-note">{T("没有匹配的插件")}</div>}
              {sections.map((section) => {
                const open = !collapsed.has(section.title);
                return (
                  <section key={section.title} className="market-section">
                    <button className="market-section-toggle" onClick={() => toggleSection(section.title)}>
                      <span>{T(section.title)}</span><Icon name="chevR" size={11} />
                    </button>
                    {open && (
                      <div className="market-grid">
                        {section.rows.map((row) => (
                          <div key={row.menuKey} className="market-row" role="button" tabIndex={0}
                            onClick={() => openMarketRow(row)}
                            onContextMenu={(event) => {
                              if (!row.installed) return;
                              event.preventDefault();
                              setMarketMenu(null);
                              setMarketContext({
                                ...contextMenuPoint(event, event.currentTarget),
                                plugin: row.installed,
                                detailAction: () => openMarketRow(row),
                              });
                            }}
                            onKeyDown={(event) => {
                              if (event.target !== event.currentTarget) return;
                              if (event.key === "Enter" || event.key === " ") { event.preventDefault(); openMarketRow(row); }
                            }}>
                            <span className="market-tile" style={{ background: row.tileColor }}>{row.glyph}</span>
                            <span className="market-row-text">
                              <span className="market-row-name">{row.name}</span>
                              <span className="market-row-desc">{row.description}</span>
                            </span>
                            {row.installed ? (
                              <div className="market-row-menu-wrap">
                                <button className="icon-btn market-row-action" title={T("更多操作")} aria-label={T("更多操作")} aria-haspopup="menu"
                                  onClick={(event) => { event.stopPropagation(); setMarketMenu(marketMenu === row.menuKey ? null : row.menuKey); }}>
                                  <Icon name="dots" size={14} />
                                </button>
                                {renderRowMenu(row.installed, row.menuKey, () => openMarketRow(row))}
                              </div>
                            ) : (
                              <button className="icon-btn market-row-action market-row-add" disabled={writesDisabled} title={T("安装")} aria-label={T("安装")}
                                onClick={(event) => { event.stopPropagation(); openMarketRow(row); }}>
                                <Icon name="plus" size={14} />
                              </button>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                  </section>
                );
              })}
            </>
          )}

          {tab === "skills" && (
            <>
              <div className="plugin-section-title">{T("已安装")}</div>
              {installedSkills.length === 0 && systemSkills.length === 0 && (
                <div className="plugin-empty-note">{connected ? T("没有匹配的技能") : T("连接中…")}</div>
              )}
              {installedSkills.length > 0 && (
                <div className="market-grid">
                  {installedSkills.map((skill, index) => renderSkill(skill.name, skill.description, index))}
                </div>
              )}
              {systemSkills.length > 0 && (
                <section className="plugin-system-skills">
                  <button
                    className="browse-pill plugin-system-toggle"
                    aria-expanded={systemSkillsExpanded}
                    onClick={() => setSystemSkillsExpanded((open) => !open)}
                  >{T("系统")}</button>
                  {systemSkillsExpanded && (
                    <div className="market-grid">
                      {systemSkills.map((skill, index) => renderSkill(skill.name, skill.description, index))}
                    </div>
                  )}
                </section>
              )}
            </>
          )}
        </div>
      </div>
      <FloatingMenu
        open={Boolean(marketContext)}
        at={marketContext ? { x: marketContext.x, y: marketContext.y } : null}
        onClose={() => setMarketContext(null)}
        className="ctx-menu"
      >
        {marketContext && (
          <>
            <button className="menu-item" onClick={() => { const current = marketContext; setMarketContext(null); current.detailAction(); }}>
              <Icon name="plugin" size={13} /><span>{T("查看详情")}</span>
            </button>
            <button className="menu-item" disabled={writesDisabled || marketContext.plugin.loaded === false} onClick={() => { const plugin = marketContext.plugin; setMarketContext(null); void togglePlugin(plugin); }}>
              <span>{marketContext.plugin.enabled ? T("停用") : T("启用")}</span>
            </button>
            <button className="menu-item" disabled={writesDisabled || marketContext.plugin.loaded === false} onClick={() => { const plugin = marketContext.plugin; setMarketContext(null); void reloadPlugin(plugin); }}>
              <Icon name="refresh" size={13} /><span>{T("重新载入")}</span>
            </button>
            <button className="menu-item" onClick={() => { setMarketContext(null); void openPluginsDirectory(); }}>
              <Icon name="folder" size={13} /><span>{T("打开插件目录")}</span>
            </button>
          </>
        )}
      </FloatingMenu>
      <ModalLayer open={Boolean(selectedSkill)} className="skill-detail-mask" onBackdrop={() => setSelectedSkill(null)}>
        {skillModal}
      </ModalLayer>
    </div>
  );
}


