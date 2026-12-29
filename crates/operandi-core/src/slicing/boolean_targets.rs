//! What is picked decides what a Boolean changes (booleans/BOOLEAN-TYPES.md
//! sections 3 and 6): Last Selected between mesh items (BTY-13/15), and
//! selected polygons that limit what takes part (BTY-16, 40..47).
use crate::boolean::{BooleanOp, BooleanOptions, DriveMesh, Gathered, Input, append_item, plural};
use crate::geometry::mesh_carry::OutFace;
use crate::{ComponentSelection, Editor, Mesh, Mode, Result, boolean_pieces};
use std::collections::HashSet;

/// How many changed meshes the status line names.
const NAMED: usize = 3;

/// One changed mesh: its item and name, the new mesh, what to tell the user.
pub(crate) struct Changed {
    pub(crate) item: u64,
    pub(crate) name: String,
    pub(crate) mesh: Mesh,
    /// The polygons to leave selected on it.
    pub(crate) selected: Vec<u32>,
    pub(crate) message: String,
}

/// The status line for `changed`; `what` starts each one's own message.
pub(crate) fn told(changed: &[Changed], what: &str) -> String {
    if let [one] = changed {
        return one.message.clone();
    }
    let start = format!("{what}: ");
    let mut parts: Vec<String> = (changed.iter().take(NAMED))
        .map(|c| {
            let rest = c.message.strip_prefix(&start).unwrap_or(&c.message);
            format!("{}: {rest}", c.name)
        })
        .collect();
    if changed.len() > NAMED {
        parts.push(format!(
            "{} more",
            plural(changed.len() - NAMED, "mesh", "meshes")
        ));
    }
    format!("{start}{}", parts.join("; "))
}

/// BTY-16: with `selected` polygons (of the combined mesh) only the solids
/// that hold one take part. A solid takes part whole, with the walls of its
/// cavities, however few of its polygons are selected. Leaves those in
/// `input` and returns the rest.
fn limit(g: &Gathered, input: &Input, selected: &HashSet<usize>) -> (Vec<usize>, Vec<usize>) {
    let (mut kept, mut rest) = (Vec::new(), Vec::new());
    for piece in boolean_pieces::parts(g, input) {
        let takes_part = piece.iter().any(|f| selected.contains(f));
        if takes_part { &mut kept } else { &mut rest }.extend(piece);
    }
    kept.sort_unstable();
    rest.sort_unstable();
    (kept, rest)
}

/// [`limit`] on the target; the rest of it stays as it is.
fn limit_target(g: &mut Gathered, selected: &HashSet<usize>) {
    (g.target.faces, g.aside) = limit(g, &g.target, selected);
}

/// BTY-46: `selected` on every mesh limits Union All. The rest of the first
/// mesh stays in it; the rest of the others isn't brought over.
fn limit_union_all(g: &mut Gathered, selected: &HashSet<usize>) {
    limit_target(g, selected);
    let mut drivers = std::mem::take(&mut g.drivers);
    for d in &mut drivers {
        d.faces = limit(g, d, selected).0;
    }
    drivers.retain(|d| !d.faces.is_empty());
    g.drivers = drivers;
}

/// A polygon's corners, exactly and in any order.
fn corners(mesh: &Mesh, f: usize) -> Vec<[u64; 3]> {
    let mut at: Vec<[u64; 3]> = (mesh.faces[f].vertices.iter())
        .map(|&v| mesh.vertices[v as usize].to_array().map(f64::to_bits))
        .collect();
    at.sort_unstable();
    at
}

/// Puts the polygons that didn't take part back as they were, round the
/// result's `faces`: those before the first one that took part stay first,
/// so the mesh's own polygons keep their order.
pub(crate) fn put_back(faces: &mut Vec<OutFace>, g: &Gathered) {
    let first = g.target.faces.first().copied().unwrap_or(usize::MAX);
    let copy = |&f: &usize| OutFace::copy(&g.combined, f, g.combined.faces[f].vertices.clone());
    let (before, after) = g.aside.split_at(g.aside.partition_point(|&f| f < first));
    faces.splice(0..0, before.iter().map(copy));
    faces.extend(after.iter().map(copy));
}

impl Editor {
    /// The meshes a Boolean with `o` changes, each with its drivers.
    pub(crate) fn boolean_targets(&self, o: &BooleanOptions, what: &str) -> Result<Vec<Gathered>> {
        self.edge_insert_target(what)?;
        let picked = self.picked_meshes();
        if o.op == BooleanOp::UnionAll {
            let mut g = self.union_all_gather(&picked, what)?;
            // BTY-47: nothing selected is everything.
            if self.polygons_selected(&picked) {
                let inputs = std::iter::once(&g.target).chain(&g.drivers);
                let selected = inputs.flat_map(|i| self.selected_in(i)).collect();
                limit_union_all(&mut g, &selected);
            }
            return Ok(vec![g]);
        }
        if o.drive == DriveMesh::LastSelected {
            // BTY-15: with one mesh its selected pieces cut the rest.
            return match picked.len() {
                0 | 1 => Ok(vec![self.drive_gather(o, what, None)?]),
                _ => self.last_picked_drives(&picked, what),
            };
        }
        let mut g = self.drive_gather(o, what, None)?;
        if self.polygons_selected(&[g.target.item]) {
            let selected = self.selected_in(&g.target).collect();
            limit_target(&mut g, &selected);
        }
        Ok(vec![g])
    }

