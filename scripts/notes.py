#!/usr/bin/env python3
"""The note files in docs/notes: one small file per pull request.

They take the place of adding lines to docs/PROGRESS.md and CHANGELOG.md,
where nearly every pull request edited the same few lines and clashed.
docs/notes/README.md says how to write one.

    scripts/notes.py check               every note is well formed
    scripts/notes.py log                 build log entries, newest first
    scripts/notes.py whats-new           what's new since the last release
    scripts/notes.py release 0.2.0       fold the notes into CHANGELOG.md
                                         (as version 0.2.0) and
                                         docs/PROGRESS.md, and delete them
    scripts/notes.py --self-test

Only the standard library, so it runs on any machine with Python 3.
"""
import datetime
import pathlib
import re
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
NEW = "What's new"
LOG = "Build log"
FILE_NAME = re.compile(r"^\d{4}-\d{2}-\d{2}-[A-Za-z0-9._-]+\.md$")
VERSION = re.compile(r"^\d+\.\d+\.\d+(-[A-Za-z0-9.]+)?$")


def parse(text):
    """({heading: body}, [problems]) for one note."""
    parts, problems, heading = {}, [], None
    for line in text.replace("\u2019", "'").splitlines():
        if line.startswith("#"):
            heading = line.lstrip("#").strip()
            if not line.startswith("## ") or heading not in (NEW, LOG):
                problems.append(f"unknown heading `{line}`; use `## {NEW}` or `## {LOG}`")
            elif heading in parts:
                problems.append(f"`## {heading}` is there twice")
            parts.setdefault(heading, [])
        elif heading is not None:
            parts[heading].append(line.rstrip())
        elif line.strip():
            problems.append(f"text before the first heading: `{line}`")
    parts = {h: "\n".join(body).strip() for h, body in parts.items()}
    for h, body in parts.items():
        if not body.startswith("- "):
            problems.append(f"`## {h}` must hold a list (lines starting with `- `)")
    if not parts:
        problems.append("the note is empty")
    return parts, problems


def note_files(root):
    """The notes, newest first (the date starts the file name)."""
    files = [p for p in (root / "docs/notes").iterdir() if p.name != "README.md"]
    return sorted(files, key=lambda p: p.name, reverse=True)


def check(root):
    """Every problem in every note, as `file: problem` lines."""
    problems = []
    for path in note_files(root):
        found = []
        if not FILE_NAME.match(path.name):
            found.append("name it <yyyy-mm-dd>-<branch>.md")
        else:
            found += parse(path.read_text(encoding="utf-8"))[1]
        problems += [f"docs/notes/{path.name}: {p}" for p in found]
    return problems


def collect(root, heading):
    """That heading's entries from every note, newest first."""
    bodies = (parse(p.read_text(encoding="utf-8"))[0].get(heading) for p in note_files(root))
    return [b for b in bodies if b]


def release(root, version, date):
    """Folds the notes into the two old files and deletes them."""
    changelog = root / "CHANGELOG.md"
    text = changelog.read_text(encoding="utf-8")
    if re.search(rf"^## {re.escape(version)}(\s|$)", text, re.M):
        sys.exit(f"notes: CHANGELOG.md already has a section for {version}.")
    news = "\n\n".join(collect(root, NEW))
    title = f"## {version} ({date})"
    # Pull requests from before the notes added their lines to Unreleased.
    old = re.search(r"^## Unreleased[^\n]*\n+", text, re.M)
    if old:
        start, end = old.span()
    else:
        first = re.search(r"^## ", text, re.M)
        start = end = first.start() if first else len(text)
    text = text[:start] + title + "\n\n" + (news + "\n\n" if news else "") + text[end:]

    progress = root / "docs/PROGRESS.md"
    ledger = progress.read_text(encoding="utf-8")
    log = "\n".join(collect(root, LOG))
    if log:
        # The entries go above the first one, below the title and its note.
        at = re.search(r"^- ", ledger, re.M)
        at = at.start() if at else len(ledger)
        ledger = ledger[:at] + log + "\n" + ledger[at:]

    # Both texts are ready before anything is written or deleted.
    changelog.write_text(text, encoding="utf-8", newline="\n")
    progress.write_text(ledger, encoding="utf-8", newline="\n")
    for path in note_files(root):
        path.unlink()


def self_test():
    good = f"## {NEW}\n\n- **Bevel** is round.\n\n## {LOG}\n\n- Bevel (`bevel.rs`).\n"
    assert parse(good) == ({NEW: "- **Bevel** is round.", LOG: "- Bevel (`bevel.rs`)."}, [])
    assert not parse(f"## {LOG}\n- x\n  more\n")[1]
    assert not parse("## What\u2019s new\n- x\n")[1]
    for bad in ["", "- x\n", "## News\n- x\n", f"## {LOG}\n", f"## {LOG}\nx\n",
                f"## {LOG}\n- x\n## {LOG}\n- y\n"]:
        assert parse(bad)[1], bad
    for unreleased in ("## Unreleased\n\n- Old way.\n\n", ""):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            notes = root / "docs/notes"
            notes.mkdir(parents=True)
            (notes / "README.md").write_text("how to")
            (notes / "2026-01-01-a.md").write_text(good)
            (notes / "2026-01-02-b.md").write_text(f"## {NEW}\n- Newer.\n")
            assert not check(root)
            (notes / "b.md").write_text(good)
            assert len(check(root)) == 1
            (notes / "b.md").unlink()
            (root / "CHANGELOG.md").write_text(
                f"# Changelog\n\nIntro.\n\n{unreleased}## 0.1.0 (x)\n\n- First.\n")
            (root / "docs/PROGRESS.md").write_text("# Milestone progress ledger\n" + "\nIntro.\n\n- Old.\n")
            release(root, "0.2.0", "2026-01-03")
            old = "- Old way.\n\n" if unreleased else ""
            assert (root / "CHANGELOG.md").read_text() == (
                "# Changelog\n\nIntro.\n\n## 0.2.0 (2026-01-03)\n\n- Newer.\n\n"
                f"- **Bevel** is round.\n\n{old}## 0.1.0 (x)\n\n- First.\n")
            assert (root / "docs/PROGRESS.md").read_text() == (
                "# Milestone progress ledger\n" + "\nIntro.\n\n- Bevel (`bevel.rs`).\n- Old.\n")
            assert [p.name for p in notes.iterdir()] == ["README.md"]
    print("notes self-test: passed")


def main(argv):
    if argv == ["--self-test"]:
        self_test()
    elif argv == ["check"]:
        problems = check(ROOT)
        if problems:
            sys.exit("\n".join(problems) + "\nHow to write a note: docs/notes/README.md")
        print(f"notes: {len(note_files(ROOT))} notes, all well formed.")
    elif argv == ["log"]:
        print("\n".join(collect(ROOT, LOG)))
    elif argv == ["whats-new"]:
        print("\n\n".join(collect(ROOT, NEW)))
    elif len(argv) == 2 and argv[0] == "release" and VERSION.match(argv[1]):
        problems = check(ROOT)
        if problems:
            sys.exit("\n".join(problems) + "\nnotes: nothing was changed.")
        release(ROOT, argv[1], datetime.date.today().isoformat())
        print(f"notes: folded into CHANGELOG.md ({argv[1]}) and docs/PROGRESS.md. Commit the result.")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
