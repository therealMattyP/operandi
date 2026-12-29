//! What the timeline shows of its sound: the waveform behind the ruler
//! (TA-20..23), the Sound part of the time settings, and the question
//! about a missing file (TA-10).
use crate::command_handlers::Commands;
use crate::unavailable::{self, Gate};
use crate::*;
use operandi_core::anim::timeline_audio::{LOAD, NO_SOUND, REMOVE, SETTINGS, missing_message};
use operandi_core::animation;
use operandi_core::command_registry::{self as table, Area};
use operandi_core::time_tick::Tick;

const WAVEFORM: &str = "operandi.anim.waveform";
const WAVEFORM_ARGS: &[table::Arg] = &[table::opt(
    "show",
    table::ArgType::Choice(&["toggle", "true", "false"]),
    table::Unit::None,
    None,
)];
/// How strongly the waveform shows behind the ruler's ticks.
const WAVEFORM_STRENGTH: f32 = 0.45;
/// The thinnest the waveform gets, so silence still shows the clip's length.
const THINNEST: f32 = 1.;
const START_FIELD_WIDTH: f32 = 64.;

/// The sound's state on screen; none of it is saved with the scene.
#[derive(Default)]
pub(crate) struct SoundUi {
    /// TA-20: the timeline's settings switched the waveform off.
    pub(crate) hide_waveform: bool,
    /// Start Time while it is typed.
    start_text: Option<String>,
    /// The question about the open scene's missing file.
    pub(crate) missing: Option<form::Dialog>,
}

