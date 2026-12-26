import { useEffect, useMemo, useRef, useState } from "react";
import Icon, { type IconName } from "../../components/Icon";
import {
  SETTINGS_GROUP_EN, SETTINGS_GROUP_ZH, SETTINGS_PANE_DEFS, matchingSettingsPanes, paneDef,
} from "../../domain/settingsSearch";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import PageContent from "../pages/PageContent";
import { PluginSettingsHeaderActions } from "../pages/SettingsIntegrationPanes";
import PaneSplitter from "./PaneSplitter";
import type { PaneEdgeState } from "./usePaneLayout";

const PANE_ICONS: Record<string, IconName> = {
  General: "gear", Notifications: "bell", Import: "download", Appearance: "sun", Archived: "archive",
  Storage: "database", Config: "sliders", Models: "cpu", Personalization: "user", Memory: "sparkles",
  Shortcuts: "keyboard", Providers: "server", Usage: "chart", Plugins: "plugin", Passwords: "key",
  CloudPc: "cloud", Hooks: "plug", Connections: "plug", CodeReview: "review", Git: "review",
  Audit: "list", Environments: "terminal", Worktrees: "tree",
};

export default function SettingsShell({
  width,
  edge,
}: {
  width: number;
  edge: PaneEdgeState;
}) {
  const lang = useAppStore((state) => state.lang);
  const pane = useAppStore((state) => state.pane);
  const search = useAppStore((state) => state.settingsSearch);
  const showToast = useAppStore((state) => state.showToast);
  const titleRef = useRef<HTMLHeadingElement | null>(null);
  const searchRef = useRef<HTMLInputElement | null>(null);
  const navRef = useRef<HTMLElement | null>(null);
  const contentRef = useRef<HTMLDivElement | null>(null);
  const previousLangRef = useRef(lang);
  const [cardMatchCount, setCardMatchCount] = useState(-1);
  const T = (zh: string) => t(zh, lang);
  const matches = useMemo(() => new Set(matchingSettingsPanes(search)), [search]);
  const firstMatchingPane = SETTINGS_PANE_DEFS.find((definition) => matches.has(definition.pane))?.pane;
  const groups = SETTINGS_GROUP_ZH.map((group, index) => ({
    key: group,
    label: lang === "en" ? SETTINGS_GROUP_EN[index] : group,
  }));

  useEffect(() => {
    if (previousLangRef.current === lang) return;
    previousLangRef.current = lang;
    const state = useAppStore.getState();
    if (state.settingsSearch) state.patch({ settingsSearch: "" });
  }, [lang]);

  useEffect(() => {
    if (document.activeElement === searchRef.current) return;
    const frame = requestAnimationFrame(() => titleRef.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [pane]);

  useEffect(() => {
    const frame = requestAnimationFrame(() => {
      navRef.current?.querySelector<HTMLElement>(".set-row.active")?.scrollIntoView({ block: "nearest" });
    });
    return () => cancelAnimationFrame(frame);
  }, [pane, search]);

  useEffect(() => {
    const query = search.trim().toLowerCase();
    if (query) {
      if (!matches.has(pane) && firstMatchingPane) {
        useAppStore.getState().patch({ pane: firstMatchingPane, lastSettingsPane: firstMatchingPane });
        return;
      }
      const root = contentRef.current;
      if (!root) return;
      let visible = 0;
      for (const card of root.querySelectorAll<HTMLElement>(".set-card")) {
        const cardMatches = (card.textContent ?? "").toLowerCase().includes(query);
        card.hidden = !cardMatches;
        if (cardMatches) visible += 1;
      }
      setCardMatchCount(visible);
      return;
    }
    // No active search: only re-show cards we hid while filtering. A plain pane
    // click (never filtered) stays a no-op -> no DOM pass, no extra re-render.
    if (cardMatchCount >= 0) {
      contentRef.current?.querySelectorAll<HTMLElement>(".set-card[hidden]").forEach((card) => {
        card.hidden = false;
      });
      setCardMatchCount(-1);
    }
  }, [cardMatchCount, firstMatchingPane, lang, matches, pane, search]);

  useEffect(() => {
    type HighlightRegistry = { set: (name: string, value: unknown) => void; delete: (name: string) => void };
    const registry = (globalThis.CSS as unknown as { highlights?: HighlightRegistry } | undefined)?.highlights;
    const HighlightCtor = (globalThis as unknown as { Highlight?: new (...ranges: Range[]) => unknown }).Highlight;
    registry?.delete("kl-settings-search");
    const query = search.trim().toLowerCase();
    const root = contentRef.current;
    if (!query || !registry || !HighlightCtor || !root) return;
    const ranges: Range[] = [];
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        const parent = node.parentElement;
        if (!parent || parent.closest("input,textarea,select,option,script,style,svg,[hidden]")) {
          return NodeFilter.FILTER_REJECT;
        }
        return NodeFilter.FILTER_ACCEPT;
      },
    });
    let node = walker.nextNode();
    while (node) {
      const text = node.nodeValue ?? "";
      const lower = text.toLowerCase();
      let at = lower.indexOf(query);
      while (at >= 0) {
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, at + query.length);
        ranges.push(range);
        at = lower.indexOf(query, at + query.length);
      }
      node = walker.nextNode();
    }
    if (ranges.length > 0) registry.set("kl-settings-search", new HighlightCtor(...ranges));
    return () => registry.delete("kl-settings-search");
  }, [lang, pane, search]);

  const selectPane = (next: typeof pane) => {
    if (next === pane) return;
    const state = useAppStore.getState();
    state.patch({ pane: next, lastSettingsPane: next });
  };

  const definition = paneDef(pane);
  const subtitle = lang === "en" ? definition.subtitleEn : definition.subtitleZh;

  return (
    <div className="settings" role="dialog" aria-label={T("设置")}>
      <nav ref={navRef} className="set-nav" style={{ width }}>
        <button type="button" className="set-back" onClick={() => useAppStore.getState().closeSettings()}>
          <Icon name="back" size={15} />
          <span>{T("返回应用")}</span>
        </button>
        <div className="settings-search-wrap">
          <Icon name="search" size={13} />
          <input
            ref={searchRef}
            id="settings-search"
            className="settings-search"
            value={search}
            placeholder={T("搜索设置")}
            onChange={(event) => useAppStore.getState().patch({ settingsSearch: event.target.value })}
            onKeyDown={(event) => {
              if (event.key === "Escape" && search) {
                event.stopPropagation();
                useAppStore.getState().patch({ settingsSearch: "" });
              }
            }}
          />
          {search && (
            <button className="icon-btn" onClick={() => useAppStore.getState().patch({ settingsSearch: "" })}>
              <Icon name="x" size={10} />
            </button>
          )}
        </div>

        {groups.map((group) => {
          const rows = SETTINGS_PANE_DEFS.filter((definition) => definition.group === group.key && matches.has(definition.pane));
          if (rows.length === 0) return null;
          return (
            <div key={group.key}>
              <div className="set-group-label">{T(group.key)}</div>
              {rows.map((definition) => (
                <button
                  key={definition.pane}
                  className={"set-row" + (pane === definition.pane ? " active" : "")}
                  onClick={() => selectPane(definition.pane)}
                >
                  <Icon name={PANE_ICONS[definition.pane] ?? "sliders"} size={14} />
                  <span>{lang === "en" ? definition.en : definition.zh}</span>
                </button>
              ))}
            </div>
          );
        })}

        {matches.size === 0 && <div className="sb-empty">{T("没有匹配的设置项")}</div>}
      </nav>
      <PaneSplitter side="settings" edge={edge} title={T("拖动调整设置侧边栏")} />
      <div className="set-main">
        <div ref={contentRef} className="set-content">
          <div className="set-content-head">
            <div>
              <h1 ref={titleRef} tabIndex={-1}>{lang === "en" ? definition.en : definition.zh}</h1>
              {subtitle && <p>{subtitle}</p>}
            </div>
            <div className="set-content-head-actions">
              {pane === "Plugins" && <PluginSettingsHeaderActions T={T} showToast={showToast} />}
            </div>
          </div>
          <div key={pane} className="settings-pane-content">
            {search.trim() && cardMatchCount === 0 && <div className="sb-empty">{T("没有匹配的设置项")}</div>}
            <PageContent />
          </div>
        </div>
      </div>
    </div>
  );
}

