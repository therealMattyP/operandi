//! The black console (terminal) window on Windows.
//!
//! Windows release builds are "GUI subsystem" programs (`windows_subsystem`
//! at the top of main.rs), so no console window opens beside Operandi.
//! The lines it used to show (GPU adapters, graphics memory, warnings) are
//! kept by `log_ring` and shown in Window > Diagnostics; crash files and
//! Help > Report Bug read the same lines, so nothing is lost.
//!
//! A console comes back when it's wanted:
//! - `Operandi.exe --console` shows one: the terminal it was started from,
//!   or a new console window when started from a shortcut.
//! - The command-line modes (`--check-bundled-python` and friends) print
//!   into the terminal that started them.
//! - Output already redirected (a pipe or file, as build scripts do) keeps
//!   working untouched.
//!
//! While the console is hidden, its output goes to a log file per launch
//! instead (`log_to_file`, startup_log.rs), so a launch that dies before
//! the window opens still leaves its last words (#1747).
//!
//! Debug builds keep the console as before, and macOS/Linux have none to
//! hide; there `prepare` and `log_to_file` do nothing.

/// The switch that asks for a console window.
pub(crate) const CONSOLE_ARG: &str = "--console";

/// Command-line modes that print results and exit; they write into the
/// terminal that started them without needing `--console`.
const PRINTING_MODES: &[&str] = &[
    "--check-bundled-python",
    "--check-bundled-usd",
    "--mcp-list",
    "--render-matcap",
    "--rerender-thumbnails",
    "--write-starter-meshes",
];

/// What happened to the console at launch (shown in Diagnostics).
// Only a Windows release build reaches the other states.
#[cfg_attr(
    not(all(target_os = "windows", not(debug_assertions))),
    allow(dead_code)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Console {
    /// Not a Windows GUI-subsystem build: stdout/stderr work as usual.
    Normal,
    /// Hidden; the log is in Window > Diagnostics.
    Hidden,
    /// Hidden, and its output goes to a log file (`log_to_file`).
    LogFile,
    /// Output was already going to a pipe or file; left alone.
    Redirected,
    /// Printing into the terminal Operandi was started from.
    Terminal,
    /// A console window of its own (`--console` from a shortcut).
    OwnWindow,
}

impl Console {
    /// One line for the Diagnostics window.
    pub(crate) fn describe(self) -> &'static str {
        match self {
            Console::Normal => "Console: standard output (this build has no hidden console)",
            Console::Hidden => "Console: hidden (start Operandi with --console to show it)",
            Console::LogFile => {
                "Console: hidden, written to the logs folder in Operandi's data folder \
                 (start Operandi with --console to show it)"
            }
            Console::Redirected => {
                "Console: output redirected by the program that started Operandi"
            }
            Console::Terminal => "Console: printing to the terminal that started Operandi",
            Console::OwnWindow => "Console: shown in its own window (--console)",
        }
    }
}

static STATE: std::sync::OnceLock<Console> = std::sync::OnceLock::new();

/// Set once the hidden console's output goes to a log file.
static LOGGING: std::sync::OnceLock<()> = std::sync::OnceLock::new();

/// The console state chosen at launch.
pub(crate) fn state() -> Console {
    match STATE.get().copied().unwrap_or(Console::Normal) {
        Console::Hidden if LOGGING.get().is_some() => Console::LogFile,
        state => state,
    }
}

/// Call once the data folder is known: a hidden console's output goes to
/// this launch's log file in `<data_root>/logs` from here on.
pub(crate) fn log_to_file(data_root: &std::path::Path) {
    if state() != Console::Hidden {
        return;
    }
    let Some(file) = crate::files::startup_log::create(data_root) else {
        return;
    };
    if platform::send_output_to(file) {
        let _ = LOGGING.set(());
    }
}

/// What the launch arguments ask for: (wants a console, may open its own
/// window). Pure, so it's tested on every platform.
fn wanted(args: &[String]) -> (bool, bool) {
    let asked = args.iter().any(|a| a == CONSOLE_ARG);
    let printing = args
        .first()
        .is_some_and(|first| PRINTING_MODES.contains(&first.as_str()));
    (asked || printing, asked)
}

/// Call first thing in `main`: brings a console back when the arguments
/// ask for one (see the module comment).
pub(crate) fn prepare(args: &[String]) {
    let (want, may_open) = wanted(args);
    let state = platform::prepare(want, may_open);
    let _ = STATE.set(state);
}

#[cfg(not(all(target_os = "windows", not(debug_assertions))))]
mod platform {
    pub(super) fn prepare(_want: bool, _may_open: bool) -> super::Console {
        super::Console::Normal
    }

