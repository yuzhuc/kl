import Icon from "../../components/Icon";
import { t } from "../../i18n";
import { useAppStore } from "../../state/appStore";

/** Avalonia ContentHost row 0: keeps non-chat pages below a 48px toolbar with its sidebar toggle. */
export default function ContentTopBar() {
  const lang = useAppStore((state) => state.lang);
  const label = t("切换侧边栏", lang);
  return (
    <div className="content-topbar">
      <button
        className="icon-btn"
        title={label}
        aria-label={label}
        onClick={() => useAppStore.getState().toggleSidebar()}
      >
        <Icon name="panelLeft" size={15} />
      </button>
    </div>
  );
}