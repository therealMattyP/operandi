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
        Tool::OffsetCut => 22,
        Tool::VertexCreate => 23,
        Tool::VertexBevel => 24,
        Tool::VertexExtrude => 25,
        Tool::VertexMerge => 26,
        Tool::VertexTear => 27,
        Tool::VertexSlide => 28,
        Tool::Tweak => 29,
        Tool::Push => 30,
        Tool::Smooth => 31,
        Tool::Jitter => 32,
        Tool::Quantize => 33,
        Tool::RadialAlign => 34,
        Tool::LinearAlign => 35,
        Tool::Bend => 36,
        Tool::BendBox => 37,
        Tool::LoopSlice => 38,
        Tool::EdgeSlice => 39,
        Tool::PolygonSlice => 40,
        Tool::Inset => 41,
        Tool::Shift => 42,
        Tool::SmartInset => 43,
        Tool::CurveSlice => 44,
        Tool::PenSlice => 45,
        Tool::PrimitiveSlice => 46,
        Tool::AxisSlice => 47,
        Tool::Contour => 48,
        Tool::Mirror => 49,
        Tool::Lathe => 50,
        Tool::Clone => 51,
        Tool::Array => 52,
        Tool::RadialArray => 53,
        Tool::CurveExtrude => 54,
        Tool::CurveClone => 55,
        Tool::ScatterClone => 56,
        Tool::Symmetrize => 57,
        Tool::UvProject => 59,
        Tool::UvViewProject => 60,
        Tool::UvUnwrap => 61,
        Tool::UvRelax => 62,
        Tool::UvPelt => 63,
        Tool::UvPeeler => 64,
        Tool::UvBoxTransform => 65,
        Tool::SymmetryTool => 58,
        Tool::VertexColor => 66,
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
