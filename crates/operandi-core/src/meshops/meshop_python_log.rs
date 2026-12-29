//! The run log of each Python Mesh Op (meshop_python.rs): what its runs
//! printed and how they failed, kept for the session so the script
//! editor in Properties can list them, point at an error's line and be
//! cleared. pyMop's editor (MIT, see NOTICE) keeps a log like it.
//!
//! The stack runtime (mesh_stack.rs) records each Python op that really
//! ran when it keeps an evaluation, so the log fills whether or not
//! Properties shows the op; ops reused from the cache add nothing. The
//! same line again (a played animation printing the same thing each
//! frame) only counts up its last entry. Nothing here is saved or undone.
use crate::mesh_stack::OpStatus;
use std::collections::{HashMap, VecDeque};

/// Entries one op keeps; older ones drop off the front.
pub const MAX_ENTRIES: usize = 200;
/// What a failed run printed before it stopped follows this in its error
/// (meshop_python.rs writes it, the log splits it off again).
pub const PRINTED_BEFORE: &str = "\n\nPrinted before it stopped:\n";
/// The prefix of a Printed note (meshop_python.rs).
const PRINTED: &str = "Printed: ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
    Printed,
    Error,
}

/// One logged thing a run printed or failed with.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    /// The op's run that made it, counted from 1 this session.
    pub run: u64,
    pub kind: LogKind,
    pub text: String,
    /// The script line an error points at (see [`error_line`]).
    pub line: Option<u32>,
    /// How many more runs in a row logged the same text.
    pub repeats: u32,
}

/// One op's log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptLog {
    entries: VecDeque<LogEntry>,
    /// Runs logged so far, including ones that printed nothing.
    pub runs: u64,
}

impl ScriptLog {
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = &LogEntry> + ExactSizeIterator {
        self.entries.iter()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// The newest error's line, while the newest run failed.
    pub fn last_error_line(&self) -> Option<u32> {
        let last = self.entries.back()?;
        (last.kind == LogKind::Error && last.run == self.runs)
            .then_some(last.line)
            .flatten()
    }
    /// Logs one run that ended with `status`. A run that logs the same
    /// as the run just before it counts that run's entries up instead.
    pub fn record(&mut self, status: &OpStatus) {
        self.runs += 1;
        let mut new: Vec<(LogKind, &str, Option<u32>)> = Vec::new();
        match status {
            OpStatus::Noted(notes) => {
                for text in notes.iter().filter_map(|n| n.text.strip_prefix(PRINTED)) {
                    new.push((LogKind::Printed, text, None));
                }
            }
            OpStatus::Failed(reason) => {
                let (error, printed) = match reason.split_once(PRINTED_BEFORE) {
                    Some((error, printed)) => (error, Some(printed)),
                    None => (reason.as_str(), None),
                };
                if let Some(printed) = printed {
                    new.push((LogKind::Printed, printed, None));
                }
                new.push((LogKind::Error, error.trim_end(), error_line(error)));
            }
            OpStatus::Ok | OpStatus::Off => {}
        }
        if new.is_empty() {
            return;
        }
        // The previous run's entries: the newest ones sharing its number.
        let previous = self.runs - 1;
        let tail = self
            .entries
            .iter()
            .rev()
            .take_while(|e| e.run + u64::from(e.repeats) == previous && previous > 0)
            .collect::<Vec<_>>();
        let first_run = tail.last().map(|e| e.run);
        let same = tail.len() == new.len()
            && tail.iter().all(|e| Some(e.run) == first_run)
            && tail
                .iter()
                .rev()
                .zip(&new)
                .all(|(e, (kind, text, _))| e.kind == *kind && e.text == *text);
        if same {
            let n = self.entries.len();
            for e in self.entries.range_mut(n - new.len()..) {
                e.repeats += 1;
            }
            return;
        }
        for (kind, text, line) in new {
            if self.entries.len() == MAX_ENTRIES {
                self.entries.pop_front();
            }
            self.entries.push_back(LogEntry {
                run: self.runs,
                kind,
                text: text.to_owned(),
                line,
                repeats: 0,
            });
        }
    }
}

/// The script line an error names: the deepest frame of the script in a
/// traceback (`File "<python mesh op>", line 7`), else a check refusal's
/// `line 3: ...`. `None` when it names none.
pub fn error_line(error: &str) -> Option<u32> {
    let frame = error
        .lines()
        .rev()
        .filter(|l| l.trim_start().starts_with("File \"<"))
        .filter_map(|l| l.split(", line ").nth(1))
        .find_map(leading_number);
    frame.or_else(|| {
        error
            .lines()
            .filter_map(|l| l.trim_start().strip_prefix("line "))
            .find_map(leading_number)
    })
}

fn leading_number(text: &str) -> Option<u32> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|&n| n > 0)
}

