import { useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import Icon from "../../components/Icon";
import { relativeTime, type ProjectGroup } from "../../domain/sidebar";
import { t } from "../../i18n";
import type { SessionRow } from "../../lib/model";

export type SidebarPreviewState =
  | { kind: "session"; row: HTMLElement; session: SessionRow; workspaceLabel: string }
  | { kind: "workspace"; row: HTMLElement; workspace: ProjectGroup; chatCount: number; pinned: boolean };

interface SidebarPreviewProps {
  preview: SidebarPreviewState;
  lang: "zh" | "en";
  closing?: boolean;
  onEnter: () => void;
  onLeave: () => void;
  onEditWorkspace: (path: string) => void;
}

/** Portaled hover card so the sidebar's clipped width never cuts it off. */
export default function SidebarPreview({
  preview,
  lang,
  closing = false,
  onEnter,
  onLeave,
  onEditWorkspace,
}: SidebarPreviewProps) {
  const cardRef = useRef<HTMLDivElement | null>(null);
  const [position, setPosition] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    const card = cardRef.current;
    if (!card) return;
    const place = () => {
      const row = preview.row.getBoundingClientRect();
      const measured = card.getBoundingClientRect();
      const width = measured.width || (preview.kind === "workspace" ? 336 : 322);
      const height = measured.height || 88;
      const gap = 4;
      let left = row.right + gap;
      if (left + width > window.innerWidth - 8) left = row.left - width - gap;
      left = Math.max(8, Math.min(window.innerWidth - width - 8, left));
      const top = Math.max(8, Math.min(window.innerHeight - height - 16, row.top));
      setPosition({ left: Math.round(left), top: Math.round(top) });
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [preview]);

  if (typeof document === "undefined") return null;
  const T = (zh: string) => t(zh, lang);

  return createPortal(
    <div
      ref={cardRef}
      className={"sidebar-preview " + (preview.kind === "workspace" ? "workspace-preview" : "session-preview") + (closing ? " closing" : "")}
      style={{
        left: position?.left ?? 0,
        top: position?.top ?? 0,
        visibility: position ? "visible" : "hidden",
      }}
      onPointerEnter={onEnter}
      onPointerLeave={onLeave}
      role="dialog"
      aria-label={preview.kind === "workspace" ? preview.workspace.name : preview.session.title}
    >
      {preview.kind === "session" ? (
        <>
          <div className="preview-head">
            <span className="preview-title" title={preview.session.title}>{preview.session.title}</span>
            <span className="preview-icon" title={preview.session.workspace}><Icon name="monitor" size={12} /></span>
            <span className="preview-time">
              {relativeTime(preview.session.updatedAt || preview.session.createdAt, Date.now(), lang)}
            </span>
          </div>
          <div className="preview-meta">
            <Icon name="folder" size={12} />
            <span>{preview.workspaceLabel}</span>
          </div>
        </>
      ) : (
        <>
          <div className="preview-head">
            <span className="preview-folder"><Icon name="folder" size={14} /></span>
            <span className="preview-title">{preview.workspace.name}</span>
            {preview.pinned && <span className="preview-pin"><Icon name="pin" size={13} /></span>}
          </div>
          <div className="preview-meta preview-stack">
            <div className="preview-row">
              <Icon name="clock" size={13} />
              <span>{t("{0} 次聊天", lang, [preview.chatCount])}</span>
            </div>
            <div className="preview-sep" />
            <div className="preview-row" title={preview.workspace.workspace}>
              <Icon name="folder" size={13} />
              <span>{preview.workspace.workspace}</span>
            </div>
            <div className="preview-sep" />
            <button
              className="menu-item preview-edit"
              onClick={() => onEditWorkspace(preview.workspace.workspace)}
            >
              <Icon name="gear" size={13} />
              <span>{T("编辑项目")}</span>
            </button>
          </div>
        </>
      )}
    </div>,
    document.body,
  );
}