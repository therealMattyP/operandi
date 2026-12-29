//! Local-only numerical acceptance from the admitted BV revision-2 handoff.
use glam::DVec3;
use operandi_core::*;
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/bevel_oracle_caps.rs"
));
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/support/bevel_correspondence.rs"
));

fn attributed_chamfer_source() -> Mesh {
    let points = [
        [0., 0.2, 0.],
        [0.2, 0., 0.],
        [3.8, 0., 0.],
        [4., 0.2, 0.],
        [4., 3.8, 0.],
        [3.8, 4., 0.],
        [0.2, 4., 0.],
        [0., 3.8, 0.],
    ];
    let mut source = Mesh {
        vertices: points.into_iter().map(DVec3::from_array).collect(),
        faces: vec![Face {
            vertices: (0..8).collect(),
            uv: None,
            material: "Source QA".into(),
            material_label: Some("Source QA".into()),
            part: Some("Chamfer QA".into()),
            smooth: true,
        }]
        .into(),
        ..Default::default()
    };
    source.uv_maps.insert(
        "UV".into(),
        vec![
            source
                .vertices
                .iter()
                .map(|v| Some(glam::DVec2::new(0.1 + v.x * 0.2, 0.1 + v.y * 0.2)))
                .collect(),
        ],
    );
    source
        .attributes
        .uv_records
        .insert("UV".into(), vec![(0..8).map(Some).collect()]);
    source.attributes.corner_weights.insert(
        "Corner Weight".into(),
        vec![(0..8).map(|v| Some(v as f64 / 7.)).collect()],
    );
    source.attributes.point_weights.insert(
        "Point Weight".into(),
        (0..8).map(|v| (v, v as f64 / 7.)).collect(),
    );
    source.attributes.point_colors.insert(
        "Point Color".into(),
        (0..8)
            .map(|v| (v, glam::DVec4::new(v as f64 / 7., 0.2, 0.8, 1.)))
            .collect(),
    );
    source.attributes.corner_colors.insert(
        "Corner Color".into(),
        vec![
            (0..8)
                .map(|v| Some(glam::DVec4::new(v as f64 / 7., 0.2, 0.8, 1.)))
                .collect(),
        ],
    );
    source
        .attributes
        .corner_normals
        .insert("Normals".into(), vec![vec![Some(DVec3::Z); 8].into()]);
    source.attributes.normal_map_order = vec!["Normals".into()];
    source.attributes.smoothing_labels = vec![Some("Source smoothing".into())];
    source.attributes.creases.push(MeshCrease {
        a: 1,
        b: 2,
        weight: 0.7,
    });
    source
}
#[test]
fn bv_valid_planar_repair_survivors_history_context_and_native_roundtrip() {
    let source = attributed_chamfer_source();
    source.validate().unwrap();
    let options = BevelOptions {
        auto_weld: true,
        weld_range: 0.,
        use_material: true,
        material: "Repaired bands".into(),
        ..Default::default()
    };
    let welded = bevel_geometry(&source, &[0], 0.2, 0.5, true, &options, None).unwrap();
    assert_eq!(
        (welded.mesh.vertices.len(), welded.mesh.faces.len()),
        (12, 9)
    );
    assert_eq!(welded.mesh.faces[0].vertices, vec![8, 9, 10, 11]);
    // The repaired cap stays the selected descendant and keeps source winding.
    assert_eq!(welded.selected, vec![0]);
    let cap: Vec<_> = welded.mesh.faces[0]
        .vertices
        .iter()
        .map(|&v| welded.mesh.vertices[v as usize])
        .collect();
    let twice_area: f64 = (0..cap.len())
        .map(|i| cap[i].x * cap[(i + 1) % 4].y - cap[(i + 1) % 4].x * cap[i].y)
        .sum();
    assert!(twice_area > 0.);
    // Complete source maps stay complete and keep their identities (BV-R21).
    assert_eq!(
        welded.mesh.uv_maps.keys().collect::<Vec<_>>(),
        source.uv_maps.keys().collect::<Vec<_>>()
    );
    let a = &welded.mesh.attributes;
    assert_eq!(
        a.corner_weights
            .keys()
            .chain(a.corner_colors.keys())
            .chain(a.corner_normals.keys())
            .collect::<Vec<_>>(),
        ["Corner Weight", "Corner Color", "Normals"]
    );
    for (f, face) in welded.mesh.faces.iter().enumerate() {
        let n = face.vertices.len();
        assert!(
            welded.mesh.uv_maps["UV"][f].len() == n
                && welded.mesh.uv_maps["UV"][f].iter().all(Option::is_some)
        );
        assert!(
            a.corner_weights["Corner Weight"][f].len() == n
                && a.corner_weights["Corner Weight"][f]
                    .iter()
                    .all(Option::is_some)
        );
        assert!(
            a.corner_colors["Corner Color"][f].len() == n
                && a.corner_colors["Corner Color"][f]
                    .iter()
                    .all(Option::is_some)
        );
        assert!(
            a.corner_normals["Normals"][f].len() == n
                && a.corner_normals["Normals"][f].iter().all(|n| n.is_some())
        );
    }
    assert_eq!(
        welded
            .mesh
            .faces
            .iter()
            .filter(|f| f.vertices.len() == 3)
            .count(),
        4
    );
    // Adjacent ray contact t clamps the chamfer at 0.2/(1-(sqrt(2)-1)).
    let offset = 0.2 / (2. - 2_f64.sqrt());
    for (actual, (x, y)) in welded.mesh.vertices[8..].iter().zip([
        (offset, offset),
        (4. - offset, offset),
        (4. - offset, 4. - offset),
        (offset, 4. - offset),
    ]) {
        assert!(actual.distance(DVec3::new(x, y, 0.2)) < 1e-10);
    }
    for (corner, source_corner) in [0_usize, 2, 4, 6].into_iter().enumerate() {
        assert_eq!(
            welded.mesh.attributes.corner_weights["Corner Weight"][0][corner],
            Some(source_corner as f64 / 7.)
        );
        assert_eq!(
            welded.mesh.attributes.point_weights["Point Weight"][&(8 + corner as u32)],
            source_corner as f64 / 7.
        );
        assert_eq!(
            welded.mesh.attributes.corner_colors["Corner Color"][0][corner],
            source.attributes.corner_colors["Corner Color"][0][source_corner]
        );
        assert_eq!(
            welded.mesh.attributes.point_colors["Point Color"][&(8 + corner as u32)],
            source.attributes.point_colors["Point Color"][&(source_corner as u32)]
        );
    }
    assert!(
        welded
            .mesh
            .attributes
            .creases
            .iter()
            .any(|c| c.a == 8 && c.b == 9 && c.weight == 0.7)
    );
    assert_eq!(
        welded.mesh.attributes.normal_map_order,
        source.attributes.normal_map_order
    );
    assert_eq!(welded.mesh.faces[0].material, "Source QA");
    assert!(
        welded.mesh.faces[1..]
            .iter()
            .all(|f| f.material == "Repaired bands" && f.part.as_deref() == Some("Chamfer QA"))
    );
    for map in welded.mesh.attributes.uv_records.values() {
        for (f, row) in map.iter().enumerate() {
            for (c, id) in row.iter().enumerate() {
                if welded.mesh.faces[f].vertices[c] >= 8 {
                    assert!(id.is_some_and(|id| id >= 8));
                }
            }
        }
    }
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = source.clone().into();
    e.scene.selection.faces = vec![0].into();
    let original = e.scene.clone();
    let p = Parameters {
        shift: 0.2,
        inset: 0.5,
        bevel: options.clone(),
        ..Default::default()
    };
    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    // TA-01 (tool-activation v1): the panel edit bevels at once; it used to
    // store the values until the first viewport click.
    e.dispatch(Command::ConfigureBevel(p.clone())).unwrap();
    assert_ne!(e.scene, original);
    assert_eq!(e.scene.active().unwrap().mesh, welded.mesh);
    e.dispatch(Command::Preview(p.clone())).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, welded.mesh);
    assert_eq!(e.scene.selection.faces, welded.selected);
    let stage = e.scene.clone();
    let mut smaller = p.clone();
    smaller.inset = 0.2;
    e.dispatch(Command::Preview(smaller)).unwrap();
    e.dispatch(Command::Preview(p.clone())).unwrap();
    assert_eq!(e.scene, stage);
    e.dispatch(Command::ActionContext(ActionContext {
        center: CenterMode::Origin,
        axis: AxisOrientation::World,
    }))
    .unwrap();
    assert_eq!(e.scene, stage);
    assert!(e.history.undo.is_empty());
    e.dispatch(Command::Continue).unwrap();
    let mut next = e.session.live.as_ref().unwrap().params.clone();
    next.shift = 0.05;
    next.inset = 0.01;
    e.dispatch(Command::Preview(next)).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, stage);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, original);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, stage);
    assert_eq!(
        persistence::decode(&persistence::encode(&stage).unwrap()).unwrap(),
        stage
    );
    // Range cannot merge disconnected source regions, even when they coincide.
    let mut islands = source.clone();
    let mut other = source.clone();
    for v in &mut other.vertices {
        v.x += 0.00001;
    }
    append_geometry(&mut islands, other).unwrap();
    let island_options = BevelOptions {
        weld_range: 0.01,
        ..options.clone()
    };
    let result = bevel_geometry(&islands, &[0, 1], 0.2, 0.5, true, &island_options, None).unwrap();
    assert_eq!(
        (result.mesh.vertices.len(), result.mesh.faces.len()),
        (24, 18)
    );
    // A partially authored survivor map must refuse, retaining the exact stage.
    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    let mut sparse = source.clone();
    sparse
        .attributes
        .corner_weights
        .get_mut("Corner Weight")
        .unwrap()[0][1] = None;
    assert!(
        bevel_geometry(&sparse, &[0], 0.2, 0.5, true, &options, None)
            .unwrap_err()
            .contains("Bevel can't")
    );
    if let Some(directory) = std::env::var_os("OPERANDI_BV_WORKFLOWS") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        persistence::save(&directory.join("Weld_Source.opscene"), &original).unwrap();
        persistence::save(&directory.join("Weld_Result.opscene"), &stage).unwrap();
    }
}

