//! Tool panels for Torus, Capsule, Arc and Tube (NPR). Numeric fields use
//! the shared draft text (confirmed on Enter or leaving the field); linked
//! sizes are resolved by the parameter setters in operandi-core, and every
//! field is refreshed from the accepted values so links show at once.
use crate::*;

impl Operandi {
    /// Start (or, on the same tool, drop) one of the four primitives.
    pub(crate) fn arm_shape(&mut self, kind: ShapeKind) {
        let before = self.editor.session.shape.as_ref().map(|s| s.kind());
        self.run(Command::ArmShape(kind));
        // A new Tube path has no current point yet (DPM-08).
        self.point_modes.tube_current = None;
        if self.editor.session.shape.as_ref().map(|s| s.kind()) != before {
            self.clear_fields();
        }
    }
}

use crate::form::Unit;
use crate::primitive_panel::{plain, plain_vector};
use crate::tool_form::{self as tf, Button, ToolFields, ToolForm};

type P = ShapeParameters;

/// Why Use Selected Edges is greyed.
pub(crate) const TUBE_NEEDS_EDGES: &str = "Select edges in Edge mode first, then start Tube";
/// A smooth tube needs rows between its points; one from edges has none.
const SMOOTH_SEGMENTS: u32 = 10;

/// Field keys: one prefix per tool so drafts never cross tools.
fn prefix(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Torus => "tor_",
        ShapeKind::Capsule => "cap_",
        ShapeKind::Arc => "arc_",
        ShapeKind::Tube => "tub_",
        ShapeKind::Text => "txt_",
        ShapeKind::Teapot => "tea_",
    }
}

/// Reads one shape's value (the default for other shapes).
macro_rules! get {
    ($shape:ident, |$t:ident| $e:expr) => {
        move |p: &P| match p {
            ShapeParameters::$shape($t) => $e,
            _ => Default::default(),
        }
    };
}
/// Writes one shape's value.
macro_rules! put {
    ($shape:ident, |$t:ident, $v:ident| $e:expr) => {
        move |p: &mut P, $v| {
            if let ShapeParameters::$shape($t) = p {
                $e;
            }
        }
    };
    ($shape:ident, |$t:ident, $a:ident, $v:ident| $e:expr) => {
        |p: &mut P, $a: usize, $v: f64| {
            if let ShapeParameters::$shape($t) = p {
                $e;
            }
        }
    };
}

/// A whole number of zero or more.
fn whole(
    key: &str,
    label: &str,
    get: impl Fn(&P) -> u32 + 'static,
    set: impl Fn(&mut P, u32) + 'static,
) -> tf::Field<P> {
    tf::count(
        key,
        label,
        (0., f64::from(u32::MAX)),
        "Enter a whole number",
        move |p| f64::from(get(p)),
        set,
    )
}

fn make_uvs(key: &str) -> tf::Field<P> {
    tf::check(
        key,
        "Make UVs",
        |p: &P| match p {
            ShapeParameters::Torus(t) => t.make_uvs,
            ShapeParameters::Capsule(c) => c.make_uvs,
            ShapeParameters::Tube(t) => t.make_uvs,
            ShapeParameters::Text(t) => t.make_uvs,
            ShapeParameters::Teapot(t) => t.make_uvs,
            ShapeParameters::Arc(_) => false,
        },
        |p, on| match p {
            ShapeParameters::Torus(t) => t.make_uvs = on,
            ShapeParameters::Capsule(c) => c.make_uvs = on,
            ShapeParameters::Tube(t) => t.make_uvs = on,
            ShapeParameters::Text(t) => t.make_uvs = on,
            ShapeParameters::Teapot(t) => t.make_uvs = on,
            ShapeParameters::Arc(_) => {}
        },
    )
}

/// The Torus's or Capsule's shared options (spec transform-parity-2026-12-03).
fn common(p: &P) -> crate::PrimitiveCommon {
    match p {
        ShapeParameters::Torus(t) => t.common,
        ShapeParameters::Capsule(c) => c.common,
        _ => Default::default(),
    }
}
fn set_common(p: &mut P, edit: impl FnOnce(&mut crate::PrimitiveCommon)) {
    match p {
        ShapeParameters::Torus(t) => edit(&mut t.common),
        ShapeParameters::Capsule(c) => edit(&mut c.common),
        _ => {}
    }
}
fn makes_uvs(p: &P) -> bool {
    match p {
        ShapeParameters::Torus(t) => t.make_uvs,
        ShapeParameters::Capsule(c) => c.make_uvs,
        _ => false,
    }
}

