//! Grow Strands as a Mesh Stack op (`strand.grow`): strands out of the
//! surface as polylines, with their roots and the distance along them in
//! weight maps.
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_strand_grow::{ALONG_MAP, GUIDES_MAP, ROOTS_MAP};
use operandi_core::physics_cloth::{PIN_MAP, set_weights, weighted_points};
use serde_json::json;

fn grown(values: serde_json::Value) -> operandi_core::Mesh {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "strand.grow", values);
    ok(&e, id)
}

#[test]
fn strands_grow_out_of_the_surface_as_polylines() {
    let m = grown(json!({ "count": 30, "segments": 6, "length": 0.2, "lengthRandom": 0.0 }));
    // The cube's six quads stay; thirty polylines of seven points follow.
    assert_eq!(m.faces.len(), 6 + 30);
    assert_eq!(m.vertices.len(), 8 + 30 * 7);
    for f in 6..m.faces.len() {
        assert!(m.is_polyline(f), "strand {f} is a polyline");
        let v = &m.faces[f].vertices;
        let (root, tip) = (m.vertices[v[0] as usize], m.vertices[v[6] as usize]);
        // On the unit cube's surface: one coordinate at ±0.5.
        let on_face = root.to_array().iter().any(|c| (c.abs() - 0.5).abs() < 1e-9);
        assert!(on_face, "root {root:?} is on the cube");
        let long = root.distance(tip);
        assert!(
            (long - 0.2).abs() < 1e-6,
            "a straight strand is its length: {long}"
        );
        // It leaves outwards.
        assert!(tip.length() > root.length(), "strand {f} grows out");
    }
}

#[test]
fn the_same_seed_grows_the_same_strands() {
    let a = grown(json!({ "count": 12, "seed": 4 }));
    let b = grown(json!({ "count": 12, "seed": 4 }));
    let c = grown(json!({ "count": 12, "seed": 5 }));
    assert_eq!(a.vertices, b.vertices);
    assert_ne!(a.vertices, c.vertices);
}

#[test]
fn roots_and_the_distance_along_are_weight_maps() {
    let m = grown(json!({
        "count": 5, "segments": 4, "keepSurface": false, "pinRoots": true
    }));
    assert_eq!(m.faces.len(), 5, "only the strands");
    assert_eq!(weighted_points(&m, ROOTS_MAP), vec![0, 5, 10, 15, 20]);
    let pins = weighted_points(&m, PIN_MAP);
    assert_eq!(pins, vec![0, 1, 5, 6, 10, 11, 15, 16, 20, 21]);
    let along = &m.attributes.typed_maps[ALONG_MAP].points;
    assert_eq!(along[&0], vec![0.0]);
    assert_eq!(along[&4], vec![1.0]);
    assert_eq!(along[&2], vec![0.5]);
}

#[test]
fn curls_wind_round_the_line_and_lean_turns_strands_down() {
    let straight = grown(json!({ "count": 8, "lengthRandom": 0.0 }));
    let curly = grown(json!({ "count": 8, "lengthRandom": 0.0, "curlRadius": 0.01 }));
    let leaning = grown(json!({ "count": 8, "lengthRandom": 0.0, "lean": 1.0 }));
    let tips = |m: &operandi_core::Mesh| -> Vec<glam::DVec3> {
        (6..m.faces.len())
            .map(|f| m.vertices[*m.faces[f].vertices.last().unwrap() as usize])
            .collect()
    };
    let moved = (tips(&straight).iter().zip(tips(&curly)))
        .map(|(a, b)| a.distance(b))
        .fold(0.0, f64::max);
    assert!(
        moved > 0.005 && moved < 0.011,
        "the curl moves tips by its radius: {moved}"
    );
    // On the sides the comb (−Y) lies flat on the surface as it is; on the
    // top and bottom it has (nearly) no direction there.
    let roots: Vec<glam::DVec3> = (6..leaning.faces.len())
        .map(|f| leaning.vertices[leaning.faces[f].vertices[0] as usize])
        .collect();
    let pairs = tips(&straight).into_iter().zip(tips(&leaning)).zip(roots);
    for ((a, b), root) in pairs.filter(|(_, r)| r.y.abs() < 0.5 - 1e-9) {
        assert!(
            b.y < a.y,
            "a leaning strand from {root:?} ends lower: {a:?} {b:?}"
        );
    }
}

