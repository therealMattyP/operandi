//! Screw as a Mesh Stack op (`qk.screws`, GitHub #185): procedural
//! screws, hex nuts, washers and hex standoffs with an ISO 68-1 thread,
//! 19 head types, 5 ends, norm-checked lengths, SubD support edges and
//! raised head markings, added to the op's input.
//!
//! Ported from Leonard's own Modo kit (Quadratkollektiv) "qk screws" (qk CAD
//! 1.66.6), contributed by its author; the geometry lives in
//! `screw_parts.rs`, `screw_heads.rs` and `screw_marks.rs`. The saved
//! value names are the kit's channel names, so its `item.channel` lines
//! port. Left out of the port: the kit's modelled OBJ heads (a legacy
//! path), its Shader Tree material button and its batch exporter.
//!
//! The designation (e.g. "ISO 7380-2 · M3 × 10 · ...") and any norm
//! hints show as notes on the op's row (the kit wrote them to read-only
//! channels).
use crate::mesh_stack_builtin::{check, choice, distance};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, OpNote, Typed, TypedOp};
use crate::screw_parts::{self, CATALOG, PartKind, Piece, SIZES, ScrewParams};
use crate::{Face, Mesh, PolygonRepresentation, Result};
use glam::{DMat3, DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Points per turn for Low, Medium and High.
const SEGMENTS: [usize; 3] = [24, 48, 96];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ScrewOp {
    /// 0 Screw, 1 Hex Nut, 2 Washer, 3 Hex Standoff, 4 Large Washer.
    pub bauteil: u32,
    /// Index into the catalog's sizes (`screw_parts::SIZES`).
    pub gewinde: u32,
    /// Index into the catalog's heads.
    pub kopf: u32,
    pub serrated: bool,
    /// Index into the catalog's ends.
    pub ende: u32,
    /// Nominal length in metres: seat to tip (set screws: overall).
    pub laenge: f64,
    /// 0 Off, 1 Check and Warn, 2 Snap to Preferred Length.
    pub norm: u32,
    /// Index into the catalog's surface presets.
    pub oberflaeche: u32,
    /// 0 Tip, 1 Seat, 2 Top of Head at y = 0.
    pub pivot: u32,
    /// 0 Low, 1 Medium, 2 High.
    pub aufloesung: u32,
    /// 0 Off (Polygons), 1 Subdivision, 2 Catmull-Clark.
    pub subd: u32,
    /// 0 None, 1 Strength Class, 2 Maker's Mark, 3 both.
    pub kennzeichnung: u32,
    /// Overrides the surface preset's strength class.
    pub festigkeitsklasse: String,
    /// Maker's mark text (empty = the catalog's "QK").
    pub herstellerzeichen: String,
    /// Overrides the surface preset's material.
    pub material_tag: String,
    pub pos_x: f64,
    pub pos_y: f64,
    pub pos_z: f64,
    pub rot_x: f64,
    pub rot_y: f64,
    pub rot_z: f64,
    /// Replace the input mesh instead of adding to it.
    pub ersetzen: bool,
}
impl Default for ScrewOp {
    fn default() -> Self {
        Self {
            bauteil: 0,
            gewinde: SIZES.iter().position(|s| *s == "M3").unwrap_or(0) as u32,
            kopf: 0,
            serrated: false,
            ende: 0,
            laenge: 0.010,
            norm: 1,
            oberflaeche: 0,
            pivot: screw_parts::PIVOT_SEAT,
            aufloesung: 1,
            subd: 0,
            kennzeichnung: 0,
            festigkeitsklasse: String::new(),
            herstellerzeichen: String::new(),
            material_tag: String::new(),
            pos_x: 0.,
            pos_y: 0.,
            pos_z: 0.,
            rot_x: 0.,
            rot_y: 0.,
            rot_z: 0.,
            ersetzen: false,
        }
    }
}

impl ScrewOp {
    /// What to build, with values a script set out of range refused
    /// (SAFE-10).
    pub fn params(&self) -> Result<ScrewParams> {
        let cat = &*CATALOG;
        let part = match self.bauteil {
            0 => PartKind::Screw,
            1 => PartKind::Nut,
            2 => PartKind::Washer,
            3 => PartKind::Standoff,
            4 => PartKind::LargeWasher,
            _ => return Err("Part must be 0 (Screw) to 4 (Large Washer)".into()),
        };
        let Some(&iso) = SIZES.get(self.gewinde as usize) else {
            return Err(format!("Thread must be 0 to {}", SIZES.len() - 1));
        };
        if self.kopf as usize >= cat.koepfe.len() {
            return Err(format!("Head must be 0 to {}", cat.koepfe.len() - 1));
        }
        if self.ende as usize >= cat.enden.len() {
            return Err(format!("End must be 0 to {}", cat.enden.len() - 1));
        }
        if !self.laenge.is_finite() || self.laenge > 10. {
            return Err("Length must be a number up to 10 m".into());
        }
        if self.norm > 2 {
            return Err("Norm Check must be 0 (Off) to 2 (Snap)".into());
        }
        if self.pivot > 2 {
            return Err("Pivot must be 0 (Tip) to 2 (Top of Head)".into());
        }
        let Some(&segments) = SEGMENTS.get(self.aufloesung as usize) else {
            return Err("Resolution must be 0 (Low) to 2 (High)".into());
        };
        if self.subd > 2 {
            return Err("Subdivision must be 0 (Off) to 2 (Catmull-Clark)".into());
        }
        if self.kennzeichnung > 3 {
            return Err("Marking must be 0 (None) to 3 (both)".into());
        }
        let preset = cat
            .materialien
            .get((self.oberflaeche as usize).min(cat.materialien.len().saturating_sub(1)));
        let mut strength = self.festigkeitsklasse.trim().to_string();
        if strength.is_empty() {
            strength = preset.map_or(cat.festigkeitsklasse.clone(), |m| m.festigkeit.clone());
        }
        let mut maker = self.herstellerzeichen.trim().to_string();
        if maker.is_empty() {
            maker = cat.herstellerzeichen.clone();
        }
        if part == PartKind::Nut
            && let Some((class, _)) = strength.split_once('.')
        {
            strength = class.to_string(); // a nut for 8.8 is class 8
        }
        let marks = match self.kennzeichnung {
            1 => (strength, String::new()),
            2 => (maker, String::new()),
            3 => (strength, maker),
            _ => (String::new(), String::new()),
        };
        Ok(ScrewParams {
            iso,
            head: self.kopf,
            serrated: self.serrated,
            end: self.ende,
            length: self.laenge.max(0.0005),
            pivot: self.pivot,
            norm: self.norm,
            segments,
            uvs: true,
            subd: self.subd > 0,
            marks,
            part,
        })
    }

    /// The polygons' material: the Material Tag, else the surface preset's.
    pub fn material(&self) -> String {
        let tag = self.material_tag.trim();
        if !tag.is_empty() {
            return tag.to_string();
        }
        let cat = &*CATALOG;
        let key = cat
            .materialien
            .get((self.oberflaeche as usize).min(cat.materialien.len().saturating_sub(1)))
            .map_or("", |m| m.key.as_str());
        screw_parts::surface(key).1.to_string()
    }

    /// The part as a mesh at its place, with its notes.
    pub fn build(&self) -> Result<(Mesh, String, Vec<String>)> {
        let prm = self.params()?;
        let res = screw_parts::build_screw(&prm)?;
        let rep = match self.subd {
            1 => PolygonRepresentation::Subdivs,
            2 => PolygonRepresentation::CatmullClark,
            _ => PolygonRepresentation::Face,
        };
        // Placement: rotation order ZXY (first Z, then X, then Y), then
        // the position, as the kit's channels.
        let m = DMat3::from_rotation_y(self.rot_y)
            * DMat3::from_rotation_x(self.rot_x)
            * DMat3::from_rotation_z(self.rot_z);
        let t = DVec3::new(self.pos_x, self.pos_y, self.pos_z);
        if !t.is_finite() || !m.is_finite() {
            return Err("Position and Rotation must be numbers".into());
        }
        let part = res.mesh;
        let material = self.material();
        let vertices: Vec<DVec3> = part
            .points
            .iter()
            .map(|&p| m * DVec3::from_array(p) + t)
            .collect();
        let mut faces = Vec::with_capacity(part.polys.len());
        let mut uvs = Vec::with_capacity(part.polys.len());
        let mut reps = Vec::with_capacity(part.polys.len());
        for ((poly, puv), piece) in part.polys.iter().zip(&part.poly_uvs).zip(&part.piece) {
            faces.push(Face {
                vertices: poly.clone(),
                uv: None,
                material: material.as_str().into(),
                smooth: true,
                part: Some(piece.name().into()),
                material_label: None,
            });
            uvs.push(
                puv.iter()
                    .map(|t| t.map(|t| DVec2::from_array(part.uvs[t as usize])))
                    .collect(),
            );
            // Markings stay plain polygons so they keep their edges.
            reps.push(if *piece == Piece::Marking {
                PolygonRepresentation::Face
            } else {
                rep
            });
        }
        let mut mesh = Mesh {
            vertices,
            faces: faces.into(),
            uv_maps: BTreeMap::from([(crate::PRIMITIVE_UV_MAP.to_string(), uvs)]).into(),
            attributes: Default::default(),
        };
        if rep != PolygonRepresentation::Face {
            mesh.attributes.representations = reps;
        }
        Ok((mesh, res.label, res.warnings))
    }
}

impl TypedOp for ScrewOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let (screw, label, warnings) = self.build()?;
        let mut out = if self.ersetzen {
            Mesh::default()
        } else {
            ctx.input.clone()
        };
        let first = out.faces.len() as u32;
        crate::append_mesh(&mut out, screw)?;
        let n = out.faces.len() as u32;
        ctx.tag(&mut out, "screw", first..n);
        for text in std::iter::once(label).chain(warnings) {
            ctx.note(OpNote {
                item: 0,
                text,
                problem: false,
            });
        }
        Ok(out)
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    let cat = &*CATALOG;
    let names = |v: Vec<String>| FieldKind::Choice(v.into_iter().map(Into::into).collect());
    vec![Arc::new(
        Typed::<ScrewOp>::new(
            "qk.screws",
            "Screw",
            "Create/Primitives",
            false,
            vec![
                choice(
                    "bauteil",
                    "Part",
                    &[
                        "Screw",
                        "Hex Nut (ISO 4032)",
                        "Washer (ISO 7089)",
                        "Hex Standoff (Female/Female)",
                        "Large Washer (ISO 7093)",
                    ],
                ),
                Field::new(
                    "gewinde",
                    "Thread",
                    names(SIZES.iter().map(|s| s.to_string()).collect()),
                ),
                Field::new(
                    "kopf",
                    "Head",
                    names(cat.koepfe.iter().map(screw_parts::head_label).collect()),
                ),
                check("serrated", "Serrated"),
                Field::new(
                    "ende",
                    "End",
                    names(
                        cat.enden
                            .iter()
                            .map(|e| screw_parts::end_name(&e.key).to_string())
                            .collect(),
                    ),
                ),
                distance("laenge", "Nominal Length"),
                choice(
                    "norm",
                    "Norm Check",
                    &["Off", "Check and Warn", "Snap to Preferred Length"],
                ),
                Field::new(
                    "oberflaeche",
                    "Surface",
                    names(
                        cat.materialien
                            .iter()
                            .map(|m| screw_parts::surface(&m.key).0.to_string())
                            .collect(),
                    ),
                ),
                Field::new("materialTag", "Material Tag", FieldKind::Text),
                choice("pivot", "Pivot", &["Tip", "Seat", "Top of Head"]),
                choice("aufloesung", "Resolution", &["Low", "Medium", "High"]),
                choice(
                    "subd",
                    "Subdivision",
                    &["Off (Polygons)", "Subdivision", "Catmull-Clark"],
                ),
                choice(
                    "kennzeichnung",
                    "Head Marking",
                    &[
                        "None",
                        "Strength Class",
                        "Maker's Mark",
                        "Strength Class + Maker's Mark",
                    ],
                ),
                Field::new("festigkeitsklasse", "Strength Class", FieldKind::Text),
                Field::new("herstellerzeichen", "Maker's Mark", FieldKind::Text),
                distance("posX", "Position X"),
                distance("posY", "Position Y"),
                distance("posZ", "Position Z"),
                Field::new("rotX", "Rotation X", FieldKind::Angle),
                Field::new("rotY", "Rotation Y", FieldKind::Angle),
                Field::new("rotZ", "Rotation Z", FieldKind::Angle),
                check("ersetzen", "Replace Input"),
            ],
        )
        .with_groups(&[("screw", "Screw")]),
    )]
}
