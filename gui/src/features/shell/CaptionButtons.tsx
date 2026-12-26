import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * Window caption buttons matching Avalonia's Button.caption chrome: 46x36 hit
 * targets with crisp 9-10px glyphs (the shared 24px icon set is padded for
 * menus and rendered these at half size).
 */
export default function CaptionButtons({
  onMinimize,
  onMaximize,
  onClose,
  labels,
}: {
  onMinimize: () => void;
  onMaximize: () => void;
  onClose: () => void;
  labels: { minimize: string; maximize: string; close: string };
}) {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const win = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    win.isMaximized().then((v) => { if (!disposed) setMaximized(v); }).catch(() => undefined);
    win.onResized(() => {
      win.isMaximized().then((v) => { if (!disposed) setMaximized(v); }).catch(() => undefined);
    }).then((u) => { if (disposed) u(); else unlisten = u; }).catch(() => undefined);
    return () => { disposed = true; unlisten?.(); };
  }, []);

  return (
    <div className="caption-group">
      <button className="caption-btn" title={labels.minimize} onClick={onMinimize} aria-label={labels.minimize}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
          <path d="M0 5.5h10" stroke="currentColor" strokeWidth="1" fill="none" />
        </svg>
      </button>
      <button className="caption-btn" title={labels.maximize} onClick={onMaximize} aria-label={labels.maximize}>
        {maximized ? (
          <svg className="caption-glyph" width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <path d="M2.75 0.5H9.5V7.25M0.5 2.75H7.25V9.5H0.5Z" stroke="currentColor" strokeWidth="1" fill="none" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        ) : (
          <svg className="caption-glyph" width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <rect x="0.5" y="0.5" width="9" height="9" stroke="currentColor" strokeWidth="1" fill="none" strokeLinejoin="round" />
          </svg>
        )}
      </button>
      <button className="caption-btn close" title={labels.close} onClick={onClose} aria-label={labels.close}>
        <svg className="caption-glyph" width="10" height="10" viewBox="0 0 10 10" aria-hidden>
          <path d="M0.5 0.5L9.5 9.5M9.5 0.5L0.5 9.5" stroke="currentColor" strokeWidth="1" fill="none" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  );
}
