use super::*;
use crate::backdrop::SceneImage;
use crate::shader_tree::Filtering;

/// A unit square in the XY plane, two triangles sharing the diagonal, its
/// UVs its x and y.
fn square() -> CornerMesh {
    let positions = vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]];
    let triangles = vec![[0, 1, 2], [0, 2, 3]];
    let uvs = triangles
        .iter()
        .flatten()
        .map(|&i: &u32| {
            let p: [f32; 3] = positions[i as usize];
            [p[0], p[1]]
        })
        .collect();
    CornerMesh {
        positions,
        triangles,
        smooth: vec![1, 1],
        uvs,
        ..Default::default()
    }
}

fn metres(a: DVec3, b: DVec3) -> f64 {
    a.distance(b)
}

fn dice(rate: f64) -> Dice<'static> {
    Dice {
        size: &metres,
        rate,
        max_level: 12,
    }
}

fn moved(mesh: &CornerMesh, rate: f64, height: &Expr) -> CornerMesh {
    let heights = Heights {
        height,
        pictures: &HeightPictures::default(),
        attributes: &[],
        world: DMat4::IDENTITY,
    };
    displace(mesh, &dice(rate), &heights).unwrap()
}

/// How many triangles use each edge.
fn edge_uses(mesh: &CornerMesh) -> HashMap<(u32, u32), usize> {
    let mut uses = HashMap::new();
    for t in &mesh.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    uses
}

fn area(mesh: &CornerMesh) -> f64 {
    let p = |i: u32| point(&mesh.positions, i);
    mesh.triangles
        .iter()
        .map(|t| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).z / 2.)
        .sum()
}

#[test]
fn splitting_leaves_no_long_edge_no_gap_and_no_overlap() {
    // Every mix of halved edges turns up: the size depends on the place.
    let size = |a: DVec3, b: DVec3| a.distance(b) * (1. + 7. * ((a + b) * 0.5).x);
    let dice = Dice {
        size: &size,
        rate: 0.3,
        max_level: 12,
    };
    let heights = Heights {
        height: &Expr::scalar(0.),
        pictures: &HeightPictures::default(),
        attributes: &[],
        world: DMat4::IDENTITY,
    };
    let out = displace(&square(), &dice, &heights).unwrap();
    assert!(out.triangles.len() > 50, "{}", out.triangles.len());
    for t in &out.triangles {
        for k in 0..3 {
            let [a, b] = [t[k], t[(k + 1) % 3]].map(|i| point(&out.positions, i));
            assert!(size(a, b) <= 0.3);
        }
    }
    // Counter-clockwise like the source, and exactly its area.
    assert!((area(&out) - 1.).abs() < 1e-6);
    // An edge used once lies on the square's outline: no gap inside.
    for ((a, b), n) in edge_uses(&out) {
        let [a, b] = [a, b].map(|i| point(&out.positions, i));
        let outline = (0..2).any(|k| a[k] == b[k] && (a[k] == 0. || a[k] == 1.));
        assert_eq!(n, if outline { 1 } else { 2 }, "{a} {b}");
    }
    // The UVs are still x and y.
    for (i, uv) in out.triangles.iter().flatten().zip(&out.uvs) {
        let p = out.positions[*i as usize];
        assert!((p[0] - uv[0]).abs() < 1e-6 && (p[1] - uv[1]).abs() < 1e-6);
    }
}

#[test]
fn a_constant_height_moves_the_surface_along_its_normal() {
    let out = moved(&square(), 0.5, &Expr::scalar(0.25));
    assert!(out.positions.iter().all(|p| (p[2] - 0.25).abs() < 1e-6));
    assert!(out.normals.iter().all(|n| (n[2] - 1.).abs() < 1e-6));
    assert_eq!(out.normals.len(), out.triangles.len() * 3);
}

#[test]
fn a_box_pushed_out_bulges_and_stays_closed() {
    let cube = crate::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let mut mesh = CornerMesh {
        positions: cube
            .vertices
            .iter()
            .map(|p| p.as_vec3().to_array())
            .collect(),
        ..Default::default()
    };
    for f in &cube.faces {
        let v = &f.vertices;
        for k in 1..v.len() - 1 {
            mesh.triangles.push([v[0], v[k], v[k + 1]]);
        }
    }
    let out = moved(&mesh, 0.1, &Expr::scalar(0.2));
    assert!(edge_uses(&out).values().all(|&n| n == 2));
    // Every point goes 0.2 along its corners' blended normals: full out
    // near a side's middle, less toward its edges.
    let start = moved(&mesh, 0.1, &Expr::scalar(0.));
    let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
    for (a, b) in start.positions.iter().zip(&out.positions) {
        let step = Vec3::from_array(*b) - Vec3::from_array(*a);
        assert!((step.length() - 0.2).abs() < 1e-5);
    }
    let out_at = |x: f32, y: f32| {
        let at = start.positions.iter();
        let i = at.clone().position(|p| near(*p, [x, y, 0.5])).unwrap();
        out.positions[i][2] - 0.5
    };
    assert!(out_at(0., 0.) > 0.19);
    assert!(out_at(0.5, 0.5) < 0.17);
    assert!(out_at(0.25, 0.25) < out_at(0., 0.));
}

