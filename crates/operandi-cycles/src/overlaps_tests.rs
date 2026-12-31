//! Overlapping faces in one plane (overlaps.rs): which face moves, what
//! stays put, and that Cycles lights the overlap like the faces beside it.
use super::*;
use crate::overlaps::separate_overlaps;

/// A box item per centre, size and material.
fn scene_of(boxes: &[([f64; 3], [f64; 3], &str)]) -> Scene {
    let mut scene = Scene::default();
    for (centre, size, material) in boxes {
        scene.new_mesh().unwrap();
        scene.active_mut().unwrap().mesh = painted_box(*centre, *size, material).into();
    }
    for (name, color) in [("Red", [0.8, 0.1, 0.1]), ("Blue", [0.1, 0.1, 0.8])] {
        let material = operandi_core::Material {
            color,
            ..Default::default()
        };
        scene.materials.insert(name.into(), material);
    }
    scene
}

fn painted_box(centre: [f64; 3], size: [f64; 3], material: &str) -> operandi_core::Mesh {
    let (centre, size) = (DVec3::from(centre), DVec3::from(size));
    let mut mesh = operandi_core::Mesh::box_mesh(centre, size, 1).unwrap();
    for face in mesh.faces.iter_mut() {
        face.material = material.into();
    }
    mesh
}

const WIDE: ([f64; 3], [f64; 3]) = ([0.0, 0.0, -0.5], [3.0, 1.0, 1.0]);
const TALL: ([f64; 3], [f64; 3]) = ([0.0, 0.0, -0.5], [1.0, 3.0, 1.0]);

/// Two boxes crossing like a plus sign, front faces at z = 0.
fn plus(first: &str, second: &str) -> Scene {
    scene_of(&[(WIDE.0, WIDE.1, first), (TALL.0, TALL.1, second)])
}

/// Both boxes in one mesh, after a far-off Blue one, so that Blue is the
/// item's first surface.
fn plus_in_one_mesh() -> Scene {
    let mut scene = scene_of(&[([9.0; 3], [1.0; 3], "Blue")]);
    let item = scene.active_mut().unwrap();
    let mut mesh = (*item.mesh).clone();
    for (shape, material) in [(WIDE, "Red"), (TALL, "Blue")] {
        let more = painted_box(shape.0, shape.1, material);
        let first = mesh.vertices.len() as u32;
        mesh.vertices.extend(more.vertices.iter().copied());
        for face in more.faces.iter() {
            let mut face = face.clone();
            face.vertices = face.vertices.iter().map(|v| v + first).collect();
            mesh.faces.push(face);
        }
    }
    item.mesh = mesh.into();
    scene
}

/// The front-most z of a mesh in the world.
fn front(mesh: &RenderMesh) -> f32 {
    let z = mesh.world_positions().into_iter().map(|p| p[2]);
    z.fold(f32::NEG_INFINITY, f32::max)
}

fn sheet(triangles: Vec<[u32; 3]>) -> RenderMesh {
    RenderMesh {
        positions: vec![
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ]
        .into(),
        smooth: vec![0; triangles.len()].into(),
        triangles: triangles.into(),
        ..Default::default()
    }
}

#[test]
fn the_later_item_comes_out_a_hair() {
    let mut meshes = scene_meshes(&plus("Red", "Blue")).unwrap();
    let before = meshes.clone();
    assert!(separate_overlaps(&mut meshes) > 0);
    assert_eq!(meshes[0], before[0], "the item underneath stays");
    let out = front(&meshes[1]);
    assert!(out > 0.0 && out < 2e-5, "{out}");
    // Closed as before: the same triangles on the same number of points.
    assert_eq!(meshes[1].triangles, before[1].triangles);
    assert_eq!(meshes[1].positions.len(), before[1].positions.len());
    // Apart now: nothing left to do.
    assert_eq!(separate_overlaps(&mut meshes), 0);
}

#[test]
fn in_one_mesh_the_later_polygon_comes_out() {
    let mut meshes = scene_meshes(&plus_in_one_mesh()).unwrap();
    assert_eq!(meshes[0].material_name, "Blue", "blue is listed first");
    let red = meshes[1].clone();
    assert!(separate_overlaps(&mut meshes) > 0);
    assert_eq!(meshes[1], red);
    let highest = meshes[0].positions.iter().filter(|p| p[2] < 1.0);
    let highest = highest.map(|p| p[2]).fold(f32::NEG_INFINITY, f32::max);
    assert!(highest > 0.0, "{highest}");
}

