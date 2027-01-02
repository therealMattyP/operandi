//! Drawing and picking kit item drawings in a 3D view.
//!
//! Depth-tested lines, rings and polylines become stroke lists kept on the
//! graphics card (the Show UV Seam path, `WorldDraw::kit_drawings`), built
//! once per drawing, selection colour and placement: orbiting re-uses
//! them, and a drag moves them through a matrix. Depth-tested points are
//! camera-facing crosses of constant size, built each frame like a tool's.
//! Preview meshes become a shaded geometry kept with the meshes
//! (`WorldDraw::items`), drawn and selected like one but never editable.
//! Overlay marks and labels are painted on top with the locators.
use super::Drawing;
use crate::gpu_scene::{EdgeVertex, ItemGeometry, Tint, WorldVertex};
use crate::viewport::kit_tool::draw::color;
use crate::{Camera, DVec3, Pos2, Rect, egui};
use glam::DMat4;
use operandi_core::fxhash::FxHashMap;
use operandi_core::kits::kit_draw_check;
use operandi_kit_api::interaction::{Depth, DrawPrimitive, Primitive, Space, ThemeRole};
use std::sync::Arc;

/// The width of a drawn line, in points (a tool guide's).
const GUIDE_WIDTH: f32 = 1.5;
/// A point's cross reaches this far from its centre, in points.
const POINT_RADIUS: f32 = 5.;
const LABEL_SIZE: f32 = 12.;
/// A dashed polyline's dash and gap on screen, in points.
const DASH: f32 = 4.;
const GAP: f32 = 3.;
/// A depth-tested dashed polyline is dashed in its own space: its extent
/// holds this many dash-and-gap periods, so the pattern scales with it
/// (provisional: a kit item has no screen size of its own).
const DASH_PERIODS: f64 = 48.;
/// The dash's share of a period.
const DASH_SHARE: f64 = 0.6;

/// The colour of `role` on an item that is selected or not. A selected
/// item's guides take the selection colour, like a locator's.
pub(crate) fn role_color(role: ThemeRole, selected: bool) -> egui::Color32 {
    if selected && role == ThemeRole::Guide {
        crate::theme::viewport::selection()
    } else {
        color(role)
    }
}

/// The colour `draw` is drawn in (UIC-331): the kit's own colour when it
/// gives one, else its role's; a selected item's selection colour wins
/// over the kit's, so selecting an item looks the same with or without.
pub(crate) fn draw_color(draw: &DrawPrimitive, selected: bool) -> egui::Color32 {
    match draw.color {
        Some(rgb) if !selected => srgb(rgb),
        _ => role_color(draw.role, selected),
    }
}

/// An sRGB colour from 0-1 channels, as kits give them.
fn srgb([r, g, b]: [f32; 3]) -> egui::Color32 {
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    egui::Color32::from_rgb(byte(r), byte(g), byte(b))
}

/// Where a mark's coordinates are, as a world matrix.
fn placement(draw: &DrawPrimitive, world: DMat4) -> DMat4 {
    match draw.space {
        Space::ItemMetres => world,
        _ => DMat4::IDENTITY,
    }
}

/// `draw`'s straight pieces in world space; a dashed polyline's dashes.
pub(crate) fn world_segments(draw: &DrawPrimitive, world: DMat4) -> Vec<[DVec3; 2]> {
    let matrix = placement(draw, world);
    let pieces = kit_draw_check::segments(&draw.primitive);
    let place = |[a, b]: [[f64; 3]; 2]| {
        [
            matrix.transform_point3(DVec3::from(a)),
            matrix.transform_point3(DVec3::from(b)),
        ]
    };
    if !kit_draw_check::dashed(&draw.primitive) {
        return pieces.into_iter().map(place).collect();
    }
    let (lo, hi) = pieces.iter().flatten().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(DVec3::from(*p)), hi.max(DVec3::from(*p))),
    );
    let period = (hi - lo).length() / DASH_PERIODS;
    if period.is_nan() || period <= 0. {
        return pieces.into_iter().map(place).collect();
    }
    let mut out = Vec::new();
    for [a, b] in pieces {
        let (a, b) = (DVec3::from(a), DVec3::from(b));
        let length = a.distance(b);
        let mut at = 0.;
        while at < length {
            let end = (at + period * DASH_SHARE).min(length);
            let piece = [a.lerp(b, at / length), a.lerp(b, end / length)];
            out.push(piece.map(|p| matrix.transform_point3(p)));
            at += period;
        }
    }
    out
}

