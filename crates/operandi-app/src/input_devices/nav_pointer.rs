//! The three navigation pointers (#1144, spec NC-21..23): orbit, pan and
//! zoom, drawn here in code as small white shapes with a dark outline so
//! they read on any background. The computer draws them as its pointer
//! (egui-winit's `operandi_cursor`), so they keep up with the mouse.
//! Original artwork: a ring with an arrowhead, four arrowheads, and a
//! magnifying glass.
use super::pointer_art::{self, Art, Part};
use crate::input::NavigationKind;

/// Side of a pointer image, in points; the hot spot is its centre (NC-20).
const SIZE: f32 = 24.;

/// A navigation pointer shape, in the order the images are handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavPointer {
    Orbit = 0,
    Pan = 1,
    Zoom = 2,
}

/// The navigation pointer for `kind`: it goes with the navigation family,
/// keyed to the action, not the keys (NC-11, NC-24): orbit, roll and look
/// around show orbit; every pan shows pan; zoom and box zoom show zoom.
pub(crate) fn pointer(kind: NavigationKind) -> NavPointer {
    match kind {
        NavigationKind::Orbit | NavigationKind::Roll | NavigationKind::Look => NavPointer::Orbit,
        NavigationKind::Pan | NavigationKind::PanVertical => NavPointer::Pan,
        NavigationKind::Zoom | NavigationKind::BoxZoom => NavPointer::Zoom,
    }
}

/// Shows `kind`'s pointer this frame: Operandi's own shape, or `fallback`
/// where that can't be made. Call it every frame it should stay; it wins
/// over any other pointer the frame asks for (a tool's, NC-29).
pub(crate) fn show(
    ctx: &eframe::egui::Context,
    kind: NavigationKind,
    fallback: eframe::egui::CursorIcon,
) {
    ctx.set_cursor_icon(fallback);
    pointer_art::request(ctx, pointer_art::NAVIGATION + pointer(kind) as usize, None);
}

/// How many navigation pointers there are.
pub(super) const COUNT: usize = 3;

/// The navigation pointers, in `NavPointer` order.
pub(super) fn art() -> [Art; COUNT] {
    [NavPointer::Orbit, NavPointer::Pan, NavPointer::Zoom].map(|p| Art {
        parts: parts(p),
        size: SIZE,
        hot_spot: SIZE / 2.,
    })
}

/// The parts of `pointer`, centred in a `SIZE` image.
fn parts(pointer: NavPointer) -> Vec<Part> {
    let c = SIZE / 2.;
    match pointer {
        NavPointer::Orbit => {
            // Three quarters of a ring, open at the top right, with an
            // arrowhead on the right-hand end pointing up the gap.
            let (r, w) = (6.5, 2.);
            let (from, to) = (100_f32.to_radians(), 370_f32.to_radians());
            let end = [c + r * to.cos(), c - r * to.sin()];
            // The way the arc runs at its end (counter-clockwise, y down).
            let along = [-to.sin(), -to.cos()];
            let across = [along[1], -along[0]];
            let (half, reach) = (3.5, 4.5);
            vec![
                Part::Arc([c, c], r, from, to, w),
                Part::Triangle([
                    [end[0] + across[0] * half, end[1] + across[1] * half],
                    [end[0] - across[0] * half, end[1] - across[1] * half],
                    [end[0] + along[0] * reach, end[1] + along[1] * reach],
                ]),
            ]
        }
        NavPointer::Pan => {
            // Four arrowheads around an empty centre.
            let (near, far, half) = (5., 10., 3.);
            [[0., -1.], [0., 1.], [-1., 0.], [1., 0.]]
                .into_iter()
                .map(|[x, y]: [f32; 2]| {
                    let base = [c + x * near, c + y * near];
                    Part::Triangle([
                        [base[0] + y * half, base[1] + x * half],
                        [base[0] - y * half, base[1] - x * half],
                        [c + x * far, c + y * far],
                    ])
                })
                .collect()
        }
        NavPointer::Zoom => {
            // A round lens up and left, its handle down to the right.
            let lens = [c - 2., c - 2.];
            let r = 5.;
            let rim = std::f32::consts::FRAC_1_SQRT_2 * r;
            vec![
                Part::Ring(lens, r, 2.),
                Part::Line([lens[0] + rim, lens[1] + rim], [c + 7., c + 7.], 3.),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NC-24: the shape goes with the navigation family.
    #[test]
    fn roll_and_look_show_orbit_every_pan_shows_pan_box_zoom_shows_zoom() {
        use NavigationKind::*;
        for (kind, shape) in [
            (Orbit, NavPointer::Orbit),
            (Roll, NavPointer::Orbit),
            (Look, NavPointer::Orbit),
            (Pan, NavPointer::Pan),
            (PanVertical, NavPointer::Pan),
            (Zoom, NavPointer::Zoom),
            (BoxZoom, NavPointer::Zoom),
        ] {
            assert_eq!(pointer(kind), shape, "{kind:?}");
        }
    }

    /// Each pointer is a white shape with a dark rim on a clear ground,
    /// and the three differ.
    #[test]
    fn pointers_are_white_with_a_dark_rim_and_distinct() {
        let images = art().map(|a| a.image(1.).rgba);
        for im in &images {
            assert_eq!(im.len(), SIZE as usize * SIZE as usize * 4);
            let px = |i: usize| &im[i * 4..i * 4 + 4];
            let count = SIZE as usize * SIZE as usize;
            assert!(
                (0..count).any(|i| px(i) == [255, 255, 255, 255]),
                "white fill"
            );
            assert!(
                (0..count).any(|i| px(i)[0] == 0 && px(i)[3] > 200),
                "dark rim"
            );
            assert_eq!(px(0)[3], 0, "clear corner");
        }
        assert_ne!(images[0], images[1]);
        assert_ne!(images[1], images[2]);
        // Pan has an empty centre (NC-22).
        let centre = (SIZE as usize / 2 * SIZE as usize + SIZE as usize / 2) * 4;
        assert_eq!(images[1][centre + 3], 0);
    }
}
