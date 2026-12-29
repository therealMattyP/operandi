//! The huge-scene test (guardrails G3, 2026-12-06): one of the made-up
//! 20-million-triangle scenes (huge_scene_shapes.rs) through the things a
//! user does first, each action measured, and the numbers held to the
//! limits in `huge_scene_limits.txt`. Run nightly on the Windows box and
//! the Mac by `scripts/huge-scene-test.sh` (one scene per process, so each
//! peak is that scene's own); see docs/HUGE_SCENE_TEST.md.
//!
//! `OPERANDI_HUGE_SCENE=a|b|c cargo test --release -p operandi-app
//! huge_scene_actions -- --ignored --nocapture`
//!
//! - `OPERANDI_HUGE_SCALE` (default 1): a smaller copy of the scene, for a
//!   quick try (0.01 is 200,000 triangles). Limits apply only at 1.
//! - `OPERANDI_HUGE_DIR`: where the scenes are generated and kept (default
//!   the system's temporary folder); a run reuses the files it finds.
//! - `OPERANDI_HUGE_MACHINE`: the limits' machine name (`windows-box`,
//!   `mac`); without it the numbers are printed and nothing is checked.
//! - `OPERANDI_HUGE_RESULTS=<file>`: also append each action's line there.
//!
//! `first_picture` is the whole fill; `picture_in_view` is the seconds
//! until no item inside the view still waits. Scene b is then imported
//! again (`import_again`) and filled with an Alt-drag orbit held through
//! every frame (`fill_orbiting`, `fill_orbiting_in_view`): its longest
//! frame is what a user feels turning the view while it loads.
//!
//! Each action prints one `HUGE` line: seconds; the longest single frame
//! (`stall_ms`); frame times, typical (median) and the worst 5% (`p95`);
//! the highest process memory during it (`peak_mb`: commit on Windows,
//! footprint on macOS); the card's memory after it; bytes sent to the
//! card; and bytes written to disk. Draw calls aren't counted yet: the
//! renderer has no counter (it belongs with the viewport drawing work).
mod instancers;
mod slider_drag;

use super::huge_scene_shapes::{self, Shape};
use crate::graphics::process_memory::{self, MB, PeakWatch};
use crate::*;
use std::collections::BTreeMap;
use std::time::Instant;

mod uv_drag;

/// The view the frames are drawn at: a common laptop screen's viewport.
const VIEW: Vec2 = vec2(1440., 900.);
/// Orbit frames for "orbit settled", a full turn.
const ORBIT_FRAMES: usize = 120;
/// Drag frames of the point move.
const DRAG_FRAMES: usize = 30;
/// A frame-by-frame action gives up after this long, so one runaway action
/// still leaves time for the rest (the whole run must stay under 30
/// minutes on the Windows box).
const ACTION_MOST_SECS: f64 = 240.;
/// The limits, checked in. PRs may only lower them
/// (scripts/huge-scene-limits-check.py).
const LIMITS: &str = include_str!("huge_scene_limits.txt");

/// One action's numbers.
#[derive(Clone, Debug, Default)]
struct Measured {
    seconds: f64,
    frames: Vec<f64>,
    peak_mb: f64,
    card_mb: Option<f64>,
    uploaded_mb: f64,
    written_mb: f64,
    /// Mesh draw calls per drawn frame (graphics/draw_calls.rs), where the
    /// action draws frames.
    draws: Option<f64>,
}

