//! Bevel's Content Browse: the shared profile library as folders (PR-10,
//! PR-11): Basic and Grooves (Operandi's own shapes) and My Profiles (saved
//! with Save Profile Preset…, PR-53). Navigation is presentation state; only
//! an explicit click returns a modeling selection to the caller. Ctrl-click
//! (Cmd on a Mac) on the picked profile un-picks it (PR-11).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::Profile;
#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Folder {
    #[default]
    Library,
    Basic,
    Grooves,
    User,
}

impl Folder {
    fn label(self) -> &'static str {
        match self {
            Self::Library => "Profiles",
            Self::Basic => "Basic",
            Self::Grooves => "Grooves",
            Self::User => "My Profiles",
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Presentation {
    #[default]
    List,
    Grid,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ProfileBrowser {
    folder: Folder,
    view: Presentation,
    search: String,
    #[serde(skip)]
    history: Vec<Folder>,
    #[serde(skip)]
    cursor: usize,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredBrowser {
    version: u8,
    browser: ProfileBrowser,
}
impl ProfileBrowser {
    fn navigate(&mut self, folder: Folder) {
        if self.folder != folder {
            self.history.truncate(self.cursor + 1);
            self.history.push(folder);
            self.cursor = self.history.len() - 1;
            self.folder = folder;
        }
    }
    pub(crate) fn load(path: &std::path::Path) -> Self {
        std::fs::metadata(path)
            .ok()
            .filter(|m| m.len() <= 8192)
            .and_then(|_| std::fs::read(path).ok())
            .and_then(|b| serde_json::from_slice::<StoredBrowser>(&b).ok())
            .filter(|b| b.version == 1 && b.browser.search.len() <= 1024)
            .map(|b| b.browser)
            .unwrap_or_default()
    }
    pub(crate) fn save(&self, path: &std::path::Path) -> Result<()> {
        if self.search.len() > 1024 {
            return Err("Profile search exceeds 1024 bytes".into());
        }
        // History is deliberately session-local; only folder/view/filter persist.
        let data = serde_json::to_vec(&StoredBrowser {
            version: 1,
            browser: Self {
                folder: self.folder,
                view: self.view,
                search: self.search.clone(),
                ..Default::default()
            },
        })
        .map_err(|e| e.to_string())?;
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        crate::resource_write::write_bytes(path, &temp, &data).map_err(|e| e.to_string())
    }
    /// Draws the browser. Returns `Some(pick)` when a profile was clicked
    /// (`Some(None)`: the picked one Ctrl/Cmd-clicked, so none).
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        editors: &mut std::collections::HashSet<Id>,
        selected: Option<&Profile>,
        user: &[std::sync::Arc<operandi_core::CustomProfile>],
    ) -> Option<Option<Profile>> {
        if self.history.is_empty() {
            self.history.push(self.folder);
        }
        ui.horizontal(|ui| {
            if ui
                .gated(
                    crate::unavailable::unless(self.cursor > 0, "Nothing to go back to"),
                    Button::new("Back"),
                )
                .clicked()
            {
                self.cursor -= 1;
                self.folder = self.history[self.cursor];
            }
            if ui
                .gated(
                    crate::unavailable::unless(
                        self.cursor + 1 < self.history.len(),
                        "Nothing to go forward to",
                    ),
                    Button::new("Forward"),
                )
                .clicked()
            {
                self.cursor += 1;
                self.folder = self.history[self.cursor];
            }
            if ui
                .gated(
                    crate::unavailable::unless(
                        self.folder != Folder::Library,
                        "Already at the top folder",
                    ),
                    Button::new("Parent"),
                )
                .clicked()
            {
                self.navigate(Folder::Library);
            }
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.view, Presentation::List, "List");
            ui.selectable_value(&mut self.view, Presentation::Grid, "Grid");
        });
        let response = ui.add(
            crate::controls::field_edit::singleline(&mut self.search)
                .hint_text("Find profiles")
                .char_limit(256),
        );
        editors.insert(response.id);
        crate::numeric_tab::register(ui, &response, Some(&self.search));
        let mut choice = None;
        let entries: Vec<(Profile, String)> = match self.folder {
            Folder::Library => {
                ui.weak("Profiles");
                for folder in [Folder::Basic, Folder::Grooves, Folder::User] {
                    if ui.button(folder.label()).clicked() {
                        self.navigate(folder);
                    }
                }
                Vec::new()
            }
            Folder::Basic | Folder::Grooves => {
                let group = if self.folder == Folder::Basic {
                    operandi_core::ProfileGroup::Basic
                } else {
                    operandi_core::ProfileGroup::Grooves
                };
                operandi_core::ProfileShape::ALL
                    .into_iter()
                    .filter(|s| s.group() == group)
                    .map(|s| (Profile::from(s), String::new()))
                    .collect()
            }
            Folder::User => user
                .iter()
                .filter(|p| p.dimension == operandi_core::ProfileDimension::OneD)
                .map(|p| (Profile::Custom(p.clone()), p.caption.clone()))
                .collect(),
        };
        if self.folder != Folder::Library {
            ui.weak(format!("Profiles / {}", self.folder.label()));
            if entries.is_empty() {
                ui.weak("No profiles here yet. Draw a curve, then right-click its item > Presets > Save Profile Preset…");
            }
        }
        let filter = self.search.to_lowercase();
        let grid = self.view == Presentation::Grid;
        let unpick = ui.input(|i| i.modifiers.command);
        let mut cards = |ui: &mut Ui| {
            for (shape, caption) in &entries {
                let name = shape.label();
                if !name.to_lowercase().contains(&filter) {
                    continue;
                }
                let picked = selected == Some(shape);
                ui.vertical(|ui| {
                    let size = if grid {
                        vec2(92., 60.)
                    } else {
                        vec2(ui.available_width(), 34.)
                    };
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    let visuals = ui.style().interact_selectable(&response, picked);
                    ui.painter().rect_filled(rect, 2., visuals.bg_fill);
                    draw_profile(ui, rect.shrink(5.), shape, visuals.fg_stroke.color);
                    let tip = if caption.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{name}: {caption}")
                    };
                    let click = response.on_hover_text(tip).clicked();
                    let label = ui.selectable_label(picked, name);
                    if click || label.clicked() {
                        choice = Some(if picked && unpick {
                            None
                        } else {
                            Some(shape.clone())
                        });
                    }
                });
            }
        };
        if grid {
            ui.horizontal_wrapped(&mut cards);
        } else {
            cards(ui);
        }
        choice
    }
}

/// A profile's thumbnail (PR-53): its points fitted into `plot`, y up.
pub(crate) fn draw_profile(ui: &Ui, plot: Rect, profile: &Profile, colour: Color32) {
    let points = profile.points();
    let (lo, hi) = points.iter().fold(
        (glam::DVec2::splat(f64::MAX), glam::DVec2::splat(f64::MIN)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    // Basic shapes fill their unit box; grooves sit under a surface line.
    let lo = lo.min(glam::DVec2::ZERO);
    let hi = hi.max(glam::DVec2::new(
        1.,
        if profile
            .shape()
            .is_some_and(|s| s.group() == operandi_core::ProfileGroup::Grooves)
        {
            0.
        } else {
            1.
        },
    ));
    let span = (hi - lo).max(glam::DVec2::splat(1e-9));
    let grooves = profile
        .shape()
        .is_some_and(|s| s.group() == operandi_core::ProfileGroup::Grooves);
    let at = |p: glam::DVec2| {
        let t = (p - lo) / span;
        // Grooves read downwards (depth into the surface).
        let y = if grooves { t.y } else { 1. - t.y };
        pos2(
            plot.left() + t.x as f32 * plot.width(),
            plot.top() + y as f32 * plot.height(),
        )
    };
    let mut line: Vec<Pos2> = points.iter().map(|&p| at(p)).collect();
    if grooves {
        // The surface either side of the groove.
        line.insert(0, at(glam::DVec2::new(0., 0.)));
        line.push(at(glam::DVec2::new(1., 0.)));
    }
    ui.painter()
        .add(Shape::line(line, Stroke::new(1.5_f32, colour)));
}
impl Operandi {
    pub(crate) fn profile_browser_panel(&mut self, ui: &mut Ui) {
        let before = serde_json::to_vec(&self.profile_browser).ok();
        let choice = self.profile_browser.show(
            ui,
            &mut self.text_editors,
            self.editor.bevel_profile.as_ref(),
            &self.profile_library.user,
        );
        if let Some(shape) = choice
            && self.confirm_fields()
        {
            self.run(Command::BevelProfile(shape));
            self.clear_fields();
        }
        if before != serde_json::to_vec(&self.profile_browser).ok()
            && let Err(e) = self
                .profile_browser
                .save(&self.environment.paths().profile_browser())
        {
            self.status = format!("Profile browser preferences: {e}");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disk_roundtrip_defaults_byte_limits_and_occupied_temp() {
        let root = std::env::temp_dir().join(format!(
            "operandi-browser-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("profile-browser.json");
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        let mut browser = ProfileBrowser {
            folder: Folder::Basic,
            view: Presentation::Grid,
            search: "é".repeat(512),
            history: vec![Folder::Library, Folder::Basic],
            cursor: 1,
        };
        browser.save(&path).unwrap();
        let restored = ProfileBrowser::load(&path);
        assert!(restored.folder == Folder::Basic && restored.view == Presentation::Grid);
        assert_eq!(restored.search, browser.search);
        assert!(restored.history.is_empty());
        assert_eq!(restored.cursor, 0);
        assert!(!temp.exists());
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&temp, b"occupied").unwrap();
        browser.search.push('é');
        assert_eq!(
            browser.save(&path).unwrap_err(),
            "Profile search exceeds 1024 bytes"
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(std::fs::read(&temp).unwrap(), b"occupied");
        browser.search = "valid".into();
        assert!(browser.save(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(std::fs::read(&temp).unwrap(), b"occupied");
        std::fs::remove_file(&temp).unwrap();
        browser.save(&path).unwrap();
        assert_eq!(ProfileBrowser::load(&path).search, "valid");
        assert!(!temp.exists());
        for invalid in [
            "invalid".to_owned(),
            r#"{"version":2,"browser":{}}"#.to_owned(),
            r#"{"version":1,"browser":{"unknown":true}}"#.to_owned(),
            " ".repeat(8193),
            serde_json::json!({"version":1,"browser":{"search":"é".repeat(513)}}).to_string(),
        ] {
            std::fs::write(&path, invalid).unwrap();
            let loaded = ProfileBrowser::load(&path);
            assert!(loaded.folder == Folder::Library && loaded.view == Presentation::List);
            assert!(loaded.search.is_empty() && loaded.history.is_empty());
            assert_eq!(loaded.cursor, 0);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn navigation_branches_without_modeling_state() {
        let mut b = ProfileBrowser::default();
        b.history.push(Folder::Library);
        b.navigate(Folder::Basic);
        assert_eq!(b.cursor, 1);
        b.cursor = 0;
        b.folder = b.history[0];
        b.navigate(Folder::Basic);
        assert_eq!(b.history.len(), 2);
        b.navigate(Folder::Library);
        assert_eq!(b.history.len(), 3);
        let bytes = serde_json::to_vec(&b).unwrap();
        let restored: ProfileBrowser = serde_json::from_slice(&bytes).unwrap();
        assert!(restored.history.is_empty());
        assert!(restored.folder == Folder::Library);
    }
}