/// Each strand's points, root first (after the cube's six quads).
fn strands(m: &operandi_core::Mesh) -> Vec<Vec<glam::DVec3>> {
    (6..m.faces.len())
        .map(|f| {
            m.faces[f]
                .vertices
                .iter()
                .map(|&v| m.vertices[v as usize])
                .collect()
        })
        .collect()
}

#[test]
fn a_density_map_grows_strands_only_where_it_is_weighted() {
    let mut base = cube();
    let top: Vec<u32> = (0..base.vertices.len() as u32)
        .filter(|&v| base.vertices[v as usize].y > 0.0)
        .collect();
    set_weights(&mut base, "Dense", &top, true);
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "strand.grow",
        json!({ "count": 200, "densityMap": "Dense" }),
    );
    let m = ok(&e, id);
    let roots: Vec<f64> = strands(&m).iter().map(|s| s[0].y).collect();
    assert_eq!(roots.len(), 200, "every strand still grows");
    assert!(roots.iter().all(|&y| y > -0.5 + 1e-9), "none on the bottom");
    let on_top = roots.iter().filter(|&&y| (y - 0.5).abs() < 1e-9).count();
    // The top has weight 1 everywhere; each side fades from 1 to 0, so
    // holds a quarter of the top's share: 1 / (1 + 4 / 4).
    assert!(on_top > 70 && on_top < 130, "about half on top: {on_top}");
}

#[test]
fn every_nth_strand_is_a_guide() {
    let m = grown(json!({ "count": 10, "segments": 4, "guideEvery": 3, "keepSurface": false }));
    assert_eq!(weighted_points(&m, GUIDES_MAP), vec![0, 15, 30, 45]);
    let none = grown(json!({ "count": 10 }));
    assert!(!none.attributes.typed_maps.contains_key(GUIDES_MAP));
}

#[test]
fn clump_gathers_tips_and_frizz_shakes_them_but_not_the_roots() {
    let base = json!({ "count": 60, "lengthRandom": 0.0, "length": 0.3 });
    let mut clumped = base.clone();
    clumped["clumps"] = json!(5);
    clumped["clump"] = json!(1.0);
    let mut frizzy = base.clone();
    frizzy["frizz"] = json!(0.02);
    let (plain, clumped, frizzy) = (grown(base), grown(clumped), grown(frizzy));
    // At full clump each strand takes its centre's shape from its own
    // root, so the tips stay apart by the roots' gaps.
    let shape = |m: &operandi_core::Mesh, i: usize| {
        let s = &strands(m)[i];
        *s.last().unwrap() - s[0]
    };
    for i in 5..60 {
        let own = shape(&clumped, i);
        let like_a_centre = (0..5).any(|c| shape(&clumped, c).distance(own) < 1e-9);
        assert!(like_a_centre, "strand {i} takes a centre's shape");
    }
    for (a, b) in strands(&plain).iter().zip(strands(&frizzy)) {
        assert_eq!(a[0], b[0], "roots stay put");
        let moved = a.last().unwrap().distance(*b.last().unwrap());
        assert!(
            moved <= 0.02 * 3f64.sqrt() + 1e-9,
            "tips move by Frizz at most: {moved}"
        );
    }
    assert_ne!(plain.vertices, frizzy.vertices);
}

/// A 2 m square floor facing +Y, UVs 0 to 1 across X and Z.
fn floor() -> operandi_core::Mesh {
    use glam::{DVec2, DVec3};
    let mut m = operandi_core::Mesh {
        vertices: vec![
            DVec3::new(-1.0, 0.0, -1.0),
            DVec3::new(-1.0, 0.0, 1.0),
            DVec3::new(1.0, 0.0, 1.0),
            DVec3::new(1.0, 0.0, -1.0),
        ],
        ..Default::default()
    };
    m.faces.push(operandi_core::Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    });
    let uv = |x: f64, z: f64| Some(DVec2::new((x + 1.0) / 2.0, (z + 1.0) / 2.0));
    let corners = vec![uv(-1.0, -1.0), uv(-1.0, 1.0), uv(1.0, 1.0), uv(1.0, -1.0)];
    m.uv_maps.insert("Texture".into(), vec![corners]);
    m
}

