//! Polygon Bevel with Auto Weld, several Segments and Inset Range together
//! (wiring sweep 2026-12-01). It crashed whenever the selection had an
//! interior point and the bevel moved inward. Inner rings only place the region's border
//! points, so the weld bookkeeping must not look up the interior ones.
use glam::DVec3;
use operandi_core::*;

/// Points per side of the test grid (a 3 x 3 grid of quads).
const GRID_POINTS_PER_SIDE: u32 = 4;
/// The four middle-left quads of the grid share one interior point.
const SELECTED_QUADS: [u32; 4] = [0, 1, 3, 4];
const SEGMENTS: u32 = 2;
const INSET_RANGE: f64 = 1.;
const SHIFT: f64 = 0.1;
const INSET: f64 = 0.1;

fn grid() -> Mesh {
    let n = GRID_POINTS_PER_SIDE;
    let vertices = (0..n)
        .flat_map(|y| (0..n).map(move |x| DVec3::new(x as f64, y as f64, 0.)))
        .collect();
    let faces = (0..n - 1)
        .flat_map(|y| (0..n - 1).map(move |x| (x, y)))
        .map(|(x, y)| {
            let at = |dx, dy| (y + dy) * n + x + dx;
            Face {
                vertices: vec![at(0, 0), at(1, 0), at(1, 1), at(0, 1)],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect();
    Mesh {
        vertices,
        faces,
        ..Default::default()
    }
}

fn options() -> BevelOptions {
    BevelOptions {
        auto_weld: true,
        segments: SEGMENTS,
        inset_range: INSET_RANGE,
        ..Default::default()
    }
}

#[test]
fn auto_weld_with_segments_and_inset_range_does_not_panic() {
    let source = grid();
    source.validate().unwrap();
    let result = std::panic::catch_unwind(|| {
        bevel_geometry(
            &source,
            &SELECTED_QUADS,
            SHIFT,
            INSET,
            true,
            &options(),
            None,
        )
    });
    let outcome = result.expect("Polygon Bevel panicked");
    // A refusal is allowed (the weld may judge the ring invalid); a panic is not.
    if let Ok(beveled) = outcome {
        beveled.mesh.validate().unwrap();
    }
}

#[test]
fn auto_weld_with_segments_and_no_inset_range_does_not_panic() {
    let source = grid();
    let options = BevelOptions {
        inset_range: 0.,
        ..options()
    };
    let beveled =
        bevel_geometry(&source, &SELECTED_QUADS, SHIFT, INSET, true, &options, None).unwrap();
    beveled.mesh.validate().unwrap();
    // Every source polygon stays, plus the side bands.
    assert!(beveled.mesh.faces.len() > source.faces.len());
}

/// An L whose arms are as wide as each other closes along a line everywhere
/// at once. Auto Weld refused it ("Degenerate face"); it closes now, as a
/// rectangle does.
#[test]
fn auto_weld_closes_an_l_shape() {
    let outline = [[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]];
    let polygon = Face {
        vertices: (0..6).collect(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let mesh = Mesh {
        vertices: outline.map(|[x, z]| DVec3::new(x, 0., -z)).to_vec(),
        faces: vec![polygon].into(),
        ..Default::default()
    };
    for (shift, inset) in [(0., 0.5), (0., 0.7), (0.2, 0.5), (0.2, 3.)] {
        let options = BevelOptions {
            auto_weld: true,
            ..Default::default()
        };
        let made = bevel_geometry(&mesh, &[0], shift, inset, true, &options, None)
            .unwrap_or_else(|e| panic!("{shift} {inset}: {e}"))
            .mesh;
        made.validate().unwrap();
        // The cap is gone: a wall for each side, meeting on an L of lines.
        assert_eq!(made.faces.len(), 6, "{shift} {inset}");
        let used: std::collections::BTreeSet<u32> = (made.faces.iter())
            .flat_map(|f| f.vertices.clone())
            .collect();
        assert_eq!(used.len(), 9, "{shift} {inset}");
        for at in [[1.5, 0.5], [0.5, 0.5], [0.5, 1.5]] {
            let want = DVec3::new(at[0], shift, -at[1]);
            let there = |v: &u32| made.vertices[*v as usize].distance(want) < 1e-6;
            assert!(used.iter().any(there), "{shift} {inset}: nothing at {want}");
        }
    }
}
