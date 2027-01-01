//! How LXO files write the choices of Mesh Operations (LMO-07): as the
//! words here or, for some, as the word's place in its list. Measured from
//! the outside (project spec meshops-full-pass-2026-12-16); most lists are
//! in the order of Operandi's own choices, and [`elsewhere`] has the rest.

/// One setting's words: its name, the operations it is for (none = every
/// one that has it) and the words in order.
type Words = (&'static str, &'static [&'static str], &'static str);

#[rustfmt::skip]
const WORDS: &[Words] = &[
    ("GrowMethod", &[], "gradient linear lineargradient"),
    ("GrowShrink", &[], "Shrink Grow"),
    ("HighOrLow", &[], "High Low"),
    ("IncludeAlpha", &[], "RGB RGBA"),
    ("MapType", &[], "Weight UVSeam UV_Seam RGB RGBA"),
    ("WeightingType", &[], "poly vertex"),
    ("axis", &["curveBoolean.meshop.item"], "auto x y z"),
    ("axis", &["uvflip.meshop.item"], "u v"),
    ("axis", &["uv.pelt.item", "uv.unwrap.item"], "x y z"),
    ("axis", &["axisDrill.meshop.item"], "x y z auto"),
    ("axis", &["radial.array.item", "radial.sweep.item", "scatter.clone.item"], "x y z custom"),
    ("axis", &["curve.slice.item", "pen.slice.item", "prim.slice.item"], "x y z custom actionAxis"),
    ("boundary", &["subdivide.tool.item"], "smooth crease creaseEdges"),
    ("boundary", &["uv.pelt.item", "uv.relax.item"], "smooth locked maintain straight"),
    ("capBottom", &[], "none single quads radial"),
    ("capMode", &[], "none start end both"),
    ("capTop", &[], "none single quads radial"),
    ("connectedVerts", &[], "poly vertex"),
    ("crvType", &[], "polyline spline bezier bspline"),
    ("direction", &[], "PositiveToNegative NegativeToPositive"),
    ("edgeEnd", &[], "profile triangleFan"),
    ("edges", &[], "inner outer"),
    ("ends", &[], "polar quads"),
    ("face", &[], "face polyline"),
    ("falloffAveraged", &[], "vertex polygon averaged"),
    ("falloffMode", &[], "linear easeIn easeOut smooth"),
    ("falloffType", &[], "none before after"),
    ("from", &[], "curve bezier BSpline"),
    ("frot", &[], "axis frot trig"),
    ("gapSide", &[], "center positive negative"),
    ("interpolation", &[], "distance percent"),
    ("justification", &[], "left center right"),
    ("location", &[], "top middle bottom"),
    ("method", &[], "globe qball tess"),
    ("mode", &["poly.extrude.item"], "auto thick shift"),
    ("mode", &["hardedge.meshop.item"], "auto vertex endpoint edge angle polygon boundary uvboundary uvisland"),
    ("mode", &["uv.create.item"], "automatic manual"),
    ("mode", &["pmodel.edgeToCurve.item"], "continuous perEdge"),
    ("mode", &["axisDrill.meshop.item", "solidDrill.meshop.item"], "core tunnel stencil slice"),
    ("mode", &["curve.slice.item", "pen.slice.item", "prim.slice.item"], "core tunnel stencil slice union intersect subtract add"),
    ("mode", &["surfaceConstraint.meshop.item"], "directional halfRay closest"),
    ("mode", &["poly.loopSlice.item"], "free uniform symmetry"),
    ("mode", &["chamfer.edit.item", "edge.bevel.item", "edge.chamfer.item"], "inset width"),
    ("mode", &["edge.bridge.item"], "linear curve smooth"),
    ("mode", &["uv.pelt.item", "uv.unwrap.item"], "lscm abf"),
    ("mode", &["poly.julienne.item"], "number size"),
    ("mode", &["curveBoolean.meshop.item"], "slice union intersect subtract"),
    ("mode", &["uv.relax.item"], "spring lscm adaptive abf"),
    ("mode", &["boolean.meshop.item"], "union intersect subtract add unionAll"),
    ("pinning", &[], "u v"),
    ("pivot", &["curve.extrude.item"], "centercenter lefttop centertop righttop leftcenter rightcenter leftbottom centerbottom rightbottom origin"),
    ("polType", &[], "face subdiv psubdiv"),
    ("polygonTag", &[], "material part smoothingGroup selectionSet"),
    ("polygon_type", &[], "face subd psub"),
    ("proj", &[], "planar cylindrical spherical atlas barycentric atlas2 cubic"),
    ("project", &[], "planar cylindrical spherical current normal"),
    ("ptMode", &[], "pointCount spacingDst exact"),
    ("pushMode", &[], "meshNorm vector curve"),
    ("pushRootMode", &[], "curve mesh"),
    ("rebuildMode", &[], "count distance"),
    ("region", &[], "normalized nearest udim manual tiles polygonTag"),
    ("relaxmode", &[], "spring lscm adaptive abf"),
    ("scalePivot", &[], "center top bottom left right front back"),
    ("select", &["xfrm.push.item"], "averaged selection normalmap"),
    ("seam", &[], "select seamvmap pickvmap"),
    ("searchMode", &[], "closest x y z vector curve"),
    ("sepa", &[], "entire polygon island"),
    ("shape", &["laceGeom"], "circle oval square rectangle custom"),
    ("shape", &["edge.bevel.item", "edge.chamfer.item"], "round square sharp"),
    ("sourceworldaxis", &[], "X Y Z"),
    ("split", &[], "line word char"),
    ("to", &[], "curve bezier BSpline"),
    ("type", &["scatter.clone.item"], "Disc/2D Sphere/3D"),
    ("type", &["curve.diamond.item", "curve.nsided.item", "curve.rectangle.item", "curve.star.item"], "bezier polyline"),
    ("type", &["curve.circle.item", "curve.ellipse.item"], "bezier spline"),
    ("type", &["poly.setType.meshop.item"], "face subd psub"),
    ("type", &["subdivide.tool.item"], "flat smooth sds ccsds"),
    ("type", &["hardedge.meshop.item"], "hard soft"),
    ("type", &["prim.text.item"], "polygon bezier"),
    ("type", &["vertexmaptransfer"], "position weight subvweight texture morph spot rgb rgba normal"),
    ("useInputs", &[], "gradient nogradient both"),
    ("uvs", &["curve.extrude.item", "poly.bevel.item", "poly.extrude.item", "radial.sweep.item"], "none u v"),
    ("uvs", &["laceGeom"], "u v"),
];

/// Whether the list `types` covers operation `op`.
fn covers(types: &[&str], op: &str) -> bool {
    types.is_empty() || types.contains(&op)
}

/// Where Operandi's own list has another order or lacks a choice: the
/// index of `word` there. `None` = same place as in the file's list.
fn elsewhere(op: &str, key: &str, word: &str) -> Option<Option<u32>> {
    match (op, key, word) {
        ("hardedge.meshop.item", "mode", "angle") => Some(Some(1)),
        ("hardedge.meshop.item", "mode", _) => Some(None),
        ("laceGeom", "uvs", "u") => Some(Some(1)),
        ("laceGeom", "uvs", "v") => Some(Some(2)),
        ("radial.sweep.item", "uvs", "none") => Some(None),
        ("radial.sweep.item", "uvs", "u") => Some(Some(0)),
        ("radial.sweep.item", "uvs", "v") => Some(Some(1)),
        ("setvmap.create.item", "MapType", "UVSeam" | "UV_Seam") => Some(None),
        (_, "type", "spline") if op.starts_with("curve.") => Some(Some(3)),
        (_, "type", "polyline") if op.starts_with("curve.") => Some(Some(2)),
        _ => None,
    }
}

/// The words of choice `key` of operation `op`; `None` when it has none
/// (an axis, stored as a plain number).
fn words(op: &str, key: &str) -> Option<impl Iterator<Item = &'static str>> {
    WORDS
        .iter()
        .find(|(k, types, _)| *k == key && covers(types, op))
        .map(|(.., list)| list.split(' '))
}

/// Operandi's index for the choice an LXO file writes as `word`.
pub(super) fn from_word(op: &str, key: &str, word: &str) -> Option<u32> {
    let word = word.replace(' ', "_");
    let place = words(op, key)?.position(|w| w == word)?;
    elsewhere(op, key, &word).unwrap_or(u32::try_from(place).ok())
}

/// Operandi's index for the choice an LXO file writes as number `n`.
pub(super) fn from_number(op: &str, key: &str, n: f64) -> Option<u32> {
    if n < 0. || n.fract() != 0. {
        return None;
    }
    // Only this number of the sweep's Pivot is known (LMO-132).
    if (op, key) == ("curve.extrude.item", "pivot") {
        return (n == 5.).then_some(0);
    }
    let Some(mut list) = words(op, key) else {
        return Some(n as u32);
    };
    let word = list.nth(n as usize)?;
    from_word(op, key, word)
}
