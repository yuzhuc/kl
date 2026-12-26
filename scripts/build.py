from __future__ import annotations

import argparse
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys

from package_format import is_diagnostic_file, layout_for
from tauri_gui import NPM, build as build_tauri_gui, host_rust_target, prepare_sidecar, stage_gui


ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUTPUT = ROOT / "bin"


def host_runtime() -> str:
    machine = platform.machine().lower()
    arch = "arm64" if machine in {"arm64", "aarch64"} else "x64"
    if sys.platform.startswith("win"):
        return f"win-{arch}"
    if sys.platform == "darwin":
        return f"osx-{arch}"
    if sys.platform.startswith("linux"):
        return f"linux-{arch}"
    raise SystemExit(f"unsupported host platform: {sys.platform} ({machine})")


def run(
    command: list[str],
    env: dict[str, str] | None = None,
    cwd: Path = ROOT,
) -> None:
    print(f"\n== {' '.join(command)} ==")
    try:
        result = subprocess.run(command, cwd=cwd, env=env or os.environ.copy())
    except OSError as error:
        raise SystemExit(f"{command[0]} could not start: {error}") from error
    if result.returncode != 0:
        raise SystemExit(result.returncode)


def build_env() -> dict[str, str]:
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(ROOT / "target")
    return env


def clean_directory(path: Path) -> None:
    path.mkdir(parents=True, exist_ok=True)
    for child in path.iterdir():
        try:
            if child.is_dir():
                shutil.rmtree(child)
            else:
                child.unlink()
        except PermissionError as error:
            raise SystemExit(
                f"cannot replace {child}: close any running app from {path} and retry"
            ) from error


def remove_diagnostics(path: Path) -> None:
    for item in path.rglob("*"):
        if item.is_file() and is_diagnostic_file(item.name):
            item.unlink()


def stop_running_apps() -> None:
    if os.name == "nt":
        names = ["kl.exe", "kl-core.exe", "kl-sandbox-runner.exe"]
    else:
        names = ["kl", "kl-core", "kl-sandbox-runner"]
    stopped = False
    try:
        if os.name == "nt":
            stopped = subprocess.run(
                ["taskkill", "/F", *[arg for name in names for arg in ("/IM", name)]],
                capture_output=True,
            ).returncode == 0
        else:
            for name in names:
                if subprocess.run(["pkill", "-x", name], capture_output=True).returncode == 0:
                    stopped = True
    except OSError as error:
        print("warning: could not stop running apps: " + str(error))
        return
    if stopped:
        print("stopped running kl apps before publish")


