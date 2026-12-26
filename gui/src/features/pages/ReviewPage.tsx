import { useEffect, useMemo, useState } from "react";
import Icon from "../../components/Icon";
import SearchField from "../../components/SearchField";
import { openExternal, prList, type PrItem } from "../../core";
import { t } from "../../i18n";
import type { ReviewPrState } from "../../lib/uiState";
import { useAppStore } from "../../state/appStore";

interface ReviewEntry {
  key: string;
  number: number;
  title: string;
  meta: string;
  url: string;
  isDraft: boolean;
  author?: string;
  persisted?: ReviewPrState;
}

function parsePullUrl(value: string): Omit<ReviewPrState, "id" | "title" | "createdAt"> | null {
  let candidate = value.trim();
  if (!candidate) return null;
  if (!candidate.includes("://")) candidate = `https://${candidate}`;
  try {
    const parsed = new URL(candidate);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    const segments = parsed.pathname.split("/").filter(Boolean);
    if (segments.length < 4 || segments[2].toLowerCase() !== "pull") return null;
    const number = Number(segments[3]);
    if (!Number.isInteger(number) || number <= 0) return null;
    const owner = segments[0];
    const repo = segments[1];
    return { owner, repo, number, url: `${parsed.protocol}//${parsed.host}/${owner}/${repo}/pull/${number}` };
  } catch {
    return null;
  }
}

function looksLikeLink(value: string): boolean {
  const text = value.trim();
  if (!text) return false;
  if (text.includes("://") || text.toLowerCase().startsWith("www.")) return true;
  const slash = text.indexOf("/");
  return slash > 0 && text.slice(0, slash).includes(".");
}

function pullMeta(url: string, number: number, author?: string): string {
  try {
    const segments = new URL(url).pathname.split("/").filter(Boolean);
    if (segments.length >= 2) return `${segments[0]}/${segments[1]} · #${number}`;
  } catch {
    // Fall back to the author when the URL is not parseable.
  }
  return author ? `${author} · #${number}` : `#${number}`;
}

