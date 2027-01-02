//! Morph maps in the editor (SPEC-MORPHS v1.1): picking one, editing
//! through it, drawing it, and the commands on a whole map. The maths is in
//! morph_maps.rs.
//!
//! - MRF-13 `Editor::picked_morphs` holds the picked morphs, first-picked
//!   first, by name, so the pick carries to another mesh with a map of that
//!   name. Point-moving edits go to the first ([`Editor::edit_morph`]).
//! - MRF-14 A live tool runs on its start scene with every mesh that has
//!   the morph at the morphed points ([`Editor::lensed_scene`]); the result
//!   is folded back ([`fold_scene`]): the base stays, the morph takes the
//!   moves. The editor's scene always holds the base, so undo, save,
//!   export and renders never see the morphed points.
//! - MRF-17 A tool that changes topology doesn't fold: from then on that
//!   tool session acts on the base (`Live::morph_on_base`).
//! - MRF-20 The views and picking draw the picked morph
//!   (`Editor::evaluated` for display and pick, not final renders).
use crate::morph_maps::{self, MorphKind};
use crate::{Command, Editor, MeshSlot, Result, Scene};
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

/// Meshes already drawn at a morph, by item, content stamp and map, so a
/// redraw of an unchanged mesh reuses its morphed copy (and the view's
/// upload of it).
#[derive(Clone, Default)]
pub struct LensCache(Arc<Mutex<Vec<LensEntry>>>);

struct LensEntry {
    item: u64,
    stamp: u64,
    name: String,
    slot: MeshSlot,
}

/// Morphed copies kept: enough for the document and a live tool's start
/// scene on a few meshes each.
const LENS_CACHE_SIZE: usize = 32;

impl PartialEq for LensCache {
    /// A cache, not document state: editors compare equal whatever it holds.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl LensCache {
    fn get_or_make(&self, item: u64, slot: &MeshSlot, name: &str) -> Option<MeshSlot> {
        let stamp = slot.stamp();
        if let Ok(entries) = self.0.lock()
            && let Some(e) = entries
                .iter()
                .find(|e| e.item == item && e.stamp == stamp && e.name == name)
        {
            return Some(e.slot.clone());
        }
        let lensed: MeshSlot = morph_maps::lens_mesh(slot, name)?.into();
        self.remember(item, stamp, name, lensed.clone());
        Some(lensed)
    }

    /// Keeps `lensed` as mesh `item` (content `stamp`) drawn at morph `name`.
    fn remember(&self, item: u64, stamp: u64, name: &str, lensed: MeshSlot) {
        if let Ok(mut entries) = self.0.lock() {
            if entries.len() >= LENS_CACHE_SIZE {
                entries.remove(0);
            }
            entries.push(LensEntry {
                item,
                stamp,
                name: name.to_owned(),
                slot: lensed,
            });
        }
    }
}

impl Editor {
    /// The morph point edits go to: the first picked one (MRF-13).
    pub fn edit_morph(&self) -> Option<&str> {
        self.picked_morphs.first().map(String::as_str)
    }

    /// `scene` with every mesh that has morph `name` at its morphed points
    /// (MRF-20); `None` when no mesh has it. Packed meshes (big imports
    /// nobody is editing) are left as they are.
    pub(crate) fn lensed_scene(&self, scene: &Scene, name: &str) -> Option<Scene> {
        let mut out: Option<Scene> = None;
        for (n, item) in scene.items.iter().enumerate() {
            if !item.is_mesh()
                || item.mesh.is_packed()
                || !item.mesh.attributes.relative_morphs.contains_key(name)
            {
                continue;
            }
            let Some(slot) = self.morph_lens.get_or_make(item.id, &item.mesh, name) else {
                continue;
            };
            out.get_or_insert_with(|| scene.clone()).items[n].mesh = slot;
        }
        out
    }

    /// The document's item behind `shown` while that one draws at the
    /// picked morph (MCG-08): what a view's Cage style shows solid. `None`
    /// without a picked morph the mesh has, and for a mesh something more
    /// has shaped since (deformers, a Mesh Stack): whether the cage follows
    /// those isn't measured (MCG-Q2), so it draws as usual.
    pub fn morph_cage_base(&self, shown: &crate::Item) -> Option<&crate::Item> {
        let name = self.edit_morph()?;
        let item = self.scene.item(shown.id).filter(|i| i.is_mesh())?;
        if item.mesh.is_packed() || !item.mesh.attributes.relative_morphs.contains_key(name) {
            return None;
        }
        let lensed = self.morph_lens.get_or_make(item.id, &item.mesh, name)?;
        (lensed.stamp() == shown.mesh.stamp()).then_some(item)
    }

