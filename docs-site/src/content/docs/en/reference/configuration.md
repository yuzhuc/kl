---
title: Configuration and Operations
description: KL home layout, runtime settings, diagnostics, limits, and backup guidance.
sidebar:
  order: 2
---

## KL home

KL keeps user state under `~/.kl` unless `--home` is provided:

| Path | Contents |
|---|---|
| `config.toml` | Providers, models, agent, policy, sandbox and review settings |
| `credentials/` | Provider keys and remote Core tokens managed by Core |
| `agents/` | Custom agent presets |
| `skills/` | User-level skills |
| `mcp.toml` | Enabled MCP servers |
| `sessions/` | Core-owned session data and event logs |
| `gui/state.json` | GUI workspaces, layout, automations and connection settings |
| `gui/webview2/` | Built-in browser profile; safe to rebuild |
| `plugins/` | Shared local plugin directory |
| `logs/core.log` | Detached local Core log |
| `server.json` | Local or remote endpoint discovery information |

Workspace-level `AGENTS.md`, `.kl/memory/` and project skills are discovered from
the workspace selected for a session.

## Runtime overrides

| Setting | Purpose |
|---|---|
| `--home <path>` | Use a separate KL home, required for a remote deployment |
| `--config <path>` | Start Core with an explicit config file |
| `KL_CORE_PATH` | Point a component build at a `kl-core` binary |
| `KL_CORE_ENDPOINT` | Connect to a remote Core using `tcp://`, `tls://` or `host:port` |
| `KL_CORE_TOKEN` | Authorize a non-loopback remote Core connection |
| `KL_CORE_TLS_FINGERPRINT` | Pin the remote Core certificate fingerprint |

Environment variables override saved GUI connection settings for one-off
sessions. A discovered remote endpoint never falls back to a local Core if the
connection fails.

## Local Core lifecycle

The GUI starts a detached local `kl-core --daemon`. Closing the window hides the
GUI to the tray while the Core continues serving clients in the same home. The
tray quit action sends `kl.shutdown` and stops it.

The detached Core writes `server.json` and `logs/core.log` under the KL home.
The endpoint name is derived from the KL home, so separate homes do not collide.
Only one Core may serve a home at a time.

## Diagnostics

```bash
kl doctor
kl --version
kl chat --workspace .
```

Useful checks:

- `kl doctor` validates the local runtime, configuration and Core connection.
- `kl.handshake` exposes the negotiated protocol version.
- `server.info` reports the active endpoint and transport.
- Audit records are stored with sessions; JSONL is the source of truth and
  SQLite is the query index.
- The GUI settings page shows Core version, protocol, provider/model, whether a
  key is configured, the Core path and the KL home.

## Capacity and behavior limits

- Remote Core accepts at most 64 concurrent TCP/TLS connections.
- Each client has a 1024-line outbound event queue; slow readers are disconnected
  and can reconnect from their last sequence number.
- TLS writes and flushes time out after 30 seconds. Plain TCP has no write
  timeout; use TLS outside trusted networks.
- One Core per home; two servers sharing a home would race on session storage.
- A session has one writer lease. Other clients attach as read-only observers.
- `kl.shutdown` is accepted only on the local named pipe or UDS.
- The GUI integrated terminal is outside Core policy, sandboxing and audit.

## Backup and restore

Stop the Core before copying session data. Back up the whole KL home or, at
minimum, `config.toml`, `sessions/` and `credentials/` together. Credentials are
secret; encrypt the backup and restrict access.

Restoring a home requires the same Core protocol range that wrote the sessions.
Keep the previous bundle until the restored Core has started and at least one
session has been opened successfully.

## Further reading

- [Deployment guide](/en/guides/deployment/)
- [Architecture](/en/reference/architecture/)
- [Security model](/en/reference/security/)