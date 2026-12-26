import { useEffect, useRef } from "react";
import type { RefObject } from "react";
import {
  browserClose, browserOpen, browserSetBounds, browserSetVisible, onBrowserError, onBrowserLoading,
  onBrowserNavigation, onBrowserTitle,
} from "../../core";
import { browserLabel } from "../../domain/browser";
import { useAppStore } from "../../state/appStore";
import {
  applyBrowserError, applyBrowserLoading, applyBrowserNavigation, applyBrowserTitle, refreshBrowserHistory,
} from "../app/actions/rightPanelActions";

const OVERLAY_SELECTORS = [
  ".settings",
  ".modal-mask",
  ".menu-pop",
  ".menu-sub",
  ".composer-suggestions",
  ".sidebar-preview",
  ".toast",
  ".ruler-preview",
].join(",");

function intersects(a: DOMRect, b: DOMRect): boolean {
  return a.left < b.right - 1 && a.right > b.left + 1 && a.top < b.bottom - 1 && a.bottom > b.top + 1;
}

function overlayCoversHost(hostRect: DOMRect): boolean {
  for (const element of document.querySelectorAll<HTMLElement>(OVERLAY_SELECTORS)) {
    const style = getComputedStyle(element);
    if (style.display === "none" || style.visibility === "hidden" || Number(style.opacity) === 0) continue;
    const rect = element.getBoundingClientRect();
    if (rect.width > 0 && rect.height > 0 && intersects(hostRect, rect)) return true;
  }
  return false;
}

/**
 * Keeps each browser tab in its own CEF child webview and mirrors the active
 * HTML host rectangle into physical pixels. Native child webviews always draw
 * above DOM, so any overlapping overlay hides the child rather than painting
 * underneath it.
 */
