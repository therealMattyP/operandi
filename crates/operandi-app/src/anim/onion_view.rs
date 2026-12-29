//! Onion skins in the 3D view: which actors' copies a view shows (spec
//! OS-03, OS-11, OS-14), and when they are worked out again (OS-12). The
//! copies' times and shapes come from `operandi_core::anim::actors`; the
//! meshes are drawn by graphics/onion_gpu.rs, the other items by the marks
//! the view draws them with now (camera_light_ui.rs).
use crate::item_kinds_gpu::KindDraw;
use crate::onion_gpu;
use crate::*;
use operandi_core::Shared;
use operandi_core::actors::Actor;
use operandi_core::anim::actors::onion::{OnionView, SkinActors};
use operandi_core::animation::Animation;
use operandi_core::duplication::onion_shapes::{SkinItem, SkinShape};
use std::sync::Arc;

/// What an actor's copies were made from.
#[derive(Clone)]
struct MadeFrom {
    revision: u64,
    /// The scene's item list: another scene's tab has another one.
    items: u64,
    /// The keys, the rig, the markers and the actor with its settings.
    animation: Shared<Animation>,
    /// The items that get copies, which can follow the selection (OS-09).
    copied: Vec<u64>,
    time: i64,
}

impl MadeFrom {
    fn now(editor: &Editor, actor: &Actor) -> Self {
        let scene = &editor.scene;
        Self {
            revision: editor.revision,
            items: scene.items.stamp(),
            animation: scene.animation.clone(),
            copied: scene.onion_items(actor),
            time: scene.time.current.0,
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.items == other.items
            && Shared::same(&self.animation, &other.animation)
            && self.copied == other.copied
            && self.time == other.time
    }
}

/// One actor's copies.
struct ActorSkins {
    actor: u64,
    from: MadeFrom,
    shapes: Vec<SkinShape>,
}

/// The copies that show, kept until something they come from changes.
#[derive(Default)]
pub(crate) struct OnionSkins {
    actors: Vec<ActorSkins>,
    payload: Option<Arc<onion_gpu::Payload>>,
}

impl OnionSkins {
    /// Brings the copies up to date. While an edit is `held` (a mouse
    /// button is down), an actor with Lazy Update on keeps the ones it has.
    pub(super) fn refresh(&mut self, editor: &Editor, held: bool) {
        let scene = &editor.scene;
        let mut kept = std::mem::take(&mut self.actors);
        let mut changed = false;
        for actor in shown_actors(scene, editor.onion_view) {
            let from = MadeFrom::now(editor, actor);
            let old = kept.iter().position(|a| a.actor == actor.id);
            let old = old.map(|i| kept.swap_remove(i));
            let lazy = held && actor.onion.as_ref().is_some_and(|o| o.lazy);
            // Copies of another time are never right, whatever is held.
            let good = |a: &ActorSkins| a.from.same(&from) || lazy && a.from.time == from.time;
            let old = old.filter(good);
            let skins = old.unwrap_or_else(|| {
                changed = true;
                ActorSkins {
                    actor: actor.id,
                    from,
                    shapes: scene.onion_shapes(actor),
                }
            });
            self.actors.push(skins);
        }
        // One left over has gone, or doesn't show any more.
        if changed || !kept.is_empty() {
            self.payload = onion_gpu::Payload::new(self.shapes()).map(Arc::new);
        }
    }

    /// The copies that are meshes, for the frame of a view that shows them.
    pub(crate) fn add_to_world(
        &mut self,
        shown: bool,
        editor: &Editor,
        ctx: &Context,
        world: Option<&mut crate::gpu::WorldDraw>,
    ) {
        let Some(world) = world.filter(|_| shown) else {
            return;
        };
        self.refresh(editor, ctx.input(|i| i.pointer.any_down()));
        if let Some(payload) = &self.payload {
            world.kinds.push(KindDraw {
                kind: onion_gpu::KIND,
                item: 0,
                world: glam::DMat4::IDENTITY,
                selected: false,
                payload: payload.clone(),
            });
        }
    }

    fn shapes(&self) -> impl Iterator<Item = &SkinShape> {
        self.actors.iter().flat_map(|a| &a.shapes)
    }

    /// The copies of items that aren't meshes.
    fn locators(&self) -> impl Iterator<Item = &SkinItem> {
        let items = self.shapes().flat_map(|s| &s.items);
        items.filter(|i| i.mesh.is_none())
    }

    #[cfg(test)]
    pub(crate) fn triangles(&self) -> u64 {
        self.payload.as_ref().map_or(0, |p| p.triangles())
    }
}

/// The actors whose copies show (OS-11).
fn shown_actors(scene: &operandi_core::Scene, view: OnionView) -> impl Iterator<Item = &Actor> {
    let actors = &scene.animation.actors;
    let current = actors.current;
    let asked = move |a: &&Actor| match view.actors {
        SkinActors::Off => false,
        SkinActors::Active => Some(a.id) == current,
        SkinActors::All => true,
    };
    let on = |a: &&Actor| a.onion.as_ref().is_some_and(|o| o.enabled);
    actors.list.iter().filter(asked).filter(on)
}

impl Operandi {
    /// Whether the view being drawn shows onion skins: not in the one that
    /// has them switched off, while time runs or is dragged (OS-03), in a
    /// preview movie (OS-14) or with the Display Override No Widgets.
    pub(crate) fn onion_skins_shown(&self) -> bool {
        let time_runs = self.editor.anim.playing.is_some() || self.anim_ui.time_moved;
        let here = self.editor.onion_view.every_view || self.drawing_view == self.active_view;
        let on = self.display.settings.drawing.onion_skins && here;
        on && !time_runs && !self.playblasting() && !self.advanced_widgets_hidden()
    }

    /// The copies that aren't meshes: each looks as its item does now, with
    /// no tint and no fading (OS-09).
    pub(crate) fn draw_onion_locators(&self, painter: &egui::Painter, r: Rect) {
        if !self.onion_skins_shown() {
            return;
        }
        let scene = &self.editor.scene;
        let projector = self.camera.projector(r);
        let posed = std::cell::OnceCell::new();
        let looks = camera_light_ui::LookOnce::default();
        for copy in self.onion_skins.locators() {
            let Some(item) = scene.item(copy.item) else {
                continue;
            };
            let Some(marks) = self.glyph_marks_posed(item, r, &posed) else {
                continue;
            };
            // Where the marks are: the rig places its controllers'.
            let controller = operandi_core::locator::LocatorKind::Controller;
            let rig = posed.get().filter(|_| item.locator == Some(controller));
            let rigged = rig.and_then(|rig| rig.world.get(&item.id).copied());
            let Some(now) = rigged.or_else(|| scene.world_matrix(item.id).ok()) else {
                continue;
            };
            let moved = copy.world * now.inverse();
            // An item scaled to nothing has no marks to move.
            if !moved.is_finite() {
                continue;
            }
            let marks = marks.into_iter().map(|m| m.moved(&moved)).collect();
            let look = self.glyph_look(item, &looks);
            camera_light_ui::paint_marks(painter, &projector, marks, &look);
        }
    }
}
