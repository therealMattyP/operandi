## What's new

- **AI connection:** a script sent while a kit or another script is busy no
  longer freezes Operandi for a minute. It waits until the other one is done,
  then runs.

## Build log

- #2781 (branch python-run-waits-turn). `python_run` waited for the running
  script inside `operandi_python::run_blocking`, on the thread that has to
  answer that script. The app now gives it the wait `app_command` has
  (`Wait::ScriptTurn`, `commands/mcp.rs` `mcp_script_turn`); scripts start in
  the order they came. A job in a kit's own process doesn't hold a
  `python_run` up, as before (`PythonConsole::thread_taken`).
- Tests: `a_python_run_sent_while_a_script_runs_waits_without_holding_up_the_app`,
  `python_run_is_refused_when_its_wait_is_over`.
