//! Show Selection Normals (Viewport Properties > Visibility, spec v2.1
//! section 8): a short dashed line out of each selected polygon's centre,
//! along the way it faces. Polygon mode only, every active mesh, in this
//! view only. The length is half the polygon's size (provisional: the spec
//! gives none).
//!
//! The graphics card draws them when there are many
//! (`falloff_marks_gpu.rs`), from lines made again only when the
//! selection or its meshes change.
use super::falloff_marks_gpu::{DASH, DASHED_WIDTH, Lists, Look, MarksPaint};
use crate::*;
use glam::DMat4;
use operandi_core::{Mesh, Shared};
use rayon::prelude::*;

/// From this many selected polygons the graphics card draws the lines.
const LINES_ON_CARD: usize = 1_000;

/// What one mesh's lines are made from.
struct Source<'a> {
    mesh: &'a Shared<Mesh>,
    faces: &'a [u32],
    world: DMat4,
}

/// The selected polygons the lines stand on, by mesh.
fn sources(scene: &operandi_core::Scene) -> Vec<Source<'_>> {
    let selection = &scene.selection;
    if selection.mode != Mode::Polygon {
        return Vec::new();
    }
    let source = |id| {
        let faces = selection.faces_of(id);
        (!faces.is_empty()).then_some(())?;
        Some(Source {
            mesh: scene.item(id)?.mesh.shared(),
            faces,
            world: scene.world_matrix(id).ok()?,
        })
    };
    (scene.shown_active_meshes().into_iter())
        .filter_map(source)
        .collect()
}

/// Every selected polygon's normal line, in world space.
fn lines_of(sources: &[Source]) -> Vec<[DVec3; 2]> {
    (sources.iter())
        .flat_map(|s| {
            let lines: Vec<_> = (s.faces.par_iter())
                .filter_map(|&f| normal_line(s.mesh, f, s.world))
                .collect();
            lines
        })
        .collect()
}

/// A polygon's normal line, in world space: its centre and tip.
fn normal_line(mesh: &Mesh, face: u32, world: DMat4) -> Option<[DVec3; 2]> {
    let corners = &mesh.faces.get(face as usize)?.vertices;
    if corners.len() < 3 {
        return None;
    }
    let points: Vec<DVec3> = (corners.iter())
        .map(|&v| world.transform_point3(mesh.vertices[v as usize]))
        .collect();
    let centre = points.iter().sum::<DVec3>() / points.len() as f64;
    // The world normal from the world corners, so mirrored and
    // non-uniformly scaled items still point the way they face.
    let mut normal = DVec3::ZERO;
    for i in 0..points.len() {
        normal += (points[i] - points[0]).cross(points[(i + 1) % points.len()] - points[0]);
    }
    let normal = normal.normalize_or_zero();
    let size = points.iter().map(|p| p.distance(centre)).fold(0., f64::max);
    (normal != DVec3::ZERO && size > 0.).then(|| [centre, centre + normal * size * 0.5])
}

/// The card's lines as last made, with what they were made from. Views share
/// them.
#[derive(Default)]
pub(crate) struct SelectionNormalsMemo(std::cell::RefCell<Option<MadeLines>>);
struct MadeLines {
    from: Vec<(Shared<Mesh>, Vec<u32>, DMat4)>,
    /// What the lines' points are measured from, so they stay exact far
    /// from the world's centre.
    origin: DVec3,
    lists: Lists,
    /// The frame a view last drew them in.
    drawn: u64,
}

impl SelectionNormalsMemo {
    /// The lines of `sources` and the place they are measured from.
    fn lines(&self, sources: &[Source], frame: u64) -> (Lists, DVec3) {
        let mut made = self.0.borrow_mut();
        let same = made.as_ref().is_some_and(|made| {
            made.from.len() == sources.len()
                && made
                    .from
                    .iter()
                    .zip(sources)
                    .all(|((mesh, faces, world), s)| {
                        Shared::same(mesh, s.mesh) && *world == s.world && faces == s.faces
                    })
        });
        if !same {
            // The old lines go first, so a big selection never holds two.
            *made = None;
            let lines = lines_of(sources);
            let origin = lines.first().map_or(DVec3::ZERO, |line| line[0]);
            let near: Vec<_> = (lines.par_iter())
                .map(|line| line.map(|p| (p - origin).as_vec3()))
                .collect();
            *made = Some(MadeLines {
                from: (sources.iter())
                    .map(|s| (s.mesh.clone(), s.faces.to_vec(), s.world))
                    .collect(),
                origin,
                lists: Lists::lines(&near),
                drawn: frame,
            });
        }
        let made = made.as_mut().expect("made above");
        made.drawn = frame;
        (made.lists.clone(), made.origin)
    }

    /// Lets go of lines no view drew in this frame or the last, also on the
    /// card. A view that doesn't show them can't tell whether another does.
    fn release_unused(&self, frame: u64, card: Option<&gpu::ViewportGpu>) {
        let unused = |made: &mut MadeLines| made.drawn + 1 < frame;
        let unused = self.0.borrow_mut().take_if(unused);
        if let Some(made) = unused {
            made.lists.release(card);
        }
    }
}

impl Operandi {
    /// Draw the selected polygons' normals when this view shows them.
    pub(crate) fn draw_selection_normals(&self, painter: &egui::Painter, r: Rect) {
        let frame = painter.ctx().cumulative_frame_nr();
        let d = &self.display.settings.drawing;
        let sources = if d.selections && d.selection_normals {
            sources(&self.editor.scene)
        } else {
            Vec::new()
        };
        let count: usize = sources.iter().map(|s| s.faces.len()).sum();
        let card = self.viewport_gpu.as_ref();
        if count >= LINES_ON_CARD
            && let Some(gpu) = card
        {
            let paint = self.normals_paint(r, &sources, frame, gpu.state.target_format);
            painter.add(egui_wgpu::Callback::new_paint_callback(r, paint));
            return;
        }
        (self.selection_normals_memo).release_unused(frame, card);
        self.paint_selection_normals(painter, r, &sources);
    }

    /// `draw_selection_normals` for the graphics card.
    fn normals_paint(
        &self,
        r: Rect,
        sources: &[Source],
        frame: u64,
        format: egui_wgpu::wgpu::TextureFormat,
    ) -> MarksPaint {
        let (lists, origin) = self.selection_normals_memo.lines(sources, frame);
        MarksPaint {
            view: self.drawing_view,
            look: Look::Dashed(theme::viewport::selection()),
            projector: self.camera.projector(r),
            world: DMat4::from_translation(origin),
            format,
            lists,
        }
    }

    /// `draw_selection_normals` as shapes, dash by dash.
    fn paint_selection_normals(&self, painter: &egui::Painter, r: Rect, sources: &[Source]) {
        let stroke = Stroke::new(DASHED_WIDTH, theme::viewport::selection());
        for [a, b] in lines_of(sources) {
            if let (Some((a, _)), Some((b, _))) =
                (self.camera.project(a, r), self.camera.project(b, r))
            {
                painter.extend(egui::Shape::dashed_line(&[a, b], stroke, DASH, DASH));
            }
        }
    }
}

#[cfg(test)]
#[path = "selection_normals_tests.rs"]
mod tests;
