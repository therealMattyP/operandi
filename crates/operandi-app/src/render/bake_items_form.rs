//! The settings of the bake item picked in the Bake Items panel, on the
//! shared form rows (UIC-125): its three lists, where it looks for other
//! meshes, the picture and the files. A texture bake item has textures for
//! outputs, and no picture or file settings: its textures say those.
//!
//! The rows edit a copy of the item. A copy that differs becomes one
//! `operandi.bake.item.set` line with the changed settings once nothing is
//! being typed, so a typed value commits on Enter, Tab or a click elsewhere
//! and Esc drops it (UIC-51).
use super::bake_items_panel::{BakeItemsPanel, id_list};
use super::pass_group_tree_ui::ItemsDrag;
use crate::form::Unit;
use crate::form::rows;
use crate::unavailable::{Gate, unless};
use crate::*;
use operandi_core::bake_items::checks::{BakeProblem, bake_problems};
use operandi_core::bake_items::commands::is_image_map;
use operandi_core::bake_items::{
    BakeFormat, BakeItem, BakeKind, FIRST_TILE, LAST_TILE, TANGENT_NORMAL,
};
use operandi_core::evaluate::Purpose;
use operandi_core::shader_tree::NodeKind;
use operandi_files::MAX_TEXTURE_SIDE;
use std::collections::BTreeSet;

/// The farthest Distance the field takes, in metres.
const MAX_DISTANCE: f64 = 1e9;

/// The tangent normal's place among the output rows; no Shader Tree layer
/// has this id.
const TANGENT_NORMAL_ROW: u64 = u64::MAX;
const TANGENT_NORMAL_TIP: &str = "A normal map for the UV map baked into: red along U, green \
     along V (up), blue out of the surface. Moving or turning the meshes together doesn't \
     change it";

/// An edit in the form that isn't a command yet.
pub(crate) struct Draft {
    /// The scene's item it started from; a change from elsewhere (an undo)
    /// drops the draft.
    base: BakeItem,
    edited: BakeItem,
}

/// What the form reads from the whole scene. Reading it takes a pass over
/// every mesh, so it is kept until something changes.
pub(crate) struct Facts {
    /// The editor's revision, the item, and whether its folder is missing.
    key: (u64, u64, bool),
    pub(crate) problems: Vec<BakeProblem>,
    uv_maps: Vec<String>,
    morph_maps: Vec<String>,
}

/// A value for a command line.
pub(super) fn arg(text: &str) -> String {
    format!("{{{}}}", text.replace(['{', '}'], ""))
}

/// The settings that differ, as `operandi.bake.item.set` takes them.
fn changes(from: &BakeItem, to: &BakeItem) -> String {
    let mut line = String::new();
    let mut add = |key: &str, differs: bool, value: String| {
        if differs {
            line += &format!(" {key}:{value}");
        }
    };
    add("name", from.name != to.name, arg(&to.name));
    add("uvMap", from.uv_map != to.uv_map, arg(&to.uv_map));
    add("cage", from.cage != to.cage, arg(&to.cage));
    add("pattern", from.pattern != to.pattern, arg(&to.pattern));
    add("folder", from.folder != to.folder, arg(&to.folder));
    add("format", from.format != to.format, arg(to.format.label()));
    add(
        "distance",
        from.distance != to.distance,
        to.distance.to_string(),
    );
    for (key, a, b) in [
        ("fromSource", from.from_source, to.from_source),
        ("hiddenTargets", from.hidden_targets, to.hidden_targets),
        ("hiddenSources", from.hidden_sources, to.hidden_sources),
        ("hiddenOutputs", from.hidden_outputs, to.hidden_outputs),
        ("tangentNormal", from.tangent_normal, to.tangent_normal),
        ("save", from.save, to.save),
        ("udim", from.udim, to.udim),
    ] {
        add(key, a != b, b.to_string());
    }
    for (key, a, b) in [
        ("width", from.width, to.width),
        ("height", from.height, to.height),
        ("udimStart", from.udim_start, to.udim_start),
        ("udimEnd", from.udim_end, to.udim_end),
    ] {
        add(key, a != b, b.to_string());
    }
    line
}

/// One of an item's two lists of meshes.
#[derive(Clone, Copy)]
struct MeshList {
    /// Its name in `operandi.bake.item.link`.
    key: &'static str,
    label: &'static str,
    /// Shown when the list is empty: what is used then.
    empty: &'static str,
}

const TARGETS: MeshList = MeshList {
    key: "targets",
    label: "Bake Into",
    empty: "Every mesh with the UV map",
};
const SOURCES: MeshList = MeshList {
    key: "sources",
    label: "Bake From",
    empty: "Every mesh without the UV map",
};

