//! "Operandi ran out of memory" on the next launch (huge-scene guardrails
//! G5, 2026-12-06).
//!
//! When the system refuses the app more memory, Rust stops the program
//! on the spot: no panic, so no crash file and no message. On Windows the
//! window simply vanishes (a tester's 47-million-triangle import closed at
//! 70% on a 32 GB PC, 2026-12-06; the event log said "abort").
//!
//! [`Watched`] wraps the app's memory allocator. When a request fails it
//! writes a ready-made crash report into a file opened at launch, before
//! Rust stops the program. Nothing on that path asks for memory: the text
//! is built at launch, the file is already open, and the request's size
//! is written from a buffer on the stack.
//!
//! The next launch ([`arm`]) turns that file into an ordinary crash file
//! in `<data folder>/crashes`, so the existing "Operandi crashed last
//! time" prompt (bug_report.rs) shows it with the Report Bug path. A clean
//! quit ([`disarm`]) empties it, since a failed request the app survived
//! (a reader that asks first, `try_reserve`) is not a crash.
use crate::files::bug_report::{self, CrashRecord};
use std::alloc::{GlobalAlloc, Layout};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The file a failed request writes into, next to the crash files. Not a
/// crash file's name, so the prompt ignores it until [`arm`] renames it.
const PENDING_NAME: &str = "out-of-memory.pending";

/// Where the request's size goes in the prepared text.
const SIZE_MARK: &str = "{size}";

/// The prompt's first line (bug_report.rs shows the message's first line).
pub(crate) const MESSAGE: &str = "Operandi ran out of memory";

/// The prepared report, split at [`SIZE_MARK`], and the open file.
struct Prepared {
    head: Vec<u8>,
    tail: Vec<u8>,
    file: File,
}

static PREPARED: OnceLock<Prepared> = OnceLock::new();

/// Only the first failure writes: Rust stops right after it, and another
/// thread failing at the same moment must not mix its bytes in.
static WRITTEN: AtomicBool = AtomicBool::new(false);

/// The app's allocator with the out-of-memory note in front.
pub(crate) struct Watched<A>(pub A);

