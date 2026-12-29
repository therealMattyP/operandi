//! The Import Structure panel (docs/KITS.md, "Choosing parts"): the tree
//! of a file an importer with `structure = true` is about to bring in,
//! with a check box per row, so the person picks the parts first. Operandi
//! draws it from the kit's data (KIT-4); it is Operandi's own panel, not
//! one a kit declares.
//!
//! The flow (kit_import_ui.rs): File > Import → the importer's options
//! dialog → `structure` runs behind the progress window → this panel opens
//! (or comes to the front) with the tree → **Import** runs the import with
//! the parts left on as the option `include`, behind the progress window
//! again. The options stay a dialog of their own: a dialog holds only its
//! form and buttons (UIC-82), and this panel is a list (UIC-130).
//!
//! Built with the shared tree list (UIC-130): a check-box state column
//! (UIC-50 boxes; click and sweep as UIC-138, an assembly mixed when its
//! parts differ), Name with the assembly and mesh icons (repeated parts in
//! italic, as their Mesh Instances will be, UIC-141), and value columns
//! for copies and faces. Two tool rows (UIC-132): the file and its
//! options with the "x of y parts" count, then Import (the main control)
//! and Cancel, None, All and the funnel (UIC-40).
use crate::kit_import_ui::Destination;
use crate::tree_list::{
    Cell, Column, Heading, NameStyle, RowIcon, Selected, Side, TreeEvent, TreeHooks, TreeRow,
    TreeSpec, TreeState,
};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::kit_import::{KitImporter, OptionValues};
use operandi_core::kit_structure::{Check, INCLUDE_OPTION, KitStructure, NodeKind, Picks};
use std::path::PathBuf;

// Columns: the check box, Name (1), copies and faces.
const CHECK: usize = 0;
const COPIES: usize = 2;
const FACES: usize = 3;

/// The panel's list (UIC-130).
pub(crate) fn structure_spec() -> TreeSpec {
    TreeSpec {
        id: "import-structure-tree",
        columns: vec![
            Column::state(
                Heading::Check,
                "Import this part (or everything in this assembly)",
            ),
            Column::name(),
            Column::value("×", 34., "How often this part is placed in the file"),
            Column::value("Faces", 56., "Faces of the part, as a rough size"),
        ],
        own_search: false,
        last_fills: false,
    }
}

/// A file waiting for its parts to be picked.
pub(crate) struct PendingImport {
    pub(crate) path: PathBuf,
    pub(crate) importer: KitImporter,
    /// The options OK'd in the dialog.
    pub(crate) options: OptionValues,
    pub(crate) to: Destination,
    pub(crate) tree: KitStructure,
    pub(crate) picks: Picks,
    /// Each row's disclosure (assemblies only).
    pub(crate) open: Vec<bool>,
    depths: Vec<usize>,
    /// The options as one line, for the tool row.
    summary: String,
}

impl PendingImport {
    pub(crate) fn new(
        path: PathBuf,
        importer: KitImporter,
        options: OptionValues,
        to: Destination,
        tree: KitStructure,
    ) -> Self {
        let picks = Picks::all(&tree);
        let mut depths = vec![0; tree.nodes.len()];
        for row in 0..tree.nodes.len() {
            depths[row] = picks.parent(row).map_or(0, |p| depths[p] + 1);
        }
        // Top-level assemblies open, deeper ones closed.
        let open = tree
            .nodes
            .iter()
            .zip(&depths)
            .map(|(n, d)| n.kind == NodeKind::Assembly && *d == 0)
            .collect();
        let summary = options_summary(&importer, &options);
        Self {
            path,
            importer,
            options,
            to,
            tree,
            picks,
            open,
            depths,
            summary,
        }
    }

