//! One validator for every API 4 draw list: tool guides, widget canvases
//! and kit item drawings (Kit API 4, "Viewport overlays"). A list is
//! checked whole before any of it is drawn; one bad primitive refuses the
//! list, and the caller keeps what it showed before (a tool its last
//! guides, an item its box).
//!
//! Each caller passes its [`Profile`]: which spaces and handles it takes
//! and how big a list may be. Tools and widgets keep their fixed primitive
//! counts; item drawings have no count, only a byte budget, because ten
//! thousand items may each draw a few hundred primitives.
use glam::DVec3;
use operandi_kit_api::identity::HandleId;
use operandi_kit_api::interaction::{Depth, DrawPrimitive, Primitive, Space};
use std::collections::HashSet;

/// Why a list was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawError {
    /// Too many primitives, too many bytes or an oversized label.
    Limit,
    /// A non-finite or out-of-range number, a degenerate ring or polyline,
    /// or text with control characters.
    InvalidPrimitive,
    /// A handle the tool didn't declare, or one given twice.
    UndeclaredHandle,
    /// A handle where the profile takes none (item drawings: editing stays
    /// with the kit's tool).
    HandleRefused,
    /// A depth the space or primitive can't have (a depth-tested label).
    UnsupportedDepth,
    /// A space the profile doesn't take (screen points in an item drawing).
    UnsupportedSpace,
    /// A preview mesh where the profile takes none (tool guides, widgets).
    MeshRefused,
    /// A kit colour where the profile takes none: tool guides and widgets
    /// keep the theme's (UIC-331 gives colours to item drawings).
    ColorRefused,
    /// A ray marched surface where the profile takes none, or one that
    /// isn't in the item's own space and depth tested.
    SurfaceRefused,
    /// A surface that leaves its shader out under an id Operandi doesn't
    /// hold (the kit sends the text again).
    UnknownShader,
}

impl DrawError {
    /// Words for a diagnostic or a query reply.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Limit => "the drawing is over its size limit or has an oversized label",
            Self::InvalidPrimitive => "the drawing has an invalid number, shape or text",
            Self::UndeclaredHandle => "the drawing names a handle the tool didn't declare",
            Self::HandleRefused => "item drawings can't have handles",
            Self::UnsupportedDepth => "labels and screen-space marks must use overlay depth",
            Self::UnsupportedSpace => "item drawings can't use logical points",
            Self::MeshRefused => "only kit item drawings can have a preview mesh",
            Self::ColorRefused => "only kit item drawings can choose their own colours",
            Self::SurfaceRefused => {
                "only kit item drawings can have a ray marched surface, in item_metres and tested"
            }
            Self::UnknownShader => {
                "the surface names a shader id Operandi doesn't hold: send its text"
            }
        }
    }
}

/// What a draw list may hold.
#[derive(Clone, Copy, Debug)]
pub struct Profile<'a> {
    pub spaces: &'a [Space],
    /// Only `Overlay` depth (a widget's flat canvas).
    pub overlay_only: bool,
    pub handles: Handles<'a>,
    /// The most primitives, or `None` for no count (items: bytes only).
    pub max_primitives: Option<usize>,
    /// The most bytes ([`byte_size`]), or `None` for no byte budget.
    pub max_bytes: Option<usize>,
    pub max_coordinate: f64,
    pub max_label_bytes: usize,
    /// Logical-point marks lie in the view plane: z and ring normals flat.
    pub flat_logical: bool,
    /// A ring's normal must have a direction (a 3D ring is drawn round it).
    pub ring_normal: bool,
    /// Preview meshes are allowed (kit item drawings).
    pub meshes: bool,
    /// Primitives may carry the kit's own colour (kit item drawings).
    pub colors: bool,
    /// Ray marched surfaces are allowed (kit item drawings).
    pub surfaces: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Handles<'a> {
    /// Handles must be among these, each at most once.
    Declared(&'a [HandleId]),
    /// Any handle refuses the list.
    Refused,
    /// The list names its own; several marks may be one handle.
    Own,
    /// Handles aren't read (widget canvases use hit regions instead).
    Ignored,
}