export default function ReviewPage() {
  const lang = useAppStore((state) => state.lang);
  const workspace = useAppStore((state) => state.workspace);
  const home = useAppStore((state) => state.home);
  const connected = useAppStore((state) => state.connected);
  const reviewPrs = useAppStore((state) => state.reviewPrs);
  const activeWorkspace = workspace || home;
  const [remotePrs, setRemotePrs] = useState<PrItem[]>([]);
  const [search, setSearch] = useState("");
  const [linkError, setLinkError] = useState("");
  const [mineOpen, setMineOpen] = useState(false);
  const [teamOpen, setTeamOpen] = useState(false);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const T = (zh: string) => t(zh, lang);

  useEffect(() => {
    let cancelled = false;
    if (!connected || !activeWorkspace) {
      setRemotePrs([]);
      return;
    }
    void prList(activeWorkspace)
      .then((items) => { if (!cancelled) setRemotePrs(items); })
      .catch(() => { if (!cancelled) setRemotePrs([]); });
    return () => { cancelled = true; };
  }, [activeWorkspace, connected]);

  const entries = useMemo<ReviewEntry[]>(() => {
    const result: ReviewEntry[] = [];
    const seen = new Set<string>();
    for (const pr of reviewPrs) {
      seen.add(pr.url.toLowerCase());
      result.push({
        key: `saved:${pr.id}`,
        number: pr.number,
        title: pr.title.trim() || `${pr.repo}#${pr.number}`,
        meta: `${pr.owner}/${pr.repo} · #${pr.number}`,
        url: pr.url,
        isDraft: false,
        persisted: pr,
      });
    }
    for (const pr of remotePrs) {
      if (seen.has(pr.url.toLowerCase())) continue;
      const parsed = parsePullUrl(pr.url);
      result.push({
        key: `remote:${pr.number}:${pr.url}`,
        number: pr.number,
        title: pr.title.trim() || (parsed ? `${parsed.repo}#${pr.number}` : `#${pr.number}`),
        meta: pullMeta(pr.url, pr.number, pr.author?.login),
        url: pr.url,
        isDraft: pr.isDraft,
        author: pr.author?.login,
      });
    }
    return result;
  }, [remotePrs, reviewPrs]);

  const query = search.trim().toLowerCase();
  const filtered = useMemo(() => entries.filter((entry) => !query
    || entry.title.toLowerCase().includes(query)
    || entry.meta.toLowerCase().includes(query)
    || String(entry.number).includes(query)
    || entry.url.toLowerCase().includes(query)), [entries, query]);
  const selected = entries.find((entry) => entry.key === selectedKey) ?? null;

  const submitSearch = (): void => {
    const text = search.trim();
    if (!text) return;
    const parsed = parsePullUrl(text);
    if (!parsed) {
      setLinkError(looksLikeLink(text) ? T("不是有效的 Pull Request 链接") : "");
      return;
    }
    setLinkError("");
    const existing = entries.find((entry) => entry.url.toLowerCase() === parsed.url.toLowerCase());
    if (existing) {
      setSelectedKey(existing.key);
      setSearch("");
      return;
    }
    const item: ReviewPrState = {
      id: `pr-${Date.now().toString(36)}`,
      ...parsed,
      title: `${parsed.repo}#${parsed.number}`,
      createdAt: new Date().toISOString(),
    };
    const state = useAppStore.getState();
    state.patch({ reviewPrs: [item, ...state.reviewPrs] });
    setSelectedKey(`saved:${item.id}`);
    setSearch("");
  };

  const removeSaved = (entry: ReviewEntry): void => {
    if (!entry.persisted) return;
    const state = useAppStore.getState();
    state.patch({ reviewPrs: state.reviewPrs.filter((item) => item.id !== entry.persisted?.id) });
    if (selectedKey === entry.key) setSelectedKey(null);
  };

  const allExpanded = mineOpen && teamOpen;
  const toggleAllGroups = (): void => {
    const next = !allExpanded;
    setMineOpen(next);
    setTeamOpen(next);
  };
  const toggleMine = (): void => {
    const next = !mineOpen;
    setMineOpen(next);
    if (next) setTeamOpen(false);
  };
  const toggleTeam = (): void => {
    const next = !teamOpen;
    setTeamOpen(next);
    if (next) setMineOpen(false);
  };

  return (
    <div className="review-layout">
      <aside className="review-list">
        <div className="review-list-head">
          <h1>{T("代码审查")}</h1>
          <button
            className="icon-btn review-toggle-all"
            title={T("展开或收起分组")}
            aria-label={T("展开或收起分组")}
            onClick={toggleAllGroups}
          >
            <Icon name="switchOrders" size={14} />
          </button>
        </div>

        <div className="review-search-wrap">
          <SearchField
            className="review-search"
            value={search}
            onChange={(value) => { setSearch(value); setLinkError(""); }}
            placeholder={T("搜索或粘贴 Pull Request 链接")}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                submitSearch();
              }
            }}
          />
          {linkError && <div className="review-link-error">{linkError}</div>}
        </div>

        <div className="page-scroll review-list-scroll">
          <div className="review-groups">
            <section className="review-group">
              <button
                className="review-group-toggle"
                aria-expanded={mineOpen}
                onClick={toggleMine}
              >
                <span>{T("我创建的")}</span>
                <Icon name={mineOpen ? "chevD" : "chevR"} size={10} />
              </button>
              {mineOpen && <div className="review-empty-row">{T("没有 Pull Request")}</div>}
            </section>

            <section className="review-group">
              <div className="review-group-label">{T("待我审查")}</div>
              {filtered.length === 0 && <div className="review-empty-row">{T("没有 Pull Request")}</div>}
              {filtered.length > 0 && (
                <div className="review-pr-list">
                  {filtered.map((entry) => (
                    <div key={entry.key} className={"review-pr-row" + (selectedKey === entry.key ? " active" : "")}>
                      <button className="review-pr-body" onClick={() => setSelectedKey(entry.key)}>
                        <span className="review-pr-title">
                          {entry.title}{entry.isDraft ? " (draft)" : ""}
                        </span>
                        <span className="review-pr-meta">{entry.meta}</span>
                      </button>
                      {entry.persisted && (
                        <button
                          className="icon-btn review-pr-remove"
                          title={T("移除")}
                          aria-label={T("移除")}
                          onClick={() => removeSaved(entry)}
                        >
                          <Icon name="x" size={11} />
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </section>

            <section className="review-group">
              <button
                className="review-group-toggle"
                aria-expanded={teamOpen}
                onClick={toggleTeam}
              >
                <span>{T("需要我的团队审查")}</span>
                <Icon name={teamOpen ? "chevD" : "chevR"} size={10} />
              </button>
              {teamOpen && <div className="review-empty-row">{T("没有 Pull Request")}</div>}
            </section>
          </div>
        </div>
      </aside>

      <section className="review-detail">
        {selected ? (
          <div className="review-selected">
            <div className="review-selected-meta">
              {selected.meta}{selected.isDraft ? " · draft" : ""}
            </div>
            <h2>{selected.title}</h2>
            <button
              className="review-selected-url"
              title={selected.url}
              onClick={() => void openExternal(selected.url).catch(() => undefined)}
            >
              {selected.url}
            </button>
            <div className="review-selected-actions">
              <button
                className="save-light pill"
                onClick={() => void openExternal(selected.url).catch(() => undefined)}
              >
                {T("在浏览器中打开")}
              </button>
              {selected.persisted && (
                <button className="subtle-btn" onClick={() => removeSaved(selected)}>{T("移除")}</button>
              )}
            </div>
          </div>
        ) : (
          <div className="review-empty-detail">
            <Icon name="reviewEmpty" size={22} strokeWidth={1.5} />
            <h2>{T("选择一个拉取请求")}</h2>
            <p>{T("从侧边栏选择一个拉取请求，以审查其更改")}</p>
          </div>
        )}
      </section>
    </div>
  );
}