// SAFETY: every call goes straight to the wrapped allocator with the same
// arguments and returns its answer unchanged; the wrapper only looks at
// whether the answer is null.
unsafe impl<A: GlobalAlloc> GlobalAlloc for Watched<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's guarantees for `layout` pass through.
        let p = unsafe { self.0.alloc(layout) };
        if p.is_null() {
            note(layout.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as `alloc`.
        let p = unsafe { self.0.alloc_zeroed(layout) };
        if p.is_null() {
            note(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's guarantees for `ptr` and `layout` pass through.
        unsafe { self.0.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: as `dealloc`.
        let p = unsafe { self.0.realloc(ptr, layout, new_size) };
        if p.is_null() {
            note(new_size);
        }
        p
    }
}

/// Writes the prepared report with `size` in it. Asks for no memory.
fn note(size: usize) {
    let Some(p) = PREPARED.get() else {
        return;
    };
    if WRITTEN.swap(true, Ordering::Relaxed) {
        return;
    }
    let mut digits = [0u8; 20];
    let mut file = &p.file;
    let _ = file.write_all(&p.head);
    let _ = file.write_all(decimal(size, &mut digits));
    let _ = file.write_all(&p.tail);
    let _ = file.flush();
}

/// `n` in decimal, written into `buffer` (20 digits hold any u64).
fn decimal(mut n: usize, buffer: &mut [u8; 20]) -> &[u8] {
    let mut at = buffer.len();
    loop {
        at -= 1;
        buffer[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            return &buffer[at..];
        }
    }
}

/// At launch, once: turns last run's note (if any) into a crash file the
/// crash prompt shows, then opens a fresh note file and prepares the text
/// for this run. Returns the crash file made, if any.
pub(crate) fn arm(crash_dir: &Path) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(crash_dir);
    let pending = crash_dir.join(PENDING_NAME);
    let made = report_last_run(&pending, crash_dir);
    let file = File::create(&pending).ok()?;
    let text = bug_report::crash_file_text(&prepared_record());
    let (head, tail) = text.split_once(SIZE_MARK)?;
    let _ = PREPARED.set(Prepared {
        head: head.as_bytes().to_vec(),
        tail: tail.as_bytes().to_vec(),
        file,
    });
    made
}

/// At a clean quit: empties the note, so a request that failed and was
/// handled doesn't show as a crash next time.
pub(crate) fn disarm() {
    if let Some(p) = PREPARED.get() {
        let _ = p.file.set_len(0);
    }
}

/// Last run's note as a crash file, timed by when the note was written
/// (also used for native_crash.rs's note).
pub(crate) fn report_last_run(pending: &Path, crash_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(pending).ok()?;
    let mut record = bug_report::parse_crash_file(&text)?;
    let secs = std::fs::metadata(pending)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    record.time = bug_report::utc_timestamp(secs);
    bug_report::write_crash_file(crash_dir, &record, secs).ok()
}

/// The report a failed request writes, with [`SIZE_MARK`] for its size.
fn prepared_record() -> CrashRecord {
    CrashRecord {
        time: "(see the file's date)".into(),
        version: bug_report::VERSION.into(),
        commit: bug_report::COMMIT.into(),
        os: bug_report::os_description().into(),
        gpu: "not known".into(),
        thread: "unknown".into(),
        location: "memory allocator".into(),
        message: format!(
            "{MESSAGE}: the computer refused a request for {SIZE_MARK} bytes \
             more and Operandi had to stop.\n\
             Closing other programs, or opening a smaller scene or fewer \
             items at once, may help. On Windows a bigger page file \
             (Settings > System > About > Advanced system settings) lets \
             the computer lend Operandi more."
        ),
        backtrace: "(none: the program stopped before one could be taken)".into(),
        log: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_written_without_asking_for_memory() {
        let mut b = [0u8; 20];
        assert_eq!(decimal(0, &mut b), b"0");
        assert_eq!(decimal(1_073_741_824, &mut b), b"1073741824");
        assert_eq!(
            decimal(usize::MAX, &mut b),
            usize::MAX.to_string().as_bytes()
        );
    }

    /// A note from last run comes back as an ordinary crash file whose
    /// first line says the app ran out of memory; a fresh note file waits
    /// for this run. (The note itself is written as `note` writes it: the
    /// prepared head, the size, the tail.)
    #[test]
    fn last_runs_note_becomes_a_crash_file_the_prompt_reads() {
        let dir = std::env::temp_dir().join(format!("operandi-oom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = bug_report::crash_file_text(&prepared_record());
        let (head, tail) = text.split_once(SIZE_MARK).unwrap();
        let mut b = [0u8; 20];
        let mut note = head.as_bytes().to_vec();
        note.extend_from_slice(decimal(123_456, &mut b));
        note.extend_from_slice(tail.as_bytes());
        std::fs::write(dir.join(PENDING_NAME), note).unwrap();

        let made = report_last_run(&dir.join(PENDING_NAME), &dir).expect("a crash file");
        let name = made.file_name().unwrap().to_str().unwrap();
        assert!(
            name.starts_with("crash-") && name.ends_with(".txt"),
            "{name}"
        );
        let record = bug_report::parse_crash_file(&std::fs::read_to_string(&made).unwrap())
            .expect("the prompt can read it");
        let first = record.message.lines().next().unwrap();
        assert!(first.starts_with(MESSAGE), "{first}");
        assert!(first.contains("123456 bytes"), "{first}");
        assert!(record.time.ends_with('Z'), "{}", record.time);

        // An empty note (a clean quit) makes no crash file.
        std::fs::write(dir.join(PENDING_NAME), "").unwrap();
        assert!(report_last_run(&dir.join(PENDING_NAME), &dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The wrapper hands requests to the allocator it wraps unchanged.
    #[test]
    fn the_wrapper_passes_requests_through() {
        let a = Watched(std::alloc::System);
        let layout = Layout::from_size_align(64, 8).unwrap();
        // SAFETY: a non-zero layout, freed with the same layout.
        unsafe {
            let p = a.alloc_zeroed(layout);
            assert!(!p.is_null());
            assert_eq!(*p.add(63), 0);
            let p = a.realloc(p, layout, 128);
            assert!(!p.is_null());
            a.dealloc(p, Layout::from_size_align(128, 8).unwrap());
        }
    }

    /// A request far bigger than any computer's memory (64 TB).
    const TOO_BIG: usize = 1 << 46;

    /// The whole path, in a child process through the app's real
    /// allocator: arm, a request the system refuses, Rust stops the
    /// program; the next launch finds the note.
    #[test]
    fn running_out_of_memory_leaves_a_note_the_next_launch_reports() {
        let dir = std::env::temp_dir().join(format!("operandi-oom-child-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "files::out_of_memory::tests::child_runs_out_of_memory",
                "--ignored",
                "--nocapture",
            ])
            .env("OPERANDI_OOM_CHILD_DIR", &dir)
            .output()
            .unwrap();
        assert!(!status.status.success(), "the child should have stopped");
        let made = report_last_run(&dir.join(PENDING_NAME), &dir).expect("a note");
        let record =
            bug_report::parse_crash_file(&std::fs::read_to_string(&made).unwrap()).unwrap();
        assert!(
            record.message.contains(&format!("{TOO_BIG} bytes")),
            "{}",
            record.message
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The child of the test above.
    #[test]
    #[ignore = "run by running_out_of_memory_leaves_a_note_the_next_launch_reports"]
    fn child_runs_out_of_memory() {
        let Some(dir) = std::env::var_os("OPERANDI_OOM_CHILD_DIR") else {
            return;
        };
        arm(std::path::Path::new(&dir));
        let layout = Layout::from_size_align(TOO_BIG, 8).unwrap();
        // SAFETY: a non-zero layout; the program stops before any use.
        let p = unsafe { std::alloc::alloc(layout) };
        if p.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
    }
}
