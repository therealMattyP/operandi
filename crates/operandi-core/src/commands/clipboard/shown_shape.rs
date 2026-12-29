//! The shape Cut and Copy take (CPD-01..11): the mesh as it is deformed
//! at the current frame, not its stored points.
//!
//! - A mesh with a Mesh Stack (deformers, Morph Influence, modeling steps)
//!   gives the geometry the view selects on: the finished result, or the
//!   picked row's (MSS-31), with the selection made there. In Edit Base
//!   Mesh it gives the Base Mesh.
//! - A skinned mesh keeps its points, so its own selection counts and only
//!   the places come from the joints.
//! - A simulated cloth gives its simulated points on top of that
//!   (physics_cloth_copy.rs).
//!
//! A step that is switched off gives what comes into it, because the stack
//! evaluates that way (CPD-03).
use crate::mesh_stack::MeshStack;
use crate::mesh_stack_selection::{StackLevel, element_counts, ops_below};
use crate::scene::Selection;
use crate::{Editor, Item, ItemData, Mesh, Shared};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// What Cut and Copy read from a mesh item.
pub(super) struct ShownShape<'a> {
    pub mesh: Cow<'a, Mesh>,
    /// The selection, numbering `mesh`.
    pub selection: Cow<'a, Selection>,
    /// Polygons of `mesh` a cloth simulation tore or burnt away.
    pub gone: BTreeSet<usize>,
    /// `mesh` is made by a Mesh Stack, so Cut can't take anything out of
    /// it (CPD-11).
    pub from_stack: bool,
}

impl Editor {
    /// `item` as Cut and Copy take it now. Waits for the stack's result:
    /// a copy never takes one that is out of date.
    pub(super) fn shown_shape<'a>(&'a self, item: &'a Item) -> ShownShape<'a> {
        let mut shown = self.stack_shape(item).unwrap_or(ShownShape {
            mesh: Cow::Borrowed(&*item.mesh),
            selection: Cow::Borrowed(&self.scene.selection),
            gone: BTreeSet::new(),
            from_stack: false,
        });
        if item.is_cloth() {
            // The simulation moves the points of the shape it was given.
            let given = match &shown.mesh {
                Cow::Borrowed(_) => self.cloth_now(item),
                Cow::Owned(mesh) => self.cloth_now(&Item::from(ItemData {
                    mesh: mesh.clone().into(),
                    ..ItemData::clone(item)
                })),
            };
            if let Some((mesh, gone)) = given {
                shown.mesh = Cow::Owned(mesh);
                shown.gone = gone;
            }
        }
        shown
    }

    /// The Mesh Stack's part of [`Self::shown_shape`]; `None` for a mesh
    /// that shows its own geometry.
    fn stack_shape<'a>(&'a self, item: &'a Item) -> Option<ShownShape<'a>> {
        let stack = item.mesh_stack.as_ref()?;
        if self.base_edit == Some(item.id) || item.is_splats() {
            return None;
        }
        let Some(level) = self.stack_level(item.id) else {
            // Only a skin: the same points in other places (SK-42).
            let mesh = self.stack_mesh_now(item.id, stack.ops.len())?;
            if mesh.vertices.len() != item.mesh.vertices.len() {
                return None;
            }
            return Some(ShownShape {
                mesh: Cow::Owned((*mesh).clone()),
                selection: Cow::Borrowed(&self.scene.selection),
                gone: BTreeSet::new(),
                from_stack: false,
            });
        };
        let mesh = self.stack_mesh_now(item.id, ops_below(stack, level)?)?;
        let selection = self.selection_at(item.id, level, &mesh);
        Some(ShownShape {
            mesh: Cow::Owned((*mesh).clone()),
            selection: Cow::Owned(selection),
            gone: BTreeSet::new(),
            from_stack: true,
        })
    }

    /// `item`'s geometry after its bottom `count` steps, up to date.
    fn stack_mesh_now(&self, item: u64, count: usize) -> Option<Shared<Mesh>> {
        let base = self.stack_scene();
        let item = base.item(item)?;
        let stack = item.mesh_stack.as_ref()?;
        if count == 0 {
            return Some(item.mesh.shared().clone());
        }
        if count == stack.ops.len() {
            return Some(self.mesh_stack.current(&base, item)?.mesh);
        }
        let below = Item::from(ItemData {
            mesh_stack: Some(MeshStack {
                layout: Default::default(),
                elbows: Vec::new(),
                ops: stack.ops[..count].to_vec(),
                next_id: stack.next_id,
            }),
            ..ItemData::clone(item)
        });
        Some(self.mesh_stack.current(&base, &below)?.mesh)
    }

    /// The selection made on `item`'s stack at `level`, as the selection
    /// of `mesh`; empty when there is none there.
    fn selection_at(&self, item: u64, level: StackLevel, mesh: &Mesh) -> Selection {
        let picked = (self.scene.selection.on_stack.as_deref())
            .filter(|s| s.item == item && s.level == level && s.counts == element_counts(mesh));
        let mut selection = Selection {
            item: Some(item),
            mode: self.scene.selection.mode,
            ..Default::default()
        };
        if let Some(s) = picked {
            selection.vertices = s.vertices.clone();
            selection.edges = s.edges.clone();
            selection.faces = s.faces.clone();
        }
        selection
    }
}