    /// The document as the views and picking see it: at the picked morph
    /// when there is one (MRF-20). Final renders read the base.
    pub(crate) fn morph_shown_document(&self, purpose: crate::evaluate::Purpose) -> Cow<'_, Scene> {
        use crate::evaluate::Purpose;
        let document = match purpose {
            // Tools pick on the document (instance_live.rs).
            Purpose::Pick => Cow::Borrowed(&self.scene),
            Purpose::Display { .. } | Purpose::Final => self.document_with_live_instances(),
        };
        if matches!(purpose, Purpose::Final) {
            return document;
        }
        self.at_picked_morph(document)
    }

    /// `document` at the picked morph, when there is one.
    pub(crate) fn at_picked_morph<'a>(&self, document: Cow<'a, Scene>) -> Cow<'a, Scene> {
        match self
            .edit_morph()
            .and_then(|name| self.lensed_scene(&document, name))
        {
            Some(scene) => Cow::Owned(scene),
            None => document,
        }
    }

    /// The component scene a tool's action centre is placed on: the
    /// morphed one while a morph is picked, so a scale about the selection
    /// centres on the points as they are drawn.
    pub(crate) fn morph_pivot_scene<'a>(&self, scene: &'a Scene) -> Cow<'a, Scene> {
        match self
            .edit_morph()
            .filter(|_| !scene.selection.mode.is_item_selection())
            .and_then(|name| self.lensed_scene(scene, name))
        {
            Some(s) => Cow::Owned(s),
            None => Cow::Borrowed(scene),
        }
    }

    /// The live tool's preview through the picked morph (MRF-14): `None`
    /// when it runs as usual (no morph, item mode, no mesh with the map, or
    /// this tool already changed topology).
    pub(crate) fn preview_through_morph(
        &mut self,
        p: &crate::Parameters,
        apply: bool,
    ) -> Option<Result<()>> {
        let name = self.edit_morph()?.to_owned();
        let live = self.session.live.as_ref()?;
        if live.morph_on_base || live.base.selection.mode.is_item_selection() {
            return None;
        }
        let canonical = live.base.clone();
        let lensed = self.lensed_scene(&canonical, &name)?;
        self.session.live.as_mut()?.base = lensed.clone();
        let result = self.preview_plain(p.clone(), apply);
        if let Some(l) = self.session.live.as_mut() {
            l.base = canonical.clone();
        }
        if let Err(e) = result {
            return Some(Err(e));
        }
        if fold_scene(
            &self.morph_lens,
            &canonical,
            &lensed,
            &mut self.scene,
            &name,
        ) {
            return Some(Ok(()));
        }
        // MRF-17: the tool adds or removes geometry, so it acts on the base
        // (and the tools carry every morph) for the rest of this session.
        if let Some(l) = self.session.live.as_mut() {
            l.morph_on_base = true;
        }
        Some(self.preview_plain(p.clone(), apply))
    }

    /// The morph commands; `Ok(Some(cmd))` hands any other command on.
    pub(crate) fn route_morph_commands(&mut self, cmd: Command) -> Result<Option<Command>> {
        match cmd {
            Command::NewMorph { name, kind, init } => {
                self.new_morph(name, kind, init).map(|()| None)
            }
            Command::PickMorphs(names) => self.pick_morphs(names).map(|()| None),
            Command::ApplyMorph { source, amount } => {
                self.apply_morph(&source, amount).map(|()| None)
            }
            Command::SetMorphValue { axis, value } => {
                self.set_morph_value(axis, value).map(|()| None)
            }
            Command::PushMorph(push) => self.push_morph(push).map(|()| None),
            Command::MirrorMorph { source, dest } => {
                self.mirror_morph(&source, &dest).map(|()| None)
            }
            cmd => Ok(Some(cmd)),
        }
    }

    /// MRF-10/11: a morph map named `name` on every active mesh, which
    /// becomes the picked morph; with `init` an absolute one holds the
    /// positions of the points new_map_points.rs gives (NMS-15). A used
    /// name is numbered (VML-21). One undo step.
    fn new_morph(&mut self, name: String, kind: MorphKind, init: bool) -> Result<()> {
        self.require_idle()?;
        let name = name.trim().to_owned();
        let ids = self.scene.active_meshes();
        if ids.is_empty() {
            return Err("Select a mesh to add a morph map to".into());
        }
        let name = self.free_map_name(&ids, crate::statistics::MapKind::Morph, &name);
        let points = crate::new_map_points::new_map_points(&self.scene, &ids);
        let before = self.scene.clone();
        for (id, points) in points {
            let Some(item) = self.scene.item_mut(id) else {
                continue;
            };
            let points = if init { points } else { Vec::new() };
            if let Err(e) = morph_maps::new_morph_on(&mut item.mesh, &name, kind, &points) {
                self.scene = before;
                return Err(e);
            }
        }
        self.picked_morphs = vec![name];
        self.record(format!("New {}", kind.label()), before);
        Ok(())
    }

    /// MRF-13: the picked morphs. A live tool that already changed the
    /// scene keeps that change as a step first, so it isn't redone through
    /// the new pick.
    fn pick_morphs(&mut self, names: Vec<String>) -> Result<()> {
        if names.iter().any(|n| n.trim().is_empty()) {
            return Err("A morph map needs a name".into());
        }
        let mut unique: Vec<String> = Vec::with_capacity(names.len());
        for n in names {
            if !unique.contains(&n) {
                unique.push(n);
            }
        }
        if unique == self.picked_morphs {
            return Ok(());
        }
        // The live tool's work so far is kept as a step in the morph it was
        // made in; the tool stays open and goes on in the new pick. (Apply
        // records nothing for most live tools, so it lost that work.)
        if self.session.live.as_ref().is_some_and(|l| l.applied) {
            self.settle_kit_falloff()?;
            self.join_stopped_pairs()?;
            self.keep_live_stage();
        }
        self.picked_morphs = unique;
        if let Some(l) = self.session.live.as_mut() {
            l.morph_on_base = false;
        }
        Ok(())
    }

    /// MRF-30 Apply Morph on every active mesh that has `source`: into the
    /// picked morph where the mesh has it, else into the base. One step.
    fn apply_morph(&mut self, source: &str, amount: f64) -> Result<()> {
        self.require_idle()?;
        let ids: Vec<u64> = self
            .scene
            .active_meshes()
            .into_iter()
            .filter(|&id| {
                self.scene
                    .item(id)
                    .is_some_and(|i| i.mesh.attributes.relative_morphs.contains_key(source))
            })
            .collect();
        if ids.is_empty() {
            return Err(format!(
                "No active mesh has a morph map \u{201c}{source}\u{201d}"
            ));
        }
        let into = self.edit_morph().map(str::to_owned);
        let before = self.scene.clone();
        for id in ids {
            let item = self.scene.item_mut(id).ok_or("A mesh went away")?;
            let target = into
                .as_deref()
                .filter(|t| item.mesh.attributes.relative_morphs.contains_key(*t));
            if let Err(e) = morph_maps::apply_morph(&mut item.mesh, source, amount, target) {
                self.scene = before;
                return Err(e);
            }
        }
        self.record("Apply Morph".into(), before);
        Ok(())
    }

    /// MRF-18 Set Value on the picked morph, on the selected points of
    /// every active mesh that has it. One step.
    fn set_morph_value(&mut self, axis: usize, value: f64) -> Result<()> {
        self.require_idle()?;
        let name = self
            .edit_morph()
            .ok_or("Pick a morph map in the Vertex Maps list first")?
            .to_owned();
        let before = self.scene.clone();
        let mut any = false;
        for id in self.scene.active_meshes() {
            let points = self.scene.selection.vertices_of(id).to_vec();
            let Some(item) = self.scene.item_mut(id) else {
                continue;
            };
            if points.is_empty() || !item.mesh.attributes.relative_morphs.contains_key(&name) {
                continue;
            }
            if let Err(e) = morph_maps::set_value(&mut item.mesh, &name, &points, axis, value) {
                self.scene = before;
                return Err(e);
            }
            any = true;
        }
        if !any {
            return Err("Select points on a mesh with the picked morph".into());
        }
        self.record("Set Morph Value".into(), before);
        Ok(())
    }
}