    /// The rows shown: every row whose assemblies above are open, or every
    /// row while searching (the list filters them, keeping ancestors).
    pub(crate) fn rows(&self, searching: bool, picked: Option<usize>) -> Vec<TreeRow<usize>> {
        let columns = structure_spec().columns.len();
        let mut rows = Vec::new();
        let mut hidden_below: Option<usize> = None;
        for (i, node) in self.tree.nodes.iter().enumerate() {
            let depth = self.depths[i];
            if let Some(d) = hidden_below {
                if depth > d {
                    continue;
                }
                hidden_below = None;
            }
            let mut row = TreeRow::new(i, depth, node.name.clone(), columns);
            let assembly = node.kind == NodeKind::Assembly;
            if assembly && !self.picks.children(i).is_empty() {
                row.disclosure = Some(self.open[i] || searching);
                if !self.open[i] && !searching {
                    hidden_below = Some(depth);
                }
            }
            row.icon = RowIcon::Icon(if assembly {
                crate::icons::Icon::TreeGroup
            } else {
                crate::icons::Icon::TreeMesh
            });
            let check = self.picks.check(i);
            row.style = NameStyle {
                italic: !assembly && node.copies > 1,
                dimmed: check == Check::Off,
                ..Default::default()
            };
            row.selected = if picked == Some(i) {
                Selected::Primary
            } else {
                Selected::No
            };
            row.cells[CHECK] = Cell::Check {
                on: check == Check::On,
                mixed: check == Check::Mixed,
                tip: match (assembly, check) {
                    (true, Check::On) => "Leave out everything in this assembly".into(),
                    (true, _) => "Import everything in this assembly".into(),
                    (false, Check::On) => "Leave out this part".into(),
                    (false, _) => "Import this part".into(),
                },
            };
            if !assembly {
                row.cells[COPIES] = Cell::Custom;
                row.cells[FACES] = Cell::Custom;
            }
            rows.push(row);
        }
        rows
    }

    /// The options for the import: the dialog's, and `include` when some
    /// parts are off.
    pub(crate) fn import_options(&self) -> OptionValues {
        let mut options = self.options.clone();
        if let Some(ids) = self.picks.include(&self.tree) {
            options.insert(INCLUDE_OPTION.into(), serde_json::json!(ids));
        }
        options
    }

    /// One tree event: check boxes, sweeps, disclosure.
    pub(crate) fn event(&mut self, event: &TreeEvent<usize>) {
        match event {
            TreeEvent::Toggle { key, .. } => self.picks.toggle(*key),
            TreeEvent::Sweep { keys, on, .. } => {
                for &k in keys {
                    self.picks.set(k, *on);
                }
            }
            TreeEvent::Disclosure { key, subtree } => {
                let open = !self.open[*key];
                self.open[*key] = open;
                // UIC-37: Shift opens or closes the whole subtree.
                if *subtree {
                    let mut stack = self.picks.children(*key).to_vec();
                    while let Some(r) = stack.pop() {
                        self.open[r] = open;
                        stack.extend(self.picks.children(r));
                    }
                }
            }
            _ => {}
        }
    }
}

/// The options as the tool row shows them: "Geometry · Tolerance 0.05 mm
/// · SubD". Checks that are off are left out.
fn options_summary(importer: &KitImporter, options: &OptionValues) -> String {
    use crate::form::Unit;
    let mut parts = Vec::new();
    for f in &importer.options {
        let Some(v) = options.get(&f.key) else {
            continue;
        };
        let num = v.as_f64().unwrap_or(0.);
        let text = match f.kind.as_str() {
            "choice" => f.choices.get(v.as_u64().unwrap_or(0) as usize).cloned(),
            "check" => v.as_bool().unwrap_or(false).then(|| f.label.clone()),
            "distance" => Some(format!("{} {}", f.label, Unit::Distance.format(num))),
            "angle" => Some(format!(
                "{} {}",
                f.label,
                Unit::Angle.format(num.to_degrees())
            )),
            "percent" => Some(format!("{} {}", f.label, Unit::Percent.format(num * 100.))),
            "text" | "file" => Some(format!("{} {}", f.label, v.as_str().unwrap_or(""))),
            _ => Some(format!("{} {}", f.label, Unit::Scalar.format(num))),
        };
        parts.extend(text);
    }
    parts.join(" · ")
}