/// The Torus and Capsule rows after Make UVs: Distortion Compensation and
/// Gaps (PR-03/04, greyed while Make UVs is off, UIC-117), Flip Plane
/// (PR-02), then Min and Max (PR-01: another view of Position and Size;
/// typing one keeps the other where it is).
fn round_shape_extras(f: &mut ToolForm<P>, p: &P, prefix: &str) {
    const NEEDS_UVS: &str = "Turn Make UVs on first";
    f.field(
        tf::check(
            &format!("{prefix}uv_compensation"),
            "Distortion Compensation",
            |p: &P| common(p).uv_compensation,
            |p, on| set_common(p, |c| c.uv_compensation = on),
        )
        .tip("Give U and V the same scale, so the texture keeps the shape's real proportions")
        .enabled_if(makes_uvs(p), NEEDS_UVS),
    )
    .field(
        tf::percent(
            &format!("{prefix}uv_gaps"),
            "Gaps",
            "%",
            |p: &P| common(p).uv_gaps / 100.,
            |p, v| {
                let mut c = common(p);
                c.uv_gaps = v;
                c.validate()?;
                set_common(p, |own| *own = c);
                Ok(())
            },
        )
        .tip("Shrinks the UV layout so it stays clear of the square's edges")
        .enabled_if(makes_uvs(p), NEEDS_UVS),
    )
    .field(
        tf::check(
            &format!("{prefix}flip_plane"),
            "Flip Plane",
            |p: &P| common(p).flip_plane,
            |p, on| set_common(p, |c| c.flip_plane = on),
        )
        .tip("Which side of the work plane a drawn shape grows to; typed values aren't affected"),
    )
    .separator();
    for (key, label, max) in [("min", "Min", false), ("max", "Max", true)] {
        f.fields_from(tf::vector(
            &format!("{prefix}{key}"),
            label,
            Unit::Distance,
            move |p: &P| match p {
                ShapeParameters::Torus(t) if max => t.max(),
                ShapeParameters::Torus(t) => t.min(),
                ShapeParameters::Capsule(c) if max => c.max(),
                ShapeParameters::Capsule(c) => c.min(),
                _ => DVec3::ZERO,
            },
            move |p, a, v| match p {
                ShapeParameters::Torus(t) => t.set_bound(a, max, v),
                ShapeParameters::Capsule(c) => c.set_bound(a, max, v),
                _ => Ok(()),
            },
        ));
    }
}

fn axis() -> tf::Field<P> {
    tf::axis(
        |p: &P| match p {
            ShapeParameters::Torus(t) => t.axis,
            ShapeParameters::Capsule(c) => c.axis,
            ShapeParameters::Text(t) => t.axis,
            ShapeParameters::Teapot(t) => t.axis,
            _ => 1,
        },
        |p, a| match p {
            ShapeParameters::Torus(t) => t.axis = a,
            ShapeParameters::Capsule(c) => c.axis = a,
            ShapeParameters::Text(t) => t.axis = a,
            ShapeParameters::Teapot(t) => t.axis = a,
            _ => {}
        },
    )
}

/// Teapot (missing-tools-g2 MT6): Position is the bounding box's centre,
/// Size its longest side.
fn teapot(f: &mut ToolForm<P>) {
    f.fields_from(plain_vector(
        "tea_position",
        "Position",
        get!(Teapot, |t| t.position),
        put!(Teapot, |t, a, v| t.position[a] = v),
    ))
    .field(plain(
        "tea_size",
        "Size",
        Unit::Distance,
        get!(Teapot, |t| t.size),
        put!(Teapot, |t, v| t.size = v),
    ))
    .separator()
    .field(axis())
    .field(make_uvs("tea-uvs"));
}

fn torus(f: &mut ToolForm<P>, p: &P) {
    f.fields_from(plain_vector(
        "tor_position",
        "Position",
        get!(Torus, |t| t.position),
        put!(Torus, |t, a, v| t.position[a] = v),
    ))
    .fields_from(plain_vector(
        "tor_radius",
        "Radius",
        get!(Torus, |t| t.radius()),
        put!(Torus, |t, a, v| t.set_radius(a, v)),
    ))
    .separator()
    .field(whole(
        "tor_sides",
        "Sides",
        get!(Torus, |t| t.sides),
        put!(Torus, |t, n| t.sides = n),
    ))
    .field(whole(
        "tor_segments",
        "Segments",
        get!(Torus, |t| t.segments),
        put!(Torus, |t, n| t.segments = n),
    ))
    .field(plain(
        "tor_ring",
        "Ring Radius",
        Unit::Distance,
        get!(Torus, |t| t.ring_radius),
        put!(Torus, |t, v| t.ring_radius = v),
    ))
    .field(plain(
        "tor_xsec",
        "Cross Section",
        Unit::Distance,
        get!(Torus, |t| t.cross_section),
        put!(Torus, |t, v| t.cross_section = v),
    ))
    .field(plain(
        "tor_height",
        "Height",
        Unit::Distance,
        get!(Torus, |t| t.height),
        put!(Torus, |t, v| t.height = v),
    ))
    .field(plain(
        "tor_hole",
        "Hole Size",
        Unit::Scalar,
        get!(Torus, |t| t.hole()),
        put!(Torus, |t, v| t.set_hole(v)),
    ))
    .separator()
    .field(plain(
        "tor_bulge_top",
        "Bulge Top",
        Unit::Scalar,
        get!(Torus, |t| t.bulge_top),
        put!(Torus, |t, v| t.bulge_top = v),
    ))
    .field(plain(
        "tor_bulge_side",
        "Side",
        Unit::Scalar,
        get!(Torus, |t| t.bulge_side),
        put!(Torus, |t, v| t.bulge_side = v),
    ))
    .separator()
    .field(axis())
    .field(make_uvs("tor-uvs"));
    round_shape_extras(f, p, "tor_");
}

