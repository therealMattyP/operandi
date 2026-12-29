//! A big scene draws every smooth mesh that can as patches, however small
//! (subdivision_view.rs `plan`; big-scene-perf, 2026-11-29): a film set is
//! thousands of small Subdivision meshes, whose stored surfaces took tens
//! of gigabytes. Items showing one mesh share one set of patches, and only
//! the meshes being edited keep an evaluated surface.
use crate::*;
use operandi_core::Shared;
use operandi_core::subdivision::{PATCH_MIN_PIECES, Toggle};
use std::sync::Arc;

/// A Subdivision sheet of `n` × `n` quads.
fn sheet(n: u32) -> operandi_core::Mesh {
    sheet_of(n, Toggle::Subdivision)
}

/// A sheet of `n` × `n` quads of the kind `kind` gives plain polygons.
fn sheet_of(n: u32, kind: Toggle) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f64 / n as f64 - 0.5, j as f64 / n as f64 - 0.5);
            mesh.vertices
                .push(DVec3::new(x, y, 0.1 * (x * 9.).sin() * (y * 7.).cos()));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                uv: None,
                material: Default::default(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    operandi_core::subdivision::toggle(&mesh, &[], kind).unwrap()
}

/// `count` items showing the one `mesh`, side by side.
fn instances(a: &mut Operandi, mesh: &Shared<operandi_core::Mesh>, count: usize) -> Vec<u64> {
    (0..count)
        .map(|k| {
            a.run(Command::NewMesh);
            let item = a.editor.scene.active_mut().unwrap();
            item.mesh = mesh.clone().into();
            item.transform.translation.x = 1.2 * k as f64;
            item.id
        })
        .collect()
}

/// Nine 60 × 60 sheets at level 2: 57,600 smooth pieces each, together
/// just over the line from which a scene is a big one.
const SHEETS: usize = 9;
fn sheets(a: &mut Operandi) -> Vec<u64> {
    let mesh = Shared::new(sheet(60));
    let ids = instances(a, &mesh, SHEETS);
    let each = operandi_core::subdivision::display_pieces(&mesh, &Default::default());
    assert!(each < PATCH_MIN_PIECES / 5, "each is a small mesh");
    assert!(each * SHEETS as u64 >= PATCH_MIN_PIECES);
    assert!(each * (SHEETS as u64 - 1) < PATCH_MIN_PIECES);
    ids
}

fn item(a: &Operandi, id: u64) -> &operandi_core::Item {
    a.editor.scene.items.iter().find(|i| i.id == id).unwrap()
}

/// `plan` for a frame showing the first `shown` of `ids`.
fn plan(a: &Operandi, frame: u64, ids: &[u64], shown: usize, kept: &[u64]) {
    a.subdivision_cache.plan(
        frame,
        ids[..shown].iter().map(|&id| item(a, id)),
        kept.iter().copied(),
        false,
        false,
    );
}

#[test]
fn a_big_scene_draws_its_small_smooth_meshes_as_patches() {
    let mut a = Operandi::empty();
    let ids = sheets(&mut a);
    let cache = &a.subdivision_cache;
    // One short of the line: each mesh keeps the stored surface.
    plan(&a, 1, &ids, SHEETS - 1, &[]);
    assert!(!cache.lean());
    assert!(cache.patches(item(&a, ids[0])).is_none());
    // Over it: every one draws as patches.
    plan(&a, 2, &ids, SHEETS, &[]);
    assert!(cache.lean());
    for &id in &ids {
        assert!(cache.patches(item(&a, id)).is_some());
    }
    // It stays a big scene until a fifth under the line, so a scene near
    // the line doesn't switch back and forth.
    plan(&a, 3, &ids, SHEETS - 1, &[]);
    assert!(cache.lean());
    plan(&a, 4, &ids, SHEETS - 3, &[]);
    assert!(!cache.lean());
    assert!(cache.patches(item(&a, ids[0])).is_none());
    // A procedural layer can't be drawn on patches yet: the size rule
    // stays per mesh.
    cache.plan(
        5,
        ids.iter().map(|&id| item(&a, id)),
        std::iter::empty(),
        true,
        false,
    );
    assert!(!cache.lean());
    // A view that reads stored surfaces (shadows, a see-through
    // override): the scene is still a big one, but the memory watch
    // weighs its unbuilt meshes as stored until two frames after.
    let all = || ids.iter().map(|&id| item(&a, id));
    cache.plan(6, all(), std::iter::empty(), false, false);
    assert!(cache.lean() && cache.patched(all(), false));
    cache.plan(7, all(), std::iter::empty(), false, true);
    cache.plan(7, all(), std::iter::empty(), false, false);
    assert!(cache.lean() && !cache.patched(all(), false));
    cache.plan(8, all(), std::iter::empty(), false, false);
    assert!(!cache.patched(all(), false));
    cache.plan(9, all(), std::iter::empty(), false, false);
    assert!(cache.patched(all(), false));
    assert!(!cache.patched(all(), true), "a procedural layer");
}

