//! Tells the user when the undo memory budget dropped old undo steps
//! (#1964): the history keeps at most its budget of scene copies, and a
//! big script or edit can push the oldest steps out. Without a word the
//! Undo list just gets shorter.
impl crate::Operandi {
    /// Start of every frame: a status line when steps were dropped since
    /// the last frame. Does nothing otherwise.
    pub(crate) fn note_dropped_undo_steps(&mut self) {
        let dropped = self.editor.history.memory_dropped;
        let new = dropped.saturating_sub(self.undo_dropped_seen);
        self.undo_dropped_seen = dropped;
        if new > 0 {
            self.status = dropped_text(new);
        }
    }
}

fn dropped_text(steps: usize) -> String {
    let what = if steps == 1 { "step was" } else { "steps were" };
    format!("{steps} older undo {what} dropped to stay within the undo memory limit")
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_notice_counts_the_steps() {
        assert_eq!(
            super::dropped_text(1),
            "1 older undo step was dropped to stay within the undo memory limit"
        );
        assert!(super::dropped_text(26).starts_with("26 older undo steps were"));
    }
}
