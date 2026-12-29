//! "Operandi couldn't start" error box on Windows (#1747, 2026-12-19).
//!
//! Windows release builds have no console, and the "Operandi crashed last
//! time" prompt only shows once a window opens. So a launch that died
//! before its first frame (a panic on the main thread, a crash in a
//! library, or eframe failing to make the window) closed with no word at
//! all: a tester saw "nothing happens". Now Windows shows a plain error
//! box with the reason and where the crash file and launch log are
//! (startup_log.rs).
//!
//! After the first frame nothing changes: the next launch's crash prompt
//! covers those crashes. macOS and Linux show nothing new (the system
//! crash report and a terminal already cover them); there the box
//! functions only record nothing.
// The box only opens on Windows; the text is built (and tested) everywhere.
#![cfg_attr(not(windows), allow(dead_code))]
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set after the first frame: from then on crashes go to the next
/// launch's prompt instead.
static STARTED: AtomicBool = AtomicBool::new(false);

/// Where the crash's details go in the prepared native-crash text.
const DETAIL_MARK: &str = "{detail}";

/// UTF-16 units the native-crash box text may use (the prepared text is
/// a few hundred; paths can be long).
const BOX_UNITS: usize = 4096;

/// The box text for a native crash, built at launch and split at
/// [`DETAIL_MARK`], so the crash itself asks for no memory.
struct Prepared {
    head: Vec<u16>,
    tail: Vec<u16>,
}

static PREPARED: OnceLock<Prepared> = OnceLock::new();

/// Only one box: another thread failing at the same moment shows none.
static SHOWN: AtomicBool = AtomicBool::new(false);

/// Call once a frame has been drawn (the window is up).
pub(crate) fn mark_started() {
    STARTED.store(true, Ordering::Relaxed);
}

fn before_first_frame() -> bool {
    !STARTED.load(Ordering::Relaxed)
}

/// The box's text: what went wrong and where to find the details.
/// `crash_dir` is named when a crash file was written there.
fn message(reason: &str, crash_dir: Option<&Path>, log_dir: Option<&Path>) -> String {
    let mut text = format!("Operandi couldn't start.\n\n{reason}\n\n");
    if let Some(dir) = crash_dir {
        text.push_str(&format!(
            "A crash report was saved in:\n{}\n\n",
            dir.display()
        ));
    }
    if let Some(dir) = log_dir {
        text.push_str(&format!("This launch's log is in:\n{}\n\n", dir.display()));
    }
    text.push_str(
        "Please attach them to a bug report at github.com/operandi3d/operandi/issues. \
         Starting \"Operandi.exe --console\" from Command Prompt shows more.",
    );
    text
}

/// At launch, once the crash and log folders are known: builds the text
/// a native crash before the first frame shows.
pub(crate) fn prepare(crash_dir: &Path) {
    let text = message(
        DETAIL_MARK,
        Some(crash_dir),
        crate::files::startup_log::folder(),
    );
    let Some((head, tail)) = text.split_once(DETAIL_MARK) else {
        return;
    };
    let _ = PREPARED.set(Prepared {
        head: head.encode_utf16().collect(),
        tail: tail.encode_utf16().collect(),
    });
}

/// From the panic hook, after the crash file is written: a panic on the
/// main thread before the first frame ends the launch, so say so. Panics
/// on other threads don't end the app and show nothing.
pub(crate) fn on_panic(reason: &str, crash_dir: &Path) {
    let on_main = std::thread::current().name() == Some("main");
    if !on_main || !before_first_frame() {
        return;
    }
    let text = message(reason, Some(crash_dir), crate::files::startup_log::folder());
    show(&text.encode_utf16().collect::<Vec<u16>>());
}

/// When `eframe::run_native` returns an error before any frame (no
/// graphics device, no window): there's no crash file, only the log.
pub(crate) fn on_failed_start(error: &dyn std::fmt::Display) {
    if !before_first_frame() {
        return;
    }
    let reason = format!(
        "The window or graphics couldn't be set up: {error}\n\
         Updating the graphics driver may help."
    );
    let text = message(&reason, None, crate::files::startup_log::folder());
    show(&text.encode_utf16().collect::<Vec<u16>>());
}