fn grown_on(base: operandi_core::Mesh, values: serde_json::Value) -> operandi_core::Mesh {
    let (mut e, id) = with_base(base);
    add(&mut e, id, "strand.grow", values);
    ok(&e, id)
}

/// Each strand's points, root first, of a mesh of strands only.
fn lines(m: &operandi_core::Mesh) -> Vec<Vec<glam::DVec3>> {
    (m.faces.iter())
        .map(|f| f.vertices.iter().map(|&v| m.vertices[v as usize]).collect())
        .collect()
}

#[test]
fn lean_lays_strands_along_the_comb_flat_on_the_surface() {
    let m = grown_on(
        floor(),
        json!({ "count": 40, "lean": 1.0, "combX": 1.0, "combY": 0.0,
                "lengthRandom": 0.0, "keepSurface": false }),
    );
    for s in lines(&m) {
        let way = *s.last().unwrap() - s[0];
        assert!(way.x > 0.05, "combed towards +X: {way:?}");
        assert!(way.z.abs() < 1e-9, "not sideways: {way:?}");
        assert!(way.y > 0.0, "it leaves the floor first: {way:?}");
    }
    // The comb straight down along the normal has no direction on the
    // floor, so the strands stand up.
    let down = grown_on(
        floor(),
        json!({ "count": 10, "lean": 1.0, "lengthRandom": 0.0, "keepSurface": false }),
    );
    for s in lines(&down) {
        let way = *s.last().unwrap() - s[0];
        assert!(way.x.abs() < 1e-9 && way.z.abs() < 1e-9, "upright: {way:?}");
    }
}

#[test]
fn a_parting_combs_each_side_away_from_it() {
    let m = grown_on(
        floor(),
        json!({ "count": 60, "lean": 1.0, "partAxis": 1, "partOffset": 0.2,
                "keepSurface": false }),
    );
    for s in lines(&m) {
        let (root, tip) = (s[0], *s.last().unwrap());
        let away = (root.x - 0.2).signum();
        assert!((tip.x - root.x) * away > 0.0, "root {root:?} combs away");
    }
}

#[test]
fn a_length_map_scales_strands_and_grows_none_where_it_is_zero() {
    let mut base = floor();
    // Weight 1 on the +X side, 0 on the −X side.
    set_weights(&mut base, "Long", &[2, 3], true);
    let m = grown_on(
        base,
        json!({ "count": 50, "length": 0.2, "lengthRandom": 0.0,
                "lengthMap": "Long", "keepSurface": false }),
    );
    assert!(!lines(&m).is_empty());
    for s in lines(&m) {
        let (root, long) = (s[0], s[0].distance(*s.last().unwrap()));
        let want = 0.2 * (root.x + 1.0) / 2.0;
        assert!((long - want).abs() < 1e-6, "{long} at {root:?}");
    }
}

/// Writes a 2 × 1 picture, black on the left and white on the right.
fn half_white(dir: &std::path::Path) -> String {
    let path = dir.join("half.png");
    let mut picture = image::GrayImage::new(2, 1);
    picture.put_pixel(1, 0, image::Luma([255]));
    picture.save(&path).unwrap();
    path.display().to_string()
}

#[test]
fn images_set_where_strands_grow_and_how_long_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let picture = half_white(dir.path());
    let dense = grown_on(
        floor(),
        json!({ "count": 200, "densityImage": picture, "keepSurface": false }),
    );
    let roots: Vec<f64> = lines(&dense).iter().map(|s| s[0].x).collect();
    assert_eq!(roots.len(), 200, "every strand still grows");
    // Brightness rises from black to white across the middle half.
    let right = roots.iter().filter(|&&x| x > 0.0).count();
    assert!(right > 150, "most grow where it is bright: {right}");
    assert!(roots.iter().all(|&x| x > -0.5), "none where it is black");
    let long = grown_on(
        floor(),
        json!({ "count": 80, "length": 0.2, "lengthRandom": 0.0,
                "lengthImage": picture, "keepSurface": false }),
    );
    for s in lines(&long) {
        let (root, long) = (s[0], s[0].distance(*s.last().unwrap()));
        assert!(root.x > -0.5, "no strand where it is black: {root:?}");
        if root.x > 0.5 {
            assert!((long - 0.2).abs() < 1e-6, "full length where white: {long}");
        }
    }
}

