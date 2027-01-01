//! Fifteen Boolean results to cut strips into (the ones Offset Cut's plan was
//! measured on): holes, letters, pipes and balls, flat and curved.
use glam::{DQuat, DVec3};
use operandi_core::slicing::boolean_seam::boolean_seam;
use operandi_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn mesh(points: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let mut m = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let face = Face {
        uv: None,
        ..m.faces[0].clone()
    };
    m.vertices = points;
    m.uv_maps = Default::default();
    m.attributes = Default::default();
    m.faces = (polygons.into_iter())
        .map(|vertices| Face {
            vertices,
            ..face.clone()
        })
        .collect::<Vec<_>>()
        .into();
    m
}

pub fn cube(middle: DVec3, size: DVec3) -> Mesh {
    let b = Mesh::box_mesh(middle, size, 0).unwrap();
    let polygons = b.faces.iter().map(|f| f.vertices.clone()).collect();
    mesh(b.vertices, polygons)
}

/// A cylinder along Z with `rows` rings of quads.
pub fn cylinder(sides: u32, radius: f64, height: f64, rows: u32) -> Mesh {
    let (mut v, mut f) = (Vec::new(), Vec::new());
    for k in 0..=rows {
        for i in 0..sides {
            let (y, x) = (i as f64 / sides as f64 * TAU).sin_cos();
            let z = height * (k as f64 / rows as f64 - 0.5);
            v.push(DVec3::new(radius * x, radius * y, z));
        }
    }
    for k in 0..rows {
        for i in 0..sides {
            let j = (i + 1) % sides;
            let (low, high) = (k * sides, (k + 1) * sides);
            f.push(vec![low + i, low + j, high + j, high + i]);
        }
    }
    f.push((0..sides).rev().collect());
    f.push((0..sides).map(|i| rows * sides + i).collect());
    mesh(v, f)
}

pub fn ball(sides: u32, rows: u32, radius: f64) -> Mesh {
    let (mut v, mut f) = (vec![DVec3::Z * radius], Vec::new());
    for k in 1..rows {
        let (across, up) = (k as f64 / rows as f64 * PI).sin_cos();
        for i in 0..sides {
            let (y, x) = ((i as f64 + 0.13) / sides as f64 * TAU).sin_cos();
            v.push(radius * DVec3::new(across * x, across * y, up));
        }
    }
    v.push(-DVec3::Z * radius);
    let last = v.len() as u32 - 1;
    let at = |k: u32, i: u32| 1 + (k - 1) * sides + i % sides;
    for i in 0..sides {
        f.push(vec![0, at(1, i), at(1, i + 1)]);
        f.push(vec![last, at(rows - 1, i + 1), at(rows - 1, i)]);
        for k in 1..rows - 1 {
            f.push(vec![at(k, i), at(k + 1, i), at(k + 1, i + 1), at(k, i + 1)]);
        }
    }
    mesh(v, f)
}

/// A letter 0.7 high, its front at `top`, `deep` thick.
fn letter(text: &str, top: f64, deep: f64) -> Mesh {
    let flat = text::text_geometry(&text::TextParameters {
        text: text.into(),
        size: 0.7,
        make_uvs: false,
        ..Default::default()
    })
    .unwrap();
    let low = flat.vertices.iter().copied().reduce(DVec3::min).unwrap();
    let high = flat.vertices.iter().copied().reduce(DVec3::max).unwrap();
    let middle = (low + high) / 2.;
    let n = flat.vertices.len() as u32;
    let mut v = Vec::new();
    for z in [top, top - deep] {
        v.extend(flat.vertices.iter().map(|&p| p - middle + DVec3::Z * z));
    }
    let uses = flat.edge_counts();
    let mut f = Vec::new();
    for face in &flat.faces {
        let ring = &face.vertices;
        f.push(ring.clone());
        f.push(ring.iter().rev().map(|p| p + n).collect());
        for (k, &a) in ring.iter().enumerate() {
            let b = ring[(k + 1) % ring.len()];
            if uses[&(a.min(b), a.max(b))] == 1 {
                f.push(vec![b, a, a + n, b + n]);
            }
        }
    }
    mesh(v, f)
}

fn moved(mut m: Mesh, turn: DQuat, by: DVec3) -> Mesh {
    for p in &mut m.vertices {
        *p = turn * *p + by;
    }
    m
}
fn at(m: Mesh, by: DVec3) -> Mesh {
    moved(m, DQuat::IDENTITY, by)
}