impl Measured {
    fn write(&self, scene: &str, name: &str) {
        let line = format!(
            "HUGE {} {name} {}",
            scene,
            self.metrics()
                .iter()
                .map(|(k, v)| format!("{k}={v:.2}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        println!("{line}");
        if let Some(file) = std::env::var_os("OPERANDI_HUGE_RESULTS") {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    /// The numbers by name, as the limits file names them.
    fn metrics(&self) -> BTreeMap<&'static str, f64> {
        let mut sorted = self.frames.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |q: f64| {
            if sorted.is_empty() {
                0.
            } else {
                sorted[((sorted.len() as f64 * q).ceil() as usize).clamp(1, sorted.len()) - 1]
            }
        };
        let mut m = BTreeMap::from([
            ("seconds", self.seconds),
            ("stall_ms", sorted.last().copied().unwrap_or(0.)),
            ("frame_ms", at(0.5)),
            ("frame_p95_ms", at(0.95)),
            ("peak_mb", self.peak_mb),
            ("uploaded_mb", self.uploaded_mb),
            ("written_mb", self.written_mb),
        ]);
        if let Some(card) = self.card_mb {
            m.insert("card_mb", card);
        }
        if let Some(draws) = self.draws {
            m.insert("draws", draws);
        }
        m
    }
}

/// Draws frames on a real (headless) card and measures actions.
struct Run {
    ctx: Context,
    device: egui_wgpu::wgpu::Device,
    card: egui_wgpu::RenderState,
    watch: PeakWatch,
    scene: &'static str,
    shape: Shape,
    scale: f64,
    results: Vec<(String, Measured)>,
    /// How long the idle packer's own steps took (`idle_pack`,
    /// `orbit_packed`): reported on their own lines and left out of
    /// `whole_run`, whose limit was set before they existed.
    packer_steps_secs: f64,
}

impl Run {
    /// One whole frame, waiting for the card to finish it; its time in ms.
    fn frame(&self, a: &mut Operandi, events: Vec<Event>) -> f64 {
        let t = Instant::now();
        std::hint::black_box(crate::tests::draw(a, &self.ctx, VIEW, events));
        let _ = self
            .device
            .poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
        t.elapsed().as_secs_f64() * 1000.
    }

    /// Runs `action`, which returns its frame times and bytes written, and
    /// records it as `name`.
    fn measure(
        &mut self,
        a: &mut Operandi,
        name: &str,
        action: impl FnOnce(&Run, &mut Operandi) -> (Vec<f64>, u64),
    ) {
        self.watch.take();
        let uploaded = a.rebuild_totals().uploaded;
        let calls = draw_calls(a);
        let t = Instant::now();
        let (frames, written) = action(self, a);
        let draws =
            (!frames.is_empty()).then(|| (draw_calls(a) - calls) as f64 / frames.len() as f64);
        let m = Measured {
            seconds: t.elapsed().as_secs_f64(),
            frames,
            peak_mb: self.watch.take() as f64 / MB,
            card_mb: crate::gpu_memory::sample(&self.card).map(|s| s.used as f64 / MB),
            uploaded_mb: a.rebuild_totals().uploaded.saturating_sub(uploaded) as f64 / MB,
            written_mb: written as f64 / MB,
            draws,
        };
        self.report(name, m);
    }

    /// Prints a `MEMORY` line: where the memory goes, by category
    /// (graphics/memory_readout.rs), after `after`. Not a limit: the report
    /// lists it so a new big holder shows by name.
    fn readout(&self, a: &Operandi, after: &str) {
        println!(
            "MEMORY {} {after} {}",
            self.scene,
            a.memory_readout().line()
        );
    }

    /// Prints an action's `HUGE` line (and appends it to
    /// `OPERANDI_HUGE_RESULTS`) and keeps its numbers for the limits.
    fn report(&mut self, name: &str, m: Measured) {
        m.write(self.scene, name);
        self.results.push((name.to_string(), m));
    }

    /// Frames until every item is drawn (items fill in over frames, the
    /// rest waiting as boxes: gpu_memory.rs `Fill`), as the app shows the
    /// first picture; with `orbit`, an Alt-drag orbit held through every
    /// frame, as a user turning the view while it loads. Also returns the
    /// seconds until no item inside the view still waits (the on-screen
    /// picture complete), which can come before the whole fill.
    fn until_filled(&self, a: &mut Operandi, orbit: bool) -> (Vec<f64>, Option<f64>) {
        let bounds = item_bounds(a);
        let c = a.viewport_rect.center();
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::ALT,
        };
        let t = Instant::now();
        let mut frames = Vec::new();
        let mut in_view = None;
        let mut k = 0.;
        loop {
            let events = match (orbit, frames.is_empty()) {
                (false, _) => vec![],
                (true, true) => vec![Event::PointerMoved(c), press(c, true)],
                // Back and forth, so the drag stays inside the view.
                (true, false) => {
                    k += 1.;
                    vec![Event::PointerMoved(c + vec2(40. * (k * 0.2f32).sin(), 0.))]
                }
            };
            frames.push(self.frame(a, events));
            if in_view.is_none() && waiting_in_view(a, &bounds) == 0 {
                in_view = Some(t.elapsed().as_secs_f64());
            }
            if a.gpu_memory.fill.waiting == 0 || t.elapsed().as_secs_f64() > ACTION_MOST_SECS {
                break;
            }
            // An orbit drag draws frame after frame, as the app does while
            // the pointer moves; a still view waits between looks.
            if !orbit {
                std::thread::sleep(FILL_LOOK);
            }
        }
        if orbit {
            self.frame(a, vec![press(c, false)]);
        }
        (frames, in_view)
    }

    /// Frames, a look apart, until no item waits to be built: what an
    /// action costs until its picture is whole. None when nothing waits.
    fn settle(&self, a: &mut Operandi) -> Vec<f64> {
        let t = Instant::now();
        let mut out = Vec::new();
        while a.gpu_memory.fill.waiting > 0 && t.elapsed().as_secs_f64() < ACTION_MOST_SECS {
            std::thread::sleep(FILL_LOOK);
            out.push(self.frame(a, vec![]));
        }
        out
    }

    /// `frames` frames of `step`, stopping early past [`ACTION_MOST_SECS`].
    fn frames(
        &self,
        a: &mut Operandi,
        frames: usize,
        mut step: impl FnMut(&mut Operandi, usize) -> Vec<Event>,
    ) -> Vec<f64> {
        let t = Instant::now();
        let mut out = Vec::new();
        for k in 0..frames {
            let events = step(a, k);
            out.push(self.frame(a, events));
            if t.elapsed().as_secs_f64() > ACTION_MOST_SECS {
                break;
            }
        }
        out
    }

    /// A command as the command line runs it, then the frame that shows it.
    /// The frames after it until the picture is whole count too (builds
    /// spread over frames as in the app: `fresh_app`).
    fn command(&self, a: &mut Operandi, line: &str) -> Vec<f64> {
        a.execute(line);
        let mut frames = vec![self.frame(a, vec![])];
        frames.extend(self.settle(a));
        frames
    }
}

/// The longest the idle packer is given to pack the scene.
const IDLE_PACK_MOST_SECS: f64 = 600.;

/// Frames, a look apart, until the idle packer (items/idle_packer.rs,
/// huge-scene E3e) has packed every mesh it may (`idle_pack`: its seconds
/// include the 2 s quiet wait), then the memory readout and a second full
/// orbit (`orbit_packed`): a packed mesh the view opened again would show
/// there as slow frames and memory climbing back. The `PACKED` line says
/// how many rest packed, and how many packed meshes were opened again to
/// be read (on this thread).
fn idle_pack(run: &mut Run, a: &mut Operandi) {
    let began = Instant::now();
    let opens = operandi_core::mesh_slot::read_opens();
    run.measure(a, "idle_pack", |run, a| {
        let t = Instant::now();
        let mut frames = Vec::new();
        while !a.idle_packer.has_nothing_left() && t.elapsed().as_secs_f64() < IDLE_PACK_MOST_SECS {
            std::thread::sleep(FILL_LOOK);
            frames.push(run.frame(a, vec![]));
        }
        (frames, 0)
    });
    run.readout(a, "idle_pack");
    run.measure(a, "orbit_packed", |run, a| {
        let frames = run.frames(a, ORBIT_FRAMES, |a, _| {
            a.camera.yaw += std::f64::consts::TAU / ORBIT_FRAMES as f64;
            Vec::new()
        });
        (frames, 0)
    });
    run.packer_steps_secs += began.elapsed().as_secs_f64();
    let reopened = operandi_core::mesh_slot::read_opens() - opens;
    let items = &a.editor.scene.items;
    let packed = items.iter().filter(|i| i.mesh.is_packed()).count();
    let (jobs, given_up) = a.idle_packer.counts();
    println!(
        "PACKED {} {packed} of {} items; packed by jobs {jobs}, given up {given_up}, reopens {reopened}",
        run.scene,
        items.len()
    );
    run.readout(a, "orbit_packed");
}

/// Each mesh item's world box corners (points' box through its placement),
/// read once before a fill.
fn item_bounds(a: &Operandi) -> std::collections::HashMap<u64, [DVec3; 8]> {
    let scene = &a.editor.scene;
    let mut out = std::collections::HashMap::new();
    for item in &scene.items {
        let points = item.mesh.points();
        if points.is_empty() {
            continue;
        }
        let (lo, hi) = points.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let m = scene.world_matrix(item.id).unwrap_or_default();
        let corner = |k: usize| {
            m.transform_point3(DVec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            ))
        };
        out.insert(item.id, std::array::from_fn(corner));
    }
    out
}

/// Items not yet drawn (still boxes) whose box reaches into the view.
fn waiting_in_view(a: &Operandi, bounds: &std::collections::HashMap<u64, [DVec3; 8]>) -> usize {
    let r = a.viewport_rect;
    a.item_triangles()
        .iter()
        .filter(|(id, _, built)| !built || a.gpu_memory.stand_ins.contains(id))
        .filter(|(id, _, _)| {
            bounds.get(id).is_some_and(|corners| {
                let seen: Vec<Pos2> = corners
                    .iter()
                    .filter_map(|&c| a.camera.project(c, r).map(|(p, _)| p))
                    .collect();
                // Behind the eye in part: count it (it may cover the view).
                seen.len() < 8 || r.intersects(Rect::from_points(&seen))
            })
        })
        .count()
}

/// The item with the most polygons (the one a user edits in scene a).
fn largest_item(a: &Operandi) -> Option<u64> {
    a.editor
        .scene
        .items
        .iter()
        .filter(|i| i.instance_of.is_none())
        // Counted without opening: a packed mesh stays packed.
        .max_by_key(|i| i.mesh.polygon_count())
        .map(|i| i.id)
}

/// Selects one point of the largest item, starts Move, drags its handle
/// for [`DRAG_FRAMES`] frames and lets go.
fn drag_one_point(run: &Run, a: &mut Operandi) -> Vec<f64> {
    let Some(item) = largest_item(a) else {
        return Vec::new();
    };
    a.run(Command::Mode(Mode::Vertex));
    a.run(Command::Select {
        item,
        hit: operandi_core::Component::Vertex(0),
        replace: true,
        remove: false,
    });
    a.activate(Tool::Move);
    let mut frames = vec![run.frame(a, vec![])];
    let r = a.viewport_rect;
    // The first spot on a coarse grid over the view that grabs a handle.
    let start = (0..120)
        .flat_map(|y| (0..180).map(move |x| (x, y)))
        .map(|(x, y)| r.left_top() + vec2(x as f32 * 8. + 10., y as f32 * 8. + 10.))
        .find(|&p| a.handle_hit(p, r).is_some())
        .unwrap_or(r.center());
    frames.push(run.frame(
        a,
        vec![
            Event::PointerMoved(start),
            crate::tests::pointer(start, true, Modifiers::NONE),
        ],
    ));
    let mut end = start;
    frames.extend(run.frames(a, DRAG_FRAMES, |_, k| {
        end = start + vec2(k as f32 * 0.7, k as f32 * -0.5);
        vec![Event::PointerMoved(end)]
    }));
    frames.push(run.frame(a, vec![crate::tests::pointer(end, false, Modifiers::NONE)]));
    frames
}

/// Entering Polygon mode on the freshly loaded scene, with frames 33 ms
/// apart until no mesh is still being made ready to edit behind them
/// (gpu_scene.rs `building_behind`, F's #688): `seconds` is how long that
/// takes, `stall_ms` the worst frame meanwhile (the hitch a user feels).
/// The edit that follows (`first_edit`) then finds the mesh ready.
fn polygon_mode(run: &mut Run, a: &mut Operandi) {
    run.measure(a, "polygon_mode", |run, a| {
        a.run(Command::Mode(Mode::Polygon));
        let t = Instant::now();
        let mut frames = vec![run.frame(a, vec![])];
        while a.resident_cache.building_behind() && t.elapsed().as_secs_f64() < ACTION_MOST_SECS {
            std::thread::sleep(FILL_LOOK);
            frames.push(run.frame(a, vec![]));
        }
        frames.extend(run.settle(a));
        (frames, 0)
    });
}

/// The first point drag on the freshly loaded scene, and its drop: what a
/// user pays the first time they edit a big mesh (it may have to turn
/// into its editable form first). Undone afterwards, unmeasured, and
/// back in Polygon mode, so the actions after it see the scene as
/// loaded; `move_point` later times a drag on a mesh already edited.
fn first_edit(run: &mut Run, a: &mut Operandi) {
    run.measure(a, "first_edit", |run, a| {
        let mut frames = drag_one_point(run, a);
        a.run(Command::Drop);
        frames.push(run.frame(a, vec![]));
        frames.extend(run.settle(a));
        (frames, 0)
    });
    run.command(a, "Undo");
    a.run(Command::Mode(Mode::Polygon));
    run.frame(a, vec![]);
}

/// Writes `scene` the way the recovery journal does, into a scratch
/// folder, and returns the bytes on disk.
fn journal_bytes(scene: &Scene, dir: &std::path::Path) -> u64 {
    let path = dir.join("huge-scene-journal.opscene");
    let gate = crate::files::journal_gate::JournalGate::default();
    let written = crate::write_journal(&path, scene.clone(), &gate);
    // The big meshes are in files beside the journal: count and remove
    // them too.
    let bytes = operandi_core::journal_parts::bytes(&path);
    operandi_core::journal_parts::remove(&path);
    assert!(written.is_ok(), "journal write failed: {:?}", written.err());
    bytes
}

/// Mesh draw calls so far (gpu.rs `ViewportGpu::draw_calls`, a running
/// total): read before and after an action, the difference is its calls.
fn draw_calls(a: &Operandi) -> u64 {
    a.viewport_gpu.as_ref().map_or(0, |g| g.draw_calls())
}

/// Saves `scene` into a scratch folder and returns the bytes on disk.
fn save_bytes(scene: &Scene, dir: &std::path::Path) -> u64 {
    let path = dir.join("huge-scene-save.opscene");
    let saved = operandi_core::persistence::save(&path, scene);
    let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
    let _ = std::fs::remove_file(&path);
    assert!(saved.is_ok(), "save failed: {:?}", saved.err());
    bytes
}

/// Every action, in the order a user meets them.
/// What the wire over the fills costs a turning view (asked for with
/// `OPERANDI_HUGE_WIRES`; not part of the nightly, so `whole_run` keeps
/// its meaning): the same full turn as `orbit` with Fade Wireframe on
/// Small Polygons off (`orbit_no_fade`: every stroke drawn), then with no
/// wire at all (`orbit_no_wire`). `orbit` less `orbit_no_wire` is the
/// wire's share of a frame; a user's 47M-triangle scene turned at 13
/// frames a second with its wire on (2026-12-23).
fn wire_cost(run: &mut Run, a: &mut Operandi) {
    let turn = |run: &Run, a: &mut Operandi| {
        // The switch's own frame is not the turn's.
        run.frame(a, vec![]);
        let frames = run.frames(a, ORBIT_FRAMES, |a, _| {
            a.camera.yaw += std::f64::consts::TAU / ORBIT_FRAMES as f64;
            Vec::new()
        });
        (frames, 0)
    };
    let fade = a.viewport_preferences.fade_small_wire;
    a.viewport_preferences.fade_small_wire = false;
    run.measure(a, "orbit_no_fade", turn);
    a.viewport_preferences.fade_small_wire = fade;
    let shown = a.display.settings;
    a.display.settings.active.overlay = crate::view_display::Overlay::None;
    a.display.settings.inactive.overlay = crate::view_display::Overlay::None;
    // Item mode's wire is this switch, whatever the overlay (VS-6).
    a.display.settings.drawing.item_mode_wireframe = false;
    run.measure(a, "orbit_no_wire", turn);
    a.display.settings = shown;
    run.frame(a, vec![]);
}

fn run_actions(run: &mut Run, a: &mut Operandi, path: &std::path::Path, scratch: &std::path::Path) {
    run.measure(a, "import", |_, a| {
        if path.extension().is_some_and(|e| e == "opscene") {
            a.open(path.to_path_buf());
        } else {
            a.import_interchange(path.to_path_buf());
        }
        assert!(
            !a.editor.scene.items.is_empty(),
            "the scene didn't load: {}",
            a.status
        );
        (Vec::new(), 0)
    });
    let (lo, hi) = huge_scene_shapes::bounds(run.shape, run.scale);
    a.fit_view_to(lo, hi);
    let mut in_view = None;
    run.measure(a, "first_picture", |run, a| {
        let (frames, seen) = run.until_filled(a, false);
        in_view = seen;
        (frames, 0)
    });
    run.readout(a, "first_picture");
    if let Some(seconds) = in_view {
        let m = Measured {
            seconds,
            ..Default::default()
        };
        run.report("picture_in_view", m);
    }
    run.measure(a, "orbit", |run, a| {
        let frames = run.frames(a, ORBIT_FRAMES, |a, _| {
            a.camera.yaw += std::f64::consts::TAU / ORBIT_FRAMES as f64;
            Vec::new()
        });
        (frames, 0)
    });
    if std::env::var_os("OPERANDI_HUGE_WIRES").is_some() {
        wire_cost(run, a);
    }
    polygon_mode(run, a);
    run.measure(a, "select_polygon", |run, a| {
        a.run(Command::Mode(Mode::Polygon));
        let mut frames = vec![run.frame(a, vec![])];
        // A click in the middle of the view, as a user picks a polygon.
        let c = a.viewport_rect.center();
        frames.push(run.frame(a, vec![Event::PointerMoved(c)]));
        frames.push(run.frame(a, vec![crate::tests::pointer(c, true, Modifiers::NONE)]));
        frames.push(run.frame(a, vec![crate::tests::pointer(c, false, Modifiers::NONE)]));
        frames.push(run.frame(a, vec![]));
        frames.extend(run.settle(a));
        (frames, 0)
    });
    first_edit(run, a);
    run.measure(a, "select_all", |run, a| (run.command(a, "select.all"), 0));
    run.readout(a, "select_all");
    run.measure(a, "hide", |run, a| (run.command(a, "hide.sel"), 0));
    run.measure(a, "unhide", |run, a| (run.command(a, "unhide"), 0));
    run.measure(a, "move_point", |run, a| (drag_one_point(run, a), 0));
    run.measure(a, "drop", |run, a| {
        a.run(Command::Drop);
        let mut frames = vec![run.frame(a, vec![])];
        frames.extend(run.settle(a));
        (frames, 0)
    });
    run.measure(a, "undo", |run, a| (run.command(a, "Undo"), 0));
    run.measure(a, "redo", |run, a| (run.command(a, "Redo"), 0));
    run.readout(a, "redo");
    if crate::items::idle_packer::enabled() {
        idle_pack(run, a);
    }
    run.measure(a, "journal_write", |_, a| {
        (Vec::new(), journal_bytes(&a.editor.scene, scratch))
    });
    run.measure(a, "save", |_, a| {
        (Vec::new(), save_bytes(&a.editor.scene, scratch))
    });
    // Every packed mesh opened again to be read since the scene came in
    // (the `PACKED` line counts only the packing phase): an action or the
    // save that unpacks meshes behind the packer's back shows here.
    println!(
        "REOPENS {} through_save {}",
        run.scene,
        operandi_core::mesh_slot::read_opens()
    );
    if run.shape == Shape::ManyParts {
        fill_while_orbiting(run, a, path);
        fill_zoomed_in(run, a, path);
        material_edits(run, a);
    }
}

/// Scene b with a material tag on every part, in a fresh app, the whole
/// scene in view: a Shader Tree group made for each tag, then one
/// material's colour changed, then the Base Material's, each until its
/// picture is whole. A tester's 47-million-triangle model froze for 30 to
/// 40 seconds on every colour change (2026-12-06).
fn material_edits(run: &mut Run, a: &mut Operandi) {
    use operandi_core::shader_tree::{NodeKind, ShaderTreeEdit};
    let dir = std::env::var_os("OPERANDI_HUGE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("operandi-huge-scenes"));
    // `OPERANDI_HUGE_MATERIALS_FILE`: a model of one's own instead (a
    // tester's, which is never checked in), with its own material tags.
    let own = std::env::var_os("OPERANDI_HUGE_MATERIALS_FILE").map(PathBuf::from);
    let path = match &own {
        Some(path) => path.clone(),
        None => huge_scene_shapes::write_tagged(&dir, run.scale).expect("writing the tagged scene"),
    };
    drop(std::mem::replace(a, Operandi::empty()));
    *a = fresh_app(&run.card);
    run.frame(a, vec![]);
    a.import_interchange(path);
    let tags: Vec<String> = match &own {
        Some(_) => {
            let scene = &a.editor.scene;
            let all: std::collections::BTreeSet<String> = scene
                .items
                .iter()
                .flat_map(|i| i.mesh.face_summary().materials.clone())
                .filter(|tag| !operandi_core::material::is_default_name(tag))
                .collect();
            all.into_iter().collect()
        }
        None => (0..huge_scene_shapes::TAGS)
            .map(huge_scene_shapes::tag)
            .collect(),
    };
    assert!(!tags.is_empty(), "the scene has no material tags");
    // Every tag (a model of one's own has as many as it has), for the
    // edit that changes all of them; the first few for the others.
    let every = tags.clone();
    let tags: Vec<String> = tags.into_iter().take(huge_scene_shapes::TAGS).collect();
    let (lo, hi) = match &own {
        Some(_) => item_bounds(a).values().flatten().fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(lo, hi), corner| (lo.min(*corner), hi.max(*corner)),
        ),
        None => huge_scene_shapes::bounds(run.shape, run.scale),
    };
    a.fit_view_to(lo, hi);
    run.until_filled(a, false);
    run.measure(a, "materials_create", |run, a| {
        for tag in &tags {
            // (Written into the tree directly: the groups are the set-up,
            // the frames that show them the cost.)
            let grey = operandi_core::Material::default();
            let tree = &mut a.editor.scene.shader_tree;
            tree.ensure_material(tag, &grey).unwrap();
        }
        (shown(run, a), 0)
    });
    if std::env::var_os("OPERANDI_HUGE_SLIDER_DRAG").is_some() {
        slider_drag::run(run, a);
        return;
    }
    let recolour = |a: &mut Operandi, id: u64, colour: [f64; 3]| {
        let mut node = a.editor.scene.shader_tree.get(id).unwrap().clone();
        if let NodeKind::Material(m) = &mut node.kind {
            m.diffuse_color = colour;
        }
        a.run(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing: false,
        }));
    };
    run.measure(a, "material_edit", |run, a| {
        let tree = &a.editor.scene.shader_tree;
        let id = tree.material_for_tag(&tags[0]).unwrap();
        recolour(a, id, [0.8, 0.1, 0.1]);
        (shown(run, a), 0)
    });
    // Once more: the first change also makes the scene's first material
    // program (a shader compile); this is what every later click costs.
    run.measure(a, "material_edit_again", |run, a| {
        let tree = &a.editor.scene.shader_tree;
        let id = tree.material_for_tag(&tags[0]).unwrap();
        recolour(a, id, [0.1, 0.2, 0.8]);
        (shown(run, a), 0)
    });
    run.measure(a, "base_material_edit", |run, a| {
        let id = a
            .editor
            .scene
            .shader_tree
            .material_for_tag("Default")
            .unwrap();
        recolour(a, id, [0.1, 0.6, 0.2]);
        (shown(run, a), 0)
    });
    // Every material at once, as one change (written into the tree
    // directly): what an edit of a material most parts show costs, such
    // as the Base Material of a model imported without materials. Every
    // part is built again.
    run.measure(a, "all_materials_edit", |run, a| {
        for tag in &every {
            let tree = &mut a.editor.scene.shader_tree;
            let Some(id) = tree.material_for_tag(tag) else {
                continue;
            };
            let mut node = tree.get(id).unwrap().clone();
            if let NodeKind::Material(m) = &mut node.kind {
                m.diffuse_color = [0.7, 0.5, 0.1];
            }
            tree.replace(node).unwrap();
        }
        (shown(run, a), 0)
    });
    // A quarter turn once the edits are shown: the edited scene must draw
    // as fast as before them (its rebuilt parts in the same form).
    run.measure(a, "material_orbit", |run, a| {
        let frames = run.frames(a, ORBIT_FRAMES / 4, |a, _| {
            a.camera.yaw += std::f64::consts::TAU / ORBIT_FRAMES as f64;
            Vec::new()
        });
        (frames, 0)
    });
}

