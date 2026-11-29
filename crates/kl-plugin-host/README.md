# kl-plugin-host

Plugin manifest v1, sidecar/WASM supervision and integrity checks. Plugins
extend tools (and providers as sidecars); they cannot replace policy, sandbox,
sessions or audit.

## Manifest and integrity

`PluginManifest` declares `id`, `version`, `api`, `kind`, `runtime`,
`entrypoint`, capabilities and permissions (`PluginPermissions`:
`fs_read`, `fs_write`, `network`, `env`). Optional `integrity.sha256` binds the
manifest to the entrypoint, and an optional Ed25519 `signature` is verified
with the key from `security.json` (or `KL_PLUGIN_PUBLIC_KEY`).

## Runtimes

- **Sidecar:** newline-delimited JSON-RPC 2.0 over stdio. The host validates
  the manifest, starts the process with a random capability token and a clean
  environment, checks health, then switches atomically and drains the old
  instance.
- **WASM:** Component Model module exporting JSON-string `health` and
  `execute`; only `host-log` and `host-time` are linked, with memory and
  timeout limits per call.

A failed activation keeps the previous instance running and fails closed for
the new one.

## Key API

`PluginHost` (list, install_from_dir, reload, enable, disable), `PluginInfo`,
`PluginKind`, `PluginManifest`, `PluginPermissions`, `PluginIntegrity`,
`PluginSignature`, `PluginSecurityConfig`, `SidecarProvider`, `SidecarTool`,
`PluginError`, `IntegrityError`, `find_manifest`.

## Boundaries

- Permission checks use `kl-policy`; process isolation uses `kl-sandbox`.
- Plugin marketplaces and remote installation are out of scope.

## Tests

`cargo test -p kl-plugin-host` plus `tests/plugin_host.rs`,
`tests/plugin_integrity.rs` and `tests/wasm_tool.rs`; `src/bin/fake_plugin.rs`
is the test entrypoint used by `plugins/examples`.

## Related

- [`../../docs/plugin-api/README.md`](../../docs/plugin-api/README.md) — full contract
- [`../../plugins/examples/README.md`](../../plugins/examples/README.md) — examples
- [`../kl-tools/README.md`](../kl-tools/README.md)