/// The memory watch reads the card before the first view of a scene just
/// opened has drawn (view_ui.rs), so before any `plan`: it sizes the scene
/// up itself. Weighing every mesh as a stored surface on that first
/// reading boxed 3,018 of a film set's items, and 966,441 of another's,
/// for memory they never took.
#[test]
fn a_big_scene_just_opened_is_weighed_as_patches_before_its_first_frame() {
    let mut a = Operandi::empty();
    let mesh = Shared::new(sheet_of(60, Toggle::CatmullClark));
    let ids = instances(&mut a, &mesh, SHEETS + 1);
    assert!(!a.subdivision_cache.lean(), "no view has drawn yet");
    let weights = a.item_triangles();
    let of = |id: u64| weights.iter().find(|w| w.0 == id).unwrap().1;
    let shared = 3_600_u64.div_ceil(SHEETS as u64 + 1) + 3_600 / 12 + 2;
    assert_eq!(of(ids[0]), shared, "its share of the patches and its own");
    assert!(weights.iter().all(|w| !w.2), "nothing is built");
    let stored = 3_600 * 16 * 2;
    assert!(of(ids[0]) * 50 < stored);
    // A small scene's meshes are weighed as they will draw: stored.
    let mut a = Operandi::empty();
    let ids = instances(&mut a, &mesh, 2);
    let weights = a.item_triangles();
    assert_eq!(weights.iter().find(|w| w.0 == ids[0]).unwrap().1, stored);
}

#[test]
fn a_mesh_with_locked_polygons_keeps_the_stored_surface() {
    let mut a = Operandi::empty();
    let ids = sheets(&mut a);
    let locked = ids[4];
    let entry = a
        .editor
        .scene
        .items
        .iter_mut()
        .find(|i| i.id == locked)
        .unwrap();
    entry.elements.locked.faces.insert(3);
    plan(&a, 1, &ids, SHEETS, &[]);
    let cache = &a.subdivision_cache;
    assert!(cache.lean());
    assert!(cache.patches(item(&a, locked)).is_none());
    assert!(cache.patches(item(&a, ids[0])).is_some());
}

#[test]
fn items_showing_one_mesh_share_one_set_of_patches() {
    let mut a = Operandi::empty();
    let ids = sheets(&mut a);
    plan(&a, 1, &ids, SHEETS, &[]);
    let nets: Vec<_> = ids
        .iter()
        .map(|&id| a.subdivision_cache.patches(item(&a, id)).unwrap())
        .collect();
    assert!(nets.iter().all(|n| Arc::ptr_eq(n, &nets[0])));
    assert_eq!(a.subdivision_cache.patch_builds(), 1);

    // One of them edited (a point moved): it gets its own, updated near
    // the point as a drag always is, and the others keep theirs.
    let moved = |a: &mut Operandi, id: u64, by: f64| {
        let entry = a
            .editor
            .scene
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .unwrap();
        let mut mesh = (*entry.mesh).clone();
        mesh.vertices[70].z += by;
        mesh
    };
    let updates = a.subdivision_cache.updates();
    let mesh = moved(&mut a, ids[3], 0.1);
    let entry = a.editor.scene.items.iter_mut().find(|i| i.id == ids[3]);
    entry.unwrap().mesh = mesh.into();
    let own = a.subdivision_cache.patches(item(&a, ids[3])).unwrap();
    assert!(!Arc::ptr_eq(&own, &nets[0]));
    assert_eq!(a.subdivision_cache.patch_builds(), 1);
    assert_eq!(a.subdivision_cache.updates(), updates + 1);
    let fresh = operandi_core::subdivision::patches::build(&item(&a, ids[3]).mesh, 2).unwrap();
    assert!(own.controls == fresh.controls, "as a full build gives");
    let other = a.subdivision_cache.patches(item(&a, ids[4])).unwrap();
    assert!(Arc::ptr_eq(&other, &nets[0]));
    assert!(other.controls != fresh.controls);

    // Two items moved to the very same new mesh (instances edited
    // together): updated once, shared again.
    let mesh = Shared::new(moved(&mut a, ids[5], 0.2));
    for id in [ids[5], ids[6]] {
        let entry = a.editor.scene.items.iter_mut().find(|i| i.id == id);
        entry.unwrap().mesh = mesh.clone().into();
    }
    let first = a.subdivision_cache.patches(item(&a, ids[5])).unwrap();
    let second = a.subdivision_cache.patches(item(&a, ids[6])).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(a.subdivision_cache.updates(), updates + 2);
    assert_eq!(a.subdivision_cache.patch_builds(), 1);
}

