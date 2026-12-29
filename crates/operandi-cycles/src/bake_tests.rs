use super::*;
use glam::DVec3;
use operandi_core::mesh::Mesh;

pub(super) const MAP: &str = "Bake";

/// Adds `mesh` as an item; its id.
pub(super) fn add(scene: &mut Scene, mesh: Mesh) -> u64 {
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = mesh.into();
    item.id
}

/// Gives every polygon of `mesh` corner UVs in the baked map.
pub(super) fn unwrap_with(mesh: &mut Mesh, uv: impl Fn(usize, usize) -> Option<DVec2>) {
    let corners = |f: usize| (0..mesh.faces[f].vertices.len()).map(move |c| (f, c));
    let map = (0..mesh.faces.len())
        .map(|f| corners(f).map(|(f, c)| uv(f, c)).collect())
        .collect();
    mesh.uv_maps.insert(MAP.into(), map);
}

/// A box whose faces all lie in the baked map, three across and two down,
/// each filling its cell but for a small margin. The last face has none.
fn unwrapped_box() -> Mesh {
    let mut mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    unwrap_with(&mut mesh, |f, corner| {
        let cell = DVec2::new((f % 3) as f64, (f / 3) as f64);
        let (lo, hi) = (0.05, 0.95);
        let at = [(lo, lo), (hi, lo), (hi, hi), (lo, hi)][corner];
        (f != 5).then(|| (cell + DVec2::from(at)) / DVec2::new(3.0, 2.0))
    });
    mesh
}

/// A flat square facing up at `height`, `half` of it: x -0.5..0.
pub(super) fn square(height: f64, half: bool) -> Mesh {
    let (x, width) = if half { (-0.25, 0.5) } else { (0.0, 1.0) };
    let centre = DVec3::new(x, height - 0.5, 0.0);
    let mut mesh = Mesh::box_mesh(centre, DVec3::new(width, 1.0, 1.0), 1).unwrap();
    let points = mesh.vertices.clone();
    let on_top = |v: &u32| (points[*v as usize].y - height).abs() < 1e-9;
    mesh.faces.retain(|f| f.vertices.iter().all(on_top));
    mesh.uv_maps.clear();
    mesh
}

/// [`square`] at height 0, its map covering the middle quarter: U grows
/// with x, V against z.
pub(super) fn low() -> Mesh {
    let mut mesh = square(0.0, false);
    let points = mesh.vertices.clone();
    let corners = mesh.faces[0].vertices.clone();
    unwrap_with(&mut mesh, |_, c| {
        let p = points[corners[c] as usize];
        Some(DVec2::new(p.x, -p.z) * 0.5 + 0.5)
    });
    mesh
}

pub(super) fn flipped(mut mesh: Mesh) -> Mesh {
    for face in &mut mesh.faces {
        face.vertices.reverse();
    }
    mesh
}

/// `targets` baked with their own look.
pub(super) fn own_look(targets: &[u64]) -> BakeSetup {
    BakeSetup {
        uv_map: MAP.into(),
        targets: targets.to_vec(),
        tile: FIRST_TILE,
        sources: None,
        geometry_only: false,
    }
}

pub(super) fn from_sources(target: u64, items: &[u64], distance: f64) -> BakeSetup {
    BakeSetup {
        sources: Some(BakeSources {
            items: items.to_vec(),
            distance,
            cage: None,
        }),
        ..own_look(&[target])
    }
}

pub(super) const SIZE: u32 = 32;

/// The item each pixel of a [`SIZE`] square bake shows, and where on it.
fn seen(scene: &Scene, setup: &BakeSetup) -> Vec<Option<(u64, Vec3)>> {
    let meshes = bake_meshes(scene, setup).unwrap();
    let place = |p: Point| {
        let mesh = &meshes.rendered[p.mesh as usize];
        let world = mesh.world_positions();
        let [a, b, c] = mesh.triangles[p.triangle as usize].map(|v| Vec3::from(world[v as usize]));
        let [first, second] = p.weights;
        (
            mesh.item_id,
            a * first + b * second + c * (1.0 - first - second),
        )
    };
    let points = bake_points(&meshes, setup, SIZE, SIZE);
    points.into_iter().map(|p| p.map(place)).collect()
}

