//! The Onion Skins button in the row under the timeline, and its popover
//! (OS-01..12): which actors' copies show in which views, then the current
//! actor's own settings. Each change runs one `operandi.onionSkin.*` line.
use super::actors_bar::NO_ACTOR;
use crate::form::panel::{self, Section, State, Tab};
use crate::form::{Row, Unit, Value, Values, When};
use crate::snapping::{HeaderAction, PopoverState, popover_header, show_popover};
use crate::unavailable::{Gate, unless};
use crate::*;
use eframe::egui::ecolor::{gamma_from_linear, linear_from_gamma};
use operandi_core::actors::Actor;
use operandi_core::anim::actors::onion::{
    MOST_STEPS, OnionSkin, OnionView, SkinActors, SkinItems, SkinMode,
};

const PANEL: &str = "onion-skins";
const POPOVER_W: f32 = 290.;
/// The strip with the pin circle, and the room round the rows.
const HEADER_H: f32 = 30.;
/// The most frames between two copies the field offers by dragging.
const MOST_FRAMES: f64 = 1000.;
/// Between two rows.
const ROW_SPACE: f32 = 2.;
const VIEWS: [&str; 2] = ["Active View", "All Views"];

/// The rows' keys: the words of `operandi.onionSkin.set`, except these.
mod key {
    pub const ACTORS: &str = "actors";
    pub const VIEWS: &str = "everyView";
    pub const ADD: &str = "add";
    pub const REMOVE: &str = "remove";
    pub const ACTOR_MARKER: &str = "actorMarker";
    pub const ACTION_MARKER: &str = "actionMarker";
    pub const ON: &str = "on";
    pub const MODE: &str = "mode";
    pub const BEFORE: &str = "before";
    pub const AFTER: &str = "after";
    pub const FRAME_STEP: &str = "frameStep";
    pub const COLOR_BEFORE: &str = "colorBefore";
    pub const COLOR_AFTER: &str = "colorAfter";
    pub const ALPHA: &str = "alpha";
    pub const ALPHA_STEP: &str = "alphaStep";
    pub const GREY_STEP: &str = "greyStep";
    pub const MESHES: &str = "meshes";
    pub const LOCATORS: &str = "locators";
    pub const LAZY: &str = "lazy";
}

/// The popover between frames.
#[derive(Default)]
pub(crate) struct OnionPopover {
    open: Option<PopoverState>,
    /// How tall its rows were in the last frame.
    height: f32,
    state: State,
    /// The field drag that is one undo step.
    gesture: Option<u64>,
    /// Where its rows are, for tests.
    #[cfg(test)]
    pub(crate) rects: std::collections::BTreeMap<String, Rect>,
}

/// A named choice's place in its list.
fn place<T: PartialEq>(names: &[(&str, T, &str)], value: &T) -> usize {
    names.iter().position(|n| n.1 == *value).unwrap_or(0)
}

fn labels<T>(names: &[(&'static str, T, &'static str)]) -> Vec<&'static str> {
    names.iter().map(|n| n.2).collect()
}

/// The colours are the ones on screen; a colour field holds light.
fn to_field(color: [f64; 3]) -> [f64; 3] {
    color.map(|c| f64::from(linear_from_gamma(c as f32)))
}

fn from_field(color: [f64; 3]) -> [f64; 3] {
    color.map(|c| f64::from(gamma_from_linear(c.clamp(0., 1.) as f32)))
}

/// The choices for every scene (OS-11).
fn view_section(view: OnionView) -> Section {
    let actors = labels(&SkinActors::NAMES);
    let actors = Row::choice(
        key::ACTORS,
        "Show",
        &actors,
        place(&SkinActors::NAMES, &view.actors),
    );
    let views = Row::choice(key::VIEWS, "In", &VIEWS, usize::from(view.every_view));
    let rows = vec![
        actors.tip("Whose copies show, in every scene you open"),
        views.tip("Each view can also hide them: Viewport Properties > Show Onion Skins"),
    ];
    let rows = rows.into_iter().map(Row::not_channel).collect();
    Section::new("Every Scene", rows)
}