/// Frames, a look apart, until the picture is whole after a material
/// edit: no item waits its turn and none is being built behind the
/// frames (a big part showing an edited material is).
fn shown(run: &Run, a: &mut Operandi) -> Vec<f64> {
    let t = Instant::now();
    let mut frames = vec![run.frame(a, vec![])];
    while (a.gpu_memory.fill.waiting > 0 || a.resident_cache.building_behind())
        && t.elapsed().as_secs_f64() < ACTION_MOST_SECS
    {
        // (As the app: at once while a material edit's parts wait their
        // frame, a look later while something is built behind them.)
        if !a.resident_cache.relooks_left() {
            std::thread::sleep(FILL_LOOK);
        }
        frames.push(run.frame(a, vec![]));
    }
    // Parts still in their old colours now would be built by whatever
    // frames come next, and charged to the next action.
    let left: Vec<usize> = a
        .editor
        .scene
        .items
        .iter()
        .filter(|i| a.resident_cache.looks_changed(i))
        .map(|i| i.mesh.polygon_count())
        .collect();
    if !left.is_empty() {
        println!(
            "HUGE-NOTE parts left in old colours: {} ({} polygons, biggest {}); building behind: {}, waiting: {}",
            left.len(),
            left.iter().sum::<usize>(),
            left.iter().max().copied().unwrap_or(0),
            a.resident_cache.building_behind(),
            a.gpu_memory.fill.waiting,
        );
    }
    frames
}