#[test]
fn only_the_meshes_being_edited_keep_an_evaluated_surface() {
    let mut a = Operandi::empty();
    let ids = sheets(&mut a);
    let cache = &a.subdivision_cache;
    let kept = [ids[0]];
    plan(&a, 1, &ids, SHEETS, &kept);
    for &id in &ids {
        cache.patches(item(&a, id)).unwrap();
    }
    // Picking and hiding ask through `smooth`: the edited mesh has its
    // surface made, the others go by their cage.
    assert!(cache.smooth(item(&a, ids[0])).is_some());
    assert!(cache.smooth(item(&a, ids[1])).is_none());
    assert_eq!(cache.full_builds(), 1);
    // The rollover asks for one outright (the pointer rests on it): made,
    // held while it is asked for, and let go once nobody does.
    assert!(cache.get(item(&a, ids[2])).is_some());
    assert_eq!(cache.full_builds(), 2);
    plan(&a, 2, &ids, SHEETS, &kept);
    assert!(cache.smooth(item(&a, ids[2])).is_some(), "still held");
    plan(&a, 3, &ids, SHEETS, &kept);
    assert!(cache.smooth(item(&a, ids[2])).is_none(), "let go");
    assert!(cache.smooth(item(&a, ids[0])).is_some());
    assert_eq!(cache.full_builds(), 2, "the edited mesh kept its own");
    // The same frame planned again (a second view) lets nothing go.
    assert!(cache.get(item(&a, ids[2])).is_some());
    plan(&a, 3, &ids, SHEETS, &kept);
    plan(&a, 3, &ids, SHEETS, &kept);
    assert!(cache.smooth(item(&a, ids[2])).is_some());
}

#[test]
fn picking_makes_a_surface_only_for_the_mesh_being_edited() {
    let mut a = Operandi::empty();
    let ids = sheets(&mut a);
    plan(&a, 1, &ids, SHEETS, &[ids[0]]);
    a.surface_cache.get(&a.editor.scene, &a.subdivision_cache);
    assert_eq!(a.subdivision_cache.full_builds(), 1);
    let parts = a.surface_cache.part_builds();
    assert_eq!(parts, SHEETS as u64);
    // Another mesh becomes the one edited: its part is built again, on
    // its surface now, and so is the part of the one no longer edited.
    plan(&a, 2, &ids, SHEETS, &[ids[1]]);
    a.surface_cache.get(&a.editor.scene, &a.subdivision_cache);
    assert_eq!(a.surface_cache.part_builds(), parts + 2);
    assert_eq!(a.subdivision_cache.full_builds(), 2);
    // Nothing changed: the surface is the one held.
    plan(&a, 3, &ids, SHEETS, &[ids[1]]);
    let builds = a.surface_cache.builds();
    a.surface_cache.get(&a.editor.scene, &a.subdivision_cache);
    assert_eq!(a.surface_cache.builds(), builds);
}