/// `a` with `b` cut from or joined to it.
pub fn boolean(a: Mesh, b: Mesh, op: BooleanOp) -> Mesh {
    let mut e = Editor::default();
    let ids = [a, b].map(|m| {
        e.scene.new_mesh().unwrap();
        let item = e.scene.items.last_mut().unwrap();
        item.mesh = m.into();
        item.id
    });
    e.scene.select_item(Some(ids[0]));
    e.dispatch(Command::Boolean(BooleanOptions {
        op,
        drive: DriveMesh::Item,
        item: Some(ids[1]),
        children: false,
        close_holes: false,
    }))
    .unwrap();
    (*e.scene.item(ids[0]).unwrap().mesh).clone()
}

pub fn seam(m: &Mesh) -> Vec<(u32, u32)> {
    boolean_seam(m).unwrap().iter().copied().collect()
}

pub const NAMES: [&str; 15] = [
    "ball at corner",
    "ball minus box",
    "box into pipe",
    "grazing pipes",
    "hole",
    "hole near edge",
    "letter 2",
    "letter A",
    "notch over edge",
    "pipes",
    "pipes cut",
    "raised S",
    "slanted over edge",
    "two balls",
    "two holes",
];

pub fn shape(name: &str) -> Mesh {
    use BooleanOp::{Subtract, Union};
    let unit = || cube(DVec3::ZERO, DVec3::ONE);
    let along_y = DQuat::from_rotation_x(FRAC_PI_2);
    let pipe = |r: f64, y: f64| moved(cylinder(48, r, 2., 1), along_y, DVec3::Y * y);
    let drill = |r: f64, x: f64| at(cylinder(48, r, 2., 1), DVec3::X * x);
    match name {
        "ball at corner" => {
            let cutter = at(ball(48, 24, 0.35), DVec3::splat(0.5));
            boolean(unit(), cutter, Subtract)
        }
        "ball minus box" => {
            let cutter = cube(DVec3::ZERO, DVec3::new(0.4, 0.4, 2.));
            let cutter = moved(cutter, DQuat::from_rotation_z(0.2), DVec3::ZERO);
            boolean(ball(64, 32, 0.6), cutter, Subtract)
        }
        "box into pipe" => {
            let cutter = cube(DVec3::Y * -0.8, DVec3::new(0.5, 2., 0.3));
            boolean(cylinder(64, 0.5, 2., 1), cutter, Subtract)
        }
        "grazing pipes" => boolean(cylinder(64, 0.5, 2., 1), pipe(0.3, -0.6), Union),
        "hole" => boolean(unit(), drill(0.25, 0.), Subtract),
        "hole near edge" => boolean(unit(), drill(0.25, 0.23), Subtract),
        "letter 2" => boolean(unit(), letter("2", 0.6, 0.2), Subtract),
        "letter A" => boolean(unit(), letter("A", 0.6, 0.2), Subtract),
        "notch over edge" => {
            let cutter = cube(DVec3::new(0.5, 0., 0.5), DVec3::splat(0.4));
            boolean(unit(), cutter, Subtract)
        }
        "pipes" => boolean(cylinder(64, 0.5, 2., 1), pipe(0.3, -0.7), Union),
        "pipes cut" => boolean(cylinder(64, 0.5, 2., 16), pipe(0.3, -0.7), Subtract),
        "raised S" => boolean(unit(), letter("S", 0.55, 0.1), Union),
        "slanted over edge" => {
            let turn = DQuat::from_rotation_y(0.6);
            let cutter = moved(cylinder(48, 0.3, 2., 1), turn, DVec3::new(0.3, 0., 0.3));
            boolean(unit(), cutter, Subtract)
        }
        "two balls" => {
            let a = at(ball(48, 24, 0.3), DVec3::new(0.2, 0., 0.5));
            let b = at(ball(48, 24, 0.3), DVec3::new(-0.15, 0.03, 0.5));
            boolean(unit(), boolean(a, b, Union), Subtract)
        }
        "two holes" => {
            // Cut at once, so the seam goes round both.
            let both = boolean(drill(0.15, -0.17), drill(0.15, 0.17), Union);
            boolean(unit(), both, Subtract)
        }
        _ => unreachable!("{name}"),
    }
}
