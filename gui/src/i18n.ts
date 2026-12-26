import { defineI18n } from "@yuzhuc/i18n";
import zhPack from "./i18n/zh.json";
import enPack from "./i18n/en.json";

export type Lang = "zh" | "en";
export type LanguagePreference = "system" | Lang;

export function resolveLanguagePreference(value: string | null | undefined): LanguagePreference {
  const normalized = (value ?? "").trim().toLowerCase();
  if (normalized === "en" || normalized.startsWith("en-")) return "en";
  if (normalized === "zh" || normalized.startsWith("zh-")) return "zh";
  return "system";
}

export function resolveLanguage(preference: LanguagePreference, systemLanguage = ""): Lang {
  if (preference !== "system") return preference;
  return systemLanguage.trim().toLowerCase().startsWith("zh") ? "zh" : "en";
}

const zhFlat = zhPack as Record<string, string>;
const enFlat = enPack as Record<string, string>;

// @yuzhuc/i18n resolves keys as nested paths ("S.abc" -> S -> abc), while the
// packs inherited from the Avalonia shell are flat ("S.abc12345" -> text).
// Nest once at startup; the pack files themselves stay flat per-language.
function nest(flat: Record<string, string>): { S: Record<string, string> } {
  const S: Record<string, string> = {};
  for (const [key, value] of Object.entries(flat)) {
    S[key.startsWith("S.") ? key.slice(2) : key] = value;
  }
  return { S };
}

export const i18n = defineI18n({
  locales: ["zh", "en"] as const,
  defaultLocale: "zh",
  messages: { zh: nest(zhFlat), en: nest(enFlat) },
} as never);

type Translator = (key: string, values?: Record<string, unknown>) => string;
const translators: Record<Lang, Translator> = {
  zh: i18n.createTranslator("zh") as unknown as Translator,
  en: i18n.createTranslator("en") as unknown as Translator,
};

// Same lookup the Avalonia shell uses: Chinese source text -> S.<sha256[:8]> key.
const zhTextToKey = new Map<string, string>();
for (const [key, text] of Object.entries(zhFlat)) {
  if (!zhTextToKey.has(text)) zhTextToKey.set(text, key);
}

function applyPositional(text: string, values?: Array<string | number>): string {
  if (!values) return text;
  return text.replace(/\{(\d+)\}/g, (m, n) => {
    const v = values[Number(n)];
    return v === undefined ? m : String(v);
  });
}

export function t(text: string, lang: Lang, values?: Array<string | number>): string {
  const key = zhTextToKey.get(text);
  if (!key) return applyPositional(text, values);
  if (lang === "zh" && !values) return text;
  const args = values
    ? Object.fromEntries(values.map((v, i) => [String(i), v]))
    : undefined;
  const out = translators[lang](key, args);
  // Library echoes the key when it cannot resolve; never show raw keys.
  return out === key ? applyPositional(text, values) : out;
}