#[test]
fn the_memory_watch_counts_patches_lighter_than_their_triangles() {
    let mut a = Operandi::empty();
    let ids = sheets(&mut a);
    let resident = crate::gpu_scene::Resident::default();
    let it = item(&a, ids[0]);
    // 3,600 quads: 16 pieces of two triangles each stored, or four
    // patches each, a quarter of a triangle's weight a patch.
    assert_eq!(resident.triangles(it), (3_600 * 16 * 2, false));
    assert_eq!(
        resident.weight(it, false, false, 1),
        (3_600 * 16 * 2, false)
    );
    assert_eq!(resident.weight(it, true, false, 1), (3_600, false));
    // Nine items showing it: a ninth of the patches each, and the looks
    // and placement each adds of its own.
    assert_eq!(
        resident.weight(it, true, false, 9),
        (400 + 3_600 / 12 + 2, false)
    );
    // Outside a big scene nothing is shared.
    assert_eq!(
        resident.weight(it, false, false, 9),
        (3_600 * 16 * 2, false)
    );

    // Catmull-Clark polygons at level 2 weigh the same either way; the
    // meshes being edited keep their stored surface in a big scene too.
    let mesh = Shared::new(sheet_of(60, Toggle::CatmullClark));
    let ids = instances(&mut a, &mesh, 2);
    let it = item(&a, ids[0]);
    let stored = (3_600 * 16 * 2, false);
    assert_eq!(resident.weight(it, false, false, 1), stored);
    assert_eq!(resident.weight(it, true, false, 1), (3_600, false));
    assert_eq!(resident.weight(it, true, true, 1), stored);
    let shared = (400 + 3_600 / 12 + 2, false);
    assert_eq!(resident.weight(it, true, false, 9), shared);
}

/// Catmull-Clark meshes (every mesh of a scene brought in from USD) draw
/// as patches in a big scene, sharing them as Subdivision meshes do,
/// except the ones being edited, which keep the stored surface (it
/// updates near a drag's points; the patches are built again whole).
#[test]
fn a_big_scene_draws_catmull_clark_meshes_as_patches_unless_edited() {
    use operandi_core::subdivision::{BoundaryRule, SubdivisionSettings};
    let mut a = Operandi::empty();
    let mesh = Shared::new(sheet_of(60, Toggle::CatmullClark));
    let ids = instances(&mut a, &mesh, SHEETS);
    let cache = &a.subdivision_cache;
    // One short of a big scene: the stored surface.
    plan(&a, 1, &ids, SHEETS - 1, &[]);
    assert!(!cache.lean());
    assert!(cache.patches(item(&a, ids[0])).is_none());
    // A big one, the third sheet being edited.
    plan(&a, 2, &ids, SHEETS, &[ids[2]]);
    assert!(cache.lean());
    assert!(cache.patches(item(&a, ids[2])).is_none());
    assert!(cache.edited(ids[2]) && !cache.edited(ids[3]));
    let nets: Vec<_> = ids
        .iter()
        .filter(|&&id| id != ids[2])
        .map(|&id| cache.patches(item(&a, id)).unwrap())
        .collect();
    assert!(nets[0].polygonal());
    assert!(nets.iter().all(|n| Arc::ptr_eq(n, &nets[0])));
    assert_eq!(cache.patch_builds(), 1);
    // Four patches a polygon, each the stored surface's four polygons.
    assert_eq!(nets[0].patches.len(), 3_600 * 4);
    assert_eq!(nets[0].triangles(), 3_600 * 16 * 2);
    // Only the edited mesh has its surface made.
    assert!(cache.smooth(item(&a, ids[2])).is_some());
    assert!(cache.smooth(item(&a, ids[3])).is_none());
    assert_eq!(cache.full_builds(), 1);
    // No longer edited: it takes the others' patches.
    plan(&a, 3, &ids, SHEETS, &[]);
    let net = cache.patches(item(&a, ids[2])).unwrap();
    assert!(Arc::ptr_eq(&net, &nets[0]));
    assert_eq!(cache.patch_builds(), 1);

    // Its geometry is then the patches and each polygon's look: no
    // stored triangles.
    let it = item(&a, ids[0]).clone();
    let (geometry, ..) = a
        .resident_cache
        .item_patched(
            &it,
            glam::DMat4::IDENTITY,
            None,
            None,
            Some(&net),
            &Default::default(),
            false,
            &|_| false,
        )
        .unwrap();
    assert!(geometry.fill.is_empty());
    let draw = geometry.patches.as_ref().unwrap();
    assert!(Arc::ptr_eq(&draw.net, &net));
    assert_eq!(draw.looks.len(), 3_600);
    assert_eq!(
        a.resident_cache.weight(&it, true, false, 1),
        (3_600, true),
        "as counted before it was built"
    );

    // Another boundary rule is another surface; another level keeps the
    // stored one.
    let set = |a: &mut Operandi, id: u64, settings: SubdivisionSettings| {
        let entry = a.editor.scene.items.iter_mut().find(|i| i.id == id);
        entry.unwrap().subdivision = Some(settings);
    };
    set(
        &mut a,
        ids[5],
        SubdivisionSettings {
            boundary_rule: BoundaryRule::Smooth,
            ..Default::default()
        },
    );
    set(
        &mut a,
        ids[6],
        SubdivisionSettings {
            catmull_clark_level: 3,
            ..Default::default()
        },
    );
    let cache = &a.subdivision_cache;
    let smooth = cache.patches(item(&a, ids[5])).unwrap();
    assert!(!Arc::ptr_eq(&smooth, &nets[0]));
    assert!(smooth.controls != nets[0].controls);
    assert_eq!(cache.patch_builds(), 2);
    assert!(cache.patches(item(&a, ids[6])).is_none());

    // A mesh moved while nobody edits it (a deformer, a script): its
    // patches are built again, the ones a fresh build gives.
    let moved = Shared::new(bumped(&a, ids[7], 0.3));
    let entry = a.editor.scene.items.iter_mut().find(|i| i.id == ids[7]);
    entry.unwrap().mesh = moved.clone().into();
    let cache = &a.subdivision_cache;
    let own = cache.patches(item(&a, ids[7])).unwrap();
    assert!(!Arc::ptr_eq(&own, &nets[0]));
    assert_ne!(own.topology, nets[0].topology);
    let (_, fresh) = operandi_core::subdivision::patches::PatchState::for_settings(
        &moved,
        &SubdivisionSettings::default(),
    )
    .unwrap();
    assert!(own.controls == fresh.controls && own.normals == fresh.normals);
    assert!(own.controls != nets[0].controls);
}