/// Scene b again, this time orbiting with the pointer held through the
/// whole fill: the longest frame is what a user feels while it loads.
fn fill_while_orbiting(run: &mut Run, a: &mut Operandi, path: &std::path::Path) {
    run.measure(a, "import_again", |_, a| {
        a.import_interchange(path.to_path_buf());
        (Vec::new(), 0)
    });
    let (lo, hi) = huge_scene_shapes::bounds(run.shape, run.scale);
    a.fit_view_to(lo, hi);
    let mut in_view = None;
    run.measure(a, "fill_orbiting", |run, a| {
        let (frames, seen) = run.until_filled(a, true);
        in_view = seen;
        (frames, 0)
    });
    if let Some(seconds) = in_view {
        let m = Measured {
            seconds,
            ..Default::default()
        };
        run.report("fill_orbiting_in_view", m);
    }
}

/// How long the app waits between frames while items are still to build
/// (F, 2026-12-06): frames back to back would take a core from the
/// background build.
const FILL_LOOK: std::time::Duration = std::time::Duration::from_millis(33);

/// An empty app drawing on `card` as the app runs: its memory watch, a
/// perspective view.
fn fresh_app(card: &egui_wgpu::RenderState) -> Operandi {
    let mut a = Operandi::empty();
    // The memory watch as the app runs it (see perf_big_scenes_tests.rs).
    a.gpu_memory.with_the_apps_waits();
    // Builds spread over frames, each frame building for at most this long,
    // as in the app (gpu_memory.rs `Fill`); tests otherwise build
    // everything inside one frame.
    a.gpu_memory.fill.time = Some(crate::gpu_memory::FILL_TIME);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(card.clone()));
    a.camera.view = crate::camera::View::Perspective;
    a
}

