//! The UV view's speed work (a user's ~486k-quad scene froze the UV
//! layout, 2026-12-02): regression tests for the faster seam and Overlap
//! searches, the per-version memo and the GPU drawing, and an opt-in speed
//! probe. The probe uses a generated mesh of the same size; `OPERANDI_BENCH_SCENE=<path>` runs it on a local scene file
//! instead (never commit or share such a scene).
//!
//! `cargo test --release -p operandi-app uv_view_big_mesh -- --ignored --nocapture`
use super::*;
use std::hint::black_box;
use std::time::Instant;

/// Quads per island side: the generated map is cut into islands this many
/// quads wide, so it has seams like a real unwrap.
pub(crate) const ISLAND: u32 = 50;

/// An `n` x `n` quad grid whose UV map is cut into ISLAND-wide islands,
/// laid out with gaps inside the 0-1 tile.
pub(crate) fn big_uv_grid(n: u32) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f64 / n as f64 - 0.5, j as f64 / n as f64 - 0.5);
            mesh.vertices
                .push(DVec3::new(x, y, 0.1 * (x * 9.).sin() * (y * 7.).cos()));
        }
    }
    let islands = n.div_ceil(ISLAND);
    let cell = 1. / islands as f64;
    let quad = cell * 0.9 / ISLAND as f64;
    let uv_of = |i: u32, j: u32, ci: u32, cj: u32| {
        DVec2::new(
            ci as f64 * cell + (i - ci * ISLAND) as f64 * quad,
            cj as f64 * cell + (j - cj * ISLAND) as f64 * quad,
        )
    };
    let mut rows = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            mesh.faces.push(operandi_core::Face {
                vertices: vec![a, a + 1, a + n + 2, a + n + 1],
                uv: None,
                material: Default::default(),
                smooth: false,
                part: None,
                material_label: None,
            });
            let (ci, cj) = (i / ISLAND, j / ISLAND);
            rows.push(
                [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
                    .iter()
                    .map(|&(u, v)| Some(uv_of(u, v, ci, cj)))
                    .collect(),
            );
        }
    }
    mesh.uv_maps.insert("Texture".into(), rows);
    mesh
}

fn time<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = black_box(f());
    println!(
        "PERF uv/{label} {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.
    );
    out
}

fn open_bench_scene(a: &mut Operandi) -> bool {
    let Some(path) = std::env::var_os("OPERANDI_BENCH_SCENE") else {
        return false;
    };
    a.open(std::path::PathBuf::from(path));
    let deadline = Instant::now() + std::time::Duration::from_secs(300);
    while a.import_job.is_some() && Instant::now() < deadline {
        a.poll_import();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    a.poll_import();
    if let Some(ready) = a.import_ready.take() {
        a.commit_import(ready);
    }
    a.import_message = None;
    a.mesh_cleanup = None;
    a.recovery = None;
    a.recovery_warning = None;
    let big = a
        .editor
        .scene
        .items
        .iter()
        .max_by_key(|i| i.mesh.faces.len())
        .map(|i| i.id);
    a.editor.scene.selection.item = big;
    true
}

#[test]
#[ignore = "opt-in UV view speed probe on a ~490k-quad mesh; see the file comment"]
fn uv_view_big_mesh() {
    let mut a = Operandi::empty();
    a.force_resident = true;
    if !open_bench_scene(&mut a) {
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh = big_uv_grid(700).into();
    }
    let Some(item) = a.editor.scene.active() else {
        panic!("no active mesh");
    };
    let map = target_uv_map(&item.mesh, None);
    println!(
        "polygons {} points {} map {map:?}",
        item.mesh.faces.len(),
        item.mesh.vertices.len()
    );
    let geometry = time("uv_geometry", || uv_geometry(&item.mesh, &map, vec![]));
    println!(
        "uv polygons {} seam segments {}",
        geometry.polygons.len(),
        geometry.seams.len()
    );
    time("overlapping", || overlapping(&geometry.polygons, |_| false));
    time("distortion_colours", || {
        distortion_colours(&item.mesh, &geometry.polygons)
    });
    time("coverage", || coverage(&geometry.polygons));

    drop(geometry);
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(1440., 900.);
    a.execute("layout.restore UV");
    // Shapes (no card) first, then on the card when there is one.
    let card = crate::performance_tests::headless_gpu();
    for gpu in [false, true] {
        if gpu {
            let Some(state) = card.clone() else {
                println!("no graphics device");
                break;
            };
            a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
        }
        let path = if gpu { "card" } else { "shapes" };
        a.run(Command::Mode(Mode::Polygon));
        for v in a.uv_views.values_mut() {
            v.show_overlap = false;
        }
        frames(&mut a, &ctx, size, &format!("{path}_polygon"));
        a.run(Command::Mode(Mode::Vertex));
        frames(&mut a, &ctx, size, &format!("{path}_vertex"));
        for v in a.uv_views.values_mut() {
            v.show_overlap = true;
        }
        frames(&mut a, &ctx, size, &format!("{path}_vertex_overlap"));
    }
}

/// Three frames, each with a pointer move: the UI pass and tessellation.
fn frames(a: &mut Operandi, ctx: &Context, size: Vec2, label: &str) {
    for k in 0..3 {
        let p = pos2(300. + k as f32 * 3., 400.);
        let t = Instant::now();
        let out = crate::tests::draw(a, ctx, size, vec![egui::Event::PointerMoved(p)]);
        let ui = t.elapsed();
        let shapes = out.shapes.len();
        let t = Instant::now();
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        let tess = t.elapsed();
        let vertices: usize = prims
            .iter()
            .map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(m) => m.vertices.len(),
                _ => 0,
            })
            .sum();
        println!(
            "PERF uv/frame_{label}_{k} ui {:.1} ms tessellate {:.1} ms shapes {shapes} vertices {vertices}",
            ui.as_secs_f64() * 1000.,
            tess.as_secs_f64() * 1000.
        );
    }
}