struct StrokeEntry {
    drawing: u64,
    selected: bool,
    palette: u64,
    matrix: DMat4,
    strokes: Arc<Vec<EdgeVertex>>,
    generation: u64,
}

/// Each drawn item's depth-tested strokes, as the graphics card keeps them.
#[derive(Default)]
pub(crate) struct StrokeCache(FxHashMap<u64, StrokeEntry>);

impl StrokeCache {
    pub(super) fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.0.retain(|id, _| keep(*id));
    }

    /// `item`'s depth-tested strokes, their generation and the matrix to
    /// draw them through (`gpu_scene::delta`): rebuilt when the drawing,
    /// the selection, the colours or (outside a drag) the placement change.
    pub(crate) fn strokes(
        &mut self,
        item: u64,
        drawing: &Drawing,
        world: DMat4,
        selected: bool,
        live: bool,
    ) -> (Arc<Vec<EdgeVertex>>, u64, glam::Mat4) {
        let palette = crate::theme::viewport_generation();
        if let Some(entry) = self.0.get(&item)
            && entry.drawing == drawing.id
            && entry.selected == selected
            && entry.palette == palette
            && let Some(d) = crate::gpu_scene::delta(world, entry.matrix, live)
        {
            return (entry.strokes.clone(), entry.generation, d);
        }
        let mut out = Vec::new();
        for draw in drawing
            .list
            .iter()
            .filter(|draw| draw.depth == Depth::Tested)
        {
            let color = draw_color(draw, selected);
            for [a, b] in world_segments(draw, world) {
                crate::gpu_scene::stroke_width(&mut out, a, b, GUIDE_WIDTH, color);
            }
        }
        let strokes = Arc::new(out);
        let generation = crate::gpu_scene::fresh_generation();
        self.0.insert(
            item,
            StrokeEntry {
                drawing: drawing.id,
                selected,
                palette,
                matrix: world,
                strokes: strokes.clone(),
                generation,
            },
        );
        (strokes, generation, glam::Mat4::IDENTITY)
    }
}

struct MeshEntry {
    drawing: u64,
    palette: u64,
    matrix: DMat4,
    geometry: Arc<ItemGeometry>,
    generation: u64,
}

/// Each drawn item's preview meshes as one shaded geometry, kept on the
/// graphics card with the meshes (`WorldDraw::items`).
#[derive(Default)]
pub(crate) struct MeshCache(FxHashMap<u64, MeshEntry>);

impl MeshCache {
    pub(super) fn retain(&mut self, keep: impl Fn(u64) -> bool) {
        self.0.retain(|id, _| keep(*id));
    }

