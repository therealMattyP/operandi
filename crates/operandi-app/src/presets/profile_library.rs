//! The shared profile library in the app (BEHAVIOR-PROFILES PR-10, PR-53):
//! Operandi's built-in shapes plus the profiles the user saved, which every
//! profile picker lists, and Save Profile Preset… (PR-50..PR-52).
//!
//! User profiles are the `.opprofile` files anywhere under the Presets
//! folder; a save lands in its Profiles folder (or the Preset Browser
//! folder it was dropped on) and the pickers list it at once (PR-53).
use crate::*;
use operandi_core::profile_preset::{self as pp, SaveProfileOptions};
use operandi_core::{CustomProfile, Profile, ProfileAxis, ProfileDimension, ProfileShape};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// The Presets sub-folder Save Profile Preset… uses by default.
pub(crate) const PROFILES_FOLDER: &str = "Profiles";

#[derive(Default)]
pub(crate) struct ProfileLibrary {
    /// The user's saved profiles, sorted by name.
    pub(crate) user: Vec<Arc<CustomProfile>>,
    /// The same 1D profiles grouped by folder relative to Presets, with
    /// ancestor folders included for navigation in Content Browse.
    pub(crate) folders: BTreeMap<PathBuf, Vec<Arc<CustomProfile>>>,
    /// The open Save Profile Preset dialog.
    save: Option<SaveProfileDialog>,
}

struct SaveProfileDialog {
    folder: PathBuf,
    item: u64,
    curve: usize,
    form: form::Dialog,
}

/// Every profile a 1D tool can pick (PR-10; 2D profiles are hidden from 1D
/// tools, PR-Q07): the built-ins in list order, then the user's.
pub(crate) fn profiles_1d(user: &[Arc<CustomProfile>]) -> Vec<Profile> {
    ProfileShape::ALL
        .into_iter()
        .map(Profile::from)
        .chain(
            user.iter()
                .filter(|p| p.dimension == ProfileDimension::OneD)
                .map(|p| Profile::Custom(p.clone())),
        )
        .collect()
}

/// A picker's choices: None, then [`profiles_1d`] by name.
pub(crate) fn profile_choices(user: &[Arc<CustomProfile>]) -> Vec<(Option<Profile>, String)> {
    std::iter::once((None, "None".to_owned()))
        .chain(profiles_1d(user).into_iter().map(|p| {
            let name = p.label().to_owned();
            (Some(p), name)
        }))
        .collect()
}

/// The tool-panel profile pickers built from [`profile_choices`] (Edge
/// Bevel and Edge Chamfer, Loop Slice, Tube). Bevel's own picker is a menu and
/// gets its pictures where it is built (`bevel_extras`).
const PICKER_KEYS: [&str; 3] = ["edge-bevel-profile", "loop-slice-profile", "tub-profile"];

/// A picture of `profile`: its own curve, drawn from its points, so the
/// user's saved profiles get one too. A data preview like the Content
/// Browse tiles (PR-53), not an icon.
pub(crate) fn profile_thumb(profile: Profile) -> tool_form::Thumb {
    Rc::new(move |ui, tile, colour| profile_browser::draw_profile(ui, tile, &profile, colour))
}

/// Puts each profile's picture beside its name in the panel's profile
/// dropdowns, so a profile can be picked by its shape. Entry `i` of those
/// dropdowns is `profile_choices(user)[i]`; None has no picture.
pub(crate) fn add_picker_thumbs<P>(form: &mut tool_form::ToolForm<P>, user: &[Arc<CustomProfile>]) {
    if !PICKER_KEYS.iter().any(|key| form.field_mut(key).is_some()) {
        return;
    }
    let profiles: Vec<Option<Profile>> =
        profile_choices(user).into_iter().map(|(p, _)| p).collect();
    let thumbs: tool_form::OptionThumbs = Rc::new(move |ui, index, tile, colour| {
        if let Some(Some(profile)) = profiles.get(index) {
            profile_browser::draw_profile(ui, tile, profile, colour);
        }
    });
    for key in PICKER_KEYS {
        if let Some(field) = form.field_mut(key) {
            field.option_thumbs = Some(thumbs.clone());
        }
    }
}