/// The coordinate range of a tool's or item's world-space marks, metres.
pub const MAX_WORLD_COORDINATE: f64 = 1e12;
/// The most bytes of one label.
pub const MAX_LABEL_BYTES: usize = 256;
/// The fewest points of a polyline.
const MIN_POLYLINE_POINTS: usize = 2;
/// The longest shader text of one ray marched surface, in bytes (1 MiB).
/// A safety budget, not a hardware limit: an SDF modelling kit's
/// generator writes about 1.4 KB per shape (9.7 KB for its 7-shape test
/// scene), so this holds some 700 shapes, while a runaway kit can't
/// hand naga and the driver megabytes of text to compile.
pub const MAX_SHADER_BYTES: usize = 1 << 20;
/// The most numbers of one surface (4 Mi floats, 16 MiB). wgpu's default
/// `max_storage_buffer_binding_size` is 128 MiB, the WebGPU minimum every
/// adapter offers, so this binds everywhere with room to spare; it holds
/// one 160³ distance grid (an SDF kit's Mesh shape) with its other numbers.
pub const MAX_SURFACE_PARAMS: usize = 1 << 22;
/// The longest shader id, in bytes.
pub const MAX_SHADER_ID_BYTES: usize = 64;

impl<'a> Profile<'a> {
    /// A viewport tool's guides (the profile `KitDraw` has had since API 4.0).
    pub fn tool(declared: &'a [HandleId]) -> Self {
        /// Bounds expansion and text layout in one paint pass.
        const MAX_TOOL_PRIMITIVES: usize = 128;
        Self {
            spaces: &[Space::WorldMetres, Space::LogicalPoints],
            overlay_only: false,
            handles: Handles::Declared(declared),
            max_primitives: Some(MAX_TOOL_PRIMITIVES),
            max_bytes: None,
            max_coordinate: MAX_WORLD_COORDINATE,
            max_label_bytes: MAX_LABEL_BYTES,
            flat_logical: true,
            ring_normal: true,
            meshes: false,
            colors: false,
            surfaces: false,
        }
    }

    /// What an event tool draws (kit_tool_events.rs). It is as long as the
    /// tool needs: a pen has a mark for every point.
    pub fn event_tool() -> Self {
        /// About sixteen thousand points or lines.
        const MAX_EVENT_TOOL_BYTES: usize = 1 << 20;
        Self {
            handles: Handles::Own,
            max_primitives: None,
            max_bytes: Some(MAX_EVENT_TOOL_BYTES),
            ..Self::tool(&[])
        }
    }

    /// A widget's flat canvas in a panel.
    pub fn widget() -> Self {
        const MAX_WIDGET_PRIMITIVES: usize = 128;
        /// The canvas is at most this many points across.
        const MAX_CANVAS_COORDINATE: f64 = 16_384.;
        Self {
            spaces: &[Space::LogicalPoints],
            overlay_only: true,
            handles: Handles::Ignored,
            max_primitives: Some(MAX_WIDGET_PRIMITIVES),
            max_bytes: None,
            max_coordinate: MAX_CANVAS_COORDINATE,
            max_label_bytes: MAX_LABEL_BYTES,
            flat_logical: false,
            ring_normal: false,
            meshes: false,
            colors: false,
            surfaces: false,
        }
    }

    /// A kit item's own drawing: item or world space, no handles, a byte
    /// budget instead of a count.
    pub fn item(max_bytes: usize) -> Self {
        Self {
            spaces: &[Space::ItemMetres, Space::WorldMetres],
            overlay_only: false,
            handles: Handles::Refused,
            max_primitives: None,
            max_bytes: Some(max_bytes),
            max_coordinate: MAX_WORLD_COORDINATE,
            max_label_bytes: MAX_LABEL_BYTES,
            flat_logical: true,
            ring_normal: true,
            meshes: true,
            colors: true,
            surfaces: true,
        }
    }
}