/// GitHub #85: Polygon Bevel with Group Polygons on a whole closed box
/// (nothing selected, or every polygon) grows the box in every direction
/// instead of refusing: no border, so no walls, and Inset has nothing to
/// move.
#[test]
fn grouped_bevel_of_a_whole_closed_box_grows_it() {
    use operandi_core::*;
    let cube = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 0).unwrap();
    let bounds = |m: &Mesh| {
        m.vertices.iter().fold(
            (glam::DVec3::splat(f64::MAX), glam::DVec3::splat(f64::MIN)),
            |(lo, hi), &v| (lo.min(v), hi.max(v)),
        )
    };
    let (lo0, hi0) = bounds(&cube);
    let all: Vec<u32> = (0..cube.faces.len() as u32).collect();
    let o = BevelOptions::default();
    let r = bevel_geometry(&cube, &all, 0.1, 0.05, true, &o, None).unwrap();
    assert_eq!((r.mesh.vertices.len(), r.mesh.faces.len()), (8, 6));
    let (lo, hi) = bounds(&r.mesh);
    let grow_lo = lo0 - lo;
    let grow_hi = hi - hi0;
    assert!(grow_lo.min_element() > 1e-3, "{grow_lo:?}");
    assert!((grow_lo - grow_hi).abs().max_element() < 1e-9);
    assert!(
        (grow_lo - glam::DVec3::splat(grow_lo.x))
            .abs()
            .max_element()
            < 1e-9
    );
    r.mesh.validate().unwrap();
    // Through the tool, nothing selected, Group on (the default here).
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = cube.clone().into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Polygon;
    for faces in [Vec::new(), all.clone()] {
        e.scene.selection.faces = faces.into();
        e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.group_polygons = true;
        p.shift = 0.1;
        e.dispatch(Command::Preview(p)).unwrap();
        e.dispatch(Command::Drop).unwrap();
        assert!(bounds(&e.scene.active().unwrap().mesh).1.x > hi0.x);
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(*e.scene.active().unwrap().mesh, cube);
    }
    // One polygon alone still has its border and builds walls.
    let one = bevel_geometry(&cube, &[0], 0.1, 0.05, true, &o, None).unwrap();
    assert!(one.mesh.faces.len() > 6);
}

