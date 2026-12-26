import { useEffect, useMemo, useState } from "react";
import Icon from "../../components/Icon";
import ModalLayer from "../../components/ModalLayer";
import { useCachedValue, usePresence } from "../../components/Presence";
import SearchField from "../../components/SearchField";
import ToggleSwitch from "../../components/ToggleSwitch";
import { formatModelLabel, resolveComposerEfforts } from "../../domain/composerModels";
import {
  AUTOMATION_REPEAT_OPTIONS, automationNameFor, automationRepeatKeyFor, automationScheduleFor,
  computeNextAutomationRun, isValidAutomationTime, type AutomationRepeatKey,
} from "../../domain/automation";
import { contextMenuPoint } from "../../lib/contextMenu";
import type { AutomationItem } from "../../lib/uiState";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import { saveCurrentState } from "../../state/runtime";
import { runAutomation } from "../app/actions/settingsActions";
import FloatingMenu from "../shell/FloatingMenu";

const TEMPLATES: Array<{ emoji: string; title: string; description: string }> = [
  { emoji: "📚", title: "推荐一本书", description: "每月根据我的喜好，为我挑选三本书。" },
  { emoji: "📅", title: "筹备生日礼物", description: "提前几周帮我安排礼物和庆祝活动。" },
  { emoji: "🎉", title: "帮我安排周末", description: "每周四给我推荐本地周末活动。" },
  { emoji: "📓", title: "安排工作日晚餐", description: "每周帮我安排五顿晚餐，并列出食材采购清单。" },
  { emoji: "📖", title: "寻找周末读物", description: "每周六给我发送一篇值得一读的文章。" },
  { emoji: "🎬", title: "看点什么", description: "每周五晚上为我挑选三部电影或剧集。" },
  { emoji: "🎨", title: "学习一门语言", description: "每天给我发送一节适合当前水平的课程，每节不超过 10 分钟。" },
  { emoji: "💰", title: "创建预算", description: "每月给我发送一份新的空白预算模板。" },
];

const TIME_PRESETS = ["00:00", "06:00", "09:00", "12:00", "18:00", "21:00"];

type AutomationFilter = "all" | "active" | "ended";
type EditorMenu = "repeat" | "time" | "notify" | "model" | "effort" | null;

function newDraft(overrides: Partial<AutomationItem> = {}): AutomationItem {
  return {
    id: "",
    name: "",
    prompt: "",
    intervalMinutes: 1440,
    weekdaysOnly: false,
    timeOfDay: "09:00",
    notify: "important",
    effort: "",
    newChatEachRun: false,
    model: "",
    enabled: true,
    createdAt: "",
    ...overrides,
  };
}

function repeatLabelForKey(key: AutomationRepeatKey, T: (zh: string) => string): string {
  switch (key) {
    case "daily": return T("每天");
    case "weekdays": return T("工作日");
    case "weekly": return T("每周");
    case "hourly": return T("每小时");
    case "biweekly": return T("每两周");
    case "monthly": return T("每月");
    default: return T("自定义");
  }
}

function repeatLabelForItem(item: AutomationItem, T: (zh: string) => string): string {
  return repeatLabelForKey(automationRepeatKeyFor(item), T);
}

function notifyLabel(value: string, T: (zh: string) => string): string {
  if (value === "all") return T("全部动态");
  if (value === "muted") return T("静音");
  return T("重要更新");
}

function effortTierLabel(value: string, T: (zh: string) => string): string {
  switch (value) {
    case "none": return T("无");
    case "minimal": return T("最低");
    case "low": return T("低");
    case "medium": return T("中");
    case "high": return T("高");
    case "xhigh": return T("超高");
    case "max": return T("最高");
    case "ultra": return "Ultra";
    default: return value;
  }
}

function timeZoneLabel(T: (zh: string) => string): string {
  return -new Date().getTimezoneOffset() / 60 === 8 ? T("中国时间") : T("本地时间");
}

