export function asRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

export function asArray(value: unknown, ...keys: string[]): unknown[] {
  if (Array.isArray(value)) return value;
  const record = asRecord(value);
  for (const key of keys) {
    if (Array.isArray(record[key])) return record[key] as unknown[];
  }
  return [];
}

export function str(value: unknown, ...keys: string[]): string {
  const record = asRecord(value);
  for (const key of keys) {
    const item = record[key];
    if (typeof item === "string" && item) return item;
  }
  return typeof value === "string" ? value : "";
}

export function num(value: unknown, fallback = 0): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

export function bool(value: unknown, keyOrFallback?: string | boolean, fallback = false): boolean {
  if (typeof keyOrFallback === "string") {
    const item = asRecord(value)[keyOrFallback];
    return typeof item === "boolean" ? item : fallback;
  }
  if (typeof value === "boolean") return value;
  return typeof keyOrFallback === "boolean" ? keyOrFallback : fallback;
}