#[test]
fn a_missing_image_or_uv_map_is_an_error() {
    let failed = |base: operandi_core::Mesh, values: serde_json::Value| {
        let (mut e, id) = with_base(base);
        add(&mut e, id, "strand.grow", values);
        let r = (e.mesh_stack)
            .current(&e.scene, e.scene.item(id).unwrap())
            .unwrap();
        r.statuses.iter().any(|s| *s != OpStatus::Ok)
    };
    assert!(failed(floor(), json!({ "densityImage": "/no/such.png" })));
    let dir = tempfile::tempdir().unwrap();
    let picture = half_white(dir.path());
    assert!(failed(
        cube(),
        json!({ "lengthImage": picture.clone(), "uvMap": "None" })
    ));
    assert!(!failed(floor(), json!({ "lengthImage": picture })));
}

#[test]
fn widths_taper_from_root_to_tip_and_strands_take_the_material() {
    let m = grown(json!({
        "count": 3, "segments": 4, "width": 0.002, "tipWidth": 0.25,
        "material": "Hair", "keepSurface": false
    }));
    let widths = &m.attributes.typed_maps[operandi_core::meshop_strand_grow::WIDTHS_MAP].points;
    assert_eq!(widths[&0], vec![0.002]);
    assert!(
        (widths[&4][0] - 0.0005).abs() < 1e-12,
        "tip: {:?}",
        widths[&4]
    );
    assert!(
        (widths[&2][0] - 0.00125).abs() < 1e-12,
        "middle: {:?}",
        widths[&2]
    );
    assert!(m.faces.iter().all(|f| f.material == "Hair"));
    let none = grown(json!({ "count": 3, "width": 0.0 }));
    assert!(!none.attributes.typed_maps.contains_key("widths"));
}

#[test]
fn combed_strands_follow_a_curved_surface() {
    // Half a metre round, combed down at full Lean from the top half.
    let ball = operandi_core::preset::matcap::sphere(48, 24, "").unwrap();
    let r = operandi_core::preset::matcap::RADIUS;
    let m = grown_on(
        ball,
        json!({ "count": 200, "length": 0.5, "lengthRandom": 0.0, "segments": 20,
                "lean": 1.0, "partAxis": 1, "keepSurface": false }),
    );
    let mut highest = 0.0_f64;
    for s in lines(&m).iter().filter(|s| s[0].y > 0.1) {
        // Past its first quarter a strand lies close to the ball while
        // the ball faces up; well below its middle (past the band where
        // it blends into hanging) it falls straight.
        for p in s[s.len() / 4..].iter().filter(|p| p.y > 0.0) {
            highest = highest.max(p.length() - r);
        }
        let low: Vec<&glam::DVec3> = s.iter().filter(|p| p.y < -0.16).collect();
        for pair in low.windows(2) {
            let way = (*pair[1] - *pair[0]).normalize();
            assert!(
                way.y < -0.99,
                "below the middle it falls straight down: {way:?}"
            );
        }
        assert!(
            s.last().unwrap().y < s[0].y,
            "combed down: {:?} to {:?}",
            s[0],
            s.last().unwrap()
        );
    }
    assert!(
        highest < 0.1,
        "the strands hug the ball: up to {highest} off it"
    );
}

#[test]
fn long_strands_on_a_fine_surface_hang_down_to_the_tip() {
    // A ball 0.1 m round of some 32000 polygons, combed down with strands
    // four times as long: far below it they still know where it is
    // (before, past 24 of its polygons' lengths they turned away from it).
    let mut ball = operandi_core::preset::matcap::sphere(256, 128, "").unwrap();
    let scale = 0.1 / operandi_core::preset::matcap::RADIUS;
    for p in ball.vertices.iter_mut() {
        *p *= scale;
    }
    let m = grown_on(
        ball,
        json!({ "count": 100, "length": 0.4, "lengthRandom": 0.0, "segments": 12,
                "lean": 1.0, "keepSurface": false }),
    );
    let strands = lines(&m);
    assert_eq!(strands.len(), 100);
    for s in &strands {
        let last = &s[s.len() - 2..];
        let way = (last[1] - last[0]).normalize();
        assert!(way.y < -0.95, "from {:?} the tip goes {way:?}", s[0]);
    }
}

