export const SUPPORTED_ATTACHMENT_EXTENSIONS = new Set([
  ".txt", ".md", ".json", ".jsonl", ".cs", ".ts", ".tsx", ".js", ".jsx", ".css", ".html",
  ".xml", ".yaml", ".yml", ".ps1", ".py", ".java", ".go", ".rs", ".sql", ".toml", ".ini",
  ".log", ".csv", ".csproj", ".props", ".targets", ".sln",
]);

export const MAX_ATTACHMENT_COUNT = 8;
export const MAX_ATTACHMENT_CHARACTERS = 100_000;

export function attachmentName(path: string): string {
  return path.split(/[/\\]/).filter(Boolean).pop() || path;
}

export function attachmentExtension(path: string): string {
  const name = attachmentName(path);
  const index = name.lastIndexOf(".");
  return index >= 0 ? name.slice(index).toLowerCase() : "";
}

export function isSupportedAttachment(path: string): boolean {
  return SUPPORTED_ATTACHMENT_EXTENSIONS.has(attachmentExtension(path));
}

export function buildModelPrompt(prompt: string, attachments: Array<{ name: string; path: string; content?: string }>): string {
  if (attachments.length === 0) return prompt;
  let out = prompt;
  for (const attachment of attachments) {
    out += `\n\n<attachment name="${attachment.name}" path="${attachment.path}">\n${attachment.content ?? ""}\n</attachment>`;
  }
  return out.trim();
}

export function buildDisplayPrompt(prompt: string, attachments: Array<{ name: string }>): string {
  if (attachments.length === 0) return prompt;
  const names = attachments.map((item) => item.name).join("、");
  return prompt.trim() ? `${prompt}\n\n附件：${names}` : `附件：${names}`;
}

export function collapseAttachmentPrompt(text: string): string {
  const names: string[] = [];
  const stripped = text.replace(/<attachment[^>]*name="([^"]*)"[^>]*>[\s\S]*?<\/attachment>/g, (_match, name: string) => {
    names.push(name);
    return "";
  }).trim();
  if (names.length === 0) return text;
  return (stripped ? stripped + "\n\n" : "") + "附件：" + names.join("、");
}

/** Separates the visible attachment summary from the original model prompt. */
export function splitAttachmentPrompt(text: string): { display: string; apiText?: string } {
  const display = collapseAttachmentPrompt(text);
  return display === text ? { display } : { display, apiText: text };
}