impl Editor {
    /// MRF-14 for the one-step point commands (Set Position, Absolute
    /// Scale, Center, Align, Relax Mesh): with a morph picked they run on
    /// the morphed points and the result is folded into the morph, as a
    /// live tool's is. `None` runs the command as usual: no morph picked,
    /// another command, no mesh with the map, or the command changed
    /// topology (MRF-17). The undo step goes from the base to the folded
    /// result, so undo never sees the morphed points.
    pub(crate) fn point_command_through_morph(&mut self, cmd: &Command) -> Option<Result<()>> {
        if !moves_points_only(cmd) {
            return None;
        }
        let name = self.edit_morph()?.to_owned();
        let canonical = self.scene.clone();
        let lensed = self.lensed_scene(&canonical, &name)?;
        let mut cmd = cmd.clone();
        // The dialog's target is a snapshot of the base scene: check it
        // there, since the run below sees the morphed one.
        if let Command::SetPosition(a) = &mut cmd
            && let Some(expected) = a.expected.take()
        {
            match self.set_position_target() {
                Ok(target) if target == expected => {}
                Ok(_) => {
                    return Some(Err(
                        "Set Position target changed since the dialog opened".into()
                    ));
                }
                Err(e) => return Some(Err(e)),
            }
        }
        let mut staged = self.clone();
        staged.scene = lensed.clone();
        // Cleared so the run doesn't morph the morphed scene again.
        staged.picked_morphs.clear();
        let steps = staged.history.undo.len();
        if let Err(e) = staged.dispatch_transaction_yielding(cmd, &mut None) {
            return Some(Err(e));
        }
        let mut result = std::mem::take(&mut staged.scene);
        if !fold_scene(&self.morph_lens, &canonical, &lensed, &mut result, &name) {
            return None;
        }
        staged.scene = result;
        staged.picked_morphs = std::mem::take(&mut self.picked_morphs);
        if staged.history.undo.len() > steps
            && let Some(last) = staged.history.undo.last_mut()
        {
            let last = std::sync::Arc::make_mut(last);
            last.before = canonical;
            last.after = staged.scene.clone();
        }
        *self = staged;
        Some(Ok(()))
    }
}

