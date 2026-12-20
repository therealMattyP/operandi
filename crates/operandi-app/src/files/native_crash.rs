//! "Operandi stopped unexpectedly" on the next launch, for crashes outside
//! Rust on Windows (2026-12-13).
//!
//! A crash inside a C++ library or a graphics driver (Cycles, a GPU driver,
//! OpenImageDenoise...) is no Rust panic, so the panic hook never runs and
//! no crash file is written. On macOS the system's own crash report covers
//! it (bug_report.rs reads DiagnosticReports); on Windows nothing did: a
//! tester's two-card Cycles render closed the app with no "Report Crash"
//! afterwards (2026-12-13).
//!
//! [`arm`] installs a Windows unhandled-exception filter (and a handler for
//! C/C++ `abort`). When the program is about to die, it writes a ready-made
//! crash report into a file opened at launch, as the out-of-memory note
//! does (out_of_memory.rs): the text is built at launch and the details
//! (exception code, and the program file and offset it happened in) are
//! formatted on the stack, so nothing asks for memory from a heap that may
//! be broken. Windows' own error reporting still runs afterwards.
//!
//! Before the first frame it also shows the "Operandi couldn't start" box
//! (startup_failure.rs), since no window will be there to show a prompt.
//!
//! The next launch turns that note into an ordinary crash file in
//! `<data folder>/crashes`, so the existing "Operandi crashed last time"
//! prompt shows it.
// The writing helpers only run from the Windows handlers (and tests).
#![cfg_attr(not(windows), allow(dead_code))]
use crate::files::bug_report::{self, CrashRecord};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The file a crash writes into, next to the crash files. Not a crash
/// file's name, so the prompt ignores it until [`arm`] renames it.
const PENDING_NAME: &str = "native-crash.pending";

/// Where the crash details go in the prepared text.
const DETAIL_MARK: &str = "{detail}";

/// The prompt's first line starts with this (bug_report.rs shows the
/// message's first line).
pub(crate) const MESSAGE: &str = "Operandi stopped unexpectedly";

/// Room for the details line: a description, a code and a file name with
/// its offset. Longer names are cut.
const DETAIL_BYTES: usize = 512;

/// The prepared report, split at [`DETAIL_MARK`], and the open file.
struct Prepared {
    head: Vec<u8>,
    tail: Vec<u8>,
    file: File,
}

static PREPARED: OnceLock<Prepared> = OnceLock::new();

/// Only the first crash writes: another thread failing at the same moment
/// must not mix its bytes in.
static WRITTEN: AtomicBool = AtomicBool::new(false);

/// At launch, once: turns last run's note (if any) into a crash file the
/// crash prompt shows, then opens a fresh note file, prepares this run's
/// text and installs the handlers (Windows only; elsewhere it only reports
/// an old note). Returns the crash file made, if any.
pub(crate) fn arm(crash_dir: &Path) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(crash_dir);
    let pending = crash_dir.join(PENDING_NAME);
    let made = crate::files::out_of_memory::report_last_run(&pending, crash_dir);
    if prepare(&pending).is_some() {
        install();
    }
    made
}

/// Opens an empty note file and builds this run's text.
fn prepare(pending: &Path) -> Option<()> {
    let file = File::create(pending).ok()?;
    let text = bug_report::crash_file_text(&prepared_record());
    let (head, tail) = text.split_once(DETAIL_MARK)?;
    PREPARED
        .set(Prepared {
            head: head.as_bytes().to_vec(),
            tail: tail.as_bytes().to_vec(),
            file,
        })
        .ok()
}

/// The report a crash writes, with [`DETAIL_MARK`] for what happened.
fn prepared_record() -> CrashRecord {
    CrashRecord {
        time: "(see the file's date)".into(),
        version: bug_report::VERSION.into(),
        commit: bug_report::COMMIT.into(),
        os: bug_report::os_description().into(),
        gpu: "not known".into(),
        thread: "unknown".into(),
        location: "outside Operandi's own code (a library or driver)".into(),
        message: format!(
            "{MESSAGE}: {DETAIL_MARK}\n\
             This happened outside Operandi's own code, often in a graphics \
             driver or a renderer. Updating the graphics driver may help. \
             If it happened while rendering, say which Render Device \
             (Preferences > Rendering) was chosen."
        ),
        backtrace: "(none: the program stopped before one could be taken)".into(),
        log: Vec::new(),
    }
}

/// Writes the prepared report with `detail` in it. Asks for no memory.
fn note(detail: &[u8]) {
    let Some(p) = PREPARED.get() else {
        return;
    };
    if WRITTEN.swap(true, Ordering::Relaxed) {
        return;
    }
    let mut file = &p.file;
    let _ = file.write_all(&p.head);
    let _ = file.write_all(detail);
    let _ = file.write_all(&p.tail);
    let _ = file.flush();
}

