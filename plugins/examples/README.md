# Plugin examples

Manifests and entrypoints exercised by the plugin host tests and demos:

- `fake-provider` — sidecar provider used by the provider tests;
- `fake-tool` — minimal sidecar tool with declared permissions;
- `wasm-tool` — Component Model module exporting JSON-string `health` and
  `execute`.

Supported runtimes:

- sidecar: executable speaking newline-delimited JSON-RPC 2.0 over stdio;
- WASM: Component Model module with only `host-log` and `host-time` linked.

See [`../../docs/plugin-api/README.md`](../../docs/plugin-api/README.md) for the
manifest, permissions, integrity and signature contract.

Plugins are disabled by default. Activation requires an explicit host action
and passes integrity/signature checks first.