fn capsule(f: &mut ToolForm<P>, p: &P) {
    f.fields_from(plain_vector(
        "cap_position",
        "Position",
        get!(Capsule, |c| c.position),
        put!(Capsule, |c, a, v| c.position[a] = v),
    ))
    .fields_from(plain_vector(
        "cap_radius",
        "Radius",
        get!(Capsule, |c| c.radius),
        put!(Capsule, |c, a, v| c.radius[a] = v),
    ))
    .separator()
    .field(whole(
        "cap_sides",
        "Sides",
        get!(Capsule, |c| c.sides),
        put!(Capsule, |c, n| c.sides = n),
    ))
    .field(whole(
        "cap_segments",
        "Segments",
        get!(Capsule, |c| c.segments),
        put!(Capsule, |c, n| c.segments = n),
    ))
    .field(whole(
        "cap_end_segments",
        "End Segments",
        get!(Capsule, |c| c.end_segments),
        put!(Capsule, |c, n| c.end_segments = n),
    ))
    .field(plain(
        "cap_end_size",
        "End Size",
        Unit::Distance,
        get!(Capsule, |c| c.end_size),
        put!(Capsule, |c, v| c.end_size = v),
    ))
    .field(
        tf::choice(
            "cap-ends",
            "Ends",
            &[
                (CapsuleEnds::Polar, "Polar"),
                (CapsuleEnds::QuadGrid, "Quad Grid"),
            ],
            |p: &P| match p {
                ShapeParameters::Capsule(c) => c.ends,
                _ => CapsuleEnds::Polar,
            },
            put!(Capsule, |c, e| c.ends = e),
        )
        // Spec: NPR-Q04
        .tip("Quad Grid needs Sides in multiples of 4; other counts use Polar ends for now"),
    )
    .field(plain(
        "cap_bulge",
        "Bulge",
        Unit::Scalar,
        get!(Capsule, |c| c.bulge),
        put!(Capsule, |c, v| c.bulge = v),
    ))
    .separator()
    .field(axis())
    .field(make_uvs("cap-uvs"));
    round_shape_extras(f, p, "cap_");
}

fn arc(f: &mut ToolForm<P>) {
    f.fields_from(plain_vector(
        "arc_center",
        "Center",
        get!(Arc, |a| a.center),
        put!(Arc, |arc, a, v| {
            let mut c = arc.center;
            c[a] = v;
            arc.set_center(c)
        }),
    ))
    .fields_from(plain_vector(
        "arc_start",
        "Start",
        get!(Arc, |a| a.start()),
        put!(Arc, |arc, a, v| {
            let mut s = arc.start();
            s[a] = v;
            arc.set_start(s)
        }),
    ))
    .fields_from(plain_vector(
        "arc_end",
        "End",
        get!(Arc, |a| a.end()),
        put!(Arc, |arc, a, v| {
            let mut e = arc.end();
            e[a] = v;
            arc.set_end(e)
        }),
    ))
    .separator()
    .field(plain(
        "arc_radius",
        "Radius",
        Unit::Distance,
        get!(Arc, |a| a.radius),
        put!(Arc, |a, v| a.radius = v),
    ))
    .field(plain(
        "arc_angle",
        "Angle",
        Unit::Angle,
        get!(Arc, |a| a.angle),
        put!(Arc, |a, v| a.set_angle(v)),
    ))
    .field(whole(
        "arc_segments",
        "Segments",
        get!(Arc, |a| a.segments),
        put!(Arc, |a, n| a.segments = n),
    ))
    .field(tf::check(
        "arc-reverse",
        "Reverse",
        get!(Arc, |a| a.reverse),
        put!(Arc, |a, b| a.reverse = b),
    ));
}

fn text(f: &mut ToolForm<P>, t: &TextParameters) {
    let fonts = operandi_core::text::font_names();
    let options: Vec<(String, &str)> = fonts.iter().map(|n| (n.clone(), n.as_str())).collect();
    f.field(tf::text(
        "txt_text",
        "Text",
        get!(Text, |t| t.text.clone()),
        put!(Text, |t, s| t.text = s),
    ))
    // Font: shipped fonts first, then the installed ones.
    .field(
        tf::choice(
            "txt-font",
            "Font",
            &options,
            get!(Text, |t| t.font.clone()),
            put!(Text, |t, s| t.font = s),
        )
        .searchable()
        .otherwise(""),
    )
    .field(plain(
        "txt_size",
        "Size",
        Unit::Distance,
        get!(Text, |t| t.size),
        put!(Text, |t, v| t.size = v),
    ))
    .field(plain(
        "txt_tracking",
        "Tracking",
        Unit::Distance,
        get!(Text, |t| t.tracking),
        put!(Text, |t, v| t.tracking = v),
    ))
    .fields_from(plain_vector(
        "txt_position",
        "Position",
        get!(Text, |t| t.position),
        put!(Text, |t, a, v| t.position[a] = v),
    ))
    .separator()
    .field(tf::segments(
        "txt-location",
        "Location",
        &[
            (TextLocation::Top, "Top"),
            (TextLocation::Middle, "Middle"),
            (TextLocation::Bottom, "Bottom"),
        ],
        |p: &P| match p {
            ShapeParameters::Text(t) => t.location,
            _ => TextLocation::Middle,
        },
        put!(Text, |t, l| t.location = l),
    ))
    .field(tf::segments(
        "txt-justification",
        "Justification",
        &[
            (TextJustification::Left, "Left"),
            (TextJustification::Center, "Center"),
            (TextJustification::Right, "Right"),
        ],
        |p: &P| match p {
            ShapeParameters::Text(t) => t.justification,
            _ => TextJustification::Left,
        },
        put!(Text, |t, j| t.justification = j),
    ))
    // LO-04 Split (UIC-89 joined segments in tool properties). Operandi's
    // letters are already separate polygons, so every choice gives the same
    // result (provisional, LO-Q3).
    .field(
        tf::segments(
            "txt-split",
            "Split",
            &[
                (TextSplit::Line, "Line"),
                (TextSplit::Word, "Word"),
                (TextSplit::Character, "Char"),
            ],
            |p: &P| match p {
                ShapeParameters::Text(t) => t.split,
                _ => TextSplit::Line,
            },
            put!(Text, |t, s| t.split = s),
        )
        .tip("How the text is cut into pieces: by line, word or character. Letters are already separate polygons, so the shape is the same"),
    )
    .field(axis())
    .field(tf::check(
        "txt-flip",
        "Flip",
        get!(Text, |t| t.flip),
        put!(Text, |t, b| t.flip = b),
    ))
    .field(make_uvs("txt-uvs"))
    // LO-04 Output Type: filled polygons, or the letters' outlines as
    // closed Bezier curves (one per outline; no UVs).
    .field(
        tf::segments(
            "txt-output",
            "Output Type",
            &[(TextOutput::Polygon, "Polygon"), (TextOutput::Bezier, "Bezier")],
            |p: &P| match p {
                ShapeParameters::Text(t) => t.output,
                _ => TextOutput::Polygon,
            },
            put!(Text, |t, o| t.output = o),
        )
        .tip("Polygon fills the letters; Bezier writes each letter outline as a closed Bezier curve"),
    )
    // #3108, Operandi's own extra. Greyed, not hidden, for Bezier (UIC-117).
    .field(
        tf::check(
            "txt-quads",
            "Quads",
            get!(Text, |t| t.quads),
            put!(Text, |t, b| t.quads = b),
        )
        .enabled_if(
            t.output == TextOutput::Polygon,
            "Only for Output Type Polygon",
        )
        .tip("Fills the letters with four-sided polygons only, as few as it can, joined so each letter bevels and subdivides as one piece"),
    );
}

