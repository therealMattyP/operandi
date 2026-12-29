#!/usr/bin/env python3
"""Gives new saved features their scene file versions, in landing order.

Each new kind of saved data is a file in `crates/operandi-core/scene-features/`
(README.md there). `numbers.txt` beside them lists the ones that have landed
with their versions. A pull request adds a feature file and leaves the list
alone; whoever lands it runs `record`, so pull requests never compete for a
number and never clash over the list.

    scripts/scene-features.py record [--commit REV]
        Adds the features REV (default HEAD) has and the list lacks. Makes a
        commit on top of REV without touching any checkout, and prints its id
        (or REV's own id when there was nothing to add). merge-train.sh runs
        this after merging a train's branches.
    scripts/scene-features.py check [--commit REV] [--base BASE]
        Fails unless REV may land on BASE (default origin/main): every
        feature has a number, BASE's numbers are untouched and the new ones
        come after them.
    scripts/scene-features.py check --pull-request [--commit REV] [--base BASE]
        Fails if REV, a pull request merged onto BASE, changes the list.
    scripts/scene-features.py --self-test

The list is always worked out from origin/main's: its lines, any line it
ever had (a number stays taken when its feature is backed out), then the new
features. Those already on main but not listed (a merge that skipped
`record`) come first, in the order they landed; the rest go by name. So a
clash in numbers.txt is fixed by taking main's and running `record` again.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile

FOLDER = "crates/operandi-core/scene-features"
NUMBERS = f"{FOLDER}/numbers.txt"
SUFFIX = ".feature"
# The last version from before the list (LAST_FIXED_VERSION in
# crates/operandi-core/build_scene_features.rs).
LAST_FIXED = 203
MAIN = "origin/main"
LINE = re.compile(r"(\d+) ([a-z][a-z0-9_]*)")


class Problem(Exception):
    """Something the person running this has to put right."""


def git(*args, stdin=None, env=None):
    done = subprocess.run(
        ["git", *args], input=stdin, env=env, capture_output=True, text=True
    )
    if done.returncode:
        raise Problem(f"git {' '.join(args)}: {done.stderr.strip()}")
    return done.stdout


def parse(text):
    """The list's `(version, name)` lines."""
    numbers = []
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        found = LINE.fullmatch(line)
        if not found:
            raise Problem(f"{NUMBERS}: `{line}` isn't `<version> <name>`")
        numbers.append((int(found[1]), found[2]))
    return numbers


def files_at(rev):
    """The names of the files in the folder at `rev`."""
    listed = git("ls-tree", "--name-only", rev, f"{FOLDER}/").splitlines()
    return {os.path.basename(path) for path in listed}


def features_at(rev):
    return {f[: -len(SUFFIX)] for f in files_at(rev) if f.endswith(SUFFIX)}


def list_at(rev):
    """The list's text at `rev`; empty from before there was one."""
    return git("show", f"{rev}:{NUMBERS}") if "numbers.txt" in files_at(rev) else ""


def ever_given(main):
    """Every line the list has had on `main`, by name."""
    # Oldest first, so a line a later landing rewrote (a train that numbered
    # its features twice) gives way to the newer one.
    patch = git(
        "log", "-m", "--first-parent", "--reverse", "-p", "--format=", main, "--", NUMBERS
    )
    added = [line[1:] for line in patch.splitlines() if re.match(r"\+\d", line)]
    return {name: version for version, name in parse("\n".join(added))}


def landed_order(main):
    """Features by when they first landed on `main`, oldest first."""
    log = git(
        "log", "-m", "--first-parent", "--reverse", "--diff-filter=A", "--no-renames",
        "--name-only", "--format=", main, "--", FOLDER,
    )
    names = [os.path.basename(p) for p in log.splitlines() if p.endswith(SUFFIX)]
    return list(dict.fromkeys(n[: -len(SUFFIX)] for n in names))


def number(given, features, landed):
    """The whole list: `given` (name to version) and new numbers for the
    `features` it lacks, those in `landed` first and in its order."""
    numbers = dict(given)
    last = max(numbers.values(), default=LAST_FIXED)
    new = [n for n in landed if n in features and n not in numbers]
    new += sorted(features - set(new) - set(numbers))
    for name in new:
        last += 1
        numbers[name] = last
    return sorted((version, name) for name, version in numbers.items())


