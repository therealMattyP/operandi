//! Packed mesh storage, stage 2: an item's `MeshSlot` behaves like the
//! `Shared<Mesh>` it replaces, whether it is packed or open.
//!
//! `read_opens` counts per thread, so tests running beside each other
//! don't move each other's count.
use glam::DVec3;
use operandi_core::mesh_slot::read_opens;
use operandi_core::*;

fn grid(n: u32) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            mesh.vertices
                .push(DVec3::new(i as f64, j as f64, ((i * j) % 5) as f64 * 0.1));
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(Face {
                vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

#[test]
fn packing_keeps_contents_and_stamp_and_counts_hidden_opens() {
    let mesh = grid(40);
    let mut slot = MeshSlot::new(mesh.clone());
    let stamp = slot.stamp();
    assert!(slot.pack(), "1,600 polygons pack");
    assert!(slot.is_packed());
    assert_eq!(slot.stamp(), stamp, "packing keeps the stamp");

    // read() looks without opening.
    let opens = read_opens();
    match slot.read() {
        MeshView::Packed(p) => assert_eq!(p.polygon_count(), 1600),
        MeshView::Open(_) => panic!("slot should be packed"),
    }
    assert_eq!(slot.read().as_read().point_count(), mesh.vertices.len());
    assert_eq!(read_opens(), opens);

    // Reading through Deref opens it, counted, and keeps the packed form.
    assert_eq!(slot.faces.len(), 1600);
    assert_eq!(read_opens(), opens + 1);
    assert!(!slot.is_packed() && slot.has_packed());
    assert_eq!(slot.stamp(), stamp);
    assert_eq!(*slot, mesh);
    // A second read reuses the open copy.
    let _ = slot.vertices.len();
    assert_eq!(read_opens(), opens + 1);

    // open() is the deliberate open for the mesh being edited: not counted.
    let mut slot = MeshSlot::new(mesh.clone());
    slot.pack();
    assert_eq!(slot.open().faces.len(), 1600);
    assert_eq!(read_opens(), opens + 1);

    // Writing opens without counting, drops the packed form, new stamp.
    let mut slot = MeshSlot::new(mesh.clone());
    slot.pack();
    slot.vertices[0].z = 9.0;
    assert_eq!(read_opens(), opens + 1);
    assert!(!slot.has_packed());
    assert_ne!(slot.stamp(), stamp);
    assert_eq!(slot.vertices[0].z, 9.0);
    assert_eq!(slot.vertices[1], mesh.vertices[1]);
}

#[test]
fn small_meshes_stay_open() {
    let mut slot = MeshSlot::new(Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap());
    assert!(!slot.pack());
    assert!(!slot.is_packed());
}

#[test]
fn a_copy_shares_until_one_side_changes() {
    let mut a = MeshSlot::new(grid(8));
    let b = a.clone();
    assert!(MeshSlot::same(&a, &b));
    assert!(
        Shared::same(a.shared(), b.shared()),
        "no copy made by cloning"
    );
    a.vertices[0].x = -1.0;
    assert!(!MeshSlot::same(&a, &b));
    assert_eq!(b.vertices[0].x, 0.0, "the other copy is unchanged");
    assert_ne!(a, b);
}

/// The I2 test scene plus a second item holding a 1,600-quad grid.
fn editor_with_big_untouched_item() -> Editor {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/i2/expectations/graphs/G0.json");
    let mut scene: Scene = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut other = scene.items[0].clone();
    other.id = scene.next_id;
    other.name = "Big".into();
    other.mesh = grid(40).into();
    other.elements = Default::default();
    scene.next_id += 1;
    scene.items.push(other);
    let mut e = Editor {
        scene,
        ..Default::default()
    };
    e.synchronize_identities().unwrap();
    e
}

#[test]
fn a_packed_item_survives_editing_another_with_undo_and_redo() {
    let mut e = editor_with_big_untouched_item();
    let original = e.scene.items[1].mesh.to_owned_value();
    assert!(e.scene.items[1].mesh.pack());
    let stamp = e.scene.items[1].mesh.stamp();
    let p = |z: f64| Parameters {
        extent: DVec3::Z * z,
        extrude_mode: ExtrudeMode::Shift,
        extrude_uvs: ExtrudeUvs::None,
        ..Default::default()
    };
    e.dispatch(Command::Activate(Tool::Extrude)).unwrap();
    e.dispatch(Command::ConfigureExtrude(p(0.))).unwrap();
    e.dispatch(Command::BeginExtrude).unwrap();
    e.dispatch(Command::Preview(p(0.5))).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let edited = e.scene.items[0].mesh.to_owned_value();
    e.dispatch(Command::Undo).unwrap();
    assert_ne!(e.scene.items[0].mesh, edited);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.items[0].mesh, edited);
    let big = &e.scene.items[1].mesh;
    assert_eq!(big.stamp(), stamp, "the untouched item never changed");
    assert!(big.has_packed(), "nothing wrote to it");
    assert_eq!(*big, original);
}

#[test]
fn packed_slots_save_exactly_like_open_ones() {
    let mut scene = editor_with_big_untouched_item().scene;
    let open = persistence::encode(&scene).unwrap();
    assert!(scene.items[1].mesh.pack());
    assert!(scene.items[1].mesh.is_packed());
    let packed = persistence::encode(&scene).unwrap();
    assert_eq!(open, packed, "the file doesn't change");
    let reopened = persistence::decode(&packed).unwrap();
    assert_eq!(reopened.items[1].mesh, scene.items[1].mesh);
    assert!(reopened.items[1].mesh.validate().is_ok());
}

/// A packed slot is written from its lists (`mesh_pack::from_lists`):
/// byte for byte what its open form writes, with parts, labels, both
/// kinds of UVs and flat shading in play, and without opening it.
#[test]
fn a_dressed_packed_slot_saves_the_same_bytes_without_opening() {
    let mut mesh = dressed(40);
    for (i, face) in mesh.faces.iter_mut().enumerate() {
        if i % 7 == 0 {
            face.material_label = Some(format!("label{}", i % 2).into());
        }
    }
    let open = MeshSlot::new(mesh);
    let as_open = serde_json::to_string(&open).unwrap();
    let mut slot = open.clone();
    assert!(slot.pack());
    let opens = mesh_slot::read_opens();
    let as_packed = serde_json::to_string(&slot).unwrap();
    assert_eq!(mesh_slot::read_opens(), opens, "saving opened the slot");
    assert!(slot.is_packed());
    assert_eq!(as_open, as_packed);
    let back: MeshSlot = serde_json::from_str(&as_packed).unwrap();
    assert_eq!(back, open);
}

/// A grid with two materials, parts on some polygons, a UV map and a
/// legacy per-polygon UV list on every third polygon.
fn dressed(n: u32) -> Mesh {
    let mut mesh = grid(n);
    let mut uvs = Vec::new();
    for (i, face) in mesh.faces.iter_mut().enumerate() {
        if i % 2 == 1 {
            face.material = "Steel".into();
            face.smooth = false;
        }
        if i % 5 == 0 {
            face.part = Some(format!("part{}", i % 3).into());
        }
        if i % 3 == 0 {
            face.uv = Some(vec![glam::DVec2::new(i as f64, 0.5); 4]);
        }
        uvs.push(
            (0..4)
                .map(|c| (c != 2).then(|| glam::DVec2::new(i as f64, c as f64)))
                .collect(),
        );
    }
    mesh.uv_maps.insert("Texture".into(), uvs);
    mesh
}

/// E0 (mesh storage): a slot with a packed form answers its extent, its
/// summary and comparisons from the packed lists, opening nothing, and
/// the answers are the open mesh's.
#[test]
fn a_packed_slot_answers_and_compares_without_opening() {
    let mesh = dressed(40);
    let open = MeshSlot::new(mesh.clone());
    let mut slot = MeshSlot::new(mesh.clone());
    assert!(slot.pack());
    // A slot born packed has no open form to have asked beforehand.
    let born = match slot.read() {
        MeshView::Packed(p) => MeshSlot::from_packed(p.clone()),
        MeshView::Open(_) => panic!("slot should be packed"),
    };

    let opens = read_opens();
    for packed in [&slot, &born] {
        assert_eq!(packed.reach(), open.reach());
        assert_eq!(packed.bounds(), open.bounds());
        assert_eq!(*packed.face_summary(), *open.face_summary());
        assert!(packed.is_packed(), "asking opened nothing");
    }
    // Packed with packed, packed with open (both ways), packed with a mesh.
    assert!(slot == born && born == slot);
    assert!(born == open && open == born);
    assert!(born == mesh);
    assert!(Shared::new(mesh.clone()) == born);
    assert_eq!(read_opens(), opens, "nothing was opened to be read");
    assert!(slot.is_packed() && born.is_packed());

    // Every kind of difference is seen, still without opening.
    let differ = |change: fn(&mut Mesh)| {
        let mut other = mesh.clone();
        change(&mut other);
        let mut packed = MeshSlot::new(other.clone());
        assert!(packed.pack());
        assert!(born != packed, "packed with packed");
        assert!(born != MeshSlot::new(other.clone()), "packed with open");
        assert!(born != other, "packed with a mesh");
    };
    differ(|m| m.vertices[7].y += 1.0);
    differ(|m| m.faces[3].vertices.swap(0, 1));
    differ(|m| m.faces[3].material = "Glass".into());
    differ(|m| m.faces[3].smooth = !m.faces[3].smooth);
    differ(|m| m.faces[5].part = None);
    differ(|m| m.faces[4].material_label = Some("Label".into()));
    differ(|m| m.faces[3].uv = None);
    differ(|m| m.faces[3].uv.as_mut().unwrap()[1].x += 1.0);
    differ(|m| m.uv_maps.get_mut("Texture").unwrap()[9][0] = None);
    differ(|m| {
        let map = m.uv_maps.remove("Texture").unwrap();
        m.uv_maps.insert("Other".into(), map);
    });
    differ(|m| {
        m.attributes
            .polygon_sets
            .insert("Set".into(), [1].into_iter().collect());
    });
    differ(|m| {
        m.faces.pop();
        m.uv_maps.get_mut("Texture").unwrap().pop();
    });
    assert_eq!(read_opens(), opens);
}

/// Opening a big packed mesh builds its polygons on every core; the
/// result is the mesh that was packed, polygon for polygon.
#[test]
fn a_big_packed_mesh_opens_to_the_same_mesh() {
    // 200 x 200 = 40,000 polygons: over the every-core threshold.
    let mesh = dressed(200);
    let packed = PackedMesh::from_mesh(&mesh).unwrap();
    assert_eq!(packed.to_mesh(), mesh);
    assert_eq!(packed.starts().len(), mesh.faces.len() + 1);
    assert_eq!(packed.corners().len(), mesh.faces.len() * 4);
    assert_eq!(&packed.corners()[4..8], mesh.faces[1].vertices.as_slice());
}

/// Opt-in: how long opening a packed 2M-quad mesh takes, beside building
/// the same polygon records one after another (what opening did before it
/// used every core).
/// `cargo test --release -p operandi-core --test mesh_slot -- --ignored --nocapture open_speed`
#[test]
#[ignore = "opt-in speed probe"]
fn open_speed_probe() {
    let packed = PackedMesh::from_mesh(&dressed(1415)).unwrap();
    let best = |run: &dyn Fn() -> usize| {
        (0..5)
            .map(|_| {
                let t = std::time::Instant::now();
                std::hint::black_box(run());
                t.elapsed().as_secs_f64() * 1e3
            })
            .fold(f64::MAX, f64::min)
    };
    let one_core = best(&|| {
        let faces: Vec<Face> = (0..packed.polygon_count())
            .map(|f| Face {
                vertices: packed.polygon(f).to_vec(),
                uv: packed
                    .has_face_uv(f)
                    .then(|| (0..4).filter_map(|c| packed.face_uv(f, c)).collect()),
                material: packed.material(f).into(),
                smooth: packed.smooth(f),
                part: packed.part(f).map(Into::into),
                material_label: packed.material_label(f).map(Into::into),
            })
            .collect();
        let map = packed.uv_map("Texture").unwrap();
        let uvs: Vec<Vec<Option<glam::DVec2>>> = (0..faces.len())
            .map(|f| (0..4).map(|c| map.get(f, c)).collect())
            .collect();
        faces.len() + uvs.len() + packed.points().to_vec().len()
    });
    let every_core = best(&|| packed.to_mesh().faces.len());
    println!(
        "open 2M quads: {one_core:.0} ms one after another, {every_core:.0} ms with to_mesh ({} cores)",
        std::thread::available_parallelism().map_or(1, |n| n.get())
    );
}

/// Opt-in: packing 8 million triangles with a UV map by way of the full
/// mesh, against filling the builder directly (E0c).
/// `cargo test --release -p operandi-core --test mesh_slot -- --ignored --nocapture builder_speed`
#[test]
#[ignore = "opt-in speed probe"]
fn builder_speed_probe() {
    use glam::DVec2;
    use operandi_core::packed_mesh::PackedBuilder;
    let n: u32 = 2000;
    let points: Vec<DVec3> = (0..=n)
        .flat_map(|j| (0..=n).map(move |i| DVec3::new(i as f64, j as f64, 0.0)))
        .collect();
    let table: Vec<DVec2> = (0..points.len())
        .map(|p| DVec2::new(p as f64, 0.0))
        .collect();
    let triangles = move || {
        (0..n).flat_map(move |j| {
            (0..n).flat_map(move |i| {
                let a = j * (n + 1) + i;
                [[a, a + 1, a + n + 2], [a, a + n + 2, a + n + 1]]
            })
        })
    };
    let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e3;

    let t = std::time::Instant::now();
    let mut mesh = Mesh {
        vertices: points.clone(),
        ..Mesh::default()
    };
    let mut uvs = Vec::new();
    for tri in triangles() {
        mesh.faces.push(Face {
            vertices: tri.to_vec(),
            uv: None,
            material: "Default".into(),
            smooth: true,
            part: None,
            material_label: None,
        });
        uvs.push(tri.iter().map(|&p| Some(table[p as usize])).collect());
    }
    mesh.uv_maps.insert("Texture".into(), uvs);
    let full = ms(t);
    let t = std::time::Instant::now();
    let packed = packed_mesh::PackedMesh::from_mesh(&mesh).unwrap();
    let pack = ms(t);

    let t = std::time::Instant::now();
    let count = 2 * (n * n) as usize;
    let mut builder = PackedBuilder::with_capacity(count, count * 3);
    builder.set_points(points.clone());
    for tri in triangles() {
        builder.push_polygon(&tri, "Default", true, None).unwrap();
    }
    builder
        .uv_map_indexed("Texture", &table, triangles().flatten().map(Some))
        .unwrap();
    let direct = builder.finish().unwrap();
    let build = ms(t);
    assert!(direct == packed);
    println!(
        "{count} triangles: full mesh {full:.0} ms + pack {pack:.0} ms = {:.0} ms; builder {build:.0} ms",
        full + pack
    );
}

/// Opt-in: how long each stage of import's finish step, packing and the
/// validity check take on 8 million triangles with UVs and normals.
/// `cargo test --release -p operandi-core --test mesh_slot -- --ignored --nocapture finish_stage`
#[test]
#[ignore = "opt-in speed probe"]
fn finish_stage_probe() {
    use glam::DVec2;
    let n: u32 = 2000;
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            mesh.vertices.push(DVec3::new(
                i as f64,
                j as f64,
                ((i * 7 + j * 3) % 11) as f64 * 0.1,
            ));
        }
    }
    let mut faces = Vec::new();
    let mut uvs = Vec::new();
    let mut normals = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            for tri in [[a, a + 1, a + n + 2], [a, a + n + 2, a + n + 1]] {
                faces.push(Face {
                    vertices: tri.to_vec(),
                    uv: None,
                    material: "Default".into(),
                    smooth: true,
                    part: None,
                    material_label: None,
                });
                uvs.push(
                    tri.iter()
                        .map(|&p| Some(DVec2::new(p as f64, 0.0)))
                        .collect(),
                );
                normals.push(vec![Some(DVec3::Z); 3]);
            }
        }
    }
    mesh.faces = faces.into();
    mesh.uv_maps.insert("Texture".into(), uvs);
    mesh.attributes.normal_map_order = vec!["Surface Normal".into()];
    mesh.attributes
        .corner_normals
        .insert("Surface Normal".into(), normal_rows_from_options(normals));
    let time = |name: &str, run: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        run();
        println!("  {name}: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    };
    println!("{} triangles", mesh.faces.len());
    time("has_keyholes", &mut || assert!(!has_keyholes(&mesh)));
    time("degenerate scan (normals)", &mut || {
        use rayon::prelude::*;
        let d = (0..mesh.faces.len())
            .into_par_iter()
            .filter(|&f| mesh.normal(f) == DVec3::ZERO)
            .count();
        assert_eq!(d, 0);
    });
    time("edge exceptions", &mut || {
        assert!(interchange::edge_exceptions(&mesh).is_empty())
    });
    time("attributes.validate", &mut || {
        mesh.attributes.validate(&mesh).unwrap()
    });
    time("validate (whole, edges remembered)", &mut || {
        mesh.validate().unwrap()
    });
    let mut notes = Vec::new();
    let mut copy = mesh.clone();
    time("finish_mesh (whole, fresh copy)", &mut || {
        interchange::finish_mesh(&mut copy, "probe", &mut notes).unwrap()
    });
    time("pack", &mut || drop(PackedMesh::from_mesh(&mesh).unwrap()));
    let packed = PackedMesh::from_mesh(&mesh).unwrap();
    time("validity from the packed lists", &mut || {
        assert_eq!(packed.validate_plain(), Some(Ok(())))
    });
    time("validity through an open copy (before)", &mut || {
        packed.to_mesh().validate().unwrap()
    });
}