fn tube(
    f: &mut ToolForm<P>,
    t: &TubeParameters,
    current: Option<usize>,
    edges_selected: bool,
    user: &[std::sync::Arc<operandi_core::CustomProfile>],
) {
    // DPM-01/08/11: Mode first, as on the curve tools.
    f.push(crate::draw_tools::app_mode_row(
        |m| m.tube,
        |m, mode| m.tube = mode,
    ));
    // #44 (Steve Hill): as on the curve tools, the current point's
    // position only (the one last clicked in the view, else the last).
    let count = t.point_count();
    f.note(format!("Number of Points {count}"));
    let current = current.filter(|&c| c < count).or(count.checked_sub(1));
    if let Some(c) = current {
        f.note(format!(
            "Current Point {} · click a point in the view to edit another",
            c + 1
        ));
        f.fields_from(plain_vector(
            "tub_current",
            "Position",
            move |p: &P| match p {
                ShapeParameters::Tube(t) => t.all_points().nth(c).unwrap_or_default(),
                _ => DVec3::ZERO,
            },
            move |p, a, v| {
                if let ShapeParameters::Tube(t) = p
                    && let Some(point) = t.point_mut(c)
                {
                    point[a] = v;
                }
            },
        ));
    }
    let at = current.unwrap_or(0);
    let loops = t.all_closed();
    f.buttons(vec![
        Button::change("Add Point", |p: &mut P| {
            if let ShapeParameters::Tube(t) = p {
                let last = t.paths().last().map_or(&[][..], |(points, _)| points);
                let next = match last {
                    [] => DVec3::ZERO,
                    [only] => *only + DVec3::Y,
                    [.., a, b] => *b + (*b - *a),
                };
                t.insert_point(None, next);
            }
        })
        .tip("Add a point after the last one, continuing its direction"),
        Button::change("Remove Last", |p: &mut P| {
            if let ShapeParameters::Tube(t) = p {
                let last = t.point_count().saturating_sub(1);
                t.remove_point(last, false);
            }
        })
        .enabled_if(count > 0, "No points to remove"),
    ])
    // #3122: our own addition, not a measured option.
    .wide(
        Button::run("Use Selected Edges", Operandi::tube_along_edges)
            .tip("Run the tube along the selected edges instead of these points: one tube for each run of joined edges, closed for a loop")
            .enabled_if(edges_selected, TUBE_NEEDS_EDGES),
    )
    .separator()
    .field(whole(
        "tub_sides",
        "Sides",
        get!(Tube, |t| t.sides),
        put!(Tube, |t, n| t.sides = n),
    ))
    .field(whole(
        "tub_segments",
        "Segments",
        get!(Tube, |t| t.segments),
        put!(Tube, |t, n| t.segments = n),
    ))
    .field(plain(
        "tub_radius",
        "Radius",
        Unit::Distance,
        get!(Tube, |t| t.radius),
        put!(Tube, |t, v| t.radius = v),
    ))
    // #1460: greyed until Taper is ticked (UIC-117).
    .field(
        tf::check(
            "tub-taper",
            "Taper",
            get!(Tube, |t| t.taper),
            put!(Tube, |t, b| t.taper = b),
        )
        .enabled_if(!loops, "A closed tube has no ends to taper between")
        .tip("Go evenly from Radius at the first point to End Radius at the last"),
    )
    .field(
        plain(
            "tub_end_radius",
            "End Radius",
            Unit::Distance,
            get!(Tube, |t| t.end_radius),
            put!(Tube, |t, v| t.end_radius = v),
        )
        .enabled_if(
            t.taper && !loops,
            if loops {
                "A closed tube has no ends to taper between"
            } else {
                "Tick Taper to use this"
            },
        )
        .tip("The radius at the last point; 0 closes the tube to a point"),
    )
    .field(plain(
        "tub_twist",
        "Twist",
        Unit::Angle,
        get!(Tube, |t| t.twist),
        put!(Tube, |t, v| t.twist = v),
    ))
    .field(
        tf::check(
            "tub-caps",
            "Caps",
            get!(Tube, |t| t.caps),
            put!(Tube, |t, b| t.caps = b),
        )
        .enabled_if(!loops, "A closed tube has no ends to cap"),
    );
    tube_path(f, t, at);
    tube_profile(f, t, user);
}