    /// `item`'s preview meshes, their generation and the matrix to draw
    /// them through, or `None` when the drawing has none. Built in world
    /// space once per drawing, colours and (outside a drag) placement,
    /// like the strokes; selection draws on the graphics card.
    pub(crate) fn mesh(
        &mut self,
        item: u64,
        drawing: &Drawing,
        world: DMat4,
        live: bool,
    ) -> Option<(Arc<ItemGeometry>, u64, glam::Mat4)> {
        if !drawing.has_mesh() {
            self.0.remove(&item);
            return None;
        }
        let palette = crate::theme::viewport_generation();
        if let Some(entry) = self.0.get(&item)
            && entry.drawing == drawing.id
            && entry.palette == palette
            && let Some(d) = crate::gpu_scene::delta(world, entry.matrix, live)
        {
            return Some((entry.geometry.clone(), entry.generation, d));
        }
        let mut fill = Vec::new();
        for draw in &drawing.list {
            if let Primitive::Mesh {
                points,
                triangles,
                colors,
            } = &draw.primitive
            {
                let matrix = placement(draw, world);
                let base = draw_color(draw, false);
                append_fill(&mut fill, matrix, points, triangles, colors, base);
            }
        }
        let geometry = Arc::new(ItemGeometry {
            fill,
            ..Default::default()
        });
        let generation = crate::gpu_scene::fresh_generation();
        self.0.insert(
            item,
            MeshEntry {
                drawing: drawing.id,
                palette,
                matrix: world,
                geometry: geometry.clone(),
                generation,
            },
        );
        Some((geometry, generation, glam::Mat4::IDENTITY))
    }
}

/// A preview mesh's triangles as flat-shaded fill corners in world space,
/// wound for the placement (a mirroring matrix turns them over).
fn append_fill(
    fill: &mut Vec<WorldVertex>,
    matrix: DMat4,
    points: &[[f64; 3]],
    triangles: &[[u32; 3]],
    colors: &[[f32; 3]],
    base: egui::Color32,
) {
    let flip = matrix.determinant() < 0.;
    let color = |c: u32| colors.get(c as usize).copied().map_or(base, srgb);
    for &[a, b, c] in triangles {
        let order = if flip { [a, c, b] } else { [a, b, c] };
        let p = order.map(|k| matrix.transform_point3(DVec3::from(points[k as usize])));
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        for (k, at) in order.into_iter().zip(p) {
            let color = color(k);
            fill.push(WorldVertex {
                position: at.as_vec3().to_array(),
                normal: normal.as_vec3().to_array(),
                color,
                map: color,
                uv: crate::uv_checker::NO_UV,
                program: 0,
                tint: Tint::default(),
            });
        }
    }
}

/// Depth-tested points as two camera-facing strokes each, a fixed size on
/// screen, for this frame's shared overlay.
pub(crate) fn append_tested_points(
    drawing: &Drawing,
    world: DMat4,
    selected: bool,
    camera: &Camera,
    rect: Rect,
    edges: &mut Vec<EdgeVertex>,
) {
    let (_, right, up, _) = camera.basis();
    for draw in drawing
        .list
        .iter()
        .filter(|draw| draw.depth == Depth::Tested)
    {
        let Primitive::Point { position } = draw.primitive else {
            continue;
        };
        let point = placement(draw, world).transform_point3(DVec3::from(position));
        let Some(scale) = camera.metres_per_pixel(point, rect) else {
            continue;
        };
        let color = draw_color(draw, selected);
        for axis in [right, up] {
            let delta = axis * scale * f64::from(POINT_RADIUS);
            crate::gpu_scene::stroke_width(edges, point - delta, point + delta, GUIDE_WIDTH, color);
        }
    }
}

