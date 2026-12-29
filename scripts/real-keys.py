#!/usr/bin/env python3
"""Real key presses in the real Operandi app (Jason, 2026-12-22).

The wiring sweep and the field sweep press everything inside a pretend app
with no window, so they never meet the Mac menu bar. Bug #1990 lived
there: the menu bar caught Cmd+D for Duplicate Hierarchy before the app's
own shortcut rules ran. This test launches the real app and presses real
keys in it.

For each case in scripts/real-keys-cases.json it:
  1. starts its own copy of Operandi with a throwaway data folder
     (OPERANDI_DEV_DATA) and its own MCP socket, so Jason's settings,
     scenes and any Operandi he left open are never touched;
  2. sets the scene up through the MCP bridge (or app command lines);
  3. presses keys with the Key Tester helper (tools/real-keys/), which sends
     them to that copy's process only, and refuses if anything else is in
     front;
  4. reads the result back through the bridge (scene_info) and quits.

Then the shortcut sweep (scripts/real-keys-sweep.json, written by
crates/operandi-app/src/input_devices/real_key_sweep_tests.rs) presses every
shortcut the Key Tester can type, in one copy of the app: a fresh scene with
a cube, the selection mode, Select All (and the Move tool where the list
says), the keys, then the command records the press left (scene_info's
recent_commands). Each must match the list, with source "key"; a record
from the Mac menu bar ("menu") is the #1990 kind of bug.

It skips the run when someone has used the Mac in the last --min-idle
seconds, and stops at once if they touch the keyboard or mouse during it.

  scripts/real-keys.py --binary target/debug/operandi-app \
      --tester ".../Operandi Key Tester.app" --out DIR

Exit codes: 0 all passed, 3 a case failed, 4 skipped or could not run
(the reason is in DIR/REPORT.md). Standard library only.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import time

PASSED, FAILED, SKIPPED = 0, 3, 4
# How long the app may take to open its bridge (a debug build is slow).
LAUNCH_TIMEOUT = 120
# How long a key press may take to show in the scene.
SETTLE_TIMEOUT = 5.0
POLL_EVERY = 0.2
# How long the Key Tester may take to write its answer.
ANSWER_TIMEOUT = 15
# How long the sweep waits to be sure a press ran nothing.
NOTHING_WAIT = 1.0
# The sweep's longest run; past it the rest is reported as not reached.
SWEEP_BUDGET = 40 * 60
MODE_LINES = {"V": "Vertices", "E": "Edges", "P": "Polygons", "I": "Items"}
# Update check off: no network and no Update Available prompt in front.
UPDATE_PREFS = {"version": 1, "channel": "Release", "check_on_launch": False,
                "install": False, "skipped": ""}


class Skip(Exception):
    """The run can't go on for a reason that isn't an app bug."""


class Bridge:
    """A JSON-RPC line connection to one copy's MCP socket."""

    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(30)
        self.sock.connect(str(path))
        self.reader = self.sock.makefile("r", encoding="utf-8")
        self.next_id = 0
        self.request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                                    "clientInfo": {"name": "real-keys", "version": "1"}})

    def request(self, method, params):
        self.next_id += 1
        line = json.dumps({"jsonrpc": "2.0", "id": self.next_id, "method": method,
                           "params": params})
        self.sock.sendall(line.encode() + b"\n")
        while True:
            reply = json.loads(self.reader.readline())
            if reply.get("id") == self.next_id:
                break
        if "error" in reply:
            raise RuntimeError(f"{method}: {reply['error'].get('message')}")
        return reply["result"]

    def call(self, tool, args=None):
        result = self.request("tools/call", {"name": tool, "arguments": args or {}})
        text = result["content"][0]["text"]
        if result.get("isError"):
            raise RuntimeError(f"{tool}: {text}")
        return result.get("structuredContent") or json.loads(text)

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


class Tester:
    """The Key Tester helper app, started with `open` so macOS treats it as
    its own app (its own permission to send keys)."""

    def __init__(self, app, scratch):
        self.app = app
        self.scratch = scratch

    def run(self, *args):
        out = self.scratch / "tester.json"
        if out.exists():
            out.unlink()
        # No `open -W`: the helper often quits before `open` can start
        # waiting on it, and `open` then fails ("Unable to block on
        # applications") although the answer was written (first nightly,
        # 2026-12-23). The answer file is what counts, so wait for it.
        subprocess.run(["open", "-n", str(self.app), "--args", *args, "--out", str(out)],
                       check=False, timeout=60)
        deadline = time.time() + ANSWER_TIMEOUT
        while time.time() < deadline:
            try:
                return json.loads(out.read_text())
            except (OSError, ValueError):
                time.sleep(POLL_EVERY)
        raise Skip("the Key Tester helper gave no answer")


def check_answer(answer):
    """Raise for a press the Key Tester refused."""
    if answer.get("error") in ("not_frontmost", "lost_front"):
        raise Skip("the test's Operandi couldn't stay in front "
                   "(screen locked, or another app took over), so no keys were sent")
    if answer.get("error") == "no_permission":
        raise Skip("Operandi Key Tester doesn't have permission to send keys")
    raise RuntimeError(f"Key Tester: {answer}")


