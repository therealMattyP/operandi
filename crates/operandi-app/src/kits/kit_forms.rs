//! A kit's own forms in Operandi's menus, toolbox, toolbars and pies
//! (`[[form]]`, docs/KITS.md; UIC-214, UIC-216, UIC-221).
//!
//! The form store has a layer for kits between the shipped forms and the
//! person's copies. Reading the Kits folder fills the whole layer again
//! from the kits that are on, so turning a kit off takes its forms, slots
//! and tabs away without knowing what they were. "Show in Operandi's
//! panels and menus" (Kit Manager) leaves a kit's additions out while the
//! kit itself stays on.
use crate::Operandi;
use crate::form::command_form::{Control, End, Form, FormRef, KitForm, Style};
use crate::pie_menu::{Entry, Pie, SLOTS};
use crate::toolbox::ToolSet;
use operandi_core::kit_folder::{FoundKit, KitState};
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_interface::FormDecl;
use std::collections::BTreeSet;
use std::path::Path;

/// Turns a kit's additions to Operandi's panels and menus on or off.
pub(crate) const SHOW: &str = "operandi.kit.showInInterface";

/// A toolbox tab a kit adds: its form, its name and its tool set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KitTab {
    pub form: String,
    pub label: String,
    pub set: ToolSet,
}

/// What every form id of kit `kit` starts with.
fn id_prefix(kit: &str) -> String {
    format!("kit.{kit}.")
}

/// Why a kit's form can't have `controls`, inline forms included.
fn refused_control(controls: &[Control]) -> Option<&'static str> {
    controls.iter().find_map(|c| {
        if c.key_equivalent.is_some() {
            // The macOS menu bar would take the key from whatever has it.
            return Some("keyEquivalent is Operandi's own; add the key with [[keymap]]");
        }
        match &c.form {
            Some(FormRef::Inline(inner)) => refused_control(&inner.controls),
            _ => None,
        }
    })
}

/// Reads and checks one `[[form]]` file of kit `kit` in `dir`.
fn read_form(dir: &Path, kit: &str, decl: &FormDecl) -> Result<Form, String> {
    let text = std::fs::read_to_string(dir.join(&decl.file)).map_err(|e| e.to_string())?;
    let form = Form::parse(&text)?;
    let prefix = id_prefix(kit);
    if form.id.len() <= prefix.len() || !form.id.starts_with(&prefix) {
        return Err(format!("its id \"{}\" must start with {prefix}", form.id));
    }
    if form.slot.is_some() && decl.tab.is_some() {
        return Err("it can be a tab or sit in a slot, not both".into());
    }
    match refused_control(&form.controls) {
        Some(why) => Err(why.into()),
        None => Ok(form),
    }
}

/// The tab `decl` asks for, showing `form`.
fn read_tab(decl: &FormDecl, form: &str) -> Result<Option<KitTab>, String> {
    let Some(label) = &decl.tab else {
        return Ok(None);
    };
    let set = match &decl.tool_set {
        None => ToolSet::Model,
        Some(name) => ToolSet::named(name)
            .ok_or_else(|| format!("tool_set \"{name}\" isn't one of the tool sets"))?,
    };
    Ok(Some(KitTab {
        form: form.to_owned(),
        label: label.trim().to_owned(),
        set,
    }))
}

/// Whether the kit has anything the "show" switch hides.
pub(crate) fn adds_to_interface(m: &KitManifest) -> bool {
    !(m.forms.is_empty() && m.keymaps.is_empty() && m.properties.is_empty())
}

/// The kits whose additions show: on, and not hidden by the person.
pub(crate) fn showing<'a>(
    found: &'a [FoundKit],
    state: &'a KitState,
) -> impl Iterator<Item = (&'a FoundKit, &'a KitManifest)> {
    found.iter().filter_map(|kit| {
        let manifest = kit.manifest.as_ref().ok()?;
        let shows = state.is_on(kit) && !state.hidden_interface.contains(&manifest.kit.id);
        shows.then_some((kit, manifest))
    })
}

impl Operandi {
    /// Fills the kit layer again from the kits that are on. Returns what
    /// couldn't be shown, as (kit id, problem).
    pub(crate) fn sync_kit_forms(
        &mut self,
        found: &[FoundKit],
        state: &KitState,
    ) -> Vec<(String, String)> {
        let open_tab = self.tab_key(self.category);
        let mut problems = Vec::new();
        let mut forms: Vec<KitForm> = Vec::new();
        let mut tabs = Vec::new();
        for (kit, manifest) in showing(found, state) {
            let id = &manifest.kit.id;
            for decl in &manifest.forms {
                let read = read_form(&kit.dir, id, decl).and_then(|form| {
                    if forms.iter().any(|f| f.form.id == form.id) {
                        return Err(format!("another of its forms has the id {}", form.id));
                    }
                    Ok((read_tab(decl, &form.id)?, form))
                });
                match read {
                    Ok((tab, mut form)) => {
                        let pictures = super::kit_icons::resolve(&kit.dir, &mut form.controls);
                        problems.extend(
                            pictures
                                .into_iter()
                                .map(|why| (id.clone(), format!("Form {}: {why}", decl.file))),
                        );
                        tabs.extend(tab);
                        forms.push(KitForm {
                            kit: id.clone(),
                            kit_name: manifest.kit.name.clone(),
                            form,
                        });
                    }
                    Err(why) => problems.push((id.clone(), format!("Form {}: {why}", decl.file))),
                }
            }
        }
        // A picture may have changed since it was last drawn.
        self.forget_icons();
        super::kit_ui::forget_icons();
        problems.extend(self.drop_unknown_slots(&mut forms));
        self.forms
            .set_kit_forms(forms, state.hidden_interface.clone());
        problems.extend(self.full_pies());
        self.kit_ui.tabs = tabs;
        // A tab is known by its place in a list that may just have changed:
        // stay on the open one, or on the set's first when it went.
        if let Some(tab) = self
            .tab_named(&open_tab)
            .or_else(|| self.layouts.tool_set.first_category())
        {
            self.category = tab;
        }
        problems
    }