/// A long row of small sheets of one mesh, together just over the line
/// from which a scene is a big one, seen close: the first few fill the
/// view with cage polygons a few points across (so the fill shows between
/// the wire), the rest run off into the distance.
const ROW: usize = 36;
fn row(a: &mut Operandi, kind: Toggle) -> Vec<u64> {
    let mesh = Shared::new(sheet_of(30, kind));
    let ids = instances(a, &mesh, ROW);
    let each = operandi_core::subdivision::display_pieces(&mesh, &Default::default());
    assert!(each * ROW as u64 >= PATCH_MIN_PIECES);
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.target = DVec3::new(0.6, 0., 0.);
    a.camera.distance *= 0.06;
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    ids
}

/// The row drawn as patches and from stored surfaces: the pictures, or
/// `None` without a graphics device. `stored_items`: how many of the row
/// draw from a stored surface even in the patch picture.
fn row_pictures(kind: Toggle, name: &str, stored_items: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    let picture = |patches: bool| {
        let state = crate::performance_tests::headless_gpu()?;
        crate::subd_gpu::set_off(!patches);
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
        a.selection_preferences.selection_xray = 0;
        // Patch wire fades by the cage edge's length and the stored
        // surface's traced cage edges never fade (subd_gpu.rs
        // `vs_patch_edge`), so the surfaces are compared with Fade
        // Wireframe on Small Polygons off.
        a.viewport_preferences.fade_small_wire = false;
        // Nothing selected but the last made (the mesh being edited).
        row(&mut a, kind);
        for _ in 0..3 {
            crate::tests::draw(&mut a, &ctx, vec2(900., 600.), vec![]);
        }
        crate::subd_gpu::set_off(false);
        let gpu = a.viewport_gpu.as_ref().unwrap();
        if patches {
            assert_eq!(gpu.patched_items(), ROW - stored_items);
            assert_eq!(a.subdivision_cache.patch_builds(), 1);
            // None but the mesh being edited (the last made): its point
            // dots sit on its surface.
            assert!(a.subdivision_cache.full_builds() <= 1);
        } else {
            assert_eq!(gpu.patched_items(), 0);
        }
        let (_, size, rgba) = gpu.read_views().into_iter().next()?;
        // For a person to look at, when OPERANDI_CAPTURE_DIR is set.
        if let Ok(dir) = std::env::var("OPERANDI_CAPTURE_DIR")
            && let Some(image) = image::RgbaImage::from_raw(size[0], size[1], rgba.clone())
        {
            let way = if patches { "patches" } else { "stored" };
            let _ = image.save(std::path::Path::new(&dir).join(format!("{name} {way}.png")));
        }
        Some(rgba)
    };
    Some((picture(true)?, picture(false)?))
}