def publish_apps(
    configuration: str,
    runtime: str,
    rust_target: str,
    output: Path,
    env: dict[str, str],
) -> Path:
    release = configuration.lower() == "release"
    cargo_profile = "release" if release else "debug"
    layout = layout_for(runtime)
    exe_name = str(layout["exe"])
    core_name = str(layout["core"])
    runner_name = "kl-sandbox-runner.exe" if runtime.startswith("win") else "kl-sandbox-runner"
    core = ROOT / "target" / cargo_profile / core_name
    runner = ROOT / "target" / cargo_profile / runner_name
    tui = ROOT / "target" / cargo_profile / exe_name

    if not core.is_file():
        raise SystemExit(f"core binary not found: {core}")
    if not runner.is_file():
        raise SystemExit(f"sandbox runner binary not found: {runner}")
    if not tui.is_file():
        raise SystemExit(f"TUI binary not found: {tui}")

    gui_output = output / "gui"
    tui_output = output / "tui"
    stop_running_apps()
    clean_directory(gui_output)
    clean_directory(tui_output)

    prepare_sidecar(core, rust_target)
    gui_binary = build_tauri_gui(rust_target, release, env)
    stage_gui(gui_binary, gui_output, rust_target, exe_name, core_name, runner_name, core, runner)
    shutil.copy2(tui, tui_output / exe_name)
    shutil.copy2(core, tui_output / core_name)
    shutil.copy2(runner, tui_output / runner_name)

    remove_diagnostics(gui_output)
    remove_diagnostics(tui_output)

    if runtime.startswith("win"):
        (output / "run-gui.bat").write_text(
            '@echo off\nstart "" "%~dp0gui\\kl.exe"\n',
            encoding="utf-8",
            newline="\r\n",
        )
        (output / "run-gui.vbs").write_text(
            'Dim shell, folder\n'
            'Set shell = CreateObject("Wscript.Shell")\n'
            'folder = CreateObject("Scripting.FileSystemObject").GetParentFolderName(WScript.ScriptFullName)\n'
            'shell.Run """" & folder & "\\gui\\kl.exe""", 0, False\n',
            encoding="utf-8",
            newline="\r\n",
        )
        (output / "run-tui.bat").write_text(
            '@echo off\n"%~dp0tui\\kl.exe" %*\n',
            encoding="utf-8",
            newline="\r\n",
        )
    else:
        gui_executable = (
            gui_output / "kl.app" / "Contents" / "MacOS" / "kl-gui-tauri"
            if runtime.startswith("osx")
            else gui_output / exe_name
        )
        for executable in (
            gui_executable,
            tui_output / exe_name,
            tui_output / core_name,
            tui_output / runner_name,
        ):
            executable.chmod(executable.stat().st_mode | 0o111)
        gui_launcher_target = (
            "$SCRIPT_DIR/gui/kl.app/Contents/MacOS/kl-gui-tauri"
            if runtime.startswith("osx")
            else "$SCRIPT_DIR/gui/kl"
        )
        gui_launcher = output / "run-gui.sh"
        tui_launcher = output / "run-tui.sh"
        gui_launcher.write_text(
            '#!/usr/bin/env sh\nSCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)\n'
            f'exec "{gui_launcher_target}" "$@"\n',
            encoding="utf-8",
            newline="\n",
        )
        tui_launcher.write_text(
            '#!/usr/bin/env sh\nSCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)\nexec "$SCRIPT_DIR/tui/kl" "$@"\n',
            encoding="utf-8",
            newline="\n",
        )
        gui_launcher.chmod(0o755)
        tui_launcher.chmod(0o755)
    return core


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Build KL, keep caches in the repository, and stage final files in bin."
    )
    parser.add_argument("--configuration", choices=("Debug", "Release"), default="Release")
    parser.add_argument("--runtime", default=host_runtime(), help="target runtime identifier")
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--skip-checks", action="store_true")
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    host = host_runtime()
    if args.runtime != host:
        raise SystemExit(
            f"--runtime {args.runtime} does not match the host {host}; "
            "use scripts/package.py for cross-RID builds"
        )
    env = build_env()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    rust_target = host_rust_target()

    if not args.skip_checks:
        run(["cargo", "fmt", "--all", "--", "--check"], env)
        run(["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], env)
        run(["cargo", "test", "--workspace"], env)
        run([NPM, "test"], env, cwd=ROOT / "gui")
        run(["cargo", "test", "--manifest-path", "gui/src-tauri/Cargo.toml"])

    profile = ["--release"] if args.configuration.lower() == "release" else []
    run(["cargo", "build", "-p", "kl-core", *profile], env)
    run(["cargo", "build", "-p", "kl-sandbox", "--bin", "kl-sandbox-runner", *profile], env)
    run(["cargo", "build", "-p", "kl-tui", *profile], env)

    core = publish_apps(args.configuration, args.runtime, rust_target, output, env)
    print(f"\nCaches: {ROOT / 'target'}")
    print(f"Final outputs: {output}")
    print(f"GUI: {output / 'gui'}")
    print(f"TUI: {output / 'tui'}")
    print(f"Core source: {core}")
    return 0


if __name__ == "__main__":
    sys.exit(main())