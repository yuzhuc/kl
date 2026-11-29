# KL C# client SDK

`sdk/Kl.Client` is the reusable C# client shared by the TUI and the GUI. It
speaks JSON-RPC 2.0 to `kl-core`, owns transport selection and session
lifecycle, and exposes typed events. It contains no agent loop, tool execution,
policy or sandbox logic: those stay in Core.

## Layout

| File | Responsibility |
|---|---|
| `KlCoreClient.cs` | Endpoint discovery/startup, handshake, session and provider requests, notification stream |
| `KlSessionClient.cs` | One session: start/resume, run turn, stream events, approvals, cancel, reconnect, lease, memory |
| `JsonRpcConnection.cs` | Newline-delimited JSON-RPC over a child process's stdio or a socket; request/response matching |
| `LocalSocketConnection.cs` | Named pipe (Windows), Unix domain socket, `tcp://` and pinned `tls://` |
| `CoreLocator.cs` | Find `kl-core`: explicit path, `KL_CORE_PATH`, app directory, `target/{debug,release}` |
| `ClientOptions.cs` | `KlClientOptions` (core, config/home, endpoint, token, TLS fingerprint) and `KlSessionOptions` |
| `Protocol.cs` | Wire constants shared with the Rust core and the JSON fixtures |
| `SessionContracts.cs` | `SessionEventKind`/`SessionEvent`, approval records and presenter interfaces |

## Connection and lifecycle

- `KlCoreClient.ConnectOrStartAsync` reuses an explicit endpoint or a
  discovered `server.json`. A stale local pipe/socket falls back to a private
  stdio child; discovered `tcp://`/`tls://` endpoints fail visibly instead of
  silently running locally.
- `kl.handshake` negotiates the protocol version before session requests.
  `KlCoreClient` also exposes `ping`, `doctor`, `server.info`, attach, lease and
  the typed session/provider methods.
- `KlSessionClient.StartAsync` resumes `SessionId` or creates a session for the
  workspace. `RunTurnAsync` starts a turn (optionally rewinding from a
  sequence), `CancelAsync` stops it, and `ReconnectAsync` resumes from
  `LastSeq`.
- Events arrive on `ISessionPresenter` as `SessionEvent` values with
  correlation fields (`TurnId`, `CallId`, `Seq`). Consumers de-duplicate by
  `session_id + seq`; the client records `LastSeq` for replay.
- Approval requests block the Core event loop through `ISessionPresenter`
  until the UI returns `allow`, `allow_session` or `deny`.
- One writer lease per session; a second client becomes a read-only observer
  and can call `TryTakeWriteLeaseAsync` without reopening the session.
- Tool output is bounded to 8 KiB before it reaches the presenter.

## Options and environment

`KlClientOptions` fields fall back to `KL_CORE_PATH`, `KL_CORE_ENDPOINT`,
`KL_CORE_TOKEN` and `KL_CORE_TLS_FINGERPRINT`. A `tls://` endpoint requires a
SHA-256 fingerprint; the client pins the leaf certificate instead of using a
CA chain. See [`../docs/remote-core.md`](../docs/remote-core.md).

## Boundaries

- No prompts, tool schemas or provider adapters.
- No direct reads of session files or `credentials/*.key`; sessions and history
  come from Core methods.
- Diagnostics redact credential-shaped text before it is shown or logged.
- Retry/backoff policy belongs to the caller; the SDK provides reconnect and
  replay primitives.

## Consumers and tests

`tui/Kl.Tui` and `gui/Kl.Gui` reference this project directly. The SDK has no
test project of its own; `tui/Kl.Tui.Tests/ProtocolContractTests.cs` checks its
constants against the shared fixtures in `tests/fixtures/protocol`, and the GUI
wraps it in `Services/CoreSessionService.cs`.

## Related

- [`../docs/architecture/overview.md`](../docs/architecture/overview.md) — process model and protocol
- [`../docs/remote-core.md`](../docs/remote-core.md) — remote Core and TLS pinning
- [`../docs/project-structure.md`](../docs/project-structure.md) — repository layout
- [`../gui/README.md`](../gui/README.md) — the Avalonia client built on the SDK