/// `new` is `old` but for under 1% of the drawn pixels, and the fill
/// shows: the sheets aren't all wire.
fn same_picture(new: &[u8], old: &[u8]) {
    let differ = new
        .chunks(4)
        .zip(old.chunks(4))
        .filter(|(p, q)| p.iter().zip(*q).any(|(a, b)| a.abs_diff(*b) > 24))
        .count();
    let drawn = old.chunks(4).filter(|p| p[3] > 0).count();
    println!("{differ} of {drawn} pixels differ by more than 24/255");
    assert!(drawn > 20_000, "the sheets weren't drawn: {drawn} pixels");
    assert!(
        differ * 100 < drawn,
        "{differ} of {drawn} pixels differ by more than 24/255"
    );
}

/// The whole frame on a real (headless) card: a row of small sheets of one
/// mesh draws as patches from one build, no evaluated surface is made for
/// those nobody edits, and the picture is the stored one's.
#[test]
fn a_big_scene_draws_through_patches_and_makes_no_stored_surfaces() {
    let Some((new, old)) = row_pictures(Toggle::Subdivision, "big scene", 0) else {
        println!("no graphics device");
        return;
    };
    same_picture(&new, &old);
}

/// The same row of Catmull-Clark sheets: every one but the mesh being
/// edited draws as patches, and the picture is the stored one's: the same
/// points, shading and wire.
#[test]
fn a_big_scene_draws_catmull_clark_patches_as_the_stored_surface() {
    let Some((new, old)) = row_pictures(Toggle::CatmullClark, "big scene catmull-clark", 1) else {
        println!("no graphics device");
        return;
    };
    same_picture(&new, &old);
}

/// The sheets on a graphics card, looked at from above one corner.
fn staged() -> Option<(Operandi, Context, Vec<u64>)> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.selection_preferences.selection_xray = 0;
    let ids = sheets(&mut a);
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    Some((a, ctx, ids))
}

fn drawn(a: &mut Operandi, ctx: &Context) -> Vec<u8> {
    for _ in 0..3 {
        crate::tests::draw(a, ctx, vec2(900., 600.), vec![]);
    }
    let gpu = a.viewport_gpu.as_ref().unwrap();
    let (_, _, rgba) = gpu.read_views().into_iter().next().unwrap();
    rgba
}

/// A bump raised in the middle of `id`'s mesh (the same polygons, moved,
/// as a drag leaves them).
fn bumped(a: &Operandi, id: u64, by: f64) -> operandi_core::Mesh {
    let mut mesh = (*item(a, id).mesh).clone();
    for j in 25..=35 {
        for i in 25..=35 {
            mesh.vertices[j * 61 + i].z += by;
        }
    }
    mesh
}

/// One item moved alone, then two moved together to one new mesh.
fn edit(a: &mut Operandi, ids: &[u64]) {
    let set = |a: &mut Operandi, id: u64, mesh: &Shared<operandi_core::Mesh>| {
        let entry = a.editor.scene.items.iter_mut().find(|i| i.id == id);
        entry.unwrap().mesh = mesh.clone().into();
    };
    let alone = Shared::new(bumped(a, ids[3], 0.3));
    set(a, ids[3], &alone);
    let together = Shared::new(bumped(a, ids[5], -0.3));
    set(a, ids[5], &together);
    set(a, ids[6], &together);
}