#[test]
fn hair_from_above_and_below_the_widest_point_meets_without_a_step() {
    // A ball combed down at Lean 0.6: how far each strand's middle points
    // out from the ball, in bands of root height. It changes smoothly
    // across the middle (before: strands rooted just above it stood out,
    // a jump of 0.36 between neighbouring bands).
    let ball = operandi_core::preset::matcap::sphere(48, 24, "").unwrap();
    let m = grown_on(
        ball,
        json!({ "count": 2000, "length": 0.4, "segments": 8, "lean": 0.6,
                "keepSurface": false }),
    );
    let strands = lines(&m);
    let out = |lo: f64| {
        let ways: Vec<f64> = strands
            .iter()
            .filter(|s| s[0].y > lo && s[0].y < lo + BAND)
            .map(|s| {
                let (a, b) = (s[s.len() / 2], s[s.len() / 2 + 1]);
                (b - a).normalize().dot(a.normalize())
            })
            .collect();
        ways.iter().sum::<f64>() / ways.len().max(1) as f64
    };
    const BAND: f64 = 0.0625;
    let bands: Vec<f64> = (-4..4).map(|b| out(f64::from(b) * BAND)).collect();
    for pair in bands.windows(2) {
        assert!(
            (pair[1] - pair[0]).abs() < 0.2,
            "no step between root bands: {bands:?}"
        );
    }
}

#[test]
fn combed_roots_bend_gently_instead_of_hooking() {
    // A ball combed down at Lean 0.6 in eight segments: no strand turns
    // sharply between its first and second step (before, many went
    // straight out one step and then hooked down onto the ball).
    let ball = operandi_core::preset::matcap::sphere(48, 24, "").unwrap();
    let m = grown_on(
        ball,
        json!({ "count": 1000, "length": 0.4, "segments": 8, "lean": 0.6,
                "keepSurface": false }),
    );
    let mut sharpest = 0.0_f64;
    for s in lines(&m).iter().filter(|s| s[0].y > 0.0) {
        let (a, b) = ((s[1] - s[0]).normalize(), (s[2] - s[1]).normalize());
        sharpest = sharpest.max(a.angle_between(b).to_degrees());
    }
    assert!(
        sharpest < 40.0,
        "roots bend at most 40° between their first steps: {sharpest:.1}°"
    );
}

/// A cube of smooth polygons with Grow Strands on it.
fn on_smooth_cube(
    kind: operandi_core::subdivision::Toggle,
    values: serde_json::Value,
) -> (operandi_core::Editor, u64) {
    let smooth = operandi_core::subdivision::toggle(&cube(), &[], kind).unwrap();
    let (mut e, id) = with_base(smooth);
    add(&mut e, id, "strand.grow", values);
    (e, id)
}

/// The strands alone, without the surface kept beside them.
fn grown_lines(e: &operandi_core::Editor, id: u64) -> Vec<Vec<glam::DVec3>> {
    let mesh = ok(e, id);
    let all = lines(&mesh);
    let strand = |f: &usize| mesh.is_polyline(*f);
    (0..all.len())
        .filter(strand)
        .map(|f| all[f].clone())
        .collect()
}

/// How far each strand's root is from the surface `id` draws.
fn root_gaps(e: &operandi_core::Editor, id: u64) -> Vec<f64> {
    let item = e.scene.item(id).unwrap();
    let settings = item.subdivision.clone().unwrap_or_default();
    let (drawn, _) = operandi_core::subdivision::display_surface(&item.mesh, &settings).unwrap();
    grown_lines(e, id)
        .iter()
        .map(|strand| {
            let gap = |f: usize| {
                let v = &drawn.faces[f].vertices;
                let at = |k: usize| drawn.vertices[v[k] as usize];
                (1..v.len() - 1)
                    .map(|k| to_triangle(strand[0], [at(0), at(k), at(k + 1)]))
                    .fold(f64::MAX, f64::min)
            };
            (0..drawn.faces.len()).map(gap).fold(f64::MAX, f64::min)
        })
        .collect()
}

