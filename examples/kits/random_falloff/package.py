"""Write the installable Random Falloff kit for this platform and Python ABI."""

import hashlib
import platform
from pathlib import Path
import sys

if len(sys.argv) != 2:
    raise SystemExit("Usage: python3 package.py OUTPUT_DIRECTORY")

source = Path(__file__).resolve().parent
destination = Path(sys.argv[1])
destination.mkdir(parents=True, exist_ok=False)
for filename in ("kit.toml", "scatter.py"):
    (destination / filename).write_bytes((source / filename).read_bytes())

system = {"Darwin": "macos", "Windows": "windows", "Linux": "linux"}[platform.system()]
machine = {"arm64": "aarch64", "AMD64": "x86_64"}.get(platform.machine(), platform.machine())
digest = hashlib.sha256((source / "scatter.py").read_bytes()).hexdigest()
(destination / "runtime.lock").write_text(
    f'target = "{system}-{machine}"\n'
    f'python_tag = "{sys.implementation.cache_tag}"\n'
    f'\n[[file]]\npath = "scatter.py"\nsha256 = "{digest}"\n'
    'version = "1.0.0"\nlicence = "MPL-2.0"\n',
    encoding="utf-8",
)