/// What a list costs to keep and draw: a fixed amount per primitive plus
/// its points and text. The same measure as the item budgets.
pub fn byte_size(list: &[DrawPrimitive]) -> usize {
    /// Space, depth, role, handle and the primitive's fixed numbers.
    const PRIMITIVE_BYTES: usize = 64;
    const POINT_BYTES: usize = 3 * size_of::<f64>();
    const TRIANGLE_BYTES: usize = 3 * size_of::<u32>();
    const COLOR_BYTES: usize = 3 * size_of::<f32>();
    list.iter()
        .map(|draw| {
            PRIMITIVE_BYTES
                + match &draw.primitive {
                    Primitive::Polyline { points, .. } => points.len() * POINT_BYTES,
                    Primitive::Label { text, .. } => text.len(),
                    Primitive::Mesh {
                        points,
                        triangles,
                        colors,
                    } => {
                        points.len() * POINT_BYTES
                            + triangles.len() * TRIANGLE_BYTES
                            + colors.len() * COLOR_BYTES
                    }
                    _ => 0,
                }
        })
        .sum()
}

/// The bytes `list`'s ray marched surfaces hold: their shader text and
/// numbers. Outside the item's budget (one distance grid is bigger than
/// it), inside the kit's.
pub fn surface_bytes(list: &[DrawPrimitive]) -> usize {
    list.iter()
        .map(|draw| match &draw.primitive {
            Primitive::Sdf { shader, params, .. } => {
                shader.as_ref().map_or(0, String::len) + params.len() * size_of::<f32>()
            }
            _ => 0,
        })
        .sum()
}

/// Check `list` against `profile`. Nothing of a refused list may be drawn.
pub fn check(list: &[DrawPrimitive], profile: &Profile<'_>) -> Result<(), DrawError> {
    if profile.max_primitives.is_some_and(|most| list.len() > most)
        || profile.max_bytes.is_some_and(|most| byte_size(list) > most)
    {
        return Err(DrawError::Limit);
    }
    let mut seen = HashSet::new();
    for draw in list {
        if !profile.spaces.contains(&draw.space) {
            return Err(DrawError::UnsupportedSpace);
        }
        if let Some(id) = draw.handle {
            match profile.handles {
                Handles::Declared(declared) if !declared.contains(&id) || !seen.insert(id) => {
                    return Err(DrawError::UndeclaredHandle);
                }
                Handles::Refused => return Err(DrawError::HandleRefused),
                _ => {}
            }
        }
        if let Some(color) = draw.color {
            if !profile.colors {
                return Err(DrawError::ColorRefused);
            }
            if !color.iter().all(|c| (0. ..=1.).contains(c)) {
                return Err(DrawError::InvalidPrimitive);
            }
        }
        let mesh = matches!(draw.primitive, Primitive::Mesh { .. });
        if mesh && !profile.meshes {
            return Err(DrawError::MeshRefused);
        }
        if let Primitive::Sdf { shader, .. } = &draw.primitive {
            if !profile.surfaces || draw.space != Space::ItemMetres || draw.depth != Depth::Tested {
                return Err(DrawError::SurfaceRefused);
            }
            if shader.is_none() {
                return Err(DrawError::UnknownShader);
            }
        }
        if (mesh && draw.depth == Depth::Overlay)
            || draw.depth == Depth::Tested
                && (profile.overlay_only
                    || draw.space == Space::LogicalPoints
                    || matches!(draw.primitive, Primitive::Label { .. }))
        {
            return Err(DrawError::UnsupportedDepth);
        }
        check_primitive(draw, profile)?;
    }
    Ok(())
}

