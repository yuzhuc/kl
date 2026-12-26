export interface UsageRow {
  id: string;
  title: string;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  updatedAt: string;
}

function rec(v: unknown): Record<string, unknown> {
  return v !== null && typeof v === "object" ? (v as Record<string, unknown>) : {};
}

function strField(r: Record<string, unknown>, ...keys: string[]): string {
  for (const k of keys) {
    const v = r[k];
    if (typeof v === "string" && v) return v;
  }
  return "";
}

function numField(r: Record<string, unknown>, ...keys: string[]): number {
  for (const k of keys) {
    const v = r[k];
    if (typeof v === "number" && Number.isFinite(v)) return v;
  }
  return 0;
}

export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  return unit === 0 ? bytes + " B" : value.toFixed(1).replace(/\.0$/, "") + " " + units[unit];
}

/** Per-session usage persisted in the state file (PascalCase from Avalonia, camelCase from Tauri). */
export function collectSessionUsage(state: unknown): UsageRow[] {
  const root = rec(state);
  const workspaces = Array.isArray(root.workspaces) ? root.workspaces : Array.isArray(root.Workspaces) ? root.Workspaces : [];
  const rows: UsageRow[] = [];
  for (const w of workspaces) {
    const wr = rec(w);
    const sessions = Array.isArray(wr.sessions) ? wr.sessions : Array.isArray(wr.Sessions) ? wr.Sessions : [];
    for (const s of sessions) {
      const sr = rec(s);
      const input = numField(sr, "InputTokens", "inputTokens");
      const output = numField(sr, "OutputTokens", "outputTokens");
      const cost = numField(sr, "CostUsd", "costUsd");
      if (input <= 0 && output <= 0 && cost <= 0) continue;
      const id = strField(sr, "Id", "id");
      rows.push({
        id,
        title: strField(sr, "Title", "title") || id || "—",
        inputTokens: input,
        outputTokens: output,
        costUsd: cost,
        updatedAt: strField(sr, "UpdatedAt", "updatedAt"),
      });
    }
  }
  rows.sort((a, b) => b.inputTokens + b.outputTokens - (a.inputTokens + a.outputTokens));
  return rows;
}

export function usageTotals(rows: UsageRow[]): { input: number; output: number; cost: number } {
  return rows.reduce(
    (acc, r) => ({ input: acc.input + r.inputTokens, output: acc.output + r.outputTokens, cost: acc.cost + r.costUsd }),
    { input: 0, output: 0, cost: 0 },
  );
}

const SENSITIVE = /api[-_]?key|secret|token|password|passwd/i;

/** Flatten a (server-redacted) config object into display rows; sensitive-looking keys stay masked. */
export function flattenConfig(value: unknown): Array<[string, string]> {
  const out: Array<[string, string]> = [];
  const walk = (v: unknown, key: string, depth: number): void => {
    if (v !== null && typeof v === "object" && !Array.isArray(v) && depth < 2) {
      const entries = Object.entries(v as Record<string, unknown>);
      if (entries.length === 0) {
        out.push([key, "{}"]);
        return;
      }
      for (const [k, val] of entries) walk(val, key ? key + "." + k : k, depth + 1);
      return;
    }
    if (SENSITIVE.test(key)) out.push([key, "•••"]);
    else if (Array.isArray(v)) out.push([key, JSON.stringify(v)]);
    else if (v !== null && typeof v === "object") out.push([key, JSON.stringify(v)]);
    else out.push([key, v === null || v === undefined ? "" : String(v)]);
  };
  walk(value, "", 0);
  return out;
}

export interface AuditRow {
  timestamp: string;
  tool: string;
  action: string;
  decision: string;
  ok: boolean;
  durationMs: number;
  resource: string;
  error: string;
}

export function parseAuditRecords(raw: unknown): AuditRow[] {
  const r = rec(raw);
  const arr = Array.isArray(raw) ? raw : Array.isArray(r.records) ? r.records : Array.isArray(r.items) ? r.items : [];
  return arr.map((x) => {
    const row = rec(x);
    return {
      timestamp: strField(row, "timestamp", "time", "ts"),
      tool: strField(row, "tool", "name") || "—",
      action: strField(row, "action"),
      decision: strField(row, "decision"),
      ok: row.ok !== false,
      durationMs: numField(row, "duration_ms", "durationMs"),
      resource: strField(row, "resource"),
      error: strField(row, "error"),
    };
  });
}

export function summarizeAudit(rows: AuditRow[]): { total: number; ok: number; failed: number; durationMs: number; byTool: Array<[string, number]> } {
  const counts = new Map<string, number>();
  let ok = 0;
  let durationMs = 0;
  for (const r of rows) {
    if (r.ok) ok += 1;
    durationMs += r.durationMs;
    counts.set(r.tool, (counts.get(r.tool) ?? 0) + 1);
  }
  const byTool = [...counts.entries()].sort((a, b) => b[1] - a[1]);
  return { total: rows.length, ok, failed: rows.length - ok, durationMs, byTool };
}