def expected(rev, main):
    return number(ever_given(main), features_at(rev), landed_order(main))


def with_numbers(text, numbers):
    """The file `text` with its lines replaced; its comments stay."""
    comments = [line for line in text.splitlines() if line.startswith("#")]
    return "\n".join(comments + [f"{v} {n}" for v, n in numbers]) + "\n"


def record(rev, main):
    """A commit on top of `rev` with every feature numbered."""
    rev = git("rev-parse", f"{rev}^{{commit}}").strip()
    if not features_at(rev) and not list_at(rev):
        return rev  # From before the list.
    numbers = expected(rev, main)
    old = list_at(rev)
    if parse(old) == numbers:
        return rev
    # The header comes from main when the two sides clashed over the file.
    header = list_at(main) or old
    blob = git("hash-object", "-w", "--stdin", stdin=with_numbers(header, numbers)).strip()
    with tempfile.TemporaryDirectory() as folder:
        env = {**os.environ, "GIT_INDEX_FILE": os.path.join(folder, "index")}
        git("read-tree", rev, env=env)
        git("update-index", "--add", "--cacheinfo", f"100644,{blob},{NUMBERS}", env=env)
        tree = git("write-tree", env=env).strip()
    before = set(parse(old))
    given = ", ".join(f"{n} = {v}" for v, n in numbers if (v, n) not in before)
    name = git("config", "user.name").strip()
    email = git("config", "user.email").strip()
    message = (
        f"Give new saved features their scene file versions\n\n{given}\n\n"
        f"Signed-off-by: {name} <{email}>\n"
    )
    print(f"scene-features: {given}", file=sys.stderr)
    return git("commit-tree", tree, "-p", rev, stdin=message).strip()


def check_landing(rev, base):
    numbers = parse(list_at(rev))
    given = parse(list_at(base))
    waiting = sorted(features_at(rev) - {name for _, name in numbers})
    versions = [version for version, _ in numbers]
    shared = sorted({v for v in versions if versions.count(v) > 1})
    if shared:
        what = f"two features share version {', '.join(map(str, shared))}"
    elif waiting:
        what = f"no version yet for {', '.join(waiting)}"
    elif numbers[: len(given)] != given:
        what = f"it changes numbers {base} already gave"
    else:
        return
    raise Problem(
        f"{NUMBERS}: {what}. Land the branch with scripts/merge-train.sh, or "
        "on a train you made by hand run scripts/scene-features.py record"
    )


def check_pull_request(rev, base):
    # The lines, not the text: a comment may change, and the pull request that
    # brought the empty list had no list to compare with.
    if parse(list_at(rev)) != parse(list_at(base)):
        raise Problem(
            f"{NUMBERS}: leave this list alone in a pull request; numbers are "
            f"given when it lands. Undo with: git checkout {MAIN} -- {NUMBERS}"
        )