    /// Takes away the slots that name neither one of Operandi's forms nor
    /// one of the kit's own: a kit doesn't reach into another kit's.
    fn drop_unknown_slots(&self, forms: &mut [KitForm]) -> Vec<(String, String)> {
        let own: BTreeSet<(String, String)> = forms
            .iter()
            .map(|f| (f.kit.clone(), f.form.id.clone()))
            .collect();
        let mut problems = Vec::new();
        for KitForm { kit, form, .. } in forms {
            let Some(target) = form.slot.as_ref().map(|s| s.form.clone()) else {
                continue;
            };
            if !self.forms.is_operandis(&target) && !own.contains(&(kit.clone(), target.clone())) {
                form.slot = None;
                problems.push((
                    kit.clone(),
                    format!(
                        "Form {}: its slot names {target}, which isn't one of Operandi's forms or this kit's",
                        form.id
                    ),
                ));
            }
        }
        problems
    }

    /// Entries for pies that have no room for them.
    fn full_pies(&self) -> Vec<(String, String)> {
        let mut problems = Vec::new();
        let pies: BTreeSet<&str> = self
            .forms
            .kit_forms()
            .filter_map(|f| f.form.slot.as_ref())
            .map(|slot| slot.form.as_str())
            .collect();
        for id in pies {
            if let Some(form) = self.forms.get(id).filter(|f| f.style == Style::Pie) {
                let mut pie = crate::pie_forms::pie_from_form(&self.forms, form);
                for (kit, label) in self.add_kit_slots(&mut pie) {
                    problems.push((
                        kit,
                        format!("The {} pie has no room left for {label}", pie.title),
                    ));
                }
            }
        }
        problems
    }

    /// Puts the kits' entries for `pie` in its empty places, in order.
    /// Entries already there never move: people learn a pie by direction
    /// (UIC-309). Returns what didn't fit, as (kit id, label).
    pub(crate) fn add_kit_slots(&self, pie: &mut Pie) -> Vec<(String, String)> {
        let mut left_out = Vec::new();
        for at in [End::Head, End::Tail] {
            for form in self.forms.slotted(&pie.name, at) {
                let Some(kit) = self.forms.kit_form(&form.id) else {
                    // A person puts entries straight in the pie.
                    continue;
                };
                for control in &form.controls {
                    let Some(entry) = crate::pie_forms::slot_entry(&self.forms, control) else {
                        continue;
                    };
                    if let Err(entry) = put_in_pie(pie, entry) {
                        left_out.push((kit.kit.clone(), entry.label));
                    }
                }
            }
        }
        left_out
    }

    /// `operandi.kit.showInInterface` and `operandi.kit.keyOn`.
    pub(crate) fn kit_interface_command(&mut self, name: &str, rest: &str) {
        let result = if name == SHOW {
            self.show_kit_in_interface(rest)
        } else {
            self.turn_kit_key(rest)
        };
        match result {
            Ok(message) => self.status = message,
            Err(message) => {
                self.last_failure = Some(message.clone());
                self.status = message;
            }
        }
    }

    /// `operandi.kit.showInInterface id: show:`.
    fn show_kit_in_interface(&mut self, rest: &str) -> Result<String, String> {
        let words = crate::command::tokens(rest).map_err(str::to_owned)?;
        let args = operandi_core::command_args::bind(SHOW, &words, &["id", "show"])?;
        let id = args[0].map(str::trim).unwrap_or_default().to_owned();
        let show = args[1].is_none_or(|v| v.eq_ignore_ascii_case("true"));
        self.change_kit_state(&id, |state| {
            if show {
                state.hidden_interface.remove(&id);
            } else {
                state.hidden_interface.insert(id.clone());
            }
        })?;
        Ok(if show {
            format!("{id} shows in Operandi's panels and menus")
        } else {
            format!("{id} no longer shows in Operandi's panels and menus; its commands still work")
        })
    }

    /// Changes what `kits.toml` says about installed kit `id`, and shows
    /// the result.
    pub(super) fn change_kit_state(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut KitState),
    ) -> Result<(), String> {
        let paths = self.environment.paths();
        let found =
            operandi_core::kit_folder::discover_all(&paths.kits(), paths.bundled_kits().as_deref());
        if !found.iter().any(|kit| kit.id() == id) {
            return Err(format!("There is no kit {id}"));
        }
        let path = paths.kit_state();
        let mut state = KitState::read(&path);
        change(&mut state);
        state.write(&path)?;
        self.reload_kits();
        Ok(())
    }
}

/// Puts `entry` in the pie's first empty place, or gives it back.
fn put_in_pie(pie: &mut Pie, entry: Entry) -> Result<(), Entry> {
    if let Some(place) = pie.entries.iter_mut().find(|e| e.is_none()) {
        *place = Some(entry);
    } else if pie.entries.len() < SLOTS {
        pie.entries.push(Some(entry));
    } else {
        return Err(entry);
    }
    Ok(())
}