/// How the Tube runs through its points. `at` is the current point.
fn tube_path(f: &mut ToolForm<P>, t: &TubeParameters, at: usize) {
    f.field(
        tf::check(
            "tub-closed",
            "Closed",
            get!(Tube, |t| t.closed_at(at)),
            put!(Tube, |t, b| {
                // Turning Closed off brings Caps back on, as Reset has it.
                if t.all_closed() && !b {
                    t.caps = true;
                }
                t.set_closed_at(at, b)
            }),
        )
        .tip("Join the last point back to the first. With several tubes, only the current point's"),
    )
    .field(
        tf::check(
            "tub-straight",
            "Straight",
            get!(Tube, |t| t.straight),
            put!(Tube, |t, b| {
                if t.straight && !b && t.segments == 1 {
                    t.segments = SMOOTH_SEGMENTS;
                }
                t.straight = b
            }),
        )
        .tip("Go straight from point to point with clean corners, instead of a smooth curve"),
    )
    .field(
        tf::check(
            "tub-by-length",
            "By Length",
            get!(Tube, |t| t.by_length),
            put!(Tube, |t, b| t.by_length = b),
        )
        .enabled_if(!t.straight, "A straight tube keeps a row at each corner"),
    )
    .field(make_uvs("tub-uvs"));
}

/// The Tube's profile and its switches (#1457, PR-11..13), greyed until
/// one is picked (UIC-117).
fn tube_profile(
    f: &mut ToolForm<P>,
    t: &TubeParameters,
    user: &[std::sync::Arc<operandi_core::CustomProfile>],
) {
    let picked = t.profile.shape.is_some();
    let why = "Pick a profile first";
    let choices = crate::profile_library::profile_choices(user);
    f.separator()
        .field(
            tf::choice(
                "tub-profile",
                "Profile",
                &choices
                    .iter()
                    .map(|(shape, name)| (shape.clone(), name.as_str()))
                    .collect::<Vec<_>>(),
                get!(Tube, |t| t.profile.shape.clone()),
                put!(Tube, |t, shape| t.profile.shape = shape),
            )
            .tip("Narrow the tube along its length with a profile from the library; None is a plain tube"),
        )
        .field(
            tf::percent(
                "tub_profile_scale",
                "Scale",
                " %",
                get!(Tube, |t| t.profile.scale),
                |p: &mut P, v| {
                    if let ShapeParameters::Tube(t) = p {
                        t.profile.scale = v / 100.;
                    }
                    Ok(())
                },
            )
            .enabled_if(picked, why)
            .tip("How far the profile pulls the tube in: 0 % is a plain tube, 100 % closes it to a point, below 0 % pushes it out"),
        )
        .field(
            tf::check(
                "tub-profile-repeat",
                "Repeat",
                get!(Tube, |t| t.profile.repeat),
                put!(Tube, |t, b| t.profile.repeat = b),
            )
            .enabled_if(picked, why)
            .tip("Use the whole profile between each two points; off, once over the whole tube"),
        )
        .field(
            tf::check(
                "tub-profile-reverse-inset",
                "Reverse Inset",
                get!(Tube, |t| t.profile.reverse_inset),
                put!(Tube, |t, b| t.profile.reverse_inset = b),
            )
            .enabled_if(picked, why)
            .tip("Flip the profile in and out: its widest place becomes the narrowest"),
        )
        .field(
            tf::check(
                "tub-profile-reverse-direction",
                "Reverse Direction",
                get!(Tube, |t| t.profile.reverse_direction),
                put!(Tube, |t, b| t.profile.reverse_direction = b),
            )
            .enabled_if(picked, why)
            .tip("Read the profile from the other end"),
        );
}

/// Torus, Capsule, Arc, Tube and Text Tool Properties (NPR).
pub(crate) struct ShapeFields;

