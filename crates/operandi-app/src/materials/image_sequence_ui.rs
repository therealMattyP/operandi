//! Image sequences in the app (spec image-sequences-2026-12-24, IMS; the
//! rules are in operandi-core's `image_sequence.rs`): Load Sequence…, the
//! settings rows, and their command lines.
//!
//! The settings belong to the image, not to a layer (IMS-08), so the same
//! rows show under an Image Map's Image and under the Images list, where a
//! Backdrop's or camera's sequence is reached too.
use crate::*;
use operandi_core::image_sequence::{EndBehavior, FrameHold, ImageSequence, SequenceSettings};
use operandi_core::shader_tree::{ClipEdit, ShaderTreeEdit};

/// Load a sequence / change its settings (Operandi's own names: the
/// reference name map in this repo has none for them).
pub(crate) const ADD: &str = "operandi.clip.addSequence";
pub(crate) const SET: &str = "operandi.clip.sequence";

/// Marks a sequence settings drag's undo step (`undo_fold`), apart from
/// other panels' drags.
const FOLD_TAG: u64 = 0x5F71_0000_0000_0000;
/// How far one point of dragging moves FPS Multiplier.
const SPEED_STEP: f64 = 0.01;

/// The command line that turns `old` into `new`: only what differs.
fn settings_line(image: &str, old: &SequenceSettings, new: &SequenceSettings) -> String {
    let mut line = format!("{SET} image:{{{image}}}");
    if new.first_frame != old.first_frame {
        line += &format!(" first:{}", new.first_frame);
    }
    if new.last_frame != old.last_frame {
        line += &format!(" last:{}", new.last_frame);
    }
    if new.fps_multiplier != old.fps_multiplier {
        line += &format!(" speed:{}", new.fps_multiplier);
    }
    if new.start_frame != old.start_frame {
        line += &format!(" start:{}", new.start_frame);
    }
    if new.end_behavior != old.end_behavior {
        line += &format!(" end:{}", new.end_behavior.label());
    }
    if new.frame_hold != old.frame_hold {
        line += &format!(" hold:{}", new.frame_hold.label());
    }
    line
}

/// One `key:value` argument of the settings command, put into `s`.
fn read_setting(s: &mut SequenceSettings, key: &str, value: &str) -> operandi_core::Result<()> {
    let whole = || {
        value
            .parse::<i64>()
            .map_err(|_| format!("{key} takes a whole number, not {value}"))
    };
    match key.to_ascii_lowercase().as_str() {
        "first" => s.first_frame = whole()?,
        "last" => s.last_frame = whole()?,
        "start" => s.start_frame = whole()?,
        "speed" => {
            s.fps_multiplier = value
                .parse()
                .map_err(|_| format!("speed takes a number, not {value}"))?;
        }
        "end" => {
            s.end_behavior = EndBehavior::ALL
                .into_iter()
                .find(|e| e.label().eq_ignore_ascii_case(value))
                .ok_or("end takes hold, repeat or mirror")?;
        }
        "hold" => {
            s.frame_hold = FrameHold::ALL
                .into_iter()
                .find(|h| h.label().eq_ignore_ascii_case(value))
                .ok_or("hold takes on or off")?;
        }
        _ => return Err(format!("{SET} has no argument {key}")),
    }
    Ok(())
}

impl Operandi {
    /// Load Sequence…: pick one file of the set (IMS-01).
    pub(crate) fn choose_image_sequence(&mut self) {
        let purpose = crate::file_chooser::Purpose::ClipSequence;
        let folder = std::path::PathBuf::new();
        if !self.choose(crate::file_chooser::Choose::Image { folder }, purpose) {
            self.status = "No file panel is available to choose a picture".into();
        }
    }

    /// The file picked for Load Sequence… (UIC-164: it runs its command).
    pub(crate) fn image_sequence_chosen(&mut self, picked: &std::path::Path) {
        self.execute(&format!("{ADD} filename:{{{}}}", picked.display()));
    }

    /// `operandi.clip.addSequence` and `operandi.clip.sequence`; `args`
    /// are the words after the name.
    pub(crate) fn image_sequence_command(&mut self, name: &str, args: &[String], usage: String) {
        let done = if name.eq_ignore_ascii_case(ADD) {
            match args {
                [file] => {
                    let file = match file.split_once(':') {
                        Some((key, path)) if key.eq_ignore_ascii_case("filename") => path,
                        _ => file,
                    };
                    self.load_image_sequence(std::path::Path::new(file))
                }
                _ => Err(usage),
            }
        } else {
            self.set_image_sequence(args, usage)
        };
        if let Err(why) = done {
            self.status = why;
        }
    }

    /// Adds the sequence the picked file belongs to and picks it in the
    /// Images list (IMS-05).
    fn load_image_sequence(&mut self, picked: &std::path::Path) -> operandi_core::Result<()> {
        let sequence = ImageSequence::load(picked)?;
        let (_, (width, height)) = crate::backdrop_ui::decode(picked)?;
        let count = sequence.file_count();
        let s = sequence.settings;
        let edit = ClipEdit::AddSequence {
            path: picked.to_string_lossy().into_owned(),
            sequence: Box::new(sequence),
            width,
            height,
        };
        if self.run_ok(Command::ShaderTree(ShaderTreeEdit::Clip(edit)))
            && let Some(image) = self.editor.scene.images.last()
        {
            self.images_panel.picked = Some(image.id);
            self.status = format!(
                "Loaded image sequence {}: {count} file{}, frames {} to {}",
                image.name,
                if count == 1 { "" } else { "s" },
                s.first_frame,
                s.last_frame
            );
        }
        Ok(())
    }

