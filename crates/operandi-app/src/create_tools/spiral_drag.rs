//! What a press on a Spiral handle took hold of. The handles are drawn and
//! dragged in `viewport/spiral_view.rs`.
use crate::draw_tools::{DrawDrag, DrawGrab};
use crate::spiral_tool::ShownSpiral;
use glam::DVec3;

/// What the pointer is on. Points count from the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SpiralPart {
    /// A point's red square.
    Point(usize),
    /// A ring's green square.
    Radius(usize),
    /// The first ring's line.
    StartAngle,
    /// Another ring's line: only makes it current.
    Ring(usize),
    /// The center line after a point, at this share of the stretch.
    Curve(usize, f64),
}
impl SpiralPart {
    pub(crate) fn ring(self) -> Option<usize> {
        match self {
            Self::Point(i) | Self::Radius(i) | Self::Ring(i) => Some(i),
            Self::StartAngle => Some(0),
            Self::Curve(..) => None,
        }
    }
}

/// What the press of a point drag had just made, so that what follows from
/// the point's place (the radius, the turns) goes along with the drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fresh {
    /// Nothing: the point was there.
    No,
    /// The first point, still waiting for the second.
    Pending,
    /// The second point, `from` the first (world).
    Second { from: DVec3 },
    /// A point after this one.
    Added { after: usize },
}

/// A press on a Spiral handle, from the spiral at the press.
#[derive(Clone, Debug)]
pub(crate) struct SpiralDrag {
    pub(crate) part: SpiralPart,
    pub(crate) base: Option<ShownSpiral>,
    pub(crate) fresh: Fresh,
    /// The Curve tool's drag of the points (world), for a point's.
    pub(crate) point: Option<DrawDrag>,
    pub(crate) moved: bool,
}
impl SpiralDrag {
    /// Dragging point `index` of `points`, grabbed at `press`.
    pub(crate) fn of_point(
        fresh: Fresh,
        base: Option<ShownSpiral>,
        points: Vec<DVec3>,
        index: usize,
        press: DVec3,
    ) -> Self {
        Self {
            part: SpiralPart::Point(index),
            base,
            fresh,
            point: Some(DrawDrag {
                grab: DrawGrab::Point(index),
                origin: points[index],
                base: points,
                press,
                constrained: false,
                chain: false,
                axis: None,
                shift: false,
                new_point: fresh != Fresh::No,
            }),
            moved: false,
        }
    }
}