/// How far the zoomed-in view reaches each side of the field's centre:
/// two parts' spacing (huge_scene_shapes.rs SPACING, 2.5), so about 16 of
/// scene b's 2,000 parts are in view.
const ZOOM_HALF: f64 = 5.0;

/// Scene b once more, in a fresh app, seen from straight above and close
/// up: a few parts in view and nearly all off screen, as a user working
/// on one corner of a big scene. Building what's on screen first
/// (graphics, #639) shows here and nowhere else: every other picture
/// frames the whole scene.
fn fill_zoomed_in(run: &mut Run, a: &mut Operandi, path: &std::path::Path) {
    // Let go of the old scene and its card buffers first.
    drop(std::mem::replace(a, Operandi::empty()));
    *a = fresh_app(&run.card);
    run.frame(a, vec![]);
    run.measure(a, "import_zoomed", |_, a| {
        a.import_interchange(path.to_path_buf());
        (Vec::new(), 0)
    });
    a.camera.yaw = 0.;
    a.camera.pitch = crate::camera::ORBIT_PITCH;
    let (lo, hi) = huge_scene_shapes::bounds(run.shape, run.scale);
    let centre = (lo + hi) * 0.5;
    let half = glam::DVec3::new(ZOOM_HALF, (hi.y - lo.y) * 0.5, ZOOM_HALF);
    a.fit_view_to(centre - half, centre + half);
    let mut in_view = None;
    run.measure(a, "first_picture_zoomed", |run, a| {
        let (frames, seen) = run.until_filled(a, false);
        in_view = seen;
        (frames, 0)
    });
    if let Some(seconds) = in_view {
        let m = Measured {
            seconds,
            ..Default::default()
        };
        run.report("picture_in_view_zoomed", m);
    }
}

