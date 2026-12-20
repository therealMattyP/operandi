//! Bevel presentation and durable recipes; source scenes never enter this file.
use crate::tool_form::{self as tf, Item, MenuEntry, ToolForm};
use crate::*;
#[derive(Default)]
pub(crate) struct BevelUi {}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipes {
    version: u8,
    entries: BTreeMap<String, BevelRecipe>,
    selected: Option<String>,
}
impl Operandi {
    pub(crate) fn load_bevel_recipes(&mut self) {
        self.load_bevel_recipes_at(&self.environment.paths().bevel_recipes());
    }
    fn load_bevel_recipes_at(&mut self, path: &std::path::Path) {
        if !path.exists() {
            return;
        }
        let result = (|| -> Result<Recipes> {
            if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 4_194_304 {
                return Err("Bevel recipe file exceeds size limit".into());
            }
            let r: Recipes =
                serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if r.version != 1
                || r.entries.len() > 1024
                || r.entries.keys().any(|n| {
                    n.trim().is_empty() || n.len() > 256 || n.chars().any(char::is_control)
                })
                || r.selected
                    .as_ref()
                    .is_some_and(|n| !r.entries.contains_key(n))
            {
                return Err("Invalid Bevel recipe library".into());
            }
            for recipe in r.entries.values() {
                recipe.validate()?;
            }
            Ok(r)
        })();
        match result {
            Ok(r) => {
                self.editor.bevel_states = r.entries;
                self.editor.bevel_state = r.selected;
            }
            Err(e) => self.status = format!("Bevel recipes retained on disk: {e}"),
        }
    }
    pub(crate) fn save_bevel_recipes(&self) -> Result<()> {
        self.save_bevel_recipes_at(&self.environment.paths().bevel_recipes())
    }
    fn save_bevel_recipes_at(&self, path: &std::path::Path) -> Result<()> {
        let data = serde_json::to_vec(&Recipes {
            version: 1,
            entries: self.editor.bevel_states.clone(),
            selected: self.editor.bevel_state.clone(),
        })
        .map_err(|e| e.to_string())?;
        if data.len() > 4_194_304 || self.editor.bevel_states.len() > 1024 {
            return Err("Bevel recipe library exceeds size limit".into());
        }
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        crate::resource_write::write_bytes(path, &temp, &data).map_err(|e| e.to_string())
    }
    /// Bevel's Apply, Profiles, Content Browse and Tool States rows, under
    /// its options.
    pub(crate) fn bevel_extras(&self, l: &Live, f: &mut ToolForm<Parameters>) {
        let profile = self.editor.bevel_profile.clone();
        // A pick that changes the stage confirms pending text first and
        // then shows the values it brought in.
        fn confirmed(run: impl Fn(&mut Operandi) + 'static) -> impl Fn(&mut Operandi) + 'static {
            move |app| {
                if app.confirm_fields() {
                    run(app);
                    app.clear_fields();
                }
            }
        }
        // PR-10/PR-11: the shared library, one menu row (the panel keeps
        // one setting per row, UIC-110).
        let profiles: Vec<MenuEntry> =
            crate::profile_library::profile_choices(&self.profile_library.user)
                .into_iter()
                .map(|(shape, name)| {
                    let picked = profile == shape;
                    // Each entry shows its curve beside its name, so a
                    // profile can be picked by shape; None shows an empty
                    // tile so the names line up.
                    let thumb = shape.clone().map(crate::profile_library::profile_thumb);
                    let entry = MenuEntry::new(
                        &name,
                        picked,
                        confirmed(move |app| app.run(Command::BevelProfile(shape.clone()))),
                    );
                    match thumb {
                        Some(thumb) => entry.thumb(thumb),
                        None => entry.thumb(std::rc::Rc::new(|_: &Ui, _: Rect, _: Color32| {})),
                    }
                })
                .collect();
        let title = profile.as_ref().map_or("None", |p| p.label()).to_owned();
        let current = self.editor.bevel_state.clone();
        let mut states = vec![MenuEntry::new("None", current.is_none(), |app| {
            app.run(Command::BevelStateRecall(None))
        })];
        for name in self.editor.bevel_states.keys() {
            let picked = name.clone();
            states.push(MenuEntry::new(
                name,
                current.as_ref() == Some(name),
                confirmed(move |app| app.run(Command::BevelStateRecall(Some(picked.clone())))),
            ));
        }
        let some = current.is_some();
        let name = |app: &Operandi| app.draft_text(STATE_NAME, "");
        f.wide(
            tf::Button::command("Apply", Command::Apply)
                .enabled_if(!l.applied && self.field_errors.is_empty(), if l.applied { "Applied; change a value to apply again" } else { crate::unavailable::FIELD_ERRORS }),
        )
        .section(
            "Profiles",
            true,
            vec![
                Item::Menu {
                    key: "bevel_profile".into(),
                    label: "Profile".into(),
                    shown: title,
                    entries: profiles,
                    disabled: None,
                },
                // Spec: BV-Q02
                Item::Note("Linear and Smooth take Segments 1, 2, 3, 4 or 8 (1 uses the sampled shape). Other profiles: Segments 1 follows the profile's own points; more spreads that many rings evenly along it.".into()),
            ],
        )
        .section(
            "Content Browse",
            true,
            vec![Item::Custom(std::rc::Rc::new(|app: &mut Operandi, ui: &mut Ui| {
                app.profile_browser_panel(ui)
            }))],
        )
        .section(
            "Tool States",
            true,
            vec![
                Item::Menu {
                    key: "bevel_recipe".into(),
                    label: "Tool State".into(),
                    shown: current.clone().unwrap_or_else(|| "None".into()),
                    entries: states,
                    disabled: None,
                },
                Item::Field(Box::new(tf::draft(STATE_NAME, "Name", ""))),
                Item::Buttons(vec![
                    tf::Button::run("Save", move |app| {
                        let n = name(app);
                        app.run(Command::BevelStateSave(n))
                    }),
                    tf::Button::run("Rename", move |app| {
                        let n = name(app);
                        app.run(Command::BevelStateRename(n))
                    })
                    .enabled_if(some, "Choose a saved state first"),
                    tf::Button::command("Delete", Command::BevelStateDelete).enabled_if(some, "Choose a saved state first"),
                    tf::Button::run(
                        "Reset Tool State",
                        confirmed(|app| app.run(Command::ResetBevelState)),
                    )
                    .enabled_if(some, "Choose a saved state first"),
                ]),
            ],
        )
        .buttons(vec![tf::Button::command(
            "Reset Tool Attributes",
            Command::ResetBevel,
        )]);
    }
}

/// The Tool State name field's key.
const STATE_NAME: &str = "bevel_state_name";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recipes_restart_validate_versions_and_preserve_existing_files_on_failure() {
        let directory = std::env::temp_dir().join(format!(
            "operandi-bevel-recipes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("bevel-recipes.json");
        let mut app = Operandi::empty();
        app.editor.bevel_states.insert(
            "Original".into(),
            BevelRecipe {
                shift: 0.2,
                inset: 0.1,
                grouped: false,
                options: BevelOptions {
                    segments: 3,
                    uvs: BevelUvs::V,
                    shift_range: 0.03,
                    inset_range: -0.02,
                    falloff: BevelFalloff::Vertex,
                    keep_aspect: false,
                    ..Default::default()
                },
            },
        );
        app.editor.bevel_state = Some("Original".into());
        app.editor.bevel_profile = Some(operandi_core::ProfileShape::Smooth.into());
        app.save_bevel_recipes_at(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mut restarted = Operandi::empty();
        let scene = restarted.editor.scene.clone();
        restarted.load_bevel_recipes_at(&path);
        assert_eq!(restarted.editor.bevel_states, app.editor.bevel_states);
        assert_eq!(restarted.editor.bevel_state, app.editor.bevel_state);
        assert_eq!(restarted.editor.bevel_profile, None);
        assert_eq!(restarted.editor.scene, scene);
        assert!(restarted.editor.history.undo.is_empty());
        // A stale staging file fails safely; it cannot truncate a valid library.
        let temp = path.with_extension(format!("tmp-{}", std::process::id()));
        std::fs::write(&temp, b"occupied").unwrap();
        assert!(app.save_bevel_recipes_at(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(std::fs::read(&temp).unwrap(), b"occupied");
        let recipe = app.editor.bevel_states["Original"].clone();
        for index in 0..1024 {
            app.editor
                .bevel_states
                .insert(format!("Extra {index}"), recipe.clone());
        }
        assert_eq!(
            app.save_bevel_recipes_at(&path).unwrap_err(),
            "Bevel recipe library exceeds size limit"
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(std::fs::read(&temp).unwrap(), b"occupied");
        let mut invalid: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        invalid["version"] = 2.into();
        std::fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        let before = restarted.editor.clone();
        restarted.load_bevel_recipes_at(&path);
        assert!(restarted.editor == before);
        assert!(restarted.status.contains("retained on disk"));
        std::fs::remove_dir_all(directory).unwrap();
    }
}
