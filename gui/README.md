# KL GUI

`Kl.Gui` is the Avalonia 12 desktop client for local KL sessions. It is a
`Kl.Client` protocol client: the GUI opens and resumes sessions through
`KlSessionClient` and renders Core events. Sessions, provider calls, tool
execution, policy, sandboxing, approvals and audit stay inside Rust `kl-core`;
the GUI never calls a provider or executes a tool directly.

The right-hand panel is a Codex-style mixed browser/terminal panel. Browser
tabs use the Microsoft Edge WebView2 Runtime (preinstalled on Windows 11) and
keep their profile under `~/.kl/gui/webview2`, separate from the user's Edge
profile; terminal tabs keep the local ConPTY lifecycle. See
[`Kl.Gui/README.md`](Kl.Gui/README.md) for the architecture, feature list and
UI notes.

## Build, test, run

```powershell
dotnet build gui/Kl.Gui/Kl.Gui.csproj
dotnet test gui/Kl.Gui.Tests/Kl.Gui.Tests.csproj
dotnet test gui/Kl.Gui.HeadlessTests/Kl.Gui.HeadlessTests.csproj

python scripts/build.py                  # publish bin/gui and bin/tui with Core binaries
python scripts/build.py --skip-checks    # faster packaging loop
python scripts/smoke_gui.py --rid win-x64 --output bin
```

`python scripts/build.py` stages `kl-core.exe` and `kl-sandbox-runner.exe` next
to each client; start the packaged app with `D:\kl\bin\run-gui.vbs` (no console window; `run-gui.bat` flashes one). When
running a component build, put `kl-core` in `target/{debug,release}` or set
`KL_CORE_PATH`.

## Background core

The GUI runs the local `kl-core` as a detached background process (one per KL
home) and only keeps a client connection to it. Closing the window hides it to
the tray; **Quit KL background** in the tray menu stops the core. Other GUI or
TUI clients in the same home reuse that core, with one writer lease per session.
`kl-core --shutdown --home <home>` stops it from a terminal.

## Data

- `~/.kl/gui/` — GUI state: workspaces, layout, automations and per-model
  reasoning effort (`state.json`). No API keys are stored here.
- `~/.kl/gui/webview2/` — WebView2 profile for the built-in browser; safe to
  delete and rebuilt on launch.
- `~/.kl/sessions/` — sessions, messages and events, owned by Core.

Configuration (`~/.kl/config.toml`, `~/.kl/providers/`,
`~/.kl/credentials/`) belongs to Core. The GUI shows whether a provider key is
configured and never reads `credentials/*.key`.

## Related

- [`Kl.Gui/README.md`](Kl.Gui/README.md) — architecture, features, UI details
- [`../docs/gui/mvp-spec.md`](../docs/gui/mvp-spec.md) — GUI specification and release checks
- [`../README.md`](../README.md) — project overview