/// #2193: on a partial selection, Thicken cannot add a back skin if
/// the region meets unselected polygons. It must not leave loose twins.
#[test]
fn bevel_thicken_shift_has_no_floating_vertices() {
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let all: Vec<u32> = (0..cube.faces.len() as u32).collect();
    let options = BevelOptions {
        thicken: true,
        ..Default::default()
    };
    // Five sides form a connected region, with four points whose incident
    // polygons are all selected. The complete cube does get a back skin.
    for selected in [&all[1..], &all[..]] {
        for shift in [0.1, 0.2] {
            let result = bevel_geometry(&cube, selected, shift, 0., true, &options, None).unwrap();
            assert!(result.mesh.used_points().into_iter().all(|used| used));
            if selected.len() == all.len() {
                assert_eq!(result.mesh.faces.len(), 2 * cube.faces.len());
                assert_eq!(result.mesh.vertices.len(), 2 * cube.vertices.len());
            }
        }
    }
}

/// PB-CT-01..06 (was PB2-11): two polygons that touch at only one corner
/// are neither refused nor grouped. Each bevels on its own, so Group
/// Polygons on gives what Group Polygons off gives: the shared corner
/// point stays, used by both side walls, and each cap has its own corner.
#[test]
fn corner_touching_polygons_bevel_separately_with_group_on() {
    use glam::DVec3;
    use operandi_core::*;
    // A 2 x 2 grid of unit quads in XZ facing +Y; point 4 is the middle.
    let mut grid = Mesh::default();
    for z in 0..3 {
        for x in 0..3 {
            grid.vertices.push(DVec3::new(x as f64, 0., z as f64));
        }
    }
    for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let a = z * 3 + x;
        grid.faces.push(Face {
            vertices: vec![a, a + 3, a + 4, a + 1],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    grid.validate().unwrap();
    // Opposite quads: they share only the middle point.
    let diagonal = [0u32, 3];
    let o = BevelOptions::default();
    for (shift, inset) in [(0.2, 0.1), (0.2, -0.1), (0., 0.1)] {
        let on = bevel_geometry(&grid, &diagonal, shift, inset, true, &o, None).unwrap();
        let off = bevel_geometry(&grid, &diagonal, shift, inset, false, &o, None).unwrap();
        assert_eq!(on.mesh.vertices, off.mesh.vertices, "{shift} {inset}");
        assert_eq!(on.mesh.faces.len(), off.mesh.faces.len());
        on.mesh.validate().unwrap();
        // 9 points + 4 per cap; 2 untouched quads + 2 caps + 4 walls each.
        assert_eq!((on.mesh.vertices.len(), on.mesh.faces.len()), (17, 12));
        // The middle point hasn't moved and both regions' walls use it.
        assert_eq!(on.mesh.vertices[4], DVec3::new(1., 0., 1.));
        let walls_on_middle = on
            .mesh
            .faces
            .iter()
            .filter(|f| f.vertices.contains(&4))
            .count();
        // The two untouched quads and two walls from each bevelled one.
        assert_eq!(walls_on_middle, 6);
        // Each cap is flat at the shift height, inset in its own plane,
        // and the two caps share no point.
        let caps: Vec<&Face> = on
            .mesh
            .faces
            .iter()
            .filter(|f| f.vertices.iter().all(|&v| v >= 9))
            .collect();
        assert_eq!(caps.len(), 2);
        assert!(
            caps[0]
                .vertices
                .iter()
                .all(|v| !caps[1].vertices.contains(v))
        );
        for cap in &caps {
            for &v in &cap.vertices {
                assert!((on.mesh.vertices[v as usize].y - shift).abs() < 1e-9);
            }
        }
        // The caps' corners nearest the middle sit `inset` away from it on
        // each axis: pulled apart for a positive Inset, overlapping for a
        // negative one (no clipping).
        let near = |cap: &Face| {
            cap.vertices
                .iter()
                .map(|&v| on.mesh.vertices[v as usize])
                .min_by(|a, b| {
                    let d = |p: &DVec3| (p.x - 1.).abs() + (p.z - 1.).abs();
                    d(a).total_cmp(&d(b))
                })
                .unwrap()
        };
        for cap in &caps {
            let centre = cap
                .vertices
                .iter()
                .map(|&v| on.mesh.vertices[v as usize])
                .sum::<DVec3>()
                / 4.;
            // Towards its own quad's middle for a positive Inset.
            let own_side = if centre.x < 1. { -1. } else { 1. };
            let corner = near(cap);
            assert!(
                (corner.x - (1. + own_side * inset)).abs() < 1e-9,
                "{corner:?}"
            );
            assert!(
                (corner.z - (1. + own_side * inset)).abs() < 1e-9,
                "{corner:?}"
            );
        }
    }
}