/// On the card too, items showing one mesh share its patches: they are
/// sent once. An item whose mesh moves away gets lists of its own and
/// leaves the others' alone; items moved together share the new ones. The
/// picture is the one the same scene draws when made that way from
/// nothing.
#[test]
fn items_showing_one_mesh_send_its_patches_to_the_card_once() {
    let Some((mut a, ctx, ids)) = staged() else {
        println!("no graphics device");
        return;
    };
    let before = drawn(&mut a, &ctx);
    let uploads = |a: &Operandi| a.viewport_gpu.as_ref().unwrap().patch_net_uploads();
    assert_eq!(a.viewport_gpu.as_ref().unwrap().patched_items(), SHEETS);
    assert_eq!(uploads(&a), 1, "nine items, one mesh");

    edit(&mut a, &ids);
    let after = drawn(&mut a, &ctx);
    assert_eq!(
        uploads(&a),
        3,
        "one more for the lone item, one for the pair"
    );
    assert!(after != before, "the bumps show");

    let (mut b, ctx, ids) = staged().unwrap();
    edit(&mut b, &ids);
    let fresh = drawn(&mut b, &ctx);
    assert_eq!(uploads(&b), 3);
    let differ = after
        .chunks(4)
        .zip(fresh.chunks(4))
        .filter(|(p, q)| p != q)
        .count();
    assert_eq!(
        differ, 0,
        "{differ} pixels differ from a scene made that way"
    );

    // The lone item dragged on: nobody else draws from its lists, so they
    // are rewritten where they changed, not sent again.
    let mesh = Shared::new(bumped(&a, ids[3], 0.2));
    let entry = a.editor.scene.items.iter_mut().find(|i| i.id == ids[3]);
    entry.unwrap().mesh = mesh.into();
    let dragged = drawn(&mut a, &ctx);
    assert_eq!(uploads(&a), 3);
    assert!(dragged != after);
}

/// Every placement owns its looks and uniforms. Only the last placement
/// frees the control net used by all the generated sheets.
#[test]
fn boxing_the_last_patch_instance_releases_the_shared_net() {
    let Some((mut app, ctx, ids)) = staged() else {
        return;
    };
    drawn(&mut app, &ctx);
    let gpu = app.viewport_gpu.as_mut().unwrap();
    let mut releases = Vec::new();
    for id in ids {
        let before = gpu.held_bytes();
        gpu.release_mesh_buffers(id);
        releases.push(before - gpu.held_bytes());
    }
    assert!(releases[0] > 0);
    assert!(releases.last().unwrap() > &releases[0]);
}

/// A scene fills in over frames (gpu_memory.rs `Fill`): each frame builds
/// the items not built yet for a bounded time and leaves the rest as
/// boxes, the mesh being edited always built.
#[test]
fn a_scene_fills_in_over_frames() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.force_resident = true;
    let mesh = Shared::new(sheet(4));
    let ids = instances(&mut a, &mesh, 6);
    let built = |a: &Operandi| ids.iter().filter(|&&id| a.resident_cache.holds(id)).count();
    // No time at all: the mesh being edited and one more each frame.
    a.gpu_memory.fill.time = Some(std::time::Duration::ZERO);
    let size = vec2(900., 600.);
    crate::tests::draw(&mut a, &ctx, size, vec![]);
    assert!(a.resident_cache.holds(ids[5]), "the mesh being edited");
    assert_eq!((built(&a), a.gpu_memory.fill.waiting), (2, 4));
    assert_eq!(
        a.gpu_memory.fill.note().as_deref(),
        Some("Loading: 33% · 4 items still to draw")
    );
    for left in (0..4).rev() {
        crate::tests::draw(&mut a, &ctx, size, vec![]);
        assert_eq!((built(&a), a.gpu_memory.fill.waiting), (6 - left, left));
        // How far the view has filled in, by polygons (the items are the
        // same size): what the view's loading bar shows.
        let filled = (left > 0).then(|| 1. - left as f32 / 6.);
        assert_eq!(a.gpu_memory.fill.filled(), filled);
    }
    assert_eq!(a.gpu_memory.fill.note(), None);
    // Built items never wait again, whatever the time.
    crate::tests::draw(&mut a, &ctx, size, vec![]);
    assert_eq!((built(&a), a.gpu_memory.fill.waiting), (6, 0));

    // With no limit (tests, picture captures) one frame builds them all.
    let mut a = Operandi::empty();
    a.force_resident = true;
    assert_eq!(a.gpu_memory.fill.time, None);
    let ids = instances(&mut a, &mesh, 6);
    crate::tests::draw(&mut a, &ctx, size, vec![]);
    assert!(ids.iter().all(|&id| a.resident_cache.holds(id)));
    assert_eq!(a.gpu_memory.fill.waiting, 0);
}

