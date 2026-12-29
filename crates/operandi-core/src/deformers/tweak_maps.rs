//! What Element Move does to a mesh's normal map and morph map while it
//! moves points (EMV-30, EMV-43, EMV-44, `element-move-2026-12-26`).
//!
//! Every point uses its own offset, its weight's share of the drag (EMV-53,
//! EMV-44).
use crate::editor::transform_options::{HandsOnOptions, MorphMode, NormalMaps};
use crate::{Mesh, TweakPlan};
use glam::DVec3;

/// Why Normal has nothing to work on in `mesh`, if so.
pub fn normal_refusal(mesh: &Mesh) -> Option<&'static str> {
    crate::vertex_normals::shown_map_name(mesh)
        .is_none()
        .then_some("The mesh has no vertex normal map")
}

/// Why Morph has nothing to work on in `mesh`, if so.
pub fn morph_refusal(mesh: &Mesh) -> Option<&'static str> {
    let none = mesh.attributes.relative_morphs.is_empty();
    none.then_some("The mesh has no morph map")
}

/// Applies Normal and Morph to `mesh`, whose points `plan` has just moved
/// from `base`.
pub(crate) fn carry_maps(mesh: &mut Mesh, base: &Mesh, plan: &TweakPlan, options: &HandsOnOptions) {
    let moved: Vec<(u32, DVec3)> = plan
        .moves
        .iter()
        .map(|&(v, _)| {
            let at = v as usize;
            (v, mesh.vertices[at] - base.vertices[at])
        })
        .collect();
    if options.normal_maps != NormalMaps::None {
        // EMV-30: Morph steps aside while Normal is on.
        turn_normals(mesh, base, &moved);
        if options.normal_maps == NormalMaps::Edit && normal_refusal(base).is_none() {
            for &(v, _) in &moved {
                mesh.vertices[v as usize] = base.vertices[v as usize];
            }
        }
        return;
    }
    if options.morph != MorphMode::None && !base.attributes.relative_morphs.is_empty() {
        carry_morphs(mesh, base, &moved, options.morph);
    }
}

/// EMV-44, EMV-54: what the move does to every morph map. A relative morph
/// follows the base by itself and an absolute one stays by itself, so each
/// choice has work on one kind only.
fn carry_morphs(mesh: &mut Mesh, base: &Mesh, moved: &[(u32, DVec3)], mode: MorphMode) {
    let attributes = &mut *mesh.attributes;
    for (name, morph) in &mut attributes.relative_morphs {
        let absolute = attributes.absolute_morphs.contains(name);
        for &(v, by) in moved {
            match (mode, absolute) {
                (MorphMode::Transform, true) => {
                    if let Some(place) = morph.get_mut(&v) {
                        *place += by;
                    }
                }
                (MorphMode::Keep, true) => {
                    // A point without a place of its own sits on the base.
                    morph.entry(v).or_insert(base.vertices[v as usize]);
                }
                (MorphMode::Keep, false) => {
                    let offset = morph.entry(v).or_insert(DVec3::ZERO);
                    *offset -= by;
                    if *offset == DVec3::ZERO {
                        morph.remove(&v);
                    }
                }
                _ => {}
            }
        }
    }
}

