//! What a failed Save or Open tells, and whom. A person gets a dialog; a
//! script, macro or the MCP bridge gets the line's error, because nobody is
//! there to close a dialog and an open one stops the lines after it (#2788).
use crate::*;
use std::path::Path;

/// `message` as a script or the status line shows it.
fn one_line(message: &str) -> String {
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Operandi {
    /// Tells why a Save or Open failed: a dialog as well as the status line,
    /// or the running line's error when no person runs it.
    pub(crate) fn report_file_error(&mut self, title: &str, message: String) {
        if self.a_person_runs_this() {
            self.show_file_notice(title, message);
        } else {
            self.last_failure = Some(one_line(&message));
        }
    }

    /// The dialog itself, for what isn't the running line's outcome (a
    /// recovery copy that couldn't be written).
    pub(crate) fn show_file_notice(&mut self, title: &str, message: String) {
        self.file_error = Some(Box::new((title.into(), message)));
    }

    /// Whether what opening a scene has to tell goes in the status line, as
    /// `message` then does. A person gets a dialog instead.
    pub(crate) fn told_in_status(&mut self, message: &str) -> bool {
        if self.a_person_runs_this() {
            return false;
        }
        self.status = format!("{}. {}", self.status, one_line(message));
        true
    }

    /// Open deals with a path that has nothing at it before it looks at the
    /// kind of file, so every kind fails the same way. A scene still open in
    /// a tab is shown, though its file is gone.
    pub(crate) fn refuse_missing_file(&mut self, path: &Path) -> bool {
        let Err(e) = std::fs::metadata(path) else {
            return false;
        };
        if self.switch_to_open_file(path) {
            return true;
        }
        self.status = format!("Open {}: {e}", path.display());
        self.report_file_error("Open", format!("Couldn't open {}.\n\n{e}", path.display()));
        true
    }
}
