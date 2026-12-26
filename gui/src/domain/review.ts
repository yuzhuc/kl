export interface ReviewFindingRow {
  severity: string;
  location: string;
  rule: string;
  evidence: string;
  recommendation: string;
}

export interface ParsedReviewResult {
  summary: string;
  findings: ReviewFindingRow[];
}

function asRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

function asText(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export function parseReviewResult(result: unknown): ParsedReviewResult {
  let root: Record<string, unknown>;
  if (typeof result === "string") {
    try {
      const parsed: unknown = JSON.parse(result);
      if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
        return { summary: result, findings: [] };
      }
      root = asRecord(parsed);
    } catch {
      return { summary: result, findings: [] };
    }
  } else {
    root = asRecord(result);
  }

  const raw = Array.isArray(root.findings) ? root.findings : [];
  const findings = raw.flatMap((item): ReviewFindingRow[] => {
    const row = asRecord(item);
    if (Object.keys(row).length === 0) return [];
    const file = asText(row.file);
    const parsedLine = typeof row.line === "number" ? row.line : Number(row.line);
    const line = Number.isFinite(parsedLine) && parsedLine > 0 ? Math.trunc(parsedLine) : 0;
    return [{
      severity: asText(row.severity) || "info",
      location: file ? (line > 0 ? `${file}:${line}` : file) : "(workspace)",
      rule: asText(row.rule),
      evidence: asText(row.evidence),
      recommendation: asText(row.recommendation),
    }];
  });
  return { summary: asText(root.summary), findings };
}