import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import HighlightText from "../../components/HighlightText";
import Icon from "../../components/Icon";
import TerminalPanel from "../../components/Terminal";
import { openExternal } from "../../core";
import {
  browserDisplayAddress, buildBrowserSuggestions, parseBrowserAddress, snapshotBrowserRecents,
  type BrowserSuggestion,
} from "../../domain/browser";
import { t, type Lang } from "../../i18n";
import { errText, type RightPanelTab } from "../../lib/model";
import { useAppStore } from "../../state/appStore";
import {
  activateRightTab, closeRightTab, navigateTab, openBrowserTab,
  openTerminalTab, reloadBrowser, updateRightTab,
} from "../app/actions/rightPanelActions";
import FloatingMenu from "./FloatingMenu";

export interface RightPanelProps {
  panelVisible: boolean;
  renderedExtent: number;
  position: "right" | "bottom";
  browserHostRef: RefObject<HTMLDivElement | null>;
}

const SHELLS = [
  { id: "powershell", label: "PowerShell" },
  { id: "cmd", label: "命令提示符" },
  { id: "git-bash", label: "Git Bash" },
];

function BrowserPane({
  tab,
  hostRef,
  lang,
  T,
}: {
  tab: RightPanelTab;
  hostRef: RefObject<HTMLDivElement | null>;
  lang: Lang;
  T: (zh: string) => string;
}) {
  const workspace = useAppStore((state) => state.workspace);
  const home = useAppStore((state) => state.home);
  const [address, setAddress] = useState(() => browserDisplayAddress(tab.url));
  const [suggestions, setSuggestions] = useState<BrowserSuggestion[]>([]);
  const [suggestionIndex, setSuggestionIndex] = useState(-1);
  const [addressAnchor, setAddressAnchor] = useState<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const clearSuggestions = () => {
    setSuggestions([]);
    setSuggestionIndex(-1);
  };

  const refreshSuggestions = (input: string) => {
    setSuggestions(buildBrowserSuggestions(input, snapshotBrowserRecents(), workspace || home));
    setSuggestionIndex(-1);
  };

  useEffect(() => {
    setAddress(browserDisplayAddress(tab.url));
    clearSuggestions();
  }, [tab.id]);

  useEffect(() => {
    if (document.activeElement !== inputRef.current) setAddress(browserDisplayAddress(tab.url));
  }, [tab.url]);

  const submit = () => {
    const target = parseBrowserAddress(address, workspace || home);
    if (!target) return;
    clearSuggestions();
    if (tab.url === target.url) {
      void reloadBrowser(tab.id);
    } else {
      navigateTab(tab.id, address);
    }
    setAddress(browserDisplayAddress(target.url));
  };

  const commitSuggestion = (suggestion: BrowserSuggestion) => {
    clearSuggestions();
    const input = suggestion.kind === "search" ? suggestion.text : suggestion.url;
    navigateTab(tab.id, input);
    setAddress(suggestion.kind === "search" ? suggestion.text : browserDisplayAddress(suggestion.url));
    inputRef.current?.focus();
  };

  const moveSuggestion = (delta: number) => {
    if (suggestions.length === 0) return;
    setSuggestionIndex((current) => current < 0
      ? (delta > 0 ? 0 : suggestions.length - 1)
      : (current + delta + suggestions.length) % suggestions.length);
  };

  const suggestionLabel = (suggestion: BrowserSuggestion): string => {
    if (suggestion.kind === "search") return t("搜索“{0}”", lang, [suggestion.text]);
    if (suggestion.kind === "open") return t("打开 {0}", lang, [suggestion.label]);
    return suggestion.label;
  };

  return (
    <div className="browser-host">
      <div className="browser-address" ref={setAddressAnchor}>
        <Icon name="search" size={16} />
        <input
          ref={inputRef}
          id="browser-address"
          value={address}
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={suggestions.length > 0}
          placeholder={T("搜索或输入网址、路径")}
          aria-label={T("地址")}
          onChange={(event) => {
            const next = event.target.value;
            setAddress(next);
            refreshSuggestions(next);
          }}
          onFocus={() => {
            if (address.trim()) refreshSuggestions(address);
          }}
          onKeyDown={(event) => {
            if (suggestions.length > 0) {
              if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                event.preventDefault();
                moveSuggestion(event.key === "ArrowDown" ? 1 : -1);
                return;
              }
              if (event.key === "Enter" && suggestionIndex >= 0) {
                event.preventDefault();
                commitSuggestion(suggestions[suggestionIndex]);
                return;
              }
              if (event.key === "Escape") {
                event.preventDefault();
                clearSuggestions();
                return;
              }
              if (event.key === "Tab") clearSuggestions();
            }
            if (event.key === "Escape") {
              event.preventDefault();
              clearSuggestions();
              setAddress(browserDisplayAddress(tab.url));
              return;
            }
            if (event.key === "Enter") {
              event.preventDefault();
              submit();
            }
          }}
        />
        {tab.loading && <span className="browser-loading-label">{T("加载中…")}</span>}
      </div>
      <FloatingMenu
        open={suggestions.length > 0}
        anchor={addressAnchor}
        onClose={clearSuggestions}
        className="browser-suggest-pop"
        placement="below-start"
        role="listbox"
      >
        <div className="browser-suggest-list">
          {suggestions.map((suggestion, index) => (
            <button
              key={`${suggestion.kind}-${suggestion.url}-${index}`}
              type="button"
              className={"browser-suggest-row" + (index === suggestionIndex ? " selected" : "")}
              role="option"
              aria-selected={index === suggestionIndex}
              onMouseEnter={() => setSuggestionIndex(index)}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => commitSuggestion(suggestion)}
            >
              <span className="browser-suggest-label"><HighlightText text={suggestionLabel(suggestion)} query={address} /></span>
              {suggestion.detail && <span className="browser-suggest-detail"><HighlightText text={suggestion.detail} query={address} /></span>}
            </button>
          ))}
        </div>
      </FloatingMenu>
      <div className="browser-view" ref={hostRef}>
        {tab.browserError ? (
          <div className="browser-error-panel" role="alert">
            <p>{tab.browserError}</p>
            <button
              className="small-btn"
              disabled={!tab.url}
              onClick={() => {
                if (!tab.url) return;
                void openExternal(tab.url).catch((error) => {
                  useAppStore.getState().showToast(errText(error), true);
                });
              }}
            >{T("在系统浏览器打开")}</button>
          </div>
        ) : !tab.url && (
          <div className="browser-home">
            <span className="browser-home-label">{T("打开")}</span>
            <button
              className="browser-terminal-open-card"
              title={T("终端")}
              aria-label={T("终端")}
              onClick={() => openTerminalTab()}
            >
              <Icon name="terminal" size={16} />
              <span>{T("终端")}</span>
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

export default function RightPanel({
  panelVisible,
  renderedExtent,
  position,
  browserHostRef,
}: RightPanelProps) {
  const lang = useAppStore((state) => state.lang);
  const tabs = useAppStore((state) => state.rightTabs);
  const activeTabId = useAppStore((state) => state.activeRightTabId);
  const workspace = useAppStore((state) => state.workspace);
  const home = useAppStore((state) => state.home);
  const terminalShell = useAppStore((state) => state.terminalShell);
  const theme = useAppStore((state) => state.effectiveTheme);
  const rightOpen = useAppStore((state) => state.rightOpen);
  const activeTab = tabs.find((tab) => tab.id === activeTabId) ?? tabs[0] ?? null;
  const T = (zh: string) => t(zh, lang);

  useEffect(() => {
    if (!panelVisible || !rightOpen) return;
    if (tabs.length === 0) openBrowserTab();
    else if (!tabs.some((tab) => tab.id === activeTabId)) {
      useAppStore.getState().patch({ activeRightTabId: tabs[0].id });
    }
  }, [activeTabId, panelVisible, rightOpen, tabs]);

  const shells = useMemo(() => {
    const localized = SHELLS.map((item) => ({ ...item, label: T(item.label) }));
    if (!terminalShell || localized.some((item) => item.id === terminalShell)) return localized;
    return [...localized, { id: terminalShell, label: terminalShell }];
  }, [lang, terminalShell]);

  const panelStyle = position === "right"
    ? { width: renderedExtent, display: panelVisible ? "flex" : "none" }
    : { height: renderedExtent, display: panelVisible ? "flex" : "none" };

  return (
    <aside
      className={`right-panel dock-panel ${position === "right" ? "right-dock" : "bottom-dock"}`}
      style={panelStyle}
      aria-hidden={!panelVisible}
    >
      <div className="rp-inner">
        <div className="rp-head">
          <div className="rp-tabs" role="tablist" aria-label={T("面板")}>
            {tabs.map((tab) => {
              const active = tab.id === activeTabId;
              const title = tab.kind === "browser" ? (tab.url ? tab.title : T("新标签页")) : tab.title;
              return (
                <div key={tab.id} className={"panel-tab" + (active ? " active" : "")}>
                  <span className="panel-tab-icon">
                    <Icon name={tab.kind === "browser" ? "globe" : "terminal"} size={11} />
                  </span>
                  <button
                    className="panel-tab-title"
                    role="tab"
                    aria-selected={active}
                    title={title}
                    onClick={() => activateRightTab(tab.id)}
                  >{title}</button>
                  <button
                    className="panel-tab-close"
                    title={T("关闭")}
                    aria-label={T("关闭")}
                    onClick={(event) => { event.stopPropagation(); closeRightTab(tab.id); }}
                  ><Icon name="x" size={8} /></button>
                </div>
              );
            })}
          </div>
          <div className="rp-head-actions">
            <button
              className="icon-btn rp-action"
              title={T("新建")}
              aria-label={T("新建")}
              onClick={() => openBrowserTab()}
            ><Icon name="plus" size={12} /></button>
            <button
              className="icon-btn rp-action"
              title={T("终端")}
              aria-label={T("终端")}
              onClick={() => openTerminalTab()}
            ><Icon name="terminal" size={12} /></button>
          </div>
        </div>

        <div className="rp-body">
          {tabs.filter((tab) => tab.kind === "terminal").map((tab) => (
            <div
              key={tab.id}
              className="rp-terminal"
              style={{ display: tab.id === activeTabId ? "flex" : "none" }}
            >
              <TerminalPanel
                sessionKey={tab.id}
                cwd={tab.cwd || workspace || home}
                showToolbar
                dark={theme !== "light"}
                shell={tab.shell || terminalShell}
                shells={shells}
                onShellChange={(shell) => {
                  updateRightTab(tab.id, { shell });
                  useAppStore.getState().patch({ terminalShell: shell });
                }}
                labels={{ shell: T("终端"), clear: T("清空"), copy: T("复制"), restart: T("重启") }}
                shellTitle={T("本地终端是用户自己的交互 Shell，不由 KL Core 的沙箱、审批或审计保护。")}
              />
            </div>
          ))}
          {activeTab?.kind === "browser" && (
            <BrowserPane key={activeTab.id} tab={activeTab} hostRef={browserHostRef} lang={lang} T={T} />
          )}
        </div>
      </div>
    </aside>
  );
}

