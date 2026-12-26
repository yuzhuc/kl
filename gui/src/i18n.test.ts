import { describe, expect, it } from "vitest";
import { missingKeysIn } from "@yuzhuc/i18n";
import { i18n, resolveLanguage, resolveLanguagePreference, t } from "./i18n";
import zh from "./i18n/zh.json";
import en from "./i18n/en.json";

describe("i18n packs (@yuzhuc/i18n)", () => {
  it("zh/en key sets are identical", () => {
    expect(Object.keys(zh).sort()).toEqual(Object.keys(en).sort());
  });
  it("library reports no missing keys between locales", () => {
    const zhNest = (i18n as any).messages?.zh ?? (i18n as any)._messages?.zh;
    if (zhNest) {
      expect(missingKeysIn(zhNest, (i18n as any).messages.en ?? (i18n as any)._messages.en)).toEqual([]);
    }
  });
  it("translates a known key both ways", () => {
    expect(t("文件", "zh")).toBe("文件");
    expect(t("文件", "en")).toBe("File");
  });
  it("substitutes positional {0} placeholders", () => {
    const out = t("无法保存：{0}", "en", ["boom"]);
    expect(out).toContain("boom");
    expect(out).not.toContain("{0}");
  });
  it("falls back to source text for unknown strings", () => {
    expect(t("一句不存在的话", "en")).toBe("一句不存在的话");
  });
});

describe("language preference", () => {
  it("resolves the system locale and explicit preferences", () => {
    expect(resolveLanguagePreference("")).toBe("system");
    expect(resolveLanguagePreference("zh-Hans")).toBe("zh");
    expect(resolveLanguagePreference("en-US")).toBe("en");
    expect(resolveLanguage("system", "zh-CN")).toBe("zh");
    expect(resolveLanguage("system", "en-US")).toBe("en");
    expect(resolveLanguage("zh", "en-US")).toBe("zh");
  });
});