/// E0 part 2 (mesh storage): the validity check read from the packed
/// lists answers exactly what `Mesh::validate` answers, error text
/// included, or declines (`None`) and leaves it to the open form.
#[test]
fn the_packed_validity_check_answers_as_the_open_one() {
    // Small and over the every-core threshold, so both paths are tried.
    for n in [6u32, 200] {
        let base = dressed(n);
        let last = base.faces.len() - 1;
        let check = |what: &str, change: &dyn Fn(&mut Mesh), plain: bool| {
            let mut mesh = base.clone();
            change(&mut mesh);
            let packed = PackedMesh::from_mesh(&mesh).unwrap();
            let opens = read_opens();
            let answer = packed.validate_plain();
            assert_eq!(answer.is_some(), plain, "{what} ({n}): plain or not");
            if let Some(answer) = answer {
                assert_eq!(answer, mesh.validate(), "{what} ({n})");
            }
            // The slot gives the open answer either way.
            let slot = MeshSlot::from_packed(packed);
            assert_eq!(slot.validate(), mesh.validate(), "{what} ({n}): slot");
            assert!(slot.is_packed(), "{what} ({n}): slot stays packed");
            assert_eq!(read_opens(), opens, "{what} ({n}): no hidden open");
        };
        check("valid", &|_| {}, true);
        check("point not finite", &|m| m.vertices[3].x = f64::NAN, true);
        check("point too far", &|m| m.vertices[3].y = 2e9, true);
        check(
            "corner names no point",
            &|m| m.faces[last].vertices[2] = 9_999_999,
            true,
        );
        check(
            "repeated point",
            &|m| m.faces[2].vertices[1] = m.faces[2].vertices[0],
            true,
        );
        check(
            "repeated point, listed",
            &|m| {
                m.faces[2].vertices[1] = m.faces[2].vertices[0];
                m.attributes.degenerate_faces.insert(2);
            },
            // The repeated point leaves its old neighbours' sides unmatched
            // but makes no exceptional edge.
            true,
        );
        check(
            "two corners",
            &|m| {
                m.faces[4].vertices.truncate(2);
                if let Some(uv) = &mut m.faces[4].uv {
                    uv.truncate(2);
                }
                m.uv_maps.get_mut("Texture").unwrap()[4].truncate(2);
            },
            true,
        );
        check(
            "no area",
            &|m| {
                let p = m.vertices[m.faces[1].vertices[0] as usize];
                for &v in &m.faces[1].vertices.clone() {
                    m.vertices[v as usize] = p;
                }
            },
            true,
        );
        check(
            "UV map value not finite",
            &|m| {
                m.uv_maps.get_mut("Texture").unwrap()[5][1] =
                    Some(glam::DVec2::new(f64::INFINITY, 0.0))
            },
            true,
        );
        check(
            "polygon UV not finite",
            &|m| m.faces[3].uv.as_mut().unwrap()[0].y = f64::NAN,
            true,
        );
        check(
            "polygon set names no polygon",
            &|m| {
                m.attributes
                    .polygon_sets
                    .insert("Set".into(), [u32::MAX].into_iter().collect());
            },
            true,
        );
        check(
            "normal map of the wrong length",
            &|m| {
                m.attributes.corner_normals.insert(
                    "Normals".into(),
                    normal_rows_from_options(vec![vec![Some(DVec3::Z); 4]; 3]),
                );
            },
            true,
        );
        check(
            "edge uses listed on a clean mesh",
            &|m| {
                m.attributes
                    .extrude_edge_uses
                    .insert("0:1".into(), vec![[0, 0, 1]]);
            },
            true,
        );
        check(
            "kinds list of the wrong length",
            &|m| {
                m.attributes.representations = vec![PolygonRepresentation::Face; 2];
            },
            true,
        );
        // Left to the open form.
        check(
            "an edge with three polygons",
            &|m| {
                let mut extra = m.faces[0].clone();
                extra.vertices.reverse();
                m.faces.push(extra.clone());
                m.faces.push(extra);
                let row = m.uv_maps["Texture"][0].clone();
                let map = m.uv_maps.get_mut("Texture").unwrap();
                map.push(row.clone());
                map.push(row);
            },
            false,
        );
        check(
            "a crease",
            &|m| {
                m.attributes.creases.push(MeshCrease {
                    a: 0,
                    b: 1,
                    weight: 0.5,
                });
            },
            false,
        );
    }
}

