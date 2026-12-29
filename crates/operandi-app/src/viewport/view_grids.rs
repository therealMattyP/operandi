//! The grids a 3D view draws under the scene: the viewport grid, the work
//! plane's grid, the ground axes and the zero lines of Top/Front/Side.
//! Was a section of `view_ui` (untangle batch 7).
use super::*;

impl Operandi {
    /// The view's grid layers, in drawing order, and the grid's line for
    /// View Information ("Ground XZ: 0.1 m minor").
    pub(crate) fn view_grids(
        &self,
        ctx: &Context,
        r: Rect,
        plane: u8,
        plane_center: DVec3,
    ) -> (Vec<grid::PlaneGrid>, String) {
        let mut grids = Vec::new();
        // #807: a transparent playblast leaves the grid out.
        if self.playblast_clear() || self.advanced_widgets_hidden() {
            return (grids, String::new());
        }
        // Show Grid / Show Work Plane (Viewport Properties > Visibility):
        // the work plane counts as moved once it is fixed or centred
        // off the origin. Its grid draws only then, unless the view asks
        // for it always; it is never folded into the ground grid.
        let drawing = self.display.settings.drawing;
        let work_plane_moved = {
            let w = &self.editor.scene.workplane;
            w.fixed || w.center != DVec3::ZERO
        };
        let work_plane_grid = drawing.work_plane_grid(work_plane_moved);
        // WP-96: a flat view turned onto the work plane draws its grid only.
        let turned = self.camera.turned();
        let floor_grid = turned.is_none() && drawing.floor_grid(work_plane_moved, work_plane_grid);
        let ground_plane = crate::camera::ground_plane();
        let axis_plane = grid::axis_view_plane(&self.camera);
        // #1065: the ground is edge-on in the upright axis views. Put their
        // lattice on the same world plane as their center lines.
        let grid_plane = axis_plane.unwrap_or(ground_plane);
        // A plane aligned onto a slanted selection draws turned (WP-01).
        let work_plane_turn = match turned {
            Some(turned) => Some(turned.grid_axes(plane)),
            None => {
                let w = &self.editor.scene.workplane;
                w.rotation.filter(|_| w.fixed).map(|_| w.frame())
            }
        };
        let grid_step = match (work_plane_grid, work_plane_turn) {
            (true, Some(frame)) => grid::spacing_along(&self.camera, r, frame.y_axis, plane_center),
            (true, None) => grid::spacing(&self.camera, r, plane, plane_center),
            (false, _) => grid::spacing(&self.camera, r, grid_plane, DVec3::ZERO),
        };
        let grid_label = if work_plane_grid {
            format!("Work plane: {grid_step} m minor")
        } else if floor_grid {
            let kind = if grid_plane == ground_plane {
                "Ground"
            } else {
                "Grid"
            };
            let plane_name = ["XZ", "YZ", "XY"][usize::from(grid_plane)];
            format!("{kind} {plane_name}: {grid_step} m minor")
        } else {
            "Grid hidden".into()
        };
        let fade = drawing.faded_grid;
        // Separate layers preserve grid visibility even when the
        // coincident workplane grid is made fully transparent.
        if floor_grid {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane: grid_plane,
                    turn: None,
                    center: DVec3::ZERO,
                    axes: grid::Axes::Hidden,
                    workplane: false,
                    visible: true,
                    opacity: 1.,
                    zero_axes: false,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        if work_plane_grid || self.axes {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane,
                    turn: work_plane_turn,
                    center: plane_center,
                    axes: if self.axes {
                        grid::Axes::Colored
                    } else {
                        grid::Axes::Hidden
                    },
                    workplane: true,
                    visible: work_plane_grid,
                    opacity: f32::from(self.viewport_preferences.workplane_opacity) / 100.,
                    zero_axes: false,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        // Ground axes stay on world X/Z, independently of the active
        // construction plane and its display opacity. Draw over grid
        // lattices so a coincident workplane cannot wash out their tint.
        // Never add an idle Y axis; tool and corner-badge Y cues remain.
        // Top/Bottom: the zero lines below lie exactly on the ground axes
        // and replace them; their anti-aliased edges would otherwise let
        // the light tint show through the dark line.
        let zero_plane = axis_plane.filter(|_| floor_grid);
        // Faded Grid Color Axes off, or Draw Faded Grid off, leaves them
        // grey (GS-31/32). They belong to the ground grid and hide with it
        // (GS-31a).
        let ground_axes = if drawing.grid_axes && fade {
            grid::Axes::Colored
        } else {
            grid::Axes::Grey
        };
        if drawing.ground_axes && floor_grid && zero_plane != Some(ground_plane) {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane: ground_plane,
                    turn: None,
                    center: DVec3::ZERO,
                    axes: ground_axes,
                    workplane: false,
                    visible: false,
                    opacity: 1.,
                    zero_axes: false,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        // Top/Front/Side: a dark line through zero on each of the two axes
        // the view shows, drawn last so it reads over the grid and the
        // tinted axes: the world's, or in a turned view the work plane's.
        // Follows the grid's visibility.
        let zero_lines = match turned {
            Some(_) => work_plane_grid.then_some((plane, work_plane_turn, plane_center)),
            None => zero_plane.map(|plane| (plane, None, DVec3::ZERO)),
        };
        if let Some((plane, turn, center)) = zero_lines {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane,
                    turn,
                    center,
                    axes: grid::Axes::Hidden,
                    workplane: false,
                    visible: false,
                    opacity: 1.,
                    zero_axes: true,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        (grids, grid_label)
    }

    /// The view's background: a flat colour, the gradient or the
    /// environment's own gradient.
    pub(super) fn paint_view_background(&self, painter: &Painter, r: Rect) {
        match self.display.settings.drawing.background {
            view_display::Background::None => {
                painter.rect_filled(r, 0., palette::background());
            }
            view_display::Background::Gradient => {
                let (top, bottom) = (palette::background_top(), palette::background());
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(r.left_top(), top);
                mesh.colored_vertex(r.right_top(), top);
                mesh.colored_vertex(r.right_bottom(), bottom);
                mesh.colored_vertex(r.left_bottom(), bottom);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                painter.add(mesh);
            }
            view_display::Background::Environment => {
                self.paint_environment_background(painter, r);
            }
        }
    }
}
