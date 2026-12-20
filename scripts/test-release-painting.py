#!/usr/bin/env python3
"""Test the real release scripts through their Cargo invocation, without packaging."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parent.parent


def test_release_painting():
    scratch = ROOT / "development"
    scratch.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch) as temp:
        root = Path(temp)
        scripts = root / "scripts"
        scripts.mkdir()
        for name in ("build-release.sh", "release-macos.sh"):
            shutil.copyfile(ROOT / "scripts" / name, scripts / name)

        tools = root / "tools"
        tools.mkdir()

        def stub(path, body):
            path.write_text("#!/bin/sh\n" + body)
            path.chmod(0o755)

        stub(tools / "uname", 'printf "%s\\n" "$TEST_PLATFORM"\n')
        stub(tools / "git", 'case "$1" in rev-parse) echo hardening-test;; rev-list) echo 1;; esac\n')
        stub(tools / "security", 'printf \'"%s"\\n\' "$OPERANDI_SIGN_IDENTITY"\n')
        stub(tools / "cargo", 'printf "%s\\n" "$@" > "$TEST_CARGO_ARGS"\nexit 73\n')
        stub(tools / "cmake", "exit 0\n")
        stub(tools / "cygpath", 'for last; do :; done; printf "%s\\n" "$last"\n')
        stub(scripts / "build-cycles.sh", "exit 0\n")
        stub(scripts / "build-usd.sh", "exit 0\n")
        stub(
            scripts / "fetch-python.sh",
            "mkdir -p development/python/python/bin && : > development/python/pyo3-config.txt"
            " && touch development/python/python/bin/python3"
            " && chmod +x development/python/python/bin/python3\n",
        )
        manifest = root / "crates" / "operandi-app" / "Cargo.toml"
        manifest.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / "crates" / "operandi-app" / "Cargo.toml", manifest)
        args_path = root / "cargo-args"
        env = dict(
            os.environ,
            PATH=f"{tools}{os.pathsep}{os.environ['PATH']}",
            CARGO_BIN=str(tools / "cargo"),
            TEST_CARGO_ARGS=str(args_path),
            DEVELOPER_DIR=str(root),
            OPERANDI_RELEASE_OUTPUT=str(root / "out"),
            OPERANDI_SIGN_IDENTITY="Test Signer",
            OPERANDI_CYCLES_LIB_DIR="",
            OPERANDI_CYCLES_OUT="",
        )
        for platform, script, usd_values in (
            ("Linux", "build-release.sh", ("0",)),
            ("MINGW64_NT", "build-release.sh", ("0",)),
            ("Darwin", "release-macos.sh", ("0", "1")),
        ):
            for usd in usd_values:
                run_env = dict(env, TEST_PLATFORM=platform, OPERANDI_USD=usd)
                result = subprocess.run(
                    ["sh", scripts / script], env=run_env, capture_output=True, text=True
                )
                assert result.returncode == 73, result.stdout + result.stderr
                actual = args_path.read_text().splitlines()
                features = ["cycles", "python", "physics"]
                if script == "release-macos.sh":
                    features = ["cycles", "physics", "python"]
                if usd == "1":
                    features.append("usd")
                expected = [
                    "build", "--locked", "--release", "-p", "operandi-app",
                    "--features", ",".join(features), "--no-default-features",
                ]
                assert actual == expected, (platform, usd, actual)

                # Painting is always built in (2026-12-11); physics ships too.
                graph = subprocess.check_output(
                    ["cargo", "tree", actual[1], *actual[3:], "-e", "normal", "--prefix", "none"],
                    cwd=ROOT,
                    text=True,
                )
                packages = graph.splitlines()
                for crate in ("operandi-paint", "operandi-physics"):
                    assert any(line.startswith(f"{crate} v") for line in packages), (
                        platform, usd, crate
                    )

if __name__ == "__main__":
    test_release_painting()
