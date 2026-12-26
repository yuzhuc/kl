import { useEffect, useRef, useState } from "react";
import { Terminal as XTerm } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { CODE_FONTS, FONT_WEIGHTS } from "../domain/appearance";
import { t } from "../i18n";
import { useAppStore } from "../state/appStore";
import {
  acquireTerminalSession, resizeTerminalSession, restartTerminalSession,
  subscribeTerminalSession, writeTerminalSession,
} from "./terminalSessionCache";

interface TerminalLabels {
  shell: string;
  clear: string;
  copy: string;
  restart: string;
}

export interface TerminalShellOption {
  id: string;
  label: string;
}

const DARK_TERMINAL_THEME = {
  background: "#0F0F11", foreground: "#E3E4E6", cursor: "#4D9FFF", selectionBackground: "#4D9FFF55",
  black: "#3B3B3B", red: "#E36B6B", green: "#7FBF8F", yellow: "#DC9F5B",
  blue: "#7EA7E8", magenta: "#C58AF9", cyan: "#6FD3D3", white: "#D4D4D8",
  brightBlack: "#7E7F82", brightRed: "#FF8A8A", brightGreen: "#A3E3B0", brightYellow: "#F0C27A",
  brightBlue: "#A9C7FF", brightMagenta: "#DDB0FF", brightCyan: "#9DEBEB", brightWhite: "#FFFFFF",
};

function currentTerminalFont() {
  const state = useAppStore.getState();
  return {
    fontFamily: CODE_FONTS[Math.max(0, Math.min(CODE_FONTS.length - 1, state.codeFontIndex))],
    fontSize: Math.max(9, Math.min(20, state.codeFontSize)),
    fontWeight: FONT_WEIGHTS[Math.max(0, Math.min(FONT_WEIGHTS.length - 1, state.codeFontWeightIndex))],
  };
}

const LIGHT_TERMINAL_THEME = {
  background: "#FFFFFF", foreground: "#1B1C1E", cursor: "#2563EB", selectionBackground: "#BFD3FF33",
  black: "#1B1C1E", red: "#B42318", green: "#1E7A45", yellow: "#8A5A00",
  blue: "#2563EB", magenta: "#7C3AED", cyan: "#0E7490", white: "#4B5563",
  brightBlack: "#6B7280", brightRed: "#DC2626", brightGreen: "#15803D", brightYellow: "#A16207",
  brightBlue: "#1D4ED8", brightMagenta: "#6D28D9", brightCyan: "#0E7490", brightWhite: "#111827",
};

export default function TerminalPanel({
  sessionKey,
  cwd,
  showToolbar = false,
  labels,
  shellTitle,
  dark = true,
  shell,
  shells,
  onShellChange,
}: {
  sessionKey: string;
  cwd: string;
  showToolbar?: boolean;
  labels?: TerminalLabels;
  shellTitle?: string;
  shell?: string;
  shells?: TerminalShellOption[];
  onShellChange?: (shell: string) => void;
  dark?: boolean;
}) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<XTerm | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const codeFontIndex = useAppStore((state) => state.codeFontIndex);
  const codeFontSize = useAppStore((state) => state.codeFontSize);
  const codeFontWeightIndex = useAppStore((state) => state.codeFontWeightIndex);
  const [generation, setGeneration] = useState(0);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    let disposed = false;
    let unsubscribe: (() => void) | undefined;
    const term = new XTerm({
      ...currentTerminalFont(),
      theme: dark ? DARK_TERMINAL_THEME : LIGHT_TERMINAL_THEME,
      allowProposedApi: true,
      scrollback: 4000,
    });
    termRef.current = term;
    const fit = new FitAddon();
    fitRef.current = fit;
    term.loadAddon(fit);
    term.open(host);
    const fitSafe = () => {
      try { fit.fit(); } catch { /* host is hidden or not laid out yet */ }
    };
    fitSafe();

    term.onData((data) => writeTerminalSession(sessionKey, data));
    term.onResize(({ cols, rows }) => resizeTerminalSession(sessionKey, Math.max(20, cols), Math.max(5, rows)));

    void (async () => {
      try {
        const snapshot = await acquireTerminalSession(
          sessionKey,
          cwd,
          shell,
          Math.max(20, term.cols || 80),
          Math.max(5, term.rows || 24),
        );
        if (disposed) return;
        if (snapshot.buffer) term.write(snapshot.buffer);
        unsubscribe = subscribeTerminalSession(
          sessionKey,
          (data) => { if (!disposed) term.write(data); },
          () => {
            if (!disposed) {
              term.write(t("\r\n\u001b[90m[终端已退出]\u001b[0m\r\n", useAppStore.getState().lang));
            }
          },
        );
        fitSafe();
      } catch (error) {
        if (!disposed) {
          term.write(t(
            "\r\n\u001b[31m无法启动终端：{0}\u001b[0m\r\n",
            useAppStore.getState().lang,
            [String(error)],
          ));
        }
      }
    })();

    const ro = new ResizeObserver(() => fitSafe());
    ro.observe(host);
    return () => {
      disposed = true;
      ro.disconnect();
      unsubscribe?.();
      term.dispose();
      if (termRef.current === term) termRef.current = null;
      if (fitRef.current === fit) fitRef.current = null;
    };
  }, [sessionKey, cwd, dark, shell, generation]);

  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    const font = currentTerminalFont();
    term.options.fontFamily = font.fontFamily;
    term.options.fontSize = font.fontSize;
    term.options.fontWeight = font.fontWeight;
    try { fitRef.current?.fit(); } catch { /* host is hidden or not laid out yet */ }
  }, [codeFontIndex, codeFontSize, codeFontWeightIndex]);

  const clear = () => termRef.current?.clear();
  const copy = async () => {
    const term = termRef.current;
    if (!term) return;
    let text = term.getSelection();
    if (!text) {
      term.selectAll();
      text = term.getSelection();
      term.clearSelection();
    }
    if (text) await navigator.clipboard.writeText(text).catch(() => undefined);
  };
  const restart = async () => {
    await restartTerminalSession(sessionKey);
    setGeneration((value) => value + 1);
  };

  const activeShell = shells?.find((item) => item.id === shell)?.label || labels?.shell || shell || "Shell";

  return (
    <div className="terminal-root">
      {showToolbar && labels && (
        <div className="terminal-toolbar">
          {shells && onShellChange ? (
            <select
              className="terminal-shell-select"
              value={shell || shells[0]?.id || ""}
              aria-label={labels.shell}
              title={shellTitle}
              onChange={(event) => onShellChange(event.target.value)}
            >
              {shells.map((item) => <option key={item.id} value={item.id}>{item.label}</option>)}
            </select>
          ) : <span className="terminal-shell-name" title={shellTitle}>{activeShell}</span>}
          <span className="term-spacer" />
          <button className="terminal-action" onClick={clear}>{labels.clear}</button>
          <button className="terminal-action" onClick={() => void copy()}>{labels.copy}</button>
          <button className="terminal-action" onClick={() => void restart()}>{labels.restart}</button>
        </div>
      )}
      <div ref={hostRef} className="terminal-host" />
    </div>
  );
}
