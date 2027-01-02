//! Edge panel (Milestone 2): click-to-add tools Add Loop and Add Point.
//!
//! Both tools are activated from the Edges panel and then
//! act on the edge under the pointer: a click on a highlighted edge adds a
//! loop (or a point) where the pointer meets the edge; holding Ctrl places it
//! at the middle ("Split at the Middle"). After the first loop, plain
//! presses reposition it and Shift-presses start a new loop.
//! The same geometry is callable with `edge.addLoop` / `edge.addPoint`, which
//! act on the selected edges at `position:<0–1 or %>` (default 0.5).
//! Holding the button after the click slides the new loop/point along the
//! edge with a live percent; releasing keeps it (Jason-specified, 2026-11-02:
//! the reference's pointer behaviour wasn't measured). One undo step.
//! Tool audit Tier 1 adds the placement options (Split at the Middle, Both
//! Sides, Absolute Distance, Preserve Curvature, Show Position/Distance) as
//! Tool Properties while a tool is armed. Add Loop's Split, Cap Sections
//! and Gap reuse Loop Slice's engine (AL-Q02); its Keep Quads is a
//! measured no-op (AL-Q01).
//! The tab is drawn from its form, `assets/forms/toolbox.edge.json`
//! (layouts stage 3 batch 4); its Add Loop / Add Point rows run the
//! `Add Loop` / `Add Point` commands.
use crate::form::Unit;
use crate::tool_form::{self as tf, ToolFields, ToolForm};
use crate::*;
use operandi_core::{Checkpoint, EdgeInsertOptions, at_edge_end};
use std::sync::{Arc, Weak};

pub(crate) struct ActiveAddLoop {
    edge: (u32, u32),
    cut: LiveCut,
}
/// What the live loop has done to the scene.
enum LiveCut {
    /// Made, as this undo step.
    Made(Weak<Checkpoint>),
    /// None yet: its place is an end of the edge (ALL-02). The scene it
    /// would be cut in.
    AtEnd(Box<Scene>),
}

/// Tool properties of Add Loop or Add Point. `position` is the percent of
/// the last placement (AL-06: a click replaces it) and the default for
/// `edge.addLoop` / `edge.addPoint`.
/// The armed Add Loop / Add Point's Tool Properties.
pub(crate) struct EdgeInsertFields;

impl ToolFields for EdgeInsertFields {
    const HAUL_PANEL: Option<crate::haul_view::Panel> = Some(crate::haul_view::Panel::EdgeInsert);
    type P = InsertSettings;
    fn params(app: &Operandi) -> Option<InsertSettings> {
        app.edge_click.map(|t| app.insert_settings(t).clone())
    }
    fn form(app: &Operandi, s: &InsertSettings) -> ToolForm<InsertSettings> {
        type P = InsertSettings;
        let mut f = ToolForm::new();
        let Some(tool) = app.edge_click else {
            return f;
        };
        let is_loop = tool == EdgeClick::AddLoop;
        let o = &s.options;
        f.title(tool.label())
            .field(
                tf::percent(
                    "insert_position",
                    "Position",
                    " %",
                    |p: &P| p.position / 100.,
                    move |p, v| {
                        p.position = typed_position(tool, v);
                        Ok(())
                    },
                )
                .enabled_if(
                    !o.absolute && !s.middle,
                    if o.absolute {
                        "Absolute Distance is on: use Distance 1"
                    } else {
                        "Split at the Middle is on"
                    },
                ),
            )
            .field(
                tf::check(
                    "insert_middle",
                    "Split at the Middle",
                    |p: &P| p.middle,
                    |p, on| p.middle = on,
                )
                .tip("Every click lands at the middle of the edge (same as holding Ctrl)"),
            );
        if is_loop {
            f.field(
                tf::check(
                    "insert_both",
                    "Both Sides",
                    |p: &P| p.options.both_sides,
                    |p, on| p.options.both_sides = on,
                )
                .tip("Add two loops at once, mirrored about the middle (one undo step)"),
            );
        }
        let distance = |key: &str, label: &str, get: fn(&P) -> f64, set: fn(&mut P, f64)| {
            tf::number(key, label, Unit::Distance, get, move |p, v| {
                set(p, v.max(0.));
                Ok(())
            })
        };
        f.separator()
            .field(
                tf::check(
                    "insert_absolute",
                    "Absolute Distance",
                    |p: &P| p.options.absolute,
                    |p, on| p.options.absolute = on,
                )
                .tip("Place it a fixed distance from an edge end instead of at a percent; dragging sets Distance 1"),
            )
            .field(
                tf::check(
                    "insert_from_end",
                    "Offset from End",
                    |p: &P| p.options.from_end,
                    |p, on| p.options.from_end = on,
                )
                .tip("Measure Distance 1 from the edge's far end")
                .enabled_if(o.absolute, "Turn on Absolute Distance first"),
            )
            .field(
                distance(
                    "insert_distance1",
                    "Distance 1",
                    |p| p.options.distance1,
                    |p, v| p.options.distance1 = v,
                )
                .enabled_if(o.absolute, "Turn on Absolute Distance first"),
            )
            .field(
                distance(
                    "insert_distance2",
                    "Distance 2",
                    |p| p.options.distance2,
                    |p, v| p.options.distance2 = v,
                )
                .enabled_if(
                    o.absolute && o.both_sides && is_loop,
                    "Used by Add Loop with Absolute Distance and Both Sides on",
                ),
            )
            .separator()
            .field(
                tf::check(
                    "insert_curvature",
                    "Preserve Curvature",
                    |p: &P| p.options.preserve_curvature,
                    |p, on| p.options.preserve_curvature = on,
                )
                .tip("New points follow the surface's curve instead of the straight edge"),
            )
            .field(
                tf::percent(
                    "insert_tension",
                    "Tension",
                    " %",
                    |p: &P| p.options.tension,
                    |p, v| {
                        p.options.tension = if v.is_finite() {
                            (v / 100.).clamp(0., 10.)
                        } else {
                            1.
                        };
                        Ok(())
                    },
                )
                .enabled_if(o.preserve_curvature, "Turn on Preserve Curvature first"),
            )
            .separator()
            .field(
                tf::check(
                    "insert_show_position",
                    "Show Position",
                    |p: &P| p.show_position,
                    |p, on| p.show_position = on,
                )
                .tip("Show the percent beside the pointer while placing"),
            )
            .field(
                tf::check(
                    "insert_show_distance",
                    "Show Distance",
                    |p: &P| p.show_distance,
                    |p, on| p.show_distance = on,
                )
                .tip("Show the distance from the edge's start point while placing"),
            );
        if is_loop {
            add_loop_split_fields(&mut f, o);
            f.note("Click an edge to start. Click or drag to move the loop. Shift-click adds another. Ctrl: middle.");
        } else {
            f.note("Click an edge to add; hold and drag to slide it. Ctrl: middle.");
        }
        f
    }
    fn publish(app: &mut Operandi, s: InsertSettings) -> Result<()> {
        let tool = app.edge_click.ok_or("The tool isn't active")?;
        if tool == EdgeClick::AddLoop && !s.places_like(&app.add_loop_settings) {
            return app.remake_add_loop(s);
        }
        *app.insert_settings_mut(tool) = s;
        Ok(())
    }
}

