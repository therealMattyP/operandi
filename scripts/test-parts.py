#!/usr/bin/env python3
"""Every test once, split over several machines (cloud CI, docs/CI.md).

One machine builds the test programs and packs them; the others unpack them
and each run their part; a last one checks that the parts add up to every
test. Building once matters: it takes as long as a quarter of the tests.

    scripts/test-parts.py build [cargo scope...]      build only
    scripts/test-parts.py pack OUT [cargo scope...]   build, list, pack
    scripts/test-parts.py run OUT PART/PARTS RESULTS  run one part (1/4)
    scripts/test-parts.py check OUT PARTS RESULTS     did every test run once?
    scripts/test-parts.py --self-test

`pack` writes OUT/plan.json (each program and the names of its tests) and
OUT/programs.tar.zst. `run` needs the same checkout at the same path, as
tests read files from it. Each program's tests are dealt out like cards:
the first to part 1, the second to part 2, and so on. Neighbours in the list
are the same kind of test and take about as long, so the parts come out
even without a table of times to keep up.

`#[ignore]`d tests aren't run, as with `cargo test`.
"""
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SUMMARY = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed;", re.M)
TIMED = re.compile(r"^test (\S+)(?: - should panic)? \.\.\. \w+ <([\d.]+)s>$", re.M)
SLOWEST = 25


def part_of(names, part, parts):
    """The names part `part` (from 1) of `parts` runs."""
    return sorted(names)[part - 1::parts]


def cargo_programs(messages):
    """(test programs, other programs) from cargo's JSON messages.

    The others are the workspace's own binaries, which tests start
    (CARGO_BIN_EXE_...).
    """
    tests, others = [], []
    for line in messages.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if m.get("reason") != "compiler-artifact" or not m.get("executable"):
            continue
        exe = os.path.relpath(m["executable"], ROOT)
        if m["profile"]["test"]:
            crate = os.path.relpath(os.path.dirname(m["manifest_path"]), ROOT)
            tests.append({
                "name": f"{os.path.basename(crate)} {m['target']['name']} ({m['target']['kind'][0]})",
                "dir": crate,
                "exe": exe,
            })
        elif m["target"]["kind"] == ["bin"]:
            others.append(exe)
    return tests, others


def names_in(listing):
    return [l[: -len(": test")] for l in listing.splitlines() if l.endswith(": test")]


def list_tests(program):
    """The names of the tests a plain run of `program` runs."""
    def listed(*more):
        return names_in(subprocess.run(
            [str(ROOT / program["exe"]), "--list", "--format", "terse", *more],
            cwd=ROOT / program["dir"], check=True, capture_output=True, text=True,
        ).stdout)
    ignored = set(listed("--ignored"))
    return sorted(n for n in listed() if n not in ignored)


def build_rounds(scope):
    """The options of each cargo build that makes the test programs.

    The whole workspace takes four, so its big programs are never compiled
    side by side on GitHub's 16 GB machine: core (7 GB), core's own tests
    (8), core's `tests/` folder, then the app (5) and its tests (8). Core and
    its own tests together ran out of memory, and the build hung until its 45
    minutes were up (2026-12-31). Each round reuses what the ones before
    built. A smaller scope never has core in it (test-scope.py).
    """
    if scope and "--workspace" not in scope:
        return [scope]
    return [
        ["--workspace", "--lib", "--exclude", "operandi-core"],
        ["--workspace", "--lib"],
        ["--workspace", "--test", "*"],
        ["--workspace"],
    ]


def build(scope):
    """Builds the test programs; the last round's finished cargo process."""
    for options in build_rounds(scope):
        done = subprocess.run(
            ["cargo", "test", "--locked", *options, "--no-run",
             "--message-format=json-render-diagnostics"],
            cwd=ROOT, stdout=subprocess.PIPE, text=True,
        )
        if done.returncode:
            break
    return done


def pack(out, scope):
    out.mkdir(parents=True, exist_ok=True)
    built = build(scope)
    # The last round lists every program, the ones already built included.
    if built.returncode:
        print("test-parts: the test build failed; no tests were run.", file=sys.stderr)
        return built.returncode
    programs, others = cargo_programs(built.stdout)
    if not programs:
        print("test-parts: Cargo built no test programs; nothing to test.", file=sys.stderr)
        return 1
    for program in programs:
        program["tests"] = list_tests(program)
    (out / "plan.json").write_text(json.dumps(programs, indent=1))
    files = [p["exe"] for p in programs if p["tests"]] + others
    archive = (out / "programs.tar.zst").resolve()
    subprocess.run(["tar", "--use-compress-program=zstd -T0 -3", "-cf", str(archive),
                    *sorted(set(files))], cwd=ROOT, check=True)
    print(f"test-parts: {sum(len(p['tests']) for p in programs)} tests in {len(programs)} "
          f"programs, {archive.stat().st_size / 1e6:.0f} MB packed.")
    return 0


def run_program(program, names):
    """Runs `names`; (passed, failed, output). Counts are None if it died."""
    # The times each test took are still an unstable test option.
    env = {**os.environ, "RUSTC_BOOTSTRAP": "1"}
    # As `cargo test` does through .cargo/config.toml.
    env.setdefault("RUST_MIN_STACK", "8388608")
    done = subprocess.run(
        [str(ROOT / program["exe"]), "--exact", "-Zunstable-options", "--report-time", *names],
        cwd=ROOT / program["dir"], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, errors="replace",
    )
    # The last one: a test may print another test program's output.
    counts = SUMMARY.findall(done.stdout)
    passed, failed = map(int, counts[-1]) if counts else (None, None)
    if done.returncode and not failed:
        failed = None
    return passed, failed, done.stdout