/// One line of the limits file: `<machine> <scene> <action> <metric> <limit>`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Limit {
    pub machine: String,
    pub scene: String,
    pub action: String,
    pub metric: String,
    pub most: f64,
}

/// The limits in `text`; `#` starts a comment.
pub(crate) fn parse_limits(text: &str) -> Vec<Limit> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let [machine, scene, action, metric, most] = f[..] else {
                panic!("huge_scene_limits.txt: a line needs five fields: {l:?}");
            };
            Some(Limit {
                machine: machine.into(),
                scene: scene.into(),
                action: action.into(),
                metric: metric.into(),
                most: most.parse().ok()?,
            })
        })
        .collect()
}

/// The limits this run breaks, one sentence each, naming the action.
fn broken(
    limits: &[Limit],
    machine: &str,
    scene: &str,
    results: &[(String, Measured)],
) -> Vec<String> {
    let mut out = Vec::new();
    for l in limits
        .iter()
        .filter(|l| l.machine == machine && l.scene == scene)
    {
        let Some((_, m)) = results.iter().find(|(a, _)| *a == l.action) else {
            out.push(format!("{}: the action didn't run", l.action));
            continue;
        };
        if let Some(&v) = m.metrics().get(l.metric.as_str())
            && v > l.most
        {
            out.push(format!(
                "{} {}: {v:.2} is over the limit {:.2}",
                l.action, l.metric, l.most
            ));
        }
    }
    out
}

