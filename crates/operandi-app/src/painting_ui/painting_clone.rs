//! The Clone brush's source (CLN-01..06): a spot on the model, or in the
//! image when it was picked in a UV view. Every stroke starts copying from
//! it again, wherever the view has moved to since.
use crate::theme::viewport as palette;
use crate::*;
use operandi_core::paint_stroke::{PaintTool, UvScreen};

/// What Ctrl+click set (CLN-04).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CloneSource {
    /// A spot on a mesh, in the item's own space, so it follows the item.
    Model { item: u64, local: DVec3 },
    /// A spot in the painted image, picked in a UV view.
    Image { uv: glam::DVec2 },
}

pub(crate) const NO_SOURCE: &str = "Ctrl+click to set the clone source";
const SOURCE_SET: &str = "Clone source set: every stroke starts copying from it";
const PICK_ON_MESH: &str = "Ctrl+click on the mesh to set the clone source";
const PICK_ON_IMAGE: &str = "Ctrl+click on the image to set the clone source";
const OTHER_VIEW: &str = "The clone source was set in another kind of view: Ctrl+click here";
const SOURCE_GONE: &str = "The clone source's mesh is gone: Ctrl+click to set a new one";
const SOURCE_HIDDEN: &str =
    "The clone source is hidden or outside the view: turn the view, or Ctrl+click a new one";

/// How far the surface seen at the source may lie from it, in screen
/// pixels, before something else is in front of it.
const SEEN_WITHIN: f64 = 2.;
/// Half the crosshair's width, in points.
const CROSSHAIR: f32 = 6.;

/// Is this the press that sets Clone's source (PNT-95)?
pub(crate) fn sets_source(mods: Modifiers) -> bool {
    mods.ctrl || mods.command && !mods.mac_cmd
}

/// How a UV view in `r` shows UV space, for a stroke.
pub(crate) fn uv_screen(r: Rect, uv: &crate::uv_view::UvView) -> UvScreen {
    UvScreen {
        screen_center: glam::DVec2::new(f64::from(r.center().x), f64::from(r.center().y)),
        uv_center: uv.center,
        zoom: uv.zoom,
        size: glam::DVec2::new(f64::from(r.width()), f64::from(r.height())),
    }
}

/// From the brush to the source, as a stroke keeps it.
pub(crate) fn offset(source: Pos2, brush: Pos2) -> glam::DVec2 {
    let d = source - brush;
    glam::DVec2::new(f64::from(d.x), f64::from(d.y))
}

impl Operandi {
    /// CLN-01, 04: Ctrl+click in a 3D view. A click that misses the model
    /// keeps the source there was.
    pub(crate) fn set_clone_source(&mut self, p: Pos2, r: Rect) {
        let item = self.paint_item_at(p, r);
        let picked = item.and_then(|item| {
            let world = self.paint_hit(item, p, r)?;
            let matrix = self.editor.scene.world_matrix(item).ok()?;
            self.spot_on_screen(world, r)?;
            Some(CloneSource::Model {
                item,
                local: matrix.inverse().transform_point3(world),
            })
        });
        self.keep_clone_source(picked, PICK_ON_MESH);
    }

    /// CLN-01, 04, 06: Ctrl+click in a UV view.
    pub(crate) fn set_uv_clone_source(&mut self, uv: glam::DVec2) {
        let on_image = (0. ..=1.).contains(&uv.x) && (0. ..=1.).contains(&uv.y);
        self.keep_clone_source(on_image.then_some(CloneSource::Image { uv }), PICK_ON_IMAGE);
    }

    fn keep_clone_source(&mut self, picked: Option<CloneSource>, missed: &str) {
        if picked.is_some() {
            self.painting.brush.clone_source = picked;
            self.status = SOURCE_SET.into();
        } else {
            self.paint_notice(missed);
        }
    }

