//! A cloth's lines as strands (core side of `operandi_physics::strands`):
//! hair, fur, cables and grass. A cloth's lines (polylines and two-point
//! polygons) already hang as ropes that keep their bend and twist; with
//! Strands on they also
//!
//! - twist as easily as they bend times Twist Softness;
//! - keep the direction they leave a body in when their roots are
//!   attached to it (Roots Follow);
//! - go back towards their rest shape in their root's frame each frame
//!   (Style Hold at the root, fading to Style Hold × Style Tip at the
//!   tip): a groom keeps its shape on a moving head;
//! - with Volume, meet each other through a grid of Volume Cell cells:
//!   Volume Friction makes strands that rub move together, Volume
//!   Repulsion keeps a mass of them from packing flat.
//!
//! With Tube Sides above 0 the simulated lines show and render as thin
//! tubes of that many sides, as thick as their "widths" map (Strand
//! Tubes, meshop_strand_tubes.rs); the simulation itself still moves the
//! lines.
//!
//! Scene data only: it saves, loads and undoes whether or not the build
//! links the solver. Every name, default and range is Operandi's own and
//! *provisional* (PHYS-Q15).
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::scene::Scene;

/// A cloth's strand settings (`ClothSettings::strands`). Left out of the
/// file at their defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StrandSettings {
    /// The lines act as strands.
    pub enabled: bool,
    /// Twist compliance as a share of the cloth's Bend: 1 twists as easily
    /// as it bends, 0 not at all.
    pub twist_scale: f64,
    /// Roots attached to a body turn with it.
    pub roots_follow: bool,
    /// Share per frame of the way back to the rest shape in the root's
    /// frame, at the root (0: off).
    pub style_hold: f64,
    /// The style hold at the tip as a share of the root's.
    pub style_tip: f64,
    /// Strands meet each other through a grid.
    pub volume: bool,
    /// The grid's cell size, metres.
    pub volume_cell: f64,
    /// Share per frame of the way to the grid's velocity.
    pub volume_friction: f64,
    /// How firmly packed strands push apart, 0 to 1.
    pub volume_repulsion: f64,
    /// Sides of the tubes the simulated lines show as (0: lines).
    pub tube_sides: u32,
}

impl Default for StrandSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            twist_scale: 1.0,
            roots_follow: true,
            style_hold: 0.0,
            style_tip: 1.0,
            volume: false,
            volume_cell: 0.01,
            volume_friction: 0.2,
            volume_repulsion: 0.5,
            tube_sides: 0,
        }
    }
}

impl StrandSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// A hair start (Make Hair): strands on, roots following, a gentle
    /// style hold that fades to the tips, and volume.
    pub fn hair() -> Self {
        Self {
            enabled: true,
            style_hold: 0.1,
            style_tip: 0.2,
            volume: true,
            ..Self::default()
        }
    }
}

/// One change to a cloth's strand settings.
#[derive(Clone, Debug, PartialEq)]
pub enum StrandEdit {
    Enabled(bool),
    TwistScale(f64),
    RootsFollow(bool),
    StyleHold(f64),
    StyleTip(f64),
    Volume(bool),
    VolumeCell(f64),
    VolumeFriction(f64),
    VolumeRepulsion(f64),
    TubeSides(u32),
}

/// The most sides a simulated strand's tube has.
const MOST_TUBE_SIDES: f64 = 32.0;

fn between(name: &str, v: f64, lo: f64, hi: f64) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

impl StrandEdit {
    pub fn label(&self) -> &'static str {
        match self {
            StrandEdit::Enabled(_) => "Strands",
            StrandEdit::TwistScale(_) => "Twist Softness",
            StrandEdit::RootsFollow(_) => "Roots Follow",
            StrandEdit::StyleHold(_) => "Style Hold",
            StrandEdit::StyleTip(_) => "Style Tip",
            StrandEdit::Volume(_) => "Strand Volume",
            StrandEdit::VolumeCell(_) => "Volume Cell",
            StrandEdit::VolumeFriction(_) => "Volume Friction",
            StrandEdit::VolumeRepulsion(_) => "Volume Repulsion",
            StrandEdit::TubeSides(_) => "Tube Sides",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        match self {
            StrandEdit::TwistScale(v) => between("Twist Softness", *v, 0.0, 1.0e3),
            StrandEdit::StyleHold(v) => between("Style Hold", *v, 0.0, 1.0),
            StrandEdit::StyleTip(v) => between("Style Tip", *v, 0.0, 1.0),
            StrandEdit::VolumeCell(v) => between("Volume Cell", *v, 1.0e-4, 10.0),
            StrandEdit::VolumeFriction(v) => between("Volume Friction", *v, 0.0, 1.0),
            StrandEdit::VolumeRepulsion(v) => between("Volume Repulsion", *v, 0.0, 1.0),
            StrandEdit::TubeSides(v) => between("Tube Sides", f64::from(*v), 0.0, MOST_TUBE_SIDES),
            _ => Ok(()),
        }
    }