    fn set_image_sequence(&mut self, args: &[String], usage: String) -> operandi_core::Result<()> {
        let mut words = Vec::new();
        for arg in args {
            words.push(arg.split_once(':').ok_or_else(|| usage.clone())?);
        }
        let wanted = words
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("image"))
            .map(|(_, v)| *v)
            .ok_or(usage)?;
        let image = self
            .editor
            .scene
            .images
            .iter()
            .find(|i| i.name == wanted)
            .ok_or_else(|| format!("No scene image named {wanted}"))?;
        let mut settings = image
            .sequence
            .as_ref()
            .ok_or_else(|| format!("{wanted} is not an image sequence"))?
            .settings;
        let old = settings;
        let image = image.id;
        for (key, value) in words {
            if !key.eq_ignore_ascii_case("image") {
                read_setting(&mut settings, key, value)?;
            }
        }
        if settings != old {
            self.run(Command::ShaderTree(ShaderTreeEdit::Clip(
                ClipEdit::SetSequence { image, settings },
            )));
        }
        Ok(())
    }

    /// The settings of image `image` when it is a sequence, in the order of
    /// IMS-09; nothing for a single picture.
    pub(crate) fn image_sequence_rows(&mut self, ui: &mut Ui, image: Option<u64>) {
        let Some((name, sequence)) = image
            .and_then(|id| self.editor.scene.image(id))
            .and_then(|i| Some((i.name.clone(), i.sequence.clone()?)))
        else {
            return;
        };
        let old = sequence.settings;
        let mut new = old;
        // UIC-301: the rows open their command's guide page.
        let rows = ui.scope(|ui| settings_rows(ui, &mut new));
        self.help_region(rows.response.rect.intersect(ui.clip_rect()), SET);
        let frame = operandi_core::animation::frames(
            self.editor.scene.time.rate,
            self.editor.scene.time.current,
        );
        let showing = match sequence.file_name_at(frame) {
            _ if sequence.file_count() == 0 => {
                "No files found. Put them back, then Reload the image.".to_owned()
            }
            Some(file) => format!("Showing {file}"),
            None => "Nothing shows: this frame's file is missing".to_owned(),
        };
        crate::form::rows::note(ui, &showing);
        // A field drag is one undo step: every change while the button is
        // held folds into the step the press started.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if new != old {
            let before = self.editor.history.undo_fold;
            if ui.input(|i| i.pointer.primary_down()) {
                self.editor.history.undo_fold = Some(FOLD_TAG ^ self.fold_serial);
            }
            // UIC-164: the rows run their command.
            self.execute(&settings_line(&name, &old, &new));
            self.editor.history.undo_fold = before;
        }
    }
}

fn frame_row(ui: &mut Ui, label: &str, value: &mut i64, tip: &str) {
    ui.horizontal(|ui| {
        crate::option_row::label(ui, label);
        crate::option_row::fill(ui, |ui| {
            ui.add(crate::numeric_tab::DragValue::new(value).speed(1.))
                .on_hover_text(tip);
        });
    });
}

fn settings_rows(ui: &mut Ui, s: &mut SequenceSettings) {
    frame_row(
        ui,
        "First Frame",
        &mut s.first_frame,
        "The number of the first file to show",
    );
    frame_row(
        ui,
        "Last Frame",
        &mut s.last_frame,
        "The number of the last file to show",
    );
    ui.horizontal(|ui| {
        crate::option_row::label(ui, "FPS Multiplier");
        crate::option_row::fill(ui, |ui| {
            ui.add(crate::numeric_tab::DragValue::new(&mut s.fps_multiplier).speed(SPEED_STEP))
                .on_hover_text(
                    "How many files pass per scene frame: 0.5 shows each file for \
                     two frames, 2 shows every second file",
                );
        });
    });
    frame_row(
        ui,
        "Start Frame",
        &mut s.start_frame,
        "How many frames later the sequence starts, counted after FPS Multiplier. \
         Until then the first file shows",
    );
    crate::option_row::choice(
        ui,
        "image-sequence-end",
        "End Behavior",
        &mut s.end_behavior,
        &EndBehavior::ALL.map(|e| (e, e.label())),
    )
    .response
    .on_hover_text(
        "After the last file: Hold keeps it, Repeat starts over, Mirror plays \
         backwards and forwards",
    );
    crate::option_row::choice(
        ui,
        "image-sequence-hold",
        "Frame Hold Type",
        &mut s.frame_hold,
        &FrameHold::ALL.map(|h| (h, h.label())),
    )
    .response
    .on_hover_text(
        "When a numbered file is missing: On keeps showing the one before it, \
         Off shows nothing",
    );
}

#[cfg(test)]
#[path = "image_sequence_ui_tests.rs"]
mod tests;