export function useBrowserSurface(
  hostRef: RefObject<HTMLDivElement | null>,
  blocked: boolean,
): void {
  const rightOpen = useAppStore((state) => state.rightOpen);
  const page = useAppStore((state) => state.page);
  const terminalPosition = useAppStore((state) => state.terminalPosition);
  const activeTabId = useAppStore((state) => state.activeRightTabId);
  const tabs = useAppStore((state) => state.rightTabs);
  const activeTab = tabs.find((tab) => tab.id === activeTabId && tab.kind === "browser");
  const activeUrl = activeTab?.url ?? "";
  const activeLabel = activeTab ? browserLabel(activeTab.id) : "";
  const activeNavigationId = activeTab?.navigationId ?? 0;
  const activeError = activeTab?.browserError ?? "";

  const openedRef = useRef(new Map<string, number>());
  const visibleRef = useRef(new Set<string>());
  const runRef = useRef(0);

  useEffect(() => {
    let disposed = false;
    const unlisten: Array<() => void> = [];
    const keep = (fn: () => void) => {
      if (disposed) fn();
      else unlisten.push(fn);
    };
    const tabForLabel = (label: string): string | null => {
      const state = useAppStore.getState();
      const tab = state.rightTabs.find((item) => item.kind === "browser" && browserLabel(item.id) === label);
      return tab?.id ?? null;
    };
    const scheduleHistory = (id: string) => {
      globalThis.setTimeout(() => {
        if (!disposed) void refreshBrowserHistory(id);
      }, 120);
    };
    void onBrowserNavigation((event) => {
      if (disposed) return;
      const id = tabForLabel(event.label);
      if (!id) return;
      applyBrowserNavigation(id, event.url);
      scheduleHistory(id);
    }).then(keep).catch(() => undefined);
    void onBrowserTitle((event) => {
      if (disposed) return;
      const id = tabForLabel(event.label);
      if (id) applyBrowserTitle(id, event.title);
    }).then(keep).catch(() => undefined);
    void onBrowserLoading((event) => {
      if (disposed) return;
      const id = tabForLabel(event.label);
      if (id) applyBrowserLoading(id, event.loading);
    }).then(keep).catch(() => undefined);
    void onBrowserError((event) => {
      if (disposed) return;
      const id = tabForLabel(event.label);
      if (id) applyBrowserError(id, event.url);
    }).then(keep).catch(() => undefined);
    return () => {
      disposed = true;
      for (const fn of unlisten) fn();
    };
  }, []);

  useEffect(() => {
    const live = new Set(tabs.filter((tab) => tab.kind === "browser").map((tab) => browserLabel(tab.id)));
    for (const label of [...openedRef.current.keys()]) {
      if (live.has(label)) continue;
      openedRef.current.delete(label);
      visibleRef.current.delete(label);
      void browserSetVisible(false, label).catch(() => undefined);
      void browserClose(label).catch(() => undefined);
    }
  }, [tabs]);

  useEffect(() => () => {
    runRef.current += 1;
    const labels = [...visibleRef.current];
    visibleRef.current.clear();
    for (const label of labels) void browserSetVisible(false, label).catch(() => undefined);
  }, []);

  useEffect(() => {
    let cancelled = false;
    let frame = 0;
    const host = hostRef.current;
    const panel = host?.closest<HTMLElement>(".dock-panel") ?? null;

    const hideVisible = async (except = ""): Promise<void> => {
      for (const label of [...visibleRef.current]) {
        if (label === except) continue;
        visibleRef.current.delete(label);
        await browserSetVisible(false, label).catch(() => undefined);
      }
    };

    const sync = async (): Promise<void> => {
      if (cancelled) return;
      const runId = ++runRef.current;
      const current = () => !cancelled && runRef.current === runId;
      const liveHost = hostRef.current;
      if (page !== "chat" || !rightOpen || blocked || activeError || !activeLabel || !activeUrl || !liveHost || !liveHost.isConnected) {
        await hideVisible();
        return;
      }
      const rawRect = liveHost.getBoundingClientRect();
      if (!current() || overlayCoversHost(rawRect)) {
        await hideVisible();
        return;
      }
      const clip = panel?.getBoundingClientRect();
      const left = clip ? Math.max(rawRect.left, clip.left) : rawRect.left;
      const top = clip ? Math.max(rawRect.top, clip.top) : rawRect.top;
      const right = clip ? Math.min(rawRect.right, clip.right) : rawRect.right;
      const bottom = clip ? Math.min(rawRect.bottom, clip.bottom) : rawRect.bottom;
      const width = Math.max(0, right - left);
      const height = Math.max(0, bottom - top);
      if (width < 20 || height < 20) {
        await hideVisible();
        return;
      }

      await hideVisible(activeLabel);
      if (!current()) return;
      const dpr = window.devicePixelRatio || 1;
      const bounds = { x: left * dpr, y: top * dpr, width: width * dpr, height: height * dpr };
      const appliedNavigation = openedRef.current.get(activeLabel);
      try {
        if (appliedNavigation === undefined || appliedNavigation !== activeNavigationId) {
          openedRef.current.set(activeLabel, activeNavigationId);
          await browserOpen(activeUrl, bounds, activeLabel);
          if (!current()) {
            await browserSetVisible(false, activeLabel).catch(() => undefined);
            return;
          }
          visibleRef.current.add(activeLabel);
        } else {
          await browserSetBounds(bounds, activeLabel);
          if (!current()) return;
          await browserSetVisible(true, activeLabel);
          if (!current()) {
            await browserSetVisible(false, activeLabel).catch(() => undefined);
            return;
          }
          visibleRef.current.add(activeLabel);
        }
      } catch (error) {
        openedRef.current.delete(activeLabel);
        visibleRef.current.delete(activeLabel);
        if (current()) {
          const message = error instanceof Error ? error.message : String(error);
          useAppStore.getState().updateRightTab(activeTabId, { loading: false, browserError: message || "load_failed" });
          useAppStore.getState().showToast(message, true);
        }
      }
    };

    const schedule = () => {
      if (frame) cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        frame = 0;
        void sync();
      });
    };

    schedule();
    const resizeObserver = typeof ResizeObserver !== "undefined" ? new ResizeObserver(schedule) : null;
    if (host) resizeObserver?.observe(host);
    if (panel) resizeObserver?.observe(panel);
    const mutationObserver = typeof MutationObserver !== "undefined"
      ? new MutationObserver(schedule)
      : null;
    mutationObserver?.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style", "hidden"] });
    window.addEventListener("resize", schedule);
    return () => {
      cancelled = true;
      if (frame) cancelAnimationFrame(frame);
      resizeObserver?.disconnect();
      mutationObserver?.disconnect();
      window.removeEventListener("resize", schedule);
    };
  }, [activeError, activeLabel, activeNavigationId, activeUrl, activeTabId, blocked, hostRef, page, rightOpen, terminalPosition]);
}
