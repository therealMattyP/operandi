//! Contact of carried points: the points of a detailed mesh that ride on
//! an extension's own points (a Solid's cage) and meet bodies for them.

use std::collections::HashMap;

use super::*;
use crate::cloth_extension::Carried;

/// Even passes over the carried points per substep. One leaves much of
/// the blow to the last, uneven pass.
const SHARED_PASSES: usize = 4;

/// Where a carried point is inside a body's thickness: the way out and
/// how far, and the place on the body's surface.
struct Touch {
    at: Vector,
    normal: Vector,
    depth: f32,
    surface: Vector,
}

impl ClothWorld {
    /// Pushes carried points out of the bodies by moving the points that
    /// carry them, with friction, and sets the carried points to match.
    ///
    /// The first passes work out every push from the same positions and
    /// share them out evenly. One after the other, the first point to
    /// land would take most of the blow and tip the body to its side. The
    /// last pass, one after the other, sees to whatever is left inside.
    pub(super) fn collide_carried(
        &self,
        run: &ClothRun,
        (x, prev): (&mut [Vector], &[Vector]),
        colliders: &[PosedCollider],
        h: f32,
        (afloat, reaction): (&Afloat, &mut Reaction),
    ) {
        let Some(extras) = run.extras.as_deref() else {
            return;
        };
        if extras.carried.is_empty() {
            return;
        }
        for _ in 0..SHARED_PASSES {
            if !self.share_carried(run, (x, prev), colliders, h, (afloat, reaction)) {
                break;
            }
        }
        for c in &extras.carried {
            let corners = c.by.map(|v| v as usize);
            for posed in colliders {
                let Some(touch) = self.touch_carried(run, c, (x, prev), posed) else {
                    continue;
                };
                let moved = pushed(run, c, &touch, (x, prev), posed, h);
                for (i, by) in corners.into_iter().zip(moved) {
                    x[i] += by;
                }
                let met = (posed.0, moved, [1.0; 4]);
                react(run, c, (&touch, met, h), (afloat, reaction));
            }
            x[c.point as usize] = place(c, x);
        }
    }

    /// The even pass: each carrying point moves by the average of the
    /// pushes it gets, weighted by how much it carries of each touching
    /// point. False if nothing touches.
    fn share_carried(
        &self,
        run: &ClothRun,
        (x, prev): (&mut [Vector], &[Vector]),
        colliders: &[PosedCollider],
        h: f32,
        (afloat, reaction): (&Afloat, &mut Reaction),
    ) -> bool {
        let carried = run.extras.as_deref().map_or(&[][..], |e| &e.carried);
        let mut touches = Vec::new();
        let mut shares: HashMap<usize, f32> = HashMap::new();
        for c in carried {
            for posed in colliders {
                let Some(touch) = self.touch_carried(run, c, (x, prev), posed) else {
                    continue;
                };
                let moved = pushed(run, c, &touch, (x, prev), posed, h);
                for (&i, w) in c.by.iter().zip(c.weights) {
                    *shares.entry(i as usize).or_default() += w;
                }
                touches.push((c, touch, posed.0, moved));
            }
        }
        let any = !touches.is_empty();
        for (c, touch, collider, moved) in touches {
            let share: [f32; 4] = std::array::from_fn(|k| {
                let all = shares[&(c.by[k] as usize)];
                if all > TINY { c.weights[k] / all } else { 0.0 }
            });
            let part: [Vector; 4] = std::array::from_fn(|k| moved[k] * share[k]);
            for (&i, by) in c.by.iter().zip(part) {
                x[i as usize] += by;
            }
            react(
                run,
                c,
                (&touch, (collider, part, share), h),
                (afloat, reaction),
            );
        }
        any
    }

    /// Whether `c` is inside the thickness of a body now, or went through
    /// a Mesh collider since `prev`.
    fn touch_carried(
        &self,
        run: &ClothRun,
        c: &Carried,
        (x, prev): (&[Vector], &[Vector]),
        (ci, pose, _, _, aabb): &PosedCollider,
    ) -> Option<Touch> {
        let r = run.desc.thickness;
        let at = place(c, x);
        if !aabb.loosened(r).contains_local_point(at) {
            return None;
        }
        let shape = &*self.colliders[*ci].shape;
        // Past a Mesh floor already: look from where it met it.
        let seen = through_mesh(shape, pose, place(c, prev), at, r).unwrap_or(at);
        let proj = shape.project_point(pose, seen, false);
        let offset = seen - proj.point;
        let distance = offset.length();
        if distance <= TINY {
            return None;
        }
        let side = if proj.is_inside { -1.0 } else { 1.0 };
        let normal = offset * (side / distance);
        let depth = r - side * distance + (seen - at).dot(normal);
        (depth > 0.0).then_some(Touch {
            at,
            normal,
            depth,
            surface: proj.point,
        })
    }
}

/// Where the points in `x` carry `c`.
fn place(c: &Carried, x: &[Vector]) -> Vector {
    (c.by.iter().zip(c.weights))
        .map(|(&i, b)| x[i as usize] * b)
        .sum()
}

/// How far a touch, with its friction, moves each of the points that
/// carry `c`.
fn pushed(
    run: &ClothRun,
    c: &Carried,
    touch: &Touch,
    (x, prev): (&[Vector], &[Vector]),
    (_, pose, lin, ang, _): &PosedCollider,
    h: f32,
) -> [Vector; 4] {
    let corners = c.by.map(|v| v as usize);
    let contact = Contact {
        pose,
        lin: *lin,
        ang: *ang,
        friction: run.desc.friction,
        h,
    };
    let was = corners.map(|i| x[i]);
    let mut now = was;
    contact.resolve(
        &[0, 1, 2, 3],
        &c.weights,
        touch.at,
        touch.normal,
        touch.depth,
        &corners.map(|i| run.inv_mass[i]),
        &mut now,
        &corners.map(|i| prev[i]),
    );
    std::array::from_fn(|k| now[k] - was[k])
}

/// Hands the body in `collider` the counterpart of what the points that
/// carry `c` were `moved`, each counting with its `share` of its mass.
fn react(
    run: &ClothRun,
    c: &Carried,
    (touch, (collider, moved, share), h): (&Touch, (usize, [Vector; 4], [f32; 4]), f32),
    (afloat, reaction): (&Afloat, &mut Reaction),
) {
    if !reaction.carries(collider) {
        return;
    }
    let corners = c.by.map(|v| v as usize);
    let mass: f32 = (corners.iter().zip(c.weights).zip(share))
        .map(|((&i, b), part)| run.mass[i] * b * part)
        .sum();
    let gained: Vec<(usize, Vector)> = (corners.into_iter().zip(moved))
        .map(|(i, by)| (i, by * (run.mass[i] / h)))
        .collect();
    reaction.add(afloat, collider, touch.surface, &gained, mass);
}
