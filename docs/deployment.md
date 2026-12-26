# Deployment

KL ships a Rust Core, a native Rust TUI, a Tauri 3 (CEF) desktop GUI (on supported
RIDs) and the sandbox runner as one versioned bundle. Core can run beside the
client, as a detached local process, or as a remote service reached over
TCP/TLS.

## Release matrix

| RID | Rust target | GUI |
|---|---|---|
| `win-x64` | `x86_64-pc-windows-msvc` | Yes |
| `win-arm64` | `aarch64-pc-windows-msvc` | Yes |
| `linux-x64` | `x86_64-unknown-linux-musl` | No |
| `linux-arm64` | `aarch64-unknown-linux-musl` | No |
| `osx-arm64` | `aarch64-apple-darwin` | Yes |

Linux bundles contain the TUI and Core only. The RID list is fixed; changing it
requires an ADR.

## Build and verify a bundle

Windows x64 with the GUI:

```powershell
python scripts/package.py --gui --rid win-x64 --rust-target x86_64-pc-windows-msvc
python scripts/verify_package.py --gui --rid win-x64
```

Linux x64 on a Linux build host:

```bash
python scripts/package.py --rid linux-x64 \
  --rust-target x86_64-unknown-linux-musl --zig
python scripts/verify_package.py --rid linux-x64
```

macOS arm64:

```bash
python scripts/package.py --gui --rid osx-arm64 --rust-target aarch64-apple-darwin
python scripts/verify_package.py --gui --rid osx-arm64
```

Outputs:

```text
bin/<rid>/
bin/kl-<rid>.zip        # Windows
bin/kl-<rid>.tar.gz     # Linux and macOS
```

`scripts/package.py --gui` prepares the target `kl-core` sidecar, builds the
Tauri frontend and Rust backend, and places the Tauri executable, `kl-core` and
`kl-sandbox-runner` under `gui/`. It no longer uses the legacy C# Avalonia
project or a .NET runtime.

`scripts/build.py` is the host-only development path and publishes to `bin/gui`
and `bin/tui`; it does not create release archives.

## Run a local build and release archive

`python scripts/build.py` creates host launchers:

```text
bin/run-gui.bat / bin/run-tui.bat       # Windows
bin/run-gui.vbs                         # Windows, no console window
bin/run-gui.sh / bin/run-tui.sh         # Linux and macOS
```

An archive produced by `scripts/package.py` has no launchers. Extract it and
run `kl.exe` or `kl` for the TUI, and `gui\kl.exe` or `gui/kl` for the Tauri GUI
when the bundle includes it. Keep `kl-core` and `kl-sandbox-runner` beside each
executable.

## Remote Core

Use a dedicated home on the server:

```bash
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --config /srv/kl-home/config.toml
```

A non-loopback listener requires `--token`. Only one Core may use a home.

With TLS:

```bash
python scripts/make-tls-cert.py --out-dir tls
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --tls-cert tls/cert.pem \
  --tls-key tls/key.pem
```

The Rust SDK and TUI honor `KL_CORE_ENDPOINT`, `KL_CORE_TOKEN` and, for TLS,
`KL_CORE_TLS_FINGERPRINT`. The Tauri GUI currently connects to a local Core over
stdio; the saved remote Core UI from the legacy `gui/` reference has not been
ported yet. Remote Core access is equivalent to shell access to the server
account.

## Upgrade and rollback

- Preserve the KL home when replacing binaries.
- Stop the old Core before replacement. `kl.shutdown` works only on the local
  pipe/UDS transport.
- Keep the previous bundle directory and switch the launcher back if validation
  fails.
- Verify with `kl --version`, `kl doctor` and a test session.
- Back up `config.toml`, `sessions/` and `credentials/` together. Credentials
  are sensitive and backups must be protected.

## Release workflow

Start the GitHub Actions `release` workflow manually. It creates a
`v<version>-rcN` tag, builds the five RIDs, verifies each package and publishes
the archives to a GitHub Release.

## Related

- [`remote-core.md`](remote-core.md): remote protocol, TLS and limits
- [`architecture/overview.md`](architecture/overview.md): process and release
  boundaries
- [`../scripts/README.md`](../scripts/README.md): build and packaging scripts