/// The rows of the Save Profile Preset dialog (PR-52; UIC-80..99).
fn save_rows(start: &SaveProfileOptions) -> Vec<form::Row> {
    let axes: Vec<&str> = ProfileAxis::ALL.iter().map(|a| a.label()).collect();
    vec![
        form::Row::text("name", "Name", &start.name).tip("The profile's file name"),
        form::Row::segments("axis", "Axis", &axes, start.axis.index())
            .tip("The plane the curve was drawn on: the view facing this axis (guessed from the curve's flattest side)"),
        form::Row::segments(
            "dimension",
            "Dimension",
            &["1D", "2D"],
            usize::from(start.dimension == ProfileDimension::TwoD),
        )
        .tip("1D: read as a graph across the tool (bevels, slices). 2D: read as an outline (sweeps and cutters, coming later)"),
        form::Row::text("label", "Label", &start.label)
            .tip("The name shown in profile lists (the file name when empty)"),
        form::Row::text("caption", "Caption", &start.caption)
            .tip("A short help line shown when you point at the profile"),
        form::Row::check("centering", "Centering", start.centering)
            .tip("Move the curve to the origin first, for a curve drawn away from it"),
    ]
}

fn options_from(values: &form::Values) -> SaveProfileOptions {
    SaveProfileOptions {
        name: values.text("name").trim().to_owned(),
        axis: ProfileAxis::ALL[values.choice("axis").min(2)],
        dimension: if values.choice("dimension") == 1 {
            ProfileDimension::TwoD
        } else {
            ProfileDimension::OneD
        },
        label: values.text("label").to_owned(),
        caption: values.text("caption").to_owned(),
        centering: values.bool("centering"),
    }
}

impl Operandi {
    /// Reads the user's profiles again (startup and after a save).
    pub(crate) fn reload_profiles(&mut self) {
        let root = self.environment.paths().presets();
        let library = &mut self.profile_library;
        library.user.clear();
        library.folders.clear();
        for (path, profile) in pp::find_profiles(&root) {
            let profile = Arc::new(profile);
            library.user.push(profile.clone());
            if profile.dimension == ProfileDimension::OneD
                && let Ok(relative) = path.strip_prefix(&root)
                && let Some(folder) = relative.parent()
            {
                library
                    .folders
                    .entry(folder.to_owned())
                    .or_default()
                    .push(profile);
                for parent in folder.ancestors().skip(1) {
                    library.folders.entry(parent.to_owned()).or_default();
                }
            }
        }
    }

    /// Whether the active item holds a curve to save as a profile.
    pub(crate) fn can_save_profile(&self) -> bool {
        self.editor
            .scene
            .active()
            .is_some_and(|item| item.mesh.has_polylines())
    }

