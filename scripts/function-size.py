#!/usr/bin/env python3
"""Function size check: no new giant functions, and the old ones only shrink.

Every Rust function outside test code may be at most LIMIT lines long,
counting only lines with code on them (blank lines and comment-only lines
are free, so explaining a function never costs anything). Functions that
were already longer on 2026-12-01 are listed in the allowlist
(scripts/function-size-allowlist.txt) with the size they had then; each
may stay at or under that size, never grow.

Why a script and not clippy's `too_many_lines`: clippy has one limit for
everyone, so the old giants would each need an `#[allow]`, and once allowed
a function can grow without bound. This script remembers each giant's size.

    scripts/function-size.py                  # list the longest functions
    scripts/function-size.py --check          # CI: fail on a new or grown giant
    scripts/function-size.py --check --base origin/main
                                              # ...and on an allowlist line that
                                              # was added or raised against main
    scripts/function-size.py --touched --base origin/main
                                              # fail when a PR edits an allowlisted
                                              # function without splitting it first
                                              # (add --urgent to only warn)
    scripts/function-size.py --update         # shrink the allowlist to today's
                                              # sizes (never adds or raises a line)
    scripts/function-size.py --self-test      # check the scanner on small samples

Split when touched (2026-12-02): editing an allowlisted function? Split it
first in a pull request of its own (no behaviour change), then make the
change on top. `--touched` compares each listed function's code (comments,
blank lines and indentation ignored) with the base's copy and fails when it
changed while its allowlist line didn't drop. Urgent fixes (crashes, data
loss, regressions blocking testing) get the "urgent-fix" label, which makes
CI pass `--urgent`: a warning, and the split follows after.

Shrinking a giant? Run `--update` and commit the allowlist with it, so the
function can't grow back. Moving a function to another file (a split) is
fine: `--check` follows it by name, and `--update` moves its line.

Some functions belong together: a `match` over every command, a dispatch
table, a long run of steps that all share one set of locals. Splitting
those only makes the reader jump around and pass the context down as
arguments. Such a function may carry a reviewed exemption, a comment right
above it (attributes and doc comments may sit between):

    // function-size: allow - <why this is clearer whole>

The reason is required (at least MIN_REASON characters). The marker is a
request, not a right: a reviewer must approve every new one (CI lists them
and says which are new against the base), the script prints the full list
every run, and the allowlist's rule is untouched. Try first to group the
shared context into a struct and split on that. Exemptions don't lift the
split-when-touched rule for allowlisted functions that don't carry one.

It is a text scan (no build), like scripts/area-deps.py, and takes a few
seconds. Test code is left out: `tests/` folders, `*_tests.rs`, `tests.rs`,
`#[cfg(test)]` modules and `#[test]` functions. Long tables of test cases
are fine. A nested `fn` counts on its own and also inside its parent.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from bisect import bisect_right
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
ALLOWLIST = REPO / "scripts" / "function-size-allowlist.txt"
ALLOWLIST_REL = "scripts/function-size-allowlist.txt"

# Code lines a function may have. Two screens of code: long enough for an
# egui panel or a tool's big `match`, short enough that a reader can hold
# the whole function in their head. Clippy's own default is 100; lower
# this toward it once the giants are split (doing so adds allowlist lines,
# which is the maintainer's call).
LIMIT = 150

# The exemption marker (see the docstring): `function-size: allow` then a
# dash or colon and the reason. The reason has to say something.
EXEMPT_RE = re.compile(r"function-size:\s*allow\b\s*(?:[-:\u2013\u2014]+\s*)?(.*)")
MIN_REASON = 15

SCAN_DIRS = ("crates", "kits", "tools")
SKIP_PARTS = {"target", "vendor", "node_modules"}

IDENT = r"[A-Za-z_][A-Za-z0-9_]*"
FN_RE = re.compile(r"\bfn\s+(" + IDENT + r")")
CFG_TEST_MOD_RE = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]\s*(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+" + IDENT + r"\s*\{")
# Attributes (and visibility/qualifiers) directly in front of an `fn`.
ATTRS_BEFORE_RE = re.compile(
    r"((?:#\s*\[[^\]]*\]\s*)*)(?:pub(?:\s*\([^)]*\))?\s+)?(?:(?:const|async|unsafe|extern(?:\s+\"[^\"]*\")?)\s+)*$"
)
# How far back from an `fn` to look for its attributes, in characters.
ATTR_WINDOW = 400
TEST_ATTR_RE = re.compile(r"#\s*\[\s*(?:test|cfg\s*\(\s*test\s*\)|[A-Za-z_:]*::test)\b")


# --------------------------------------------------------------------------
# Lexing (same rules as scripts/area-deps.py's strip_rust)
# --------------------------------------------------------------------------


# The next place a comment or literal could start.
TOKEN_RE = re.compile(r"//|/\*|(?<![A-Za-z0-9_])b?r#*\"|b?\"|'")
RAW_STR_RE = re.compile(r"b?r(#*)\"")
CHAR_RE = re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'])'")
BLOCK_RE = re.compile(r"/\*|\*/")
NOT_NEWLINE_RE = re.compile(r"[^\n]")
NEWLINE_RE = re.compile(r"\n")


def blank_spans(text: str) -> tuple:
    """(comment spans, literal spans) as (start, end) index pairs, using the
    same rules as scripts/area-deps.py's strip_rust. Lifetimes (`'a`) are
    not literals."""
    comments, literals = [], []
    i, n = 0, len(text)
    while True:
        m = TOKEN_RE.search(text, i)
        if not m:
            break
        i, tok = m.start(), m.group()
        if tok == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            comments.append((i, j))
        elif tok == "/*":
            depth, j = 1, i + 2
            while depth:
                b = BLOCK_RE.search(text, j)
                if not b:
                    j = n
                    break
                depth += 1 if b.group() == "/*" else -1
                j = b.end()
            comments.append((i, j))
        elif tok == "'":
            c = CHAR_RE.match(text, i)
            if not c:
                i += 1
                continue
            j = c.end()
            literals.append((i, j))
        elif tok.endswith('"') and "r" in tok:
            hashes = RAW_STR_RE.match(text, i).group(1)
            j = text.find('"' + hashes, m.end())
            j = n if j < 0 else j + 1 + len(hashes)
            literals.append((i, j))
        else:
            j = m.end()
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            j += 1
            literals.append((i, j))
        i = j
    return comments, literals


def blanked(text: str, spans: list) -> str:
    """`text` with every span turned into spaces, newlines kept."""
    parts, at = [], 0
    for a, b in sorted(spans):
        parts.append(text[at:a])
        parts.append(NOT_NEWLINE_RE.sub(" ", text[a:b]))
        at = b
    parts.append(text[at:])
    return "".join(parts)


def strip_rust(text: str, literals: bool = True) -> str:
    """Replace comments (and, with `literals`, string and char literals) with
    spaces, keeping newlines so line numbers stay put."""
    comments, lits = blank_spans(text)
    return blanked(text, comments + lits if literals else comments)


def match_brace(text: str, open_at: int) -> int:
    """Index just past the brace that closes the one at `open_at`."""
    depth = 0
    for k in range(open_at, len(text)):
        if text[k] == "{":
            depth += 1
        elif text[k] == "}":
            depth -= 1
            if depth == 0:
                return k + 1
    return len(text)


def body_start(code: str, at: int) -> int:
    """Index of the `{` opening the body of the fn whose name ends at `at`,
    or -1 for a bodiless declaration (`fn f();` in a trait)."""
    depth = 0
    for k in range(at, len(code)):
        c = code[k]
        if c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
        elif depth == 0 and c == ";":
            return -1
        elif depth == 0 and c == "{":
            return k
    return -1


# --------------------------------------------------------------------------
# Measuring
# --------------------------------------------------------------------------


def is_test_file(rel: str) -> bool:
    parts = rel.split("/")
    name = parts[-1]
    return "tests" in parts[:-1] or name.endswith("_tests.rs") or name == "tests.rs"


def fn_spans(code: str) -> list:
    """(name, start, end) for every non-test fn with a body in `code` (text
    with comments and literals blanked). `start` is the `fn` keyword, `end`
    is just past the closing brace."""
    test_spans = []
    for m in CFG_TEST_MOD_RE.finditer(code):
        test_spans.append((m.start(), match_brace(code, m.end() - 1)))

    out = []
    for m in FN_RE.finditer(code):
        if any(a <= m.start() < b for a, b in test_spans):
            continue
        attrs = ATTRS_BEFORE_RE.search(code[max(0, m.start() - ATTR_WINDOW) : m.start()])
        if attrs and TEST_ATTR_RE.search(attrs.group(1) or ""):
            continue
        open_at = body_start(code, m.end())
        if open_at < 0:
            continue
        out.append((m.group(1), m.start(), match_brace(code, open_at)))
    return out


def exemption_for(lines: list, first: int):
    """The reason in a `function-size: allow` comment directly above the fn on
    0-based line `first`, or None. Attributes and comments may sit between;
    a blank line or other code ends the search. "" means a marker with no
    reason."""
    k = first - 1
    while k >= 0:
        ln = lines[k].strip()
        m = EXEMPT_RE.search(ln) if ln.startswith("//") else None
        if m:
            return m.group(1).strip()
        if not (ln.startswith("//") or ln.startswith("#[") or ln.endswith("]")):
            return None
        k -= 1
    return None


def measure_text(text: str, exempt: dict = None) -> list:
    """(name, code lines, first line number) for every non-test fn with a body.
    With `exempt` (a dict), functions carrying a function-size exemption
    marker are left out of the result and filed there as
    {(name, line): (code lines, reason)}."""
    raw_lines = text.split("\n")
    comments, lits = blank_spans(text)
    code = blanked(text, comments + lits)
    no_comments = blanked(text, comments)
    line_starts = [0] + [m.end() for m in NEWLINE_RE.finditer(text)]
    # running count of lines with code on them, by line index
    counted = [0]
    for line in no_comments.split("\n"):
        counted.append(counted[-1] + (1 if line.strip() else 0))

    out = []
    for name, start, end in fn_spans(code):
        first = bisect_right(line_starts, start) - 1
        last = bisect_right(line_starts, end - 1) - 1
        n = counted[last + 1] - counted[first]
        reason = exemption_for(raw_lines, first) if exempt is not None else None
        if reason is not None:
            exempt[(name, first + 1)] = (n, reason)
        else:
            out.append((name, n, first + 1))
    return out


def fn_bodies(text: str) -> dict:
    """{name: sorted list of bodies} for every non-test fn, each body with
    comments, blank lines and indentation dropped, so that only a change to
    the code itself counts as an edit (rewording a comment or rustfmt
    re-indenting doesn't)."""
    comments, lits = blank_spans(text)
    code = blanked(text, comments + lits)
    no_comments = blanked(text, comments)
    out = {}
    for name, start, end in fn_spans(code):
        lines = (ln.strip() for ln in no_comments[start:end].split("\n"))
        out.setdefault(name, []).append("\n".join(ln for ln in lines if ln))
    return {name: sorted(bodies) for name, bodies in out.items()}


def scan(root: Path = REPO, exempt: list = None) -> list:
    """(path, name, lines, line number) for every non-test fn in the repo.
    Exempted functions are left out; with `exempt` (a list) they are added
    there as (path, name, lines, line number, reason)."""
    found = []
    for top in SCAN_DIRS:
        for p in sorted((root / top).rglob("*.rs")):
            rel = p.relative_to(root).as_posix()
            if SKIP_PARTS.intersection(p.parts) or is_test_file(rel):
                continue
            text = p.read_text(encoding="utf-8", errors="replace")
            ex = {} if exempt is not None else None
            for name, n, line in measure_text(text, ex):
                found.append((rel, name, n, line))
            for (name, line), (n, reason) in (ex or {}).items():
                exempt.append((rel, name, n, line, reason))
    return found


def giants(found: list) -> dict:
    """{(path, name): (lines, line number)} for functions over LIMIT. Same-named
    functions in one file (`new` in two impls) share the largest size."""
    out = {}
    for rel, name, n, line in found:
        if n > LIMIT and n > out.get((rel, name), (0, 0))[0]:
            out[(rel, name)] = (n, line)
    return out


# --------------------------------------------------------------------------
# Allowlist
# --------------------------------------------------------------------------

HEADER = f"""\
# Functions longer than the limit ({LIMIT} code lines) on 2026-12-01, with
# the size each may not grow past. Written by scripts/function-size.py
# --update, which only lowers or removes lines. Never add a line or raise a
# number: split the function instead (CONTRIBUTING.md, "Code style").
# Format: <max code lines> <file> <fn name>, sorted by file.
"""


def parse_allowlist(text: str) -> dict:
    out = {}
    for ln in text.splitlines():
        ln = ln.strip()
        if not ln or ln.startswith("#"):
            continue
        size, rel, name = ln.split()
        out[(rel, name)] = int(size)
    return out


def write_allowlist(entries: dict) -> None:
    lines = [f"{size} {rel} {name}" for (rel, name), size in sorted(entries.items())]
    ALLOWLIST.write_text(HEADER + "\n".join(lines) + "\n", encoding="utf-8")


def match_moves(big: dict, allow: dict):
    """Pair giants that aren't listed at their file with listed entries whose
    file no longer has that function (it moved in a split). Returns
    {(path, name): listed key}."""
    gone = [k for k in allow if k not in big]
    moves = {}
    for key in sorted(big):
        if key in allow:
            continue
        for g in gone:
            if g[1] == key[1] and g not in moves.values():
                moves[key] = g
                break
    return moves


def check(found: list, allow: dict) -> list:
    """Problems: new giants and listed functions that grew."""
    big = giants(found)
    moves = match_moves(big, allow)
    problems = []
    for key, (n, line) in sorted(big.items()):
        listed = allow.get(key) or allow.get(moves.get(key))
        where = f"{key[0]}:{line} fn {key[1]}"
        if listed is None:
            problems.append(f"{where} has {n} code lines; the limit is {LIMIT}. Split it into smaller functions.")
        elif n > listed:
            problems.append(f"{where} grew to {n} code lines; the allowlist caps it at {listed}. "
                            "Split it instead of growing it.")
    return problems


def check_exemptions(exempt: list) -> list:
    """Problems with exemption markers: no real reason, or on a function
    that is under the limit anyway."""
    problems = []
    for rel, name, n, line, reason in sorted(exempt):
        where = f"{rel}:{line} fn {name}"
        if len(reason) < MIN_REASON:
            problems.append(f"{where} has a function-size exemption without a real reason. Say why it is "
                            "clearer whole (at least a short sentence).")
        elif n <= LIMIT:
            problems.append(f"{where} has a function-size exemption but only {n} code lines "
                            f"(limit {LIMIT}). Remove the marker.")
    return problems


def new_exemption_lines(base: str) -> list:
    """Exemption marker lines added in this checkout compared with `base`."""
    try:
        diff = subprocess.run(["git", "diff", "-U0", f"{base}", "--", "*.rs"], cwd=REPO,
                              capture_output=True, check=True).stdout.decode("utf-8", errors="replace")
    except (subprocess.CalledProcessError, FileNotFoundError):
        return []
    out, cur = [], ""
    for ln in diff.splitlines():
        if ln.startswith("+++ "):
            cur = ln[6:] if ln.startswith("+++ b/") else ln[4:]
        elif ln.startswith("+") and EXEMPT_RE.search(ln) and ln.lstrip("+").strip().startswith("//"):
            out.append(f"{cur}: {ln[1:].strip()}")
    return out


def shrunk(found: list, allow: dict) -> dict:
    """The allowlist with every line lowered to today's size, gone functions
    dropped and moved functions re-filed. Never adds or raises a line."""
    big = giants(found)
    moves = match_moves(big, allow)
    out = {}
    for key, (n, _) in big.items():
        listed = allow.get(key) or allow.get(moves.get(key))
        if listed is not None:
            out[key] = min(n, listed)
    return out


def git_show(base: str, rel: str):
    """`rel` as it is at `base`, or None if it isn't there."""
    try:
        return subprocess.run(
            ["git", "show", f"{base}:{rel}"], cwd=REPO,
            capture_output=True, check=True,
        ).stdout.decode("utf-8", errors="replace")
    except (subprocess.CalledProcessError, FileNotFoundError):
        return None


def check_against_base(allow: dict, old: dict) -> list:
    """Allowlist lines added or raised compared with the base's copy `old`."""
    # Lines that left their file may reappear once under another file
    # (a split moved the function); each old line covers one move.
    moved_from = [k for k in old if k not in allow]
    problems = []
    for key, size in sorted(allow.items()):
        before = old.get(key)
        if before is None:
            src = next((k for k in moved_from if k[1] == key[1]), None)
            if src is not None:
                moved_from.remove(src)
                before = old[src]
        if before is None:
            problems.append(f"allowlist line added: {size} {key[0]} {key[1]}. "
                            "New long functions must be split, not listed.")
        elif size > before:
            problems.append(f"allowlist line raised from {before} to {size}: {key[0]} {key[1]}.")
    return problems


def check_touched(allow: dict, old: dict, head_bodies, base_bodies) -> list:
    """Split when touched (Jason, 2026-12-02): a pull request that edits an
    allowlisted function must first split it in a PR of its own. So fail
    when a listed function's code differs from the base's but its allowlist
    line wasn't lowered, removed or moved (a split lowers it, via --update).
    `head_bodies(rel)` and `base_bodies(rel)` return fn_bodies() of that
    file now and at the base (None if the file isn't there)."""
    problems = []
    for key, size in sorted(allow.items()):
        rel, name = key
        if old.get(key) is None or size < old[key]:
            continue  # moved or shrunk: this is the split itself
        before, now = base_bodies(rel), head_bodies(rel)
        if before is None or now is None or before.get(name) == now.get(name):
            continue
        problems.append(
            f"{rel} fn {name} is on the function-size allowlist ({size} code lines) and this "
            "pull request edits it. Split when touched: first split it in its own small pull "
            "request (no behaviour change, old-vs-new check), then make your change on top "
            "(CONTRIBUTING.md, \"Code style\"). If this pull request IS the split, run "
            "scripts/function-size.py --update and commit the allowlist so its line drops.")
    return problems


def base_allowlist(base: str):
    """The allowlist as it is at `base`, or None (with a note) if it isn't there."""
    old_text = git_show(base, ALLOWLIST_REL)
    if old_text is None:
        print(f"note: no allowlist at {base}; skipping the checks against it")
        return None
    return parse_allowlist(old_text)


def touched_against_base(allow: dict, base: str) -> list:
    """check_touched() for this checkout against `base`."""
    old = base_allowlist(base)
    if old is None:
        return []
    cache = {}

    def bodies(rev, rel):
        if (rev, rel) not in cache:
            text = git_show(rev, rel) if rev else None
            if not rev and (REPO / rel).exists():
                text = (REPO / rel).read_text(encoding="utf-8", errors="replace")
            cache[(rev, rel)] = None if text is None else fn_bodies(text)
        return cache[(rev, rel)]

    return check_touched(allow, old, lambda rel: bodies(None, rel), lambda rel: bodies(base, rel))


# --------------------------------------------------------------------------


def self_test() -> int:
    src = '''
fn short() {
    let s = "fn fake() {";   // fn also_fake() {
    /* fn nope() { */
}

trait T { fn decl(&self); fn with_body(&self) { one(); } }

fn spans_string() {
    let s = "line one
line two";

    // a comment line
    x();
}

#[cfg(test)]
mod tests {
    fn helper() { a(); }
}

#[test]
fn a_test() { b(); }

fn generic<'a, T: Fn(u8) -> [u8; 2]>(x: &'a T) -> Vec<u8> where T: Copy {
    let c = '{';
    y();
}
'''
    got = {name: n for name, n, _ in measure_text(src)}
    assert got == {"short": 3, "with_body": 1, "spans_string": 5, "generic": 4}, got
    found = [("a.rs", "big", LIMIT + 10, 1), ("b.rs", "moved", LIMIT + 5, 1), ("a.rs", "new_one", LIMIT + 1, 9)]
    allow = {("a.rs", "big"): LIMIT + 20, ("c.rs", "moved"): LIMIT + 5, ("a.rs", "gone"): LIMIT + 3}
    probs = check(found, allow)
    assert len(probs) == 1 and "new_one" in probs[0], probs
    assert shrunk(found, allow) == {("a.rs", "big"): LIMIT + 10, ("b.rs", "moved"): LIMIT + 5}, shrunk(found, allow)
    grew = check([("a.rs", "big", LIMIT + 30, 1)], allow)
    assert len(grew) == 1 and "grew" in grew[0], grew
    # split when touched: a comment or indent change isn't an edit, code is
    before = fn_bodies("fn big() {\n    a();\n}\n")
    assert fn_bodies("fn big() {\n        a(); // why\n\n}\n") == before
    edited = fn_bodies("fn big() {\n    a();\n    b();\n}\n")
    files = {"base": {"a.rs": before}, "head": {"a.rs": edited}}
    listed = {("a.rs", "big"): LIMIT + 20}
    touched = check_touched(listed, listed, files["head"].get, files["base"].get)
    assert len(touched) == 1 and "Split when touched" in touched[0], touched
    lowered = {("a.rs", "big"): LIMIT + 10}
    assert check_touched(lowered, listed, files["head"].get, files["base"].get) == []
    assert check_touched(listed, listed, files["base"].get, files["base"].get) == []
    # exemptions: marker with reason above the fn (attributes between are fine)
    body = "    a();\n" * 3
    ex = {}
    got = measure_text("// function-size: allow - one big match, every arm is one line\n#[inline]\nfn d() {\n" + body + "}\n"
                       "// plain comment\nfn e() {\n" + body + "}\n"
                       "// function-size: allow\nfn f() {\n" + body + "}\n"
                       "// function-size: allow - ok reason here yes\n\nfn g() {\n" + body + "}\n", ex)
    assert [g[0] for g in got] == ["e", "g"], got
    assert sorted(k[0] for k in ex) == ["d", "f"], ex
    assert ex[("d", 3)][1].startswith("one big match"), ex
    probs = check_exemptions([("a.rs", "f", LIMIT + 5, 1, ""), ("a.rs", "d", 3, 1, "a real reason, long enough"),
                              ("a.rs", "ok", LIMIT + 5, 1, "a real reason, long enough")])
    assert len(probs) == 2 and any("without a real reason" in p for p in probs) and any("Remove the marker" in p for p in probs), probs
    print("function-size self-test: ok")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--check", action="store_true", help="fail on a new or grown long function")
    ap.add_argument("--base", metavar="REV", help="with --check: also fail on allowlist lines added or raised since REV")
    ap.add_argument("--touched", action="store_true",
                    help="with --base: fail when an allowlisted function was edited without being split "
                         "first (split when touched)")
    ap.add_argument("--urgent", action="store_true",
                    help="with --touched: warn instead of failing (an urgent fix; the split follows after)")
    ap.add_argument("--update", action="store_true", help="lower the allowlist to today's sizes")
    ap.add_argument("--write-allowlist", action="store_true",
                    help="list every long function as it is today (one-time setup; the maintainer's call)")
    ap.add_argument("--top", type=int, default=30, help="how many to list without --check (default 30)")
    ap.add_argument("--self-test", action="store_true", help="check the scanner on small samples")
    args = ap.parse_args()

    if args.self_test:
        return self_test()

    exempt = []
    found = scan(exempt=exempt)
    allow = parse_allowlist(ALLOWLIST.read_text(encoding="utf-8")) if ALLOWLIST.exists() else {}

    if args.write_allowlist:
        write_allowlist({k: n for k, (n, _) in giants(found).items()})
        print(f"wrote {ALLOWLIST_REL}")
        return 0

    if args.touched:
        if not args.base:
            ap.error("--touched needs --base REV")
        problems = touched_against_base(allow, args.base)
        kind = "warning" if args.urgent else "error"
        for p in problems:
            print(f"{kind}: {p}")
        if problems and args.urgent:
            print("note: marked as an urgent fix, so this passes. Split the function(s) above in a "
                  "follow-up pull request.")
        print(f"split when touched: {len(problems)} allowlisted function(s) edited without a split.")
        return 1 if problems and not args.urgent else 0

    if args.update:
        new = shrunk(found, allow)
        write_allowlist(new)
        dropped = len(allow) - len(new)
        lowered = sum(1 for k, v in new.items() if v < allow.get(k, v))
        print(f"{ALLOWLIST_REL}: {len(new)} lines, {dropped} removed, {lowered} lowered")
        return 0

    if args.check:
        problems = check(found, allow) + check_exemptions(exempt)
        if args.base:
            old = base_allowlist(args.base)
            problems += check_against_base(allow, old) if old is not None else []
        for p in problems:
            print(f"error: {p}")
        tighter = shrunk(found, allow)
        if tighter != allow:
            print(f"note: some listed functions shrank or moved. Run scripts/function-size.py --update "
                  f"and commit {ALLOWLIST_REL} so they can't grow back.")
        if exempt:
            fresh = new_exemption_lines(args.base) if args.base else []
            print(f"exemptions: {len(exempt)} function(s) carry a function-size exemption (reviewer sign-off needed for each):")
            for rel, name, n, line, reason in sorted(exempt):
                print(f"  {rel}:{line} fn {name} ({n} code lines): {reason}")
            for f in fresh:
                print(f"NEW exemption in this branch, a reviewer must approve it: {f}")
        print(f"function-size: {len(found)} functions, limit {LIMIT} code lines, "
              f"{len(allow)} allowlisted, {len(problems)} problems.")
        return 1 if problems else 0

    for rel, name, n, line, reason in sorted(exempt):
        print(f"{n:6} {rel}:{line} fn {name}  (exempt: {reason})")
    for rel, name, n, line in sorted(found, key=lambda f: -f[2])[: args.top]:
        mark = "" if n <= LIMIT else f"  (allowlist {allow.get((rel, name), 'none')})"
        print(f"{n:6} {rel}:{line} fn {name}{mark}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