/// The old way of finding seams (a hash map of edges), as the reference
/// the sorted search must agree with.
fn seams_reference(polygons: &[(u32, Vec<u32>, Vec<DVec2>)]) -> Vec<(DVec2, DVec2)> {
    let mut edges: std::collections::HashMap<(u32, u32), Vec<(DVec2, DVec2)>> = Default::default();
    for (_, vertices, uv) in polygons {
        let n = uv.len();
        for i in 0..n {
            let (a, b) = (vertices[i], vertices[(i + 1) % n]);
            let (ua, ub) = (uv[i], uv[(i + 1) % n]);
            let (key, pair) = if a < b {
                ((a, b), (ua, ub))
            } else {
                ((b, a), (ub, ua))
            };
            edges.entry(key).or_default().push(pair);
        }
    }
    let close = |a: DVec2, b: DVec2| (a - b).abs().max_element() <= 1e-6;
    let mut seams = Vec::new();
    for uses in edges.values() {
        if uses.len() >= 2
            && uses
                .iter()
                .any(|u| !close(u.0, uses[0].0) || !close(u.1, uses[0].1))
        {
            seams.extend(uses.iter().copied());
        }
    }
    seams
}

fn sorted(mut v: Vec<(DVec2, DVec2)>) -> Vec<[u64; 4]> {
    let mut k: Vec<[u64; 4]> = v
        .drain(..)
        .map(|(a, b)| [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()])
        .collect();
    k.sort_unstable();
    k
}

/// A small map with islands (seams), a flipped polygon and stacked
/// polygons.
fn test_mesh() -> operandi_core::Mesh {
    let mut mesh = big_uv_grid(120);
    let rows = mesh.uv_maps.get_mut("Texture").unwrap();
    rows[5].reverse();
    rows[7] = rows[8].clone();
    // Stack a whole row of polygons on one spot, as stacked islands do.
    for f in 200..320 {
        rows[f] = rows[200].clone();
    }
    mesh
}

#[test]
fn seams_and_wire_match_the_polygon_outlines() {
    let mesh = test_mesh();
    let g = uv_geometry(&mesh, "Texture", vec![]);
    assert_eq!(
        sorted(g.seams.clone()),
        sorted(seams_reference(&g.polygons))
    );
    // The wire draws every polygon outline's segment, each spot once
    // (in either direction) unless a seam splits it.
    let key = |(a, b): (DVec2, DVec2)| {
        let (a, b) = if (a.x, a.y) <= (b.x, b.y) {
            (a, b)
        } else {
            (b, a)
        };
        [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()]
    };
    let mut outlines: Vec<[u64; 4]> = g
        .polygons
        .iter()
        .flat_map(|(_, _, q)| (0..q.len()).map(move |i| key((q[i], q[(i + 1) % q.len()]))))
        .collect();
    outlines.sort_unstable();
    outlines.dedup();
    let mut wire: Vec<[u64; 4]> = g.wire.iter().copied().map(key).collect();
    wire.sort_unstable();
    wire.dedup();
    assert_eq!(wire, outlines);
    // Half the lines: interior sides are shared.
    assert!(
        g.wire.len() < g.polygons.len() * 4 * 6 / 10,
        "{}",
        g.wire.len()
    );
}

#[test]
fn overlap_search_matches_checking_every_pair() {
    let mesh = test_mesh();
    let polygons: Vec<_> = uv_polygons(&mesh, "Texture")
        .into_iter()
        .take(2000)
        .collect();
    let tris: Vec<(usize, [DVec2; 3])> = polygons
        .iter()
        .enumerate()
        .flat_map(|(k, p)| triangles(&p.2).map(move |t| (k, t)))
        .collect();
    let mut want = vec![false; polygons.len()];
    for (i, a) in tris.iter().enumerate() {
        for b in &tris[i + 1..] {
            if a.0 != b.0 && tri_overlap(&a.1, &b.1) {
                want[a.0] = true;
                want[b.0] = true;
            }
        }
    }
    assert!(want.iter().filter(|&&o| o).count() >= 120);
    assert_eq!(overlapping(&polygons, |_| false), want);
}