/// A typed Position. Add Loop takes any number: outside 0 to 100 the loop
/// lies outside the mesh (ALL-01, #3077). Add Point stays on the edge.
fn typed_position(tool: EdgeClick, percent: f64) -> f64 {
    match tool {
        _ if !percent.is_finite() => 50.,
        EdgeClick::AddLoop => percent,
        EdgeClick::AddPoint => percent.clamp(1., 99.),
    }
}

/// Add Loop's Keep Quads, Split, Cap Sections and Gap: Split, Cap Sections
/// and Gap are Loop Slice's, made by its engine (AL-Q02); Keep Quads
/// changes nothing on Add Loop (AL-Q01). Cap
/// Sections and Gap are greyed in place without Split (UIC-92).
fn add_loop_split_fields(f: &mut ToolForm<InsertSettings>, o: &EdgeInsertOptions) {
    const USED_WITH_SPLIT: &str = "Used with Split on";
    f.separator()
        .field(
            tf::check(
                "insert_keep_quads",
                "Keep Quads",
                |p: &InsertSettings| p.options.keep_quads,
                |p, on| p.options.keep_quads = on,
            )
            .tip("Keeps quads where a cut turns a corner; Add Loop's loops run straight, so nothing changes"),
        )
        .field(
            tf::check(
                "insert_split",
                "Split",
                |p: &InsertSettings| p.options.split,
                |p, on| p.options.split = on,
            )
            .tip("The mesh comes apart along the new loop"),
        )
        .field(
            tf::check(
                "insert_cap_sections",
                "Cap Sections",
                |p: &InsertSettings| p.options.cap_sections,
                |p, on| p.options.cap_sections = on,
            )
            .tip("Close each side of a loop that runs all the way round with one polygon")
            .enabled_if(o.split, USED_WITH_SPLIT),
        )
        .field(
            tf::number(
                "insert_gap",
                "Gap",
                Unit::Distance,
                |p: &InsertSettings| p.options.gap,
                |p, v| {
                    if !v.is_finite() || v < 0. {
                        return Err("Gap must be zero or more".into());
                    }
                    p.options.gap = v;
                    Ok(())
                },
            )
            .tip("Open a gap this wide along the loop, centred on it")
            .enabled_if(o.split, USED_WITH_SPLIT),
        );
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct InsertSettings {
    pub(crate) position: f64,
    pub(crate) middle: bool,
    pub(crate) show_position: bool,
    pub(crate) show_distance: bool,
    pub(crate) options: EdgeInsertOptions,
}
impl Default for InsertSettings {
    fn default() -> Self {
        Self {
            position: 50.,
            middle: false,
            show_position: true,
            show_distance: false,
            options: EdgeInsertOptions::default(),
        }
    }
}
impl InsertSettings {
    /// Whether `other` makes the same cut: they differ at most in what the
    /// readout shows.
    fn places_like(&self, other: &Self) -> bool {
        self.position == other.position
            && self.middle == other.middle
            && self.options == other.options
    }

    /// Options for one placement: the middle (Ctrl or the checkbox) wins over
    /// Absolute Distance; Both Sides applies to Add Loop only.
    fn options_for(&self, tool: EdgeClick, middle: bool) -> EdgeInsertOptions {
        EdgeInsertOptions {
            absolute: self.options.absolute && !middle,
            both_sides: self.options.both_sides && tool == EdgeClick::AddLoop,
            ..self.options.clone()
        }
    }
}

/// The armed click tool of the Edge panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgeClick {
    AddLoop,
    AddPoint,
}
impl EdgeClick {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AddLoop => "Add Loop",
            Self::AddPoint => "Add Point",
        }
    }
    fn command(self, a: u32, b: u32, t: f64, options: EdgeInsertOptions) -> Command {
        match self {
            Self::AddLoop => Command::AddEdgeLoopWith { a, b, t, options },
            Self::AddPoint => Command::AddEdgePointWith { a, b, t, options },
        }
    }
}

