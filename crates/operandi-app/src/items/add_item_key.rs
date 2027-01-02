//! Shift+N: the Add Item browser at the pointer, over any panel (measured
//! 2026-12-22, shortcut answers, third pass, item 5). It lists what
//! Operandi can make: the Items list's own Add Item entries, forces,
//! particles and every mesh operation. The browser closes after a choice
//! unless it is pinned.
//!
//! A new item becomes the only selection, at the top level. A mesh
//! operation goes on the selected mesh, the first picked of several; with
//! no mesh selected it is refused, since a step can't exist without a mesh
//! here.
use crate::add_browser::{Catalog, Entry};
use crate::command_handlers::{Commands, on};
use crate::items::item_list_ui::item_catalog;
use crate::mesh_stack_ui::operator_catalog;
use crate::*;
use operandi_core::item_list::AddItemKind;

/// The command and its Input Map action.
pub(crate) const ACTION: &str = "Add Item";
/// The browser's own state, apart from the Items list button's.
pub(crate) const KEY: &str = "add-item-key";
/// What an entry's id starts with: a command line to run, or a mesh
/// operation's type. The rest are item kinds.
const LINE: &str = "line:";
const OPERATION: &str = "op:";

/// Dynamics items, which the Dynamics menu makes: folder, name, line.
const DYNAMICS: [(&str, &str, &str); 11] = [
    (
        "Forces",
        "Directional Force",
        "operandi.physics.force.add type:directional",
    ),
    (
        "Forces",
        "Wind Force",
        "operandi.physics.force.add type:wind",
    ),
    (
        "Forces",
        "Radial Force",
        "operandi.physics.force.add type:radial",
    ),
    (
        "Forces",
        "Newton Force",
        "operandi.physics.force.add type:newton",
    ),
    (
        "Forces",
        "Drag Force",
        "operandi.physics.force.add type:drag",
    ),
    (
        "Forces",
        "Vortex Force",
        "operandi.physics.force.add type:vortex",
    ),
    (
        "Forces",
        "Turbulence Force",
        "operandi.physics.force.add type:turbulence",
    ),
    (
        "Particles",
        "Particles (Point Emitter)",
        "operandi.physics.particles.add type:point",
    ),
    (
        "Particles",
        "Particles (Disc Emitter)",
        "operandi.physics.particles.add type:disc",
    ),
    (
        "Particles",
        "Particles (Sphere Emitter)",
        "operandi.physics.particles.add type:sphere",
    ),
    (
        "Water",
        "Shallow Water",
        "operandi.physics.world.add kind:shallow_water links:[]",
    ),
];

/// Everything the browser lists.
pub(crate) fn catalog() -> Catalog {
    let mut all = item_catalog();
    let dynamics = DYNAMICS.iter().map(|&(folder, label, line)| Entry {
        id: format!("{LINE}{line}"),
        label: label.into(),
        folder: vec!["Items".into(), folder.into()],
        icon: None,
    });
    all.entries.extend(dynamics);
    let operations = operator_catalog();
    all.roots.extend(operations.roots);
    all.entries
        .extend(operations.entries.into_iter().map(|e| Entry {
            id: format!("{OPERATION}{}", e.id),
            ..e
        }));
    all
}

impl Operandi {
    /// Opens the browser at the pointer, or closes it.
    fn toggle_add_item_browser(&mut self) {
        let (state, anchor) = self
            .add_browsers
            .entry(KEY)
            .or_insert_with(|| (Default::default(), Rect::NOTHING));
        if state.open {
            state.close();
            return;
        }
        state.open = true;
        // Placed by the pointer when it first draws.
        *anchor = Rect::NOTHING;
    }

    /// Each frame: the open browser, and what was picked in it. Returns
    /// where it is, so the views leave its clicks alone.
    pub(crate) fn add_item_browser_frame(&mut self, ctx: &Context) -> Option<Rect> {
        let (_, anchor) = self.add_browsers.get_mut(KEY).filter(|(s, _)| s.open)?;
        if *anchor == Rect::NOTHING {
            let at = ctx
                .input(|i| i.pointer.latest_pos())
                .unwrap_or(ctx.content_rect().center());
            *anchor = Rect::from_min_size(at, Vec2::ZERO);
        }
        if let Some(id) = self.show_add_browser(ctx, KEY, ACTION, catalog()) {
            self.add_picked(&id);
        }
        ctx.memory(|m| m.area_rect(crate::add_browser::area_id(KEY)))
    }

    /// Makes the entry with `id`.
    fn add_picked(&mut self, id: &str) {
        if let Some(line) = id.strip_prefix(LINE) {
            self.execute(line);
        } else if let Some(operation) = id.strip_prefix(OPERATION) {
            self.add_operation_to_first_mesh(operation);
        } else if let Some(kind) = AddItemKind::from_key(id) {
            self.add_item(kind);
        }
    }

    fn add_operation_to_first_mesh(&mut self, operation: &str) {
        let scene = &self.editor.scene;
        // The mesh used last stays active with nothing selected; it isn't
        // the user's pick.
        if scene.selected_items().is_empty() {
            self.status = "Select a mesh to add a mesh operation to".into();
            self.last_failure = Some(self.status.clone());
            return;
        }
        let mut meshes = scene
            .picked_items()
            .into_iter()
            .filter(|&id| scene.item(id).is_some_and(|i| i.is_mesh()));
        // MeshBlend makes its item from all the selected meshes.
        if let Some(first) = meshes.next()
            && meshes.next().is_some()
            && operation != operandi_core::meshblend::MESHBLEND_OP
        {
            self.run(Command::SelectItems(vec![first]));
        }
        self.run(Command::MeshOpCreate(operation.to_owned()));
    }
}

pub(crate) fn register(r: &mut Commands) {
    on(r, &["add item"], |a, _| a.toggle_add_item_browser());
}