/// The distance from `p` to a triangle, by a walk to its nearest place.
fn to_triangle(p: glam::DVec3, [a, b, c]: [glam::DVec3; 3]) -> f64 {
    let normal = (b - a).cross(c - a).normalize();
    let flat = p - normal * normal.dot(p - a);
    let inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|(p0, p1)| (*p1 - *p0).cross(flat - *p0).dot(normal) >= -1e-12);
    if inside {
        return flat.distance(p);
    }
    let edge = |p0: glam::DVec3, p1: glam::DVec3| {
        let along = ((p - p0).dot(p1 - p0) / (p1 - p0).length_squared()).clamp(0.0, 1.0);
        p.distance(p0 + (p1 - p0) * along)
    };
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

#[test]
fn strands_root_on_the_smooth_surface_not_on_its_cage() {
    use operandi_core::subdivision::Toggle;
    for kind in [Toggle::Subdivision, Toggle::CatmullClark] {
        let (mut e, id) = on_smooth_cube(kind, json!({ "count": 40, "lean": 0.5 }));
        for level in [2, 1, 3] {
            let settings = operandi_core::subdivision::SubdivisionSettings {
                subdivision_level: level,
                catmull_clark_level: level,
                ..Default::default()
            };
            e.scene.item_mut(id).unwrap().subdivision = Some(settings);
            let gaps = root_gaps(&e, id);
            assert_eq!(gaps.len(), 40, "{kind:?}");
            let worst = gaps.iter().copied().fold(0.0, f64::max);
            assert!(worst < 1e-9, "{kind:?} level {level}: {worst} m off");
        }
        // The cage itself stays as it was.
        assert_eq!(ok(&e, id).vertices[..8], cube().vertices[..]);
    }
}

#[test]
fn maps_and_the_selection_reach_the_smooth_surface() {
    use operandi_core::subdivision::{Toggle, toggle};
    let mut base = toggle(&cube(), &[], Toggle::CatmullClark).unwrap();
    // Full above, none below; half way up strands are half as long.
    let above: Vec<u32> = (0..8)
        .filter(|&v| base.vertices[v as usize].y > 0.0)
        .collect();
    set_weights(&mut base, "Above", &above, true);
    let (mut e, id) = with_base(base);
    let values = json!({ "count": 200, "length": 0.2, "lengthRandom": 0.0, "lengthMap": "Above" });
    add(&mut e, id, "strand.grow", values);
    let strands = grown_lines(&e, id);
    assert_eq!(strands.len(), 200);
    let long = |s: &[glam::DVec3]| s[0].distance(s[s.len() - 1]);
    let mean = |high: bool| {
        let some: Vec<f64> = (strands.iter())
            .filter(|s| (s[0].y > 0.0) == high)
            .map(|s| long(s))
            .collect();
        some.iter().sum::<f64>() / some.len() as f64
    };
    assert!(strands.iter().all(|s| long(s) <= 0.2 + 1e-9));
    assert!(
        mean(true) > 0.12 && mean(false) < 0.08,
        "{} {}",
        mean(true),
        mean(false)
    );

    // Only the top polygon chosen: its pieces, none of its neighbours'.
    let top = (0..6)
        .find(|&f| (cube().faces[f].vertices.iter()).all(|&v| cube().vertices[v as usize].y > 0.0))
        .unwrap();
    let (mut e, id) = on_smooth_cube(Toggle::CatmullClark, json!({ "count": 60 }));
    let op = operandi_core::mesh_stack_editor::OpRef {
        item: id,
        op: e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0].id,
    };
    crate::mesh_stack_tools::only(&mut e, op, &top.to_string());
    let strands = grown_lines(&e, id);
    assert_eq!(strands.len(), 60);
    assert!(
        strands
            .iter()
            .all(|s| s[0].y > 0.2 && s[0].y >= s[0].x.abs() - 1e-9)
    );
}
