//! #2096: a Wireframe view fills its selected polygons with dots
//! (gpu/wire_marks.rs), as VIEW-AND-HIGHLIGHT E1 measured them.
use crate::camera::View;
use crate::view_display::Style;
use crate::*;
use operandi_core::{Mesh, Mode};

/// Pictures of 2 m squares seen from above, `[height, facing up]` each at
/// the origin; the camera shows about 4 m across.
fn squares(list: &[(f64, bool)]) -> Mesh {
    let mut mesh = Mesh::default();
    for &(y, up) in list {
        let first = mesh.vertices.len() as u32;
        for (x, z) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            mesh.vertices.push(DVec3::new(x, y, z));
        }
        let order = if up { [0, 3, 2, 1] } else { [0, 1, 2, 3] };
        mesh.faces.push(Face {
            vertices: order.map(|i| first + i).to_vec(),
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    mesh
}

/// The dots in a filled patch (`Shot::patch`): one pixel in four.
const DOTS: usize = 64;

struct Shot {
    size: [u32; 2],
    rgba: Vec<u8>,
}

impl Shot {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.size[0] + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }
    /// The pixels of a 16 by 16 patch in the middle, clear of the wires.
    fn patch(&self) -> impl Iterator<Item = (u32, u32)> + use<> {
        let [w, h] = self.size;
        // Off the centre lines, where nothing but the fill can be.
        let (x0, y0) = (w / 2 + 4, h / 2 + 4);
        (y0..y0 + 16).flat_map(move |y| (x0..x0 + 16).map(move |x| (x, y)))
    }
    /// How many of the patch's 256 pixels have the full fill colour.
    fn dots(&self) -> usize {
        let fill = theme::viewport::selection_fill();
        self.patch()
            .filter(|&(x, y)| self.at(x, y) == [fill.r(), fill.g(), fill.b()])
            .count()
    }
}

/// An app with `mesh` in a plain Wireframe view from above, `selected`
/// polygons picked, or nothing where there is no graphics device.
fn app(mesh: Mesh, selected: &[u32]) -> Option<(Operandi, Context)> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    a.display.settings.drawing.work_plane = crate::view::view_display::WorkPlaneShow::Never;
    a.display.settings.drawing.grid = false;
    a.display.settings.drawing.grid_axes = false;
    a.display.settings.active.style = Style::Wireframe;
    a.display.settings.inactive.style = Style::Solid;
    a.camera.view = View::Top;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 6.;
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = selected.to_vec().into();
    Some((a, ctx))
}