def scene(bridge):
    return bridge.call("scene_info")


def check_expect(expect, before, now):
    """The first unmet expectation, as text, or None when all hold."""
    undo = now.get("undo", [])
    for key, want in expect.items():
        if key == "live_tool" and now.get("live_tool") != want:
            return f"active tool is {now.get('live_tool')!r}, expected {want!r}"
        if key == "last_undo" and (undo[-1] if undo else None) != want:
            return f"last undo step is {undo[-1] if undo else None!r}, expected {want!r}"
        if key == "no_undo" and want in undo[len(before.get("undo", [])):]:
            return f"{want!r} ran (new undo step)"
        if key == "items_added" and len(now["items"]) - len(before["items"]) != want:
            return f"{len(now['items']) - len(before['items'])} item(s) added, expected {want}"
        if key == "undo_delta" and len(undo) - len(before.get("undo", [])) != want:
            return f"undo history changed by {len(undo) - len(before.get('undo', []))}, expected {want}"
    return None


class Run:
    def __init__(self, args):
        self.args = args
        self.out = Path(args.out)
        self.scratch = self.out / "scratch"
        shutil.rmtree(self.scratch, ignore_errors=True)
        self.scratch.mkdir(parents=True)
        self.tester = Tester(args.tester, self.scratch)
        self.started = time.time()

    def guard_idle(self):
        """Stop if someone touched the Mac since the run started."""
        state = self.tester.run("check")
        if 0 <= state["idle"] < time.time() - self.started:
            raise Skip("someone started using the Mac, so the test stopped and closed its copy")
        return state

    def launch(self, name):
        data = self.scratch / name / "data"
        data.mkdir(parents=True)
        (data / "update-preferences.json").write_text(json.dumps(UPDATE_PREFS))
        sock = self.scratch / name / "mcp.sock"
        env = dict(os.environ, OPERANDI_DEV_DATA=str(data), OPERANDI_MCP="1", OPERANDI_TIPS="0",
                   OPERANDI_MCP_SOCKET=str(sock), OPERANDI_DEV_TITLE=f"Operandi key test: {name}")
        log = open(self.scratch / name / "app.log", "w")
        proc = subprocess.Popen([self.args.binary], env=env, stdout=log, stderr=subprocess.STDOUT,
                                start_new_session=True)
        deadline = time.time() + LAUNCH_TIMEOUT
        while time.time() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"the app quit at launch (code {proc.returncode})")
            if sock.exists():
                try:
                    return proc, Bridge(sock)
                except OSError:
                    pass
            time.sleep(0.5)
        proc.kill()
        raise RuntimeError("the app's MCP bridge never came up")

    def step(self, proc, bridge, step, state):
        if "mcp" in step:
            bridge.call(step["mcp"], step.get("args"))
        elif "line" in step:
            bridge.call("app_command", {"line": step["line"]})
        elif "keys" in step:
            self.guard_idle()
            state["before"] = scene(bridge)
            answer = self.tester.run("press", "--pid", str(proc.pid), *step["keys"])
            if not answer.get("ok"):
                check_answer(answer)
        elif "expect" in step:
            deadline = time.time() + SETTLE_TIMEOUT
            while True:
                if proc.poll() is not None:
                    return f"the app crashed (code {proc.returncode})"
                problem = check_expect(step["expect"], state.get("before", {}), scene(bridge))
                if problem is None or time.time() > deadline:
                    return problem
                time.sleep(POLL_EVERY)
        return None

    def case(self, case):
        name = case["name"]
        proc, bridge = self.launch(name)
        state = {}
        try:
            for number, step in enumerate(case["steps"], 1):
                problem = self.step(proc, bridge, step, state)
                if problem:
                    return f"step {number}: {problem}"
            return None
        finally:
            bridge.close()
            quit_app(proc)


