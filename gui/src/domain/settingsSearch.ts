import type { Pane } from "../lib/model";

export interface SettingsPaneDef {
  pane: Pane;
  group: string;
  zh: string;
  en: string;
  subtitleZh: string;
  subtitleEn: string;
  keywords: string[];
}

export const SETTINGS_GROUP_ZH = ["个人", "集成", "编码"] as const;
export const SETTINGS_GROUP_EN = ["Personal", "Integrations", "Coding"] as const;

export const SETTINGS_PANE_DEFS: SettingsPaneDef[] = [
  { pane: "General", group: "个人", zh: "常规", en: "General", subtitleZh: "", subtitleEn: "", keywords: ["通用", "完全访问", "权限", "语言", "kl home", "打开文件", "终端 shell", "关闭窗口", "登录时启动", "底部面板", "默认终端位置", "自动归档", "压缩历史", "推理强度", "插件", "上下文窗口", "发送快捷键", "后续消息", "general", "language", "shell", "close window", "startup", "archive", "compress", "reasoning", "follow-up"] },
  { pane: "Notifications", group: "个人", zh: "通知", en: "Notifications", subtitleZh: "", subtitleEn: "", keywords: ["通知", "轮次完成", "权限通知", "问题通知", "提示音", "notifications", "permission", "question", "sound"] },
  { pane: "Import", group: "个人", zh: "导入", en: "Import", subtitleZh: "将其他 AI 应用的设置、项目和聊天导入 KL", subtitleEn: "Import settings, projects and chats from other AI apps into KL", keywords: ["导入", "codex", "claude", "agents.md", "技能", "源目录", "扫描", "import", "skills"] },
  { pane: "Appearance", group: "个人", zh: "外观", en: "Appearance", subtitleZh: "", subtitleEn: "", keywords: ["外观", "主题", "深色", "浅色", "强调色", "对比度", "字体", "字号", "代码字体", "动画", "减少动态效果", "透明度", "光标", "diff", "appearance", "theme", "accent", "contrast", "font", "motion", "cursor"] },
  { pane: "Archived", group: "个人", zh: "已归档的聊天", en: "Archived chats", subtitleZh: "", subtitleEn: "", keywords: ["归档", "已归档", "会话", "聊天", "恢复", "archived", "chats", "restore"] },
  { pane: "Storage", group: "个人", zh: "存储空间", en: "Storage space", subtitleZh: "", subtitleEn: "", keywords: ["存储", "空间", "清理", "缓存", "日志", "附件", "storage", "cache", "clean", "disk"] },
  { pane: "Config", group: "个人", zh: "配置", en: "Config", subtitleZh: "配置新聊天的权限、网页访问和智能体回复", subtitleEn: "Configure permissions, web access and agent replies for new chats", keywords: ["配置", "config.toml", "键", "刷新", "config"] },
  { pane: "Models", group: "个人", zh: "模型与连接", en: "Models and connections", subtitleZh: "KL Core 执行所有模型调用；这里只保存默认选择和凭据。", subtitleEn: "KL Core performs all model calls; only defaults and credentials are stored here.", keywords: ["模型", "默认模型", "推理强度", "质量模式", "智能体预设", "models", "default model", "quality", "agent preset"] },
  { pane: "Personalization", group: "个人", zh: "个性化", en: "Personalization", subtitleZh: "", subtitleEn: "", keywords: ["个性化", "自定义指令", "个性化性格", "推理强度", "personalization", "instructions", "personality"] },
  { pane: "Memory", group: "个人", zh: "记忆", en: "Memory", subtitleZh: "用户记忆对所有项目生效；工作区记忆只属于当前项目。", subtitleEn: "User memory applies to all projects; workspace memory belongs only to the current project.", keywords: ["记忆", "memory", "删除"] },
  { pane: "Shortcuts", group: "个人", zh: "键盘快捷键", en: "Keyboard shortcuts", subtitleZh: "", subtitleEn: "", keywords: ["键盘快捷键", "快捷键", "shortcut", "keyboard", "ctrl"] },
  { pane: "Providers", group: "个人", zh: "模型提供商", en: "Model providers", subtitleZh: "连接你使用的模型提供商；请求地址、协议和密钥由 KL Core 管理。", subtitleEn: "Connect the model providers you use; URLs, protocols and keys are managed by KL Core.", keywords: ["提供商", "provider", "api key", "url", "协议", "模型"] },
  { pane: "Usage", group: "个人", zh: "使用情况和计费", en: "Usage and billing", subtitleZh: "", subtitleEn: "", keywords: ["用量", "使用情况", "计费", "token", "费用", "usage", "billing", "cost"] },
  { pane: "Plugins", group: "集成", zh: "插件", en: "Plugins", subtitleZh: "管理插件、技能和 MCP", subtitleEn: "Manage plugins, skills and MCP", keywords: ["插件", "技能", "mcp", "plugin", "skill", "marketplace"] },
  { pane: "Passwords", group: "集成", zh: "密码", en: "Passwords", subtitleZh: "", subtitleEn: "", keywords: ["密码", "凭证", "api key", "provider", "credentials", "passwords"] },
  { pane: "CloudPc", group: "集成", zh: "云电脑", en: "Cloud PC", subtitleZh: "管理云端浏览设置和已保存的网站 Cookie", subtitleEn: "Manage cloud browser settings and saved site cookies", keywords: ["云电脑", "云", "cloud", "pc", "remote"] },
  { pane: "Hooks", group: "编码", zh: "钩子", en: "Hooks", subtitleZh: "通过配置和已启用的插件管理生命周期钩子。", subtitleEn: "Manage lifecycle hooks through configuration and enabled plugins.", keywords: ["钩子", "hooks", "hook"] },
  { pane: "Connections", group: "编码", zh: "连接", en: "Connections", subtitleZh: "", subtitleEn: "", keywords: ["连接", "远程核心", "tcp", "tls", "证书", "endpoint", "connections", "remote", "core"] },
  { pane: "CodeReview", group: "编码", zh: "代码审查", en: "Code review", subtitleZh: "", subtitleEn: "", keywords: ["代码审查", "审查", "review", "pr", "pull request"] },
  { pane: "Git", group: "编码", zh: "Git", en: "Git", subtitleZh: "", subtitleEn: "", keywords: ["git", "分支", "工作树", "branch", "worktree"] },
  { pane: "Audit", group: "编码", zh: "审计日志", en: "Audit log", subtitleZh: "KL Core 记录的最近工具调用与审批决策。", subtitleEn: "Recent tool calls and approval decisions recorded by KL Core.", keywords: ["审计", "日志", "audit", "log"] },
  { pane: "Environments", group: "编码", zh: "环境", en: "Environments", subtitleZh: "本地环境用于指导 KL 如何为项目设置工作树。", subtitleEn: "The local environment tells KL how to set up worktrees for the project.", keywords: ["环境", "主目录", "工作区", "平台", "environments", "workspace", "platform"] },
  { pane: "Worktrees", group: "编码", zh: "工作树", en: "Worktrees", subtitleZh: "", subtitleEn: "", keywords: ["工作树", "worktree", "git", "分支"] },
];

export function matchesSettingsQuery(query: string, keywords: string[]): boolean {
  const tokens = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (tokens.length === 0) return true;
  const haystack = keywords.join(" ").toLowerCase();
  return tokens.every((token) => haystack.includes(token));
}

export function matchingSettingsPanes(query: string): Pane[] {
  if (!query.trim()) return SETTINGS_PANE_DEFS.map((def) => def.pane);
  return SETTINGS_PANE_DEFS
    .filter((def) => matchesSettingsQuery(query, [def.zh, def.en, def.pane, ...def.keywords]))
    .map((def) => def.pane);
}

export function paneDef(pane: Pane): SettingsPaneDef {
  return SETTINGS_PANE_DEFS.find((def) => def.pane === pane) ?? SETTINGS_PANE_DEFS[0];
}