function formatDate(iso: string | undefined, lang: "zh" | "en"): string {
  if (!iso) return "—";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "—";
  return date.toLocaleString(lang === "en" ? "en-US" : "zh-CN", { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

function formatNextRun(item: AutomationItem, lang: "zh" | "en", T: (zh: string) => string): string {
  if (!item.enabled) return T("下次运行：未启用");
  if (!item.nextRunAt) return T("下次运行：等待调度");
  return `${T("下次运行")}：${formatDate(item.nextRunAt, lang)}`;
}

export default function AutomationPage() {
  const lang = useAppStore((state) => state.lang);
  const automations = useAppStore((state) => state.automations);
  const modelChoice = useAppStore((state) => state.modelChoice);
  const allModels = useAppStore((state) => state.allModels);
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<AutomationFilter>("all");
  const [filterMenu, setFilterMenu] = useState<{ anchor?: HTMLElement; at?: { x: number; y: number } } | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [editing, setEditing] = useState<AutomationItem | null>(null);
  const [editingRepeat, setEditingRepeat] = useState<AutomationRepeatKey>("daily");
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [editorMenu, setEditorMenu] = useState<EditorMenu>(null);
  const editorMenuPresence = usePresence(Boolean(editorMenu), 100);
  const renderedEditorMenu = useCachedValue(editorMenu, Boolean(editorMenu));
  const [editorContext, setEditorContext] = useState<{ menu: Exclude<EditorMenu, null>; x: number; y: number } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const T = (zh: string, values?: Array<string | number>) => t(zh, lang, values);

  useEffect(() => {
    const close = (event: MouseEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (target && !target.closest(".automation-choice-wrap")) setEditorMenu(null);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, []);

  useEffect(() => {
    if (!selectedId) return;
    const row = automations.find((item) => item.id === selectedId);
    if (!row) setSelectedId(null);
  }, [automations, selectedId]);


  const query = search.trim().toLowerCase();
  const visible = useMemo(() => automations.filter((item) => {
    const matchesFilter = filter === "all" || (filter === "active" ? item.enabled : !item.enabled);
    const matchesQuery = !query
      || item.name.toLowerCase().includes(query)
      || item.prompt.toLowerCase().includes(query)
      || (item.lastResult ?? "").toLowerCase().includes(query);
    return matchesFilter && matchesQuery;
  }), [automations, filter, query]);

  const selected = automations.find((item) => item.id === selectedId) ?? null;
  const deleteTarget = confirmDelete ? automations.find((item) => item.id === confirmDelete) ?? null : null;

  const modelMenuOptions = useMemo<Array<[string, string]>>(() => {
    const result: Array<[string, string]> = [["", T("默认模型")]];
    const seen = new Set<string>([""]);
    const add = (value: string, label: string) => {
      if (!value || seen.has(value)) return;
      seen.add(value);
      result.push([value, label]);
    };
    for (const row of allModels) {
      if (row.enabled === false || !row.provider || !row.model) continue;
      add(`${row.provider}/${row.model}`, formatModelLabel(row.provider, row.name || row.model));
    }
    if (modelChoice) {
      const slash = modelChoice.indexOf("/");
      add(modelChoice, slash > 0
        ? formatModelLabel(modelChoice.slice(0, slash), modelChoice.slice(slash + 1))
        : modelChoice);
    }
    if (editing?.model) add(editing.model, editing.model);
    return result;
  }, [allModels, editing?.model, lang, modelChoice]);

  const effortMenuOptions = useMemo<Array<[string, string]>>(() => {
    const selectedModel = allModels.find((row) => `${row.provider}/${row.model}` === editing?.model);
    const resolved = resolveComposerEfforts(
      selectedModel?.reasoningEfforts,
      selectedModel?.reasoningEffort,
      editing?.effort || undefined,
    );
    return [
      ["", T("默认强度")],
      ...resolved.ids
        .filter((id) => id && id !== "default")
        .map((id): [string, string] => [id, effortTierLabel(id, T)]),
    ];
  }, [allModels, editing?.effort, editing?.model, lang]);

  const openEditor = (item: AutomationItem, repeat: AutomationRepeatKey): void => {
    setEditing({ ...item });
    setEditingRepeat(repeat);
    setAdvancedOpen(false);
    setEditorMenu(null);
    setEditorContext(null);
  };

  const closeEditor = (): void => {
    setEditing(null);
    setEditingRepeat("daily");
    setAdvancedOpen(false);
    setEditorMenu(null);
    setEditorContext(null);
  };

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (editorContext) {
        setEditorContext(null);
        return;
      }
      if (editorMenu) {
        setEditorMenu(null);
        return;
      }
      if (editing) {
        closeEditor();
        return;
      }
      if (confirmDelete) {
        setConfirmDelete(null);
        return;
      }
      if (filterMenu) setFilterMenu(null);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [confirmDelete, editing, editorContext, editorMenu, filterMenu]);

  const saveDraft = async (): Promise<void> => {
    if (!editing) return;
    const prompt = editing.prompt.trim();
    const timeOfDay = editing.timeOfDay.trim();
    if (!prompt || !isValidAutomationTime(timeOfDay)) return;
    const name = automationNameFor(editing.name, prompt, T("新自动化"));
    const schedule = automationScheduleFor(editingRepeat);
    const intervalMinutes = schedule?.intervalMinutes ?? editing.intervalMinutes;
    const weekdaysOnly = schedule?.weekdaysOnly ?? editing.weekdaysOnly;
    const id = editing.id || `auto-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
    const item: AutomationItem = {
      ...editing,
      id,
      name,
      prompt,
      intervalMinutes,
      weekdaysOnly,
      timeOfDay,
      createdAt: editing.createdAt || new Date().toISOString(),
      nextRunAt: editing.enabled ? computeNextAutomationRun(intervalMinutes, timeOfDay) : undefined,
    };
    const state = useAppStore.getState();
    const exists = state.automations.some((row) => row.id === id);
    state.patch({
      automations: exists
        ? state.automations.map((row) => row.id === id ? { ...row, ...item } : row)
        : [item, ...state.automations],
    });
    await saveCurrentState().catch(() => undefined);
    closeEditor();
    setSelectedId(id);
  };

  const toggle = (item: AutomationItem): void => {
    const state = useAppStore.getState();
    const enabled = !item.enabled;
    const minutes = Number.isFinite(item.intervalMinutes) ? Math.max(1, item.intervalMinutes) : 60;
    state.patch({
      automations: state.automations.map((row) => row.id === item.id ? {
        ...row,
        enabled,
        nextRunAt: enabled ? new Date(Date.now() + minutes * 60_000).toISOString() : undefined,
      } : row),
    });
    void saveCurrentState().catch(() => undefined);
  };

  const remove = (id: string): void => {
    const state = useAppStore.getState();
    state.patch({ automations: state.automations.filter((row) => row.id !== id) });
    setConfirmDelete(null);
    if (selectedId === id) setSelectedId(null);
    void saveCurrentState().catch(() => undefined);
  };

  const run = async (item: AutomationItem): Promise<void> => {
    if (item.lastStatus === "running") return;
    if (!await runAutomation(item.id)) return;
    const current = useAppStore.getState();
    const row = current.automations.find((candidate) => candidate.id === item.id);
    if (row && row.lastRunAt === item.lastRunAt && row.lastStatus !== "completed" && row.lastStatus !== "failed") {
      current.patch({
        automations: current.automations.map((candidate) =>
          candidate.id === item.id ? { ...candidate, lastStatus: "running" } : candidate),
      });
    }
  };

  const renderChoiceMenu = (
    menu: Exclude<EditorMenu, null>,
    value: string,
    options: Array<[string, string]>,
    onPick: (value: string) => void,
    placement?: { wide?: boolean; up?: boolean },
  ) => {
    const optionButtons = options.map(([optionValue, label]) => (
        <button
          key={optionValue || "__default"}
          type="button"
          className="menu-item"
          role="menuitemradio"
          aria-checked={value === optionValue}
          onClick={() => { onPick(optionValue); setEditorMenu(null); setEditorContext(null); }}
        >
          <span>{label}</span>
          {value === optionValue && <Icon name="check" size={13} />}
        </button>
    ));
    if (editorContext?.menu === menu) {
      return (
        <FloatingMenu
          open
          at={{ x: editorContext.x, y: editorContext.y }}
          onClose={() => setEditorContext(null)}
          className={"automation-choice-floating" + (placement?.wide ? " wide" : "")}
          placement="below-start"
        >
          {optionButtons}
        </FloatingMenu>
      );
    }
    return renderedEditorMenu === menu && (
      <div className={"menu-pop automation-choice-menu" + (placement?.wide ? " wide" : "") + (placement?.up ? " up" : "") + (editorMenuPresence.closing ? " closing" : "")} role="menu">
        {optionButtons}
      </div>
    );
  };

  const choice = (
    menu: Exclude<EditorMenu, null>,
    label: string,
    options: Array<[string, string]>,
    onPick: (value: string) => void,
    placement?: { wide?: boolean; up?: boolean },
  ) => (
    <div className="automation-choice-wrap">
      <button
        type="button"
        className="subtle-btn automation-choice-trigger"
        aria-haspopup="menu"
        aria-expanded={editorMenu === menu || editorContext?.menu === menu}
        onClick={() => { setEditorContext(null); setEditorMenu(editorMenu === menu ? null : menu); }}
        onContextMenu={menu === "repeat" || menu === "notify" ? (event) => {
          event.preventDefault();
          setEditorMenu(null);
          setEditorContext({ menu, ...contextMenuPoint(event, event.currentTarget) });
        } : undefined}
      >
        <span>{label}</span>
        <Icon name="chevD" size={10} />
      </button>
      {renderChoiceMenu(menu, menu === "repeat" ? editingRepeat : menu === "notify" ? editing?.notify ?? "important" : menu === "model" ? editing?.model ?? "" : editing?.effort ?? "", options, onPick, placement)}
    </div>
  );

  const renderEditorModal = () => {
    if (!editing) return null;
    const repeatOptions = AUTOMATION_REPEAT_OPTIONS.map((option): [string, string] => [
      option.key,
      repeatLabelForKey(option.key, T),
    ]);
    const timeOptions = TIME_PRESETS.map((value): [string, string] => [value, value]);
    const notifyOptions: Array<[string, string]> = [
      ["important", T("重要更新")],
      ["all", T("全部动态")],
      ["muted", T("静音")],
    ];
    const canSave = editing.prompt.trim().length > 0 && isValidAutomationTime(editing.timeOfDay);
    return (
      <div className="automation-modal" role="dialog" aria-modal="true" aria-labelledby="automation-modal-title">
          <div className="automation-modal-head">
            <h2 id="automation-modal-title">{editing.id ? T("编辑定时任务") : T("设置定时任务")}</h2>
            <button className="icon-btn automation-modal-close" title={T("关闭")} aria-label={T("关闭")} onClick={closeEditor}>
              <Icon name="x" size={12} />
            </button>
          </div>

          <div className="automation-prompt-box">
            <textarea
              className="automation-prompt-input"
              value={editing.prompt}
              placeholder={T("说明...")}
              autoFocus
              onChange={(event) => setEditing({ ...editing, prompt: event.target.value })}
            />
          </div>

          <div className="automation-schedule-card">
            <div className="automation-schedule-row">
              <span>{T("重复")}</span>
              {choice(
                "repeat",
                repeatLabelForKey(editingRepeat, T),
                repeatOptions,
                (value) => setEditingRepeat(value as AutomationRepeatKey),
              )}
            </div>
            <div className="automation-schedule-sep" />
            <div className="automation-schedule-row">
              <span>{T("时间")}</span>
              <div className="automation-time-control">
                <span className="automation-time-zone">{timeZoneLabel(T)}</span>
                <input
                  className="automation-time-input"
                  value={editing.timeOfDay}
                  maxLength={5}
                  inputMode="numeric"
                  aria-label={T("时间")}
                  onChange={(event) => setEditing({ ...editing, timeOfDay: event.target.value })}
                />
                <div className="automation-choice-wrap">
                  <button
                    type="button"
                    className="subtle-btn automation-time-trigger"
                    title={T("选择时间")}
                    aria-label={T("选择时间")}
                    aria-haspopup="menu"
                    aria-expanded={editorMenu === "time" || editorContext?.menu === "time"}
                    onClick={() => { setEditorContext(null); setEditorMenu(editorMenu === "time" ? null : "time"); }}
                    onContextMenu={(event) => {
                      event.preventDefault();
                      setEditorMenu(null);
                      setEditorContext({ menu: "time", ...contextMenuPoint(event, event.currentTarget) });
                    }}
                  >
                    <Icon name="chevD" size={10} />
                  </button>
                  {renderChoiceMenu("time", editing.timeOfDay, timeOptions, (value) => setEditing({ ...editing, timeOfDay: value }))}
                </div>
              </div>
            </div>
          </div>

          <div className="automation-advanced">
            <button
              type="button"
              className={"automation-advanced-button" + (advancedOpen ? " expanded" : "")}
              aria-expanded={advancedOpen}
              onClick={() => setAdvancedOpen((open) => !open)}
            >
              <span>{T("高级")}</span>
              <Icon name={advancedOpen ? "chevU" : "chevD"} size={10} />
            </button>
            {advancedOpen && (
              <div className="automation-advanced-panel">
                <div className="automation-option-card">
                  <div className="automation-option-row">
                    <span>{T("通知")}</span>
                    {choice(
                      "notify",
                      notifyLabel(editing.notify, T),
                      notifyOptions,
                      (value) => setEditing({ ...editing, notify: value }),
                    )}
                  </div>
                </div>
                <div className="automation-option-card toggle-card">
                  <div className="automation-option-row">
                    <span>{T("每次运行时都开启新聊天")}</span>
                    <ToggleSwitch
                      checked={editing.newChatEachRun}
                      onChange={(value) => setEditing({ ...editing, newChatEachRun: value })}
                      label={T("每次运行时都开启新聊天")}
                    />
                  </div>
                </div>
                <div className="automation-option-card">
                  <div className="automation-option-row">
                    <span>{T("模型")}</span>
                    {choice(
                      "model",
                      editing.model || T("默认模型"),
                      modelMenuOptions,
                      (value) => setEditing({ ...editing, model: value }),
                      { wide: true, up: true },
                    )}
                  </div>
                </div>
                <div className="automation-option-card">
                  <div className="automation-option-row">
                    <span>{T("强度")}</span>
                    {choice(
                      "effort",
                      editing.effort ? effortTierLabel(editing.effort, T) : T("默认强度"),
                      effortMenuOptions,
                      (value) => setEditing({ ...editing, effort: value }),
                      { up: true },
                    )}
                  </div>
                </div>
              </div>
            )}
          </div>

          <div className="automation-modal-actions">
            <button type="button" className="subtle-btn automation-cancel-btn" onClick={closeEditor}>{T("取消")}</button>
            <button type="button" className="save-light pill" disabled={!canSave} onClick={() => void saveDraft()}>
              {editing.id ? T("保存") : T("创建")}
            </button>
          </div>
        </div>
    );
  };

  const renderDetail = () => {
    if (!selected) return null;
    const busy = selected.lastStatus === "running";
    const Status = busy ? T("运行中") : selected.enabled ? T("已启用") : T("已暂停");
    return (
      <div className="automation-detail-wrap">
        <div className="detail-breadcrumb">
          <button className="breadcrumb-link" onClick={() => setSelectedId(null)}>{T("定时任务")}</button>
          <span className="breadcrumb-sep">›</span><span>{selected.name}</span>
        </div>
        <div className="automation-detail-head">
          <div className="grow">
            <h2>{selected.name}</h2>
            <span className="automation-status-pill">{Status}</span>
          </div>
          <div className="automation-detail-actions">
            <button className="save-light pill" disabled={busy} onClick={() => void run(selected)}>
              {busy ? T("运行中…") : T("立即运行")}
            </button>
            <button className="subtle-btn" disabled={busy} onClick={() => toggle(selected)}>{selected.enabled ? T("暂停") : T("启用")}</button>
            <button className="subtle-btn" disabled={busy} onClick={() => openEditor(selected, automationRepeatKeyFor(selected))}>{T("编辑")}</button>
            <button className="subtle-btn" disabled={busy} onClick={() => setConfirmDelete(selected.id)}>{T("删除")}</button>
          </div>
        </div>
        <div className="automation-prompt-view">{selected.prompt}</div>
        <div className="automation-meta-card">
          <span>{T("重复")}</span><span>{repeatLabelForItem(selected, T)}</span>
          <span>{T("时间")}</span><span>{timeZoneLabel(T)} {selected.timeOfDay}</span>
          <span>{T("通知")}</span><span>{notifyLabel(selected.notify, T)}</span>
          <span>{T("模型")}</span><span>{selected.model || T("默认模型")}</span>
          <span>{T("上次运行")}</span><span>{formatDate(selected.lastRunAt, lang)}</span>
        </div>
        <div className="automation-next-run">{formatNextRun(selected, lang, T)}</div>
        {selected.lastResult && <pre className="log automation-result">{selected.lastResult}</pre>}
      </div>
    );
  };

  const header = (
    <div className="automation-header">
      <h1 className="page-title">{T("定时任务")}</h1>
      <div className="lib-head-actions">
        <div className="lib-menu-wrap automation-filter-wrap">
          <button
            className={"icon-btn" + (filter !== "all" ? " active" : "")}
            title={T("筛选")}
            aria-label={T("筛选")}
            aria-haspopup="menu"
            aria-expanded={Boolean(filterMenu)}
            onClick={(event) => setFilterMenu(filterMenu ? null : { anchor: event.currentTarget })}
            onContextMenu={(event) => {
              event.preventDefault();
              setFilterMenu({ at: contextMenuPoint(event, event.currentTarget) });
            }}
          ><Icon name="filterLines" size={14} /></button>
          <FloatingMenu
            open={Boolean(filterMenu)}
            anchor={filterMenu?.anchor ?? null}
            at={filterMenu?.at ?? null}
            onClose={() => setFilterMenu(null)}
            className="automation-filter-menu"
            placement="below-start"
          >
            {([["all", T("全部")], ["active", T("进行中")], ["ended", T("已结束")]] as const).map(([value, label]) => (
              <button key={value} className={"menu-item" + (filter === value ? " active" : "")} role="menuitemradio" aria-checked={filter === value}
                onClick={() => { setFilter(value); setFilterMenu(null); }}>
                <span>{label}</span>
                {filter === value && <Icon name="check" size={13} />}
              </button>
            ))}
          </FloatingMenu>
        </div>
        <SearchField className="automation-search" value={search} onChange={setSearch} placeholder={T("搜索")} clearLabel={T("清除")} />
        <button className="save-light pill automation-add-btn" onClick={() => openEditor(newDraft(), "daily")}>
          <Icon name="plus" size={12} />{T("添加")}
        </button>
      </div>
    </div>
  );

  const deleteModal = deleteTarget ? (
    <div className="automation-delete-modal" role="alertdialog" aria-modal="true" aria-labelledby="automation-delete-title">
      <div className="automation-delete-copy">
        <h2 id="automation-delete-title">{T("删除自动化任务")}</h2>
        <p>{T("删除自动化“{0}”？历史运行结果也会一起删除。", [deleteTarget.name])}</p>
      </div>
      <div className="automation-delete-actions">
        <button className="subtle-btn" onClick={() => setConfirmDelete(null)}>{T("取消")}</button>
        <button className="danger-btn" onClick={() => remove(deleteTarget.id)}>{T("删除")}</button>
      </div>
    </div>
  ) : null;

  return (
    <div className="page automation-page">
      {!selected && header}
      <div className="page-scroll">
        <div className="automation-content">
          {selected ? renderDetail() : automations.length === 0 ? (
            <div className="automation-empty">
              <Icon name="calendarCheck" size={40} strokeWidth={1.2} />
              <div className="automation-empty-title">{T("安排任务")}</div>
              <p>{T("KL 可以帮你处理持续性任务，让你不必亲自动手。")}</p>
              <div className="automation-templates">
                {TEMPLATES.map((template) => (
                  <button key={template.title} className="automation-template" onClick={() => {
                    openEditor(newDraft({ name: T(template.title), prompt: T(template.description) }), "daily");
                  }}>
                    <span className="automation-template-emoji">{template.emoji}</span>
                    <span className="grow">
                      <span className="ttl">{T(template.title)}</span>
                      <span className="sub">{T(template.description)}</span>
                    </span>
                  </button>
                ))}
              </div>
            </div>
          ) : (
            <>
              {visible.length === 0 && <div className="page-empty">{T("暂无定时任务")}</div>}
              <div className="automation-list">
                {visible.map((item) => (
                  <button key={item.id} className={"automation-row" + (selectedId === item.id ? " active" : "")} onClick={() => setSelectedId(item.id)}>
                    <span className={"automation-dot" + (item.enabled ? " on" : "")} />
                    <span className="automation-row-name">{item.name}</span>
                    <span className="automation-row-chev"><Icon name="chevR" size={11} /></span>
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
      </div>
      <ModalLayer open={Boolean(editing)} className="automation-modal-mask" onBackdrop={closeEditor}>
        {renderEditorModal()}
      </ModalLayer>
      <ModalLayer open={Boolean(deleteTarget)} className="automation-modal-mask" onBackdrop={() => setConfirmDelete(null)}>
        {deleteModal}
      </ModalLayer>
    </div>
  );
}