def run(out, part, parts, results):
    plan = json.loads((out / "plan.json").read_text())
    # On the machine that built them the programs are already in place.
    if not all((ROOT / p["exe"]).exists() for p in plan if p["tests"]):
        subprocess.run(["tar", "--use-compress-program=zstd -d", "-xf",
                        str((out / "programs.tar.zst").resolve())], cwd=ROOT, check=True)
    report, times, bad = {}, [], 0
    for program in plan:
        names = part_of(program["tests"], part, parts)
        if not names:
            continue
        start = time.time()
        passed, failed, output = run_program(program, names)
        ok = passed == len(names) and failed == 0
        report[program["name"]] = {"passed": passed, "failed": failed}
        times += [(float(s), f"{program['name']}: {n}") for n, s in TIMED.findall(output)]
        print(f"{'ok    ' if ok else 'FAILED'} {time.time() - start:6.1f} s  "
              f"{passed}/{len(names)} passed  {program['name']}", flush=True)
        if not ok:
            bad += 1
            print(output, flush=True)
    results.mkdir(parents=True, exist_ok=True)
    (results / f"part-{part}.json").write_text(json.dumps(report, indent=1))
    print(f"\nThe slowest tests in part {part} of {parts}:")
    for seconds, name in sorted(times, reverse=True)[:SLOWEST]:
        print(f"{seconds:7.1f} s  {name}")
    print(f"test-parts: part {part}/{parts}: {bad} test programs failed.")
    return 1 if bad else 0


def problems(plan, reports):
    """What is wrong with the parts' reports ([] if every test passed once).

    `reports` holds one report per part, None where a part left none.
    """
    found = []
    for i, report in enumerate(reports, 1):
        if report is None:
            found.append(f"part {i} left no result")
            continue
        for program in plan:
            want = len(part_of(program["tests"], i, len(reports)))
            got = report.get(program["name"], {"passed": 0, "failed": 0})
            if got["failed"] != 0 or got["passed"] != want:
                found.append(f"part {i}, {program['name']}: {got['passed']} of {want} passed")
    return found


def check(out, parts, results):
    plan = json.loads((out / "plan.json").read_text())
    reports = []
    for i in range(1, parts + 1):
        path = results / f"part-{i}.json"
        reports.append(json.loads(path.read_text()) if path.exists() else None)
    found = problems(plan, reports)
    for problem in found:
        print(f"test-parts: {problem}")
    ran = sum(p["passed"] or 0 for r in reports if r for p in r.values())
    print(f"test-parts: {ran} tests passed in {parts} parts; the build has "
          f"{sum(len(p['tests']) for p in plan)}.")
    return 1 if found else 0


def self_test():
    names = [f"t{i}" for i in range(10)]
    dealt = [part_of(names, i, 4) for i in range(1, 5)]
    plan = [{"name": "a", "tests": names}, {"name": "b", "tests": ["one"]}]
    good = [{"a": {"passed": len(d), "failed": 0}} for d in dealt]
    good[0]["b"] = {"passed": 1, "failed": 0}
    def but(part, name, passed, failed):
        changed = [dict(r) for r in good]
        changed[part][name] = {"passed": passed, "failed": failed}
        return changed
    twice = "test x ... ok <1.5s>\ntest result: ok. 9 passed; 0 failed; 0 ignored\n"
    cases = [
        ("each test in one part", sorted(sum(dealt, [])), names),
        ("parts of even size", [len(d) for d in dealt], [3, 3, 2, 2]),
        ("a full build ends with everything", build_rounds([])[-1], ["--workspace"]),
        ("a small scope builds at once", build_rounds(["-p", "x"]), [["-p", "x"]]),
        ("ignores other lines", names_in("a::b: test\nc: benchmark\n\n1 test\n"), ["a::b"]),
        ("reads the counts", SUMMARY.findall(twice), [("9", "0")]),
        ("reads the times", TIMED.findall(twice), [("x", "1.5")]),
        ("all passed", problems(plan, good), []),
        ("a failure shows", len(problems(plan, but(1, "a", 2, 1))), 1),
        ("a crash shows", len(problems(plan, but(1, "a", None, None))), 1),
        ("a test left out shows", len(problems(plan, but(2, "a", 1, 0))), 1),
        ("a program left out shows", len(problems(plan, [{}] + good[1:])), 2),
        ("a missing part shows", len(problems(plan, good[:3] + [None])), 1),
    ]
    bad = [c for c in cases if c[1] != c[2]]
    for name, got, want in bad:
        print(f"test-parts self-test: {name}: {got!r}, want {want!r}")
    print(f"test-parts self-test: {len(cases) - len(bad)}/{len(cases)} passed")
    return 1 if bad else 0


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    if len(argv) >= 2 and argv[0] == "pack":
        return pack(Path(argv[1]), argv[2:])
    if argv[:1] == ["build"]:
        return build(argv[1:]).returncode
    if len(argv) == 4 and argv[0] == "run":
        part, parts = map(int, argv[2].split("/"))
        return run(Path(argv[1]), part, parts, Path(argv[3]))
    if len(argv) == 4 and argv[0] == "check":
        return check(Path(argv[1]), int(argv[2]), Path(argv[3]))
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
