//! A log file for every launch on Windows (#1747, Jason 2026-12-19).
//!
//! Windows release builds hide the console (windows_console.rs), so when
//! Operandi died before its window opened, everything it printed went
//! nowhere and a tester saw "nothing happens". Now the hidden console's
//! output (stdout and stderr: `log_line!`, `eprintln!`, the panic message)
//! goes to a file in `<data folder>/logs`, one per launch, and the newest
//! [`KEEP`] are kept. The startup error box (startup_failure.rs) points
//! at the folder.
//!
//! Only when the console is hidden: `--console`, a terminal or a pipe keep
//! their output where it was. macOS and Linux keep stderr as before (macOS
//! Console.app and a terminal already show it). Output that C/C++
//! libraries write through the C runtime (Cycles) isn't caught; it shows
//! with `--console`.
use std::fs::File;
use std::path::{Path, PathBuf};

/// The folder in the data folder that holds the launch logs.
pub(crate) const LOG_FOLDER: &str = "logs";

/// Launch logs kept: this launch's and the few before it.
const KEEP: usize = 5;

const PREFIX: &str = "operandi-";
const SUFFIX: &str = ".log";

/// The folder chosen at launch, for the startup error box.
static FOLDER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Where this launch's log went, if one was made.
pub(crate) fn folder() -> Option<&'static Path> {
    FOLDER.get().map(PathBuf::as_path)
}

/// `operandi-<UTC date and time>-<process id>.log`: sorts oldest first,
/// and two launches in the same second still get files of their own.
fn file_name(secs: u64, pid: u32) -> String {
    // 2026-12-19T17:30:00Z -> 20261219-173000 (no colons: Windows names).
    let stamp: String = crate::files::bug_report::utc_timestamp(secs)
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let (date, time) = stamp.split_at(8.min(stamp.len()));
    format!("{PREFIX}{date}-{time}-{pid}{SUFFIX}")
}

fn is_log_name(name: &str) -> bool {
    name.starts_with(PREFIX) && name.ends_with(SUFFIX)
}

/// The launch logs in `dir` past the newest `keep`, oldest first. Names
/// sort by time, so no file dates are needed.
fn old_logs(dir: &Path, keep: usize) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_log_name(n))
        .collect();
    names.sort();
    let extra = names.len().saturating_sub(keep);
    names.truncate(extra);
    names.into_iter().map(|n| dir.join(n)).collect()
}

/// Makes this launch's log file in `<data_root>/logs` and removes the
/// oldest past [`KEEP`]. A log another running Operandi still has open
/// can't be removed on Windows; it goes on a later launch.
pub(crate) fn create(data_root: &Path) -> Option<File> {
    let dir = data_root.join(LOG_FOLDER);
    std::fs::create_dir_all(&dir).ok()?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file = File::create(dir.join(file_name(secs, std::process::id()))).ok()?;
    // This launch's file is the newest, so it is never among the old ones.
    for old in old_logs(&dir, KEEP) {
        let _ = std::fs::remove_file(old);
    }
    let _ = FOLDER.set(dir);
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_by_time_and_have_no_colons() {
        let a = file_name(1_766_165_400, 42);
        let b = file_name(1_766_165_401, 7);
        assert_eq!(a, "operandi-20251219-173000-42.log");
        assert!(a < b, "{a} before {b}");
        assert!(!a.contains(':'));
        assert!(is_log_name(&a));
        assert!(!is_log_name("crash-1.txt"));
    }

    #[test]
    fn keeps_the_newest_logs_and_leaves_other_files_alone() {
        let root = std::env::temp_dir().join(format!("operandi-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join(LOG_FOLDER);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..KEEP + 2 {
            std::fs::write(dir.join(file_name(1_000 + i as u64, 1)), "old").unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "mine").unwrap();

        let file = create(&root).expect("a log file");
        drop(file);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert!(names.contains(&"notes.txt".to_owned()));
        let logs: Vec<&String> = names.iter().filter(|n| is_log_name(n)).collect();
        assert_eq!(logs.len(), KEEP, "{names:?}");
        // The oldest went; the newest old one stayed.
        assert!(!names.contains(&file_name(1_000, 1)));
        assert!(names.contains(&file_name(1_000 + KEEP as u64 + 1, 1)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