/// Every Python op's log, by (item, op).
#[derive(Clone, Debug, Default)]
pub(crate) struct Logs(HashMap<(u64, u64), ScriptLog>);

impl Logs {
    pub(crate) fn record(&mut self, item: u64, op: u64, status: &OpStatus) {
        self.0.entry((item, op)).or_default().record(status);
    }
    pub(crate) fn get(&self, item: u64, op: u64) -> Option<&ScriptLog> {
        self.0.get(&(item, op))
    }
    pub(crate) fn clear(&mut self, item: u64, op: u64) {
        if let Some(log) = self.0.get_mut(&(item, op)) {
            log.entries.clear();
        }
    }
    pub(crate) fn retain(&mut self, live: impl Fn(u64) -> bool) {
        self.0.retain(|(item, _), _| live(*item));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meshop_types::OpNote;

    fn printed(text: &str) -> OpStatus {
        OpStatus::Noted(vec![OpNote {
            item: 0,
            text: format!("Printed: {text}"),
            problem: false,
        }])
    }

    #[test]
    fn an_error_names_the_deepest_script_frame_or_the_refused_line() {
        let tb = "Traceback (most recent call last):\n  File \"<python mesh op>\", line 9, in run\n    \
                  helper()\n  File \"<python mesh op>\", line 4, in helper\n    1 / 0\n\
                  ZeroDivisionError: division by zero";
        assert_eq!(error_line(tb), Some(4));
        assert_eq!(
            error_line("line 3: imports of os aren't available\n"),
            Some(3)
        );
        assert_eq!(error_line("the script ran too long and was stopped"), None);
        assert_eq!(error_line("polygon 2 names point 9"), None);
    }

    #[test]
    fn the_log_keeps_prints_and_errors_and_counts_repeats() {
        let mut log = ScriptLog::default();
        log.record(&printed("hello"));
        log.record(&printed("hello"));
        log.record(&OpStatus::Ok);
        log.record(&printed("hello"));
        let entries: Vec<_> = log.entries().cloned().collect();
        assert_eq!(
            entries.len(),
            2,
            "a quiet run in between starts a new entry"
        );
        assert_eq!((entries[0].run, entries[0].repeats), (1, 1));
        assert_eq!((entries[1].run, entries[1].repeats), (4, 0));
        assert_eq!(log.last_error_line(), None);

        let failed = format!(
            "  File \"<python mesh op>\", line 2, in run\nNameError: x{PRINTED_BEFORE}before"
        );
        log.record(&OpStatus::Failed(failed));
        let last: Vec<_> = log.entries().rev().take(2).cloned().collect();
        assert_eq!(last[0].kind, LogKind::Error);
        assert_eq!(last[0].line, Some(2));
        assert!(!last[0].text.contains("before"));
        assert_eq!(
            (last[1].kind, last[1].text.as_str()),
            (LogKind::Printed, "before")
        );
        assert_eq!(log.last_error_line(), Some(2));
        log.record(&OpStatus::Ok);
        assert_eq!(
            log.last_error_line(),
            None,
            "a later good run clears the mark"
        );
    }

    #[test]
    fn the_log_is_capped_and_clears() {
        let mut logs = Logs::default();
        for n in 0..MAX_ENTRIES + 5 {
            logs.record(1, 2, &printed(&n.to_string()));
        }
        let log = logs.get(1, 2).unwrap();
        assert_eq!(log.entries().len(), MAX_ENTRIES);
        assert_eq!(log.entries().next().unwrap().text, "5");
        logs.clear(1, 2);
        assert!(logs.get(1, 2).unwrap().is_empty());
        assert_eq!(
            logs.get(1, 2).unwrap().runs,
            MAX_ENTRIES as u64 + 5,
            "the count goes on"
        );
        logs.retain(|item| item != 1);
        assert!(logs.get(1, 2).is_none());
    }
}
