import { describe, expect, it } from "vitest";
import { isLoopbackHost, normalizeFingerprint, parseRemoteEndpoint, validateRemoteConnection } from "./remoteCore";

describe("remote Core connection validation", () => {
  it("parses tcp and tls endpoints with ports", () => {
    expect(parseRemoteEndpoint("tcp://127.0.0.1:7788")).toEqual({ host: "127.0.0.1", port: 7788, secure: false });
    expect(parseRemoteEndpoint("tls://core.example:7788")).toEqual({ host: "core.example", port: 7788, secure: true });
    expect(parseRemoteEndpoint("tls://core.example:99999")).toBeNull();
    expect(parseRemoteEndpoint("https://core.example:7788")).toBeNull();
  });

  it("requires a token for non-loopback endpoints and a fingerprint for tls", () => {
    expect(isLoopbackHost("localhost")).toBe(true);
    expect(isLoopbackHost("::1")).toBe(true);
    expect(validateRemoteConnection("tcp://192.168.1.2:7788", "", "")).toBe("token-required");
    expect(validateRemoteConnection("tcp://192.168.1.2:7788", "secret", "")).toBeNull();
    expect(validateRemoteConnection("tls://core.example:7788", "secret", "aa".repeat(32))).toBeNull();
    expect(validateRemoteConnection("tls://core.example:7788", "secret", "")).toBe("tls-fingerprint-required");
    expect(normalizeFingerprint("AA:BB")).toBe("aabb");
  });
});
