import { useEffect, useRef, useState, type ReactNode } from "react";
import Icon from "../../components/Icon";
import ModalLayer from "../../components/ModalLayer";
import { usePresence } from "../../components/Presence";
import { windowHide } from "../../core";
import { selectAutoArchiveSessions } from "../../domain/sidebar";
import { t } from "../../i18n";
import type { SessionRow } from "../../lib/model";
import { useAppStore, type ToastState } from "../../state/appStore";
import { declineUserInput, submitUserInput } from "../app/actions/chatActions";
import {
  chooseProjectSourcePath, chooseWorkspaceSourcePath, confirmWorkspaceRename, createProject, deleteSession,
  openSessionDeleteDialog, removeWorkspace, saveAgentsEditor,
} from "../app/actions/sessionActions";

function fileName(path: string): string {
  return path.replace(/[\\/]+$/, "").split(/[/\\]/).filter(Boolean).pop() || path;
}

function ToastView({ toast, T }: { toast: ToastState | null; T: (zh: string) => string }) {
  const { mounted, closing } = usePresence(Boolean(toast), 150);
  const last = useRef<ToastState | null>(toast);
  if (toast) last.current = toast;
  if (!mounted || !last.current) return null;
  const value = toast ?? last.current;
  return (
    <div key={value.id} className={"toast" + (value.err ? " err" : "") + (closing ? " closing" : "")} role="status">
      <span className="toast-icon"><Icon name={value.err ? "alert" : "check"} size={14} /></span>
      <span>{value.text || T("已完成")}</span>
    </div>
  );
}

function DialogActions({ children }: { children: ReactNode }) {
  return <div className="acts">{children}</div>;
}