def self_test():
    """Lands made-up features in a throwaway repository."""
    with tempfile.TemporaryDirectory() as folder:
        os.chdir(folder)
        git("init", "-q", "-b", "main")
        git("config", "user.name", "Self Test")
        git("config", "user.email", "self-test@example.invalid")
        git("commit", "-q", "--allow-empty", "-m", "before the list")
        git("branch", "before")
        os.makedirs(FOLDER)

        def commit(*features, remove=()):
            for name in features:
                with open(f"{FOLDER}/{name}{SUFFIX}", "w") as f:
                    f.write("check: crate::a\nholds: it\n")
            for name in remove:
                os.remove(f"{FOLDER}/{name}{SUFFIX}")
            git("add", "-A")
            git("commit", "-q", "-m", "change")

        def branch(name, *features):
            git("checkout", "-q", "-b", name, "main")
            commit(*features)
            git("checkout", "-q", "main")

        def land(name):
            git("merge", "-q", "--no-ff", "-m", f"Merge {name}", name)
            git("reset", "-q", "--hard", record("HEAD", "main~1"))

        def listed():
            return [f"{v} {n}" for v, n in parse(list_at("main"))]

        with open(NUMBERS, "w") as f:
            f.write("# header\n")
        git("add", "-A")
        git("commit", "-q", "-m", "start")
        check_pull_request("main", "before")
        branch("one", "zebra")
        branch("two", "apple")
        branch("three", "mango")
        land("one")
        assert listed() == ["204 zebra"]
        # A branch that merges main in keeps main's number and gets its own
        # after it, though its name sorts first.
        git("checkout", "-q", "two")
        git("merge", "-q", "-m", "Merge main", "main")
        check_pull_request("two", "main")
        git("checkout", "-q", "main")
        land("two")
        assert listed() == ["204 zebra", "205 apple"]
        check_landing("main", "main")

        # Landed without `record`: noticed, then numbered in landing order.
        git("merge", "-q", "--no-ff", "-m", "Merge three", "three")
        commit("fig")
        try:
            check_landing("main", "main")
        except Problem as problem:
            assert "fig, mango" in str(problem), problem
        else:
            raise AssertionError("a feature without a number passed")
        git("reset", "-q", "--hard", record("main", "main"))
        assert listed()[2:] == ["206 mango", "207 fig"]

        # Backed out with its line: the number stays taken.
        text = list_at("main").replace("207 fig\n", "")
        with open(NUMBERS, "w") as f:
            f.write(text)
        commit("kiwi", remove=["fig"])
        git("reset", "-q", "--hard", record("main", "main"))
        assert listed()[3:] == ["207 fig", "208 kiwi"]
        assert record("main", "main") == git("rev-parse", "main").strip()
        assert list_at("main").startswith("# header\n")

        # A train that numbered twice (a feature given one version, then the
        # next once another feature joined): the newer line counts.
        git("checkout", "-q", "-b", "twice", "main")
        commit("pear")
        with open(NUMBERS, "w") as f:
            f.write(list_at("twice") + "209 pear\n")
        commit("lime")
        with open(NUMBERS, "w") as f:
            f.write(list_at("twice").replace("209 pear\n", "209 lime\n210 pear\n"))
        commit()
        git("checkout", "-q", "main")
        before = git("rev-parse", "main").strip()
        git("merge", "-q", "--ff-only", "twice")  # as a train lands
        check_landing("main", before)
        branch("after", "quince")
        land("after")
        assert listed()[5:] == ["209 lime", "210 pear", "211 quince"], listed()

        # Two features on one version are refused.
        git("checkout", "-q", "-b", "shared", "main")
        with open(NUMBERS, "w") as f:
            f.write(list_at("main").replace("211 quince", "210 quince"))
        commit()
        try:
            check_landing("shared", "main~0")
        except Problem as problem:
            assert "share version 210" in str(problem), problem
        else:
            raise AssertionError("two features on one version passed")
        git("checkout", "-q", "main")

        # A changed number and a pull request that numbers itself are refused.
        git("checkout", "-q", "-b", "changed", "main")
        with open(NUMBERS, "w") as f:
            f.write(list_at("main").replace("204 zebra\n", ""))
        commit(remove=["zebra"])
        try:
            check_landing("changed", "main")
        except Problem as problem:
            assert "already gave" in str(problem), problem
        else:
            raise AssertionError("a changed number passed")
        try:
            check_pull_request("main", "one")
        except Problem:
            pass
        else:
            raise AssertionError("a pull request changed the list")
        os.chdir("/")
    print("scene-features: self-test passed")


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("action", nargs="?", choices=["record", "check"])
    parser.add_argument("--commit", default="HEAD", metavar="REV")
    parser.add_argument("--base", default=MAIN, metavar="BASE")
    parser.add_argument("--pull-request", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    # The folder's paths are from the repository's top.
    os.chdir(git("rev-parse", "--show-toplevel").strip())
    if args.action == "record":
        print(record(args.commit, MAIN))
    elif args.action != "check":
        parser.error("say record or check")
    elif args.pull_request:
        check_pull_request(args.commit, args.base)
    else:
        check_landing(args.commit, args.base)


if __name__ == "__main__":
    try:
        main()
    except Problem as problem:
        sys.exit(f"scene-features: {problem}")
