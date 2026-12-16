//! Selection modes on the space bar (UIC-66).
//!
//! **Toggle Item Mode** (Shift+Space by default) switches between Items and
//! the last Vertex, Edge or Polygon mode used, so with **Select Next Mode**
//! on Space the space bar does all mode switching.
//!
//! The first time Space opens Mini Properties, a small note at the bottom
//! of the view offers to put Space on Select Next Mode instead (Mini
//! Properties then moves to Select Next Mode's key). Like the Trackball
//! Rotation offer (trackball_offer.rs) it doesn't block the view (UIC-186),
//! goes by itself after [`SHOWN_FOR`] seconds, and never comes back: the
//! Input preferences remember that it was shown.
use crate::*;

/// The Input Map action that switches between Items and the last
/// component mode.
pub(crate) const TOGGLE_ACTION: &str = "Toggle Item Mode";

/// The Input Map action that steps Vertices → Edges → Polygons.
const NEXT_MODE_ACTION: &str = "Select Next Mode";

/// Where Toggle Item Mode goes from Items before any component mode was
/// used: Polygons, the mode a new scene starts in.
const FIRST_COMPONENT_MODE: Mode = Mode::Polygon;

/// How long the Space note stays before it goes by itself, in seconds
/// (as long as the Trackball Rotation offer).
pub(crate) const SHOWN_FOR: f64 = crate::trackball_offer::SHOWN_FOR;

/// How far above the view's bottom edge the note sits, in points.
const NOTE_LIFT: f32 = 40.;

/// The Space note's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpaceAnswer {
    /// Space runs Select Next Mode; Mini Properties takes its key.
    SelectionModes,
    /// Leave the keys as they are.
    KeepMiniProperties,
}

impl Operandi {
    /// Each frame: remember the current mode when it is a component mode
    /// (Vertices, Edges, Polygons), however it was chosen.
    pub(crate) fn remember_component_mode(&mut self) {
        let mode = self.editor.scene.selection.mode;
        if !mode.is_item_selection() {
            self.until_quit.last_component_mode = Some(mode);
        }
    }

    /// Toggle Item Mode: from a component mode to Items; from Items (or
    /// Center or Pivot) back to the last component mode.
    pub(crate) fn toggle_item_mode(&mut self) {
        self.remember_component_mode();
        let next = if self.editor.scene.selection.mode.is_item_selection() {
            self.until_quit
                .last_component_mode
                .unwrap_or(FIRST_COMPONENT_MODE)
        } else {
            Mode::Item
        };
        self.run(Command::Mode(next));
    }

    /// Mini Properties just opened from its key: the first time that key
    /// is Space, offer Space for the selection modes.
    pub(crate) fn mini_properties_opened_by_key(&mut self) {
        let on_space = self
            .bindings
            .get(mini_properties::ACTION)
            .is_some_and(|chord| input::same_chord(chord, "Space"));
        if self.input_preferences.space_offered || !on_space {
            return;
        }
        self.input_preferences.space_offered = true;
        // Its clock starts on the first frame it draws.
        self.until_quit.space_offer = Some(None);
        self.save_input_preferences();
    }

    /// The Space note is showing at `now` (seconds).
    pub(crate) fn space_offer_shown(&mut self, now: f64) -> bool {
        match self.until_quit.space_offer {
            Some(None) => {
                self.until_quit.space_offer = Some(Some(now));
                true
            }
            Some(Some(since)) if now - since >= SHOWN_FOR => {
                self.until_quit.space_offer = None;
                false
            }
            Some(Some(_)) => true,
            None => false,
        }
    }

    /// Either answer closes the note; Selection Modes swaps the keys.
    pub(crate) fn answer_space_offer(&mut self, answer: SpaceAnswer) {
        self.until_quit.space_offer = None;
        if answer == SpaceAnswer::SelectionModes {
            self.use_space_for_selection_modes();
        }
    }

