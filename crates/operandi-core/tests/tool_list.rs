//! `Tool::ALL` must list every built-in tool exactly once. The match below has no
//! wildcard, so adding a `Tool` variant breaks the build until it is listed.
use operandi_core::Tool;

fn position(tool: Tool) -> usize {
    match tool {
        Tool::Box => 0,
        Tool::Sphere => 1,
        Tool::Cylinder => 2,
        Tool::Bevel => 3,
        Tool::TwistBevel => 4,
        Tool::Chamfer => 5,
        Tool::PolyHaul => 6,
        Tool::SketchExtrude => 7,
        Tool::Extrude => 8,
        Tool::SmoothShift => 9,
        Tool::Thicken => 10,
        Tool::Transform => 11,
        Tool::Move => 12,
        Tool::Rotate => 13,
        Tool::Scale => 14,
        Tool::EdgeExtend => 15,
        Tool::EdgeExtrude => 16,
        Tool::EdgeSlide => 17,
        Tool::EdgeCrease => 18,
        Tool::EdgeBevel => 19,
        Tool::EdgeChamfer => 20,
        Tool::EdgeRelax => 21,
        Tool::VertexCreate => 22,
        Tool::VertexBevel => 23,
        Tool::VertexExtrude => 24,
        Tool::VertexMerge => 25,
        Tool::VertexTear => 26,
        Tool::VertexSlide => 27,
        Tool::Tweak => 28,
        Tool::Push => 29,
        Tool::Smooth => 30,
        Tool::Jitter => 31,
        Tool::Quantize => 32,
        Tool::RadialAlign => 33,
        Tool::LinearAlign => 34,
        Tool::Bend => 35,
        Tool::LoopSlice => 36,
        Tool::EdgeSlice => 37,
        Tool::PolygonSlice => 38,
        Tool::Inset => 39,
        Tool::Shift => 40,
        Tool::SmartInset => 41,
        Tool::CurveSlice => 42,
        Tool::PenSlice => 43,
        Tool::PrimitiveSlice => 44,
        Tool::AxisSlice => 45,
        Tool::Contour => 46,
        Tool::Mirror => 47,
        Tool::Lathe => 48,
        Tool::Clone => 49,
        Tool::Array => 50,
        Tool::RadialArray => 51,
        Tool::CurveExtrude => 52,
        Tool::CurveClone => 53,
        Tool::ScatterClone => 54,
        Tool::Symmetrize => 55,
        Tool::UvProject => 57,
        Tool::UvViewProject => 58,
        Tool::UvUnwrap => 59,
        Tool::UvRelax => 60,
        Tool::UvPelt => 61,
        Tool::UvPeeler => 62,
        Tool::UvBoxTransform => 63,
        Tool::SymmetryTool => 56,
        Tool::VertexColor => 64,
        // Tools of the kits that are on are registered, never listed.
        Tool::Kit(_) => unreachable!(),
    }
}

#[test]
fn all_lists_every_tool() {
    for (index, &tool) in Tool::ALL.iter().enumerate() {
        assert_eq!(position(tool), index, "{}", tool.label());
    }
}
