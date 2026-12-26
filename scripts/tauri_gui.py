from __future__ import annotations

import os
from pathlib import Path
import shutil
import subprocess


ROOT = Path(__file__).resolve().parent.parent
GUI_DIR = ROOT / "gui"
TAURI_DIR = GUI_DIR / "src-tauri"
NPM = "npm.cmd" if os.name == "nt" else "npm"
MACOS_APP = "kl.app"

# Runtime files Tauri's Windows/Linux CEF bundles ship alongside the executable.
CEF_RUNTIME_FILES = {
    "win": (
        "libcef.dll",
        "chrome_elf.dll",
        "icudtl.dat",
        "v8_context_snapshot.bin",
        "chrome_100_percent.pak",
        "chrome_200_percent.pak",
        "resources.pak",
        "d3dcompiler_47.dll",
        "dxcompiler.dll",
        "vk_swiftshader.dll",
        "vk_swiftshader_icd.json",
        "vulkan-1.dll",
        "bootstrap.exe",
        "bootstrapc.exe",
    ),
    "linux": (
        "libcef.so",
        "icudtl.dat",
        "v8_context_snapshot.bin",
        "chrome_100_percent.pak",
        "chrome_200_percent.pak",
        "resources.pak",
        "libvk_swiftshader.so",
        "vk_swiftshader_icd.json",
        "libvulkan.so.1",
        "chrome-sandbox",
    ),
}
CEF_LOCALES = ("en-US.pak", "en-US_FEMININE.pak", "en-US_MASCULINE.pak", "en-US_NEUTER.pak")


def run(command: list[str], cwd: Path = GUI_DIR, env: dict[str, str] | None = None) -> None:
    print(f"\n== {' '.join(command)} ==")
    try:
        result = subprocess.run(command, cwd=cwd, env=env or os.environ.copy())
    except OSError as error:
        raise SystemExit(f"{command[0]} could not start: {error}") from error
    if result.returncode != 0:
        raise SystemExit(result.returncode)


def host_rust_target() -> str:
    result = subprocess.run(
        ["rustc", "-vV"],
        cwd=ROOT,
        env=os.environ.copy(),
        text=True,
        capture_output=True,
    )
    if result.returncode != 0:
        raise SystemExit(result.stderr.strip() or "rustc -vV failed")
    for line in result.stdout.splitlines():
        if line.startswith("host: "):
            return line.removeprefix("host: ").strip()
    raise SystemExit("rustc -vV did not report a host target")


def prepare_sidecar(core: Path, rust_target: str) -> Path:
    binaries = TAURI_DIR / "binaries"
    binaries.mkdir(parents=True, exist_ok=True)
    suffix = ".exe" if "windows" in rust_target else ""
    target = binaries / f"kl-core-{rust_target}{suffix}"
    shutil.copy2(core, target)
    return target


def binary_path(rust_target: str, release: bool, env: dict[str, str]) -> Path:
    profile = "release" if release else "debug"
    name = "kl-gui-tauri.exe" if "windows" in rust_target else "kl-gui-tauri"
    target_dir = Path(env.get("CARGO_TARGET_DIR", str(TAURI_DIR / "target")))
    if not target_dir.is_absolute():
        target_dir = GUI_DIR / target_dir
    return target_dir / rust_target / profile / name


def stage_gui(
    binary: Path,
    output: Path,
    rust_target: str,
    exe_name: str,
    core_name: str,
    runner_name: str,
    core: Path,
    runner: Path,
) -> None:
    output.mkdir(parents=True, exist_ok=True)
    if "darwin" in rust_target:
        source = binary.parent / "bundle" / "macos" / MACOS_APP
        if not source.is_dir():
            raise SystemExit(f"Tauri CEF app bundle not found: {source}")
        destination = output / MACOS_APP
        if destination.exists():
            shutil.rmtree(destination)
        shutil.copytree(source, destination, symlinks=True)
        contents = destination / "Contents"
        macos_dir = contents / "MacOS"
        if not (macos_dir / "kl-gui-tauri").is_file():
            raise SystemExit(f"GUI executable not found in app bundle: {macos_dir}")
        if not (contents / "Frameworks" / "Chromium Embedded Framework.framework").is_dir():
            raise SystemExit(f"CEF framework not found in app bundle: {destination}")
        for source_file, name in ((core, core_name), (runner, runner_name)):
            target = macos_dir / name
            shutil.copy2(source_file, target)
            target.chmod(target.stat().st_mode | 0o111)
        return

    runtime = "win" if "windows" in rust_target else "linux" if "linux" in rust_target else None
    if runtime is None:
        raise SystemExit(f"unsupported Tauri CEF target: {rust_target}")
    shutil.copy2(binary, output / exe_name)
    shutil.copy2(core, output / core_name)
    shutil.copy2(runner, output / runner_name)
    for name in CEF_RUNTIME_FILES[runtime]:
        source = binary.parent / name
        if not source.is_file():
            raise SystemExit(f"CEF runtime file not found: {source}")
        shutil.copy2(source, output / name)
    locales = output / "locales"
    locales.mkdir(exist_ok=True)
    for name in CEF_LOCALES:
        source = binary.parent / "locales" / name
        if not source.is_file():
            raise SystemExit(f"CEF locale file not found: {source}")
        shutil.copy2(source, locales / name)
    if runtime == "linux":
        for name in (exe_name, core_name, runner_name, "chrome-sandbox"):
            path = output / name
            path.chmod(path.stat().st_mode | 0o111)


def build(rust_target: str, release: bool, env: dict[str, str]) -> Path:
    if not (GUI_DIR / "node_modules").is_dir():
        run([NPM, "ci"], env=env)
    if "darwin" in rust_target:
        command = [NPM, "run", "tauri", "--", "build", "--bundles", "app", "--target", rust_target]
    else:
        command = [NPM, "run", "tauri", "--", "build", "--no-bundle", "--target", rust_target]
    if not release:
        command.append("--debug")
    run(command, env=env)
    binary = binary_path(rust_target, release, env)
    if not binary.is_file():
        raise SystemExit(f"Tauri GUI binary not found: {binary}")
    return binary