    /// Save Profile Preset… (PR-51): opens the dialog for the active item's
    /// selected curve (its first curve when none is selected). `folder` is
    /// where it goes: the Presets folder's Profiles folder by default.
    pub(crate) fn request_save_profile(&mut self, folder: Option<PathBuf>) {
        if self.has_modal() || !self.confirm_fields() {
            return;
        }
        let found = self.editor.scene.active().map(|item| {
            let curves = pp::curves_in(&item.mesh, &self.editor.scene.selection.faces);
            let start = curves
                .first()
                .map(|&c| pp::guess_options(&item.mesh, c, &item.name));
            (item.id, item.name.clone(), curves, start)
        });
        let Some((item, item_name, curves, start)) = found else {
            self.status = "Select a mesh item holding a curve to save as a profile".into();
            return;
        };
        let (Some(&curve), Some(start)) = (curves.first(), start) else {
            self.status = format!(
                "{item_name} has no curve: draw one (Pen, Curve, Bezier…) to save as a profile"
            );
            return;
        };
        let form = self
            .form_dialog("Save Profile Preset", save_rows(&start))
            .focus("name");
        // UIC-95 remembers the last values; the name and axis come from
        // this curve each time.
        let mut form = form;
        form.values
            .set("name", form::Value::Text(start.name.clone()));
        form.values
            .set("axis", form::Value::Choice(start.axis.index()));
        form.values.set(
            "dimension",
            form::Value::Choice(usize::from(start.dimension == ProfileDimension::TwoD)),
        );
        // PR-55 / PR-Q05 (provisional): the first curve is saved.
        if curves.len() > 1 {
            self.status = format!(
                "{} curves here: saving the first (select one curve to pick it)",
                curves.len()
            );
        }
        self.profile_library.save = Some(SaveProfileDialog {
            folder: folder
                .unwrap_or_else(|| self.environment.paths().presets().join(PROFILES_FOLDER)),
            item,
            curve,
            form,
        });
    }