class Sweep:
    """Every press in the sweep list, in one copy of the app (relaunched
    if a press leaves it unable to take bridge calls)."""

    def __init__(self, run):
        self.run = run
        self.proc = self.bridge = None
        self.launches = 0

    def ensure_app(self):
        if self.proc is None or self.proc.poll() is not None:
            self.close()
            self.launches += 1
            self.proc, self.bridge = self.run.launch(f"sweep-{self.launches}")

    def close(self):
        if self.bridge:
            self.bridge.close()
        if self.proc:
            quit_app(self.proc)
        self.proc = self.bridge = None

    def setup(self, press):
        info = scene(self.bridge)
        if info.get("live_tool"):
            self.bridge.call("app_command", {"line": "Drop"})
        self.bridge.call("scene_new", {"discard": True})
        self.bridge.call("primitive_add", {"shape": "cube"})
        self.bridge.call("app_command", {"line": MODE_LINES[press["mode"]]})
        self.bridge.call("app_command", {"line": "Select All"})
        if press["tool"]:
            self.bridge.call("app_command", {"line": "Move"})

    def records_since(self, since):
        return [r for r in scene(self.bridge).get("recent_commands", [])
                if r["time"] > since and r["source"] in ("key", "menu")]

    def press(self, press):
        """The problem with one press, or None."""
        self.ensure_app()
        try:
            self.setup(press)
            since = max((r["time"] for r in scene(self.bridge).get("recent_commands", [])),
                        default=-1.0)
        except RuntimeError as e:
            self.close()
            return f"setup failed ({e})"
        self.run.guard_idle()
        answer = self.run.tester.run("press", "--pid", str(self.proc.pid), press["keys"])
        if not answer.get("ok"):
            check_answer(answer)
        want = press["expect"]
        deadline = time.time() + (SETTLE_TIMEOUT if want else NOTHING_WAIT)
        while True:
            if self.proc.poll() is not None:
                return f"the app crashed (code {self.proc.returncode})"
            got = self.records_since(since)
            if len(got) >= len(want) and want or time.time() > deadline:
                break
            time.sleep(POLL_EVERY)
        menu = [r["line"] for r in got if r["source"] == "menu"]
        if menu:
            return f"the Mac menu bar ran {menu} instead of the shortcut (expected {want})"
        lines = [r["line"] for r in got]
        return None if lines == want else f"ran {lines}, expected {want}"


def sweep_name(press):
    return f"sweep {press['spec']} {press['mode']}{' with Move' if press['tool'] else ''}"


def run_sweep(run, presses, rows):
    """Add result rows: one per failed press, then one summary row (kept
    when the run stops part way)."""
    passed, started = 0, time.time()
    sweep = Sweep(run)
    try:
        for done, press in enumerate(presses):
            if time.time() - started > SWEEP_BUDGET:
                rows.append({"name": "sweep (time limit)", "keys": "",
                             "result": "fail",
                             "problem": f"stopped after {done} of {len(presses)} presses"})
                break
            problem = sweep.press(press)
            if problem:
                rows.append({"name": sweep_name(press), "keys": press["keys"],
                             "result": "fail", "problem": problem})
            else:
                passed += 1
    finally:
        sweep.close()
        rows.append({"name": "sweep", "keys": f"{len(presses)} presses",
                     "result": "pass", "problem": None,
                     "summary": f"{passed} of {len(presses)} presses ran what they should"})


def quit_app(proc):
    if proc.poll() is None:
        os.killpg(proc.pid, signal.SIGTERM)
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()


def report(out, results, note):
    failed = [r for r in results if r["result"] == "fail"]
    lines = ["# Real-key test " + time.strftime("%Y-%m-%d"), ""]
    if note:
        lines += [f"**Not finished:** {note}", ""]
    lines += [f"{len(results) - len(failed)} of {len(results)} case(s) passed.", "",
              "| Case | Keys | Result |", "|---|---|---|"]
    for r in results:
        detail = r.get("summary", "pass") if r["result"] == "pass" else f"**FAIL**: {r['problem']}"
        lines.append(f"| {r['name']} | {r['keys']} | {detail} |")
    lines += ["", "Cases: `scripts/real-keys-cases.json` and `scripts/real-keys-sweep.json`. App logs: `scratch/<case>/app.log`."]
    (out / "REPORT.md").write_text("\n".join(lines) + "\n")
    (out / "results.json").write_text(json.dumps({"note": note, "cases": results}, indent=1))


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--binary", required=True)
    p.add_argument("--tester", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--cases", default=str(Path(__file__).with_name("real-keys-cases.json")))
    p.add_argument("--min-idle", type=float, default=600,
                   help="skip when the Mac was used less than this many seconds ago")
    p.add_argument("--only", help="run only the case with this name")
    p.add_argument("--sweep", default=str(Path(__file__).with_name("real-keys-sweep.json")),
                   help="the shortcut sweep list ('' leaves the sweep out)")
    args = p.parse_args()
    run = Run(args)
    cases = json.loads(Path(args.cases).read_text())["cases"]
    if args.only:
        cases = [c for c in cases if c["name"] == args.only]
    results, note = [], None
    try:
        state = run.tester.run("check")
        if not state["allowed"]:
            raise Skip("Operandi Key Tester doesn't have permission to send keys "
                       "(run scripts/nightly-real-keys.sh --grant once)")
        if 0 <= state["idle"] < args.min_idle:
            raise Skip(f"the Mac was in use {state['idle']:.0f} s ago")
        for case in cases:
            keys = ", ".join(k for s in case["steps"] for k in s.get("keys", []))
            try:
                problem = run.case(case)
            except RuntimeError as e:
                problem = str(e)
            results.append({"name": case["name"], "keys": keys,
                            "result": "fail" if problem else "pass", "problem": problem})
        if args.sweep and not args.only:
            presses = json.loads(Path(args.sweep).read_text())["presses"]
            run_sweep(run, presses, results)
    except Skip as e:
        note = str(e)
    report(run.out, results, note)
    print((run.out / "REPORT.md").read_text())
    if note:
        return SKIPPED
    return FAILED if any(r["result"] == "fail" for r in results) else PASSED


if __name__ == "__main__":
    sys.exit(main())