#[test]
#[ignore = "opt-in huge-scene test (OPERANDI_HUGE_SCENE=a|b|c), run nightly by scripts/huge-scene-test.sh"]
fn huge_scene_actions() {
    if std::env::var("OPERANDI_HUGE_SCENE").as_deref() == Ok("instancers") {
        instancers::run();
        return;
    }
    if std::env::var("OPERANDI_HUGE_SCENE").as_deref() == Ok("uv") {
        uv_drag::run();
        return;
    }
    let Some(shape) = std::env::var("OPERANDI_HUGE_SCENE")
        .ok()
        .and_then(|s| Shape::from_label(&s))
    else {
        println!("OPERANDI_HUGE_SCENE not set (a, b or c)");
        return;
    };
    let scale: f64 = std::env::var("OPERANDI_HUGE_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.);
    let dir = std::env::var_os("OPERANDI_HUGE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("operandi-huge-scenes"));
    let t = Instant::now();
    let path = shape.write(&dir, scale).expect("writing the test scene");
    println!(
        "HUGE {} generated seconds={:.1} triangles={} file={}",
        shape.label(),
        t.elapsed().as_secs_f64(),
        huge_scene_shapes::triangles(shape, scale),
        path.display()
    );
    let started = Instant::now();
    let scratch = dir.join(format!("scratch-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();

    // OPERANDI_HUGE_FULL_FILL: meshes hand their pixels everything,
    // as before the lean outputs (gpu.rs `fill_entry`), for a before.
    crate::gpu::FULL_FILL_TRIAL.set(std::env::var_os("OPERANDI_HUGE_FULL_FILL").is_some());
    // OPERANDI_HUGE_FULL_CORNERS: plain meshes keep full corners, as a
    // mesh with UVs has them, to time the full fill on these scenes.
    crate::graphics::fill_slim::set_full_only(
        std::env::var_os("OPERANDI_HUGE_FULL_CORNERS").is_some(),
    );
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    println!(
        "HUGE {} machine os={} cpus={} ram_mb={:.0} memory_figure={} {}",
        shape.label(),
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
        crate::free_memory::total_bytes() as f64 / MB,
        process_memory::NOW_NAME,
        process_memory::card_description(&state.adapter.get_info())
    );
    let ctx = Context::default();
    theme::install(&ctx);
    let mut run = Run {
        ctx,
        device: state.device.clone(),
        card: state.clone(),
        watch: PeakWatch::start(),
        scene: shape.label(),
        shape,
        scale,
        results: Vec::new(),
        packer_steps_secs: 0.,
    };
    let mut a = fresh_app(&state);
    run.frame(&mut a, vec![]);
    crate::graphics::memory_readout::note_start();

    // `OPERANDI_HUGE_ONLY=materials`: only the material edits, for a quick
    // look while working on them (the limits want every action).
    if std::env::var("OPERANDI_HUGE_ONLY").is_ok_and(|only| only == "materials") {
        material_edits(&mut run, &mut a);
        return;
    }
    run_actions(&mut run, &mut a, &path, &scratch);
    run.measure(&mut a, "close", |_, a| {
        // Closing the scene: everything it held is let go.
        drop(std::mem::replace(a, Operandi::empty()));
        (Vec::new(), 0)
    });
    let _ = std::fs::remove_dir_all(&scratch);
    // The whole run after the scene was generated, and the most memory
    // the process held at any time (the system's own count). The idle
    // packer's own steps are extra looks, not part of the user's run.
    let whole = Measured {
        seconds: started.elapsed().as_secs_f64() - run.packer_steps_secs,
        peak_mb: process_memory::read().peak as f64 / MB,
        ..Default::default()
    };
    run.report("whole_run", whole);

    let Ok(machine) = std::env::var("OPERANDI_HUGE_MACHINE") else {
        println!("OPERANDI_HUGE_MACHINE not set: limits not checked");
        return;
    };
    if scale != 1. {
        println!("scale {scale}: limits are for full-size scenes, not checked");
        return;
    }
    let over = broken(&parse_limits(LIMITS), &machine, shape.label(), &run.results);
    assert!(
        over.is_empty(),
        "huge scene {} on {machine} broke its limits:\n{}",
        shape.label(),
        over.join("\n")
    );
}

#[test]
fn the_limits_file_reads_and_names_real_actions() {
    const ACTIONS: [&str; 30] = [
        "import",
        "polygon_mode",
        "first_edit",
        "first_picture",
        "picture_in_view",
        "import_zoomed",
        "first_picture_zoomed",
        "picture_in_view_zoomed",
        "import_again",
        "fill_orbiting",
        "fill_orbiting_in_view",
        "orbit",
        "select_polygon",
        "select_all",
        "hide",
        "unhide",
        "move_point",
        "drop",
        "undo",
        "redo",
        "journal_write",
        "save",
        "close",
        "whole_run",
        // Scene b's material steps (`material_edits`).
        "materials_create",
        "material_edit",
        "material_edit_again",
        "base_material_edit",
        "all_materials_edit",
        "material_orbit",
    ];
    let metrics = Measured::default().metrics();
    for l in parse_limits(LIMITS) {
        let actions: &[&str] = if l.scene == uv_drag::LABEL {
            &["idle", "first_move", "move"]
        } else if l.scene == instancers::LABEL {
            instancers::ACTIONS
        } else {
            assert!(Shape::from_label(&l.scene).is_some(), "{l:?}");
            &ACTIONS
        };
        assert!(actions.contains(&l.action.as_str()), "{l:?}");
        assert!(
            metrics.contains_key(l.metric.as_str()) || l.metric == "card_mb" || l.metric == "draws",
            "{l:?}"
        );
        assert!(l.most > 0., "{l:?}");
    }
}

#[test]
fn a_number_over_its_limit_names_the_action() {
    let limits =
        parse_limits("windows-box a_one_mesh hide seconds 2.5\nmac a_one_mesh hide seconds 1\n");
    let slow = Measured {
        seconds: 3.,
        ..Default::default()
    };
    let results = vec![("hide".to_string(), slow)];
    let over = broken(&limits, "windows-box", "a_one_mesh", &results);
    assert_eq!(over.len(), 1);
    assert!(over[0].starts_with("hide seconds: 3.00"), "{over:?}");
    assert!(broken(&limits, "windows-box", "b_many_parts", &results).is_empty());
    let missing = broken(&limits, "windows-box", "a_one_mesh", &[]);
    assert_eq!(missing, vec!["hide: the action didn't run".to_string()]);
}
