# Bug and crash reports

User-initiated only: Operandi never sends anything by itself and holds no
tokens. Every report is a GitHub issue form, pre-filled from the link, that
opens in the user's browser; they read and edit it there and decide whether
to submit. Code: `crates/operandi-app/src/files/bug_report.rs` (links, crash files,
prompt) and `log_ring.rs` (recent log lines). Reports go to the public code repository,
operandi3d/operandi (the one constant `REPORT_REPO_URL`).

That repository has three issue forms in `.github/ISSUE_TEMPLATE`:
`bug.yml` (label `bug`; fields `what`, `steps`, `expected`, `environment`),
`idea.yml` (label `enhancement`; fields `idea`, `why`, `environment`) and
`crash.yml` (labels `bug` and `crash`; fields `crash`, then an optional
`what`). Help > Report Bug opens the bug form
(`issues/new?template=bug.yml&title=…&<field id>=…`, values
percent-encoded, empty fields left out); its top links to the idea form, so
one menu item covers both. The crash prompt opens the crash form. Environment
and crash are text blocks, so they are filled with plain lines (no code
fences).

**Never prefill a field the user is asked to write in** (What happened and
the like): GitHub's form snaps a field filled from the link back to that
text after each edit (2026-12-06). Only the optional text blocks are
prefilled.

- **Help > Report Bug or Idea…** (`operandi.help.reportBug`; "Report Bug"
  until 2026-11-20, and until 2026-11-16 a button at the top right of the
  window): opens the bug form titled "Bug: " with What happened / Steps /
  Expected left empty and Environment filled in: version and git commit (`build.rs` stamps `OPERANDI_GIT_COMMIT`,
  `+dirty` with local changes), OS and version, GPU adapter and backend, and
  the last 30 log lines. If the browser can't be opened, the link goes on
  the clipboard.
- **Log lines:** `log_ring::log_line!` prints like `eprintln!` and keeps the
  line (200 kept in memory); status-bar messages are recorded each time they
  change.
- **Crash files:** a panic hook (in front of Rust's default one) writes
  `<data folder>/crashes/crash-<UTC time>-<pid>.txt`: time, version/commit,
  OS, GPU, thread, panic message and location, full backtrace, last 30 log
  lines. QA apps use their own data folder (`OPERANDI_DEV_DATA`).
- **Next launch:** "Operandi crashed last time. Report it?" with
  **Report** (opens the crash form titled "Crash: <message>" with
  everything in its Crash details field: the panic message, location and
  thread, the environment, Operandi's backtrace frames, the log and the
  crash file's name. Nothing is required, so the user only presses Submit;
  until 2026-12-19 it showed the crash file in Finder to drag in, and
  testers didn't),
  **Not now** (asks again next launch) and **Don't ask for this one**.
  Answers live in `crashes/state.json`. Links are cut to stay under 7,000
  characters by cutting the log, then the deepest backtrace lines, with a
  note saying lines were left out.
- **Native crashes (macOS):** crashes a panic hook can't see (for example in
  the Cycles C++ code) leave `operandi-app-<date>.ips` (older systems
  `.crash`) in `~/Library/Logs/DiagnosticReports`. Reports for this
  executable newer than the first time the app looked are offered through
  the same prompt. Report opens the crash form with the exception and
  signal, the reporting app's environment and the report's key lines
  (`mac_crash_report.rs`: exception, codes, termination reason, abort
  messages and the crashed thread's frames, from `.ips` JSON or old
  `.crash` text). A native report within two minutes after a panic file is
  the same crash (the abort after the panic) and isn't asked about twice.
- **Native crashes (Windows):** `native_crash.rs` writes a crash file
  ("Operandi stopped unexpectedly", the exception and the program file and
  offset it happened in) that the next launch offers like a panic.

Links and files open through `files/system_open.rs`: `open` on macOS,
`xdg-open` on Linux, and the shell's own open (`ShellExecuteW`) on Windows.
Until 2026-12-04 Windows used `cmd /C start`, which cut the link at its first
`&`, so the bug form opened empty. Provisional: Linux opening and the
Windows/Linux reveal commands (`explorer /select`, `xdg-open`) are untested; native crash reports are read on
macOS (DiagnosticReports) and Windows (native_crash.rs); Linux has only the
panic hook. The "+dirty" mark can lag until the next rebuild of operandi-app.

## Testing a crash (QA/dev builds only)

Packaged release builds (`OPERANDI_MILESTONE1_PACKAGE=1`) ignore these.

- `OPERANDI_TEST_PANIC=1`: panics after the first frame (crash file path).
- `OPERANDI_TEST_PANIC=abort`: aborts after the first frame (a native crash;
  macOS writes an `.ips` report).

## GUI checklist (QA app: Operandi report-bug)

Run the QA app's executable from Terminal with its own data folder, e.g.
`OPERANDI_DEV_DATA=/tmp/operandi-bugqa "<app>/Contents/MacOS/operandi-app"`
(add `OPERANDI_TEST_PANIC=1` in front for step 4).

1. Choose Help > Report Bug or Idea…: the browser opens the Bug report
   form on operandi3d/operandi, titled "Bug: ", with What
   happened, Steps and Expected empty and Environment filled in. Nothing is
   submitted until you press Submit.
2. The Environment field shows version 0.1.0 and this build's commit, your
   macOS version, the GPU (Metal · your adapter) and recent log lines
   (including status-bar messages from what you just did).
3. The form's "Suggest an idea" link at the top opens the Idea form.
4. Quit. Start with `OPERANDI_TEST_PANIC=1`: the app crashes after its first
   frame and Terminal prints "Operandi crash report written to …".
5. Start normally: "Operandi crashed last time. Report it?" appears. Report:
   the Crash report form opens titled "Crash: OPERANDI_TEST_PANIC…" with
   the panic, build, backtrace and log in Crash details and "What were you
   doing?" empty. No Finder window. Submit new issue works without typing
   anything (don't actually submit on the public repo; check the button is
   enabled).
6. Crash again; at the prompt choose Not now. Relaunch: it asks again.
   Choose Don't ask for this one. Relaunch: no prompt.
7. Native crash: start the app, then `kill -SEGV <pid>` (or run with
   `OPERANDI_TEST_PANIC=abort`). Wait for macOS to write the report (a few
   seconds; it appears in Console > Crash Reports), relaunch: the prompt
   names `operandi-app-….ips` and its exception; Report opens the Crash
   report form with the exception and the crashed thread's frames in Crash
   details.
8. (Gone with the button: Preferences > Display > Colors > Report Bug
   Icon no longer tints anything.)
