//! Curves in renders: the Render Curves switch on a mesh item and its rows
//! (Render section of the Mesh tab). With it on, the item's curves and
//! lines render as tubes; the mesh itself stays as it is, and the 3D view
//! goes on drawing plain lines.
//!
//! Spec: SECTION-CUTS part B, CRV-01 to CRV-84. The tubes are made in
//! curve_tools/curve_tubes.rs on the way to the renderer. What isn't measured:
//! `docs/questions/curves-in-renders.md`.
use crate::scene::Scene;
use crate::{Command, Item, Result};
use serde::{Deserialize, Serialize};

/// The fewest sides a tube of polygons can have: a flat strip (CRV-83).
pub const SIDES_MIN: u32 = 2;
/// The most: past this a tube is as round as a round one.
pub const SIDES_MAX: u32 = 256;

/// Why an instance's rows can't be edited (CRV-72).
pub const ON_SOURCE: &str = "An instance renders its curves as its source mesh does. Set it there";

/// What a tube's radius is measured in (CRV-03).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurveUnits {
    /// Real size in the scene.
    #[default]
    Meters,
    /// The same width in the picture at any distance.
    Pixels,
}

impl CurveUnits {
    pub const ALL: [CurveUnits; 2] = [CurveUnits::Meters, CurveUnits::Pixels];
    pub fn label(self) -> &'static str {
        match self {
            CurveUnits::Meters => "Meters",
            CurveUnits::Pixels => "Pixels",
        }
    }
}

/// A mesh item's Render Curves rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CurveRender {
    /// The switch; the other rows keep their values while it is off.
    pub enable: bool,
    pub units: CurveUnits,
    /// Half the tube's thickness, in metres.
    pub radius: f64,
    /// Half the tube's thickness in pixels. A number of its own, so that
    /// switching units never leaves 0.05 pixels: nothing to see.
    pub pixel_radius: f64,
    /// Tubes with flat sides, sharp corners and flat ends instead of round
    /// ones (CRV-05).
    pub polygon_tubes: bool,
    /// The sides of such a tube.
    pub sides: u32,
    /// The part of each curve that renders, by length: 0 is its first
    /// point, 1 its last (CRV-08).
    pub start: f64,
    pub end: f64,
}

impl Default for CurveRender {
    /// Measured (CRV-01), but for Pixel Radius, which is ours.
    fn default() -> Self {
        Self {
            enable: false,
            units: CurveUnits::Meters,
            radius: 0.05,
            pixel_radius: 1.0,
            polygon_tubes: false,
            sides: 8,
            start: 0.0,
            end: 1.0,
        }
    }
}

impl CurveRender {
    pub fn validate(&self) -> Result<()> {
        let size = |r: f64| r.is_finite() && r >= 0.0;
        if !size(self.radius) || !size(self.pixel_radius) {
            return Err("A curve's Radius can't be negative".into());
        }
        if !(SIDES_MIN..=SIDES_MAX).contains(&self.sides) {
            return Err(format!("Sides must be {SIDES_MIN} to {SIDES_MAX}"));
        }
        let share = |s: f64| (0.0..=1.0).contains(&s);
        if !share(self.start) || !share(self.end) {
            return Err("Start and End must be 0 % to 100 %".into());
        }
        Ok(())
    }

    /// Whether anything of a curve is left to render.
    pub fn draws(&self) -> bool {
        let radius = match self.units {
            CurveUnits::Meters => self.radius,
            CurveUnits::Pixels => self.pixel_radius,
        };
        self.enable && radius > 0.0 && self.start < self.end
    }
}

/// One Render Curves row; one undo step each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CurveRenderEdit {
    Enable(bool),
    Units(CurveUnits),
    Radius(f64),
    PixelRadius(f64),
    PolygonTubes(bool),
    Sides(u32),
    Start(f64),
    End(f64),
}

impl CurveRenderEdit {
    pub fn label(self) -> &'static str {
        match self {
            CurveRenderEdit::Enable(_) => "Render Curves",
            CurveRenderEdit::Units(_) => "Curve Units",
            CurveRenderEdit::Radius(_) | CurveRenderEdit::PixelRadius(_) => "Curve Radius",
            CurveRenderEdit::PolygonTubes(_) => "Polygon Tubes",
            CurveRenderEdit::Sides(_) => "Curve Sides",
            CurveRenderEdit::Start(_) => "Curve Start",
            CurveRenderEdit::End(_) => "Curve End",
        }
    }

    /// `curves` with this edit; an invalid value is refused. `None` when
    /// every row is at its default.
    pub fn applied(self, curves: Option<&CurveRender>) -> Result<Option<Box<CurveRender>>> {
        let mut next = curves.cloned().unwrap_or_default();
        match self {
            CurveRenderEdit::Enable(on) => next.enable = on,
            CurveRenderEdit::Units(u) => next.units = u,
            CurveRenderEdit::Radius(r) => next.radius = r,
            CurveRenderEdit::PixelRadius(r) => next.pixel_radius = r,
            CurveRenderEdit::PolygonTubes(on) => next.polygon_tubes = on,
            CurveRenderEdit::Sides(n) => next.sides = n,
            CurveRenderEdit::Start(s) => next.start = s,
            CurveRenderEdit::End(s) => next.end = s,
        }
        next.validate()?;
        Ok((next != CurveRender::default()).then(|| Box::new(next)))
    }

    /// The command that makes this edit on `item`.
    pub fn command(self, item: u64) -> Command {
        Command::EditItemCommon {
            items: vec![item],
            edit: crate::item_common::ItemCommonEdit::Curves(self),
        }
    }
}

impl Scene {
    /// `item`'s Render Curves rows, `None` when all are at their defaults.
    /// An instance has none of its own: its curves render as its source's
    /// do (CRV-70, CRV-72).
    pub fn curve_rows<'a>(&'a self, item: &'a Item) -> Option<&'a CurveRender> {
        let source = (item.instance_of)
            .and_then(|next| self.item(self.instance_source(next).unwrap_or(next)));
        source.unwrap_or(item).common.curves.as_deref()
    }

    /// The Render Curves rows of an item whose curves render.
    pub fn rendered_curves<'a>(&'a self, item: &'a Item) -> Option<&'a CurveRender> {
        self.curve_rows(item).filter(|c| c.draws())
    }
}

/// Whether the scene uses Render Curves (scene-features/render_curves.feature).
pub(crate) fn has_curve_rows(scene: &Scene) -> bool {
    scene.items.iter().any(|i| i.common.curves.is_some())
}

/// Whether what `scene` renders depends on the picture's view and size:
/// some item's curves are a number of pixels thick.
pub fn sized_in_pixels(scene: &Scene) -> bool {
    scene.items.iter().any(|i| {
        let rows = i.common.curves.as_deref();
        rows.is_some_and(|c| c.draws() && c.units == CurveUnits::Pixels)
    })
}
