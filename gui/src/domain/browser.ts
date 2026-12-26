export type BrowserTargetKind = "url" | "file" | "search";

export interface BrowserTarget {
  kind: BrowserTargetKind;
  url: string;
  address: string;
}

export const BROWSER_SEARCH_PREFIX = "https://cn.bing.com/search?q=";

function fileUrl(path: string): string {
  let normalized = path.replace(/\\/g, "/");
  if (/^[A-Za-z]:\//.test(normalized)) normalized = "/" + normalized;
  if (!normalized.startsWith("/")) normalized = "/" + normalized;
  return "file://" + encodeURI(normalized).replace(/#/g, "%23").replace(/\?/g, "%3F");
}

function looksLikeLocalPath(text: string): boolean {
  return text.startsWith("/")
    || text.startsWith("\\\\")
    || text.startsWith("./")
    || text.startsWith(".\\")
    || text.startsWith("~/")
    || text.startsWith("~\\")
    || /^[A-Za-z]:[\\/]/.test(text);
}

function looksLikeHost(text: string): boolean {
  if (/\s/.test(text) || text.includes("/") || text.includes("\\")) return false;
  const host = text.split(":")[0].toLowerCase();
  return host === "localhost"
    || host === "127.0.0.1"
    || host.startsWith("www.")
    || host.includes(".");
}

function hostUrl(text: string): string {
  const local = /^(localhost|127\.0\.0\.1)(:|$)/i.test(text);
  return `${local ? "http" : "https"}://${text}`;
}

/** Converts address-bar text into a web URL, local file URL, or web search. */
export function parseBrowserAddress(input: string, workspacePath = ""): BrowserTarget | null {
  const text = input.trim();
  if (!text) return null;

  if (/^(https?|file):\/\//i.test(text)) {
    try {
      const url = new URL(text);
      if (url.protocol === "http:" || url.protocol === "https:" || url.protocol === "file:") {
        return { kind: url.protocol === "file:" ? "file" : "url", url: url.href, address: text };
      }
    } catch {
      // Fall through to search.
    }
  }

  if (looksLikeLocalPath(text)) {
    let path = text;
    if (text.startsWith("~/") || text.startsWith("~\\")) {
      if (workspacePath) path = workspacePath.replace(/[/\\]+$/, "") + text.slice(1);
    }
    return { kind: "file", url: fileUrl(path), address: text };
  }

  if (looksLikeHost(text)) {
    try {
      return { kind: "url", url: new URL(hostUrl(text)).href, address: text };
    } catch {
      // Fall through to search.
    }
  }

  return {
    kind: "search",
    url: BROWSER_SEARCH_PREFIX + encodeURIComponent(text),
    address: text,
  };
}

export function browserDisplayAddress(url: string | undefined, fallback = ""): string {
  if (!url) return fallback;
  try {
    const parsed = new URL(url);
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return parsed.href === "https://example.com/" ? fallback : parsed.href;
    }
    if (parsed.protocol === "file:") return decodeURIComponent(parsed.pathname);
    return parsed.href;
  } catch {
    return fallback;
  }
}

export function browserTabTitle(url: string | undefined, fallback = "新标签页"): string {
  if (!url) return fallback;
  try {
    const parsed = new URL(url);
    if (parsed.protocol === "file:") {
      const name = decodeURIComponent(parsed.pathname).split(/[/\\]/).filter(Boolean).pop();
      return name || fallback;
    }
    return parsed.host || fallback;
  } catch {
    return fallback;
  }
}

/** CEF safe label for one browser tab (ASCII, <= 64 chars). */
export function browserLabel(tabId: string): string {
  const suffix = tabId.replace(/[^A-Za-z0-9_-]/g, "-").replace(/^-+|-+$/g, "");
  const label = suffix.startsWith("browser") ? suffix : `browser-${suffix || "tab"}`;
  return label.slice(0, 64);
}

export type BrowserSuggestionKind = "search" | "open" | "recent";

export interface BrowserRecentPage {
  url: string;
  title?: string;
}

export interface BrowserSuggestion {
  kind: BrowserSuggestionKind;
  label: string;
  detail: string;
  url: string;
  text: string;
}

const MAX_BROWSER_RECENTS = 20;
const browserRecents: BrowserRecentPage[] = [];

function urlHost(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return "";
  }
}

function actionDisplay(target: BrowserTarget): string {
  return target.kind === "file" ? target.address : target.url;
}

/** Local, network-free address-bar suggestions: one action row plus matching recents. */
export function buildBrowserSuggestions(
  input: string,
  recents: BrowserRecentPage[],
  workspacePath = "",
  limit = 7,
): BrowserSuggestion[] {
  const text = input.trim();
  if (!text || limit <= 0) return [];
  const target = parseBrowserAddress(text, workspacePath);
  if (!target) return [];
  const suggestions: BrowserSuggestion[] = [{
    kind: target.kind === "search" ? "search" : "open",
    label: target.kind === "search" ? text : actionDisplay(target),
    detail: urlHost(target.url),
    url: target.url,
    text,
  }];
  for (const page of recents) {
    if (suggestions.length >= limit) break;
    if (suggestions.some((item) => item.url === page.url)) continue;
    const needle = text.toLowerCase();
    const titleMatches = (page.title ?? "").toLowerCase().includes(needle);
    const urlMatches = page.url.toLowerCase().includes(needle);
    if (!titleMatches && !urlMatches) continue;
    suggestions.push({
      kind: "recent",
      label: page.title?.trim() || page.url,
      detail: urlHost(page.url),
      url: page.url,
      text: page.url,
    });
  }
  return suggestions;
}

/** In-memory recent pages shared by all right-panel browser tabs. */
export function rememberBrowserRecent(url: string | undefined, title?: string | null): void {
  if (!url) return;
  let normalized: string;
  try {
    const parsed = new URL(url);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return;
    normalized = parsed.href;
  } catch {
    return;
  }
  const existing = browserRecents.find((page) => page.url.toLowerCase() === normalized.toLowerCase());
  const finalTitle = title?.trim() || existing?.title;
  const index = browserRecents.findIndex((page) => page.url.toLowerCase() === normalized.toLowerCase());
  if (index >= 0) browserRecents.splice(index, 1);
  browserRecents.unshift({ url: normalized, title: finalTitle });
  if (browserRecents.length > MAX_BROWSER_RECENTS) browserRecents.length = MAX_BROWSER_RECENTS;
}

export function snapshotBrowserRecents(): BrowserRecentPage[] {
  return browserRecents.map((page) => ({ ...page }));
}

export function clearBrowserRecents(): void {
  browserRecents.length = 0;
}