/// `prepare` makes on worker threads the very patches `patches` would
/// make one mesh after another, once a mesh however many items show it.
#[test]
fn patches_made_ahead_are_the_ones_made_one_by_one() {
    let mut a = Operandi::empty();
    let ids = sheets(&mut a);
    let other = Shared::new(sheet_of(30, Toggle::CatmullClark));
    let more = instances(&mut a, &other, 3);
    let all: Vec<u64> = ids.iter().chain(&more).copied().collect();
    let planned = |a: &Operandi| {
        a.subdivision_cache.plan(
            1,
            all.iter().map(|&id| item(a, id)),
            std::iter::empty(),
            false,
            false,
        )
    };
    planned(&a);
    let cache = &a.subdivision_cache;
    cache.prepare(all.iter().map(|&id| item(&a, id)), None);
    assert_eq!(cache.patch_builds(), 2, "one a mesh");
    let ahead: Vec<_> = all
        .iter()
        .map(|&id| cache.patches(item(&a, id)).unwrap())
        .collect();
    assert_eq!(cache.patch_builds(), 2, "the view makes none again");
    assert!(Arc::ptr_eq(&ahead[0], &ahead[SHEETS - 1]));
    assert!(Arc::ptr_eq(&ahead[SHEETS], &ahead[SHEETS + 2]));
    // Made again is nothing new.
    cache.prepare(all.iter().map(|&id| item(&a, id)), None);
    assert_eq!(cache.patch_builds(), 2);

    // The same lists as a cache that was never told ahead.
    a.subdivision_cache = Default::default();
    planned(&a);
    let cache = &a.subdivision_cache;
    for (&id, ahead) in all.iter().zip(&ahead) {
        let net = cache.patches(item(&a, id)).unwrap();
        assert!(net.controls.iter().eq(ahead.controls.iter()));
        assert!(net.normals.iter().eq(ahead.normals.iter()));
        assert_eq!((&*net.patches, &*net.wire), (&*ahead.patches, &*ahead.wire));
    }
    assert_eq!(cache.patch_builds(), 2);
}

/// A big scene's selected smooth mesh moving in Item mode (a morph playing,
/// an undo): the card draws its wire, so it had no strokes and kept no
/// blocks for them, and the next frame took it for a mesh with blocks to
/// patch and crashed. It shows its new shape at every frame.
#[test]
fn a_smooth_mesh_on_the_card_moves_in_item_mode() {
    // The scene's meshes with the `moving` one pushed up by `up`, drawn;
    // then again at each of `later`.
    let picture = |up: f64, later: &[f64]| {
        let state = crate::performance_tests::headless_gpu()?;
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
        a.camera.view = crate::camera::View::Perspective;
        let ids = sheets(&mut a);
        a.run(Command::Mode(Mode::Item));
        // The selected one: its lists stay for an edit to patch.
        let moving = ids[SHEETS - 1];
        a.frame(false);
        let rest = item(&a, moving).mesh.shared().clone();
        for up in std::iter::once(&up).chain(later) {
            let mut mesh = (*rest).clone();
            for v in &mut mesh.vertices {
                v.z += up * (v.x * 9.).cos();
            }
            let items = &mut a.editor.scene.items;
            items.iter_mut().find(|i| i.id == moving).unwrap().mesh = mesh.into();
            for _ in 0..3 {
                crate::tests::draw(&mut a, &ctx, vec2(900., 600.), vec![]);
            }
        }
        let gpu = a.viewport_gpu.as_ref().unwrap();
        assert_eq!(gpu.patched_items(), SHEETS, "drawn on the card");
        gpu.read_views().into_iter().next().map(|(_, _, rgba)| rgba)
    };
    let (Some(rest), Some(moved), Some(fresh)) = (
        picture(0., &[]),
        picture(0., &[0.1, 0.2]),
        picture(0.2, &[]),
    ) else {
        println!("no graphics device");
        return;
    };
    let most = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(p, q)| p.abs_diff(*q)).max();
    assert!(most(&rest, &fresh) > Some(40), "the move shows");
    assert!(most(&moved, &fresh) <= Some(2), "as one opened there");
}