/// What [`seen`] shows a quarter in from the left and right edge of
/// [`low`]'s island, halfway up.
fn left_and_right(scene: &Scene, setup: &BakeSetup) -> [Option<u64>; 2] {
    let picture = seen(scene, setup);
    let row = (SIZE * SIZE / 2) as usize;
    [12, 20].map(|x| picture[row + x].map(|(item, _)| item))
}

#[test]
fn only_targets_carry_their_place_in_the_map() {
    let mut scene = Scene::default();
    let target = add(&mut scene, unwrapped_box());
    add(&mut scene, unwrapped_box());
    let baked = |setup: &BakeSetup| -> Vec<BakeFaces> {
        let meshes = bake_meshes(&scene, setup).unwrap().rendered;
        meshes
            .into_iter()
            .map(|m| m.bake)
            .filter(|b| !b.targets.is_empty())
            .collect()
    };
    let one = baked(&own_look(&[target]));
    assert_eq!(one.len(), 1);
    // Two triangles of the face without UVs, of twelve.
    assert_eq!(one[0].targets.len(), 12);
    assert_eq!(one[0].targets.iter().filter(|t| t.is_none()).count(), 2);
    // A mesh without the map adds nothing.
    let mut other = own_look(&[target]);
    other.uv_map = "Other".into();
    assert!(baked(&other)[0].targets.iter().all(Option::is_none));
    let plain = crate::scene_meshes(&scene).unwrap();
    assert!(plain.iter().all(|m| m.bake == BakeFaces::default()));
}

#[test]
fn points_name_the_place_each_pixel_shows() {
    let mut scene = Scene::default();
    let setup = own_look(&[add(&mut scene, unwrapped_box())]);
    let meshes = bake_meshes(&scene, &setup).unwrap();
    let (w, h) = (60, 40);
    let points = bake_points(&meshes, &setup, w, h);
    // Five cells of 20 x 20 pixels, 18 covered each way.
    assert_eq!(points.iter().flatten().count(), 5 * 18 * 18);
    for (pixel, point) in points.iter().enumerate() {
        let Some(p) = point else { continue };
        let mesh = &meshes.rendered[p.mesh as usize];
        let uv = mesh.bake.targets[p.triangle as usize].unwrap().uvs;
        let at =
            |a: f32, b: f32| uv[0] * a as f64 + uv[1] * b as f64 + uv[2] * (1.0 - a - b) as f64;
        let [a, b] = p.weights;
        let (x, y) = ((pixel as u32 % w) as f64, (pixel as u32 / w) as f64);
        let centre = |x: f64, y: f64| DVec2::new((x + 0.5) / w as f64, 1.0 - (y + 0.5) / h as f64);
        assert!(at(a, b).distance(centre(x, y)) < 1e-4);
        // One pixel across and one down, by the spread.
        let [ax, ay, bx, by] = p.spread;
        assert!(at(a + ax, b + bx).distance(centre(x + 1.0, y)) < 1e-4);
        assert!(at(a + ay, b + by).distance(centre(x, y + 1.0)) < 1e-4);
    }
}

#[test]
fn points_must_fit_the_render() {
    let mut scene = Scene::default();
    let setup = own_look(&[add(&mut scene, unwrapped_box())]);
    let meshes = bake_meshes(&scene, &setup).unwrap();
    let points = bake_points(&meshes, &setup, 60, 40);
    let mesh = points.iter().flatten().next().unwrap().mesh;
    let mine = BakePoints::of_mesh(&points, mesh);
    assert!(mine.fits(&meshes.rendered, 60, 40));
    assert!(!mine.fits(&meshes.rendered, 60, 41));
    assert!(!mine.fits(&[], 60, 40));
    let mut wrong = mine.clone();
    wrong.triangles[0] = 12;
    assert!(!wrong.fits(&meshes.rendered, 60, 40));
}