/// The panel's own state (not part of the document).
#[derive(Default)]
pub(crate) struct ImportStructure {
    pub(crate) pending: Option<PendingImport>,
    pub(crate) tree: TreeState<usize>,
    /// The row last clicked by name.
    picked: Option<usize>,
}

/// Draws the copies and faces cells.
struct Hooks<'a> {
    tree: &'a KitStructure,
}

impl TreeHooks<usize> for Hooks<'_> {
    fn cell(&mut self, ui: &mut Ui, column: usize, key: usize, rect: Rect) {
        let Some(node) = self.tree.nodes.get(key) else {
            return;
        };
        let text = match column {
            COPIES => node.copies.to_string(),
            FACES if node.faces > 0 => crate::defaults_preferences::thousands(node.faces),
            _ => return,
        };
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.text(
            pos2(rect.right() - 4., rect.center().y),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(11.),
            theme::text(),
        );
    }
}

impl Operandi {
    /// The tree of a file is read: show it in the panel (replacing what it
    /// showed) and bring the panel to the front.
    pub(crate) fn show_import_structure(
        &mut self,
        path: PathBuf,
        importer: KitImporter,
        options: OptionValues,
        to: Destination,
        tree: KitStructure,
    ) {
        let name = crate::preset_browser::folder_name(&path);
        let parts = tree.parts();
        self.import_structure.pending = Some(PendingImport::new(path, importer, options, to, tree));
        self.import_structure.tree = TreeState::default();
        self.import_structure.picked = None;
        if let Err(e) = self.reveal_registry_panel(panel_registry::PanelKind::ImportStructure) {
            self.status = format!("Import {name}: can't show the Import Structure panel: {e}");
            return;
        }
        self.status = format!("{name}: {parts} parts; pick them in Import Structure, then Import");
    }

    /// Import with the parts that are on; the panel empties.
    fn import_picked_parts(&mut self) {
        if self.kit_import_job.is_some() {
            self.status = "An import is still running; wait for it or cancel it".into();
            return;
        }
        let Some(pending) = self.import_structure.pending.take() else {
            return;
        };
        let options = pending.import_options();
        self.start_kit_import(&pending.path, pending.importer, options, pending.to);
    }

    /// Cancel: forget the file; nothing changed.
    fn cancel_picked_parts(&mut self) {
        if let Some(pending) = self.import_structure.pending.take() {
            let name = crate::preset_browser::folder_name(&pending.path);
            self.status = format!("Import {name} canceled; nothing changed");
        }
    }