/// Boxes a millimetre apart and the neighbours in a flat grid are left as
/// they are.
#[test]
fn faces_that_do_not_overlap_stay_put() {
    for boxes in [
        [WIDE, ([0.0, 0.0, -0.501], [1.0, 3.0, 1.0])],
        [WIDE, ([5.0, 0.0, -0.5], [1.0, 1.0, 1.0])],
    ] {
        let boxes: Vec<_> = boxes.iter().map(|b| (b.0, b.1, "Red")).collect();
        let mut meshes = scene_meshes(&scene_of(&boxes)).unwrap();
        let before = meshes.clone();
        assert_eq!(separate_overlaps(&mut meshes), 0, "{boxes:?}");
        assert_eq!(meshes, before);
    }
    // A flat grid's neighbours share edges and corners only.
    let side = 40u32;
    let points = (0..=side).flat_map(|y| (0..=side).map(move |x| (x, y)));
    let mut grid = sheet(Vec::new());
    grid.positions = points
        .map(|(x, y)| [x as f32 * 0.1, y as f32 * 0.1, 0.0])
        .collect();
    for (x, y) in (0..side).flat_map(|y| (0..side).map(move |x| (x, y))) {
        let a = y * (side + 1) + x;
        let b = a + side + 1;
        grid.triangles.extend([[a, a + 1, b + 1], [a, b + 1, b]]);
    }
    grid.smooth = vec![0; grid.triangles.len()].into();
    assert_eq!(separate_overlaps(&mut [grid]), 0);
}

/// A polygon and its flipped twin on the same four points: the twin takes
/// points of its own and shows on its own side.
#[test]
fn twins_on_the_same_points_come_apart() {
    for (twin, side) in [
        ([[0, 1, 2], [0, 2, 3]], 1.0),
        ([[2, 1, 0], [3, 2, 0]], -1.0),
    ] {
        let first = [[0, 1, 2], [0, 2, 3]];
        let mut meshes = vec![sheet([first, twin].concat())];
        meshes[0].motion.positions = vec![meshes[0].positions.to_owned_value(); 3];
        assert_eq!(separate_overlaps(&mut meshes), 2);
        let m = &meshes[0];
        assert_eq!(m.positions.len(), 8, "four more points");
        assert_eq!(m.triangles[..2], first);
        for t in &m.triangles[2..] {
            assert!(t.iter().all(|&p| m.positions[p as usize][2] * side > 0.0));
        }
        // Every motion blur sample has the same points.
        assert!(m.motion.positions.iter().all(|s| *s == m.positions));
    }
}

/// Copies share one geometry in Cycles; they move as a whole and keep it.
#[test]
fn copies_keep_sharing_their_geometry() {
    let mut scene = plus("Red", "Red");
    let mesh = scene.items[0].mesh.clone();
    scene.items[1].mesh = mesh;
    scene.items[1].transform.rotation = DVec3::new(0.0, 0.0, 90.0);
    let mut meshes = scene_meshes(&scene).unwrap();
    let step = meshes[1].transform.unwrap();
    meshes[1].motion.transforms = vec![step; 3];
    assert!(separate_overlaps(&mut meshes) > 0);
    assert_eq!(meshes[0].positions, meshes[1].positions);
    assert!(front(&meshes[1]) > front(&meshes[0]));
    let place = meshes[1].transform.unwrap();
    assert!(meshes[1].motion.transforms.iter().all(|t| *t == place));
}

/// Many copies left in the same place, as items and as polygons of one
/// mesh: only the top layers come apart, so the work stays small.
#[test]
fn a_tall_stack_separates_only_its_top_layers() {
    let first = [[0, 1, 2], [0, 2, 3]];
    let mut one_mesh = [sheet(first.repeat(300))];
    let contacts = separate_overlaps(&mut one_mesh);
    assert!(contacts <= 300 * 2 * 9, "{contacts}");
    let z = |m: &RenderMesh, t: usize| m.positions[m.triangles[t][0] as usize][2];
    let top = z(&one_mesh[0], 599);
    assert!(
        (0..598).all(|t| z(&one_mesh[0], t) < top),
        "the last is on top"
    );

    let one = scene_of(&[(WIDE.0, WIDE.1, "Red")]);
    let one = scene_meshes(&one).unwrap().remove(0);
    let mut items: Vec<RenderMesh> = (0..300)
        .map(|item_id| RenderMesh {
            item_id,
            ..one.clone()
        })
        .collect();
    let contacts = separate_overlaps(&mut items);
    assert!(contacts > 0 && contacts <= 12 * 6, "{contacts}");
    let top = front(&items[299]);
    assert!(items[..299].iter().all(|m| front(m) < top));
    assert!(top < 1e-4, "{top}");
}