#[test]
fn several_targets_share_the_picture_and_the_later_one_wins() {
    let mut scene = Scene::default();
    let first = add(&mut scene, low());
    let second = add(&mut scene, low());
    let count = |setup: &BakeSetup, item: u64| {
        let picture = seen(&scene, setup);
        picture.iter().flatten().filter(|(i, _)| *i == item).count()
    };
    let both = own_look(&[first, second]);
    assert_eq!((count(&both, first), count(&both, second)), (0, 16 * 16));
    assert_eq!(count(&own_look(&[first]), first), 16 * 16);
}

#[test]
fn a_tile_shows_only_its_own_uvs() {
    let mut scene = Scene::default();
    let mut mesh = low();
    for uv in mesh
        .uv_maps
        .get_mut(MAP)
        .unwrap()
        .iter_mut()
        .flatten()
        .flatten()
    {
        *uv += DVec2::new(2.0, 1.0);
    }
    let target = add(&mut scene, mesh);
    let count = |tile: u32| {
        let setup = BakeSetup {
            tile,
            ..own_look(&[target])
        };
        seen(&scene, &setup).iter().flatten().count()
    };
    assert_eq!([1001, 1012, 1013, 1014].map(count), [0, 0, 16 * 16, 0]);
}

#[test]
fn sources_are_found_on_both_sides_within_reach() {
    let mut scene = Scene::default();
    let target = add(&mut scene, low());
    let high = add(&mut scene, square(0.1, true));
    let below = add(&mut scene, square(-0.1, false));
    let look =
        |items: &[u64], distance| left_and_right(&scene, &from_sources(target, items, distance));
    assert_eq!(look(&[high], 0.2), [Some(high), None]);
    assert_eq!(look(&[high], 0.05), [None, None]);
    assert_eq!(look(&[below], 0.2), [Some(below); 2]);
    // The upper one wins where it exists, the lower one fills the rest.
    assert_eq!(look(&[high, below], 0.2), [Some(high), Some(below)]);
}

#[test]
fn the_outermost_source_wins() {
    let mut scene = Scene::default();
    let target = add(&mut scene, low());
    let high = add(&mut scene, square(0.1, false));
    let top = add(&mut scene, square(0.15, false));
    let look = |distance| left_and_right(&scene, &from_sources(target, &[high, top], distance));
    assert_eq!(look(0.2), [Some(top); 2]);
    assert_eq!(look(0.12), [Some(high); 2]);
}

#[test]
fn reach_is_in_world_units_whatever_the_targets_scale() {
    let mut scene = Scene::default();
    let target = add(&mut scene, low());
    let high = add(&mut scene, square(0.1, false));
    scene
        .items
        .iter_mut()
        .find(|i| i.id == target)
        .unwrap()
        .transform
        .scale = DVec3::new(1.0, 10.0, 1.0);
    let look = |distance| left_and_right(&scene, &from_sources(target, &[high], distance));
    assert_eq!(look(0.05), [None; 2]);
    assert_eq!(look(0.2), [Some(high); 2]);
}

#[test]
fn a_mirrored_target_or_source_faces_the_way_it_shows() {
    for mirror_target in [true, false] {
        let mut scene = Scene::default();
        let target = add(&mut scene, low());
        let high = add(&mut scene, square(0.1, true));
        let mirrored = if mirror_target { target } else { high };
        scene
            .items
            .iter_mut()
            .find(|i| i.id == mirrored)
            .unwrap()
            .transform
            .scale = DVec3::new(-1.0, 1.0, 1.0);
        let got = left_and_right(&scene, &from_sources(target, &[high], 0.2));
        assert_eq!(got, [None, Some(high)], "target {mirror_target}");
    }
}