/// The idle packer's job (huge-scene E3c): a slot's content is packed away
/// from the frame, and the packed form reaches every copy of that content
/// (an undo step's) without touching them. Copying a slot then drops the
/// open copy, and nothing was opened for it.
#[test]
fn a_pack_job_packs_every_copy_of_the_content() {
    let mesh = grid(40);
    let slot = MeshSlot::new(mesh.clone());
    let history = slot.clone();
    let opens = read_opens();
    let job = slot.pack_job().expect("an open 1,600-polygon slot packs");
    assert!(
        std::thread::spawn(move || job.run()).join().unwrap(),
        "packed on another thread"
    );
    for copy in [&slot, &history] {
        assert!(copy.has_packed() && !copy.is_packed());
        assert!(copy.has_spare_open(), "the open form is now spare");
        assert!(copy.pack_job().is_none(), "packed once for all copies");
    }
    let shed = history.clone();
    assert!(shed.is_packed(), "a copy leaves the open form behind");
    assert_eq!(shed.stamp(), slot.stamp());
    assert_eq!(shed, mesh);
    shed.validate().unwrap();
    assert_eq!(shed.cache_id(), slot.cache_id(), "keyed by content");
    assert_eq!(shed.cache_id(), shed.content_id());
    assert!(shed.is_packed(), "a view's key opens nothing");
    // A shed copy holds only the job's form, and still edits.
    let mut edited = shed.clone();
    edited.vertices[0].x += 1.;
    assert_ne!(edited.stamp(), shed.stamp());
    assert!(!edited.has_packed());
    assert_eq!(read_opens(), opens, "nothing was opened");
    // `pack` adopts the job's form instead of packing again.
    let mut live = slot;
    assert!(live.pack());
    assert!(live.is_packed());
    match (live.read(), shed.read()) {
        (MeshView::Packed(a), MeshView::Packed(b)) => {
            assert!(PackedMesh::shares_polygons(a, b), "one packed form")
        }
        _ => panic!("both packed"),
    }
}