    /// Swaps the keys of Mini Properties and Select Next Mode in the
    /// global Input Map and saves it, like the Input Map editor would.
    fn use_space_for_selection_modes(&mut self) {
        let mut keys = self.global_keys.clone();
        let mini = keys
            .actions
            .get(mini_properties::ACTION)
            .cloned()
            .unwrap_or_default();
        let next = keys
            .actions
            .get(NEXT_MODE_ACTION)
            .cloned()
            .unwrap_or_default();
        keys.actions.insert(NEXT_MODE_ACTION.into(), mini.clone());
        keys.actions
            .insert(mini_properties::ACTION.into(), next.clone());
        if let Err(error) = self.save_global_keys(keys) {
            self.status = format!("Could not change the keys: {error}");
            return;
        }
        // The pop-over this Space press opened goes: Space is a mode key now.
        self.mini_properties = None;
        self.status = format!(
            "{} steps through Vertices, Edges and Polygons; Mini Properties is on {} (Edit > Input Map…)",
            input::display_chord(&mini),
            if next.is_empty() {
                "no key".into()
            } else {
                input::display_chord(&next)
            },
        );
    }

    /// The words under the note's title, with the keys as they are now.
    fn space_offer_text(&self) -> String {
        let chord = |action: &str| {
            self.bindings
                .get(action)
                .filter(|c| !c.is_empty())
                .map(|c| input::display_chord(c))
        };
        let mut text = "Space steps through Vertices, Edges and Polygons".to_owned();
        if let Some(toggle) = chord(TOGGLE_ACTION) {
            text += &format!("; {toggle} switches to Items and back");
        }
        text += ".";
        if let Some(next) = chord(NEXT_MODE_ACTION) {
            text += &format!(" Mini Properties moves to {next}.");
        }
        text
    }

