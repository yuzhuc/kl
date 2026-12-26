from __future__ import annotations

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from package_format import layout_for


ROOT = Path(__file__).resolve().parent.parent


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Launch and close a packaged KL Tauri GUI in isolation.")
    parser.add_argument("--rid", required=True)
    parser.add_argument("--output")
    return parser.parse_args()


def isolated_environment(home: Path) -> dict[str, str]:
    env = os.environ.copy()
    for name in (
        "KL_CORE_PATH", "KL_CORE_ENDPOINT", "KL_CORE_TOKEN", "KL_CORE_TLS_FINGERPRINT", "KL_CONFIG",
        "KL_GUI_E2E_OPEN_LAST", "KL_GUI_E2E_PALETTE", "KL_GUI_E2E_SETTINGS",
        "KL_GUI_E2E_CONNECTIONS", "KL_GUI_E2E_CLEANUP", "KL_GUI_E2E_STORAGE",
        "KL_GUI_E2E_AGENTS", "KL_GUI_E2E_PROMPT", "KL_GUI_E2E_COMPOSER",
        "KL_GUI_E2E_APPROVAL", "KL_GUI_E2E_APPROVAL_DELAY_MS",
        "OPENAI_API_KEY", "ANTHROPIC_API_KEY", "DEEPSEEK_API_KEY",
    ):
        env.pop(name, None)

    profile = home / "profile"
    local_app_data = home / "localappdata"
    workspace = home / "workspace"
    for directory in (profile, local_app_data, workspace):
        directory.mkdir(parents=True)

    env.update(
        {
            "KL_GUI_SMOKE_EXIT": "1",
            "KL_HOME": str(home / ".kl"),
            "KL_GUI_STATE": str(home / ".kl" / "gui" / "state.json"),
            "KL_GUI_WORKSPACE": str(workspace),
            "KL_GUI_PLUGINS": str(home / ".kl" / "plugins"),
            "CODEX_HOME": str(profile / ".codex"),
            "USERPROFILE": str(profile),
            "HOME": str(profile),
            "LOCALAPPDATA": str(local_app_data),
            "XDG_CONFIG_HOME": str(home / "config"),
            "XDG_DATA_HOME": str(local_app_data),
            "XDG_CACHE_HOME": str(home / "cache"),
        }
    )
    return env


def main() -> int:
    args = parse_args()
    output = Path(args.output).resolve() if args.output else (ROOT / "bin" / args.rid).resolve()
    executable = output / "gui" / str(layout_for(args.rid)["exe"])
    if not executable.is_file():
        print(f"error: missing packaged GUI: {executable}", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory(prefix="kl-gui-smoke-") as directory:
        result = subprocess.run(
            [str(executable)],
            cwd=output / "gui",
            env=isolated_environment(Path(directory)),
            text=True,
            capture_output=True,
            timeout=30,
        )
    if result.returncode != 0:
        print(result.stdout, end="")
        print(result.stderr, end="", file=sys.stderr)
        print(f"error: packaged GUI exited with {result.returncode}", file=sys.stderr)
        return 1

    print(f"GUI smoke passed: {args.rid}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
