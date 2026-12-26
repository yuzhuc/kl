import { describe, expect, it } from "vitest";
import { buildDisplayPrompt, buildModelPrompt, collapseAttachmentPrompt, isSupportedAttachment, splitAttachmentPrompt } from "./attachments";

describe("attachments", () => {
  it("accepts text attachments and rejects binaries", () => {
    expect(isSupportedAttachment("C:\\work\\main.ts")).toBe(true);
    expect(isSupportedAttachment("C:\\work\\image.png")).toBe(false);
  });

  it("builds separate model and display prompts", () => {
    const files = [{ name: "main.ts", path: "C:\\work\\main.ts", content: "const x = 1;" }];
    expect(buildModelPrompt("fix", files)).toContain("<attachment name=\"main.ts\"");
    expect(buildDisplayPrompt("fix", files)).toBe("fix\n\n附件：main.ts");
    const model = buildModelPrompt("fix", files);
    expect(collapseAttachmentPrompt(model)).toBe("fix\n\n附件：main.ts");
    expect(splitAttachmentPrompt(model)).toEqual({ display: "fix\n\n附件：main.ts", apiText: model });
  });
});