/// An item sliding over a floor keeps its points (Cycles would load them
/// again each frame), and the heavier floor is left alone.
#[test]
fn sliding_over_a_floor_changes_no_points() {
    let mut scene = scene_of(&[
        ([0.0, 0.5, 0.0], [1.0; 3], "Red"),
        ([0.0, -0.5, 0.0], [20.0, 1.0, 20.0], "Blue"),
    ]);
    let mut seen: Vec<Vec<[f32; 3]>> = Vec::new();
    for k in 0..8 {
        scene.items[0].transform.translation = DVec3::new(0.13 * k as f64, 0.0, 0.0);
        let mut meshes = scene_meshes(&scene).unwrap();
        assert!(separate_overlaps(&mut meshes) > 0);
        seen.push(meshes[0].positions.to_owned_value());
    }
    let changes = seen.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(changes <= 1, "{changes} changes in 8 frames");
}

/// The mean red and blue of the middle of a picture (the overlap) and of
/// the wide box beside it.
#[cfg(feature = "cycles")]
fn overlap_and_beside(meshes: &[RenderMesh], settings: &Settings) -> [[f32; 2]; 2] {
    let image = render(meshes, settings).unwrap();
    let mean = |from: usize| {
        let mut sum = [0.0; 2];
        for y in 30..34 {
            for x in from..from + 4 {
                let pixel = (y * 64 + x) * 4;
                sum[0] += image.rgba[pixel] / 16.0;
                sum[1] += image.rgba[pixel + 2] / 16.0;
            }
        }
        sum
    };
    [mean(30), mean(46)]
}

#[cfg(feature = "cycles")]
fn from_the_front(motion: bool) -> Settings {
    let eye = DVec3::new(0.0, 0.0, 5.0);
    let view = View::perspective(eye, DVec3::X, DVec3::Y, -DVec3::Z, 0.5);
    let mut settings = Settings::studio(64, 64, view);
    settings.samples = 32;
    settings.gpu = false;
    settings.denoise = false;
    settings.motion = motion.then(|| CameraMotion {
        shutter: 0.5,
        position: 1,
        rolling: false,
        rolling_duration: 0.1,
        views: Vec::new(),
    });
    settings
}

/// The Discord report: the square where two boxes cross came out dark.
#[cfg(feature = "cycles")]
#[test]
fn the_overlap_is_lit_like_the_faces_beside_it() {
    let settings = from_the_front(false);
    let scene = plus("Red", "Red");
    let mut meshes = scene_meshes(&scene).unwrap();
    let [dark, beside] = overlap_and_beside(&meshes, &settings);
    assert!(dark[0] < beside[0] * 0.8, "the bug: {dark:?} {beside:?}");
    separate_overlaps(&mut meshes);
    let [overlap, beside] = overlap_and_beside(&meshes, &settings);
    assert!(
        (overlap[0] / beside[0] - 1.0).abs() < 0.03,
        "{overlap:?} {beside:?}"
    );
    // The live viewport's meshes come separated.
    let prepared = PreparedMeshes::new(scene_meshes(&scene).unwrap()).unwrap();
    assert_eq!(prepared.meshes, meshes);
}

/// The later surface shows, also while both boxes move under motion blur.
#[cfg(feature = "cycles")]
#[test]
fn the_later_material_shows_at_rest_and_in_motion() {
    for motion in [false, true] {
        for scene in [plus("Red", "Blue"), plus_in_one_mesh()] {
            let mut meshes = scene_meshes(&scene).unwrap();
            if motion {
                for m in &mut meshes {
                    let mut places = vec![m.transform.unwrap(); 3];
                    (places[0][3], places[2][3]) = (places[1][3] - 0.1, places[1][3] + 0.1);
                    m.motion.transforms = places;
                }
            }
            separate_overlaps(&mut meshes);
            let [overlap, _] = overlap_and_beside(&meshes, &from_the_front(motion));
            assert!(
                overlap[1] > 0.5 && overlap[0] < 0.3,
                "{motion}: {overlap:?}"
            );
        }
    }
}
