//! Text as a Mesh Stack op (`prim.text.item`, TYPE-IDS.md): the Text
//! tool's flat letter polygons (`text_geometry`, TXT-xx) added to the
//! op's input, with the tool's values.
//!
//! Provisional (MOQ-49): Vertical Location and Horizontal Justification
//! are stored by position in the tool's order (Top, Middle, Bottom; Left,
//! Center, Right); the default font is Operandi's own (the reference's is
//! a system font). Split (0 line, 1 word, 2 character) and Type (0
//! polygon, 1 Bezier outlines) follow the tool (LO-04). Empty text adds
//! nothing.
use crate::mesh_stack_builtin::{check, choice, distance};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result, TextJustification, TextLocation, TextOutput, TextParameters, TextSplit};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TextOp {
    pub text: String,
    pub font: String,
    pub size: f64,
    pub kerning: f64,
    pub pos_x: f64,
    pub pos_y: f64,
    pub pos_z: f64,
    /// 0 Top, 1 Middle, 2 Bottom.
    pub location: u32,
    /// 0 Left, 1 Center, 2 Right.
    pub justification: u32,
    /// 0 line, 1 word, 2 character.
    pub split: u32,
    pub axis: u32,
    pub uvs: bool,
    pub flip: bool,
    /// 0 Polygon, 1 Bezier.
    #[serde(rename = "type")]
    pub kind: u32,
    /// Fill the letters with quads only. Off, and not saved, in scenes from
    /// before 2027-01-02.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quads: bool,
}
impl Default for TextOp {
    fn default() -> Self {
        Self {
            text: String::new(),
            font: crate::text::DEFAULT_FONT.into(),
            size: 1.,
            kerning: 0.,
            pos_x: 0.,
            pos_y: 0.,
            pos_z: 0.,
            location: 2,
            justification: 0,
            split: 0,
            axis: 2,
            uvs: false,
            flip: false,
            kind: 0,
            quads: false,
        }
    }
}
impl TypedOp for TextOp {
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        (key == "quads" && values["type"] == 1).then(|| "Only for Polygon output".into())
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let location = match self.location {
            0 => TextLocation::Top,
            1 => TextLocation::Middle,
            2 => TextLocation::Bottom,
            _ => return Err("Vertical Location must be 0 (Top) to 2 (Bottom)".into()),
        };
        let justification = match self.justification {
            0 => TextJustification::Left,
            1 => TextJustification::Center,
            2 => TextJustification::Right,
            _ => return Err("Horizontal Justification must be 0 (Left) to 2 (Right)".into()),
        };
        let split = match self.split {
            0 => TextSplit::Line,
            1 => TextSplit::Word,
            2 => TextSplit::Character,
            _ => return Err("Split must be 0 (Line) to 2 (Character)".into()),
        };
        let output = match self.kind {
            0 => TextOutput::Polygon,
            1 => TextOutput::Bezier,
            _ => return Err("Type must be 0 (Polygon) or 1 (Bezier)".into()),
        };
        if self.axis > 2 {
            return Err("Axis must be 0 (X), 1 (Y) or 2 (Z)".into());
        }
        let p = TextParameters {
            text: self.text.clone(),
            // A Font field's empty name means the default font.
            font: if self.font.is_empty() {
                crate::text::DEFAULT_FONT.into()
            } else {
                self.font.clone()
            },
            size: self.size,
            tracking: self.kerning,
            position: DVec3::new(self.pos_x, self.pos_y, self.pos_z),
            location,
            justification,
            axis: self.axis as usize,
            flip: self.flip,
            make_uvs: self.uvs,
            split,
            output,
            quads: self.quads,
        };
        p.validate()?;
        let letters = crate::text::text_geometry(&p)?;
        let mut out = ctx.input.clone();
        let first = out.faces.len() as u32;
        crate::append_mesh(&mut out, letters)?;
        let n = out.faces.len() as u32;
        ctx.tag(&mut out, "text", first..n);
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(
        Typed::<TextOp>::new(
            "prim.text.item",
            "Text",
            "Create/Primitives",
            false,
            vec![
                Field::new("text", "Text", FieldKind::Text),
                Field::new("font", "Font", FieldKind::Font),
                distance("size", "Size"),
                distance("kerning", "Tracking"),
                distance("posX", "Position X"),
                distance("posY", "Position Y"),
                distance("posZ", "Position Z"),
                choice(
                    "location",
                    "Vertical Location",
                    &["Top", "Middle", "Bottom"],
                ),
                choice(
                    "justification",
                    "Horizontal Justification",
                    &["Left", "Center", "Right"],
                ),
                choice("split", "Split", &["Line", "Word", "Character"]),
                choice("axis", "Axis", &["X", "Y", "Z"]),
                check("uvs", "Make UVs"),
                check("flip", "Flip Polygons"),
                choice("type", "Output Type", &["Polygon", "Bezier"]),
                check("quads", "Quads"),
            ],
        )
        .with_groups(&[("text", "Text")]),
    )]
}