/// The current actor's settings.
fn actor_section(actor: &Actor) -> Section {
    let Some(onion) = &actor.onion else {
        let add = Row::button(key::ADD, "Add Onion Skinning");
        let add = add.tip("Show see-through copies of the actor at earlier and later times");
        return Section::new(&actor.name, vec![add]);
    };
    let start = OnionSkin::default();
    let frames = place(&SkinMode::NAMES, &SkinMode::Frames);
    let share = |k, label, value| Row::number(k, label, Unit::Factor, value).range(0., 1.);
    let steps = |k, label, value| {
        let row = Row::number(k, label, Unit::Count, f64::from(value));
        row.range(0., f64::from(MOST_STEPS))
    };
    let mut rows = vec![
        Row::check(key::ON, "Show Copies", start.enabled),
        Row::choice(key::MODE, "Copies At", &labels(&SkinMode::NAMES), frames)
            .tip("Every few frames, the active action's keys, or the actor's and its active action's time markers"),
        steps(key::BEFORE, "Before", start.before).tip("How many earlier copies"),
        steps(key::AFTER, "After", start.after).tip("How many later copies"),
        Row::number(key::FRAME_STEP, "Frame Step", Unit::Count, f64::from(start.frame_step))
            .range(1., MOST_FRAMES)
            .when(When::ChoiceIn(key::MODE, vec![frames]))
            .tip("Frames from one copy to the next, when Copies At is Frames"),
        Row::colour(key::COLOR_BEFORE, "Color Before", to_field(start.color_before)),
        Row::colour(key::COLOR_AFTER, "Color After", to_field(start.color_after)),
        share(key::ALPHA, "Opacity", start.alpha).tip("Of the nearest copy; none gets below 10%"),
        share(key::ALPHA_STEP, "Opacity Step", start.alpha_step)
            .tip("What each further copy loses"),
        share(key::GREY_STEP, "Gray Step", start.grey_step)
            .tip("How far each further copy goes toward gray"),
    ];
    for (k, label, value) in [
        (key::MESHES, "Meshes", start.meshes),
        (key::LOCATORS, "Other Items", start.locators),
    ] {
        let row = Row::choice(
            k,
            label,
            &labels(&SkinItems::NAMES),
            place(&SkinItems::NAMES, &value),
        );
        rows.push(row.tip("Which of the actor's items get copies"));
    }
    rows.push(
        Row::check(key::LAZY, "Lazy Update", start.lazy).tip(
            "Work the copies out again when a drag ends. Off, they follow it, which is slower",
        ),
    );
    if onion.mode == SkinMode::Markers {
        let tip = "At the current time";
        rows.push(Row::button(key::ACTOR_MARKER, "Add Marker to Actor").tip(tip));
        rows.push(Row::button(key::ACTION_MARKER, "Add Marker to Action").tip(tip));
    }
    rows.push(Row::button(key::REMOVE, "Remove Onion Skinning"));
    let rows = rows.into_iter().map(Row::not_channel).collect();
    Section::new(&actor.name, rows)
}

fn values_of(view: OnionView, onion: Option<&OnionSkin>) -> Values {
    let mut v = Values::default();
    let actors = place(&SkinActors::NAMES, &view.actors);
    v.set(key::ACTORS, Value::Choice(actors));
    v.set(key::VIEWS, Value::Choice(view.every_view.into()));
    let Some(o) = onion else {
        return v;
    };
    v.set(key::ON, Value::Bool(o.enabled));
    v.set(key::LAZY, Value::Bool(o.lazy));
    v.set(key::MODE, Value::Choice(place(&SkinMode::NAMES, &o.mode)));
    for (k, items) in [(key::MESHES, o.meshes), (key::LOCATORS, o.locators)] {
        v.set(k, Value::Choice(place(&SkinItems::NAMES, &items)));
    }
    for (k, n) in [
        (key::BEFORE, f64::from(o.before)),
        (key::AFTER, f64::from(o.after)),
        (key::FRAME_STEP, f64::from(o.frame_step)),
        (key::ALPHA, o.alpha),
        (key::ALPHA_STEP, o.alpha_step),
        (key::GREY_STEP, o.grey_step),
    ] {
        v.set(k, Value::Number(n));
    }
    v.set(key::COLOR_BEFORE, Value::Colour(to_field(o.color_before)));
    v.set(key::COLOR_AFTER, Value::Colour(to_field(o.color_after)));
    v
}

/// The command line the row `k` runs.
fn line_for(k: &str, values: &Values) -> String {
    fn word<T>(names: &[(&'static str, T, &'static str)], at: usize) -> &'static str {
        names.get(at).map_or("", |n| n.0)
    }
    let at = values.choice(k);
    let value = match k {
        key::ACTORS => {
            let actors = word(&SkinActors::NAMES, at);
            return format!("operandi.onionSkin.show actors:{actors}");
        }
        key::VIEWS => return format!("operandi.onionSkin.show everyView:{}", at == 1),
        key::ADD => return "operandi.onionSkin.add".into(),
        key::REMOVE => return "operandi.onionSkin.remove".into(),
        key::ACTOR_MARKER => return "operandi.onionSkin.addMarker to:actor".into(),
        key::ACTION_MARKER => return "operandi.onionSkin.addMarker to:action".into(),
        key::ON | key::LAZY => values.bool(k).to_string(),
        key::MODE => word(&SkinMode::NAMES, at).into(),
        key::MESHES | key::LOCATORS => word(&SkinItems::NAMES, at).into(),
        key::COLOR_BEFORE | key::COLOR_AFTER => {
            let [r, g, b] = from_field(values.colour(k));
            format!("{r:.4},{g:.4},{b:.4}")
        }
        key::ALPHA | key::ALPHA_STEP | key::GREY_STEP => values.number(k).to_string(),
        _ => values.number(k).round().to_string(),
    };
    format!("operandi.onionSkin.set {k}:{value}")
}