fn parse_split(words: &[String]) -> std::result::Result<operandi_core::EdgeSplitOptions, String> {
    use operandi_core::command_args;
    let args = command_args::bind(EdgeCommand::Split.verb(), words, &["caps", "gap"])?;
    let caps = args[0]
        .map(|v| command_args::boolean("caps", v))
        .transpose()?;
    let gap = args[1]
        .map(|v| numeric::parse_quantity(v, numeric::Quantity::Distance))
        .transpose()?;
    Ok(operandi_core::EdgeSplitOptions {
        caps: caps.unwrap_or(false),
        gap: gap.unwrap_or(0.),
    })
}

/// Input-map action of an Edge command row (distinct from Polygon actions
/// that share a label, such as Remove and Collapse).
pub(crate) fn edge_action(command: EdgeCommand) -> &'static str {
    match command {
        EdgeCommand::Subdivide => "Edge Subdivide",
        EdgeCommand::Collapse => "Edge Collapse",
        EdgeCommand::Remove => "Edge Remove",
        EdgeCommand::Spin => "Edge Spin",
        EdgeCommand::Split => "Edge Split",
        other => other.label(),
    }
}

/// What `tool.attr edge.bevel|edge.chamfer <attr> ?` answers.
fn edge_bevel_attribute(p: &operandi_core::Parameters, attr: &str) -> String {
    use operandi_core::EdgeEnd;
    let o = &p.edge_bevel;
    match attr {
        "mode" => format!("{:?}", o.mode).to_ascii_lowercase(),
        "inset" | "offset" | "width" => format!("{} m", p.chamfer.offset),
        "mitering" | "miteringoffset" => format!("{} m", o.support),
        "level" => (p.chamfer.segments / 2).to_string(),
        "segments" => p.chamfer.segments.to_string(),
        "shape" => format!("{:?}", o.shape).to_ascii_lowercase(),
        "depth" => format!("{} %", p.chamfer.depth),
        "parallel" => (o.parallel as u8).to_string(),
        "boundextend" | "boundaryextend" => (o.boundary_extend as u8).to_string(),
        "miteringstyle" | "cornerpattern" => match o.corner {
            operandi_core::CornerPattern::NoMitering => "neutral".into(),
            operandi_core::CornerPattern::Balanced => "default".into(),
            c => format!("{c:?}").to_ascii_lowercase(),
        },
        "stopatedge" => (o.stop_at_edge as u8).to_string(),
        "autoweld" => (o.auto_weld as u8).to_string(),
        "cleanshading" => (o.clean_shading as u8).to_string(),
        "evenwidth" => (o.even_width as u8).to_string(),
        "edgeend" => match o.edge_end {
            EdgeEnd::Profile => "profile".into(),
            EdgeEnd::TriangleFan => "triangleFan".into(),
        },
        "usemat" => (o.use_material as u8).to_string(),
        "matname" => o.material.clone(),
        "profile" => o.profile.shape.as_ref().map_or("none".into(), |p| p.key()),
        "reversedirection" => (o.profile.reverse_direction as u8).to_string(),
        "reversedepth" => (o.profile.reverse_inset as u8).to_string(),
        _ => "Unknown attribute; use help tool.attr".into(),
    }
}