/// How a click changes a list: Alt replaces it, Ctrl or Cmd takes out.
fn link_mode(m: egui::Modifiers) -> (&'static str, &'static str) {
    if m.alt {
        ("set", "Set to")
    } else if m.ctrl || m.command {
        ("remove", "Remove")
    } else {
        ("add", "Add")
    }
}

/// The rows of one list: each entry's name with a × that takes it out, or
/// `empty`. Returns the entry to take out and the rows' rect.
fn link_rows(
    ui: &mut Ui,
    label: &str,
    entries: &[(u64, String)],
    empty: &str,
) -> (Option<u64>, Rect) {
    let top = ui.cursor().min;
    let mut out = None;
    if entries.is_empty() {
        rows::value(ui, label, empty);
    }
    for (k, (id, name)) in entries.iter().enumerate() {
        ui.push_id(id, |ui| {
            rows::row(ui, if k == 0 { label } else { "" }, |ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Take it out of the list")
                    .clicked()
                {
                    out = Some(*id);
                }
                ui.add(egui::Label::new(name).truncate());
            });
        });
    }
    let bottom = pos2(ui.max_rect().right(), ui.cursor().top());
    (out, Rect::from_min_max(top, bottom))
}

impl Operandi {
    /// The picked item's problems and settings.
    pub(super) fn bake_item_form(&mut self, ui: &mut Ui, panel: &mut BakeItemsPanel) {
        let picked = panel.picked.last().copied();
        if panel
            .draft
            .as_ref()
            .is_some_and(|d| Some(d.base.id) != picked)
        {
            self.commit_bake_draft(panel);
        }
        let Some(item) = picked.and_then(|id| self.editor.scene.bake_item(id).cloned()) else {
            rows::note(ui, "Pick a bake item above to see its settings.");
            return;
        };
        self.read_bake_facts(ui, panel, &item);
        let Some(facts) = &panel.facts else {
            return;
        };
        for problem in &facts.problems {
            let colour = match problem.stops {
                true => ui.visuals().error_fg_color,
                false => ui.visuals().warn_fg_color,
            };
            ui.add(egui::Label::new(RichText::new(&problem.text).color(colour)).wrap());
        }
        let mut edited = match panel.draft.take() {
            Some(d) if d.base == item => d.edited,
            _ => item.clone(),
        };
        ui.spacing_mut().item_spacing.y = 2.;
        // A value being typed or dragged isn't a command yet.
        let mut busy = false;
        let mut browse = false;
        let mut note = |r: Response| busy |= r.has_focus() || r.dragged();
        ui.push_id(item.id, |ui| {
            let tip = "The bake item's name";
            note(rows::text_d(ui, "Name", &mut edited.name, &item.name, tip));
            if edited.kind == BakeKind::Textures {
                self.bake_texture_rows(ui, &edited);
            }
            self.bake_into_rows(ui, &mut edited, facts, &mut note);
            self.bake_from_rows(ui, &mut edited, facts, &mut note);
            if edited.kind == BakeKind::Outputs {
                self.bake_output_rows(ui, &mut edited);
                picture_rows(ui, &mut edited, &mut note);
                browse = self.bake_file_rows(ui, &mut edited, &mut note);
            }
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        let folder_request = browse.then(|| (edited.id, edited.folder.clone()));
        if edited != item {
            panel.draft = Some(Draft { base: item, edited });
            // Browse accepts the pending text (UIC-51) before the picker
            // can change the scene and invalidate the draft.
            if !busy || browse {
                self.commit_bake_draft(panel);
            }
        }
        if let Some((id, folder)) = folder_request {
            self.browse_bake_folder(id, folder);
        }
    }

    /// Runs the form's waiting edit as one line.
    pub(super) fn commit_bake_draft(&mut self, panel: &mut BakeItemsPanel) {
        let Some(Draft { base, edited }) = panel.draft.take() else {
            return;
        };
        if self.editor.scene.bake_item(base.id) == Some(&base) {
            let changes = changes(&base, &edited);
            self.execute(&format!("operandi.bake.item.set item:{}{changes}", base.id));
        }
    }

    /// Reads the scene for the form when something changed since the last
    /// time, but not in the middle of a drag.
    fn read_bake_facts(&self, ui: &Ui, panel: &mut BakeItemsPanel, item: &BakeItem) {
        let key = (
            self.editor.revision,
            item.id,
            item.missing_folder().is_some(),
        );
        let same_item = panel.facts.as_ref().is_some_and(|f| f.key.1 == item.id);
        if panel.facts.as_ref().is_some_and(|f| f.key == key)
            || same_item && ui.input(|i| i.pointer.any_down())
        {
            return;
        }
        let scene = self.editor.evaluated(Purpose::Final);
        let (mut uv_maps, mut morph_maps) = (BTreeSet::new(), BTreeSet::new());
        for mesh in scene.items.iter().filter(|i| i.is_mesh()).map(|i| &i.mesh) {
            uv_maps.extend(mesh.uv_maps.keys());
            morph_maps.extend(mesh.attributes.relative_morphs.keys());
        }
        let owned = |names: BTreeSet<&String>| names.into_iter().cloned().collect();
        panel.facts = Some(Facts {
            key,
            problems: bake_problems(&scene, item),
            uv_maps: owned(uv_maps),
            morph_maps: owned(morph_maps),
        });
    }

    fn bake_into_rows(
        &mut self,
        ui: &mut Ui,
        item: &mut BakeItem,
        facts: &Facts,
        note: &mut impl FnMut(Response),
    ) {
        rows::section_keyed(ui, "Bake Item Targets", "Bake Into", false, |ui| {
            if item.kind == BakeKind::Outputs {
                note(rows::text_pick_d(
                    ui,
                    "UV Map",
                    &mut item.uv_map,
                    "",
                    facts.uv_maps.clone(),
                    "The UV map that lays the pictures out",
                ));
            }
            self.mesh_list_rows(ui, item, TARGETS);
            rows::check_d(
                ui,
                "Bake Hidden Targets",
                &mut item.hidden_targets,
                false,
                "Bake into hidden meshes too",
            );
        });
    }

    fn bake_from_rows(
        &mut self,
        ui: &mut Ui,
        item: &mut BakeItem,
        facts: &Facts,
        note: &mut impl FnMut(Response),
    ) {
        rows::section_keyed(ui, "Bake Item Sources", "Bake from Source", false, |ui| {
            rows::check_d(
                ui,
                "Bake from Source",
                &mut item.from_source,
                false,
                "Bake how other meshes look, such as a detailed version, instead of the \
                 meshes' own look",
            );
            let why = unless(item.from_source, "Turn on Bake from Source first");
            ui.gated_ui(why, |ui| {
                self.mesh_list_rows(ui, item, SOURCES);
                note(rows::number_d(
                    ui,
                    "Distance",
                    &mut item.distance,
                    0.0,
                    Unit::Distance,
                    0.0..=MAX_DISTANCE,
                    "How far to look for the source meshes, above and below the surface",
                ));
                note(rows::text_pick_d(
                    ui,
                    "Cage",
                    &mut item.cage,
                    "",
                    facts.morph_maps.clone(),
                    "A morph map that says at each point how far and which way to look, \
                     instead of Distance",
                ));
                rows::check_d(
                    ui,
                    "Bake Hidden Sources",
                    &mut item.hidden_sources,
                    false,
                    "Bake from hidden meshes too",
                );
            });
        });
    }

    /// One mesh list with its Add Meshes button. Items dragged onto it
    /// join it.
    fn mesh_list_rows(&mut self, ui: &mut Ui, item: &BakeItem, list: MeshList) {
        let scene = &self.editor.scene;
        let ids = match list.key {
            "targets" => &item.targets,
            _ => &item.sources,
        };
        let meshes = scene.items.iter().filter(|i| ids.contains(&i.id));
        let entries: Vec<(u64, String)> = meshes.map(|i| (i.id, i.name.clone())).collect();
        let (out, rect) = link_rows(ui, list.label, &entries, list.empty);
        let link = format!("operandi.bake.item.link item:{} list:{}", item.id, list.key);
        if let Some(id) = out {
            self.execute(&format!("{link} mode:remove ids:{id}"));
        }
        let (mode, verb) = link_mode(ui.input(|i| i.modifiers));
        let popup = rows::popup_button(ui, list.key, "Add Meshes", |ui| {
            let mut from = None;
            for (word, name) in [
                ("selected", "Selected Meshes"),
                ("active", "Active Meshes"),
                ("inactive", "Inactive Meshes"),
            ] {
                let entry = ui.selectable_label(false, format!("{verb} {name}"));
                if entry.clicked() {
                    from = Some(word);
                }
            }
            from
        });
        popup.response.on_hover_text(
            "Add meshes to the list. Alt-click replaces the list with them, Ctrl-click \
             takes them out. Items can also be dragged here from the Items list",
        );
        if let Some(from) = popup.inner {
            self.execute(&format!("{link} mode:{mode} from:{from}"));
        }
        if ui.is_enabled()
            && let Some(dropped) = dropped_items(ui, rect)
        {
            let scene = &self.editor.scene;
            let is_mesh = |id: &u64| scene.item(*id).is_some_and(|i| i.is_mesh());
            let meshes: Vec<u64> = dropped.into_iter().filter(is_mesh).collect();
            if meshes.is_empty() {
                self.status = "Only meshes can be baked".into();
            } else {
                self.execute(&format!("{link} mode:add ids:{}", id_list(&meshes)));
            }
        }
    }

    /// The textures of a texture bake item, picked among the Shader Tree's
    /// Image Map layers.
    fn bake_texture_rows(&mut self, ui: &mut Ui, item: &BakeItem) {
        rows::section_keyed(ui, "Bake Item Textures", "Textures", false, |ui| {
            let layers = self.editor.scene.shader_tree.nodes.iter();
            let textures: Vec<(u64, String)> = layers
                .filter(|n| is_image_map(n))
                .map(|n| {
                    let effect = match &n.kind {
                        NodeKind::Texture(t) => t.effect.label(),
                        _ => "",
                    };
                    (n.id, format!("{} ({effect})", n.name))
                })
                .collect();
            let listed = |id: &u64| item.textures.contains(id);
            let entries = textures.iter().filter(|(id, _)| listed(id)).cloned();
            let entries: Vec<_> = entries.collect();
            let (out, _) = link_rows(ui, "Textures", &entries, "None");
            let why = unless(
                !textures.is_empty(),
                "The Shader Tree has no Image Map textures",
            );
            let mut clicked = None;
            ui.gated_ui(why, |ui| {
                let popup = rows::popup_button(ui, "textures", "Add Textures", |ui| {
                    let mut clicked = None;
                    for (id, name) in &textures {
                        if ui.selectable_label(listed(id), name).clicked() {
                            clicked = Some(*id);
                        }
                    }
                    clicked
                });
                popup.response.on_hover_text(
                    "Pick the textures to bake into; picking one again takes it out. A \
                     texture's Effect says what is baked: Normal, Object Normal or \
                     Displacement. Its image gives the size and its Texture Locator the UV map",
                );
                clicked = popup.inner;
            });
            if let Some(id) = out.or(clicked) {
                let mode = if listed(&id) { "remove" } else { "add" };
                self.execute(&format!(
                    "operandi.bake.item.link item:{} list:textures mode:{mode} ids:{id}",
                    item.id
                ));
            }
        });
    }

    fn bake_output_rows(&mut self, ui: &mut Ui, item: &mut BakeItem) {
        rows::section_keyed(ui, "Bake Item Outputs", "Render Outputs", false, |ui| {
            let is_output = |kind: &NodeKind| matches!(kind, NodeKind::RenderOutput(_));
            let nodes = self.editor.scene.shader_tree.nodes.iter();
            let mut outputs: Vec<(u64, String)> = nodes
                .filter(|n| is_output(&n.kind))
                .map(|n| (n.id, n.name.clone()))
                .collect();
            outputs.push((TANGENT_NORMAL_ROW, TANGENT_NORMAL.into()));
            let listed = |id: &u64| match *id {
                TANGENT_NORMAL_ROW => item.tangent_normal,
                _ => item.outputs.contains(id),
            };
            let entries: Vec<_> = outputs
                .iter()
                .filter(|(id, _)| listed(id))
                .cloned()
                .collect();
            let (out, _) = link_rows(ui, "Outputs", &entries, "Every enabled render output");
            let popup = rows::popup_button(ui, "outputs", "Add Render Outputs", |ui| {
                let mut clicked = None;
                for (id, name) in &outputs {
                    let mut entry = ui.selectable_label(listed(id), name);
                    if *id == TANGENT_NORMAL_ROW {
                        entry = entry.on_hover_text(TANGENT_NORMAL_TIP);
                    }
                    if entry.clicked() {
                        clicked = Some(*id);
                    }
                }
                clicked
            });
            popup
                .response
                .on_hover_text("Pick the render outputs to bake; picking one again takes it out");
            let changed = out.or(popup.inner);
            if changed == Some(TANGENT_NORMAL_ROW) {
                item.tangent_normal = !item.tangent_normal;
            } else if let Some(id) = changed {
                let mode = if listed(&id) { "remove" } else { "add" };
                self.execute(&format!(
                    "operandi.bake.item.link item:{} list:outputs mode:{mode} ids:{id}",
                    item.id
                ));
            }
            rows::check_d(
                ui,
                "Bake Hidden Outputs",
                &mut item.hidden_outputs,
                false,
                "Bake listed render outputs that are switched off too",
            );
        });
    }

    fn bake_file_rows(
        &mut self,
        ui: &mut Ui,
        item: &mut BakeItem,
        note: &mut impl FnMut(Response),
    ) -> bool {
        let mut browse = false;
        rows::section_keyed(ui, "Bake Item Files", "Files", false, |ui| {
            rows::check_d(
                ui,
                "Save to File",
                &mut item.save,
                false,
                "Write the pictures to disk. Off, they only go to the Render window",
            );
            ui.gated_ui(unless(item.save, "Turn on Save to File first"), |ui| {
                note(rows::text_d(
                    ui,
                    "File Name",
                    &mut item.pattern,
                    "",
                    "Without the extension. <output> becomes the render output's name, <FFFF> \
                     the frame number, <pass> the render pass; a part in [ ] is left out when \
                     it doesn't apply. UDIM tiles add their number at the end",
                ));
                note(rows::text_d(
                    ui,
                    "Folder",
                    &mut item.folder,
                    "",
                    "Where the pictures are saved. Files with the same name are replaced",
                ));
                browse = rows::button(ui, "Browse…")
                    .on_hover_text("Pick the folder the pictures are saved in")
                    .clicked();
                let formats = BakeFormat::ALL.map(|f| (f, f.label()));
                rows::choice_d(
                    ui,
                    "Format",
                    &mut item.format,
                    &BakeFormat::default(),
                    &formats,
                    "The pictures' file type. OpenEXR Multilayer puts every output in one file",
                );
            });
        });
        browse
    }

    fn browse_bake_folder(&mut self, item: u64, folder: String) {
        let request = crate::file_chooser::Choose::Folder {
            folder: folder.into(),
            title: "Bake Folder",
        };
        if !self.choose(request, crate::file_chooser::Purpose::BakeFolder(item)) {
            self.status = "No file panel is available; type the folder instead".into();
        }
    }

    pub(crate) fn bake_folder_chosen(&mut self, item: u64, folder: &std::path::Path) {
        self.execute(&format!(
            "operandi.bake.item.set item:{item} folder:{}",
            arg(&folder.to_string_lossy())
        ));
    }
}

fn picture_rows(ui: &mut Ui, item: &mut BakeItem, note: &mut impl FnMut(Response)) {
    let new = BakeItem::default();
    rows::section_keyed(ui, "Bake Item Picture", "Picture", false, |ui| {
        let sizes = 1..=MAX_TEXTURE_SIDE;
        let mut number = |ui: &mut Ui, label, value: &mut u32, default, range, tip| {
            let r = rows::number_d(ui, label, value, default, Unit::Count, range, tip);
            note(r);
        };
        let tip = "The pictures' width in pixels";
        number(ui, "Width", &mut item.width, new.width, sizes.clone(), tip);
        let tip = "The pictures' height in pixels";
        number(ui, "Height", &mut item.height, new.height, sizes, tip);
        rows::check_d(
            ui,
            "UDIM",
            &mut item.udim,
            false,
            "Bake a picture for each UV tile from First Tile to Last Tile",
        );
        ui.gated_ui(unless(item.udim, "Turn on UDIM first"), |ui| {
            let tiles = FIRST_TILE..=LAST_TILE;
            let tip = "The first UV tile baked; 1001 is U and V 0 to 1";
            let first = &mut item.udim_start;
            number(ui, "First Tile", first, FIRST_TILE, tiles.clone(), tip);
            let tip = "The last UV tile baked";
            number(ui, "Last Tile", &mut item.udim_end, FIRST_TILE, tiles, tip);
        });
    });
}

/// Items let go over `rect` this frame, which is outlined while they are
/// dragged over it.
fn dropped_items(ui: &Ui, rect: Rect) -> Option<Vec<u64>> {
    let ctx = ui.ctx();
    let pos = ctx.pointer_latest_pos()?;
    let over = rect.contains(pos) && ui.clip_rect().contains(pos);
    if !over || !egui::DragAndDrop::has_payload_of_type::<ItemsDrag>(ctx) {
        return None;
    }
    ui.painter().rect_stroke(
        rect,
        2.,
        egui::Stroke::new(1.5_f32, crate::theme::orange()),
        egui::StrokeKind::Inside,
    );
    if !ctx.input(|i| i.pointer.any_released()) {
        return None;
    }
    egui::DragAndDrop::take_payload::<ItemsDrag>(ctx).map(|drag| drag.0.clone())
}
