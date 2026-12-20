//! Preset browser footer toggle and matching navigation tiles.
use super::*;

/// How far each Ink backing reaches past its piece, in symbol units: about
/// 0.85 px at 32 px, the border width the other satin toolboxes use.
const BORDER: f64 = 0.035;
/// How far behind its piece the Ink backing sits, so the piece hides it.
const BACKING_DROP: f64 = 0.05;
/// The thickness of tiles, folders and arrows.
const PLATE_DEPTH: f64 = 0.1;
/// Gold folder in the small footer toggle.
const FOLDER: &str = "Selected";

/// The slug of a preset browser sample, or `None` for any other.
pub(super) fn slug(sample: Sample) -> Option<&'static str> {
    Some(match sample {
        Sample::PresetBrowserFolder => "preset-browser-folder",
        Sample::PresetBrowserFolderTiles => "preset-browser-folder-tiles",
        Sample::PresetBrowserParentFolder => "preset-browser-parent-folder",
        _ => return None,
    })
}

/// The mesh of a preset browser sample, or `None` for any other.
pub(super) fn sample_mesh(sample: Sample) -> Result<Option<Mesh>> {
    Ok(Some(match sample {
        Sample::PresetBrowserFolder => tile_folder(false)?,
        Sample::PresetBrowserFolderTiles => symbol(folder_tiles()?)?,
        Sample::PresetBrowserParentFolder => tile_folder(true)?,
        _ => return Ok(None),
    }))
}

/// The convex, counter-clockwise `outline` pushed `d` outward: each edge
/// moves out along its normal and neighbouring edges meet again.
fn grown(outline: &[(f64, f64)], d: f64) -> Vec<(f64, f64)> {
    let n = outline.len();
    let edge = |i: usize| {
        let (x0, y0) = outline[i];
        let (x1, y1) = outline[(i + 1) % n];
        let dir = DVec3::new(x1 - x0, y1 - y0, 0.).normalize();
        let normal = DVec3::new(dir.y, -dir.x, 0.);
        (DVec3::new(x0, y0, 0.) + normal * d, dir)
    };
    (0..n)
        .map(|i| {
            let (p0, d0) = edge((i + n - 1) % n);
            let (p1, d1) = edge(i);
            // Where line p0 + s*d0 meets line p1 + t*d1.
            let cross = d0.x * d1.y - d0.y * d1.x;
            let w = p1 - p0;
            let s = (w.x * d1.y - w.y * d1.x) / cross;
            let at = p0 + d0 * s;
            (at.x, at.y)
        })
        .collect()
}

/// A piece `PLATE_DEPTH` thick at height `z`, with its Ink border behind.
fn bordered(outline: &[(f64, f64)], z: f64, tag: &str) -> Result<Vec<Mesh>> {
    let piece = slab(outline, PLATE_DEPTH, tag)?;
    let backing = slab(&grown(outline, BORDER), PLATE_DEPTH, "Ink")?;
    Ok(vec![
        deformed(piece, move |v| v + DVec3::Z * z),
        deformed(backing, move |v| v - DVec3::Z * (BACKING_DROP - z)),
    ])
}

/// A rectangle's outline from its corners.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> [(f64, f64); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// A folder filling (x0, y0)-(x1, y1): a body with a tab on its top left,
/// `tab` of the height. The tab is the same shape as `tree-folder`'s.
fn folder(x0: f64, y0: f64, x1: f64, y1: f64, tab: f64, z: f64) -> Result<Vec<Mesh>> {
    let w = x1 - x0;
    let top = y1 - (y1 - y0) * tab;
    let mut parts = bordered(&rect(x0, y0, x1, top), z, FOLDER)?;
    parts.extend(bordered(
        &[
            (x0, top - 0.01),
            (x0 + w * 0.41, top - 0.01),
            (x0 + w * 0.48, y1),
            (x0, y1),
        ],
        z - 0.01,
        FOLDER,
    )?);
    Ok(parts)
}

