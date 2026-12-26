from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

from package_format import assert_binary_format, is_diagnostic_file, layout_for
from tauri_gui import build as build_tauri_gui, prepare_sidecar, stage_gui


ROOT = Path(__file__).resolve().parent.parent


def run(command: list[str], cwd: Path = ROOT, env: dict[str, str] | None = None) -> None:
    print(f"\n== {' '.join(command)} ==")
    try:
        result = subprocess.run(command, cwd=cwd, env=env or os.environ.copy())
    except OSError as error:
        raise SystemExit(f"{command[0]} could not start: {error}") from error
    if result.returncode != 0:
        raise SystemExit(result.returncode)


def cargo_target_directory() -> Path:
    result = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=ROOT,
        env=os.environ.copy(),
        text=True,
        capture_output=True,
    )
    if result.returncode != 0:
        raise SystemExit(result.stderr.strip() or "cargo metadata failed")
    return Path(json.loads(result.stdout)["target_directory"])


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Build and package a KL release bundle.")
    parser.add_argument("--rid", required=True)
    parser.add_argument("--rust-target", required=True)
    parser.add_argument("--zig", action="store_true")
    parser.add_argument("--gui", action="store_true", help="also publish the Tauri GUI under gui/")
    parser.add_argument("--output")
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    layout = layout_for(args.rid)
    output = Path(args.output).resolve() if args.output else (ROOT / "bin" / args.rid).resolve()
    archive = output.parent / f"kl-{args.rid}{layout['ext']}"
    cargo_target = cargo_target_directory()

    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True, exist_ok=True)
    archive.parent.mkdir(parents=True, exist_ok=True)

    cargo_command = "zigbuild" if args.zig else "build"
    run(["cargo", cargo_command, "--release", "--target", args.rust_target, "-p", "kl-core"])
    run(
        [
            "cargo",
            cargo_command,
            "--release",
            "--target",
            args.rust_target,
            "-p",
            "kl-sandbox",
            "--bin",
            "kl-sandbox-runner",
        ]
    )
    run(
        [
            "cargo",
            cargo_command,
            "--release",
            "--target",
            args.rust_target,
            "-p",
            "kl-tui",
        ]
    )

    exe_name = str(layout["exe"])
    core_name = str(layout["core"])
    runner_name = "kl-sandbox-runner.exe" if args.rid.startswith("win") else "kl-sandbox-runner"
    cli = cargo_target / args.rust_target / "release" / exe_name
    core = cargo_target / args.rust_target / "release" / core_name
    runner = cargo_target / args.rust_target / "release" / runner_name
    for path, label in ((cli, "TUI binary"), (core, "core binary"), (runner, "sandbox runner binary")):
        if not path.is_file():
            raise SystemExit(f"{label} not found: {path}")

    gui_output = output / "gui"
    if args.gui:
        prepare_sidecar(core, args.rust_target)
        gui_binary = build_tauri_gui(args.rust_target, True, os.environ.copy())
        stage_gui(
            gui_binary,
            gui_output,
            args.rust_target,
            exe_name,
            core_name,
            runner_name,
            core,
            runner,
        )

    shutil.copy2(cli, output / exe_name)
    shutil.copy2(core, output / core_name)
    shutil.copy2(runner, output / runner_name)

    if not args.rid.startswith("win"):
        files = [output / exe_name, output / core_name, output / runner_name]
        for file in files:
            file.chmod(file.stat().st_mode | 0o111)

    for item in output.iterdir():
        if item.is_file() and is_diagnostic_file(item.name):
            item.unlink()
    if args.gui:
        for item in gui_output.rglob("*"):
            if item.is_file() and is_diagnostic_file(item.name):
                item.unlink()

    archive.unlink(missing_ok=True)
    names = sorted(item.name for item in output.iterdir())
    if args.rid.startswith("win"):
        run(["tar", "-a", "-c", "-f", str(archive), "-C", str(output), *names])
    else:
        run(["tar", "-czf", str(archive), "-C", str(output), *names])

    assert_binary_format(output / exe_name, args.rid)
    assert_binary_format(output / core_name, args.rid)
    assert_binary_format(output / runner_name, args.rid)
    if args.gui:
        if args.rid.startswith("osx"):
            app = gui_output / "kl.app"
            assert_binary_format(app / "Contents" / "MacOS" / "kl-gui-tauri", args.rid)
            assert_binary_format(app / "Contents" / "MacOS" / "kl-core", args.rid)
        else:
            assert_binary_format(gui_output / exe_name, args.rid)
            assert_binary_format(gui_output / core_name, args.rid)

    checksum = archive.with_name(archive.name + ".sha256")
    checksum.unlink(missing_ok=True)

    print(f"\nPackaged {output}\nArchive {archive}")
    return 0


if __name__ == "__main__":
    sys.exit(main())