/// From native_crash.rs's handlers (the process is about to end): the
/// prepared text with `detail` (ASCII) in it, built in a fixed buffer.
/// Asks for no memory.
pub(crate) fn on_native_crash(detail: &[u8]) {
    if !before_first_frame() {
        return;
    }
    let Some(p) = PREPARED.get() else {
        return;
    };
    let mut buffer = [0u16; BOX_UNITS];
    let used = compose(&mut buffer, &p.head, detail, &p.tail);
    show(&buffer[..used]);
}

/// `head`, `detail` and `tail` into `out`, cut to leave room for the
/// closing zero. Returns the units used (without the zero).
fn compose(out: &mut [u16], head: &[u16], detail: &[u8], tail: &[u16]) -> usize {
    let room = out.len().saturating_sub(1);
    let mut at = 0;
    let parts = head
        .iter()
        .copied()
        .chain(detail.iter().map(|&b| u16::from(b)))
        .chain(tail.iter().copied());
    for unit in parts.take(room) {
        out[at] = unit;
        at += 1;
    }
    at
}

/// Shows `text` (UTF-16, no closing zero needed) in an error box once.
/// Only when the console is hidden: a terminal or a pipe (scripts, SSH,
/// CI) already gets the panic message, and a box there could wait for a
/// click nobody can give.
fn show(text: &[u16]) {
    use crate::files::windows_console::{Console, state};
    if !matches!(state(), Console::Hidden | Console::LogFile) {
        return;
    }
    if SHOWN.swap(true, Ordering::Relaxed) {
        return;
    }
    platform::message_box(text);
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
    };

    /// The box's title bar, with its closing zero.
    const TITLE: &[u16] = &[
        b'O' as u16,
        b'p' as u16,
        b'e' as u16,
        b'r' as u16,
        b'a' as u16,
        b'n' as u16,
        b'd' as u16,
        b'i' as u16,
        0,
    ];

    /// Room for the text and its closing zero, on the stack.
    const UNITS: usize = super::BOX_UNITS;

    pub(super) fn message_box(text: &[u16]) {
        let mut zeroed = [0u16; UNITS];
        let n = text.len().min(UNITS - 1);
        zeroed[..n].copy_from_slice(&text[..n]);
        // SAFETY: both strings end in a zero; no owner window (0) is
        // allowed. The call blocks until the user presses OK.
        unsafe {
            MessageBoxW(
                0,
                zeroed.as_ptr(),
                TITLE.as_ptr(),
                MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST,
            );
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub(super) fn message_box(_text: &[u16]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_says_what_failed_and_where_the_files_are() {
        let text = message(
            "it ran out of stack",
            Some(Path::new("C:/data/crashes")),
            Some(Path::new("C:/data/logs")),
        );
        assert!(text.starts_with("Operandi couldn't start.\n\nit ran out of stack"));
        assert!(text.contains("C:/data/crashes"));
        assert!(text.contains("C:/data/logs"));
        assert!(text.contains("--console"));
        // No crash file: the crash line is left out.
        let text = message("no adapter", None, Some(Path::new("C:/data/logs")));
        assert!(!text.contains("crash report"));
    }

    #[test]
    fn native_text_is_cut_to_the_buffer_not_overflowed() {
        let head: Vec<u16> = "head ".encode_utf16().collect();
        let tail: Vec<u16> = " tail".encode_utf16().collect();
        let mut out = [0u16; 32];
        let used = compose(&mut out, &head, b"in Operandi.exe+0x1a", &tail);
        assert_eq!(
            String::from_utf16(&out[..used]).unwrap(),
            "head in Operandi.exe+0x1a tail"
        );
        let mut small = [0u16; 8];
        let used = compose(&mut small, &head, b"detail", &tail);
        assert_eq!(used, 7, "one unit is left for the closing zero");
        assert_eq!(String::from_utf16(&small[..used]).unwrap(), "head de");
    }
}