    /// Saves the dialog's profile; false (with the reason in the status
    /// line) when it can't.
    fn save_profile_now(
        &mut self,
        folder: &Path,
        item: u64,
        curve: usize,
        values: &form::Values,
    ) -> bool {
        let options = options_from(values);
        let Some(mesh) = self
            .editor
            .scene
            .items
            .iter()
            .find(|i| i.id == item)
            .map(|i| i.mesh.clone())
        else {
            self.status = "The item to save from is gone; nothing saved".into();
            return false;
        };
        let profile = match pp::profile_from_curve(&mesh, curve, &options) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return false;
            }
        };
        match pp::save_profile(folder, &profile, false) {
            Ok(path) => {
                self.reload_profiles();
                self.preset_browser.refresh(Some(folder));
                self.status = format!(
                    "Saved profile {} ({})",
                    profile.shown_name(),
                    path.display()
                );
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// One frame of the Save Profile Preset dialog.
    pub(crate) fn save_profile_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.profile_library.save.take() else {
            return;
        };
        let name = dialog.form.values.text("name").to_owned();
        dialog.form.block_ok(pp::check_name(&name).err());
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Ok => {
                let values = dialog.form.values.clone();
                if self.save_profile_now(&dialog.folder, dialog.item, dialog.curve, &values) {
                    let rows = save_rows(&options_from(&values));
                    self.dialog_memory
                        .remember("Save Profile Preset", &rows, &values);
                } else {
                    dialog.form.error = Some(self.status.clone());
                    self.profile_library.save = Some(dialog);
                }
            }
            form::Outcome::Open => self.profile_library.save = Some(dialog),
            _ => self.status = "Nothing saved".into(),
        }
    }

    /// Whether the Save Profile Preset dialog is open.
    pub(crate) fn saving_profile(&self) -> bool {
        self.profile_library.save.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_list_none_then_every_built_in_then_1d_user_profiles() {
        let user = |name: &str, dimension| {
            Arc::new(CustomProfile {
                name: name.into(),
                label: String::new(),
                caption: String::new(),
                dimension,
                axis: ProfileAxis::Z,
                closed: false,
                points: vec![glam::DVec2::ZERO, glam::DVec2::ONE],
                size: glam::DVec2::ONE,
                source: None,
            })
        };
        let choices = profile_choices(&[
            user("Mine", ProfileDimension::OneD),
            user("Outline", ProfileDimension::TwoD),
        ]);
        assert_eq!(choices[0], (None, "None".to_owned()));
        assert_eq!(choices.len(), 1 + ProfileShape::ALL.len() + 1);
        assert_eq!(choices[1].1, "Linear");
        assert_eq!(choices.last().unwrap().1, "Mine");
    }

    /// PR-51..PR-53: the dialog opens with guesses from the curve, OK saves
    /// into Presets/Profiles, and every picker lists the new profile at
    /// once. A clash keeps the dialog open; no curve refuses.
    #[test]
    fn save_profile_preset_saves_and_lists_at_once() {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.request_save_profile(None);
        assert!(!a.saving_profile());
        assert!(a.status.contains("no curve"), "{}", a.status);
        let mut m = operandi_core::Mesh {
            vertices: vec![
                glam::DVec3::new(0., 0., 0.),
                glam::DVec3::new(1., 0.5, 0.),
                glam::DVec3::new(2., 0., 0.),
            ],
            ..Default::default()
        };
        m.faces = vec![operandi_core::Face {
            vertices: vec![0, 1, 2],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into();
        m.attributes.representations = vec![operandi_core::PolygonRepresentation::Polyline {
            closed: false,
            curve: Default::default(),
        }];
        a.editor.scene.active_mut().unwrap().mesh = m.into();
        assert!(a.can_save_profile());
        a.request_save_profile(None);
        let dialog = a.profile_library.save.take().expect("dialog opens");
        let values = dialog.form.values.clone();
        assert_eq!(values.choice("axis"), ProfileAxis::Z.index());
        assert_eq!(values.choice("dimension"), 0);
        let before = profile_choices(&a.profile_library.user).len();
        assert!(a.save_profile_now(&dialog.folder, dialog.item, dialog.curve, &values));
        assert!(dialog.folder.ends_with(PROFILES_FOLDER));
        let after = profile_choices(&a.profile_library.user);
        assert_eq!(after.len(), before + 1);
        let name = values.text("name").to_owned();
        assert_eq!(after.last().unwrap().1, name);
        // Same name again: refused, nothing replaced.
        assert!(!a.save_profile_now(&dialog.folder, dialog.item, dialog.curve, &values));
        assert!(a.status.contains("already there"), "{}", a.status);
        // It's a 1D user profile the pickers can use.
        assert!(matches!(after.last().unwrap().0, Some(Profile::Custom(_))));
    }

    /// Both panel profile dropdowns get pictures, found inside sections
    /// too; None draws nothing and a profile draws its curve.
    #[test]
    fn picker_thumbs_reach_every_profile_dropdown_and_draw_curves() {
        use crate::tool_form::{self as tf, Item, ToolForm};
        type P = operandi_core::Parameters;
        let user = Vec::new();
        let choices = profile_choices(&user);
        let options: Vec<(usize, &str)> = choices
            .iter()
            .enumerate()
            .map(|(i, (_, name))| (i, name.as_str()))
            .collect();
        let pick = |key: &str| tf::choice(key, "Profile", &options, |_: &P| 0, |_, _| {});
        let mut form: ToolForm<P> = ToolForm::new();
        form.field(pick("edge-bevel-profile"));
        form.push(Item::Section {
            name: "Slice",
            folded: false,
            items: vec![Item::Field(Box::new(pick("loop-slice-profile")))],
        });
        form.field(pick("other"));
        add_picker_thumbs(&mut form, &user);
        let thumbs = form
            .field_mut("loop-slice-profile")
            .and_then(|f| f.option_thumbs.clone())
            .expect("loop slice profile has pictures");
        assert!(
            form.field_mut("edge-bevel-profile")
                .unwrap()
                .option_thumbs
                .is_some()
        );
        assert!(form.field_mut("other").unwrap().option_thumbs.is_none());
        // Count what each entry paints: shapes in a frame that draws it.
        let shapes = |index: Option<usize>| {
            let ctx = egui::Context::default();
            ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let tile = Rect::from_min_size(pos2(10., 10.), vec2(40., 20.));
                    if let Some(i) = index {
                        thumbs(ui, i, tile, Color32::WHITE);
                    }
                });
            })
            .shapes
            .len()
        };
        let empty = shapes(None);
        let painted: Vec<usize> = (0..choices.len())
            .map(|i| shapes(Some(i)) - empty)
            .collect();
        assert_eq!(painted[0], 0, "None has no picture");
        assert!(painted[1..].iter().all(|&n| n == 1), "{painted:?}");
    }
}