/// The idle commands that only move existing points.
fn moves_points_only(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::SetPosition(_)
            | Command::AbsoluteScale(_)
            | Command::CenterSelection(_)
            | Command::RelaxMesh(_)
            | Command::VertexCommand(crate::VertexCommand::Align { .. })
    )
}

/// Folds `result`, a tool's output on `lensed` (the morphed copy of
/// `canonical`), back to base points plus morph `name` (MRF-14) for every
/// mesh that was drawn morphed. `false` when one of them changed topology;
/// `result` may then be partly folded and must be recomputed.
pub(crate) fn fold_scene(
    cache: &LensCache,
    canonical: &Scene,
    lensed: &Scene,
    result: &mut Scene,
    name: &str,
) -> bool {
    for item in result.items.iter_mut().filter(|i| i.is_mesh()) {
        let (Some(base), Some(morphed)) = (canonical.item(item.id), lensed.item(item.id)) else {
            continue;
        };
        if base.mesh.stamp() == morphed.mesh.stamp() {
            continue;
        }
        if item.mesh.stamp() == morphed.mesh.stamp() {
            item.mesh = base.mesh.clone();
            continue;
        }
        let Some(folded) = morph_maps::fold_mesh(&base.mesh, &morphed.mesh, &item.mesh, name)
        else {
            return false;
        };
        let folded = MeshSlot::from(folded);
        // The tool's own result is how the folded mesh looks at the morph,
        // so the views reuse it instead of morphing a big mesh every frame.
        let mut view =
            crate::Shared::<crate::Mesh>::from(std::mem::take(&mut item.mesh)).into_value();
        view.attributes = folded.attributes.clone();
        cache.remember(item.id, folded.stamp(), name, view.into());
        item.mesh = folded;
    }
    true
}