/// Paint `drawing`'s overlay marks and labels; with `tested` also its
/// depth-tested ones (a view without the graphics-card path).
pub(crate) fn paint(
    drawing: &Drawing,
    world: DMat4,
    selected: bool,
    camera: &Camera,
    rect: Rect,
    painter: &egui::Painter,
    tested: bool,
) {
    for draw in &drawing.list {
        if draw.depth == Depth::Tested && !tested {
            continue;
        }
        let color = draw_color(draw, selected);
        let stroke = egui::Stroke::new(GUIDE_WIDTH, color);
        let at = |p: [f64; 3]| {
            camera.project(
                placement(draw, world).transform_point3(DVec3::from(p)),
                rect,
            )
        };
        match &draw.primitive {
            Primitive::Point { position } => {
                if let Some((point, _)) = at(*position) {
                    painter.circle_filled(point, POINT_RADIUS, color);
                }
            }
            Primitive::Label { position, text } => {
                if let Some((point, _)) = at(*position) {
                    painter.text(
                        point,
                        egui::Align2::LEFT_BOTTOM,
                        text,
                        egui::FontId::proportional(LABEL_SIZE),
                        color,
                    );
                }
            }
            primitive => {
                let dashed = kit_draw_check::dashed(primitive);
                let screen = draw.depth == Depth::Overlay && dashed;
                // Overlay dashes are dashed on screen; tested ones in item space.
                let segments = if screen {
                    let m = placement(draw, world);
                    kit_draw_check::segments(primitive)
                        .into_iter()
                        .map(|[a, b]| {
                            [
                                m.transform_point3(DVec3::from(a)),
                                m.transform_point3(DVec3::from(b)),
                            ]
                        })
                        .collect()
                } else {
                    world_segments(draw, world)
                };
                for [a, b] in segments {
                    if let Some((a, b)) = camera.project_segment(a, b, rect) {
                        if screen {
                            painter.extend(egui::Shape::dashed_line(&[a, b], stroke, DASH, GAP));
                        } else {
                            painter.line_segment([a, b], stroke);
                        }
                    }
                }
            }
        }
    }
}

/// How far `p` is from `drawing`'s nearest line, ring, polyline or point
/// on screen, in points (labels don't pick); 0 over its preview mesh.
pub(crate) fn distance(
    drawing: &Drawing,
    world: DMat4,
    camera: &Camera,
    rect: Rect,
    p: Pos2,
) -> Option<f32> {
    let mut nearest: Option<f32> = None;
    let mut near = |d: f32| nearest = Some(nearest.map_or(d, |n| n.min(d)));
    for draw in &drawing.list {
        match &draw.primitive {
            Primitive::Label { .. } | Primitive::Sdf { .. } => {}
            Primitive::Mesh {
                points, triangles, ..
            } => {
                if mesh_covers(placement(draw, world), points, triangles, camera, rect, p) {
                    near(0.);
                }
            }
            Primitive::Point { position } => {
                let point = placement(draw, world).transform_point3(DVec3::from(*position));
                if let Some((q, _)) = camera.project(point, rect) {
                    near(q.distance(p));
                }
            }
            _ => {
                for [a, b] in world_segments(draw, world) {
                    if let Some((a, b)) = camera.project_segment(a, b, rect) {
                        near(crate::input::segment_distance(p, a, b));
                    }
                }
            }
        }
    }
    for surface in &drawing.surfaces {
        if surface_covers(world, surface.bounds, camera, rect, p) {
            near(0.);
        }
    }
    nearest
}

/// Whether a preview mesh covers `p` on screen: a triangle with all three
/// corners in front of the camera holds it. Hidden triangles count too, as
/// a locator's shape picks through what is in front of it.
fn mesh_covers(
    matrix: DMat4,
    points: &[[f64; 3]],
    triangles: &[[u32; 3]],
    camera: &Camera,
    rect: Rect,
    p: Pos2,
) -> bool {
    let screen: Vec<Option<Pos2>> = points
        .iter()
        .map(|q| {
            camera
                .project(matrix.transform_point3(DVec3::from(*q)), rect)
                .map(|(s, _)| s)
        })
        .collect();
    let corner = |c: u32| screen.get(c as usize).copied().flatten();
    triangles.iter().any(|[a, b, c]| {
        let (Some(a), Some(b), Some(c)) = (corner(*a), corner(*b), corner(*c)) else {
            return false;
        };
        let side = |u: Pos2, v: Pos2| (v - u).x * (p - u).y - (v - u).y * (p - u).x;
        let (ab, bc, ca) = (side(a, b), side(b, c), side(c, a));
        (ab >= 0. && bc >= 0. && ca >= 0.) || (ab <= 0. && bc <= 0. && ca <= 0.)
    })
}

