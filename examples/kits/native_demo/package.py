"""Compile the Native Demo kit for this computer and write the folder to install."""

import hashlib
import os
import platform
from pathlib import Path
import subprocess
import sys

if len(sys.argv) != 2:
    raise SystemExit("Usage: python3 package.py OUTPUT_DIRECTORY")

source = Path(__file__).resolve().parent
include = source.parents[2] / "crates" / "operandi-kit-api" / "include"
destination = Path(sys.argv[1])
destination.mkdir(parents=True, exist_ok=False)

system = {"Darwin": "macos", "Windows": "windows", "Linux": "linux"}[platform.system()]
machine = {"arm64": "aarch64", "AMD64": "x86_64"}.get(platform.machine(), platform.machine())
library = "native_demo" + {"macos": ".dylib", "windows": ".dll", "linux": ".so"}[system]
code = str(source / "native_demo.c")
if system == "windows":
    # From a Developer Command Prompt, where cl is on the path.
    command = ["cl", "/nologo", "/O2", "/LD", f"/I{include}", code, f"/Fe:{destination / library}",
               f"/Fo:{destination / 'native_demo.obj'}"]
else:
    shared = "-dynamiclib" if system == "macos" else "-shared"
    command = [os.environ.get("CC", "cc"), "-std=c11", "-O2", "-fPIC", "-fvisibility=hidden",
               shared, f"-I{include}", code, "-o", str(destination / library), "-lm"]
subprocess.run(command, check=True)
for leftover in ("native_demo.obj", "native_demo.lib", "native_demo.exp"):
    (destination / leftover).unlink(missing_ok=True)

(destination / "kit.toml").write_bytes((source / "kit.toml").read_bytes())
digest = hashlib.sha256((destination / library).read_bytes()).hexdigest()
(destination / "runtime.lock").write_text(
    f'target = "{system}-{machine}"\n'
    f'\n[[file]]\npath = "{library}"\nsha256 = "{digest}"\n'
    'version = "1.0.0"\nlicence = "MIT"\n',
    encoding="utf-8",
)