impl Operandi {
    /// `tool.attr edge.bevel|edge.chamfer <attribute> <value|?>`: the same
    /// properties as the panel, on the active Edge Bevel / Edge Chamfer.
    pub(crate) fn edge_bevel_property(&mut self, bevel: bool, attr: &str, value: &str) {
        use operandi_core::{EdgeBevelMode, EdgeBevelShape, EdgeEnd};
        let tool = if bevel {
            Tool::EdgeBevel
        } else {
            Tool::EdgeChamfer
        };
        let Some(live) = self.editor.session.live.as_ref().filter(|l| l.tool == tool) else {
            self.status = format!("Activate {} first", tool.label());
            return;
        };
        let mut p = live.params.clone();
        let o = &mut p.edge_bevel;
        if value == "?" {
            self.status = edge_bevel_attribute(&p, attr);
            return;
        }
        let flag = || match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "on" => Ok(true),
            "0" | "false" | "off" => Ok(false),
            _ => Err("Use true/on/1 or false/off/0".to_string()),
        };
        let parsed: Result<()> = (|| {
            match attr {
                "mode" => {
                    o.mode = match value.to_ascii_lowercase().as_str() {
                        "inset" => EdgeBevelMode::Inset,
                        "width" => EdgeBevelMode::Width,
                        _ => return Err("Mode: inset or width".into()),
                    }
                }
                "inset" | "offset" | "width" => {
                    p.chamfer.offset = numeric::parse_quantity(value, numeric::Quantity::Distance)?
                }
                // Mitering: the added edge on each side (Edge Bevel's second
                // handle, 2026-11-23; Edge Chamfer's ECO-03).
                "mitering" | "miteringoffset" => {
                    let d = numeric::parse_quantity(value, numeric::Quantity::Distance)?;
                    if d.is_nan() || d < 0. {
                        return Err("Mitering is a distance of 0 or more".into());
                    }
                    o.support = d;
                }
                // Round Level, replaced by Segments (2026-11-25), still read
                // from older scripts: level L is 2·L segments.
                "level" if bevel => {
                    let level = numeric::parse_quantity(value, numeric::Quantity::Scalar)?;
                    if level.fract() != 0. || !(0. ..=32.).contains(&level) {
                        return Err("Round Level is a whole number 0–32".into());
                    }
                    p.chamfer.segments = (2 * level as u32).max(1);
                }
                // Segments as the panel shows them: the rows across the
                // strip, 1 being flat (the maintainer, 2026-11-26).
                "segments" => {
                    let n = numeric::parse_quantity(value, numeric::Quantity::Scalar)?;
                    if n.fract() != 0. || !(1. ..=64.).contains(&n) {
                        return Err("Segments is a whole number 1–64".into());
                    }
                    p.chamfer.segments = n as u32;
                }
                "shape" => {
                    o.shape = match value.to_ascii_lowercase().as_str() {
                        "round" => EdgeBevelShape::Round,
                        "square" => EdgeBevelShape::Square,
                        // EBC-Q12 v1 measured Sharp for Edge Chamfer too.
                        "sharp" => EdgeBevelShape::Sharp,
                        _ => return Err("Shape: round, square or sharp".into()),
                    }
                }
                // Script units: 0–1, or a value with % (map percent).
                "depth" => p.chamfer.depth = operandi_core::command_names::script_percent(value)?,
                "parallel" if !bevel => o.parallel = flag()?,
                "evenwidth" if bevel => o.even_width = flag()?,
                "cleanshading" if bevel => o.clean_shading = flag()?,
                "boundextend" | "boundaryextend" => o.boundary_extend = flag()?,
                // Loop Slide was removed (Jason, 2026-12-03): old scripts
                // that set it still run, and the bevel keeps its width.
                "loopslide" if bevel => _ = flag()?,
                // Mitering Style (Corner Pattern until 2026-11-25; the old
                // attribute and value names still work).
                "miteringstyle" | "cornerpattern" if bevel => {
                    o.corner = match value.to_ascii_lowercase().as_str() {
                        // Default was Balanced, and before that None.
                        "default" | "balanced" | "none" => operandi_core::CornerPattern::Balanced,
                        "uniform" => operandi_core::CornerPattern::Uniform,
                        "pinch" => operandi_core::CornerPattern::Pinch,
                        // Left out until they're finished (2026-11-26).
                        "patch" | "radial" => {
                            return Err(format!(
                                "Mitering Style {value} isn't available yet: default, neutral, uniform or pinch"
                            ));
                        }
                        // Neutral was No Mitering.
                        "neutral" | "nomitering" | "no-mitering" | "no_mitering" => {
                            operandi_core::CornerPattern::NoMitering
                        }
                        _ => {
                            return Err("Mitering Style: default, neutral, uniform or pinch".into());
                        }
                    }
                }
                "stopatedge" if !bevel => o.stop_at_edge = flag()?,
                "autoweld" => o.auto_weld = flag()?,
                "edgeend" if !bevel => {
                    o.edge_end = match value.to_ascii_lowercase().as_str() {
                        "profile" => EdgeEnd::Profile,
                        "trianglefan" => EdgeEnd::TriangleFan,
                        _ => return Err("Edge End: profile or triangleFan".into()),
                    }
                }
                "usemat" => o.use_material = flag()?,
                "matname" => o.material = value.to_string(),
                // PR-14: a built-in by its slug, a user profile as
                // user:<file name>, or none.
                "profile" => {
                    o.profile.shape = if value.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(
                            crate::profile_library::profiles_1d(&self.profile_library.user)
                                .into_iter()
                                .find(|p| p.key().eq_ignore_ascii_case(value))
                                .ok_or_else(|| format!("No 1D profile named {value}"))?,
                        )
                    }
                }
                "reversedirection" => o.profile.reverse_direction = flag()?,
                "reversedepth" => o.profile.reverse_inset = flag()?,
                _ => return Err("Unknown attribute; use help tool.attr".into()),
            }
            Ok(())
        })();
        if let Err(e) = parsed {
            self.status = e;
            return;
        }
        let (offset, segments, depth) = (p.chamfer.offset, p.chamfer.segments, p.chamfer.depth);
        let mitering = p.edge_bevel.support;
        if self.run_ok(Command::Preview(p)) {
            self.sync_numeric_value("chamfer_offset", offset, " m");
            self.sync_numeric_value("chamfer_depth", depth, "");
            self.sync_numeric_value("ebc_mitering", mitering, " m");
            self.sync_numeric_value("chamfer_segments", segments as f64, "");
        }
    }

    /// Run an Edge command row (panel, shortcut and `edge.<verb>`).
    pub(crate) fn run_edge_command(&mut self, command: EdgeCommand) {
        // Split… asks for Cap Sections and Gap first (MTS-04, UIC-80).
        if command == EdgeCommand::Split {
            return self.open_cut_dialog(cut_dialogs::CutKind::EdgeSplit);
        }
        let succeeded = self.run_ok(Command::EdgeCommand(command));
        if succeeded {
            self.status = format!("{} done", command.label());
        }
    }

    /// `edge.split [caps:<bool>] [gap:<distance>]` (MTS-04), by name or
    /// position; `words` are the ones after the name.
    pub(crate) fn edge_split_words(&mut self, words: &[String]) {
        match parse_split(words) {
            Ok(options) => {
                if self.run_ok(Command::SplitEdges(options)) {
                    self.status = format!("{} done", EdgeCommand::Split.label());
                }
            }
            Err(why) => {
                self.last_failure = Some(why.clone());
                self.status = why;
            }
        }
    }

    /// Arm or disarm an Edge click tool (panel row and `tool.set`).
    pub(crate) fn toggle_edge_click(&mut self, tool: EdgeClick) {
        if self.edge_click == Some(tool) {
            self.edge_click = None;
            self.active_add_loop = None;
            self.status = format!("{} off", tool.label());
            return;
        }
        if self.editor.session.has_active_task() {
            self.status = format!("Drop or Cancel the active tool before {}", tool.label());
            return;
        }
        self.edge_click = Some(tool);
        self.active_add_loop = None;
        self.status = format!(
            "{}: click an edge (Ctrl: middle). Click the row again to finish.",
            tool.label()
        );
    }

    /// Nearest visible edge of the active item under `p`, with the pointer's
    /// position along it (0..1 from the first point).
    pub(crate) fn pick_edge_parameter(&self, p: Pos2, r: Rect) -> Option<(u32, u32, f64)> {
        let item = self
            .editor
            .scene
            .active()
            .filter(|i| self.editor.scene.shows_to_edit(i))?;
        let matrix = self.editor.scene.world_matrix(item.id).ok()?;
        let surface = self.pick_surface();
        // Edges pick where they show: on a smooth surface, traced in
        // pieces, each naming its cage edge.
        let mut candidates = crate::picking::PickCandidates::default();
        let reach = Rect::from_center_size(p, Vec2::splat(24.));
        self.item_pick_candidates(
            item,
            matrix,
            Mode::Edge,
            reach,
            &|_| true,
            &self.camera.projector(r),
            &mut candidates,
        );
        let mut best: Option<(f32, u32, u32, f64, [DVec3; 2])> = None;
        for (a, b, [(qa, za), (qb, zb)], [wa, wb]) in candidates.edge_spans() {
            let d = qb - qa;
            let s = ((p - qa).dot(d) / d.length_sq().max(1e-8)).clamp(0., 1.);
            let distance = input::segment_distance(p, qa, qb);
            let t = picking::span_world_parameter(&self.camera, s, za, zb);
            if distance < best.map_or(12., |b| b.0)
                && surface.visible(&self.camera, wa.lerp(wb, t), r)
            {
                best = Some((distance, a, b, t, [wa, wb]));
            }
        }
        let (_, a, b, t, piece) = best?;
        // Along the cage edge: a traced edge's pieces split it evenly.
        let path = crate::subdivision_view::edge_path(
            &self.subdivision_cache,
            item,
            matrix,
            (a.min(b), a.max(b)),
        );
        // From the low point; reported from `a`, the picked first point.
        let t = crate::subdivision_view::path_parameter(&path, piece, t);
        Some((a, b, if a <= b { t } else { 1. - t }))
    }

    /// UIC-77 starts the first loop on a picked edge. UIC-307 settles it
    /// when another edit takes over. Shift starts a fresh cut explicitly.
    pub(crate) fn edge_insert_press(
        &mut self,
        p: Pos2,
        r: Rect,
        modifiers: Modifiers,
    ) -> (bool, Option<input::GestureKind>) {
        let tool = EdgeClick::AddLoop;
        if self.edge_click == Some(tool)
            && !modifiers.shift
            && let Some(((a, b), before)) = self.current_add_loop()
        {
            let Some(ends) = self.edge_screen_ends(before, a, b, r) else {
                return (true, None);
            };
            let middle = self.add_loop_settings.middle;
            if middle || modifiers.ctrl {
                self.replace_edge_insert(tool, (a, b), 0.5, p, true);
            } else {
                self.edge_insert_slide(tool, a, b, ends, p);
            }
            let slide = (!middle).then_some(input::GestureKind::EdgeInsert { tool, a, b, ends });
            return (true, slide);
        }
        self.edge_click_at(p, r, modifiers.ctrl)
    }

    /// An Edge click starts a new cut or point on the picked edge.
    pub(crate) fn edge_click_at(
        &mut self,
        p: Pos2,
        r: Rect,
        ctrl: bool,
    ) -> (bool, Option<input::GestureKind>) {
        let Some(tool) = self.edge_click else {
            return (false, None);
        };
        match self.pick_edge_parameter(p, r) {
            Some((a, b, t)) => {
                let settings = self.insert_settings(tool).clone();
                let middle = ctrl || settings.middle;
                // Keep the new point off the edge ends.
                let t = if middle {
                    0.5
                } else {
                    position_step(t).clamp(0.01, 0.99)
                };
                let options = settings.options_for(tool, middle);
                let ends = self.edge_screen_ends(&self.editor.scene, a, b, r);
                if self.cut_insert(tool, (a, b), t, &options) {
                    let placed = self.placed_t(tool, a, b, t, &options);
                    self.insert_settings_mut(tool).position = placed * 100.;
                    let text = self.insert_readout(tool, a, b, placed);
                    self.status = format!("{}: {text}", tool.label());
                    self.edge_insert_label = Some((p, text));
                    // Split at the Middle keeps the click at the middle; a
                    // Ctrl-click may still slide (as before).
                    if settings.middle {
                        return (true, None);
                    }
                    if let Some(ends) = ends {
                        return (
                            true,
                            Some(input::GestureKind::EdgeInsert { tool, a, b, ends }),
                        );
                    }
                }
            }
            None => self.status = format!("{}: click closer to an edge", tool.label()),
        }
        (true, None)
    }

    /// Makes the cut, and remembers a loop as the live one. At an end of
    /// the edge there is no loop, but the edge stays live (ALL-02).
    fn cut_insert(
        &mut self,
        tool: EdgeClick,
        edge: (u32, u32),
        t: f64,
        options: &EdgeInsertOptions,
    ) -> bool {
        let (a, b) = edge;
        let is_loop = tool == EdgeClick::AddLoop;
        if is_loop && at_edge_end(self.placed_t(tool, a, b, t, options)) {
            let cut = LiveCut::AtEnd(Box::new(self.editor.scene.clone()));
            self.active_add_loop = Some(ActiveAddLoop { edge, cut });
            return true;
        }
        let mark = self.editor.history_mark();
        let made = self.run_ok(tool.command(a, b, t, options.clone()));
        if made && is_loop {
            let step = self.editor.history.undo.last();
            self.active_add_loop = step
                .filter(|step| step.mark > mark)
                .map(|step| ActiveAddLoop {
                    edge,
                    cut: LiveCut::Made(Arc::downgrade(step)),
                });
        }
        made
    }

    /// [`Self::cut_insert`] in place of the cut just made, which comes back
    /// when the new one is refused.
    fn recut_insert(
        &mut self,
        tool: EdgeClick,
        edge: (u32, u32),
        t: f64,
        options: &EdgeInsertOptions,
    ) -> bool {
        let at_end = matches!(
            self.active_add_loop.as_ref().map(|l| &l.cut),
            Some(LiveCut::AtEnd(_))
        );
        let made = tool == EdgeClick::AddPoint || !at_end;
        if made && !self.run_ok(Command::Undo) {
            return false;
        }
        if self.cut_insert(tool, edge, t, options) {
            return true;
        }
        if made {
            // The same undo step comes back, so a loop stays live.
            let why = self.last_failure.clone();
            let status = self.status.clone();
            let _ = self.run_ok(Command::Redo);
            (self.last_failure, self.status) = (why, status);
        }
        false
    }

    /// The live loop's edge and the scene it is cut in.
    fn current_add_loop(&self) -> Option<((u32, u32), &Scene)> {
        let active = self.active_add_loop.as_ref()?;
        if self.editor.session.has_active_task() {
            return None;
        }
        let before = match &active.cut {
            LiveCut::AtEnd(before) => {
                same_document(&self.editor.scene, before).then_some(&**before)
            }
            LiveCut::Made(checkpoint) => {
                let step = self.editor.history.undo.last()?;
                // The slide replaces exactly its own cut. A later edit, an
                // undone edit in Redo or an unrecorded scene change settles
                // the cut.
                (self.editor.history.redo.is_empty()
                    && std::ptr::eq(checkpoint.as_ptr(), Arc::as_ptr(step))
                    && same_document(&self.editor.scene, &step.after))
                .then_some(&step.before)
            }
        };
        Some((active.edge, before?))
    }

    fn edge_screen_ends(&self, scene: &Scene, a: u32, b: u32, r: Rect) -> Option<[(Pos2, f64); 2]> {
        let item = scene.active()?;
        let matrix = scene.world_matrix(item.id).ok()?;
        let point = |v: u32| -> Option<DVec3> {
            Some(matrix.transform_point3(*item.mesh.vertices.get(v as usize)?))
        };
        let project = |v: u32| -> Option<(Pos2, f64)> { self.camera.project(point(v)?, r) };
        Some([project(a)?, project(b)?])
    }

    pub(crate) fn insert_settings(&self, tool: EdgeClick) -> &InsertSettings {
        match tool {
            EdgeClick::AddLoop => &self.add_loop_settings,
            EdgeClick::AddPoint => &self.add_point_settings,
        }
    }

    pub(crate) fn insert_settings_mut(&mut self, tool: EdgeClick) -> &mut InsertSettings {
        match tool {
            EdgeClick::AddLoop => &mut self.add_loop_settings,
            EdgeClick::AddPoint => &mut self.add_point_settings,
        }
    }

    /// World length of edge `a`–`b` of the active item.
    fn edge_world_length(&self, a: u32, b: u32) -> f64 {
        let Some(item) = self.editor.scene.active() else {
            return 0.;
        };
        let Ok(matrix) = self.editor.scene.world_matrix(item.id) else {
            return 0.;
        };
        let point = |v: u32| {
            item.mesh
                .vertices
                .get(v as usize)
                .map(|&p| matrix.transform_point3(p))
        };
        match (point(a), point(b)) {
            (Some(p), Some(q)) => p.distance(q),
            _ => 0.,
        }
    }

    /// Where on the clicked edge (0..1 from `a`) the first new point went:
    /// `t`, or the Absolute Distance placement (kept on the edge where the
    /// core does: a point, and a loop with Split).
    fn placed_t(
        &self,
        tool: EdgeClick,
        a: u32,
        b: u32,
        t: f64,
        options: &EdgeInsertOptions,
    ) -> f64 {
        if !options.absolute {
            return t;
        }
        let share = options.distance1 / self.edge_world_length(a, b).max(f64::MIN_POSITIVE);
        let t = if options.from_end { 1. - share } else { share };
        if tool == EdgeClick::AddPoint || options.split {
            t.clamp(0.01, 0.99)
        } else {
            t
        }
    }

    /// Viewport readout for a placement: Show Position (percent) and/or Show
    /// Distance (metres from the edge's start point `a`).
    pub(crate) fn insert_readout(&self, tool: EdgeClick, a: u32, b: u32, t: f64) -> String {
        let settings = self.insert_settings(tool);
        let mut parts = Vec::new();
        if settings.show_position {
            // Two decimals at most in the view (ALL-03).
            let percent = format!("{:.2}", t * 100.);
            let percent = percent.trim_end_matches('0').trim_end_matches('.');
            parts.push(format!("{percent}%"));
        }
        if settings.show_distance {
            parts.push(format!("{:.3} m", t * self.edge_world_length(a, b)));
        }
        if tool == EdgeClick::AddLoop && at_edge_end(t) {
            parts.push("no loop at the end of the edge".into());
        }
        parts.join(" · ")
    }

    /// Slide the loop just added: undo it and add it again at the pointer's
    /// place along the edge, so the whole gesture stays one undo step.
    pub(crate) fn edge_insert_slide(
        &mut self,
        tool: EdgeClick,
        a: u32,
        b: u32,
        ends: [(Pos2, f64); 2],
        p: Pos2,
    ) {
        let [(qa, za), (qb, zb)] = ends;
        let d = qb - qa;
        let s = ((p - qa).dot(d) / d.length_sq().max(1e-8)).clamp(0., 1.);
        let mut t = position_step(picking::span_world_parameter(&self.camera, s, za, zb));
        if tool == EdgeClick::AddPoint {
            t = t.clamp(0.01, 0.99);
        }
        self.replace_edge_insert(tool, (a, b), t, p, false);
    }

    fn replace_edge_insert(
        &mut self,
        tool: EdgeClick,
        edge: (u32, u32),
        t: f64,
        p: Pos2,
        middle: bool,
    ) {
        if tool == EdgeClick::AddLoop {
            self.flush_camera_view();
            if self.edge_click != Some(tool)
                || self
                    .current_add_loop()
                    .is_none_or(|(active, _)| active != edge)
            {
                return;
            }
        }
        let (a, b) = edge;
        let mut settings = self.insert_settings(tool).clone();
        // With Absolute Distance the drag sets Distance 1 (from the end it
        // measures from) instead of a percent.
        if settings.options.absolute && !middle {
            let length = self.edge_world_length(a, b);
            let from_start = if settings.options.from_end { 1. - t } else { t };
            settings.options.distance1 = from_start * length;
        }
        let options = settings.options_for(tool, middle);
        let before = self.editor.scene.clone();
        if self.recut_insert(tool, edge, t, &options) {
            let placed = self.placed_t(tool, a, b, t, &options);
            settings.position = placed * 100.;
            *self.insert_settings_mut(tool) = settings;
            let text = self.insert_readout(tool, a, b, placed);
            self.status = format!("{}: {text}", tool.label());
            self.edge_insert_label = Some((p, text));
        } else if self.editor.scene != before {
            self.status = format!("{}: can't place it there", tool.label());
        }
    }

    /// A changed value in Add Loop's Tool Properties: the loop just made is
    /// made again with it, as its one undo step (UIC-78, #2666). Without a
    /// loop that is still live, the value waits for the next one. A value
    /// that can't be used leaves the loop and the settings as they were.
    fn remake_add_loop(&mut self, mut settings: InsertSettings) -> Result<()> {
        self.flush_camera_view();
        let Some((edge, _)) = self.current_add_loop() else {
            self.add_loop_settings = settings;
            return Ok(());
        };
        let (tool, (a, b)) = (EdgeClick::AddLoop, edge);
        let middle = settings.middle;
        let t = if middle {
            0.5
        } else {
            settings.position / 100.
        };
        let options = settings.options_for(tool, middle);
        if !self.recut_insert(tool, edge, t, &options) {
            return Err(self.last_failure.clone().unwrap_or(self.status.clone()));
        }
        let placed = self.placed_t(tool, a, b, t, &options);
        // A typed position keeps every decimal (ALL-03).
        if options.absolute || middle {
            settings.position = placed * 100.;
        }
        self.add_loop_settings = settings;
        let text = self.insert_readout(tool, a, b, placed);
        self.status = format!("{}: {text}", tool.label());
        Ok(())
    }

    /// `edge.addLoop` / `edge.addPoint [position:<0–1 or %>]` on the selected
    /// edges of the active mesh (Edge mode).
    pub(crate) fn edge_insert_command(&mut self, tool: EdgeClick, args: &[String]) {
        let settings = self.insert_settings(tool).clone();
        let mut percent = if settings.middle {
            50.
        } else {
            settings.position
        };
        for arg in args {
            match arg.split_once(':') {
                Some((k, v)) if k.eq_ignore_ascii_case("position") => {
                    // Script units: 0–1, or a value with % (map percent).
                    match operandi_core::command_names::script_percent(v) {
                        Ok(x) if x > 0. && x < 100. => percent = x,
                        _ => {
                            let why = "Position must be between 0 and 1 (or 0% and 100%)";
                            self.refuse_edge_insert(why);
                            return;
                        }
                    }
                }
                _ => {
                    let name = if tool == EdgeClick::AddLoop {
                        "edge.addLoop"
                    } else {
                        "edge.addPoint"
                    };
                    let usage = format!("Use {name} [position:<0–1 or %>], or {name} a: b: t:");
                    self.refuse_edge_insert(&usage);
                    return;
                }
            }
        }
        if self.editor.scene.selection.mode != Mode::Edge
            || self.editor.scene.selection.edges.is_empty()
        {
            let why = format!("Select edges in Edge mode for {}", tool.label());
            self.refuse_edge_insert(&why);
            return;
        }
        // Each selected edge that still exists gets one edit; one undo step
        // per edge keeps every result individually undoable.
        let edges = self.editor.scene.selection.edges.clone();
        let mut done = 0;
        for (a, b) in edges {
            let exists = self
                .editor
                .scene
                .active()
                .is_some_and(|i| i.mesh.edges().contains(&(a.min(b), a.max(b))));
            if !exists {
                continue;
            }
            let options = settings.options_for(tool, settings.middle);
            let succeeded = self.run_ok(tool.command(a, b, percent / 100., options));
            if !succeeded {
                return;
            }
            done += 1;
        }
        self.status = format!("{}: {done} edge(s) at {percent}%", tool.label());
    }

    /// Says why in the status bar, and to the script that ran the line.
    fn refuse_edge_insert(&mut self, why: &str) {
        self.status = why.into();
        self.last_failure = Some(why.into());
    }
}

/// Whether `edge.addLoop` / `edge.addPoint`'s words name an edge and a place
/// on it (`a:4 b:5 t:0.5`, or the three values alone) instead of acting on
/// the selected edges.
pub(crate) fn names_one_edge(args: &[String]) -> bool {
    let named = |word: &String| {
        let key = word.split_once(':').map(|(key, _)| key);
        key.is_some_and(|k| ["a", "b", "t"].iter().any(|n| n.eq_ignore_ascii_case(k)))
    };
    args.iter().any(named) || args.len() == 3 && args.iter().all(|w| !w.contains(':'))
}

/// AL-02/03, AL-PHY-01/02: the click and slide land on 0.5% steps (74.5%,
/// 43.5%, 25.5% were measured), and stop at the edge's ends (ALL-04).
/// Provisional: one measured sample at another zoom rounded to 1% instead
/// (AL-Q02).
pub(crate) fn position_step(t: f64) -> f64 {
    ((t * 200.).round() / 200.).clamp(0., 1.)
}