impl crate::viewport::KitItemDrawings for super::ItemDraws {
    fn add_to_world(
        &mut self,
        draw: &mut crate::gpu::WorldDraw,
        item: crate::viewport::KitItemView<'_>,
    ) -> Option<std::time::Duration> {
        let drawing = self.drawing(item.id).cloned()?;
        let again = add_surfaces(draw, &drawing, &item);
        let (strokes, generation, placement) =
            self.strokes
                .strokes(item.id, &drawing, item.world, item.selected, item.live);
        if !strokes.is_empty() {
            draw.kit_drawings
                .push((item.id, generation, strokes, placement));
        }
        if let Some((geometry, generation, placement)) =
            self.meshes.mesh(item.id, &drawing, item.world, item.live)
        {
            // Drawn like an inactive mesh, highlighted whole when selected;
            // nothing edits it. A preview has no wire of its own, so where
            // inactive meshes are wires only (Performance and Quality) it
            // takes the active meshes' look, or only its selection
            // highlight would show (#3206).
            let [active, inactive] = &draw.looks;
            let group = if active.fills() && !inactive.fills() {
                crate::gpu::LookGroup::Active
            } else {
                crate::gpu::LookGroup::Inactive
            };
            draw.items
                .push((item.id, generation, geometry, None, group, placement));
            if item.selected {
                draw.whole_selected.insert(item.id);
            }
        }
        append_tested_points(
            &drawing,
            item.world,
            item.selected,
            item.camera,
            item.rect,
            &mut draw.overlay.edges,
        );
        again
    }
}

/// Queue `drawing`'s ray marched surfaces for `graphics/kit_raymarch_gpu.rs`.
/// Answers when to draw again, while a changed surface marches coarser.
fn add_surfaces(
    draw: &mut crate::gpu::WorldDraw,
    drawing: &Drawing,
    item: &crate::viewport::KitItemView<'_>,
) -> Option<std::time::Duration> {
    use crate::graphics::kit_raymarch_gpu::{self, Payload};
    if drawing.surfaces.is_empty() {
        return None;
    }
    let changed = drawing.changed.then_some(drawing.came);
    let (half, again) =
        kit_raymarch_gpu::half_now(item.half_while_moving, item.navigating, changed);
    for (index, surface) in drawing.surfaces.iter().enumerate() {
        draw.kinds.push(crate::graphics::item_kinds_gpu::KindDraw {
            kind: kit_raymarch_gpu::KIND,
            item: item.id,
            world: item.world,
            selected: item.selected,
            payload: Arc::new(Payload {
                shader: surface.shader.clone(),
                shader_key: surface.key,
                params: surface.params.clone(),
                params_key: (drawing.id, index),
                bounds: surface.bounds,
                half,
            }),
        });
    }
    again
}

/// The twelve triangles of a box's faces, by corner (bit 0 x, 1 y, 2 z).
const BOX_TRIANGLES: [[u32; 3]; 12] = [
    [0, 1, 3],
    [0, 3, 2],
    [4, 6, 7],
    [4, 7, 5],
    [0, 4, 5],
    [0, 5, 1],
    [2, 3, 7],
    [2, 7, 6],
    [0, 2, 6],
    [0, 6, 4],
    [1, 5, 7],
    [1, 7, 3],
];

/// Whether a surface's bounds box covers `p` on screen. The surface
/// itself is traced on the graphics card, so a click anywhere on its box
/// picks it (as a VDB Volume's box does).
fn surface_covers(world: DMat4, bounds: [DVec3; 2], camera: &Camera, rect: Rect, p: Pos2) -> bool {
    let [lo, hi] = bounds;
    let corners: Vec<[f64; 3]> = (0..8)
        .map(|i| {
            [
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            ]
        })
        .collect();
    mesh_covers(world, &corners, &BOX_TRIANGLES, camera, rect, p)
}