/// The script lines for morphs, `None` for any other line:
/// - `vertMap.new name type:morf|spot init:true` (also `relative` /
///   `absolute`; init is on when left out and only matters for absolute),
/// - `select.vertexMap name type:morf mode:set|add|remove`: set picks only
///   this morph, add adds it after the picked ones, remove takes it out
///   (no name: picks none),
/// - `operandi.morph.apply source amount` (amount 1 = 100 %),
/// - `operandi.morph.setValue axis value` (axis 0 X, 1 Y, 2 Z),
/// - `morph.push distance absolute pushExisting` (morph_push.rs),
/// - `operandi.morph.mirror source [dest]` (transforms/morph_mirror.rs).
pub(crate) fn script_command(
    e: &Editor,
    name: &str,
    a: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<Command>> {
    use crate::command_exec::{num, opt_bool, opt_str, req_num, req_str};
    let morph_type =
        || -> Result<Option<MorphKind>> { Ok(opt_str(a, "type")?.and_then(MorphKind::parse)) };
    Ok(Some(match name {
        "vertMap.new" => match morph_type()? {
            Some(kind) => Command::NewMorph {
                name: req_str(a, "name")?.to_owned(),
                kind,
                init: opt_bool(a, "init")?.unwrap_or(true),
            },
            None => return Ok(None),
        },
        "select.vertexMap" => {
            if morph_type()?.is_none() {
                return Ok(None);
            }
            let map = opt_str(a, "name")?.map(str::to_owned);
            let mut picked = e.picked_morphs.clone();
            match (
                opt_str(a, "mode")?
                    .unwrap_or("set")
                    .to_ascii_lowercase()
                    .as_str(),
                map,
            ) {
                ("set", Some(m)) => picked = vec![m],
                ("add", Some(m)) => picked.push(m),
                ("remove", Some(m)) => picked.retain(|p| *p != m),
                ("set" | "add" | "remove", None) => picked.clear(),
                _ => return Err("mode is set, add or remove".into()),
            }
            Command::PickMorphs(picked)
        }
        "operandi.morph.apply" => Command::ApplyMorph {
            source: req_str(a, "source")?.to_owned(),
            amount: req_num(a, "amount")?,
        },
        "operandi.morph.setValue" => {
            let axis = req_num(a, "axis")?;
            if !(axis == 0. || axis == 1. || axis == 2.) {
                return Err("axis is 0 (X), 1 (Y) or 2 (Z)".into());
            }
            Command::SetMorphValue {
                axis: axis as usize,
                value: req_num(a, "value")?,
            }
        }
        "morph.push" => Command::PushMorph(super::morph_push::MorphPush {
            distance: a.get("distance").map_or(Ok(0.), num)?,
            absolute: opt_bool(a, "absolute")?.unwrap_or(false),
            push_existing: opt_bool(a, "pushExisting")?.unwrap_or(false),
            angle_correction: opt_bool(a, "angleCorrection")?.unwrap_or(false),
        }),
        "operandi.morph.mirror" => {
            // `dest` defaults to the source.
            let source = req_str(a, "source")?.to_owned();
            let dest = opt_str(a, "dest")?.map_or_else(|| source.clone(), str::to_owned);
            Command::MirrorMorph { source, dest }
        }
        _ => return Ok(None),
    }))
}

/// A sculpt stroke on the picked morph (MRF-14): the document as it was
/// and the pick, put back by [`Editor::end_morph_stroke`].
pub struct MorphStroke {
    scene: Scene,
    picked: Vec<String>,
}

impl Editor {
    /// The start of a sculpt stroke while a morph is picked: the meshes
    /// that have it are swapped for their morphed copies, so the stroke
    /// shapes the points as they are drawn and shows its dabs as they land,
    /// and the pick is set aside so the views don't add the morph twice.
    /// `None` (and nothing changed) with no picked morph on any mesh.
    pub fn begin_morph_stroke(&mut self) -> Option<MorphStroke> {
        let name = self.edit_morph()?.to_owned();
        let lensed = self.lensed_scene(&self.scene, &name)?;
        let scene = std::mem::replace(&mut self.scene, lensed);
        Some(MorphStroke {
            scene,
            picked: std::mem::take(&mut self.picked_morphs),
        })
    }

    /// The end of a stroke [`Self::begin_morph_stroke`] started: the
    /// document and the pick come back, ready for `Command::SculptStroke`
    /// to write the stroke into the morph.
    pub fn end_morph_stroke(&mut self, stroke: MorphStroke) {
        self.scene = stroke.scene;
        self.picked_morphs = stroke.picked;
    }
}
