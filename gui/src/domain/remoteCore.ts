export type RemoteCoreError = "endpoint-invalid" | "token-required" | "fingerprint-invalid" | "tls-fingerprint-required";

export function normalizeFingerprint(value: string): string {
  return value.replace(/[\s:]/g, "").toLowerCase();
}

export function parseRemoteEndpoint(value: string): { host: string; port: number; secure: boolean } | null {
  const match = /^(tcp|tls):\/\/(\[[^\]]+\]|[^/:?#]+):(\d+)$/i.exec(value.trim());
  if (!match) return null;
  const port = Number(match[3]);
  if (!Number.isInteger(port) || port < 1 || port > 65535) return null;
  return { host: match[2].replace(/^\[|\]$/g, ""), port, secure: match[1].toLowerCase() === "tls" };
}

export function isLoopbackHost(host: string): boolean {
  const value = host.trim().toLowerCase();
  return value === "localhost" || value === "::1" || /^127(?:\.\d{1,3}){3}$/.test(value);
}

export function validateRemoteConnection(endpoint: string, token: string, fingerprint: string): RemoteCoreError | null {
  const trimmed = endpoint.trim();
  if (!trimmed) return null;
  const parsed = parseRemoteEndpoint(trimmed);
  if (!parsed) return "endpoint-invalid";
  if (!token.trim() && !isLoopbackHost(parsed.host)) return "token-required";
  const normalized = normalizeFingerprint(fingerprint);
  if (normalized && !/^[0-9a-f]{64}$/.test(normalized)) return "fingerprint-invalid";
  if (parsed.secure && !normalized) return "tls-fingerprint-required";
  return null;
}