export default function AppModals() {
  const lang = useAppStore((state) => state.lang);
  const pendingInput = useAppStore((state) => state.pendingInput);
  const inputAnswers = useAppStore((state) => state.inputAnswers);
  const closeConfirm = useAppStore((state) => state.closeConfirm);
  const workspaceRename = useAppStore((state) => state.workspaceRename);
  const agentsEditor = useAppStore((state) => state.agentsEditor);
  const createProjectOpen = useAppStore((state) => state.createProjectOpen);
  const cleanupOpen = useAppStore((state) => state.cleanupOpen);
  const sessionDeleteTarget = useAppStore((state) => state.sessionDeleteTarget);
  const workspaceCount = useAppStore((state) => state.workspaces.length);
  const toast = useAppStore((state) => state.toast);
  const sessions = useAppStore((state) => state.sessions);
  const activeSession = useAppStore((state) => state.activeSession);
  const remoteCoreEndpoint = useAppStore((state) => state.remoteCoreEndpoint);
  const [renameName, setRenameName] = useState("");
  const [projectName, setProjectName] = useState("");
  const [projectPath, setProjectPath] = useState("");
  const [projectBusy, setProjectBusy] = useState(false);
  const [projectError, setProjectError] = useState("");
  const renameInputRef = useRef<HTMLInputElement | null>(null);
  const projectInputRef = useRef<HTMLInputElement | null>(null);
  const T = (zh: string, values?: Array<string | number>) => t(zh, lang, values);
  const remoteCore = Boolean(remoteCoreEndpoint.trim());

  const workspaceRenameKey = workspaceRename ? (workspaceRename.id || workspaceRename.path) : null;
  useEffect(() => {
    const current = useAppStore.getState().workspaceRename;
    if (!current) {
      setRenameName("");
      return;
    }
    setRenameName(current.name);
    const timer = globalThis.setTimeout(() => {
      renameInputRef.current?.focus();
      renameInputRef.current?.select();
    }, 0);
    return () => globalThis.clearTimeout(timer);
  }, [workspaceRenameKey]);

  useEffect(() => {
    if (!createProjectOpen) return;
    setProjectName("");
    setProjectPath("");
    setProjectError("");
    setProjectBusy(false);
    const timer = globalThis.setTimeout(() => projectInputRef.current?.focus(), 0);
    return () => globalThis.clearTimeout(timer);
  }, [createProjectOpen]);

  const allAnswered = pendingInput
    ? pendingInput.questions.every((question, index) => {
      const id = String(question.id ?? index);
      return (inputAnswers[id] ?? []).some((value) => value.trim().length > 0);
    })
    : false;

  const saveWorkspaceRename = () => {
    const clean = renameName.trim();
    if (!clean) return;
    confirmWorkspaceRename(clean);
  };

  const closeWorkspaceRename = () => useAppStore.getState().patch({ workspaceRename: null });
  const closeAgentsEditor = () => useAppStore.getState().patch({ agentsEditor: null });
  const closeCreateProject = () => useAppStore.getState().patch({ createProjectOpen: false });
  const closeCleanup = () => useAppStore.getState().patch({ cleanupOpen: false });
  const closeDelete = () => useAppStore.getState().patch({ sessionDeleteTarget: null });

  const browseProjectSource = async () => {
    if (remoteCore) return;
    const picked = await chooseProjectSourcePath();
    if (!picked) return;
    setProjectPath(picked);
    setProjectError("");
    if (!projectName.trim()) setProjectName(fileName(picked));
  };

  const submitCreateProject = async () => {
    if (projectBusy || !projectName.trim() || !projectPath.trim()) return;
    setProjectBusy(true);
    setProjectError("");
    const error = await createProject(projectName, projectPath);
    if (error) {
      setProjectBusy(false);
      setProjectError(error);
    }
  };

  const cleanupSessions = selectAutoArchiveSessions(sessions, Date.now() - 30 * 86_400_000, activeSession)
    .sort((left, right) => Date.parse(left.updatedAt ?? "") - Date.parse(right.updatedAt ?? ""));

  const pendingInputContent = pendingInput ? (
    <div className="modal input-modal" role="dialog" aria-modal="true" aria-label={pendingInput.title || T("需要你的输入")}>
      <div className="modal-title-row">
        <h3>{pendingInput.title || T("需要你的输入")}</h3>
        <span className="pill">{pendingInput.questions.length}</span>
      </div>
      {pendingInput.questions.map((question, questionIndex) => {
        const id = String(question.id ?? questionIndex);
        const selected = inputAnswers[id] ?? [];
        const options = Array.isArray(question.options) ? question.options : [];
        const choose = (label: string) => {
          const state = useAppStore.getState();
          const current = state.inputAnswers[id] ?? [];
          const next = question.multiple
            ? (current.includes(label) ? current.filter((value) => value !== label) : [...current, label])
            : [label];
          state.patch({ inputAnswers: { ...state.inputAnswers, [id]: next } });
        };
        const typeAnswer = (value: string) => {
          const state = useAppStore.getState();
          state.patch({ inputAnswers: { ...state.inputAnswers, [id]: [value] } });
        };
        return (
          <div key={id} className="input-question">
            <div className="input-question-title">{question.question || T("请选择")}</div>
            {options.length > 0 ? (
              <div className="input-options">
                {options.map((option) => {
                  const label = String(option.label ?? "");
                  const active = selected.includes(label);
                  return (
                    <button
                      key={label}
                      className={"input-option" + (active ? " active" : "")}
                      onClick={() => choose(label)}
                    >
                      <span className="grow">
                        <span className="ttl">{label}</span>
                        {option.description && <span className="sub">{option.description}</span>}
                      </span>
                      {active && <Icon name="check" size={14} />}
                    </button>
                  );
                })}
              </div>
            ) : (
              <input
                className="text-input"
                style={{ width: "100%", marginTop: 8 }}
                autoFocus={questionIndex === 0}
                value={selected[0] ?? ""}
                placeholder={T("输入回答")}
                onChange={(event) => typeAnswer(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && allAnswered) {
                    event.preventDefault();
                    void submitUserInput();
                  }
                }}
              />
            )}
          </div>
        );
      })}
      <DialogActions>
        <button className="small-btn" onClick={() => void declineUserInput()}>{T("拒绝")}</button>
        <button className="small-btn light" disabled={!allAnswered} onClick={() => void submitUserInput()}>{T("提交")}</button>
      </DialogActions>
    </div>
  ) : null;

  const workspaceRenameContent = workspaceRename ? (
    <div
      className="modal rename-workspace-modal"
      role="dialog"
      aria-modal="true"
      aria-label={T("编辑项目")}
      onMouseDown={(event) => event.stopPropagation()}
    >
      <div className="rename-modal-head">
        <h3>{T("编辑项目")}</h3>
        <button className="icon-btn" onClick={closeWorkspaceRename} aria-label={T("关闭")} title={T("关闭")}>
          <Icon name="x" size={12} />
        </button>
      </div>
      <div className="rename-field">
        <Icon name="folder" size={15} />
        <input
          ref={renameInputRef}
          value={renameName}
          maxLength={80}
          aria-label={T("项目名称")}
          placeholder={T("项目名称")}
          onChange={(event) => setRenameName(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              saveWorkspaceRename();
            } else if (event.key === "Escape") {
              event.preventDefault();
              closeWorkspaceRename();
            }
          }}
        />
      </div>
      <div className="rename-section-label">{T("源文件夹")}</div>
      <div className="rename-source-card">
        <div className="rename-source-path" title={workspaceRename.path}>
          <Icon name="folder" size={14} />
          <span className="rename-source-copy">{workspaceRename.path}</span>
          <span className="rename-primary">{T("主要")}</span>
        </div>
        <button className="menu-item" onClick={() => void chooseWorkspaceSourcePath()}>
          <Icon name="folder" size={14} /><span>{T("添加文件夹")}</span>
        </button>
      </div>
      <div className="rename-modal-actions">
        <button
          className="small-btn danger rename-remove"
          disabled={workspaceCount <= 1}
          onClick={() => {
            const path = workspaceRename.path;
            closeWorkspaceRename();
            void removeWorkspace(path);
          }}
        >{T("移除本地项目")}</button>
        <button className="small-btn" onClick={closeWorkspaceRename}>{T("取消")}</button>
        <button className="small-btn light" disabled={!renameName.trim()} onClick={saveWorkspaceRename}>{T("保存")}</button>
      </div>
    </div>
  ) : null;

  const deleteContent = sessionDeleteTarget ? (
    <div className="modal" role="alertdialog" aria-modal="true" aria-labelledby="session-delete-title">
      <h3 id="session-delete-title">{T("删除会话")}</h3>
      <p>{T("删除“{0}”？此操作无法撤销。", [sessionDeleteTarget.title || T("新会话")])}</p>
      <DialogActions>
        <button className="small-btn" onClick={closeDelete}>{T("取消")}</button>
        <button
          className="small-btn danger"
          onClick={() => {
            const target = sessionDeleteTarget;
            closeDelete();
            void deleteSession(target);
          }}
        >{T("删除")}</button>
      </DialogActions>
    </div>
  ) : null;

  return (
    <>
      <ModalLayer open={Boolean(pendingInput)}>{pendingInputContent}</ModalLayer>

      <ModalLayer open={closeConfirm} onBackdrop={() => useAppStore.getState().patch({ closeConfirm: false })}>
        <div className="modal" role="dialog" aria-modal="true" onMouseDown={(event) => event.stopPropagation()}>
          <h3>{T("关闭 KL？")}</h3>
          <p>{T("关闭窗口会停止正在运行的回合，并断开与 KL Core 的连接。")}</p>
          <DialogActions>
            <button className="small-btn" onClick={() => useAppStore.getState().patch({ closeConfirm: false })}>{T("取消")}</button>
            <button className="small-btn danger" onClick={() => { useAppStore.getState().patch({ closeConfirm: false }); void windowHide().catch(() => undefined); }}>{T("关闭")}</button>
          </DialogActions>
        </div>
      </ModalLayer>

      <ModalLayer open={Boolean(workspaceRename)} onBackdrop={closeWorkspaceRename}>{workspaceRenameContent}</ModalLayer>

      <ModalLayer open={createProjectOpen} onBackdrop={closeCreateProject}>
        <div className="modal create-project-modal" role="dialog" aria-modal="true" aria-labelledby="create-project-title" onMouseDown={(event) => event.stopPropagation()}>
          <div className="rename-modal-head">
            <h3 id="create-project-title">{T("创建项目")}</h3>
            <button className="icon-btn" onClick={closeCreateProject} aria-label={T("关闭")} title={T("关闭")}>
              <Icon name="x" size={12} />
            </button>
          </div>
          <div className="create-project-field">
            <label htmlFor="create-project-name">{T("项目名称")}</label>
            <input
              id="create-project-name"
              ref={projectInputRef}
              value={projectName}
              maxLength={80}
              aria-label={T("项目名称")}
              placeholder={T("项目名称")}
              onChange={(event) => { setProjectName(event.target.value); setProjectError(""); }}
              onKeyDown={(event) => { if (event.key === "Enter" && projectName.trim() && projectPath.trim()) void submitCreateProject(); }}
            />
          </div>
          <div className="rename-section-label">{T("源文件夹")}</div>
          <div className="create-project-source-card">
            <button className="small-btn" disabled={remoteCore} onClick={() => void browseProjectSource()}>
              <Icon name="folder" size={14} /><span>{T("在此电脑上添加文件夹")}</span>
            </button>
          </div>
          <input
            className="text-input create-project-path"
            value={projectPath}
            aria-label={T("源文件夹")}
            placeholder={remoteCore ? T("项目路径（远程 Core 时填写服务器路径）") : T("源文件夹")}
            onChange={(event) => { setProjectPath(event.target.value); setProjectError(""); }}
            onKeyDown={(event) => { if (event.key === "Enter" && projectName.trim() && projectPath.trim()) void submitCreateProject(); }}
          />
          {remoteCore && <div className="modal-hint">{T("远程 KL Core：请填写服务器上的项目路径。")}</div>}
          {projectError && <div className="modal-error">{projectError}</div>}
          <DialogActions>
            <button className="small-btn" onClick={closeCreateProject}>{T("取消")}</button>
            <button
              className="small-btn light"
              disabled={projectBusy || !projectName.trim() || !projectPath.trim()}
              onClick={() => void submitCreateProject()}
            >{T("创建项目")}</button>
          </DialogActions>
        </div>
      </ModalLayer>

      <ModalLayer open={cleanupOpen} onBackdrop={closeCleanup}>
        <div className="modal cleanup-modal" role="dialog" aria-modal="true" aria-labelledby="cleanup-title" onMouseDown={(event) => event.stopPropagation()}>
          <h3 id="cleanup-title">{T("清理旧聊天")}</h3>
          <p>{T("30 天前没有活动的聊天。删除后无法恢复。")}</p>
          <div className="cleanup-list">
            {cleanupSessions.length === 0
              ? <div className="cleanup-empty">{T("没有 30 天前未活动的聊天")}</div>
              : cleanupSessions.map((session) => (
                <div key={session.id} className="cleanup-row">
                  <div className="grow">
                    <div className="ttl">{session.title || T("新会话")}</div>
                    <div className="sub">{session.workspace || "—"} · {session.updatedAt || "—"}</div>
                  </div>
                  <button className="small-btn danger" onClick={() => openSessionDeleteDialog(session)}>{T("删除")}</button>
                </div>
              ))}
          </div>
          <DialogActions>
            <button className="small-btn" onClick={closeCleanup}>{T("关闭")}</button>
          </DialogActions>
        </div>
      </ModalLayer>

      <ModalLayer open={Boolean(sessionDeleteTarget)} onBackdrop={closeDelete}>{deleteContent}</ModalLayer>

      <ModalLayer open={Boolean(agentsEditor)} onBackdrop={closeAgentsEditor}>
        {agentsEditor ? (
          <div className="modal agents-modal" role="dialog" aria-modal="true" aria-label="AGENTS.md" onMouseDown={(event) => event.stopPropagation()}>
            <div className="agents-modal-head">
              <div>
                <h3>AGENTS.md</h3>
                <p>{agentsEditor.hint}</p>
              </div>
              <button className="icon-btn" onClick={closeAgentsEditor} aria-label={T("关闭")} title={T("关闭")}>
                <Icon name="x" size={12} />
              </button>
            </div>
            <textarea
              className="agents-textarea"
              autoFocus
              maxLength={64 * 1024}
              spellCheck={false}
              value={agentsEditor.draft}
              onChange={(event) => {
                const current = useAppStore.getState().agentsEditor;
                if (!current) return;
                useAppStore.getState().patch({
                  agentsEditor: { ...current, draft: event.target.value, status: "", error: false },
                });
              }}
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  event.preventDefault();
                  closeAgentsEditor();
                }
              }}
            />
            <div className="agents-path">{agentsEditor.path}</div>
            {agentsEditor.status && <div className={"agents-status" + (agentsEditor.error ? " err" : "")}>{agentsEditor.status}</div>}
            <DialogActions>
              <button className="small-btn" onClick={closeAgentsEditor}>{T("取消")}</button>
              <button className="small-btn light" onClick={() => void saveAgentsEditor()}>{T("保存")}</button>
            </DialogActions>
          </div>
        ) : null}
      </ModalLayer>


      <ToastView toast={toast} T={T} />
    </>
  );
}
