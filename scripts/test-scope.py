#!/usr/bin/env python3
"""Which crates a change can break: the Cargo package arguments to test.

"Test only what changed" (Jason, 2026-12-17). Prints either `--workspace`
or `-p <crate> -p <crate> ...` for clippy and tests, from the files a
branch changed:

- a file in `crates/<name>/` selects that crate, plus every workspace crate
  that depends on it (directly or not), since their tests can break too;
- if that reaches `operandi-core`, the answer is `--workspace`: almost
  every crate is built on core, so a narrower run saves nothing;
- `docs/guide/` selects `operandi-app` (the guide tests compare its pages
  with the app); other Markdown and `.github/` select nothing;
- anything else (Cargo files, `vendor/`, `fixtures/`, `scripts/`, `tools/`,
  `kits/`, root files) means `--workspace`, because we can't tell what it
  feeds;
- if nothing was selected, `operandi-app` is tested as a minimum.

Pull requests use it in cloud CI and branches use it in the Mac merge
check. Merge trains, main and the nightly still test everything.

    scripts/test-scope.py --base <commit>     changes since <commit>
    scripts/test-scope.py --changed FILE      changed paths, one per line
    scripts/test-scope.py --self-test

The reason goes to stderr; stdout is only the arguments.
"""
import json
import subprocess
import sys

CORE = "operandi-core"
APP = "operandi-app"
WORKSPACE = "--workspace"


def workspace_graph():
    """{crate: set of workspace crates it depends on}, from cargo metadata."""
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        check=True, capture_output=True, text=True,
    ).stdout
    packages = json.loads(out)["packages"]
    names = {p["name"] for p in packages}
    return {
        p["name"]: {d["name"] for d in p["dependencies"] if d["name"] in names}
        for p in packages
    }


def dependents(graph, start):
    """`start` plus every crate that depends on any of them."""
    found = set(start)
    grew = True
    while grew:
        grew = False
        for crate, deps in graph.items():
            if crate not in found and deps & found:
                found.add(crate)
                grew = True
    return found


def scope(changed, graph):
    """(arguments, reason) for the changed paths."""
    crates = set()
    for path in (p.strip() for p in changed):
        if not path:
            continue
        parts = path.split("/")
        if parts[0] == "crates" and len(parts) > 2 and parts[1] in graph:
            crates.add(parts[1])
        elif path.startswith("docs/guide/"):
            crates.add(APP)
        elif path.endswith(".md") or path.startswith(".github/"):
            continue
        else:
            return WORKSPACE, f"{path} isn't in one crate"
    if not crates:
        return f"-p {APP}", "no crate changed; the app is the minimum"
    reach = dependents(graph, crates)
    if CORE in reach:
        return WORKSPACE, "the change reaches operandi-core"
    if reach == set(graph):
        return WORKSPACE, "the change reaches every crate"
    args = " ".join(f"-p {c}" for c in sorted(reach))
    return args, f"changed {', '.join(sorted(crates))}; testing them and what uses them"


def self_test():
    graph = {
        "operandi-core": {"operandi-uv"},
        "operandi-uv": set(),
        "operandi-app": {"operandi-core", "operandi-layout", "operandi-cycles"},
        "operandi-layout": set(),
        "operandi-cycles": {"operandi-core"},
        "operandi-icon-studio": {"operandi-core", "operandi-cycles"},
    }
    cases = [
        (["crates/operandi-app/src/theme.rs"], "-p operandi-app"),
        (["crates/operandi-layout/src/lib.rs"], "-p operandi-app -p operandi-layout"),
        (["crates/operandi-uv/src/lib.rs"], WORKSPACE),
        (["crates/operandi-core/src/mesh.rs"], WORKSPACE),
        (["crates/operandi-cycles/src/lib.rs"],
         "-p operandi-app -p operandi-cycles -p operandi-icon-studio"),
        (["Cargo.lock"], WORKSPACE),
        (["fixtures/cube.obj"], WORKSPACE),
        (["scripts/merge-check.sh"], WORKSPACE),
        (["docs/CI.md", ".github/workflows/ci.yml"], "-p operandi-app"),
        (["docs/guide/tools/bevel.md"], "-p operandi-app"),
        (["crates/operandi-app/src/a.rs", "crates/operandi-core/src/b.rs"], WORKSPACE),
        ([], "-p operandi-app"),
    ]
    bad = 0
    for changed, want in cases:
        got, _ = scope(changed, graph)
        if got != want:
            print(f"test-scope self-test: {changed} -> {got!r}, want {want!r}")
            bad += 1
    print(f"test-scope self-test: {len(cases) - bad}/{len(cases)} passed")
    return 1 if bad else 0


def main(argv):
    if argv[:1] == ["--self-test"]:
        return self_test()
    if len(argv) == 2 and argv[0] == "--base":
        changed = subprocess.run(
            ["git", "diff", "--name-only", argv[1], "HEAD"],
            check=True, capture_output=True, text=True,
        ).stdout.splitlines()
    elif len(argv) == 2 and argv[0] == "--changed":
        with open(argv[1]) as f:
            changed = f.read().splitlines()
    else:
        print(__doc__, file=sys.stderr)
        return 2
    args, reason = scope(changed, workspace_graph())
    print(f"test-scope: {args} ({reason})", file=sys.stderr)
    print(args)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