    // Never reached: `state()` is only Hidden on Windows release builds.
    pub(super) fn send_output_to(_file: std::fs::File) -> bool {
        false
    }
}

#[cfg(all(target_os = "windows", not(debug_assertions)))]
mod platform {
    use super::Console;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AllocConsole, AttachConsole, GetConsoleWindow, GetStdHandle,
        STD_ERROR_HANDLE, STD_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DeleteMenu, GetSystemMenu, MF_BYCOMMAND, SC_CLOSE,
    };

    fn usable(handle: HANDLE) -> bool {
        handle != 0 && handle != INVALID_HANDLE_VALUE
    }

    fn std_handle(which: STD_HANDLE) -> HANDLE {
        // SAFETY: GetStdHandle only reads the process's handle table.
        unsafe { GetStdHandle(which) }
    }

    pub(super) fn prepare(want: bool, may_open: bool) -> Console {
        // A pipe or file from the parent (build scripts, CI): it already
        // works; attaching a console would only steal it.
        if usable(std_handle(STD_OUTPUT_HANDLE)) || usable(std_handle(STD_ERROR_HANDLE)) {
            return Console::Redirected;
        }
        if !want {
            return Console::Hidden;
        }
        // SAFETY: plain Win32 calls with constant arguments; a failure is
        // reported by the return value and leaves the process as it was.
        let state = if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 {
            Console::Terminal
        } else if may_open && unsafe { AllocConsole() } != 0 {
            keep_close_button_from_quitting();
            Console::OwnWindow
        } else {
            return Console::Hidden;
        };
        point_std_handles_at_the_console();
        state
    }

    /// Closing a console window ends every program attached to it, which
    /// would quit Operandi without asking to save. A console Operandi
    /// opened for itself therefore has no close button; it goes away when
    /// Operandi quits.
    fn keep_close_button_from_quitting() {
        // SAFETY: GetConsoleWindow returns this process's console window or
        // null; GetSystemMenu/DeleteMenu accept any window handle and fail
        // harmlessly on a bad one.
        unsafe {
            let window = GetConsoleWindow();
            if window != 0 {
                let menu = GetSystemMenu(window, 0);
                if menu != 0 {
                    DeleteMenu(menu, SC_CLOSE, MF_BYCOMMAND);
                }
            }
        }
    }

    /// Points the empty standard output and error handles at `file`.
    /// Rust's `print!`/`eprintln!` look the handle up on every write, so
    /// everything printed from here on lands in the file.
    pub(super) fn send_output_to(file: std::fs::File) -> bool {
        use std::os::windows::io::IntoRawHandle;
        // Kept open for the life of the process, as a console's would be.
        let handle = file.into_raw_handle() as HANDLE;
        let mut any = false;
        for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            if !usable(std_handle(which)) {
                // SAFETY: `handle` is a valid file handle that is never
                // closed, so it outlives every later write.
                any |= unsafe { SetStdHandle(which, handle) } != 0;
            }
        }
        any
    }

    /// A GUI-subsystem program's standard handles stay empty after it
    /// attaches a console, so Rust's `eprintln!` would still go nowhere.
    /// Opening `CONOUT$` gives a handle to the console's screen.
    fn point_std_handles_at_the_console() {
        use std::os::windows::io::IntoRawHandle;
        let Ok(screen) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("CONOUT$")
        else {
            return;
        };
        // Kept open for the life of the process, as a real console's are.
        let handle = screen.into_raw_handle() as HANDLE;
        for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            if !usable(std_handle(which)) {
                // SAFETY: `handle` is a valid console handle that is never
                // closed, so it outlives every later write.
                unsafe { SetStdHandle(which, handle) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn console_switch_and_printing_modes_ask_for_a_console() {
        assert_eq!(wanted(&words(&[])), (false, false));
        assert_eq!(wanted(&words(&["scene.opscene"])), (false, false));
        assert_eq!(wanted(&words(&["--console"])), (true, true));
        assert_eq!(
            wanted(&words(&["scene.opscene", "--console"])),
            (true, true)
        );
        // Printing modes write into the terminal that started them but
        // never open a window of their own.
        assert_eq!(wanted(&words(&["--check-bundled-python"])), (true, false));
        // Only as the first word, like main() reads them.
        assert_eq!(
            wanted(&words(&["scene.opscene", "--render-matcap"])),
            (false, false)
        );
    }

    #[test]
    fn every_state_has_a_diagnostics_line() {
        for state in [
            Console::Normal,
            Console::Hidden,
            Console::LogFile,
            Console::Redirected,
            Console::Terminal,
            Console::OwnWindow,
        ] {
            assert!(state.describe().starts_with("Console: "));
        }
    }
}