#[test]
fn a_source_turned_away_counts_only_when_double_sided() {
    let mut scene = Scene::default();
    let target = add(&mut scene, low());
    let away = add(&mut scene, flipped(square(0.1, false)));
    let below = add(&mut scene, square(-0.1, false));
    let setup = from_sources(target, &[away, below], 0.2);
    // The look carries on to what is behind it.
    assert_eq!(left_and_right(&scene, &setup), [Some(below); 2]);
    base_material(&mut scene).double_sided = true;
    assert_eq!(left_and_right(&scene, &setup), [Some(away); 2]);
}

#[test]
fn a_cage_replaces_the_distance_and_the_direction() {
    let mut scene = Scene::default();
    let mut mesh = low();
    let points: Vec<u32> = mesh.faces[0].vertices.clone();
    // Up 0.2 and as far along x: the look leans 45 degrees.
    let offsets = points.iter().map(|&p| (p, DVec3::new(0.2, 0.2, 0.0)));
    mesh.attributes
        .relative_morphs
        .insert("Cage".into(), offsets.collect());
    let target = add(&mut scene, mesh);
    let high = add(&mut scene, square(0.1, false));
    let below = add(&mut scene, square(-0.1, false));
    let mut setup = from_sources(target, &[high], 0.0);
    setup.sources.as_mut().unwrap().cage = Some("Cage".into());
    let shift = |setup: &BakeSetup| {
        let own = seen(&scene, &own_look(&[target]));
        let middle = (SIZE * SIZE / 2 + SIZE / 2) as usize;
        seen(&scene, setup)[middle].unwrap().1 - own[middle].unwrap().1
    };
    assert!(shift(&setup).distance(Vec3::new(0.1, 0.1, 0.0)) < 1e-5);
    setup.sources.as_mut().unwrap().items = vec![below];
    assert!(shift(&setup).distance(Vec3::new(-0.1, -0.1, 0.0)) < 1e-5);
    // A cage the target lacks leaves the distance in charge.
    let sources = setup.sources.as_mut().unwrap();
    (sources.cage, sources.distance) = (Some("Other".into()), 0.2);
    assert!(shift(&setup).distance(Vec3::new(0.0, -0.1, 0.0)) < 1e-5);
}

#[test]
fn hidden_targets_and_sources_are_left_out() {
    for hidden in 0..2 {
        let mut scene = Scene::default();
        let items = [add(&mut scene, low()), add(&mut scene, square(0.1, false))];
        let item = scene.items.iter_mut().find(|i| i.id == items[hidden]);
        item.unwrap().visible = false;
        let got = left_and_right(&scene, &from_sources(items[0], &items[1..], 0.2));
        assert_eq!(got, [None; 2], "{hidden}");
    }
}

#[test]
fn with_sources_nothing_else_is_rendered() {
    let mut scene = Scene::default();
    let target = add(&mut scene, low());
    let high = add(&mut scene, square(0.1, false));
    add(&mut scene, square(0.4, false));
    let items = |setup: &BakeSetup| -> Vec<u64> {
        let meshes = bake_meshes(&scene, setup).unwrap().rendered;
        meshes.iter().map(|m| m.item_id).collect()
    };
    assert_eq!(items(&from_sources(target, &[high], 0.2)), [high]);
    assert!(items(&own_look(&[target])).len() > 2);
}

#[test]
fn normal_and_position_get_renders_of_their_own() {
    let mut settings = dark(8, 8);
    settings.passes = vec![Pass::Normal, Pass::Depth, Pass::Background, Pass::Position];
    let steps = bake_steps(&settings, false);
    let passes: Vec<_> = steps.iter().map(|s| s.passes.clone()).collect();
    let want = [vec![Pass::Depth], vec![Pass::Normal], vec![Pass::Position]];
    assert_eq!(passes, want);
    assert!(steps.iter().all(|s| s.transparent && s.motion.is_none()));
    let geometry: Vec<_> = bake_steps(&settings, true)
        .into_iter()
        .map(|s| s.passes)
        .collect();
    assert_eq!(geometry, want[1..]);
}