    pub fn apply(&self, s: &mut StrandSettings) {
        match self {
            StrandEdit::Enabled(v) => s.enabled = *v,
            StrandEdit::TwistScale(v) => s.twist_scale = *v,
            StrandEdit::RootsFollow(v) => s.roots_follow = *v,
            StrandEdit::StyleHold(v) => s.style_hold = *v,
            StrandEdit::StyleTip(v) => s.style_tip = *v,
            StrandEdit::Volume(v) => s.volume = *v,
            StrandEdit::VolumeCell(v) => s.volume_cell = *v,
            StrandEdit::VolumeFriction(v) => s.volume_friction = *v,
            StrandEdit::VolumeRepulsion(v) => s.volume_repulsion = *v,
            StrandEdit::TubeSides(v) => s.tube_sides = *v,
        }
    }

    /// The solver's strand settings for a cloth that bends with `bend`;
    /// `None` while strands are off.
    #[cfg(feature = "physics")]
    /// `guides`: the roots of the strands the cloth simulates (the rest
    /// follow them); empty: every strand is simulated.
    pub fn to_physics(
        s: &StrandSettings,
        bend: f64,
        guides: Vec<u32>,
    ) -> Option<operandi_physics::StrandDesc> {
        if !s.enabled {
            return None;
        }
        let volume = s.volume.then_some(operandi_physics::StrandVolume {
            cell: s.volume_cell as f32,
            friction: s.volume_friction as f32,
            repulsion: s.volume_repulsion as f32,
        });
        Some(operandi_physics::StrandDesc {
            twist_compliance: Some((bend * s.twist_scale) as f32),
            roots_follow: s.roots_follow,
            style_hold: s.style_hold as f32,
            style_tip: s.style_tip as f32,
            volume,
            guides,
        })
    }
}

/// Whether any cloth of `scene` shows its strands as tubes
/// (scene-features).
pub(crate) fn has_strand_tubes(scene: &Scene) -> bool {
    (scene.cloths())
        .filter_map(|i| i.cloth())
        .any(|c| c.strands.tube_sides > 0)
}

/// `mesh`, a cloth's simulated mesh, with its lines as tubes when its
/// strands ask for them.
pub(crate) fn shown_mesh(s: &StrandSettings, mesh: &crate::Mesh) -> Option<crate::Mesh> {
    if !s.enabled || s.tube_sides == 0 {
        return None;
    }
    let look = crate::meshops::meshop_strand_tubes::StrandTubesOp {
        sides: s.tube_sides,
        ..Default::default()
    };
    Some(crate::meshops::meshop_strand_tubes::tubes(mesh, &look))
}

/// Whether any cloth of `scene` has strand settings (scene-features).
pub(crate) fn has_strand_cloths(scene: &Scene) -> bool {
    scene
        .cloths()
        .filter_map(|i| i.cloth())
        .any(|c| !c.strands.is_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_range_strand_values_are_refused() {
        assert!(StrandEdit::StyleHold(1.5).check().is_err());
        assert!(StrandEdit::VolumeCell(0.0).check().is_err());
        assert!(StrandEdit::TwistScale(-1.0).check().is_err());
        assert!(StrandEdit::StyleTip(0.5).check().is_ok());
    }

    #[test]
    fn default_strands_stay_out_of_the_file() {
        let json = serde_json::to_string(&crate::physics_cloth::ClothSettings::default()).unwrap();
        assert!(!json.contains("strands"), "{json}");
        let mut c = crate::physics_cloth::ClothSettings::default();
        StrandEdit::Enabled(true).apply(&mut c.strands);
        let json = serde_json::to_string(&c).unwrap();
        let back: crate::physics_cloth::ClothSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
    }

    #[cfg(feature = "physics")]
    #[test]
    fn strands_reach_the_solver_only_when_on() {
        let off = StrandSettings::default();
        assert!(StrandEdit::to_physics(&off, 0.01, Vec::new()).is_none());
        let hair = StrandSettings::hair();
        let d = StrandEdit::to_physics(&hair, 0.01, vec![0]).unwrap();
        assert_eq!(d.twist_compliance, Some(0.01));
        assert!(d.volume.is_some() && d.roots_follow);
    }
}
