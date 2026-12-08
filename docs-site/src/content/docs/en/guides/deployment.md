---
title: Deployment
description: Build, verify, and run KL release bundles, including remote Core over TCP or TLS.
sidebar:
  order: 2
---

KL can run as a desktop bundle, as a local Core shared by multiple clients, or
as a remote Core reached over TCP/TLS. Pick the model that matches where tools
and provider calls should execute.

## Deployment models

| Model | Best for | Core location |
|---|---|---|
| Desktop bundle | One user on one workstation | Next to the TUI/GUI executable |
| Local Core | Multiple local clients sharing sessions | Detached local process |
| Remote Core | A shared build machine or server | Server reached through TCP or TLS |

In every model, the Rust Core executes tools, calls providers and enforces
policy. Clients never receive provider keys or execute tools directly.

## Release matrix

The current release workflow targets:

| RID | Rust target | GUI included |
|---|---|---|
| `win-x64` | `x86_64-pc-windows-msvc` | Yes |
| `win-arm64` | `aarch64-pc-windows-msvc` | Yes |
| `linux-x64` | `x86_64-unknown-linux-musl` | No |
| `linux-arm64` | `aarch64-unknown-linux-musl` | No |
| `osx-arm64` | `aarch64-apple-darwin` | Yes |

Linux bundles currently ship the TUI and Core only. Adding or removing a RID
requires an architecture decision record.

## Build a release bundle

For a Windows x64 bundle with the GUI:

```powershell
python scripts/package.py --self-contained --gui --rid win-x64 --rust-target x86_64-pc-windows-msvc
python scripts/verify_package.py --gui --rid win-x64
```

For a Linux x64 bundle on a Linux build host:

```bash
python scripts/package.py --self-contained --rid linux-x64 \
  --rust-target x86_64-unknown-linux-musl --zig
python scripts/verify_package.py --rid linux-x64
```

For macOS arm64:

```bash
python scripts/package.py --self-contained --gui --rid osx-arm64 --rust-target aarch64-apple-darwin
python scripts/verify_package.py --gui --rid osx-arm64
```

Packages are written to:

```text
bin/<rid>/
bin/kl-<rid>.zip        # Windows
bin/kl-<rid>.tar.gz     # Linux and macOS
```

The bundle contains the C# client, `kl-core`, `kl-sandbox-runner`, and the
self-contained runtime when `--self-contained` is used. The GUI bundle, when
present, is under `gui/`.

Use `python scripts/build.py` for a faster host-only deployment that publishes
to `bin/gui` and `bin/tui`. It does not create the release archives.

## Run a local build

`python scripts/build.py` creates host launchers:

Windows:

```powershell
bin\run-gui.bat
bin\run-tui.bat
```

Linux or macOS:

```bash
bin/run-gui.sh
bin/run-tui.sh
```

## Run a release archive

Extract the archive produced by `scripts/package.py`.

- TUI: run `kl.exe` on Windows or `./kl` on Linux/macOS.
- GUI: run `gui\kl.exe` on Windows or `./gui/kl` on macOS when the bundle
  includes the GUI.



## Deploy a remote Core

On the server, use a dedicated KL home and keep the token outside shell history:

```bash
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --config /srv/kl-home/config.toml
```

Any listen address beyond loopback requires `--token`. The Core must run only
once per home directory.

### Enable TLS

Generate a certificate and key:

```bash
python scripts/make-tls-cert.py --out-dir tls
```

Start the server with TLS:

```bash
kl-core --serve --listen 0.0.0.0:8787 \
  --token "$KL_CORE_TOKEN" \
  --home /srv/kl-home \
  --tls-cert tls/cert.pem \
  --tls-key tls/key.pem
```

The Core prints the certificate fingerprint and writes a `tls://host:port`
endpoint to `server.json`. Clients pin the SHA-256 fingerprint; they do not check
a CA chain. Distribute the fingerprint out of band and update every client when
the certificate is regenerated.

### Configure clients

Every `Kl.Client` client honors:

```bash
export KL_CORE_ENDPOINT="tls://build-box:8787"
export KL_CORE_TOKEN="<secret>"
export KL_CORE_TLS_FINGERPRINT="<sha256>"
```

On Windows PowerShell, use `$env:KL_CORE_ENDPOINT`, `$env:KL_CORE_TOKEN` and
`$env:KL_CORE_TLS_FINGERPRINT` instead.

The GUI can also save the endpoint, token and fingerprint under
**Settings → Connection → Control other devices → Remote KL Core**. Endpoint and fingerprint are stored
in `gui/state.json`; the token is stored in `credentials/core.token`.

## Operate and upgrade

- Keep `~/.kl` or the configured KL home when replacing binaries. It contains
  configuration, sessions and credentials.
- Stop the old Core before replacing its executable. On the local transport,
  `kl.shutdown` stops it; remote TCP/TLS clients cannot shut down the Core.
- Keep the previous bundle directory so the launcher can be switched back.
- Verify the new build with `kl --version`, `kl doctor` and a test session.
- Treat remote Core access as shell access to the server account. Use TLS and a
  firewall; the token authorizes clients but does not isolate the server.
- Back up `config.toml`, `sessions/` and `credentials/` together, and protect
  the backup because it contains provider keys.

## Release workflow

The GitHub Actions release workflow is started manually and creates tags such as
`v<version>-rc1`, `v<version>-rc2`, and so on. It builds the five RIDs above,
runs package verification and publishes the archives to the GitHub release.

## Further reading

- [Configuration and operations](/en/reference/configuration/)
- [Security model](/en/reference/security/)
- Repository documentation in `docs/remote-core.md`