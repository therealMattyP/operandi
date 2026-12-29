//! File > Load Audio to Timeline… and Remove Audio from Timeline (TA-02).
//! The rules are core's `anim/timeline_audio.rs`; playing it, and the
//! question about a missing file, are `anim/sound/`.
use crate::Operandi;
use crate::file_chooser::{Answer, Choose, Purpose, save_or_pick, split};
use crate::project_files::REFERENCES;
use operandi_core::anim::timeline_audio::{self, LOAD};
use operandi_core::{DocumentToken, command_line};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The open panel for a WAV, starting in `folder`.
pub(super) fn panel(folder: PathBuf) -> Answer {
    let panel = rfd::AsyncFileDialog::new()
        .set_title("Load Audio to Timeline")
        .set_directory(folder)
        .add_filter("WAV sound", &["wav", "WAV"]);
    save_or_pick(panel, None)
}

impl Operandi {
    /// Runs a typed or menu Load line; the other sound commands need no
    /// panel and run in core. Returns whether `name` was Load.
    pub(super) fn timeline_audio_canonical(&mut self, name: &str, words: &[String]) -> bool {
        if name != LOAD {
            return false;
        }
        let result = self.timeline_audio_command(words);
        self.show_audio_failure(result);
        true
    }

    fn timeline_audio_command(&mut self, words: &[String]) -> Result<(), String> {
        let args = command_line::json_args(LOAD, words)?;
        if let Some(path) = args.get("filename").and_then(Value::as_str) {
            return self.load_timeline_audio(Path::new(path));
        }
        if let Some(refusal) = self.mcp_refusal("command_run", &Value::Null) {
            return Err(refusal);
        }
        let folder = self.picker_folder(REFERENCES, split(&self.open_dialog_default()).0);
        let scene = self.editor.identities.document_token();
        if !self.choose(Choose::Sound { folder }, Purpose::TimelineAudio(scene)) {
            return Err("No file panel is available. Give the command filename:".into());
        }
        Ok(())
    }

    /// The panel's answer, for the scene that opened it.
    pub(super) fn timeline_audio_chosen(&mut self, scene: DocumentToken, path: &Path) {
        let result = if self.editor.identities.document_token() == scene {
            self.load_timeline_audio(path)
        } else {
            Err("The active scene changed while choosing a sound file".into())
        };
        self.show_audio_failure(result);
    }

    fn load_timeline_audio(&mut self, path: &Path) -> Result<(), String> {
        // Checked first, so a refused file isn't copied into the project.
        timeline_audio::check_wav(path)?;
        let path = self.adopt_file(REFERENCES, path);
        let filename = path.to_str().ok_or("The sound file's path isn't Unicode")?;
        let mut args = Map::new();
        args.insert("filename".into(), json!(filename));
        operandi_core::command_exec::run(&mut self.editor, LOAD, &args)?;
        // The same path can hold a new recording.
        self.anim_ui.sound.forget();
        let name = path.file_name().unwrap_or(path.as_os_str());
        self.status = format!("{} is on the timeline", name.to_string_lossy());
        Ok(())
    }

    fn show_audio_failure(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.last_failure = Some(error.clone());
            self.status = error;
        }
    }

    /// What to say about the open scene's missing sound file, if it is.
    pub(crate) fn missing_audio(&self) -> Option<String> {
        timeline_audio::missing_message(&self.editor.scene)
    }
}

#[cfg(test)]
#[path = "timeline_audio_ui_tests.rs"]
mod tests;
