//! Strands: hair, fur, cables and grass as a cloth's rope lines
//! (`ClothDesc::lines`, Cosserat rods in `cloth_rod.rs`) with what hair
//! needs on top (`ClothDesc::strands`):
//!
//! - its own **twist** stiffness, apart from the bend's;
//! - **roots that follow** the body they are attached to in turn as well
//!   as in place, so a strand leaves the scalp along its rest direction
//!   (an orientation pin, as hair tools pin roots);
//! - a **style hold**: every point is pulled towards its rest place in
//!   its strand root's frame, firm at the root and looser to the tip, so
//!   a groom keeps its shape on a moving head without stiff bending;
//! - **volume** (`strand_volume.rs`): strands meet each other through a
//!   grid instead of pair contacts, keeping a mass of hair from packing
//!   flat and letting it move as one;
//! - **guides** (`strand_guides.rs`): only some strands are simulated and
//!   the rest follow them, for dense fur.
//!
//! Strands are found from the lines alone: each set of joined lines is
//! one strand, rooted at its lowest pinned or attached point, or at its
//! lowest end without one.
//!
//! The style hold and the root frame are our own design. The volume
//! follows the grid hair of Petrovic, Henne and Anderson 2005 ("Volumetric
//! Methods for Simulation and Rendering of Hair") and McAdams et al. 2009
//! ("Detail Preserving Continuum Simulation of Straight Hair").
//!
//! The cloth step calls in at two places a substep: `hold_roots` before
//! the rod projections and `after_rods` after them. Nothing else of the
//! cloth step knows about strands.

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};

/// What a cloth's lines do as strands. Every part is off by default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StrandDesc {
    /// How easily the strands twist about themselves, as
    /// `ClothDesc::bend_compliance` is for bending; `None` twists as
    /// easily as it bends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twist_compliance: Option<f32>,
    /// Roots attached to a body (`ClothDesc::attachments`) turn with it,
    /// so the first piece of each strand keeps its rest direction on the
    /// body. Pinned roots already turn with their frame.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub roots_follow: bool,
    /// How much of the way back to its rest place in its root's frame a
    /// point goes each frame, 0 to 1, at the root (0: off).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub style_hold: f32,
    /// The style hold at the tip, as a share of the root's, 0 to 1; in
    /// between it fades with the distance along the strand.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub style_tip: f32,
    /// Strands meeting each other through a grid; `None` for off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<StrandVolume>,
    /// The roots of the guide strands, in order: only those are
    /// simulated, and every other strand follows the guides nearest it
    /// (`strand_guides.rs`). Empty: every strand is simulated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<u32>,
}

/// Strand-to-strand interaction on a grid (`strand_volume.rs`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrandVolume {
    /// The grid's cell size, metres.
    pub cell: f32,
    /// How much of the way to the grid's velocity each point's velocity
    /// goes each frame, 0 to 1: strands rubbing on each other move
    /// together (hair friction).
    pub friction: f32,
    /// How firmly strands packed past their rest density push apart, 0
    /// to 1: a mass of hair keeps its volume.
    pub repulsion: f32,
}

impl Default for StrandVolume {
    /// Provisional: 1 cm cells, a little friction, firm volume.
    fn default() -> StrandVolume {
        StrandVolume {
            cell: 0.01,
            friction: 0.2,
            repulsion: 0.5,
        }
    }
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn one() -> f32 {
    1.0
}

fn is_one(v: &f32) -> bool {
    *v == 1.0
}

/// Checks a cloth's strand settings.
pub(crate) fn validate(id: u64, s: &StrandDesc) -> Result<()> {
    let bad = |what: &str| {
        Err(PhysicsError::InvalidSetup(format!(
            "cloth {id}: strand {what}"
        )))
    };
    let share = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
    if let Some(c) = s.twist_compliance
        && !(c.is_finite() && c >= 0.0)
    {
        return bad("twist compliance must be 0 or more");
    }
    if !share(s.style_hold) || !share(s.style_tip) {
        return bad("style hold and tip must be between 0 and 1");
    }
    if s.guides.windows(2).any(|w| w[0] >= w[1]) {
        return bad("guide roots must be in order");
    }
    if let Some(v) = &s.volume {
        if !(v.cell.is_finite() && v.cell > 0.0) {
            return bad("volume cell must be above 0");
        }
        if !share(v.friction) || !share(v.repulsion) {
            return bad("volume friction and repulsion must be between 0 and 1");
        }
    }
    Ok(())
}