pub(crate) fn register(r: &mut Commands) {
    r.add_host_command(
        table::script(
            WAVEFORM,
            Area::View,
            "Shows or hides the sound's waveform in the timeline (TA-20).",
        )
        .args(WAVEFORM_ARGS)
        .operandi()
        .ui(),
        |a, c| {
            let ui = &mut a.anim_ui.sound.ui;
            ui.hide_waveform = match c.rest.trim() {
                "show:true" => false,
                "show:false" => true,
                _ => !ui.hide_waveform,
            }
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
}

/// The frames a strip of the timeline shows, and where.
#[derive(Clone, Copy)]
pub(crate) struct Strip {
    pub band: Rect,
    /// The frames at the band's left and right end.
    pub frames: (f64, f64),
}

impl Operandi {
    /// The clip's waveform over exactly its stretch of the strip (TA-21),
    /// one column a point.
    pub(crate) fn paint_waveform(&self, painter: &egui::Painter, strip: Strip) {
        let state = &self.anim_ui.sound;
        let Some(sound) = state.sound().filter(|_| !state.ui.hide_waveform) else {
            return;
        };
        let scene = &self.editor.scene;
        let start = scene.animation.audio.start.seconds();
        let seconds = |frame: f64| frame / scene.time.rate.as_f64() - start;
        let (from, to) = (seconds(strip.frames.0), seconds(strip.frames.1));
        let band = strip.band;
        let per_second = band.width() as f64 / (to - from).max(1e-9);
        let x = |place: f64| band.left() + ((place - from) * per_second) as f32;
        let (left, right) = (x(0.).max(band.left()), x(sound.seconds()).min(band.right()));
        let middle = band.center().y;
        let half = band.height() / 2. - 1.;
        let color = theme::cyan().gamma_multiply(WAVEFORM_STRENGTH);
        let mut columns = egui::Mesh::default();
        let mut at = left;
        while at < right {
            let next = (at + 1.).min(right);
            let place = |x: f32| from + (x - band.left()) as f64 / per_second;
            if let Some((low, high)) = sound.peak(place(at), place(next)) {
                let top = (middle - high.clamp(-1., 1.) * half).min(middle - THINNEST / 2.);
                let bottom = (middle - low.clamp(-1., 1.) * half).max(middle + THINNEST / 2.);
                let column = Rect::from_min_max(pos2(at, top), pos2(next, bottom));
                columns.add_colored_rect(column, color);
            }
            at = next;
        }
        painter.add(columns);
    }

    /// The Sound part of the time settings; changes apply live (UIC-182).
    pub(crate) fn sound_settings(&mut self, ui: &mut Ui) {
        let audio = self.editor.scene.animation.audio.clone();
        let mut lines: Vec<String> = Vec::new();
        ui.separator();
        let name = audio.clip.as_ref().map(|clip| {
            let path = std::path::Path::new(clip.expected());
            let name = path.file_name().unwrap_or(path.as_os_str());
            let name = name.to_string_lossy().into_owned();
            match clip.found() {
                Some(_) => name,
                None => format!("{name} (missing)"),
            }
        });
        egui::Grid::new("sound-settings")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Sound");
                ui.horizontal(|ui| {
                    if ui
                        .button("Load…")
                        .on_hover_text("Load Audio to Timeline: a WAV file")
                        .clicked()
                    {
                        lines.push(LOAD.into());
                    }
                    let why = unavailable::unless(name.is_some(), NO_SOUND);
                    if ui
                        .gated(why, egui::Button::new("Remove"))
                        .on_hover_text("Remove Audio from Timeline: the file itself stays")
                        .clicked()
                    {
                        lines.push(REMOVE.into());
                    }
                });
                ui.end_row();
                ui.label("Sound File");
                ui.add(egui::Label::new(name.as_deref().unwrap_or("None")).truncate());
                ui.end_row();
                ui.label("Start Time");
                lines.extend(self.sound_start_field(ui, audio.start));
                ui.end_row();
            });
        let shown = !self.anim_ui.sound.ui.hide_waveform;
        for (label, tip, value, line) in [
            (
                "Scrub",
                "Hear the sound while you drag the time slider",
                audio.scrub,
                format!("{SETTINGS} scrub:"),
            ),
            (
                "Mute",
                "Silence the sound",
                audio.mute,
                format!("{SETTINGS} mute:"),
            ),
            (
                "Waveform",
                "Draw the sound behind the timeline's ruler",
                shown,
                format!("{WAVEFORM} show:"),
            ),
        ] {
            let mut on = value;
            if ui.checkbox(&mut on, label).on_hover_text(tip).changed() {
                lines.push(format!("{line}{on}"));
            }
        }
        for line in lines {
            self.execute(&line);
        }
    }

    /// Start Time in the timeline's own time format (TA-04). Returns the
    /// line a typed value runs.
    fn sound_start_field(&mut self, ui: &mut Ui, start: Tick) -> Option<String> {
        let rate = self.editor.scene.time.rate;
        let display = self.editor.scene.animation.settings.display;
        let shown = animation::time_text(display, rate, start);
        let typed = &mut self.anim_ui.sound.ui.start_text;
        let mut text = typed.clone().unwrap_or_else(|| shown.clone());
        let field = crate::controls::field_edit::singleline(&mut text);
        let r = ui.add(field.desired_width(START_FIELD_WIDTH));
        self.text_editors.insert(r.id);
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.has_focus() {
            *typed = Some(text.clone());
        }
        let done = r.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape));
        if r.lost_focus() {
            *typed = None;
        }
        r.on_hover_text("When the sound begins; it may lie between two frames");
        // The text is rounded: leaving it alone keeps the exact time.
        if !done || text.trim() == shown {
            return None;
        }
        match animation::parse_time(display, rate, &text) {
            Ok(t) => Some(format!("{SETTINGS} start:{}", animation::frames(rate, t))),
            Err(e) => {
                self.status = e;
                None
            }
        }
    }

    /// TA-10: when the open scene's sound file is missing, says which and
    /// offers to choose another.
    pub(crate) fn report_missing_audio(&mut self) {
        let missing =
            missing_message(&self.editor.scene).filter(|message| !self.told_in_status(message));
        self.anim_ui.sound.ui.missing = missing.map(|message| {
            form::Dialog::confirm("Missing Sound", &message)
                .ok_label("Choose…")
                .cancel_label("Not Now")
        });
    }

    /// One frame of that question, after anything else the opening said.
    pub(crate) fn missing_audio_dialog(&mut self, ctx: &Context) {
        if self.file_error.is_some() {
            return;
        }
        let Some(mut dialog) = self.anim_ui.sound.ui.missing.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog) {
            form::Outcome::Ok => {
                self.execute(LOAD);
            }
            form::Outcome::Open => self.anim_ui.sound.ui.missing = Some(dialog),
            // Not now: the scene is open and keeps its link (TA-13).
            _ => {}
        }
    }
}