impl ToolFields for ShapeFields {
    type P = ShapeParameters;
    // UIC-326: its number fields carry haul icons.
    const HAUL_PANEL: Option<crate::haul_view::Panel> = Some(crate::haul_view::Panel::Shape);
    fn params(app: &Operandi) -> Option<P> {
        app.editor
            .session
            .shape
            .as_ref()
            .map(|s| s.requested.clone())
    }
    fn form(app: &Operandi, p: &P) -> ToolForm<P> {
        let mut f = ToolForm::new();
        let kind = p.kind();
        f.title(format!("{} · numeric construction", kind.label()));
        match p {
            ShapeParameters::Torus(_) => torus(&mut f, p),
            ShapeParameters::Capsule(_) => capsule(&mut f, p),
            ShapeParameters::Arc(_) => arc(&mut f),
            ShapeParameters::Tube(t) => {
                tube(
                    &mut f,
                    t,
                    app.point_modes.tube_current,
                    app.editor.has_tube_edges(),
                    &app.profile_library.user,
                );
                // Each profile's curve beside its name.
                crate::profile_library::add_picker_thumbs(&mut f, &app.profile_library.user);
            }
            ShapeParameters::Text(t) => text(&mut f, t),
            ShapeParameters::Teapot(_) => teapot(&mut f),
        }
        // #35: the falloff shapes the Torus and Capsule as they're made.
        if matches!(kind, ShapeKind::Torus | ShapeKind::Capsule) {
            crate::primitive_panel::shape_falloff_section(
                &mut f,
                app,
                |p: &P| match p {
                    ShapeParameters::Torus(t) => t.falloff,
                    ShapeParameters::Capsule(c) => c.falloff,
                    _ => Default::default(),
                },
                |p| match p {
                    ShapeParameters::Torus(t) => Some(&mut t.falloff),
                    ShapeParameters::Capsule(c) => Some(&mut c.falloff),
                    _ => None,
                },
                Some("Moving these rings would change the shape's ends"),
                Vec::new(),
                None,
            );
        }
        let session = app.editor.session.shape.as_ref();
        let ready = app.field_errors.is_empty()
            && session.is_some_and(|s| s.error.is_none() && s.preview.is_some());
        f.separator()
            .wide(
                Button::command("Apply", Command::Apply)
                    .tip("Add this shape to the mesh and keep the tool for another")
                    .enabled_if(
                        ready,
                        if app.field_errors.is_empty() {
                            session
                                .and_then(|s| s.error.clone())
                                .unwrap_or_else(|| "Nothing to apply yet".into())
                        } else {
                            crate::unavailable::FIELD_ERRORS.into()
                        },
                    ),
            )
            .buttons(vec![
                Button::command("Drop", Command::Drop),
                Button::command("Cancel", Command::Cancel),
                Button::command("Reset", Command::ResetShape),
            ]);
        if let Some(e) = session.and_then(|s| s.error.as_ref()) {
            f.error(e);
        }
        if let Some(m) = session.and_then(|s| s.preview.as_ref()) {
            f.note(format!(
                "Preview: {} vertices / {} polygons",
                m.vertices.len(),
                m.faces.len()
            ));
        }
        // Spec: NPR-Q01, NPR-Q02
        f.note(match kind {
            ShapeKind::Torus | ShapeKind::Capsule => "Set the values here; drawing and handles in the viewport and Polygon Type aren't available yet.",
            ShapeKind::Arc => "Set the values here, or drag in the viewport: the arrows move the arc, Start turns it and sets its Radius, End sets its Angle.",
            ShapeKind::Text => "Type the text, then Drop to keep it as polygons. Drag in the viewport to move it. Dropped text can't be edited as text again yet.",
            // MT6-06: the shape's credit, as the data asks.
            ShapeKind::Teapot => "The Utah Teapot (1987 version, Frank Crow; University of Utah). Set the values here, or drag in the viewport: the arrows move it, the squares set its Size.",
            ShapeKind::Tube => "Click in the viewport to add a point after the current one; drag a point to move it; middle-click a point to delete it (Shift: and every later one).",
        });
        f
    }
    fn publish(app: &mut Operandi, p: P) -> Result<()> {
        app.editor.dispatch(Command::ConfigureShape(p))
    }
    fn published(app: &mut Operandi) {
        if let Some(s) = &app.editor.session.shape {
            app.status = format!(
                "{} preview · Apply adds it and keeps the tool; Drop adds it and closes; Cancel discards it",
                s.kind().label()
            );
        }
    }
    fn settled(app: &mut Operandi) -> bool {
        app.editor
            .session
            .shape
            .as_ref()
            .is_none_or(|s| s.error.is_none())
    }
    fn option_error_key(app: &Operandi, _: &str) -> Option<String> {
        app.editor
            .session
            .shape
            .as_ref()
            .map(|s| format!("{}error", prefix(s.kind())))
    }
    fn after_option(app: &mut Operandi) {
        let Some(ShapeParameters::Tube(t)) = app
            .editor
            .session
            .shape
            .as_ref()
            .map(|s| s.requested.clone())
        else {
            return;
        };
        // Adding or removing a point can change which point the Position
        // rows show (#44): they read it again.
        let gone = |key: &String| key.starts_with("tub_current");
        app.fields.retain(|k, _| !gone(k));
        app.confirmed_fields.retain(|k, _| !gone(k));
        app.field_errors.retain(|k, _| !gone(k));
        // A Tube with too few points has no preview yet; say what's needed
        // instead of showing a field error.
        if t.points.len() < 2 {
            app.field_errors.retain(|k, _| !k.starts_with("tub_"));
            if let Some(s) = app.editor.session.shape.as_mut() {
                s.error = None;
            }
            app.status = "Tube: add at least 2 control points".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(kind: &str) -> Operandi {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.execute(kind);
        a
    }
    fn enter(a: &mut Operandi, key: &str, text: &str) {
        a.fields.insert(key.into(), text.into());
        assert!(a.confirm_fields(), "{key} = {text}: {}", a.status);
    }
    /// Arming draws nothing; place the remembered shape like a drag would.
    fn place(a: &mut Operandi) {
        let p = a.editor.session.shape.as_ref().unwrap().requested.clone();
        a.run(Command::ConfigureShape(p));
    }
    fn counts(a: &Operandi) -> (usize, usize) {
        let m = &a.editor.scene.active().unwrap().mesh;
        (m.vertices.len(), m.faces.len())
    }

    #[test]
    fn torus_fields_update_linked_sizes_and_drop_adds_it() {
        let mut a = app("Torus");
        assert!(a.editor.session.shape.is_some());
        // Draw once so the fields exist, as the panel does.
        a.sync_form::<ShapeFields>(true);
        enter(&mut a, "tor_sides", "8");
        enter(&mut a, "tor_segments", "4");
        enter(&mut a, "tor_hole", "1");
        // Hole 1 keeps Cross Section and closes the ring onto the axis.
        assert_eq!(a.fields["tor_ring"], workspace::number_text(0.25, " m"));
        enter(&mut a, "tor_radius0", "1 m");
        assert_eq!(a.fields["tor_xsec"], workspace::number_text(1., " m"));
        assert_eq!(a.fields["tor_ring"], workspace::number_text(1., " m"));
        a.run(Command::Drop);
        assert_eq!(counts(&a), (32, 32));
        assert!(a.editor.session.shape.is_none());
    }

    #[test]
    fn bad_text_marks_the_field_and_blocks_apply() {
        let mut a = app("Capsule");
        a.sync_form::<ShapeFields>(true);
        a.fields.insert("cap_sides".into(), "2.5".into());
        assert!(!a.confirm_fields());
        assert!(a.field_errors.contains_key("cap_sides"));
        a.fields.insert("cap_sides".into(), "8".into());
        assert!(a.confirm_fields());
        assert!(a.field_errors.is_empty());
    }

    #[test]
    fn arc_angle_takes_degrees_and_caps_at_180() {
        let mut a = app("Arc");
        a.sync_form::<ShapeFields>(true);
        enter(&mut a, "arc_angle", "270");
        assert_eq!(a.fields["arc_angle"], workspace::number_text(180., "°"));
        enter(&mut a, "arc_segments", "6");
        a.run(Command::Apply);
        assert_eq!(counts(&a), (8, 1));
        assert!(a.editor.session.shape.is_some());
    }

    /// #3122: the button and the command run the tube along the edges,
    /// starting the tool when it isn't on, and it is greyed without any.
    #[test]
    fn use_selected_edges_from_the_panel() {
        let mut a = Operandi::empty();
        a.execute("Cube Unit");
        a.execute("Tube Along Edges");
        assert_eq!(a.status, TUBE_NEEDS_EDGES);
        assert!(a.editor.session.shape.is_none(), "nothing starts");
        a.editor.scene.selection.mode = Mode::Edge;
        let edges = a.editor.scene.active().unwrap().mesh.edges();
        a.editor.scene.selection.edges = vec![edges[0]].into();
        a.execute("Tube Along Edges");
        let tube = a.live_tube().unwrap().clone();
        assert_eq!((tube.points.len(), tube.segments), (2, 1));
        assert!(tube.straight && tube.caps);
        // Again on the open tool: the same path, not a second one.
        a.tube_along_edges();
        assert_eq!(a.live_tube(), Some(&tube));
        a.form_change::<ShapeFields>(|p| {
            if let ShapeParameters::Tube(t) = p {
                t.radius = 0.02;
            }
        });
        let before = counts(&a);
        a.run(Command::Drop);
        let (points, faces) = counts(&a);
        assert_eq!(
            (points - before.0, faces - before.1),
            (2 * tube.sides as usize, tube.sides as usize + 2)
        );
        assert_eq!(a.editor.scene.selection.edges.len(), 1, "still selected");
    }

    #[test]
    fn tube_points_from_the_panel() {
        let mut a = app("Tube");
        a.form_change::<ShapeFields>(|p| {
            if let ShapeParameters::Tube(t) = p {
                t.points = vec![DVec3::ZERO, DVec3::Y];
                t.sides = 4;
                t.segments = 1;
            }
        });
        a.run(Command::Drop);
        assert_eq!(counts(&a), (8, 6));
    }

    /// #1460: Taper turns End Radius on, and a closed tube greys both.
    #[test]
    fn tube_end_radius_from_the_panel() {
        let mut a = app("Tube");
        a.form_change::<ShapeFields>(|p| {
            if let ShapeParameters::Tube(t) = p {
                t.points = vec![DVec3::ZERO, DVec3::Y, DVec3::new(1., 2., 0.)];
                t.sides = 4;
                t.segments = 1;
            }
        });
        let greyed = |a: &Operandi, key: &str| {
            let p = ShapeFields::params(a).unwrap();
            let mut form = ShapeFields::form(a, &p);
            form.field_mut(key).unwrap().row.when == crate::form::When::Never
        };
        let set = |a: &mut Operandi, taper: bool, closed: bool| {
            a.form_change::<ShapeFields>(move |p| {
                if let ShapeParameters::Tube(t) = p {
                    (t.taper, t.closed) = (taper, closed);
                }
            });
        };
        assert!(!greyed(&a, "tub-taper") && greyed(&a, "tub_end_radius"));
        set(&mut a, true, true);
        assert!(greyed(&a, "tub-taper") && greyed(&a, "tub_end_radius"));
        set(&mut a, true, false);
        assert!(!greyed(&a, "tub-taper") && !greyed(&a, "tub_end_radius"));
        a.sync_form::<ShapeFields>(true);
        enter(&mut a, "tub_end_radius", "0.05 m");
        a.run(Command::Drop);
        let vertices = &a.editor.scene.active().unwrap().mesh.vertices;
        let radius = |v: usize, point: DVec3| (vertices[v] - point).length();
        assert!((radius(0, DVec3::ZERO) - 0.2).abs() < 1e-9);
        assert!((radius(8, DVec3::new(1., 2., 0.)) - 0.05).abs() < 1e-9);
    }

    /// #1457: a profile picked in the panel shapes the tube, and its
    /// switches wait for one.
    #[test]
    fn tube_profile_from_the_panel() {
        use operandi_core::ProfileShape;
        let mut a = app("Tube");
        a.form_change::<ShapeFields>(|p| {
            if let ShapeParameters::Tube(t) = p {
                t.points = vec![DVec3::ZERO, DVec3::Y];
                t.sides = 4;
            }
        });
        let greyed = |a: &Operandi, key: &str| {
            let p = ShapeFields::params(a).unwrap();
            let mut form = ShapeFields::form(a, &p);
            form.field_mut(key).unwrap().row.when == crate::form::When::Never
        };
        assert!(greyed(&a, "tub_profile_scale") && greyed(&a, "tub-profile-repeat"));
        a.form_change::<ShapeFields>(|p| {
            if let ShapeParameters::Tube(t) = p {
                t.profile.shape = Some(ProfileShape::VGroove.into());
            }
        });
        assert!(!greyed(&a, "tub_profile_scale") && !greyed(&a, "tub-profile-repeat"));
        a.sync_form::<ShapeFields>(true);
        let scale = |a: &Operandi| match &a.editor.session.shape.as_ref().unwrap().requested {
            ShapeParameters::Tube(t) => t.profile.scale,
            _ => panic!("tube"),
        };
        enter(&mut a, "tub_profile_scale", "100");
        assert_eq!(scale(&a), 1.);
        a.run(Command::Drop);
        // Both ends close to a point: 9 rings of 4 between, no caps.
        assert_eq!(counts(&a), (9 * 4 + 2, 8 * 4 + 2 * 4));
    }

    #[test]
    fn tube_panel_shows_the_current_point_only() {
        // #44 (Steve Hill): like the curve tools, Tool Properties shows the
        // current point's position, not a row per point; with none picked,
        // the last one.
        use crate::tool_form::Item;
        let mut a = app("Tube");
        a.form_change::<ShapeFields>(|p| {
            if let ShapeParameters::Tube(t) = p {
                t.points = vec![DVec3::ZERO, DVec3::Y, DVec3::new(1., 2., 0.)];
            }
        });
        let labels = |a: &Operandi| -> Vec<String> {
            let p = ShapeFields::params(a).unwrap();
            ShapeFields::form(a, &p)
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Field(f) => Some(f.row.label.clone()),
                    _ => None,
                })
                .collect()
        };
        let shown = labels(&a);
        assert!(!shown.iter().any(|l| l.starts_with("Point ")), "{shown:?}");
        assert!(shown.contains(&"Position X".to_owned()), "{shown:?}");
        let position = |a: &Operandi| {
            let p = ShapeFields::params(a).unwrap();
            let form = ShapeFields::form(a, &p);
            form.items
                .iter()
                .find_map(|i| match i {
                    Item::Field(f) if f.row.label == "Position X" => Some(f.row.key.clone()),
                    _ => None,
                })
                .unwrap()
        };
        // None picked: the last point. Picking point 2 shows it, and the
        // fields edit it.
        assert_eq!(position(&a), "tub_current0");
        a.point_modes.tube_current = Some(1);
        a.sync_form::<ShapeFields>(true);
        assert_eq!(a.fields["tub_current1"], workspace::number_text(1., " m"));
        enter(&mut a, "tub_current0", "0.5 m");
        let ShapeParameters::Tube(t) = &a.editor.session.shape.as_ref().unwrap().requested else {
            panic!("tube")
        };
        assert_eq!(t.points[1], DVec3::new(0.5, 1., 0.), "{}", a.status);
        assert_eq!(t.points[2], DVec3::new(1., 2., 0.));
    }