/// An edit made while a job runs gets a new stamp and new facts: the job
/// packs the content it was given, which only the unedited copies (the
/// undo step) still hold.
#[test]
fn a_pack_job_never_packs_an_edited_slot() {
    let mesh = grid(40);
    let mut live = MeshSlot::new(mesh.clone());
    let history = live.clone();
    let job = live.pack_job().unwrap();
    live.vertices[0].z = 7.0;
    assert!(job.run());
    assert!(!live.has_packed(), "the edit isn't packed");
    assert_eq!(live.vertices[0].z, 7.0);
    assert!(history.has_spare_open(), "the undo step's content is");
    assert_eq!(history.clone(), mesh);
    // Small meshes get no job.
    assert!(MeshSlot::new(grid(4)).pack_job().is_none());
}

/// The point of packing an editable mesh nobody is editing (huge-scene
/// E3c): once its content is packed and the editor sheds spare open
/// copies, the full open form is gone from memory, from the scene, its
/// undo and redo steps and the element identities alike.
#[test]
fn a_packed_mesh_frees_its_open_form_everywhere_the_editor_keeps_it() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.active_mut().unwrap().mesh = grid(40).into();
    // Some history around it: another item made, undone, redone, moved.
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::NewMesh).unwrap();
    let slot = &e.scene.item(id).unwrap().mesh;
    let open = slot.open_handle().expect("open").downgrade();
    assert!(slot.pack_job().unwrap().run());
    e.shed_open_copies();
    assert!(e.scene.item(id).unwrap().mesh.is_packed());
    assert!(!open.is_alive(), "something still holds the open form");
    // Undo and redo still give the same mesh.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(id).unwrap().mesh, grid(40));
}
