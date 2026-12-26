import Icon from "../../components/Icon";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";
import FloatingMenu from "./FloatingMenu";

const FILTERS = [
  ["priority", "优先事项部分"],
  ["pinned", "已置顶"],
  ["automations", "定时任务"],
] as const;

export default function NotificationMenu({
  open,
  anchor,
  filter,
  onFilter,
  onMarkAllRead,
  onArchive,
  onClose,
}: {
  open: boolean;
  anchor: HTMLElement | null;
  filter: string;
  onFilter: (filter: string) => void;
  onMarkAllRead: () => void;
  onArchive: () => void;
  onClose: () => void;
}) {
  const lang = useAppStore((state) => state.lang);
  const T = (zh: string) => t(zh, lang);
  return (
    <FloatingMenu open={open} anchor={anchor} onClose={onClose} className="notification-menu-pop" placement="below-start" presenceMs={100}>
      <div className="menu-label">{T("显示")}</div>
      {FILTERS.map(([id, label]) => (
        <button
          key={id}
          className="menu-item"
          role="menuitemradio"
          aria-checked={filter === id}
          onClick={() => onFilter(id)}
        >
          <span>{T(label)}</span>
          {filter === id && <span className="sc"><Icon name="check" size={13} /></span>}
        </button>
      ))}
      <div className="menu-sep" />
      <button className="menu-item" role="menuitem" onClick={onMarkAllRead}>{T("全部标为已读")}</button>
      <button className="menu-item" role="menuitem" onClick={onArchive}>{T("归档聊天")}</button>
    </FloatingMenu>
  );
}