    #[test]
    fn command_line_and_menu_names() {
        let mut a = app("Torus");
        assert_eq!(a.command_active(), command::id("prim.toroid"));
        place(&mut a);
        a.execute("tool.set prim.capsule on");
        assert!(matches!(
            a.editor.session.shape.as_ref().map(|s| s.kind()),
            Some(ShapeKind::Capsule)
        ));
        // Switching tools dropped the Torus into the mesh.
        assert_eq!(counts(&a), (288, 288));
        a.execute("tool.reset");
        place(&mut a);
        a.execute("Capsule");
        assert!(a.editor.session.shape.is_none());
        assert_eq!(counts(&a), (288 + 242, 288 + 264));
    }

    #[test]
    fn text_typed_in_the_panel_drops_as_polygons() {
        let mut a = app("Text");
        assert!(a.editor.session.shape.is_some(), "{}", a.status);
        // Nothing to show until there are letters.
        assert!(a.editor.session.shape.as_ref().unwrap().preview.is_none());
        a.sync_form::<ShapeFields>(true);
        enter(&mut a, "txt_text", "Hi");
        enter(&mut a, "txt_size", "2 m");
        let preview = a
            .editor
            .session
            .shape
            .as_ref()
            .unwrap()
            .preview
            .clone()
            .unwrap();
        assert!(!preview.faces.is_empty());
        let undo = a.editor.history.undo.len();
        a.run(Command::Drop);
        assert!(a.editor.session.shape.is_none());
        assert_eq!(counts(&a), (preview.vertices.len(), preview.faces.len()));
        a.run(Command::Undo);
        assert_eq!(counts(&a), (0, 0));
        assert!(a.editor.history.undo.len() <= undo + 1);
        // The next Text starts from the last settings.
        a.execute("Text");
        let ShapeParameters::Text(t) = &a.editor.session.shape.as_ref().unwrap().requested else {
            panic!("text")
        };
        assert_eq!((t.text.as_str(), t.size), ("Hi", 2.));
    }

    #[test]
    fn dropping_empty_text_adds_nothing() {
        let mut a = app("Text");
        a.run(Command::Drop);
        assert!(a.editor.session.shape.is_none(), "{}", a.status);
        assert_eq!(counts(&a), (0, 0));
    }
}