fn check_primitive(draw: &DrawPrimitive, profile: &Profile<'_>) -> Result<(), DrawError> {
    let number = |v: f64| v.abs() <= profile.max_coordinate;
    let flat = profile.flat_logical && draw.space == Space::LogicalPoints;
    let position = |p: &[f64; 3]| p.iter().all(|v| number(*v)) && (!flat || p[2] == 0.);
    let valid = match &draw.primitive {
        Primitive::Line { start, end } => position(start) && position(end),
        Primitive::Ring {
            center,
            normal,
            radius,
        } => {
            position(center)
                && normal.iter().all(|v| number(*v))
                && (!profile.ring_normal || DVec3::from(*normal).try_normalize().is_some())
                && *radius > 0.
                && number(*radius)
                && (!flat || (normal[0] == 0. && normal[1] == 0.))
        }
        Primitive::Point { position: p } => position(p),
        Primitive::Label { position: p, text } => {
            if text.len() > profile.max_label_bytes {
                return Err(DrawError::Limit);
            }
            let no_handle = matches!(profile.handles, Handles::Ignored) || draw.handle.is_none();
            position(p) && !text.chars().any(char::is_control) && no_handle
        }
        Primitive::Polyline { points, .. } => {
            points.len() >= MIN_POLYLINE_POINTS && points.iter().all(position)
        }
        Primitive::Mesh {
            points,
            triangles,
            colors,
        } => {
            let corner = |c: &u32| (*c as usize) < points.len();
            let channel = |c: &f32| (0. ..=1.).contains(c);
            !triangles.is_empty()
                && points.iter().all(position)
                && triangles.iter().flatten().all(corner)
                && (colors.is_empty() || colors.len() == points.len())
                && colors.iter().flatten().all(channel)
        }
        Primitive::Sdf {
            shader_id,
            shader,
            params,
            params_packet,
            bounds,
        } => {
            if shader.as_ref().is_some_and(|s| s.len() > MAX_SHADER_BYTES)
                || params.len() > MAX_SURFACE_PARAMS
            {
                return Err(DrawError::Limit);
            }
            let [lo, hi] = bounds;
            !shader_id.is_empty()
                && shader_id.len() <= MAX_SHADER_ID_BYTES
                && !shader_id.chars().any(char::is_control)
                && shader.as_ref().is_some_and(|s| !s.trim().is_empty())
                && params_packet.is_none()
                && params.len().is_multiple_of(4)
                && params.iter().all(|v| v.is_finite())
                && position(lo)
                && position(hi)
                && (0..3).all(|a| lo[a] <= hi[a])
        }
    };
    valid.then_some(()).ok_or(DrawError::InvalidPrimitive)
}

/// How many straight pieces a ring is drawn with.
pub const RING_SEGMENTS: usize = 32;

/// `primitive`'s straight pieces, in its own space: one for a line, the
/// ring's chords, the polyline's sides (and its closing side). Points,
/// labels and preview meshes have none. Dashing is the caller's: it depends on the view.
pub fn segments(primitive: &Primitive) -> Vec<[[f64; 3]; 2]> {
    match primitive {
        Primitive::Line { start, end } => vec![[*start, *end]],
        Primitive::Ring {
            center,
            normal,
            radius,
        } => {
            let (u, v) = DVec3::from(*normal).normalize().any_orthonormal_pair();
            let at = |index: usize| {
                let (sin, cos) =
                    (std::f64::consts::TAU * index as f64 / RING_SEGMENTS as f64).sin_cos();
                (DVec3::from(*center) + *radius * (u * cos + v * sin)).to_array()
            };
            (0..RING_SEGMENTS).map(|i| [at(i), at(i + 1)]).collect()
        }
        Primitive::Polyline { points, closed, .. } => {
            let mut out: Vec<_> = points.windows(2).map(|w| [w[0], w[1]]).collect();
            if *closed && let (Some(first), Some(last)) = (points.first(), points.last()) {
                out.push([*last, *first]);
            }
            out
        }
        Primitive::Point { .. }
        | Primitive::Label { .. }
        | Primitive::Mesh { .. }
        | Primitive::Sdf { .. } => Vec::new(),
    }
}

