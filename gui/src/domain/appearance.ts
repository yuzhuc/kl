import type { EffectiveTheme } from "../state/appStore";

export const UI_FONTS = [
  "Inter, 'Segoe UI Variable Text', 'Segoe UI', 'Microsoft YaHei UI', sans-serif",
  "'Segoe UI Variable Text', 'Segoe UI', 'Microsoft YaHei UI', sans-serif",
] as const;

export const CODE_FONTS = [
  "'Geist Mono', 'Cascadia Mono', Consolas, monospace",
  "'JetBrains Mono', 'Cascadia Mono', Consolas, monospace",
  "'Cascadia Mono', Consolas, monospace",
] as const;

export const FONT_WEIGHTS = [400, 500, 600] as const;

export const ACCENT_COLORS = [
  "#4D9FFF", "#3566F0", "#179E8A", "#FFCC38", "#FA70AB", "#FF8066", "#A25BFF", "#FFFFFF",
] as const;

export const UI_FONT_LABELS = ["Inter", "系统"] as const;
export const CODE_FONT_LABELS = ["Geist Mono", "JetBrains Mono", "系统等宽"] as const;
export const FONT_WEIGHT_LABELS = ["常规", "中等", "粗体"] as const;
export const ACCENT_COLOR_LABELS = ["默认", "蓝色", "绿色", "黄色", "粉色", "橙色", "紫色", "白色"] as const;

export interface AppearanceInput {
  effectiveTheme: EffectiveTheme;
  separateThemeSettings: boolean;
  accentColor: string;
  lightAccentColor: string;
  darkAccentColor: string;
  contrast: number;
  lightContrast: number;
  darkContrast: number;
  fontSize: number;
  codeFontSize: number;
  uiFontIndex: number;
  contentFontIndex: number;
  codeFontIndex: number;
  uiFontWeightIndex: number;
  contentFontWeightIndex: number;
  codeFontWeightIndex: number;
  translucentSidebar: boolean;
  usePointerCursor: boolean;
  diffMarkerMode: "color" | "markers";
  motionOn: boolean;
}

export function activeAccent(state: Pick<AppearanceInput, "effectiveTheme" | "separateThemeSettings" | "accentColor" | "lightAccentColor" | "darkAccentColor">): string {
  if (!state.separateThemeSettings) return state.accentColor;
  return state.effectiveTheme === "light" ? state.lightAccentColor : state.darkAccentColor;
}

export function activeContrast(state: Pick<AppearanceInput, "effectiveTheme" | "separateThemeSettings" | "contrast" | "lightContrast" | "darkContrast">): number {
  if (!state.separateThemeSettings) return state.contrast;
  return state.effectiveTheme === "light" ? state.lightContrast : state.darkContrast;
}

function parseHex(hex: string): [number, number, number] {
  const value = hex.replace("#", "");
  const full = value.length === 3 ? value.split("").map((char) => char + char).join("") : value.slice(0, 6);
  const parsed = Number.parseInt(full, 16);
  if (!Number.isFinite(parsed)) return [227, 228, 230];
  return [(parsed >> 16) & 255, (parsed >> 8) & 255, parsed & 255];
}

function toHex(rgb: [number, number, number]): string {
  return "#" + rgb.map((channel) => Math.max(0, Math.min(255, Math.round(channel))).toString(16).padStart(2, "0")).join("");
}

export function blendHex(from: string, to: string, amount: number): string {
  const a = parseHex(from);
  const b = parseHex(to);
  const t = Math.max(0, Math.min(1, amount));
  return toHex([
    a[0] + (b[0] - a[0]) * t,
    a[1] + (b[1] - a[1]) * t,
    a[2] + (b[2] - a[2]) * t,
  ]);
}

/** Matches the Avalonia contrast formula around the 50 midpoint. */
export function contrastTextColor(base: string, contrast: number, effectiveTheme: EffectiveTheme): string {
  const value = Math.max(0, Math.min(100, contrast));
  if (value === 50) return base;
  const background = effectiveTheme === "light" ? "#F7F7F8" : "#0F0F11";
  if (value < 50) return blendHex(base, background, ((50 - value) / 50) * 0.45);
  return blendHex(base, effectiveTheme === "light" ? "#000000" : "#FFFFFF", ((value - 50) / 50) * 0.25);
}

const CONTRAST_TOKENS: Array<[string, string, string]> = [
  ["--text", "#E3E4E6", "#1B1C1E"],
  ["--text2", "#A2A3A6", "#5A5C61"],
  ["--text3", "#7C7D81", "#7B7D82"],
  ["--text-caption", "#797A7E", "#85878C"],
  ["--sidebar-text", "#A3A3A5", "#4A4B50"],
  ["--sidebar-text-hover", "#E3E4E6", "#1B1C1E"],
  ["--sidebar-label", "#727275", "#85878C"],
];

export function appearanceCssVariables(state: AppearanceInput): Record<string, string> {
  const ui = UI_FONTS[Math.max(0, Math.min(UI_FONTS.length - 1, state.uiFontIndex))];
  const content = state.contentFontIndex === 1
    ? UI_FONTS[0]
    : state.contentFontIndex === 2 ? UI_FONTS[1] : ui;
  const code = CODE_FONTS[Math.max(0, Math.min(CODE_FONTS.length - 1, state.codeFontIndex))];
  const weight = (index: number) => String(FONT_WEIGHTS[Math.max(0, Math.min(FONT_WEIGHTS.length - 1, index))]);
  const contrast = activeContrast(state);
  const vars: Record<string, string> = {
    "--font-ui": ui,
    "--font-content": content,
    "--font-code": code,
    "--ui-font-weight": weight(state.uiFontWeightIndex),
    "--content-font-weight": weight(state.contentFontWeightIndex),
    "--code-font-weight": weight(state.codeFontWeightIndex),
    "--content-font-size": state.fontSize + "px",
    "--content-line-height": (state.fontSize + 8) + "px",
    "--content-secondary-size": Math.max(10, state.fontSize - 1) + "px",
    "--content-secondary-line-height": (state.fontSize + 6) + "px",
    "--code-font-size": state.codeFontSize + "px",
    "--code-line-height": Math.round(state.codeFontSize * 1.6) + "px",
    "--accent": activeAccent(state),
    "--terminal-cursor": activeAccent(state),
    "--control-accent": activeAccent(state),
  };
  for (const [token, dark, light] of CONTRAST_TOKENS) {
    vars[token] = contrastTextColor(state.effectiveTheme === "light" ? light : dark, contrast, state.effectiveTheme);
  }
  return vars;
}

export function applyAppearanceToDocument(state: AppearanceInput): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.dataset.theme = state.effectiveTheme;
  root.dataset.motion = state.motionOn ? "on" : "off";
  root.dataset.pointerCursor = state.usePointerCursor ? "true" : "false";
  root.dataset.diffMarkers = state.diffMarkerMode === "markers" ? "true" : "false";
  const vars = appearanceCssVariables(state);
  for (const [key, value] of Object.entries(vars)) root.style.setProperty(key, value);
  document.body.dataset.theme = state.effectiveTheme;
  document.body.dataset.motion = state.motionOn ? "on" : "off";
  document.body.dataset.translucent = state.translucentSidebar ? "true" : "false";
  document.body.style.fontSize = state.fontSize + "px";
}