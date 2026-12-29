//! The handles of a kit's falloff: each `[[falloff.handle]]` of its manifest
//! as points to grab, in the falloff's own space, and what a drag of one
//! does to the values. The viewport draws and picks them with the other
//! falloffs' (`viewport/falloff_view.rs`); the kit only sees new values.
use super::kit_falloff_decl::{FalloffHandleDecl, FalloffHandleShape, HandleAxis, Outline};
use super::kit_falloffs::KitFalloff;
use glam::DVec3;
use serde_json::json;

/// A point to grab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KitHandle {
    pub place: DVec3,
    /// Where it is measured from; for a place of its own, 0.
    pub from: DVec3,
    /// The axis it moves along; `None` for a place, which moves freely.
    pub axis: Option<usize>,
    /// It sets how far the falloff reaches, like Radial's Size.
    pub size: bool,
}

/// What shows the falloff's reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KitOutline {
    /// From the place a handle is measured from to the handle.
    Line(DVec3, DVec3),
    /// A centre, and the reach along X, Y and Z.
    Box(DVec3, DVec3),
    Ellipsoid(DVec3, DVec3),
}

impl HandleAxis {
    const fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

impl FalloffHandleDecl {
    /// The axis of each point it is grabbed by.
    fn grips(&self) -> Vec<Option<usize>> {
        match self.kind {
            FalloffHandleShape::Point => vec![None],
            FalloffHandleShape::Distance => vec![Some(self.axis.index())],
            FalloffHandleShape::Size => (0..3).map(Some).collect(),
        }
    }

    fn is_size(&self) -> bool {
        self.kind == FalloffHandleShape::Size
    }
}

impl KitFalloff {
    fn vector<'a>(&self, keys: impl Iterator<Item = &'a str>) -> DVec3 {
        let mut vector = DVec3::ZERO;
        for (axis, key) in keys.take(3).enumerate() {
            vector[axis] = self.number(key).unwrap_or(0.);
        }
        vector
    }

    /// Where a handle is measured from.
    fn origin(&self, handle: &FalloffHandleDecl) -> DVec3 {
        self.vector(handle.from.iter().map(String::as_str))
    }

    /// The handle's values along the axes they go.
    fn reach(&self, handle: &FalloffHandleDecl) -> DVec3 {
        let values = self.vector(handle.sets());
        match handle.kind {
            FalloffHandleShape::Distance => DVec3::AXES[handle.axis.index()] * values.x,
            _ => values,
        }
    }

    /// Every point to grab, each with the declaration it belongs to.
    fn grips(&self) -> impl Iterator<Item = (&'static FalloffHandleDecl, Option<usize>)> {
        let handles = &self.info().decl.handles;
        handles
            .iter()
            .flat_map(|handle| handle.grips().into_iter().map(move |axis| (handle, axis)))
    }

    /// The points to grab, in the order [`Self::moved`] counts them.
    pub fn handles(&self) -> Vec<KitHandle> {
        self.grips()
            .map(|(handle, axis)| {
                let reach = self.reach(handle);
                let reach = axis.map_or(reach, |axis| DVec3::AXES[axis] * reach[axis]);
                let from = self.origin(handle);
                KitHandle {
                    place: from + reach,
                    from,
                    axis,
                    size: handle.is_size(),
                }
            })
            .collect()
    }

    /// The falloff after handle `index` moved by `delta`. A size stops at 0.
    pub fn moved(&self, index: usize, delta: DVec3) -> Option<Self> {
        let (handle, axis) = self.grips().nth(index)?;
        let mut now = *self;
        for (place, key) in handle.sets().enumerate() {
            let along = match handle.kind {
                FalloffHandleShape::Distance => handle.axis.index(),
                _ => place,
            };
            if axis.is_some_and(|axis| axis != along) {
                continue;
            }
            let value = self.number(key)? + delta[along];
            let value = if handle.is_size() {
                value.max(0.)
            } else {
                value
            };
            now.set(key, &json!(value)).ok()?;
        }
        Some(now)
    }

    /// What to draw besides the handles.
    pub fn outlines(&self) -> Vec<KitOutline> {
        let handles = self.info().decl.handles.iter();
        handles
            .filter_map(|handle| {
                let (from, reach) = (self.origin(handle), self.reach(handle));
                match (handle.kind, handle.outline) {
                    (FalloffHandleShape::Size, Outline::Box) => Some(KitOutline::Box(from, reach)),
                    (FalloffHandleShape::Size, Outline::Ellipsoid) => {
                        Some(KitOutline::Ellipsoid(from, reach))
                    }
                    // A place of its own hangs on nothing.
                    (FalloffHandleShape::Point, _) if handle.from.is_empty() => None,
                    _ => Some(KitOutline::Line(from, from + reach)),
                }
            })
            .collect()
    }
}