/// Whether `primitive` is drawn dashed.
pub fn dashed(primitive: &Primitive) -> bool {
    matches!(primitive, Primitive::Polyline { dashed: true, .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_kit_api::interaction::ThemeRole;

    fn mark(space: Space, depth: Depth, primitive: Primitive) -> DrawPrimitive {
        DrawPrimitive {
            space,
            depth,
            role: ThemeRole::Guide,
            handle: None,
            primitive,
            color: None,
        }
    }

    fn triangle(triangles: Vec<[u32; 3]>, colors: Vec<[f32; 3]>) -> Primitive {
        Primitive::Mesh {
            points: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
            triangles,
            colors,
        }
    }

    fn ring() -> Primitive {
        Primitive::Ring {
            center: [0.; 3],
            normal: [0., 0., 1.],
            radius: 0.5,
        }
    }

    #[test]
    fn item_drawings_take_item_and_world_space_but_not_screen_points() {
        let profile = Profile::item(1 << 20);
        let item = mark(Space::ItemMetres, Depth::Tested, ring());
        let world = mark(Space::WorldMetres, Depth::Tested, ring());
        assert_eq!(check(&[item.clone(), world], &profile), Ok(()));
        let screen = mark(Space::LogicalPoints, Depth::Overlay, ring());
        assert_eq!(
            check(&[item.clone(), screen], &profile),
            Err(DrawError::UnsupportedSpace)
        );
        // Tools keep refusing item space: it has no item to place it.
        assert_eq!(
            check(&[item], &Profile::tool(&[])),
            Err(DrawError::UnsupportedSpace)
        );
    }

    #[test]
    fn item_drawings_refuse_handles_nan_and_oversized_labels() {
        let profile = Profile::item(1 << 20);
        let mut handle = mark(Space::ItemMetres, Depth::Tested, ring());
        handle.handle = Some(HandleId(1));
        assert_eq!(check(&[handle], &profile), Err(DrawError::HandleRefused));
        let nan = mark(
            Space::ItemMetres,
            Depth::Tested,
            Primitive::Line {
                start: [f64::NAN, 0., 0.],
                end: [1., 0., 0.],
            },
        );
        assert_eq!(check(&[nan], &profile), Err(DrawError::InvalidPrimitive));
        let label = |text: String| {
            mark(
                Space::ItemMetres,
                Depth::Overlay,
                Primitive::Label {
                    position: [0.; 3],
                    text,
                },
            )
        };
        assert_eq!(check(&[label("Cutter".into())], &profile), Ok(()));
        assert_eq!(
            check(&[label("x".repeat(MAX_LABEL_BYTES + 1))], &profile),
            Err(DrawError::Limit)
        );
        let mut tested = label("Cutter".into());
        tested.depth = Depth::Tested;
        assert_eq!(check(&[tested], &profile), Err(DrawError::UnsupportedDepth));
    }

    #[test]
    fn the_byte_budget_counts_points_not_primitives() {
        let line = mark(
            Space::ItemMetres,
            Depth::Tested,
            Primitive::Line {
                start: [0.; 3],
                end: [1., 0., 0.],
            },
        );
        // Many more than a tool's 128 primitives, inside a byte budget.
        let many = vec![line; 1_000];
        assert_eq!(check(&many, &Profile::item(byte_size(&many))), Ok(()));
        assert_eq!(
            check(&many, &Profile::item(byte_size(&many) - 1)),
            Err(DrawError::Limit)
        );
        assert_eq!(check(&many, &Profile::tool(&[])), Err(DrawError::Limit));
    }

    #[test]
    fn a_polyline_is_one_primitive_with_its_sides_and_closing_side() {
        let points = vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.]];
        let open = Primitive::Polyline {
            points: points.clone(),
            closed: false,
            dashed: true,
        };
        assert_eq!(segments(&open).len(), 2);
        assert!(dashed(&open));
        let closed = Primitive::Polyline {
            points,
            closed: true,
            dashed: false,
        };
        assert_eq!(
            segments(&closed).last(),
            Some(&[[1., 1., 0.], [0., 0., 0.]])
        );
        let single = Primitive::Polyline {
            points: vec![[0.; 3]],
            closed: false,
            dashed: false,
        };
        assert_eq!(
            check(
                &[mark(Space::ItemMetres, Depth::Tested, single)],
                &Profile::item(1 << 20)
            ),
            Err(DrawError::InvalidPrimitive)
        );
    }

    #[test]
    fn widget_canvases_keep_their_flat_overlay_rules() {
        let profile = Profile::widget();
        let line = Primitive::Line {
            start: [0., 0., 0.],
            end: [10., 10., 0.],
        };
        assert_eq!(
            check(
                &[mark(Space::LogicalPoints, Depth::Overlay, line.clone())],
                &profile
            ),
            Ok(())
        );
        assert_eq!(
            check(
                &[mark(Space::LogicalPoints, Depth::Tested, line.clone())],
                &profile
            ),
            Err(DrawError::UnsupportedDepth)
        );
        assert_eq!(
            check(&[mark(Space::WorldMetres, Depth::Overlay, line)], &profile),
            Err(DrawError::UnsupportedSpace)
        );
    }

    #[test]
    fn a_preview_mesh_is_checked_whole_and_only_items_take_one() {
        let profile = Profile::item(1 << 20);
        let ok = mark(
            Space::ItemMetres,
            Depth::Tested,
            triangle(vec![[0, 1, 2]], vec![]),
        );
        assert_eq!(check(std::slice::from_ref(&ok), &profile), Ok(()));
        assert!(segments(&ok.primitive).is_empty());
        let coloured = triangle(vec![[0, 1, 2]], vec![[1., 0., 0.]; 3]);
        assert_eq!(
            check(
                &[mark(Space::ItemMetres, Depth::Tested, coloured)],
                &profile
            ),
            Ok(())
        );
        for bad in [
            triangle(vec![], vec![]),
            triangle(vec![[0, 1, 3]], vec![]),
            triangle(vec![[0, 1, 2]], vec![[1., 0., 0.]]),
            triangle(vec![[0, 1, 2]], vec![[2., 0., 0.]; 3]),
        ] {
            assert_eq!(
                check(&[mark(Space::ItemMetres, Depth::Tested, bad)], &profile),
                Err(DrawError::InvalidPrimitive)
            );
        }
        let mut overlay = ok.clone();
        overlay.depth = Depth::Overlay;
        assert_eq!(
            check(&[overlay], &profile),
            Err(DrawError::UnsupportedDepth)
        );
        let mut world = ok.clone();
        world.space = Space::WorldMetres;
        assert_eq!(
            check(&[world.clone()], &Profile::tool(&[])),
            Err(DrawError::MeshRefused)
        );
        // Points 72 B, one triangle 12 B, on top of the primitive's 64 B.
        assert_eq!(byte_size(&[ok]), 64 + 72 + 12);
    }

    #[test]
    fn only_item_drawings_take_a_colour_of_their_own_and_it_must_be_srgb() {
        let mut red = mark(Space::ItemMetres, Depth::Tested, ring());
        red.color = Some([1., 0., 0.]);
        assert_eq!(
            check(std::slice::from_ref(&red), &Profile::item(1 << 20)),
            Ok(())
        );
        let mut bright = red.clone();
        bright.color = Some([1.5, 0., 0.]);
        assert_eq!(
            check(&[bright], &Profile::item(1 << 20)),
            Err(DrawError::InvalidPrimitive)
        );
        let mut nan = red.clone();
        nan.color = Some([f32::NAN, 0., 0.]);
        assert_eq!(
            check(&[nan], &Profile::item(1 << 20)),
            Err(DrawError::InvalidPrimitive)
        );
        red.space = Space::WorldMetres;
        assert_eq!(
            check(std::slice::from_ref(&red), &Profile::tool(&[])),
            Err(DrawError::ColorRefused)
        );
        let mut flat = mark(Space::LogicalPoints, Depth::Overlay, ring());
        flat.color = Some([0., 0., 1.]);
        assert_eq!(
            check(&[flat], &Profile::widget()),
            Err(DrawError::ColorRefused)
        );
    }

    fn surface(shader: Option<&str>, params: Vec<f32>) -> Primitive {
        Primitive::Sdf {
            shader_id: "tree".into(),
            shader: shader.map(str::to_owned),
            params,
            params_packet: None,
            bounds: [[-1.; 3], [1.; 3]],
        }
    }

    #[test]
    fn a_surface_is_only_for_item_drawings_in_item_space_and_tested() {
        let ok = mark(
            Space::ItemMetres,
            Depth::Tested,
            surface(Some("fn x() {}"), vec![0.; 4]),
        );
        assert_eq!(
            check(std::slice::from_ref(&ok), &Profile::item(1 << 20)),
            Ok(())
        );
        // A tool's guides take no item space; in world space a surface is
        // refused all the same.
        let mut world = ok.clone();
        world.space = Space::WorldMetres;
        assert_eq!(
            check(&[world], &Profile::tool(&[])),
            Err(DrawError::SurfaceRefused)
        );
        for (space, depth) in [
            (Space::WorldMetres, Depth::Tested),
            (Space::ItemMetres, Depth::Overlay),
        ] {
            let off = mark(space, depth, surface(Some("fn x() {}"), Vec::new()));
            assert_eq!(
                check(&[off], &Profile::item(1 << 20)),
                Err(DrawError::SurfaceRefused)
            );
        }
        let unknown = mark(Space::ItemMetres, Depth::Tested, surface(None, Vec::new()));
        assert_eq!(
            check(&[unknown], &Profile::item(1 << 20)),
            Err(DrawError::UnknownShader)
        );
    }

    #[test]
    fn a_surface_needs_whole_vec4s_of_finite_numbers_and_an_ordered_box() {
        let bad = |primitive| {
            check(
                &[mark(Space::ItemMetres, Depth::Tested, primitive)],
                &Profile::item(1 << 20),
            )
        };
        let text = Some("fn x() {}");
        assert_eq!(
            bad(surface(text, vec![0.; 3])),
            Err(DrawError::InvalidPrimitive)
        );
        assert_eq!(
            bad(surface(text, vec![f32::NAN, 0., 0., 0.])),
            Err(DrawError::InvalidPrimitive)
        );
        assert_eq!(
            bad(surface(Some("  "), Vec::new())),
            Err(DrawError::InvalidPrimitive)
        );
        let mut flipped = surface(text, Vec::new());
        if let Primitive::Sdf { bounds, .. } = &mut flipped {
            *bounds = [[1.; 3], [0.; 3]];
        }
        assert_eq!(bad(flipped), Err(DrawError::InvalidPrimitive));
        let mut unread = surface(text, Vec::new());
        if let Primitive::Sdf { params_packet, .. } = &mut unread {
            *params_packet = Some([0, 4]);
        }
        assert_eq!(
            bad(unread),
            Err(DrawError::InvalidPrimitive),
            "the host reads it first"
        );
        let long = "x".repeat(MAX_SHADER_BYTES + 1);
        assert_eq!(bad(surface(Some(&long), Vec::new())), Err(DrawError::Limit));
    }

    #[test]
    fn a_surfaces_text_and_numbers_count_outside_the_items_budget() {
        let big = mark(
            Space::ItemMetres,
            Depth::Tested,
            surface(Some("fn x() {}"), vec![0.; 1 << 20]),
        );
        let list = std::slice::from_ref(&big);
        assert_eq!(byte_size(list), 64);
        assert_eq!(surface_bytes(list), 9 + (4 << 20));
        assert_eq!(check(list, &Profile::item(1 << 20)), Ok(()));
    }
}