/// A fixed-size line built on the stack: text past the end is cut.
struct Line {
    bytes: [u8; DETAIL_BYTES],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            bytes: [0; DETAIL_BYTES],
            len: 0,
        }
    }

    fn push(&mut self, text: &[u8]) {
        let room = DETAIL_BYTES - self.len;
        let n = text.len().min(room);
        self.bytes[self.len..self.len + n].copy_from_slice(&text[..n]);
        self.len += n;
    }

    /// `n` as `0x` and hexadecimal digits, without leading zeros.
    fn push_hex(&mut self, n: u64) {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut digits = [0u8; 16];
        let mut at = digits.len();
        let mut n = n;
        loop {
            at -= 1;
            digits[at] = DIGITS[(n & 0xf) as usize];
            n >>= 4;
            if n == 0 {
                break;
            }
        }
        self.push(b"0x");
        self.push(&digits[at..]);
    }

    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// Windows' exception code for running out of stack.
const STACK_OVERFLOW: u32 = 0xC000_00FD;

/// Plain words for the Windows exception codes a crash usually has.
fn describe(code: u32) -> &'static [u8] {
    match code {
        0xC000_0005 => b"it read or wrote memory it doesn't own (access violation)",
        0xC000_001D => b"the processor met an instruction it can't run",
        0xC000_0094 => b"a whole number was divided by zero",
        STACK_OVERFLOW => b"it ran out of stack (stack overflow)",
        0xC000_0374 => b"its memory bookkeeping was found damaged (heap corruption)",
        0xC000_0409 => b"a library stopped it on purpose after finding a fault",
        0xE06D_7363 => b"a C++ library hit an error nobody handled",
        _ => b"Windows stopped it",
    }
}

/// The details line: what happened, its code, and the program file
/// (name only, no folders: those can hold the user's name) with the
/// offset into it.
fn detail_line(code: u32, module: &[u8], offset: Option<u64>) -> Line {
    let mut line = Line::new();
    line.push(describe(code));
    line.push(b" (code ");
    line.push_hex(u64::from(code));
    line.push(b")");
    if !module.is_empty() {
        line.push(b" in ");
        line.push(module);
        if let Some(offset) = offset {
            line.push(b"+");
            line.push_hex(offset);
        }
    }
    line
}

/// The file name after the last `\` or `/`, as ASCII (anything else
/// becomes `?`), written into `out`. Returns the bytes used.
fn file_name_ascii(path: &[u16], out: &mut [u8]) -> usize {
    let start = path
        .iter()
        .rposition(|&c| c == u16::from(b'\\') || c == u16::from(b'/'))
        .map_or(0, |i| i + 1);
    let mut len = 0;
    for &c in &path[start..] {
        if len == out.len() {
            break;
        }
        out[len] = if c < 0x80 { c as u8 } else { b'?' };
        len += 1;
    }
    len
}

#[cfg(windows)]
fn install() {
    use windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter;
    // SAFETY: registers a plain function; it only reads the exception
    // record Windows passes and writes to a file opened at launch.
    unsafe {
        SetUnhandledExceptionFilter(Some(on_unhandled_exception));
    }
    // SAFETY: `signal` from the C runtime with a plain handler for
    // SIGABRT, which C/C++ `abort` (std::terminate) raises before ending.
    unsafe {
        signal(SIGABRT, on_abort as extern "C" fn(i32) as usize);
    }
}

#[cfg(not(windows))]
fn install() {}

/// SIGABRT in the Microsoft C runtime.
#[cfg(windows)]
const SIGABRT: i32 = 22;

/// What `abort` reports (no exception code).
#[cfg(windows)]
const ABORT_CODE: u32 = 3;

#[cfg(windows)]
unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
}

/// C/C++ `abort`, for example an exception nothing caught in a library.
#[cfg(windows)]
extern "C" fn on_abort(_signum: i32) {
    let mut line = Line::new();
    line.push(b"a library called abort (code ");
    line.push_hex(u64::from(ABORT_CODE));
    line.push(b")");
    note(line.as_bytes());
    crate::files::startup_failure::on_native_crash(line.as_bytes());
}

