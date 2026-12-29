//! Counts the viewport's mesh draw calls, for the huge-scene test
//! (huge_scene_tests.rs) and other speed probes: each call costs driver
//! time whatever it draws, so a scene of many small items is slow by its
//! call count long before its triangle count (a tester's scene fell from
//! 2 to 30 frames a second when its calls were batched, 2026-12-05).
//!
//! Counted where the calls are made: mesh fill and wire from the shared
//! arenas (gpu_arena.rs), an item's own buffers (gpu_chunks.rs), pulled
//! wire (wire_pull.rs) and subdivision patches (subd_gpu.rs). Overlays,
//! the grid and the backdrop are not counted: their number doesn't grow
//! with the scene.
//!
//! Only test builds keep the count (the probes are tests); in the app
//! `count` does nothing.
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};

/// Every counted call since the test program started, all views and
/// tests together. One relaxed add a call is far below the call's own
/// cost.
#[cfg(test)]
static CALLS: AtomicU64 = AtomicU64::new(0);

/// Records one draw call; call it beside the call itself.
#[inline]
pub(crate) fn count() {
    #[cfg(test)]
    CALLS.fetch_add(1, Ordering::Relaxed);
}

/// The calls counted so far. A probe reads it before and after a frame
/// and takes the difference (`ViewportGpu::draw_calls`); run alone, since
/// tests drawing at the same time count into it too.
#[cfg(test)]
pub(crate) fn total() -> u64 {
    CALLS.load(Ordering::Relaxed)
}

/// Wire strokes sent to the card since the test program started: all of
/// them; those of meshes whose wire the view cut down first (a big mesh
/// under Fade Wireframe on Small Polygons, gpu.rs `faded_wire`); and of
/// those, the ones sent as never-fading strokes alone (`WireRun::Features`;
/// the rest went as whole clusters, faded or not).
#[cfg(test)]
static WIRE: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// Records the wire strokes sent for one mesh: `strokes` in all, `kept` of
/// them as never-fading strokes alone; `cut`: the view had cut its wire
/// down to these first. Call it beside the draw.
#[inline]
pub(crate) fn wire(strokes: u64, kept: u64, cut: bool) {
    #[cfg(test)]
    {
        WIRE[0].fetch_add(strokes, Ordering::Relaxed);
        if cut {
            WIRE[1].fetch_add(strokes, Ordering::Relaxed);
            WIRE[2].fetch_add(kept, Ordering::Relaxed);
        }
    }
    #[cfg(not(test))]
    let _ = (strokes, kept, cut);
}

/// The wire strokes sent so far: all, those of cut-down wires, and of
/// those the never-fading ones sent alone. Read before and after a frame,
/// as `total`.
#[cfg(test)]
pub(crate) fn wire_sent() -> [u64; 3] {
    [0, 1, 2].map(|k| WIRE[k].load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use crate::*;

    /// A frame that draws a mesh on a graphics device makes counted calls.
    #[test]
    fn drawing_a_mesh_counts_its_calls() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            return;
        };
        let ctx = Context::default();
        theme::install(&ctx);
        let mut a = Operandi::empty();
        a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
        a.run(Command::NewMesh);
        a.editor.scene.active_mut().unwrap().mesh =
            crate::graphics::drawing_equivalence_tests::wavy(4).into();
        a.frame(false);
        // The first frame is the one counted: a second with nothing
        // changed keeps the picture and draws nothing (measured 0 calls).
        let before = a.viewport_gpu.as_ref().unwrap().draw_calls();
        crate::tests::draw(&mut a, &ctx, vec2(900., 600.), vec![]);
        let after = a.viewport_gpu.as_ref().unwrap().draw_calls();
        assert!(after > before, "the mesh's fill and wire are drawn");
    }
}
