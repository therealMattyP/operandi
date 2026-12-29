//! The commands behind the reference's default keys that Operandi had no
//! command for (key defaults spec, 2026-12-02): the Curve tab's names
//! (KD-01), Items-mode parenting, locator and channel keys (KD-03), the
//! handle keys (KD-04) and repeat (KD-05). Their keys are in
//! `input::ACTIONS`; saved maps take them in `parity_keys.rs`.
use crate::commands::command_handlers::{Commands, on, on_words};
use crate::handle_preferences::{HandleDetail, SCALE_RANGE};
use crate::view_display::Style;
use crate::*;
use operandi_core::command_registry::Area;
use operandi_core::subdivision::Toggle;
use operandi_core::{CommandClass, CommandRecord};

/// KD-Q2 (provisional, step unmeasured): each - or = press scales the
/// handles by this factor, within the Handle Scale preference's range.
pub(crate) const HANDLE_STEP: f32 = 1.25;

/// The handle style 0 toggles to from `style`: Basic and the full style
/// (Advanced) swap; hidden handles come back in the full style.
fn toggled_style(style: HandleDetail) -> HandleDetail {
    match style {
        HandleDetail::Advanced => HandleDetail::Basic,
        HandleDetail::Basic | HandleDetail::Invisible => HandleDetail::Advanced,
    }
}

/// The handle scale one - (`larger` false) or = press gives from `scale`.
fn stepped_scale(scale: f32, larger: bool) -> f32 {
    let next = if larger {
        scale * HANDLE_STEP
    } else {
        scale / HANDLE_STEP
    };
    next.clamp(*SCALE_RANGE.start(), *SCALE_RANGE.end())
}

/// Whether a recorded line is part of a tool session rather than a command
/// of its own (values, Drop, Cancel, the session's end), so repeat looks
/// past it to the line that started the tool.
fn tool_session_line(record: &CommandRecord, entry: Option<&str>) -> bool {
    let line = record.line.to_ascii_lowercase();
    let first = line.split_whitespace().next().unwrap_or("");
    (first == "tool.set" && line.ends_with(" off"))
        || matches!(first, "tool.attr" | "tool.drop" | "drop" | "cancel")
        || matches!(entry, Some("tool.attr" | "Drop" | "Cancel"))
}

/// The line Alt+R (`edits_only` false) or Ctrl+R repeats: the newest one
/// that ran without failing, isn't a repeat itself or a tool session's
/// plumbing, and for Ctrl+R isn't an interface, quiet or selection command.
pub(crate) fn repeat_line(records: &[&CommandRecord], edits_only: bool) -> Option<String> {
    records.iter().rev().find_map(|record| {
        let entry = operandi_core::command_registry::find_line(&record.line).map(|(e, _)| e);
        let name = entry.map(|e| e.name);
        let skip = !record.ok
            || matches!(name, Some("Repeat Last Command" | "Repeat Last Edit"))
            || tool_session_line(record, name)
            || (edits_only
                && (matches!(record.class, CommandClass::Ui | CommandClass::Quiet)
                    || entry.is_some_and(|e| e.area == Area::Selection)));
        (!skip).then(|| record.line.clone())
    })
}

impl Operandi {
    /// Refuse the running line with `message`.
    fn refuse_key_command(&mut self, message: &str) {
        self.status = message.to_owned();
        self.last_failure = Some(message.to_owned());
    }

    /// The - and = keys (KD-04): one step smaller or larger, saved like
    /// the preference.
    fn step_handle_scale(&mut self, larger: bool) {
        let scale = stepped_scale(self.handle_preferences.scale, larger);
        if scale == self.handle_preferences.scale {
            let end = if larger { "largest" } else { "smallest" };
            self.status = format!("Tool handles are already their {end}");
            return;
        }
        self.handle_preferences.scale = scale;
        self.status = format!("Tool handle scale: {scale:.2}");
        if let Err(error) = self
            .handle_preferences
            .save(&self.environment.paths().handle_preferences())
        {
            self.status = format!("Tool handle scale changed; could not save it: {error}");
        }
    }

