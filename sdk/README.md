# kl-sdk

Native Rust client SDK for `kl-core`. It is the only client SDK in the
repository: the native TUI (`tui/`) and the Tauri GUI Rust backend
(`gui/src-tauri/`) use it directly. The legacy `gui/Kl.SdkBridge` also
consumed the crate's C ABI; that C# bridge was removed with the Avalonia GUI.

The crate builds as an `rlib` for Rust consumers and as a `cdylib`
(`kl_sdk.dll`, `libkl_sdk.dylib` or `libkl_sdk.so`) for non-Rust embedders.

## Module layout

```text
sdk/src/
  lib.rs                 public module exports
  protocol.rs            kl-protocol re-export + client constants
  client/
    mod.rs               public types and re-exports
    rpc.rs               JSON-RPC client, request cancellation, response dispatch
    transport.rs         stdio, local socket, TCP/TLS and TLS fingerprint verifier
    discovery.rs         KL home, server.json and kl-core discovery
    connection.rs        handshake, connect-or-start and background core startup
    tests.rs             transport/RPC unit tests
  session/
    mod.rs               SessionClient lifecycle and shared request helpers
    types.rs             session options, snapshot, event poll and turn result types
    connection.rs        reconnect, session switch/create/fork and replay attach
    lease.rs             writer lease acquisition, validation and renewal
    events.rs            event polling, sequence de-duplication and replay forwarding
    turns.rs             turn start/rewind/cancel, approvals, user input and attachments
  ffi/
    mod.rs               C ABI error mapping and string/JSON boundary helpers
    handles.rs           opaque handles, cancellation flags and free functions
    options.rs           JSON option parsing and snapshot conversion
    events.rs            event normalization, redaction and output truncation
    core.rs              core C ABI commands
    session.rs           session C ABI commands
    tests.rs             FFI safety/normalization tests
```

Public paths remain under `kl_sdk::client`, `kl_sdk::session` and `kl_sdk::ffi`;
splitting internal files does not change the crate's public API.

The SDK contains no agent loop, tool execution, policy or sandbox logic; those
remain in `kl-core`. See
[`../crates/kl-protocol/README.md`](../crates/kl-protocol/README.md) for the
wire contract and [`../crates/kl-core/README.md`](../crates/kl-core/README.md)
for the server.

`SessionClient::items` and `SessionClient::item` wrap `session.item.list` and
`session.item.read` for typed, cursor-paginated history and exact item lookup;
`SessionClient::history` remains available for the legacy role/text view.
`SessionOptions.prompt_cache_key` carries the optional session-level
`PromptCacheKeyPolicy` (`session_derived`, `omit`, or `custom`) into
`session.create`; the C ABI option parser accepts the same JSON field.
FFI `ApprovalRequested` events preserve the legacy `resource` field and expose
the full sanitized `resources` array for grouped tool approvals.
`SessionClient::respond_permissions` and
`kl_sdk_ffi_session_respond_permissions` reply to Core permission requests.
The FFI event stream normalizes `permissions.requested` and
`permissions.resolved` as `PermissionsRequested` / `PermissionsResolved` while
preserving the full permission profile and scope.

## Build and test

```powershell
cargo build -p kl-sdk
cargo test -p kl-sdk
```