#[test]
fn uv_data_is_kept_until_the_mesh_changes() {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = big_uv_grid(20).into();
    let item = a.editor.scene.active().unwrap();
    let first = uv_cache::uv_data(item, "Texture");
    let again = uv_cache::uv_data(item, "Texture");
    assert!(std::rc::Rc::ptr_eq(&first, &again), "same mesh: kept");
    // Any edit to the mesh takes a new stamp, so the data is made again.
    a.editor
        .scene
        .active_mut()
        .unwrap()
        .mesh
        .uv_maps
        .get_mut("Texture")
        .unwrap()[0][0] = Some(DVec2::new(0.9, 0.9));
    let item = a.editor.scene.active().unwrap();
    let edited = uv_cache::uv_data(item, "Texture");
    assert!(!std::rc::Rc::ptr_eq(&first, &edited), "edited: made again");
    assert_eq!(edited.geometry.polygons[0].2[0], DVec2::new(0.9, 0.9));
}

/// The UV view on a real (headless) graphics card: its polygons are drawn
/// by the card through a paint callback, and the pixels show the wire.
#[test]
fn uv_view_draws_on_the_graphics_card() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = big_uv_grid(20).into();
    let ctx = Context::default();
    theme::install(&ctx);
    let size = vec2(800., 600.);
    a.execute("layout.restore UV");
    a.run(Command::Mode(Mode::Polygon));
    // Polygon 42 is quad (2, 2): UVs 0.036-0.054 each way (0.018 a quad).
    a.editor.scene.selection.faces = vec![42].into();
    crate::tests::draw(&mut a, &ctx, size, vec![]);
    let view = *a.uv_views.keys().next().expect("a UV view");
    {
        let v = a.uv_views.get_mut(&view).unwrap();
        v.zoom = 3000.;
        v.center = DVec2::new(0.06, 0.045);
    }
    crate::tests::draw(&mut a, &ctx, size, vec![]);
    let out = crate::tests::draw(&mut a, &ctx, size, vec![]);
    let callbacks = out
        .shapes
        .iter()
        .filter(|s| matches!(s.shape, egui::Shape::Callback(_)))
        .count();
    assert_eq!(callbacks, 1, "the UV view's polygons go to the card");
    let uv = a.uv_views[&view].clone();
    let jobs = ctx.tessellate(out.shapes, 1.);
    let (w, h) = (size.x as u32, size.y as u32);
    let pixels = render(&state, &jobs, [w, h], 1.);
    let at = |q: DVec2| {
        let p = uv.to_screen(uv.rect, q);
        let i = ((p.y.round() as u32 * w + p.x.round() as u32) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    // A patch inside the selected polygon: one pixel in four has the full
    // selection fill, the others the tile as on an unselected polygon
    // (SFT-06). The wire between them is neither.
    const PATCH: u32 = 16;
    let fill = theme::viewport::selection_fill();
    let fill = [fill.r(), fill.g(), fill.b()];
    let plain = at(DVec2::new(0.081, 0.045));
    let wire = at(DVec2::new(0.072, 0.045));
    let middle = uv.to_screen(uv.rect, DVec2::new(0.045, 0.045));
    let (x0, y0) = (middle.x as u32 - PATCH / 2, middle.y as u32 - PATCH / 2);
    for (x, y) in (0..PATCH * PATCH).map(|i| (x0 + i % PATCH, y0 + i / PATCH)) {
        let i = ((y * w + x) * 4) as usize;
        let lit = (x + 2 * (y % 2)) % 4 == 0;
        let want = if lit { fill } else { plain };
        assert_eq!(pixels[i..i + 3], want, "pixel {x}, {y}");
    }
    assert_ne!(wire, plain, "the wire shows");
    assert_ne!(wire, fill);
}

pub(crate) fn render(
    state: &egui_wgpu::RenderState,
    jobs: &[egui::ClippedPrimitive],
    size: [u32; 2],
    pixels_per_point: f32,
) -> Vec<u8> {
    use egui_wgpu::wgpu;
    let (device, queue) = (&state.device, &state.queue);
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("UV view test target"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: state.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: size,
        pixels_per_point,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = state.renderer.write();
    let extra = renderer.update_buffers(device, queue, &mut encoder, jobs, &screen);
    {
        let view = target.create_view(&Default::default());
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("UV view test"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut pass, jobs, &screen);
    }
    let row = (size[0] * 4).div_ceil(256) * 256;
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("UV view test read"),
        size: (row * size[1]) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &read,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    queue.submit(extra.into_iter().chain([encoder.finish()]));
    read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let data = read.slice(..).get_mapped_range();
    let mut out = Vec::with_capacity((size[0] * size[1] * 4) as usize);
    for y in 0..size[1] {
        let start = (y * row) as usize;
        out.extend_from_slice(&data[start..start + (size[0] * 4) as usize]);
    }
    out
}
