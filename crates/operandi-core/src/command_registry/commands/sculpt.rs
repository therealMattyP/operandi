//! Sculpt commands (one section of `COMMANDS`, in table order).
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    // ---------------------------------------------------------- sculpt
    script("sculpt.smooth", Sculpt, "Starts the Smooth sculpt brush.").tool(),
    script("sculpt.push", Sculpt, "Starts the Push sculpt brush.").tool(),
    script("sculpt.inflate", Sculpt, "Starts the Inflate sculpt brush.").tool(),
    script("sculpt.move", Sculpt, "Starts the Move sculpt brush.").tool(),
    script("sculpt.fold", Sculpt, "Starts the Fold sculpt brush.").tool(),
    script("sculpt.clay", Sculpt, "Starts the Clay sculpt brush.").tool(),
    script("sculpt.smudge", Sculpt, "Starts the Smudge sculpt brush.").tool(),
    script("sculpt.carve", Sculpt, "Starts the Carve sculpt brush.").tool(),
    script("sculpt.scar", Sculpt, "Starts the Scar sculpt brush.").tool(),
    script("sculpt.flatten", Sculpt, "Starts the Flatten sculpt brush.").tool(),
    script("sculpt.tangentPinch", Sculpt, "Starts the Tangent Pinch sculpt brush.").tool(),
    script("sculpt.centerPinch", Sculpt, "Starts the Center Pinch sculpt brush.").tool(),
    script("sculpt.emboss", Sculpt, "Starts the Emboss sculpt brush.").tool(),
    script("sculpt.shrink", Sculpt, "Starts the Attenuate sculpt brush.").tool(),
    script("sculpt.spin", Sculpt, "Starts the Spin sculpt brush.").tool(),
    script("sculpt.vmapPaint", Sculpt, "Starts the Paint Vertex Map Tool.").tool(),
    script("sculpt.vmapSmooth", Sculpt, "Starts the Smooth Vertex Map Tool.").tool(),
    script("sculpt.vmapScale", Sculpt, "Starts the Scale Down Vertex Map Tool.").tool(),
    script("sculpt.vmapErase", Sculpt, "Starts the Erase Vertex Map Tool.").tool(),
    script("sculpt.vmapSetVal", Sculpt, "Starts the Set Value Vertex Map Tool.").tool(),
    script("vertMap.new", Sculpt, "Adds a vertex map (type weight, uv, rgb, rgba, morf for a relative morph or spot for an absolute morph) to the active meshes and selects it.")
        .headless(
            "Add a weight map to the active meshes and select it (the one the Vertex Map Tools and the Vertex Map falloff use), or with type uv a UV map to the active mesh that becomes its selected UV map; one undo step.",
            &[
            jreq("name", "string", "The new map's name."),
            jopt(
                "type",
                "string",
                "\"weight\" (the default), \"uv\" (also \"txuv\"), \"morf\" (a relative morph, starts empty) or \"spot\" (an absolute morph, starts at the points' own positions, or empty with init false; MRF-11). A new morph becomes the picked morph. \"rgb\" or \"rgba\" makes a colour map, which becomes the picked colour map (CLR-01).",
            ),
            jopt(
                "init",
                "boolean",
                "Give points a starting value: value for a weight map (0 when left out), color for a colour map (light grey when left out), their own position for an absolute morph. It goes on the current mode's selected points, or the points of its selected edges or polygons, and the others get no value; a selection on one active mesh limits them all. With nothing selected, and in Items and Materials mode, every point gets it, but in the component modes not a point only hidden or locked polygons use. false leaves the map empty. A relative morph always starts empty. Default: an absolute morph gets its values; other maps only when value or color is given.",
            ),
            jopt("color", "string", "For type rgb or rgba: the colour the points start with (see init), \"r g b\" or \"r g b a\" (rgba, alpha 1 when left out), linear, e.g. \"0.2 0.4 0.6\". Ignored for other types."),
            jopt("value", "number", "The weight the points start with (see init), e.g. 0.5."),
        ],
        )
        .args(&[
            arg("name", TEXT, N),
            opt("type", ArgType::Choice(&["weight", "uv", "txuv", "morf", "spot", "rgb", "rgba"]), N, Some("weight")),
            opt("init", BOOL, N, Some("false")),
            opt("color", TEXT, N, None),
            opt("value", FLOAT, N, None),
        ])
        .undo()
        .example("vertMap.new Mask weight true value:0.5"),
    script("select.vertexMap", Sculpt, "Selects the weight map the Vertex Map Tools and falloff use, picks morph maps (type morf) or a colour map (type rgb).")
        .headless(
            "Select the weight map the Vertex Map Tools and the Vertex Map falloff use (one at a time).",
            &[
            jopt("name", "string", "The map's name; left out selects none."),
            jopt("type", "string", "\"weight\" (default) or \"wght\"; \"morf\" or \"spot\" picks morph maps: set picks only this one, add adds it after the picked ones (edits go to the first), remove takes it out; no name picks none (MRF-13). \"rgb\" or \"rgba\" picks the colour map that colour edits write and the Vertex Map style shows, one at a time (CLR-10)."),
            jopt(
                "mode",
                "string",
                "\"set\" (default) or \"add\" select it; \"remove\" selects none.",
            ),
        ],
        )
        .args(&[
            opt("name", TEXT, N, None),
            opt("type", ArgType::Choice(&["weight", "wght", "morf", "spot", "rgb", "rgba"]), N, Some("weight")),
            opt("mode", ArgType::Choice(&["set", "add", "remove"]), N, Some("set")),
        ])
        .example("select.vertexMap Mask weight set").ui(),
    script("operandi.vertexMap.query", Sculpt, "Reads the picked weight, morph, colour and UV maps as JSON.")
        .on_editor(
            "Read the vertex maps edits go to as JSON: weight (a name or null), morphs and colors (lists, the first picked is the one edits write), item (the mesh read) and uv (that mesh's current UV map, or null). Weight, morph and colour maps are picked by name for every mesh, so a mesh may not have them.",
            &[jopt("item", "integer", "The mesh whose UV map to read; the active one when left out.")],
            crate::state_query::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.vertexMap.query"),
    script("operandi.colorMap.clamp", Modeling, "Clamp the picked colour map: components above cutoff become cutoff (WX-10).")
        .headless(
            "Lower every component of the picked colour map that is above cutoff to cutoff. With nothing selected it acts on every point and on every corner that has a colour of its own; selected polygons limit it to their points and their own corners; selected points or edges to the points alone. One undo step.",
            &[
                jreq("cutoff", "number", "The highest component left (1 = full)."),
            ],
        )
        .args(&[arg("cutoff", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.colorMap.clamp 0.4"),
    script("operandi.colorMap.jitter", Modeling, "Jitter the picked colour map: add a random offset to each component (WX-30).")
        .headless(
            "Add to each component of the picked colour map its own random offset, anywhere from -amount to amount. With nothing selected it acts on every point and on every corner that has a colour of its own; selected polygons limit it to their points and their own corners; selected points or edges to the points alone. Points with no colour stay empty. One undo step.",
            &[
                jreq("amount", "number", "The largest offset (0.1 = 10 %)."),
                jopt("seed", "number", "A whole number; the same seed gives the same offsets. Left out, every run is different."),
            ],
        )
        .args(&[arg("amount", FLOAT, N), opt("seed", INT, N, None)])
        .undo()
        .operandi()
        .example("operandi.colorMap.jitter 0.1"),
    script("operandi.colorMap.quantize", Modeling, "Quantize the picked colour map: round each component to a multiple of amount (WX-20).")
        .headless(
            "Round every component of the picked colour map to the nearest multiple of amount, halves up. With nothing selected it acts on every point and on every corner that has a colour of its own; selected polygons limit it to their points and their own corners; selected points or edges to the points alone. One undo step.",
            &[
                jreq("amount", "number", "The step between components, above 0."),
            ],
        )
        .args(&[arg("amount", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.colorMap.quantize 0.25"),
    script("operandi.colorMap.setValue", Modeling, "Set Value on the picked colour map: one component, on the selection or on every point (CLR-30).")
        .headless(
            "Set one component of the picked colour map (select.vertexMap type:rgb) on the active meshes: the selected points, or the selected edges' or polygons' points, or every point when nothing is selected. The other components become 0 where a point had no value; corners of those points with a colour of their own get the component too. One undo step.",
            &[
                jreq("component", "number", "0 (R), 1 (G), 2 (B) or 3 (A, RGBA maps only)."),
                jreq("value", "number", "The component's new value, 1 = full."),
            ],
        )
        .args(&[arg("component", FLOAT, N), arg("value", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.colorMap.setValue 0 0.5"),
    script("operandi.colorMap.smooth", Modeling, "Smooth the picked RGB map across the points' edges (WX-143).")
        .headless(
            "Blend each point's colour in the picked RGB map with the points it shares an edge with, count times. Selected points only, or every point when nothing is selected. A point's corner colours are averaged in and replaced by the result; points with no colour get one. RGBA maps are refused. One undo step.",
            &[
                jopt("amount", "number", "How strongly the neighbours count (1 = 100 %, default 0)."),
                jopt("count", "number", "How many passes (default 3)."),
            ],
        )
        .args(&[opt("amount", FLOAT, N, Some("0")), opt("count", INT, N, Some("3"))])
        .undo()
        .operandi()
        .example("operandi.colorMap.smooth 0.5 3"),
    script("operandi.colorMap.unify", Modeling, "Unify the picked colour map: corner colours close to their point's colour go (WX-50).")
        .headless(
            "Remove each corner colour of the picked colour map whose components are all within cutoff of its point's colour, so the point's colour shows there. Selected polygons only, or every polygon when nothing is selected; refused with points or edges selected. A point with no colour keeps its corners. One undo step.",
            &[
                jopt("cutoff", "number", "The largest difference removed (default 1)."),
            ],
        )
        .args(&[opt("cutoff", FLOAT, N, Some("1"))])
        .undo()
        .operandi()
        .example("operandi.colorMap.unify 0.1"),
    script("operandi.morph.apply", Modeling, "Apply Morph: adds a share of a morph map to the base mesh, or to the picked morph (MRF-30).")
        .headless(
            "Add amount times morph source to every active mesh that has it: into the picked morph where the mesh has one, else into the base points. The source map is unchanged; one undo step.",
            &[
                jreq("source", "string", "The morph map to apply."),
                jreq("amount", "number", "1 = 100 %; may be negative or past 1."),
            ],
        )
        .args(&[arg("source", TEXT, N), arg("amount", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.morph.apply Smile 0.5"),
    script("morph.push", Modeling, "Morph Push: moves the picked morph's points along the mesh's normals (MCG-01).")
        .headless(
            "Add distance times each point's base normal to the picked morph, on every active mesh that has it. Selected points, or the points of selected edges or polygons, only; every point when nothing is selected. The base mesh stays. One undo step.",
            &[
                jopt("distance", "number", "Meters outward (default 0); negative pushes inward."),
                jopt("absolute", "boolean", "Replace the stored move instead of adding to it (default false)."),
                jopt("pushExisting", "boolean", "Push along the move a point already has, where it has one (default false)."),
                jopt("angleCorrection", "boolean", "Push a point farther where polygons meet at an angle: 1.73 times at a box corner (default false)."),
            ],
        )
        .args(&[
            opt("distance", FLOAT, N, Some("0")),
            opt("absolute", BOOL, N, Some("false")),
            opt("pushExisting", BOOL, N, Some("false")),
            opt("angleCorrection", BOOL, N, Some("false")),
        ])
        .undo()
        .example("morph.push 0.1"),
    script("operandi.morph.mirror", Modeling, "Mirror a morph map across the symmetry plane (MRF-34).")
        .headless(
            "Write each point's morph value, reflected across the symmetry plane, to its mirror partner on every active mesh with morph source. Selected points are the sources; with none selected the + side wins. Needs Symmetry on. One undo step.",
            &[
                jreq("source", "string", "The morph map to mirror."),
                jopt("dest", "string", "The map to write into: the source (default), another morph of the same kind, or a new name."),
            ],
        )
        .args(&[arg("source", TEXT, N), opt("dest", TEXT, N, None)])
        .undo()
        .operandi()
        .example("operandi.morph.mirror Smile"),
    script("operandi.morph.setValue", Modeling, "Set Value on the picked morph map: one component of the selected points (MRF-18).")
        .headless(
            "Set one component of the picked morph on the selected points of the active meshes. Relative: the other components become 0 where a point had no value; absolute: the other two are kept. One undo step.",
            &[
                jreq("axis", "number", "0 (X), 1 (Y) or 2 (Z)."),
                jreq("value", "number", "The component's new value."),
            ],
        )
        .args(&[arg("axis", FLOAT, N), arg("value", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.morph.setValue 1 0.25"),
    script("operandi.weightMap.clamp", Modeling, "Clamp the selected weight map: values above cutoff become cutoff (WX-10).")
        .headless(
            "Lower every value of the selected weight map that is above cutoff to cutoff. Lower values, negatives included, are left. Selected points only, or every point when nothing is selected; points with no value stay empty. One undo step.",
            &[jreq("cutoff", "number", "The highest value left (1 = 100 %).")],
        )
        .args(&[arg("cutoff", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.weightMap.clamp 0.4"),
    script("operandi.weightMap.cull", Modeling, "Cull the selected weight map: values below cutoff are removed (WX-40).")
        .headless(
            "Remove every value of the selected weight map that is below cutoff, so those points have none. hollow keeps the ones joined by an edge to a kept value, as a one-point ring. Selected points only, or every point when nothing is selected. One undo step.",
            &[
                jreq("cutoff", "number", "The lowest value kept (1 = 100 %)."),
                jopt("hollow", "boolean", "Keep a one-point ring of low values round the kept ones (default false)."),
            ],
        )
        .args(&[arg("cutoff", FLOAT, N), opt("hollow", BOOL, N, Some("false"))])
        .undo()
        .operandi()
        .example("operandi.weightMap.cull 0.4 hollow:true"),
    script("operandi.weightMap.falloff", Modeling, "Falloff Weight: fills a weight map from the selected points outwards (WX-130).")
        .headless(
            "Write weight map name on the active meshes, making it when it is new: 1 at the selected points, falling evenly to 0 at radius from the nearest of them. connectivity measures along the mesh's edges, so only joined points are reached, and stores 0 on the first points past radius; off, distance is straight. The map keeps no other values. With nothing selected every point gets 1. Selects the map. One undo step.",
            &[
                jopt("name", "string", "The weight map written (default \"Weight\")."),
                jopt("radius", "number", "Where the weight reaches 0, in metres (default 0.1)."),
                jopt("connectivity", "boolean", "Measure along edges (default true) or straight."),
            ],
        )
        .args(&[
            opt("name", TEXT, N, None),
            opt("radius", FLOAT, N, None),
            opt("connectivity", BOOL, N, None),
        ])
        .undo()
        .operandi()
        .example("operandi.weightMap.falloff Mask 0.5"),
    script("operandi.weightMap.jitter", Modeling, "Jitter the selected weight map: add a random offset to each value (WX-30).")
        .headless(
            "Add to each value of the selected weight map its own random offset, anywhere from -amount to amount. Selected points only, or every point when nothing is selected; points with no value stay empty. One undo step.",
            &[
                jreq("amount", "number", "The largest offset (0.1 = 10 %)."),
                jopt("seed", "number", "A whole number; the same seed gives the same offsets. Left out, every run is different."),
            ],
        )
        .args(&[arg("amount", FLOAT, N), opt("seed", INT, N, None)])
        .undo()
        .operandi()
        .example("operandi.weightMap.jitter 0.1"),
    script("operandi.weightMap.math", Modeling, "Vertex Map Math: combines two scaled maps into a weight map (WX-60).")
        .headless(
            "Combine aScale x (A + aOffset) and bScale x (B + bOffset) by operation, and blend the result into weight map destination by amount, wherever A or B has a value; a source with no value on a point counts as 0 there. A point where divide would divide by zero keeps its value. Selected points only, or every point when nothing is selected; other values stay. The destination must exist. One undo step.",
            &[
                jreq("destination", "string", "The weight map written."),
                jopt("operation", "string", "\"add\" (default), \"multiply\", \"average\", \"subtract\" (A - B) or \"divide\" (A / B); all but add need bMap."),
                jopt("amount", "number", "How much of the result replaces the old value, 1 = 100 % (default 1)."),
                jreq("aMap", "string", "The first source map."),
                jopt("aType", "string", "\"weight\" (default) or \"morf\" (a relative morph)."),
                jopt("aMode", "string", "How a morph gives one number: \"direct\" (X, the default), \"component\", \"magnitude\", \"maximum\" or \"minimum\"."),
                jopt("aIndex", "number", "The component for \"component\": 0 (X, the default), 1 (Y) or 2 (Z)."),
                jopt("aScale", "number", "1 = 100 % (default 1)."),
                jopt("aOffset", "number", "Added to the value before the scale (default 0)."),
                jopt("bMap", "string", "The second source map; left out, only the first is used."),
                jopt("bType", "string", "\"weight\" (default) or \"morf\" (a relative morph)."),
                jopt("bMode", "string", "How a morph gives one number: \"direct\" (X, the default), \"component\", \"magnitude\", \"maximum\" or \"minimum\"."),
                jopt("bIndex", "number", "The component for \"component\": 0 (X, the default), 1 (Y) or 2 (Z)."),
                jopt("bScale", "number", "1 = 100 % (default 1)."),
                jopt("bOffset", "number", "Added to the value before the scale (default 0)."),
            ],
        )
        .args(&[
            arg("destination", TEXT, N),
            opt("operation", ArgType::Choice(&["add", "multiply", "average", "subtract", "divide"]), N, Some("add")),
            opt("amount", FLOAT, N, Some("1")),
            arg("aMap", TEXT, N),
            opt("aType", ArgType::Choice(&["weight", "morf"]), N, Some("weight")),
            opt("aMode", ArgType::Choice(&["direct", "component", "magnitude", "maximum", "minimum"]), N, Some("direct")),
            opt("aIndex", INT, N, Some("0")),
            opt("aScale", FLOAT, N, Some("1")),
            opt("aOffset", FLOAT, N, Some("0")),
            opt("bMap", TEXT, N, None),
            opt("bType", ArgType::Choice(&["weight", "morf"]), N, Some("weight")),
            opt("bMode", ArgType::Choice(&["direct", "component", "magnitude", "maximum", "minimum"]), N, Some("direct")),
            opt("bIndex", INT, N, Some("0")),
            opt("bScale", FLOAT, N, Some("1")),
            opt("bOffset", FLOAT, N, Some("0")),
        ])
        .undo()
        .operandi()
        .example("operandi.weightMap.math Mask multiply aMap:Height bMap:Noise"),
    script("operandi.weightMap.mirror", Modeling, "Mirror a weight map across the symmetry plane (WX-100).")
        .headless(
            "Copy the values of weight map source across the symmetry plane on every active mesh that has it. Into the same map the + side wins where both sides have a value; into another map the whole source is reflected and stays as it is. With points selected only their mirror partners are written. Other values of the destination are kept. Needs Symmetry on. One undo step.",
            &[
                jreq("source", "string", "The weight map to mirror."),
                jopt("dest", "string", "The weight map to write into: the source (default), another one, or a new name."),
            ],
        )
        .args(&[arg("source", TEXT, N), opt("dest", TEXT, N, None)])
        .undo()
        .operandi()
        .example("operandi.weightMap.mirror Mask"),
    script("operandi.weightMap.normalize", Modeling, "Normalize the selected weight map: spread its values from min to max (WX-70).")
        .headless(
            "Remap the selected weight map's values in proportion so the lowest becomes min and the highest max. With points selected, only they are measured and changed. When all the values are equal they become max. One undo step.",
            &[
                jopt("min", "number", "The new lowest value (default -1 = -100 %)."),
                jopt("max", "number", "The new highest value (default 1 = 100 %)."),
            ],
        )
        .args(&[opt("min", FLOAT, N, Some("-1")), opt("max", FLOAT, N, Some("1"))])
        .undo()
        .operandi()
        .example("operandi.weightMap.normalize 0 1"),
    script("operandi.weightMap.quantize", Modeling, "Quantize the selected weight map: round values to multiples of amount (WX-20).")
        .headless(
            "Round every value of the selected weight map to the nearest multiple of amount. Selected points only, or every point when nothing is selected; points with no value stay empty. One undo step.",
            &[jreq("amount", "number", "The step size, above 0 (0.25 = 25 %).")],
        )
        .args(&[arg("amount", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.weightMap.quantize 0.25"),
    script("operandi.weightMap.setVertex", Modeling, "Set one point's value in a weight map (WX-110).")
        .headless(
            "Set point number point of the active mesh to value in weight map name. A map or point the mesh doesn't have is left alone, without an error. One undo step.",
            &[
                jreq("name", "string", "The weight map."),
                jreq("point", "number", "The point's number, from 0."),
                jreq("value", "number", "The new value (1 = 100 %)."),
            ],
        )
        .args(&[arg("name", TEXT, N), arg("point", INT, N), arg("value", FLOAT, N)])
        .undo()
        .operandi()
        .example("operandi.weightMap.setVertex Mask 3 0.25"),
    script("operandi.weightMap.smooth", Modeling, "Smooth the selected weight map across the points' edges (WX-80).")
        .headless(
            "Blend each point's value in the selected weight map with the points it shares an edge with, count times. Selected points only, or every point when nothing is selected; a point with no value counts as 0 and gets one. Amount 0 changes nothing. One undo step.",
            &[
                jopt("amount", "number", "How strongly the neighbours pull, 1 = 100 % (default 0)."),
                jopt("count", "number", "How many passes (default 3)."),
            ],
        )
        .args(&[opt("amount", FLOAT, N, Some("0")), opt("count", INT, N, Some("3"))])
        .undo()
        .operandi()
        .example("operandi.weightMap.smooth 0.5 3"),
    script("sculpt.liveWeightEdit", Sculpt, "Updates what a weight map drives during a stroke.")
        .args(&[opt("live", BOOL, N, None)])
        .example("sculpt.liveWeightEdit live:false").ui(),
    script("brush.smooth", Sculpt, "Gives the sculpt brush a smooth tip.").ui(),
    script("brush.hard", Sculpt, "Gives the sculpt brush a hard tip.").ui(),
    script("sculpt.borderLock", Sculpt, "Locks mesh borders while sculpting (toggles when bare).")
        .args(&[opt("state", ON_OFF_QUERY, N, None)])
        .query()
        .example("sculpt.borderLock ?"),
    script("sculpt.cornerLock", Sculpt, "Locks mesh corners while sculpting (toggles when bare).")
        .args(&[opt("state", ON_OFF_QUERY, N, None)])
        .query()
        .example("sculpt.cornerLock ?"),
    script("operandi.sculpt.hud", Sculpt, "Shows or hides the Sculpt HUD in the 3D view; bare toggles.")
        .operandi()
        .args(&[opt("on", BOOL, N, None)])
        .example("operandi.sculpt.hud on:true")
        .ui(),
];