    /// Is the selection one of polygons, with some on one of `items`?
    fn polygons_selected(&self, items: &[u64]) -> bool {
        let selection = &self.scene.selection;
        selection.mode == Mode::Polygon
            && (items.iter()).any(|&id| !selection.faces_of(id).is_empty())
    }

    /// The selected polygons of `input`'s mesh, as polygons of the combined
    /// mesh. `input` still has all its polygons.
    fn selected_in(&self, input: &Input) -> impl Iterator<Item = usize> {
        let first = input.faces.first().copied().unwrap_or(0);
        let faces = self.scene.selection.faces_of(input.item);
        faces.iter().map(move |&f| first + f as usize)
    }

    /// BTY-45: after Union and Subtract between picked meshes the selected
    /// polygons that weren't cut stay selected.
    pub(crate) fn still_selected(&self, g: &Gathered, mesh: &Mesh, o: &BooleanOptions) -> Vec<u32> {
        let keeps = matches!(o.op, BooleanOp::Union | BooleanOp::Subtract)
            && o.drive == DriveMesh::LastSelected
            && (g.drivers.iter()).all(|d| d.item != g.target.item)
            && self.polygons_selected(&[g.target.item]);
        if !keeps {
            return Vec::new();
        }
        let faces = self.scene.selection.faces_of(g.target.item);
        let before: HashSet<_> = (faces.iter())
            .map(|&f| corners(&g.combined, f as usize))
            .collect();
        (0..mesh.faces.len())
            .filter(|&f| before.contains(&corners(mesh, f)))
            .map(|f| f as u32)
            .collect()
    }

    /// The selected mesh items in the order they were picked.
    fn picked_meshes(&self) -> Vec<u64> {
        let mut picked = self.scene.picked_items();
        picked.retain(|&id| self.scene.item(id).is_some_and(|i| i.is_mesh()));
        picked
    }

    /// BTY-13: the mesh picked last drives, and every other picked one is
    /// changed, each on its own.
    fn last_picked_drives(&self, picked: &[u64], what: &str) -> Result<Vec<Gathered>> {
        let Some((&driver, targets)) = picked.split_last() else {
            return Err("Select a mesh".into());
        };
        // BTY-40: once any polygon is selected, on whichever mesh, only what
        // holds one is cut. The driver always cuts whole (BTY-44).
        let mut targets = targets.to_vec();
        let limited = self.polygons_selected(picked);
        if limited {
            targets.retain(|&id| self.polygons_selected(&[id]));
        }
        if targets.is_empty() {
            return Err(format!(
                "{what}: polygons are selected only on {}, which was picked last and cuts. Select some on the other meshes, or drop the selection to cut them whole",
                self.scene.item(driver).map_or("the mesh", |i| &i.name)
            ));
        }
        (targets.iter())
            .map(|&id| {
                let (mut combined, target, to_world) = self.shown_target(id, what)?;
                let inverse = to_world.inverse();
                let Some(driver) = append_item(&self.scene, driver, inverse, &mut combined)? else {
                    return Err(format!(
                        "{what}: the mesh picked last has no polygons to cut with"
                    ));
                };
                let mut g = Gathered {
                    combined,
                    target,
                    drivers: vec![driver],
                    aside: Vec::new(),
                    to_world,
                };
                if limited {
                    let selected = self.selected_in(&g.target).collect();
                    limit_target(&mut g, &selected);
                }
                Ok(g)
            })
            .collect()
    }

    /// The new meshes of `changed`, whose items needn't be the active one.
    /// Other meshes keep their selection (BTY-47). One undo step, all of them
    /// or none.
    pub(crate) fn publish_changed(&mut self, changed: Vec<Changed>, label: &str) -> Result<()> {
        let before = self.scene.clone();
        let ids_before = self.identities.current.clone();
        if let Err(e) = self.put_changed(changed) {
            self.scene = before;
            self.identities.current = ids_before;
            return Err(e);
        }
        self.record(label.into(), before);
        Ok(())
    }

    /// One mesh at a time, its identities renewed before the next, so every
    /// step is a consistent scene.
    fn put_changed(&mut self, changed: Vec<Changed>) -> Result<()> {
        for c in changed {
            self.scene.item_mut(c.item).ok_or("Select a mesh")?.mesh = c.mesh.into();
            self.scene.selection.take_components(c.item);
            if !c.selected.is_empty() {
                let left = ComponentSelection {
                    faces: c.selected.into(),
                    ..Default::default()
                };
                self.scene.selection.put_components(c.item, left);
                // It names the new polygons, so it outlives the change.
                self.multi_fresh.insert(c.item);
            }
            self.scene.validate()?;
            self.identities.invalidate_mesh(&self.scene, c.item)?;
        }
        Ok(())
    }
}