fn shoot(a: &mut Operandi, ctx: &Context) -> Shot {
    for _ in 0..3 {
        crate::tests::draw(a, ctx, vec2(600., 400.), vec![]);
    }
    let (_, size, rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    Shot { size, rgba }
}

/// A mesh's selected polygons, and the picture of them.
fn picture(mesh: Mesh, selected: &[u32]) -> Option<Shot> {
    let (mut a, ctx) = app(mesh, selected)?;
    Some(shoot(&mut a, &ctx))
}

#[test]
fn one_pixel_in_four_takes_the_selection_fill() {
    let Some(shot) = picture(squares(&[(0., true), (0.5, true)]), &[0]) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let fill = theme::viewport::selection_fill();
    let empty = picture(squares(&[(0., true), (0.5, true)]), &[]).unwrap();
    assert_eq!(empty.dots(), 0, "nothing selected, nothing filled");
    for (x, y) in shot.patch() {
        let lit = (x + 2 * (y % 2)) % 4 == 0;
        let want = if lit {
            [fill.r(), fill.g(), fill.b()]
        } else {
            empty.at(x, y)
        };
        assert_eq!(shot.at(x, y), want, "pixel {x}, {y}");
    }
}

#[test]
fn both_sides_fill_and_overlaps_do_not_add_up() {
    let away = [(0., false), (0.5, true)];
    let Some(far) = picture(squares(&away), &[0]) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    assert_eq!(far.dots(), DOTS, "a polygon facing away fills the same");
    let both = picture(squares(&away), &[0, 1]).unwrap();
    assert_eq!(both.dots(), DOTS);
    assert!(
        both.patch().all(|(x, y)| both.at(x, y) == far.at(x, y)),
        "one in front of the other looks like one alone"
    );
}

#[test]
fn only_polygons_mode_with_show_selected_filling_fills() {
    let Some((mut a, ctx)) = app(squares(&[(0., true), (0.5, true)]), &[0]) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    assert_eq!(shoot(&mut a, &ctx).dots(), DOTS);
    a.display.settings.drawing.selected_filling = false;
    assert_eq!(shoot(&mut a, &ctx).dots(), 0, "Show Selected Filling off");
    a.display.settings.drawing.selected_filling = true;
    a.selection_preferences.selection_fill_opacity = 0;
    let wires_only = shoot(&mut a, &ctx).dots();
    a.selection_preferences.selection_fill_opacity = 100;
    assert_eq!(wires_only, 0, "Wires Only");
    let id = a.editor.scene.items[0].id;
    a.editor.scene.select_item(Some(id));
    for mode in [Mode::Item, Mode::Edge, Mode::Vertex] {
        a.editor.scene.selection.mode = mode;
        assert_eq!(shoot(&mut a, &ctx).dots(), 0, "{mode:?}");
    }
}

#[test]
fn a_solid_inactive_mesh_in_front_lets_the_dots_through_fainter() {
    let Some((mut a, ctx)) = app(squares(&[(0., true)]), &[0]) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let mut plain = a.editor.scene.items[0].clone();
    let front = a.editor.scene.items[0].id;
    plain.id = 9000;
    plain.mesh = squares(&[(1., true)]).into();
    a.editor.scene.items.push(plain);
    a.editor.scene.selection.item = Some(front);
    let shown = shoot(&mut a, &ctx);
    a.editor.scene.selection.faces = Vec::new().into();
    let bare = shoot(&mut a, &ctx);
    assert_eq!(shown.dots(), 0, "none in full colour");
    let fill = theme::viewport::selection_fill();
    for (x, y) in shown.patch() {
        let under = bare.at(x, y);
        if (x + 2 * (y % 2)) % 4 != 0 {
            assert_eq!(shown.at(x, y), under, "pixel {x}, {y}");
            continue;
        }
        for (c, full) in [fill.r(), fill.g(), fill.b()].into_iter().enumerate() {
            let want = f32::from(under[c]) * 0.7 + f32::from(full) * 0.3;
            let got = f32::from(shown.at(x, y)[c]);
            assert!((got - want).abs() < 2., "pixel {x}, {y}: {got} for {want}");
        }
    }
}

#[test]
fn locked_polygons_do_not_fill() {
    let Some((mut a, ctx)) = app(squares(&[(0., true), (0.5, true)]), &[0]) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    let before = shoot(&mut a, &ctx);
    let item = a.editor.scene.active_mut().unwrap();
    item.elements.locked.faces.insert(1);
    let locked = shoot(&mut a, &ctx);
    assert!(
        before
            .patch()
            .all(|(x, y)| before.at(x, y) == locked.at(x, y)),
        "the locked polygon over the selected one adds nothing"
    );
}

/// A subdivided mesh draws from patches on the graphics card.
#[test]
fn a_subdivided_mesh_fills_its_selected_polygons_too() {
    let Some((mut a, ctx)) = app(squares(&[(0., false), (0.5, true)]), &[0]) else {
        eprintln!("skipped: no graphics device");
        return;
    };
    a.run(Command::ToggleSubdivision(
        operandi_core::subdivision::Toggle::Subdivision,
    ));
    a.editor.scene.selection.faces = vec![0].into();
    let shot = shoot(&mut a, &ctx);
    if a.viewport_gpu.as_ref().unwrap().patched_items() == 0 {
        eprintln!("skipped: this device draws no patches");
        return;
    }
    assert_eq!(shot.dots(), DOTS);
    a.editor.scene.selection.faces = Vec::new().into();
    assert_eq!(shoot(&mut a, &ctx).dots(), 0);
}
