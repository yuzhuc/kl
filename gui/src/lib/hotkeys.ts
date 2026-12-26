export interface KeyEventLike {
  key: string;
  code?: string;
  ctrlKey?: boolean;
  metaKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
}

export type ShortcutAction =
  | "newChat"
  | "archiveChat"
  | "copyLastCodeBlock"
  | "markUnread"
  | "togglePin"
  | "searchSessions"
  | "openSettings"
  | "toggleTerminal"
  | "closeWindow"
  | "quit"
  | "newEphemeral"
  | "openFolder"
  | "toggleSidebar"
  | "toggleNavPanel"
  | "switchChatWork"
  | "browserNewTab"
  | "browserReload"
  | "previousSidebarItem"
  | "nextSidebarItem"
  | "previousTab"
  | "nextTab"
  | "zoomIn"
  | "zoomOut"
  | "zoomReset"
  | "fullscreen"
  | "showShortcuts";

export interface ShortcutDefinition {
  id: ShortcutAction;
  zh: string;
  en: string;
  descriptionZh: string;
  descriptionEn: string;
  defaultGesture: string;
}

export const SHORTCUT_DEFINITIONS: ShortcutDefinition[] = [
  { id: "newChat", zh: "新聊天", en: "New chat", descriptionZh: "开始新聊天", descriptionEn: "Start a new chat", defaultGesture: "Ctrl+N" },
  { id: "archiveChat", zh: "归档聊天", en: "Archive chat", descriptionZh: "归档当前聊天", descriptionEn: "Archive the current chat", defaultGesture: "Ctrl+Shift+A" },
  { id: "copyLastCodeBlock", zh: "复制最后一个代码块", en: "Copy last code block", descriptionZh: "复制当前聊天中助手提供的最后一个代码块", descriptionEn: "Copy the last assistant code block", defaultGesture: "Ctrl+Shift+;" },
  { id: "markUnread", zh: "标记为未读", en: "Mark as unread", descriptionZh: "将当前聊天标记为未读", descriptionEn: "Mark the current chat unread", defaultGesture: "Ctrl+Shift+U" },
  { id: "togglePin", zh: "切换置顶状态", en: "Toggle pin", descriptionZh: "置顶或取消置顶当前聊天", descriptionEn: "Pin or unpin the current chat", defaultGesture: "Ctrl+Alt+P" },
  { id: "searchSessions", zh: "搜索会话", en: "Search chats", descriptionZh: "在侧边栏中搜索聊天", descriptionEn: "Search chats in the sidebar", defaultGesture: "Ctrl+F" },
  { id: "openSettings", zh: "打开设置", en: "Open settings", descriptionZh: "打开设置页面", descriptionEn: "Open settings", defaultGesture: "Ctrl+," },
  { id: "toggleTerminal", zh: "切换终端", en: "Toggle terminal", descriptionZh: "显示或隐藏集成终端面板", descriptionEn: "Show or hide the integrated terminal", defaultGesture: "Ctrl+`" },
  { id: "closeWindow", zh: "关闭窗口", en: "Close window", descriptionZh: "关闭当前窗口", descriptionEn: "Close the current window", defaultGesture: "Ctrl+Shift+W" },
  { id: "quit", zh: "退出", en: "Quit", descriptionZh: "退出 KL 后台", descriptionEn: "Quit KL background", defaultGesture: "Ctrl+Q" },
  { id: "newEphemeral", zh: "新建临时聊天", en: "New ephemeral chat", descriptionZh: "开始临时聊天", descriptionEn: "Start an ephemeral chat", defaultGesture: "Ctrl+Shift+N" },
  { id: "openFolder", zh: "打开文件夹", en: "Open folder", descriptionZh: "选择文件夹并加入工作区", descriptionEn: "Choose a folder to add as workspace", defaultGesture: "Ctrl+O" },
  { id: "toggleSidebar", zh: "显示/隐藏侧边栏", en: "Toggle sidebar", descriptionZh: "显示或隐藏左侧侧边栏", descriptionEn: "Show or hide the left sidebar", defaultGesture: "Ctrl+Shift+S" },
  { id: "toggleNavPanel", zh: "显示/隐藏导航面板", en: "Toggle navigation panel", descriptionZh: "显示或隐藏导航面板", descriptionEn: "Show or hide the navigation panel", defaultGesture: "Ctrl+Shift+E" },
  { id: "switchChatWork", zh: "切换 Chat/Work", en: "Switch Chat/Work", descriptionZh: "在 Chat 和 Work 模式之间切换", descriptionEn: "Switch between Chat and Work", defaultGesture: "Ctrl+Alt+B" },
  { id: "browserNewTab", zh: "新建标签页", en: "New browser tab", descriptionZh: "在右侧面板新建浏览器标签页", descriptionEn: "Open a new browser tab", defaultGesture: "Ctrl+T" },
  { id: "browserReload", zh: "重新加载页面", en: "Reload page", descriptionZh: "重新加载当前浏览器标签页", descriptionEn: "Reload the active browser tab", defaultGesture: "Ctrl+R" },
  { id: "previousSidebarItem", zh: "上一个侧边栏项目", en: "Previous sidebar item", descriptionZh: "选择侧边栏中的上一个项目", descriptionEn: "Select the previous sidebar item", defaultGesture: "Ctrl+Alt+[" },
  { id: "nextSidebarItem", zh: "下一个侧边栏项目", en: "Next sidebar item", descriptionZh: "选择侧边栏中的下一个项目", descriptionEn: "Select the next sidebar item", defaultGesture: "Ctrl+Alt+]" },
  { id: "previousTab", zh: "上一个标签页", en: "Previous tab", descriptionZh: "切换到上一个标签页", descriptionEn: "Activate the previous panel tab", defaultGesture: "Ctrl+Shift+[" },
  { id: "nextTab", zh: "下一个标签页", en: "Next tab", descriptionZh: "切换到下一个标签页", descriptionEn: "Activate the next panel tab", defaultGesture: "Ctrl+Shift+]" },
  { id: "zoomIn", zh: "放大", en: "Zoom in", descriptionZh: "增大内容字体", descriptionEn: "Increase content font size", defaultGesture: "Ctrl+Shift+=" },
  { id: "zoomOut", zh: "缩小", en: "Zoom out", descriptionZh: "减小内容字体", descriptionEn: "Decrease content font size", defaultGesture: "Ctrl+-" },
  { id: "zoomReset", zh: "实际大小", en: "Reset zoom", descriptionZh: "将内容字体恢复为默认大小", descriptionEn: "Reset content font size", defaultGesture: "Ctrl+0" },
  { id: "fullscreen", zh: "切换全屏", en: "Toggle fullscreen", descriptionZh: "进入或退出全屏", descriptionEn: "Enter or leave fullscreen", defaultGesture: "F11" },
  { id: "showShortcuts", zh: "显示键盘快捷键", en: "Keyboard shortcuts", descriptionZh: "打开设置中的键盘快捷键页面", descriptionEn: "Open keyboard shortcuts in settings", defaultGesture: "Ctrl+/" },
];