/// Folder Tiles: a 2x2 grid of Clay tiles, the top-left one a folder.
fn folder_tiles() -> Result<Vec<Mesh>> {
    /// Half a tile and the gap between tiles.
    const HALF: f64 = 0.29;
    const GAP: f64 = 0.12;
    let c = HALF + GAP * 0.5;
    let mut parts = folder(-c - HALF, c - HALF, -c + HALF, c + HALF, 0.2, 0.)?;
    for (cx, cy) in [(c, c), (-c, -c), (c, -c)] {
        parts.extend(bordered(
            &rect(cx - HALF, cy - HALF, cx + HALF, cy + HALF),
            0.,
            CLAY,
        )?);
    }
    Ok(parts)
}

/// Round the corners of a convex plate with short quadratic arcs. The
/// thin layers cast just enough shadow to separate the paper and pocket.
fn layer(points: &[(f64, f64)], radius: f64, z: f64, tag: &str) -> Result<Mesh> {
    const STEPS: usize = 6;
    const THICKNESS: f64 = 0.012;
    let mut outline = Vec::new();
    let n = points.len();
    for (i, &(x, y)) in points.iter().enumerate() {
        let corner = glam::DVec2::new(x, y);
        let tangent = |j: usize| {
            let delta = glam::DVec2::from(points[j]) - corner;
            corner + delta.normalize() * radius.min(delta.length() * 0.49)
        };
        let start = tangent((i + n - 1) % n);
        let end = tangent((i + 1) % n);
        for step in 0..=STEPS {
            let t = step as f64 / STEPS as f64;
            let p = start.lerp(corner, t).lerp(corner.lerp(end, t), t);
            outline.push((p.x, p.y));
        }
    }
    Ok(deformed(slab(&outline, THICKNESS, tag)?, |v| {
        v + DVec3::Z * z
    }))
}

/// A gently bowed pocket catches the studio key along the top edge.
/// Horizontal strips keep the rounded corners on the same curved surface.
fn pocket() -> Result<Mesh> {
    // About two pixels per strip at the largest installed size.
    const STEPS: u32 = 48;
    const RADIUS: f64 = 0.095;
    let mut mesh = Mesh::default();
    for i in 0..=STEPS {
        let t = f64::from(i) / f64::from(STEPS);
        let y = -0.54 + 0.79 * t;
        let edge = (RADIUS - (y + 0.54).min(0.25 - y)).max(0.);
        let half = 0.68 + 0.04 * t - RADIUS + (RADIUS * RADIUS - edge * edge).max(0.).sqrt();
        let z = 0.026 + 0.30 * t * (1. - t);
        mesh.vertices
            .extend([DVec3::new(-half, y, z), DVec3::new(half, y, z)]);
        if i > 0 {
            let j = 2 * i;
            mesh.faces
                .push(polygon(vec![j - 2, j - 1, j + 1, j], "Mesh Ice"));
        }
    }
    mesh.validate()?;
    Ok(mesh)
}

/// Face the viewer squarely so the folder stays centered at thumbnail sizes.
fn tile_folder(parent: bool) -> Result<Mesh> {
    let mut parts = vec![
        layer(
            &[(-0.68, 0.15), (0.13, 0.15), (-0.12, 0.55), (-0.68, 0.55)],
            0.10,
            -0.025,
            "Blue",
        )?,
        layer(&rect(-0.68, -0.48, 0.68, 0.41), 0.10, -0.024, "Blue")?,
        layer(&rect(-0.61, -0.43, 0.61, 0.335), 0.07, 0., CLAY)?,
        pocket()?,
    ];
    if parent {
        // A continuous, round-ended up arrow on the pocket.
        parts.push(layer(
            &rect(-0.055, -0.405, 0.055, 0.09),
            0.055,
            0.110,
            "Ink",
        )?);
        for side in [-1., 1.] {
            let arm = layer(
                &rect(-0.055, -0.055, 0.345, 0.055),
                0.055,
                0.115 + side * 0.002,
                "Ink",
            )?;
            let rotation = glam::DQuat::from_rotation_z(
                -std::f64::consts::FRAC_PI_2 + side * std::f64::consts::FRAC_PI_4,
            );
            parts.push(deformed(arm, |v| rotation * v + DVec3::Y * 0.075));
        }
    }
    let (right, up) = screen_axes();
    Ok(deformed(merge(parts)?, |v| {
        right * v.x + up * v.y + right.cross(up) * v.z
    }))
}
