import { describe, expect, it } from "vitest";
import { validateProviderProfile } from "./providerProfile";

describe("provider profile validation", () => {
  it("requires a name and full http(s) website", () => {
    expect(validateProviderProfile({ displayName: "", website: "" })).toBe("name-required");
    expect(validateProviderProfile({ displayName: "DeepSeek", website: "deepseek.com" })).toBe("website-invalid");
    expect(validateProviderProfile({ displayName: "DeepSeek", website: "ftp://deepseek.com" })).toBe("website-invalid");
    expect(validateProviderProfile({ displayName: "DeepSeek", website: "https://deepseek.com" })).toBeNull();
  });
});