/// Windows calls this when an exception nobody handled is about to end the
/// program. It writes the note and lets Windows carry on as before.
#[cfg(windows)]
unsafe extern "system" fn on_unhandled_exception(
    info: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    /// Let Windows' own handling (error reporting, the exit) go on.
    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
    // SAFETY: Windows passes valid exception pointers for the call; both
    // are checked for null before reading.
    let record = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) };
    let Some(record) = record else {
        note(b"Windows stopped it (no details)");
        crate::files::startup_failure::on_native_crash(b"Windows stopped it (no details)");
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let code = record.ExceptionCode as u32;
    let address = record.ExceptionAddress as usize;
    let mut name = [0u8; 128];
    let (used, base) = module_at(address, &mut name);
    let offset = base.map(|b| address.wrapping_sub(b) as u64);
    let detail = detail_line(code, &name[..used], offset);
    note(detail.as_bytes());
    // A stack overflow leaves no stack for a box; its crash file is enough.
    if code != STACK_OVERFLOW {
        crate::files::startup_failure::on_native_crash(detail.as_bytes());
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// The program file (exe or DLL) holding `address`: its name as ASCII in
/// `out` (bytes used) and its base address. Asks for no memory.
#[cfg(windows)]
fn module_at(address: usize, out: &mut [u8]) -> (usize, Option<usize>) {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };
    /// Longest path GetModuleFileNameW fills here (MAX_PATH is 260).
    const PATH_UNITS: usize = 1024;
    let mut module: windows_sys::Win32::Foundation::HMODULE = 0;
    // SAFETY: FROM_ADDRESS reads `address` as an address, not a string;
    // UNCHANGED_REFCOUNT means nothing needs releasing. `module` is a
    // valid out pointer.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            address as *const u16,
            &mut module,
        )
    };
    if found == 0 || module == 0 {
        return (0, None);
    }
    let mut path = [0u16; PATH_UNITS];
    // SAFETY: `path` holds PATH_UNITS units and its length is passed.
    let units = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), PATH_UNITS as u32) };
    let units = (units as usize).min(PATH_UNITS);
    (file_name_ascii(&path[..units], out), Some(module as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn the_details_line_names_the_crash_and_the_file_without_folders() {
        let mut name = [0u8; 64];
        let used = file_name_ascii(
            &utf16(r"C:\Users\Zoë\Operandi\operandi_cycles.dll"),
            &mut name,
        );
        assert_eq!(&name[..used], b"operandi_cycles.dll");
        let line = detail_line(0xC000_0005, &name[..used], Some(0x1a2b));
        assert_eq!(
            std::str::from_utf8(line.as_bytes()).unwrap(),
            "it read or wrote memory it doesn't own (access violation) \
             (code 0xc0000005) in operandi_cycles.dll+0x1a2b"
        );
        // An unknown code and no file still read as a sentence.
        let line = detail_line(0x1234, b"", None);
        assert_eq!(
            std::str::from_utf8(line.as_bytes()).unwrap(),
            "Windows stopped it (code 0x1234)"
        );
    }

    #[test]
    fn long_names_are_cut_not_overflowed() {
        let mut name = [0u8; 4];
        assert_eq!(file_name_ascii(&utf16("nvcuda64.dll"), &mut name), 4);
        assert_eq!(&name, b"nvcu");
        let long = vec![b'x'; DETAIL_BYTES * 2];
        let line = detail_line(0xC000_0005, &long, Some(1));
        assert_eq!(line.as_bytes().len(), DETAIL_BYTES);
        // Non-ASCII letters become '?', so the file stays plain text.
        let mut name = [0u8; 16];
        let used = file_name_ascii(&utf16("é.dll"), &mut name);
        assert_eq!(&name[..used], b"?.dll");
    }

    /// Last run's note comes back as an ordinary crash file whose first
    /// line says Operandi stopped unexpectedly, with the details in it.
    #[test]
    fn last_runs_note_becomes_a_crash_file_the_prompt_reads() {
        let dir = std::env::temp_dir().join(format!("operandi-native-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = bug_report::crash_file_text(&prepared_record());
        let (head, tail) = text.split_once(DETAIL_MARK).unwrap();
        let detail = detail_line(0xC000_0005, b"nvcuda64.dll", Some(0x42));
        let mut note = head.as_bytes().to_vec();
        note.extend_from_slice(detail.as_bytes());
        note.extend_from_slice(tail.as_bytes());
        std::fs::write(dir.join(PENDING_NAME), note).unwrap();

        let made = arm(&dir).expect("a crash file");
        let record = bug_report::parse_crash_file(&std::fs::read_to_string(&made).unwrap())
            .expect("the prompt can read it");
        let first = record.message.lines().next().unwrap();
        assert!(first.starts_with(MESSAGE), "{first}");
        assert!(first.contains("nvcuda64.dll+0x42"), "{first}");
        // arm left an empty note for this run: no second crash file.
        assert!(
            crate::files::out_of_memory::report_last_run(&dir.join(PENDING_NAME), &dir).is_none()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