    /// Ctrl+0 (KD-04): hide the handles, or show them again in Basic.
    fn toggle_handles_shown(&mut self) {
        let hidden = self.handle_preferences.selected == HandleDetail::Invisible;
        self.set_handle_style(Some(if hidden {
            HandleDetail::Basic
        } else {
            HandleDetail::Invisible
        }));
    }

    /// Unparent (KD-03): the rig command, refused when no selected item
    /// has a parent (it would make an undo step that changes nothing).
    fn unparent_selected(&mut self, in_place: bool) {
        let scene = &self.editor.scene;
        let parented = scene
            .picked_items()
            .iter()
            .any(|&id| scene.item(id).is_some_and(|item| item.parent.is_some()));
        if !parented {
            return self.refuse_key_command("None of the selected items has a parent");
        }
        self.execute(&format!("operandi.rig.unparent compensate:{in_place}"));
    }

    /// Z (KD-03): select every keyable channel of the selected items.
    fn select_item_channels(&mut self) {
        let items = self.editor.scene.selected_items();
        if items.is_empty() {
            return self.refuse_key_command("Select an item first");
        }
        let keys: Vec<_> = items
            .iter()
            .flat_map(|&id| {
                operandi_core::animation::keyable_channels(&self.editor.scene, id)
                    .into_iter()
                    .map(move |name| operandi_core::animation::ChannelKey::new(id, &name))
            })
            .collect();
        self.editor.select_channels(&keys, false);
        self.status = format!("{} channels selected", keys.len());
    }

    /// Shift+Z (KD-03): select every item with keys.
    fn select_animated_items(&mut self) {
        let scene = &self.editor.scene;
        let animated: Vec<u64> = scene
            .items
            .iter()
            .map(|item| item.id)
            .filter(|&id| scene.animation.item_is_animated(id))
            .collect();
        if animated.is_empty() {
            return self.refuse_key_command("No item has keys");
        }
        self.run(Command::SelectItems(animated));
    }

    /// Alt+R / Ctrl+R (KD-05): run the last command again; it is kept as
    /// this line's sub-command.
    fn repeat_last(&mut self, edits_only: bool) {
        let records: Vec<&CommandRecord> = self.history.log.records.iter().collect();
        match repeat_line(&records, edits_only) {
            Some(line) => self.execute(&line),
            None => self.refuse_key_command("Nothing to repeat yet"),
        }
    }
}

/// Attaches the handlers.
pub(crate) fn register(r: &mut Commands) {
    // KD-01: the Curve tab's commands by the names their keys use.
    on(r, &["make closed curve"], |a, _| {
        a.execute_line("poly.makeCurveClosed")
    });
    on(r, &["make open curve"], |a, _| {
        a.execute_line("poly.makeCurveOpen")
    });
    // KD-03: Parent puts the others under the item picked last; "in
    // place" keeps them where they are (the rig commands' compensate).
    on(r, &["parent"], |a, _| {
        a.execute("operandi.rig.parent compensate:false")
    });
    on(r, &["parent in place"], |a, _| {
        a.execute("operandi.rig.parent compensate:true")
    });
    on(r, &["unparent"], |a, _| a.unparent_selected(false));
    on(r, &["unparent in place"], |a, _| a.unparent_selected(true));
    // LS-01: Add Locator makes a plain Locator (it made a Group Locator
    // before Operandi had one).
    on(r, &["add locator"], |a, _| {
        a.run(Command::CreateItem("locator".into()))
    });
    // MSS-Q11: Ctrl+G over the Mesh Stack panel.
    on(r, &["group stack rows"], |a, _| a.group_picked_stack_rows());
    // CHL-65: I and O over the Channels panel.
    on(r, &["select input items"], |a, _| {
        a.execute("operandi.channel.selectItems direction:input")
    });
    on(r, &["select output items"], |a, _| {
        a.execute("operandi.channel.selectItems direction:output")
    });
    on(r, &["select item channels"], |a, _| {
        a.select_item_channels()
    });
    on(r, &["select animated items"], |a, _| {
        a.select_animated_items()
    });
    // The key defaults' Reset Work Plane (End, unbound here: WP-RESET-Q1),
    // also the Setup toolset's Work Plane row.
    on(r, &["operandi.workPlane.reset"], |a, _| a.reset_workplane());
    on(r, &["smaller handles"], |a, _| a.step_handle_scale(false));
    on(r, &["larger handles"], |a, _| a.step_handle_scale(true));
    on(r, &["toggle handle style"], |a, _| {
        a.set_handle_style(Some(toggled_style(a.handle_preferences.selected)))
    });
    on(r, &["toggle handles"], |a, _| a.toggle_handles_shown());
    on(r, &["repeat last command"], |a, _| a.repeat_last(false));
    on(r, &["repeat last edit"], |a, _| a.repeat_last(true));
    audit_commands(r);
}