    /// Where the 3D view in `r` shows the source, or why a stroke can't
    /// start from it (CLN-04).
    pub(crate) fn clone_source_at(&self, r: Rect) -> std::result::Result<Pos2, &'static str> {
        let (item, local) = match self.painting.brush.clone_source {
            None => return Err(NO_SOURCE),
            Some(CloneSource::Image { .. }) => return Err(OTHER_VIEW),
            Some(CloneSource::Model { item, local }) => (item, local),
        };
        let matrix = self
            .editor
            .scene
            .world_matrix(item)
            .map_err(|_| SOURCE_GONE)?;
        self.spot_on_screen(matrix.transform_point3(local), r)
            .ok_or(SOURCE_HIDDEN)
    }

    /// Where the 3D view in `r` shows surface point `world`, unless it is
    /// outside the view or something is in front of it.
    fn spot_on_screen(&self, world: DVec3, r: Rect) -> Option<Pos2> {
        let (q, _) = self.paint_view(r).project(world)?;
        let q = pos2(q.x as f32, q.y as f32);
        if !r.contains(q) {
            return None;
        }
        let (_, _, depth) = self.pick_surface().polygon_under(&self.camera, q, r)?;
        let (origin, dir) = self.camera.ray(q, r);
        let slack = self.camera.metres_per_pixel(world, r)? * SEEN_WITHIN;
        ((origin + dir * depth).distance(world) <= slack).then_some(q)
    }

    /// Where a UV view shows the source, or why a stroke can't start from
    /// it (CLN-04, 06).
    pub(crate) fn uv_clone_source_at(
        &self,
        view: &UvScreen,
    ) -> std::result::Result<Pos2, &'static str> {
        let uv = match self.painting.brush.clone_source {
            None => return Err(NO_SOURCE),
            Some(CloneSource::Model { .. }) => return Err(OTHER_VIEW),
            Some(CloneSource::Image { uv }) => uv,
        };
        let d = (uv - view.uv_center) * view.zoom;
        if d.x.abs() > view.size.x / 2. || d.y.abs() > view.size.y / 2. {
            return Err(SOURCE_HIDDEN);
        }
        let c = view.screen_center;
        Ok(pos2((c.x + d.x) as f32, (c.y - d.y) as f32))
    }

    /// The crosshair in a 3D view (PNT-97, CLN-05).
    pub(crate) fn draw_clone_source(
        &self,
        painter: &Painter,
        brush: Option<Pos2>,
        r: Rect,
        line: Stroke,
    ) {
        let at = match &self.painting.brush.live {
            Some(_) if self.painting.brush.uv_live => None,
            Some(_) => self.moving_clone_source(brush),
            None => self.clone_source_at(r).ok(),
        };
        draw_crosshair(painter, at, line);
    }

    /// The crosshair in a UV view (CLN-05, 06).
    pub(crate) fn draw_uv_clone_source(
        &self,
        painter: &Painter,
        brush: Option<Pos2>,
        r: Rect,
        uv: &crate::uv_view::UvView,
    ) {
        if self.painting.brush.tool != Some(PaintTool::Clone) {
            return;
        }
        let at = match &self.painting.brush.live {
            Some(_) if !self.painting.brush.uv_live => None,
            Some(_) => self.moving_clone_source(brush),
            None => self.uv_clone_source_at(&uv_screen(r, uv)).ok(),
        };
        draw_crosshair(painter, at, Stroke::new(1.5_f32, palette::tweak_range()));
    }

    /// During a stroke the source moves along with the brush (CLN-02).
    fn moving_clone_source(&self, brush: Option<Pos2>) -> Option<Pos2> {
        let o = self.painting.brush.live.as_ref()?.stroke.clone_offset?;
        Some(brush? + vec2(o.x as f32, o.y as f32))
    }
}

fn draw_crosshair(painter: &Painter, at: Option<Pos2>, line: Stroke) {
    let Some(c) = at else {
        return;
    };
    let k = CROSSHAIR;
    painter.line_segment([c - vec2(k, 0.), c + vec2(k, 0.)], line);
    painter.line_segment([c - vec2(0., k), c + vec2(0., k)], line);
}