const definitionsById = new Map(SHORTCUT_DEFINITIONS.map((definition) => [definition.id, definition]));

export function isModifierOnlyKey(key: string): boolean {
  return key === "Control" || key === "Alt" || key === "Shift" || key === "Meta";
}

const SHIFTED_CODE_KEYS: Record<string, string> = {
  Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\",
  Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
};

const SHIFTED_KEYS: Record<string, string> = {
  "~": "`", "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0",
  "_": "-", "+": "=", "{": "[", "}": "]", "|": "\\", ":": ";", '"': "'", "<": ",", ">": ".", "?": "/",
};

/** Formats a keyboard event as "Ctrl+Shift+Alt+Key", matching Avalonia shortcut capture. */
export function formatCombo(e: KeyEventLike): string {
  if (isModifierOnlyKey(e.key)) return "";
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.shiftKey) parts.push("Shift");
  if (e.altKey) parts.push("Alt");
  if (e.metaKey) parts.push("Win");
  let key = e.key;
  if (e.shiftKey) {
    const byCode = e.code ? SHIFTED_CODE_KEYS[e.code] : undefined;
    key = byCode ?? SHIFTED_KEYS[key] ?? key;
  }
  if (key === " ") key = "Space";
  if (key.length === 1 && /[a-z]/i.test(key)) key = key.toUpperCase();
  const isFunctionKey = /^F([1-9]|1[0-2])$/.test(key);
  if (parts.length === 0 && !isFunctionKey) return "";
  parts.push(key);
  return parts.join("+");
}

function sameGesture(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

export function findBinding(overrides: Record<string, string>, combo: string): string | null {
  for (const [action, bound] of Object.entries(overrides)) {
    if (sameGesture(bound, combo)) return action;
  }
  return null;
}

export function shortcutGesture(action: ShortcutAction, overrides: Record<string, string>): string {
  const value = overrides[action];
  return value && value.trim() ? value.trim() : definitionsById.get(action)?.defaultGesture ?? "";
}

export function matchShortcutAction(e: KeyEventLike, overrides: Record<string, string>): ShortcutAction | null {
  const combo = formatCombo(e);
  if (!combo) return null;
  for (const definition of SHORTCUT_DEFINITIONS) {
    if (sameGesture(shortcutGesture(definition.id, overrides), combo)) return definition.id;
  }
  return null;
}

export function shortcutConflict(
  action: ShortcutAction,
  gesture: string,
  overrides: Record<string, string>,
): ShortcutDefinition | null {
  for (const definition of SHORTCUT_DEFINITIONS) {
    if (definition.id === action) continue;
    if (sameGesture(shortcutGesture(definition.id, overrides), gesture)) return definition;
  }
  return null;
}

export type BuiltinShortcut =
  | "new-session"
  | "new-window-session"
  | "open-workspace"
  | "close-window"
  | "find"
  | "open-settings"
  | "open-shortcuts"
  | "zoom-in"
  | "zoom-out"
  | "zoom-reset";

export function matchBuiltinShortcut(e: KeyEventLike): BuiltinShortcut | null {
  if (!e.ctrlKey && !e.metaKey) return null;
  const k = e.key.toLowerCase();
  if (k === "n" && e.shiftKey) return "new-window-session";
  if (k === "n") return "new-session";
  if (k === "o" && !e.shiftKey) return "open-workspace";
  if (k === "q") return "close-window";
  if (k === "f") return "find";
  if (k === ",") return "open-settings";
  if (k === "/") return "open-shortcuts";
  if ((e.key === "=" || e.key === "+") && e.shiftKey) return "zoom-in";
  if (e.key === "-") return "zoom-out";
  if (e.key === "0") return "zoom-reset";
  return null;
}