/// The view pairs of Shift+Numpad 1, 2 and 3: a second press turns to the
/// other side, like the plain keys.
fn flip_view(a: &mut Operandi, view: View, other: View) {
    a.camera.view = if a.camera.view == view { other } else { view };
}

/// The shortcut audit's small commands (2026-12-22, section 4).
fn audit_commands(r: &mut Commands) {
    crate::render_selected::register(r);
    crate::items::add_item_key::register(r);
    crate::window_layout::find_window::register(r);
    crate::help_menu::register(r);
    crate::window_layout::tips_window::register(r);
    on(r, &["bottom view"], |a, _| {
        flip_view(a, View::Bottom, View::Top)
    });
    on(r, &["back view"], |a, _| {
        flip_view(a, View::Back, View::Front)
    });
    on(r, &["left view"], |a, _| {
        flip_view(a, View::Left, View::Right)
    });
    // "Twice as far" as Zoom In and Zoom Out: two of their steps.
    on(r, &["zoom in more"], |a, _| {
        a.zoom_step(true);
        a.zoom_step(true);
    });
    on(r, &["zoom out more"], |a, _| {
        a.zoom_step(false);
        a.zoom_step(false);
    });
    on(r, &["subdivision level up"], |a, _| {
        a.run(Command::StepSubdivisionLevel(Toggle::Subdivision, true))
    });
    on(r, &["subdivision level down"], |a, _| {
        a.run(Command::StepSubdivisionLevel(Toggle::Subdivision, false))
    });
    on(r, &["catmull-clark level up"], |a, _| {
        a.run(Command::StepSubdivisionLevel(Toggle::CatmullClark, true))
    });
    on(r, &["catmull-clark level down"], |a, _| {
        a.run(Command::StepSubdivisionLevel(Toggle::CatmullClark, false))
    });
    on(r, &["work plane settings"], |a, _| {
        a.open_option_popover(OptionPopover::WorkPlane, None)
    });
    on(r, &["lux view"], |a, _| {
        a.display.set_style(Style::Advanced, false)
    });
    // Measured 2026-12-22: the active meshes' Smooth Shade only. Inactive
    // meshes follow where Make Inactive Same as Active is on.
    on(r, &["toggle smooth shade"], |a, _| {
        let smoothing = &mut a.display.settings.active.smoothing;
        *smoothing = !*smoothing;
    });
    on(r, &["load image"], |a, _| a.choose_clip_file(None, ""));
    on(r, &["go to command line"], |a, _| {
        a.focus_command_line = true
    });
    on(r, &["boundary edges"], |a, _| {
        a.run(Command::Selection(SelectionOperation::BoundaryEdges))
    });
    on(r, &["swap active and background"], |a, _| {
        match operandi_core::mesh_picks::swapped_with_background(&a.editor.scene) {
            Some(ids) => a.run(Command::SelectItems(ids)),
            None => a.status = "No visible unselected mesh to swap with".into(),
        }
    });
    on_words(r, &["select mesh number"], |a, c| {
        let picked = c
            .rest
            .trim()
            .parse::<usize>()
            .map_err(|_| "Give the mesh's number, such as 2".to_owned())
            .and_then(|n| operandi_core::mesh_picks::nth_mesh(&a.editor.scene, n));
        match picked {
            Ok(ids) => a.run(Command::SelectItems(ids)),
            Err(e) => a.status = e,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::item_list::AddItemKind;
    use operandi_core::{Mode, Source};

    /// An app in Items mode with a mesh and two locators; returns the
    /// locators' ids.
    fn app() -> (Operandi, u64, u64) {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let add = |a: &mut Operandi| {
            a.run(Command::AddItem(AddItemKind::GroupLocator));
            a.editor.scene.selection.item.unwrap()
        };
        let (one, two) = (add(&mut a), add(&mut a));
        a.run(Command::Mode(Mode::Item));
        (a, one, two)
    }

    fn parent_of(a: &Operandi, id: u64) -> Option<u64> {
        a.editor.scene.item(id).unwrap().parent
    }

    /// Whether the last line run was refused (its History record).
    fn refused(a: &Operandi) -> bool {
        a.history.log.records.back().is_some_and(|r| !r.ok)
    }

    #[test]
    fn parent_puts_the_others_under_the_last_pick_and_unparent_undoes_it() {
        for (parent, unparent, in_place) in [
            ("Parent in Place", "Unparent in Place", true),
            ("Parent", "Unparent", false),
        ] {
            let (mut a, child, top) = app();
            a.editor.scene.item_mut(top).unwrap().transform.translation =
                glam::DVec3::new(2., 0., 0.);
            // The parent is picked last: the primary item.
            a.run(Command::SelectItems(vec![top, child]));
            let world = |a: &Operandi| a.editor.scene.world_matrix(child).unwrap();
            let before = world(&a);
            a.execute(parent);
            assert!(a.last_failure.is_none(), "{parent}: {}", a.status);
            assert_eq!(parent_of(&a, child), Some(top), "{parent}");
            assert_eq!(world(&a) == before, in_place, "{parent} moved the child?");
            a.run(Command::SelectItems(vec![child]));
            a.execute(unparent);
            assert!(a.last_failure.is_none(), "{unparent}: {}", a.status);
            assert_eq!(parent_of(&a, child), None, "{unparent}");
            // One undo step each.
            a.execute("app.undo");
            assert_eq!(parent_of(&a, child), Some(top), "{unparent} undo");
        }
    }

    #[test]
    fn smooth_shade_and_lux_view_change_only_the_view() {
        let (mut a, _, _) = app();
        let scene = a.editor.scene.clone();
        a.execute("Toggle Smooth Shade");
        let shown = &a.display.settings;
        assert!(!shown.active.smoothing);
        assert!(shown.inactive.smoothing && shown.drawing.smoothing);
        a.execute("Toggle Smooth Shade");
        assert!(a.display.settings.active.smoothing);
        // Lux is set, not toggled: a second press keeps it.
        for _ in 0..2 {
            a.execute("Lux View");
            assert_eq!(a.display.settings.active.style, Style::Advanced);
        }
        assert!(a.editor.scene == scene);
    }

    /// Load Image adds the picture to the scene's images and nothing to
    /// the Shader Tree, whatever is selected.
    #[test]
    fn load_image_adds_only_an_image() {
        let (mut a, _, _) = app();
        let layers = a.editor.scene.shader_tree.clone();
        let picture = std::env::temp_dir().join(format!("load-image-{}.png", std::process::id()));
        image::RgbaImage::new(2, 2).save(&picture).unwrap();
        a.held_panel = Some(Default::default());
        a.execute("Load Image");
        assert!(a.choosing.is_some(), "{}", a.status);
        a.clip_file_chosen(None, &picture);
        assert_eq!(a.editor.scene.images.len(), 1, "{}", a.status);
        assert!(a.editor.scene.shader_tree == layers);
        let _ = std::fs::remove_file(&picture);
    }

    #[test]
    fn audit_view_keys_turn_to_the_other_side_and_back() {
        let (mut a, _, _) = app();
        for (line, view, other) in [
            ("Bottom View", View::Bottom, View::Top),
            ("Back View", View::Back, View::Front),
            ("Left View", View::Left, View::Right),
        ] {
            a.execute(line);
            assert_eq!(a.camera.view, view);
            a.execute(line);
            assert_eq!(a.camera.view, other);
        }
    }

    #[test]
    fn the_command_line_takes_the_cursor_and_runs_nothing() {
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = crate::tests::box_app();
        let size = vec2(1440., 900.);
        let _ = crate::tests::draw(&mut a, &ctx, size, vec![]);
        let typed = a.history.recall.clone();
        let enter = |pressed| Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        let _ = crate::tests::draw(&mut a, &ctx, size, vec![enter(true)]);
        let _ = crate::tests::draw(&mut a, &ctx, size, vec![enter(false)]);
        assert!(
            ctx.memory(|m| m.has_focus(egui::Id::new("command-entry"))),
            "{}",
            a.status
        );
        assert_eq!(a.history.recall, typed);
    }

    #[test]
    fn parent_needs_two_items() {
        let (mut a, one, _) = app();
        a.run(Command::SelectItems(vec![one]));
        a.execute("Parent in Place");
        assert!(refused(&a), "{}", a.status);
        assert_eq!(parent_of(&a, one), None);
    }

    #[test]
    fn l_adds_a_locator_and_repeat_adds_another() {
        let (mut a, _, _) = app();
        let count = |a: &Operandi| a.editor.scene.items.len();
        let before = count(&a);
        a.execute("Add Locator");
        assert_eq!(count(&a), before + 1, "{}", a.status);
        a.execute("Repeat Last Command");
        assert_eq!(count(&a), before + 2, "{}", a.status);
        // Ctrl+R looks past an interface command; Alt+R repeats it.
        a.execute("Smaller Handles");
        a.execute("Repeat Last Edit");
        assert_eq!(count(&a), before + 3, "{}", a.status);
        a.execute("Smaller Handles");
        let scale = a.handle_preferences.scale;
        a.execute("Repeat Last Command");
        assert!(a.handle_preferences.scale < scale, "{}", a.status);
        assert_eq!(count(&a), before + 3);
    }

    #[test]
    fn repeat_skips_tool_plumbing_failures_and_repeats() {
        let at = |line: &str| CommandRecord::of_line(line, Source::Key, 0.);
        let mut failed = at("Add Locator");
        failed.ok = false;
        let records = [at("Bevel"), at("Drop"), at("Repeat Last Command"), failed];
        let refs: Vec<&CommandRecord> = records.iter().collect();
        assert_eq!(
            repeat_line(&refs, false).as_deref(),
            Some("tool.set poly.bevel on")
        );
        assert_eq!(repeat_line(&[], false), None);
        let mut a = Operandi::empty();
        a.execute("Repeat Last Command");
        assert!(refused(&a), "{}", a.status);
    }

    #[test]
    fn handle_keys_step_toggle_and_hide() {
        let mut a = Operandi::empty();
        let start = a.handle_preferences.scale;
        a.execute("Larger Handles");
        assert_eq!(a.handle_preferences.scale, start * HANDLE_STEP);
        a.execute("Smaller Handles");
        assert!((a.handle_preferences.scale - start).abs() < 1e-6);
        for _ in 0..20 {
            a.execute("Smaller Handles");
        }
        assert_eq!(a.handle_preferences.scale, *SCALE_RANGE.start());
        let style = |a: &Operandi| a.handle_preferences.selected;
        assert_eq!(style(&a), HandleDetail::Basic);
        a.execute("Toggle Handle Style");
        assert_eq!(style(&a), HandleDetail::Advanced);
        a.execute("Toggle Handle Style");
        assert_eq!(style(&a), HandleDetail::Basic);
        a.execute("Toggle Handles");
        assert_eq!(style(&a), HandleDetail::Invisible);
        a.execute("Toggle Handles");
        assert_eq!(style(&a), HandleDetail::Basic);
    }

    #[test]
    fn z_selects_channels_and_shift_z_the_animated_items() {
        let (mut a, one, two) = app();
        a.execute("Select Animated Items");
        assert!(refused(&a), "nothing has keys yet");
        a.run(Command::SelectItems(vec![one]));
        a.execute("operandi.key.transforms type:position");
        assert!(a.last_failure.is_none(), "{}", a.status);
        a.run(Command::SelectItems(vec![two]));
        a.execute("Select Animated Items");
        assert_eq!(a.editor.scene.selected_items(), vec![one], "{}", a.status);
        a.execute("Select Item Channels");
        let selected = &a.editor.anim.selected_channels;
        assert!(!selected.is_empty(), "{}", a.status);
        assert!(selected.iter().all(|k| k.item == one));
    }
}