/// The material every polygon has.
pub(super) fn base_material(
    scene: &mut Scene,
) -> &mut operandi_core::shader_tree::MaterialChannels {
    use operandi_core::shader_tree::NodeKind;
    let base = scene.shader_tree.nodes.iter_mut().find(|n| n.id == 4);
    let Some(NodeKind::Material(m)) = base.map(|n| &mut n.kind) else {
        panic!("no base material")
    };
    m
}

/// No light but what surfaces give off.
pub(super) fn dark(width: u32, height: u32) -> Settings {
    let view = crate::View::perspective(DVec3::Z * 5.0, DVec3::X, DVec3::Y, -DVec3::Z, 0.05);
    let mut settings = Settings::studio(width, height, view);
    settings.sun_strength = 0.0;
    settings.world[0].intensity = 0.0;
    settings.samples = 4;
    settings.gpu = false;
    settings.denoise = false;
    settings
}

#[cfg(feature = "cycles")]
pub(super) mod rendered {
    use super::*;

    const GLOW: [f64; 3] = [0.2, 0.4, 0.6];

    /// Everything in `scene` glows in [`GLOW`] and reflects nothing.
    fn glowing(mut scene: Scene) -> Scene {
        let m = base_material(&mut scene);
        m.diffuse_color = [0.0; 3];
        m.specular_amount = 0.0;
        m.luminous_intensity = 1.0;
        m.luminous_color = GLOW;
        scene
    }

    fn glowing_box() -> (Scene, BakeSetup) {
        let mut scene = Scene::default();
        let target = add(&mut scene, unwrapped_box());
        (glowing(scene), own_look(&[target]))
    }

    pub(in crate::bake) fn bake_scene(
        scene: &Scene,
        setup: &BakeSetup,
        settings: &Settings,
    ) -> Baked {
        let meshes = bake_meshes(scene, setup).unwrap();
        let control = RenderControl::default();
        bake(&mut Session::default(), &meshes, setup, settings, &control).unwrap()
    }

    fn assert_glows_where_covered(baked: &Baked, tolerance: f32) {
        let pixels = baked.image.rgba.as_chunks::<4>().0;
        for (i, (got, covered)) in pixels.iter().zip(&baked.covered).enumerate() {
            let [r, g, b] = GLOW.map(|c| c as f32);
            let want = if *covered { [r, g, b, 1.0] } else { [0.0; 4] };
            let near = (0..4).all(|k| (got[k] - want[k]).abs() < tolerance);
            assert!(near, "pixel {i}: {got:?}, not {want:?}");
        }
    }

    #[test]
    fn a_glowing_box_bakes_its_colour_on_every_side() {
        let (scene, setup) = glowing_box();
        // The denoiser is a little off everywhere, edges included.
        for (denoise, tolerance) in [(false, 0.01), (true, 0.02)] {
            let mut settings = dark(60, 40);
            settings.denoise = denoise;
            let baked = bake_scene(&scene, &setup, &settings);
            assert_eq!(baked.covered.iter().filter(|c| **c).count(), 5 * 18 * 18);
            assert_glows_where_covered(&baked, tolerance);
        }
    }

