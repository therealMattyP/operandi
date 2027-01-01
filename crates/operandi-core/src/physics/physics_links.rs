//! Physics settings whose items got new ids (`NewIds`: File > Import,
//! presets, Paste of items): every link they hold (solver, bodies, Ride
//! On, emitters' and rules' targets...) follows the item it named.
use crate::physics_items::PhysicsData;
use crate::scene_items::new_ids::NewIds;
use crate::{Item, Scene};

/// Points the physics links of the items that arrived from `source` at
/// the ids those items have in `scene`.
pub(crate) fn carry(scene: &mut Scene, source: &Scene, ids: &NewIds) {
    // Only items with physics are opened for change, as in step_links.rs.
    let holders = source.items.iter().filter(|i| i.common.physics.is_some());
    for new in holders.filter_map(|i| ids.map.get(&i.id)) {
        if let Some(data) = scene.item_mut(*new).and_then(physics_of) {
            relink(data, ids);
        }
    }
}

fn physics_of(item: &mut Item) -> Option<&mut PhysicsData> {
    item.common.physics.as_deref_mut()
}

/// Every kind is matched whole, so a new kind has to say what it links.
fn relink(data: &mut PhysicsData, ids: &NewIds) {
    let link = |id: &mut Option<u64>| *id = id.and_then(|old| ids.get(old));
    match data {
        PhysicsData::Body(b) => {
            link(&mut b.solver);
            link(&mut b.goal);
            link(&mut b.link);
        }
        PhysicsData::Solver(s) => {
            for rule in &mut s.rules {
                link(&mut rule.target);
            }
        }
        PhysicsData::Constraint(c) => {
            link(&mut c.body_a);
            link(&mut c.body_b);
            link(&mut c.follow);
        }
        PhysicsData::Force(f) => {
            // An empty list means every body, so one that is gone stays in
            // the list as an id that names nothing.
            for body in &mut f.bodies {
                *body = ids.link(*body);
            }
            link(&mut f.surface);
            link(&mut f.domain);
            link(&mut f.water);
        }
        PhysicsData::Particles(p) => link(&mut p.solver),
        PhysicsData::Emitter(e) => {
            link(&mut e.system);
            link(&mut e.surface);
            link(&mut e.events_from);
        }
        PhysicsData::Cloth(c) => {
            link(&mut c.solver);
            link(&mut c.ride_on);
            c.attachments.retain_mut(|a| {
                a.body = ids.link(a.body);
                a.body != 0
            });
        }
        PhysicsData::Continuum(c) => {
            link(&mut c.solver);
            link(&mut c.take_from);
        }
        PhysicsData::SmokeDomain(d) => link(&mut d.solver),
        PhysicsData::SmokeSource(s) => {
            link(&mut s.domain);
            link(&mut s.emit_from);
        }
        PhysicsData::ParticleSurface(s) => link(&mut s.source),
        PhysicsData::Whitewater(w) => link(&mut w.source),
        PhysicsData::World(w) => {
            link(&mut w.solver);
            ids.keep(&mut w.links);
        }
    }
}