    /// Draws the Space note at the bottom of the 3D view while it shows;
    /// returns where, so clicks on it don't reach the view.
    pub(crate) fn space_offer_ui(&mut self, ctx: &Context) -> Option<Rect> {
        let now = ctx.input(|i| i.time);
        if !self.space_offer_shown(now) {
            return None;
        }
        let since = self.until_quit.space_offer.flatten().unwrap_or(now);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(
            (SHOWN_FOR - (now - since)).max(0.05),
        ));
        let r = self.viewport_rect;
        let text = self.space_offer_text();
        let mut answer = None;
        let shown = egui::Area::new(Id::new("space offer"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.center_bottom() + vec2(0., -NOTE_LIFT))
            .pivot(Align2::CENTER_BOTTOM)
            .constrain_to(r)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.strong("Use Space for Selection Modes?");
                            ui.label(text);
                        });
                        // UIC-04: every button has a tooltip.
                        if ui
                            .button("Use Space for Modes")
                            .on_hover_text(
                                "Swap the keys of Select Next Mode and Mini Properties \
                                 (Edit > Input Map…)",
                            )
                            .clicked()
                        {
                            answer = Some(SpaceAnswer::SelectionModes);
                        }
                        if ui
                            .button("Keep Mini Properties")
                            .on_hover_text(
                                "Space keeps opening Mini Properties; this won't ask again",
                            )
                            .clicked()
                        {
                            answer = Some(SpaceAnswer::KeepMiniProperties);
                        }
                    });
                });
            });
        if let Some(answer) = answer {
            self.answer_space_offer(answer);
        }
        Some(shown.response.rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> Operandi {
        let mut a = Operandi::empty();
        a.input_preferences.space_offered = false;
        a
    }

    fn mode(a: &Operandi) -> Mode {
        a.editor.scene.selection.mode
    }

    #[test]
    fn shift_space_is_the_factory_key() {
        assert_eq!(input::default_bindings()[TOGGLE_ACTION], "Shift+Space");
        assert_eq!(app().bindings[TOGGLE_ACTION], "Shift+Space");
    }

    #[test]
    fn toggle_goes_to_items_and_back_to_the_last_component_mode() {
        let mut a = app();
        a.run(Command::Mode(Mode::Edge));
        a.execute(TOGGLE_ACTION);
        assert_eq!(mode(&a), Mode::Item);
        a.execute(TOGGLE_ACTION);
        assert_eq!(mode(&a), Mode::Edge);
    }

    #[test]
    fn a_mode_picked_another_way_is_remembered_by_the_frame() {
        let mut a = app();
        a.run(Command::Mode(Mode::Vertex));
        a.remember_component_mode();
        a.run(Command::Mode(Mode::Item));
        a.remember_component_mode();
        a.toggle_item_mode();
        assert_eq!(mode(&a), Mode::Vertex);
    }

    #[test]
    fn center_and_pivot_toggle_back_like_items() {
        let mut a = app();
        a.run(Command::Mode(Mode::Polygon));
        a.remember_component_mode();
        a.run(Command::Mode(Mode::Center));
        a.toggle_item_mode();
        assert_eq!(mode(&a), Mode::Polygon);
    }

    #[test]
    fn from_items_with_nothing_remembered_goes_to_polygons() {
        let mut a = app();
        a.run(Command::Mode(Mode::Item));
        a.until_quit.last_component_mode = None;
        a.toggle_item_mode();
        assert_eq!(mode(&a), FIRST_COMPONENT_MODE);
    }

    #[test]
    fn the_first_space_open_offers_once() {
        let mut a = app();
        a.mini_properties_opened_by_key();
        assert!(a.space_offer_shown(10.));
        assert!(a.input_preferences.space_offered);
        let saved = preferences::InputPreferences::load(&a.environment.paths().input_preferences());
        assert!(saved.space_offered, "remembered on disk");
        a.answer_space_offer(SpaceAnswer::KeepMiniProperties);
        assert!(!a.space_offer_shown(10.));
        assert_eq!(
            a.bindings[mini_properties::ACTION],
            "Space",
            "keys untouched"
        );
        // Never again.
        a.mini_properties_opened_by_key();
        assert!(!a.space_offer_shown(20.));
    }

    #[test]
    fn the_note_goes_by_itself() {
        let mut a = app();
        a.mini_properties_opened_by_key();
        assert!(
            a.space_offer_shown(5.),
            "its clock starts when it first shows"
        );
        assert!(a.space_offer_shown(5. + SHOWN_FOR - 0.1));
        assert!(!a.space_offer_shown(5. + SHOWN_FOR));
    }

    #[test]
    fn no_offer_when_mini_properties_is_not_on_space() {
        let mut a = app();
        let mut keys = a.global_keys.clone();
        keys.actions
            .insert(mini_properties::ACTION.into(), "Shift+M".into());
        a.save_global_keys(keys).unwrap();
        a.mini_properties_opened_by_key();
        assert!(!a.space_offer_shown(0.));
        assert!(
            !a.input_preferences.space_offered,
            "still asks if Space comes back"
        );
    }

    #[test]
    fn selection_modes_swaps_the_keys_and_saves_them() {
        let mut a = app();
        a.mini_properties = Some(mini_properties::MiniProperties {
            at: Pos2::ZERO,
            moved: Vec2::ZERO,
            top_left: None,
            by_haul: false,
        });
        a.mini_properties_opened_by_key();
        a.answer_space_offer(SpaceAnswer::SelectionModes);
        assert_eq!(a.bindings[NEXT_MODE_ACTION], "Space");
        assert_eq!(a.bindings[mini_properties::ACTION], "Alt+Shift+Space");
        assert_eq!(a.bindings[TOGGLE_ACTION], "Shift+Space");
        assert!(
            a.mini_properties.is_none(),
            "the pop-over Space opened goes"
        );
        let saved = input::load_bindings(&a.environment.paths().input_map());
        assert_eq!(
            saved[NEXT_MODE_ACTION], "Space",
            "saved to the input map file"
        );
        // Space now steps the mode.
        a.run(Command::Mode(Mode::Vertex));
        a.execute(NEXT_MODE_ACTION);
        assert_eq!(mode(&a), Mode::Edge);
    }
}