    #[test]
    fn position_and_normal_are_the_surface_point_of_each_pixel() {
        let (scene, setup) = glowing_box();
        let mut settings = dark(60, 40);
        settings.passes = vec![Pass::Position, Pass::Normal];
        let baked = bake_scene(&scene, &setup, &settings);
        assert_glows_where_covered(&baked, 0.01);
        let meshes = bake_meshes(&scene, &setup).unwrap();
        let points = bake_points(&meshes, &setup, 60, 40);
        let passes = &baked.image.passes;
        assert_eq!((passes[0].0, passes[1].0), (Pass::Position, Pass::Normal));
        for (i, point) in points.iter().enumerate() {
            let Some(p) = point else { continue };
            let mesh = &meshes.rendered[p.mesh as usize];
            let [a, b, c] =
                mesh.triangles[p.triangle as usize].map(|v| Vec3::from(mesh.positions[v as usize]));
            let at = a * p.weights[0] + b * p.weights[1] + c * (1.0 - p.weights[0] - p.weights[1]);
            let normal = (b - a).cross(c - a).normalize();
            let got = |k: usize| Vec3::from_slice(&passes[k].1[i * 4..i * 4 + 3]);
            assert!(got(0).distance(at) < 1e-3, "{i}: {} not {at}", got(0));
            assert!(
                got(1).distance(normal) < 1e-2,
                "{i}: {} not {normal}",
                got(1)
            );
        }
    }

    /// A lit surface bakes the light a camera sees on it.
    #[test]
    fn light_falls_on_a_bake_as_on_a_render() {
        let mut scene = Scene::default();
        let target = add(&mut scene, low());
        base_material(&mut scene).specular_amount = 0.0;
        let [x, y, z] = [DVec3::X, DVec3::Y, DVec3::Z];
        // Straight down onto the square, which is wider than the picture.
        let view = crate::View::perspective(y * 5.0, x, -z, -y, 0.05);
        let mut settings = Settings::studio(SIZE, SIZE, view);
        settings.samples = 16;
        settings.gpu = false;
        settings.denoise = false;
        let setup = own_look(&[target]);
        let baked = bake_scene(&scene, &setup, &settings);
        let meshes = bake_meshes(&scene, &setup).unwrap();
        let control = RenderControl::default();
        let render = Session::default().render(&meshes.rendered, &settings, None, &control);
        let middle = |rgba: &[f32]| {
            let at = ((SIZE * SIZE + SIZE) / 2 * 4) as usize;
            Vec3::from_slice(&rgba[at..at + 3])
        };
        let (baked, seen) = (middle(&baked.image.rgba), middle(&render.unwrap().rgba));
        assert!(seen.min_element() > 0.1, "the render is dark: {seen}");
        assert!(baked.distance(seen) < 0.05, "{baked}, not {seen}");
    }

    #[test]
    fn a_source_bakes_into_the_targets_uvs() {
        let mut scene = Scene::default();
        let target = add(&mut scene, low());
        let high = add(&mut scene, square(0.1, true));
        let mut settings = dark(SIZE, SIZE);
        settings.passes = vec![Pass::Position];
        let setup = from_sources(target, &[high], 0.2);
        let baked = bake_scene(&glowing(scene), &setup, &settings);
        assert_eq!(baked.covered.iter().filter(|c| **c).count(), 8 * 16);
        assert_glows_where_covered(&baked, 0.01);
        let heights = baked.image.passes[0].1.as_chunks::<4>().0;
        for (p, covered) in heights.iter().zip(&baked.covered) {
            assert!(!covered || (p[1] - 0.1).abs() < 1e-4, "{p:?}");
        }
    }

    #[test]
    fn a_bake_leaves_the_next_ordinary_render_alone() {
        let (scene, setup) = glowing_box();
        let meshes = bake_meshes(&scene, &setup).unwrap();
        let settings = dark(32, 32);
        let control = RenderControl::default();
        let render = |session: &mut Session| {
            let image = session.render(&meshes.rendered, &settings, None, &control);
            image.unwrap().rgba
        };
        let fresh = render(&mut Session::default());
        let mut session = Session::default();
        bake(&mut session, &meshes, &setup, &settings, &control).unwrap();
        assert_eq!(fresh, render(&mut session));
    }

    #[test]
    fn nothing_to_show_is_an_empty_picture() {
        let (scene, mut setup) = glowing_box();
        setup.tile = 1002;
        let baked = bake_scene(&scene, &setup, &dark(8, 8));
        assert!(baked.image.rgba.iter().all(|v| *v == 0.0));
        assert!(!baked.covered.contains(&true));
    }
}