impl Operandi {
    pub(super) fn onion_button(&mut self, ui: &mut Ui, actor: Option<&Actor>) {
        let open = self.actors_ui.onion.open.is_some();
        let button = ui
            .gated(
                unless(actor.is_some() || open, NO_ACTOR),
                egui::Button::selectable(open, "Onion Skins ⏷"),
            )
            .on_hover_text("Onion Skins: the actor at earlier and later times, see-through");
        if !button.clicked() {
            return;
        }
        // Above its button: the row is at the window's bottom.
        let tab = self.onion_tab();
        let popover = &mut self.actors_ui.onion;
        popover.height = panel::content_height(&tab, &popover.state, ROW_SPACE);
        let height = popover.height + HEADER_H;
        popover.open = (!open).then_some(PopoverState {
            at: button.rect.left_top() - egui::vec2(0., height),
            pinned: false,
            entered: false,
            opening: true,
        });
    }

    fn onion_tab(&self) -> Tab {
        let mut sections = vec![view_section(self.editor.onion_view)];
        let actor = self.editor.scene.animation.actors.current_actor();
        sections.extend(actor.map(actor_section));
        Tab::new("Onion Skins", sections)
    }

    /// The popover, while it is open.
    pub(super) fn onion_popover(&mut self, ctx: &Context) {
        let Some(mut place) = self.actors_ui.onion.open else {
            return;
        };
        let height =
            panel::content_height(&self.onion_tab(), &self.actors_ui.onion.state, ROW_SPACE);
        let before = std::mem::replace(&mut self.actors_ui.onion.height, height);
        if !place.pinned {
            // Rows that come and go leave its foot at the button.
            place.at.y += before - height;
        }
        let pinned = place.pinned;
        let click_off = self.ui_preferences.click_off();
        let fallback = self.viewport_rect.left_top();
        let shown = show_popover(ctx, PANEL, place, fallback, click_off, |ui| {
            self.onion_popover_ui(ui, pinned)
        });
        self.actors_ui.onion.open = shown.map(|s| PopoverState {
            opening: false,
            ..s
        });
    }

    fn onion_popover_ui(&mut self, ui: &mut Ui, pinned: bool) -> HeaderAction {
        ui.set_width(POPOVER_W);
        ui.spacing_mut().item_spacing.y = ROW_SPACE;
        let action = popover_header(ui, pinned);
        let tab = self.onion_tab();
        let actor = self.editor.scene.animation.actors.current_actor();
        let onion = actor.and_then(|a| a.onion.as_ref());
        let mut values = values_of(self.editor.onion_view, onion);
        let mut state = self.actors_ui.onion.state.clone();
        let height = panel::content_height(&tab, &state, ROW_SPACE);
        let size = egui::vec2(ui.available_width(), height);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let changes = panel::show_popover(
            &mut child,
            PANEL,
            &[tab],
            &mut state,
            &mut values,
            &Default::default(),
            |_, _| false,
        );
        self.text_editors.extend(changes.text_ids.iter().copied());
        self.actors_ui.onion.state = state;
        #[cfg(test)]
        {
            self.actors_ui.onion.rects = changes.rects;
        }
        // One undo step per drag (UIC-53).
        let held = ui.input(|i| i.pointer.any_down());
        let kept = self.actors_ui.onion.gesture.filter(|_| held);
        let gesture = match changes.keys.is_empty() {
            true => kept,
            false => Some(kept.unwrap_or_else(crate::colour_field::next_gesture)),
        };
        self.actors_ui.onion.gesture = gesture.filter(|_| held);
        let previous = self.editor.history.undo_fold;
        self.editor.history.undo_fold = gesture.or(previous);
        for k in &changes.keys {
            self.execute(&line_for(k, &values));
        }
        self.editor.history.undo_fold = previous;
        action
    }
}

#[cfg(test)]
impl super::actors_bar::ActorsUi {
    pub(crate) fn open_onion_at(&mut self, at: Pos2) {
        self.onion.open = Some(PopoverState {
            at,
            pinned: true,
            entered: false,
            opening: false,
        });
    }

    pub(crate) fn onion_rect(&self, key: &str) -> Rect {
        self.onion.rects[key]
    }
}

/// What the settings' rows would run with nothing changed.
#[cfg(test)]
pub(crate) fn lines_as_they_are(app: &Operandi) -> Vec<String> {
    let actor = app.editor.scene.animation.actors.current_actor().unwrap();
    let values = values_of(app.editor.onion_view, actor.onion.as_ref());
    let sections = [view_section(app.editor.onion_view), actor_section(actor)];
    let rows = sections.into_iter().flat_map(|s| s.rows);
    let settings = rows.filter(|r| values.get(&r.key).is_some());
    settings.map(|r| line_for(&r.key, &values)).collect()
}