#[test]
fn a_picture_moves_the_points_its_uvs_reach() {
    // Left black, right white, 16 bits deep, clamped at its edges.
    let file = std::env::temp_dir().join(format!("operandi-height-{}.png", std::process::id()));
    image::ImageBuffer::<image::Luma<u16>, _>::from_fn(2, 1, |x, _| {
        image::Luma([if x == 0 { 0 } else { u16::MAX }])
    })
    .save(&file)
    .unwrap();
    let mut picture = SceneImage {
        id: 5,
        name: "steps".into(),
        path: file.to_string_lossy().into_owned(),
        width: 2,
        height: 1,
        colorspace: Default::default(),
        sequence: None,
    };
    let mut lookup = ImageLookup::uv(5, Filtering::Bilinear);
    lookup.extension = crate::texture_locator::Tiling::Edge;
    let height = Expr::times(
        Expr::luma(Expr::ImageColor(Box::new(lookup.clone()))),
        Expr::scalar(0.5),
    );
    let (pictures, unread) = HeightPictures::load(std::slice::from_ref(&picture), [&height]);
    assert!(unread.is_empty());
    let heights = Heights {
        height: &height,
        pictures: &pictures,
        attributes: &[],
        world: DMat4::IDENTITY,
    };
    let out = displace(&square(), &dice(0.1), &heights).unwrap();
    for p in &out.positions {
        // Black up to the first pixel's centre, white from the second's.
        let want = ((p[0] - 0.25) * 2.).clamp(0., 1.) * 0.5;
        assert!((p[2] - want).abs() < 1e-4, "{p:?}");
    }
    // Its Colorspace is followed: sRGB mid grey is 0.214 linear.
    picture.colorspace = crate::backdrop::ImageColorspace::Srgb;
    let (srgb, _) = HeightPictures::load(std::slice::from_ref(&picture), [&height]);
    let ends = srgb.sample(&lookup, [0.5, 0.5])[0];
    assert!(
        (ends - 0.5).abs() < 1e-6,
        "pixels are decoded before blending"
    );
    let _ = std::fs::remove_file(&file);
    picture.id = 5;
    picture.path = "/nonexistent/height.png".into();
    let (_, unread) = HeightPictures::load(&[picture], [&height]);
    assert_eq!(unread, ["steps"]);
}

#[test]
fn a_height_reads_vertex_maps_and_places() {
    let mut mesh = square();
    // A weight equal to x.
    mesh.attributes = mesh.uvs.iter().map(|uv| [uv[0], 0., 0., 1.]).collect();
    let height = Expr::Attribute {
        name: "weight:W".into(),
        alpha: false,
    };
    assert!(same_on_every_copy(&height) && !needs_a_renderer(&height));
    let heights = Heights {
        height: &height,
        pictures: &HeightPictures::default(),
        attributes: &["weight:W".into()],
        world: DMat4::IDENTITY,
    };
    let out = displace(&mesh, &dice(0.3), &heights).unwrap();
    assert!(out.positions.iter().all(|p| (p[0] - p[2]).abs() < 1e-5));
    // Places are the world's, heights the mesh's own units.
    let height = Expr::DistanceTo([0., 0., 5.]);
    assert!(!same_on_every_copy(&height));
    let heights = Heights {
        height: &height,
        pictures: &HeightPictures::default(),
        attributes: &[],
        world: DMat4::from_scale(DVec3::splat(2.)),
    };
    let out = displace(&square(), &dice(4.), &heights).unwrap();
    assert!((out.positions[0][2] - 5.).abs() < 1e-5);
    assert!((out.positions[1][2] - 29f32.sqrt()).abs() < 1e-5);
}

#[test]
fn the_estimate_is_near_what_displacing_makes() {
    for rate in [0.5, 0.1, 0.03] {
        let made = moved(&square(), rate, &Expr::scalar(0.)).triangles.len() as f64;
        let guess = estimate(&square(), &dice(rate));
        assert!(guess / made < 2.5 && made / guess < 2.5, "{guess} {made}");
    }
}
