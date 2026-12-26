export interface McpToolRow {
  name: string;
  description: string;
}

export function looksLikeGuiStateBackup(value: unknown): boolean {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return false;
  const root = value as Record<string, unknown>;
  return Object.prototype.hasOwnProperty.call(root, "Workspaces")
    || Object.prototype.hasOwnProperty.call(root, "workspaces");
}

export function parseMcpTools(value: unknown): McpToolRow[] {
  const root = value !== null && typeof value === "object" ? value as Record<string, unknown> : {};
  const rows = Array.isArray(value) ? value : Array.isArray(root.tools) ? root.tools : [];
  return rows.map((item) => {
    const row = item !== null && typeof item === "object" ? item as Record<string, unknown> : {};
    return {
      name: typeof row.name === "string" ? row.name : "",
      description: typeof row.description === "string" ? row.description : "",
    };
  }).filter((row) => row.name.length > 0);
}