    pub(crate) fn import_structure_panel(&mut self, ui: &mut Ui, _area: Rect) {
        let mut state = std::mem::take(&mut self.import_structure.tree);
        let no_file = "No file to import: choose one with File > Import";
        let (chosen, all) = self
            .import_structure
            .pending
            .as_ref()
            .map_or((0, 0), |p| p.picks.counts());
        // First tool row: the file, its options and the count.
        let (file, summary) = self
            .import_structure
            .pending
            .as_ref()
            .map(|p| {
                (
                    crate::preset_browser::folder_name(&p.path),
                    p.summary.clone(),
                )
            })
            .unwrap_or_default();
        tree_list::tool_row(ui, &mut state, false, |ui, side| match side {
            Side::Left => {
                if !file.is_empty() {
                    ui.label(RichText::new(&file).strong())
                        .on_hover_text(summary.as_str());
                    let weak = RichText::new(&summary).color(theme::weak_text());
                    ui.add(egui::Label::new(weak).truncate());
                }
            }
            Side::Right => {
                if all > 0 {
                    ui.label(format!("{chosen} of {all} parts"));
                }
            }
        });
        // Second: Import, then Cancel, None, All and the funnel.
        let pending = self.import_structure.pending.is_some();
        let busy = self.kit_import_job.is_some();
        let mut pressed: Option<&str> = None;
        tree_list::tool_row(ui, &mut state, true, |ui, side| match side {
            Side::Left => {
                let why = crate::unavailable::first([
                    crate::unavailable::unless(pending, no_file),
                    crate::unavailable::unless(!busy, "An import is running"),
                    crate::unavailable::unless(chosen > 0, "No parts are chosen"),
                ]);
                if ui
                    .gated(why, egui::Button::new("Import"))
                    .on_hover_text("Import the parts that are checked")
                    .clicked()
                {
                    pressed = Some("import");
                }
            }
            Side::Right => {
                let why = crate::unavailable::unless(pending, no_file);
                for (key, label, tip) in [
                    ("all", "All", "Check every part"),
                    ("none", "None", "Uncheck every part"),
                    (
                        "cancel",
                        "Cancel",
                        "Import nothing; the scene stays as it is",
                    ),
                ] {
                    if ui
                        .gated(why, egui::Button::new(label))
                        .on_hover_text(tip)
                        .clicked()
                    {
                        pressed = Some(key);
                    }
                }
            }
        });
        let spec = structure_spec();
        let searching = state.search.active();
        let picked = self.import_structure.picked;
        let rows = self
            .import_structure
            .pending
            .as_ref()
            .map(|p| p.rows(searching, picked))
            .unwrap_or_default();
        let empty = KitStructure {
            version: operandi_core::kit_structure::STRUCTURE_VERSION,
            name: String::new(),
            nodes: Vec::new(),
        };
        let mut editors = std::mem::take(&mut self.text_editors);
        let events = {
            let tree = self
                .import_structure
                .pending
                .as_ref()
                .map_or(&empty, |p| &p.tree);
            let mut hooks = Hooks { tree };
            tree_list::show(ui, &spec, &mut state, &rows, &mut hooks, &mut editors)
        };
        self.text_editors = editors;
        self.import_structure.tree = state;
        for event in &events {
            if let TreeEvent::Click { key, .. } = event {
                self.import_structure.picked = Some(*key);
            }
            if let Some(p) = &mut self.import_structure.pending {
                p.event(event);
            }
        }
        match pressed {
            Some("import") => self.import_picked_parts(),
            Some("cancel") => self.cancel_picked_parts(),
            Some(all) => {
                if let Some(p) = &mut self.import_structure.pending {
                    p.picks.set_all(all == "all");
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn importer() -> KitImporter {
        let text = "[kit]\nid = \"st\"\nname = \"St\"\nversion = \"1\"\napi_version = 2\n\
             licence = \"MIT\"\n[[importer]]\nlabel = \"St files\"\n\
             extensions = [\"st\"]\noutput = \"usda\"\nstructure = true\n\
             [importer.helper]\nany = \"h\"\n\
             [[importer.option]]\nkey = \"subd\"\nlabel = \"SubD\"\nkind = \"check\"\ndefault = true\n\
             [[importer.option]]\nkey = \"content\"\nlabel = \"Content\"\nkind = \"choice\"\n\
             choices = [\"Geometry\", \"Structure Only\"]\n";
        let m = operandi_core::kit_manifest::KitManifest::parse(text).unwrap();
        let d = &m.importers[0];
        KitImporter {
            kit_id: "st".into(),
            kit_name: "St".into(),
            kit_dir: PathBuf::new(),
            label: d.label.clone(),
            extensions: d.extensions.clone(),
            output: d.output.clone(),
            helper: PathBuf::new(),
            timeout: std::time::Duration::from_secs(1),
            options: d.options.clone(),
            structure: d.structure,
            structure_option: d.structure_option.clone(),
        }
    }

    fn pending() -> PendingImport {
        let tree = KitStructure::parse(
            r#"{"version":1,"name":"rig","nodes":[
            {"id":"b","name":"Bracket","kind":"part","copies":3,"faces":12},
            {"id":"l","name":"Leg","kind":"assembly"},
            {"id":"s","parent":"l","name":"Sub","kind":"assembly"},
            {"id":"f","parent":"s","name":"Foot","kind":"part"},
            {"id":"t","parent":"l","name":"Bolt","kind":"part"}]}"#,
        )
        .unwrap();
        let imp = importer();
        let options = imp.default_options();
        PendingImport::new(
            PathBuf::from("/x/rig.step"),
            imp,
            options,
            Destination::NewScene,
            tree,
        )
    }

    #[test]
    fn the_spec_has_the_shared_shape() {
        assert_eq!(structure_spec().check_shape(), Ok(()));
    }

    /// Top-level assemblies open; a closed one hides what's under it; a
    /// search shows everything.
    #[test]
    fn rows_follow_the_disclosures() {
        let mut p = pending();
        let names =
            |rows: &[TreeRow<usize>]| rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
        assert_eq!(
            names(&p.rows(false, None)),
            ["Bracket", "Leg", "Sub", "Bolt"]
        );
        p.event(&TreeEvent::Disclosure {
            key: 2,
            subtree: false,
        });
        assert_eq!(
            names(&p.rows(false, None)),
            ["Bracket", "Leg", "Sub", "Foot", "Bolt"]
        );
        p.event(&TreeEvent::Disclosure {
            key: 1,
            subtree: true,
        });
        assert_eq!(names(&p.rows(false, None)), ["Bracket", "Leg"]);
        assert_eq!(p.rows(true, None).len(), 5);
        let rows = p.rows(false, None);
        assert!(rows[0].style.italic, "a repeated part is in italic");
        assert_eq!(rows[0].cells[COPIES], Cell::Custom);
        assert_eq!(rows[1].cells[COPIES], Cell::Empty);
    }

    /// Unchecking a part makes its assemblies mixed; the import gets the
    /// rest as `include`; all checked sends no list.
    #[test]
    fn checks_reach_the_import_as_include() {
        let mut p = pending();
        assert!(p.import_options().get(INCLUDE_OPTION).is_none());
        assert_eq!(p.import_options()["subd"], serde_json::json!(true));
        p.event(&TreeEvent::Toggle {
            key: 3,
            column: CHECK,
            solo: false,
            add: false,
        });
        let rows = p.rows(true, None);
        assert_eq!(
            rows[1].cells[CHECK],
            Cell::Check {
                on: false,
                mixed: true,
                tip: "Import everything in this assembly".into()
            }
        );
        assert!(rows[3].style.dimmed, "an unchecked part is dimmed");
        assert_eq!(
            p.import_options()[INCLUDE_OPTION],
            serde_json::json!(["b", "t"])
        );
        // A sweep down the column sets every row it passed.
        p.event(&TreeEvent::Sweep {
            column: CHECK,
            keys: vec![0, 4],
            on: false,
        });
        assert_eq!(p.picks.counts(), (0, 3));
    }

    /// The whole flow in the app: File > Import of a kit file type with
    /// `structure = true` reads the tree, the panel comes to the front with
    /// its rows, and Import brings in the checked parts only.
    #[cfg(unix)]
    #[test]
    fn file_import_reads_the_tree_shows_the_panel_and_imports_the_picks() {
        use std::os::unix::fs::PermissionsExt;
        // Turning a kit on replaces the kit tables of the whole process.
        let _turn = crate::render_kit_tests::TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root =
            std::env::temp_dir().join(format!("operandi-structure-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (kit, data) = (root.join("pick_test"), root.join("data"));
        std::fs::create_dir_all(kit.join("bin")).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            kit.join("kit.toml"),
            "[kit]\nid = \"pick_test\"\nname = \"Pick Test\"\nversion = \"0.1.0\"\napi_version = 2\n\
             licence = \"GPL-3.0-or-later\"\n\n[[importer]]\nlabel = \"Pick files\"\n\
             extensions = [\"pickt\"]\noutput = \"ply\"\nstructure = true\n\n[importer.helper]\nany = \"bin/helper\"\n",
        )
        .unwrap();
        let helper = kit.join("bin/helper");
        std::fs::write(
            &helper,
            "#!/bin/sh\nif [ \"$1\" = structure ]; then\necho 'progress: 0.5 Reading the assembly'\n\
             cat > \"$3\" <<'END'\n{\"version\":1,\"name\":\"rig\",\"nodes\":[\
             {\"id\":\"a\",\"name\":\"Leg\",\"kind\":\"assembly\"},\
             {\"id\":\"f\",\"parent\":\"a\",\"name\":\"Foot\",\"kind\":\"part\",\"faces\":6},\
             {\"id\":\"b\",\"parent\":\"a\",\"name\":\"Bolt\",\"kind\":\"part\",\"copies\":4}]}\nEND\nexit 0\nfi\n\
             cp \"$OPERANDI_KIT_OPTIONS\" \"$OPERANDI_KIT_DIR/../../seen.json\"\n\
             cat > \"$3\" <<'END'\nply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\n\
             property float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n\
             0 0 0\n1 0 0\n0 1 0\n3 0 1 2\nEND\n",
        )
        .unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut a = Operandi::empty_at(data.clone());
        a.execute(&format!("operandi.kit.install path:\"{}\"", kit.display()));
        a.execute("operandi.kit.enable id:pick_test");
        let input = root.join("rig.pickt");
        std::fs::write(&input, "x").unwrap();
        let ctx = Context::default();
        let size = vec2(1400., 900.);
        let wait = |a: &mut Operandi, done: &dyn Fn(&Operandi) -> bool| {
            let started = std::time::Instant::now();
            while !done(a) && started.elapsed().as_secs() < 20 {
                let _ = crate::tests::draw(a, &ctx, size, vec![]);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        a.import_from_menu(&input, crate::import_into::ImportKinds::default(), None);
        assert!(
            a.kit_import_job.is_some(),
            "reading the tree runs in the background"
        );
        wait(&mut a, &|a| a.import_structure.pending.is_some());
        assert!(a.import_structure.pending.is_some(), "{}", a.status);
        assert!(a.status.contains("2 parts"), "{}", a.status);
        for _ in 0..3 {
            let _ = crate::tests::draw(&mut a, &ctx, size, vec![]);
        }
        // Its tab is in front of its group (headless, nothing is laid out
        // to say "visible"; the rows drawn below show it is).
        let kind = panel_registry::PanelKind::ImportStructure;
        assert!(a.registry_panel_open(kind));
        assert!(
            [floating::Panel::Items, floating::Panel::Properties]
                .into_iter()
                .any(|row| a.sidebar_group(row).front() == Some(kind))
                || a.registry_dock_pane(kind).is_some()
        );
        assert_eq!(
            a.import_structure.tree.rects.len(),
            3,
            "Leg, Foot, Bolt are drawn"
        );
        let before = a.editor.scene.items.len();
        // Uncheck the Bolt, then Import.
        let pending = a.import_structure.pending.as_mut().unwrap();
        pending.event(&TreeEvent::Toggle {
            key: 2,
            column: CHECK,
            solo: false,
            add: false,
        });
        a.import_picked_parts();
        assert!(a.import_structure.pending.is_none(), "the panel empties");
        wait(&mut a, &|a| a.kit_import_job.is_none());
        assert!(a.editor.scene.items.len() > before, "{}", a.status);
        let seen: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(data.join("seen.json")).unwrap())
                .unwrap();
        assert_eq!(seen[INCLUDE_OPTION], serde_json::json!(["f"]));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_tool_row_lists_the_options() {
        let p = pending();
        assert_eq!(p.summary, "SubD · Geometry");
    }
}