/// EMV-43: each stored normal at a moved point becomes itself plus the
/// point's offset, at length 1. Neighbours' normals stay.
fn turn_normals(mesh: &mut Mesh, base: &Mesh, moved: &[(u32, DVec3)]) {
    let Some(name) = crate::vertex_normals::shown_map_name(base) else {
        return;
    };
    let Some(rows) = mesh.attributes.corner_normals.get_mut(name) else {
        return;
    };
    let faces = base.point_faces();
    for &(v, by) in moved {
        for &f in faces.of(v) {
            let points = &base.faces[f as usize].vertices;
            let Some(row) = rows.get_mut(f as usize) else {
                continue;
            };
            for (corner, normal) in row.iter_mut().enumerate() {
                if points.get(corner) == Some(&v)
                    && let Some(turned) = normal.get().and_then(|n| (n + by).try_normalize())
                {
                    *normal = turned.into();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::normal_rows::NormalRow;
    use crate::{TweakElement, TweakGrab, TweakOptions};

    fn cube() -> Mesh {
        Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap()
    }

    /// Point 0 moved by `by` with these options.
    fn moved(base: &Mesh, by: DVec3, options: HandsOnOptions) -> Mesh {
        let grab = TweakGrab {
            item: 1,
            element: TweakElement::Vertex(0),
        };
        let world = glam::DMat4::IDENTITY;
        let plan =
            crate::tweak_plan(base, world, grab, Default::default(), Default::default()).unwrap();
        let mut mesh = base.clone();
        crate::tweak_apply(&mut mesh, base, &plan, by).unwrap();
        carry_maps(&mut mesh, base, &plan, &options);
        mesh
    }

    fn close(a: DVec3, b: DVec3) -> bool {
        a.distance(b) < 1e-3
    }

    /// EMV-43, the measured cases.
    #[test]
    fn emv43_normals_take_the_offset() {
        let third = DVec3::splat(0.577);
        let long = DVec3::new(0.302, 0.034, 0.);
        for (old, by, new) in [
            (third, DVec3::X * 0.2, DVec3::new(0.690, 0.512, 0.512)),
            (DVec3::Y, DVec3::X * 0.2, DVec3::new(0.196, 0.981, 0.)),
            (
                DVec3::new(-0.589, 0.589, 0.553),
                long,
                DVec3::new(-0.326, 0.707, 0.627),
            ),
        ] {
            let mut base = cube();
            let rows = base.faces.iter().map(|_| NormalRow::filled(4, old));
            let map = ("Vertex Normal".to_string(), rows.collect());
            base.attributes.corner_normals = [map].into();
            for (mode, moves, turns) in [
                (NormalMaps::None, true, false),
                (NormalMaps::Update, true, true),
                (NormalMaps::Edit, false, true),
            ] {
                let options = HandsOnOptions {
                    normal_maps: mode,
                    ..Default::default()
                };
                let mesh = moved(&base, by, options);
                let went = mesh.vertices[0] - base.vertices[0];
                assert!(
                    close(went, if moves { by } else { DVec3::ZERO }),
                    "{mode:?}"
                );
                for (f, face) in mesh.faces.iter().enumerate() {
                    for (c, &v) in face.vertices.iter().enumerate() {
                        let n = crate::vertex_normals::custom_corner_normal(&mesh, f, c).unwrap();
                        let want = if v == 0 && turns { new } else { old };
                        assert!(close(n, want), "{mode:?} {n} {want}");
                    }
                }
            }
        }
    }

    /// EMV-43: with no normal map every choice just moves the point.
    #[test]
    fn emv43_without_a_normal_map_the_point_moves() {
        let options = HandsOnOptions {
            normal_maps: NormalMaps::Edit,
            ..Default::default()
        };
        let mesh = moved(&cube(), DVec3::X, options);
        assert_eq!(mesh.vertices[0], cube().vertices[0] + DVec3::X);
    }

    /// EMV-44, the measured move on a relative and an absolute morph.
    #[test]
    fn emv44_every_morph_moves_along_or_stays() {
        let mut base = cube();
        let offset = DVec3::new(0., 0.2, 0.);
        let place = base.vertices[0] + offset;
        base.attributes.relative_morphs = [
            ("Follows".to_string(), [(0, offset)].into()),
            ("Place".to_string(), [(0, place)].into()),
        ]
        .into();
        base.attributes.absolute_morphs = ["Place".to_string()].into();
        let by = DVec3::new(0.336, 0.074, 0.);
        for (mode, relative, absolute) in [
            (MorphMode::None, offset, place),
            (MorphMode::Transform, offset, place + by),
            (MorphMode::Keep, DVec3::new(-0.336, 0.126, 0.), place),
        ] {
            let options = HandsOnOptions {
                morph: mode,
                ..Default::default()
            };
            let mesh = moved(&base, by, options);
            assert!(close(mesh.vertices[0], base.vertices[0] + by));
            let morphs = &mesh.attributes.relative_morphs;
            assert!(close(morphs["Follows"][&0], relative), "{mode:?}");
            assert!(close(morphs["Place"][&0], absolute), "{mode:?}");
        }
    }

    /// EMV-53, EMV-54: with a Range every point's maps take its own share of
    /// the drag, and Keep Positions gives a value to points that had none.
    #[test]
    fn emv53_partly_moved_points_use_their_own_offset() {
        let mut base = cube();
        let old = DVec3::Y;
        let rows = base.faces.iter().map(|_| NormalRow::filled(4, old));
        let map = ("Vertex Normal".to_string(), rows.collect());
        base.attributes.corner_normals = [map].into();
        base.attributes.relative_morphs = [("Smile".to_string(), Default::default())].into();
        let grab = TweakGrab {
            item: 1,
            element: TweakElement::Vertex(0),
        };
        let ranged = TweakOptions {
            range: 2.,
            ..Default::default()
        };
        let world = glam::DMat4::IDENTITY;
        let plan = crate::tweak_plan(&base, world, grab, ranged, Default::default()).unwrap();
        assert!(plan.moves.iter().any(|m| m.1 > 0. && m.1 < 1.));
        let run = |options: HandsOnOptions| {
            let mut mesh = base.clone();
            crate::tweak_apply(&mut mesh, &base, &plan, DVec3::X * 0.2).unwrap();
            carry_maps(&mut mesh, &base, &plan, &options);
            mesh
        };
        let turned = run(HandsOnOptions {
            normal_maps: NormalMaps::Update,
            ..Default::default()
        });
        let kept = run(HandsOnOptions {
            morph: MorphMode::Keep,
            ..Default::default()
        });
        for &(v, weight) in &plan.moves {
            let by = DVec3::X * 0.2 * weight;
            let (f, c) = (0..turned.faces.len())
                .find_map(|f| {
                    let points = &turned.faces[f].vertices;
                    Some((f, points.iter().position(|&p| p == v)?))
                })
                .unwrap();
            let normal = crate::vertex_normals::custom_corner_normal(&turned, f, c).unwrap();
            assert!(close(normal, (old + by).normalize()));
            let offset = kept.attributes.relative_morphs["Smile"].get(&v);
            assert!(close(offset.copied().unwrap_or_default(), -by));
        }
    }
}
