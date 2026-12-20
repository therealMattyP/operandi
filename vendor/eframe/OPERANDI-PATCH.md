# Operandi's patched eframe

This is eframe 0.33.3 from crates.io (by Emil Ernerfeldt and the egui
contributors, MIT OR Apache-2.0), with the change in `operandi.patch`.

**Why (#748):** on macOS, dragging the main window's left (or top) edge
made the panels on the far side jitter. eframe keeps the Metal layer's
`presentsWithTransaction` on while a resize is in progress, so each new
frame lands together with the window's new size (egui #903, eframe
0.33.2). It decides the resize is over at the first window event that
isn't a resize. Dragging the left or top edge also moves the window, so
macOS sends a `Moved` event between the `Resized` ones: eframe switched
the setting off and on again (reconfiguring the surface each time) on
every frame of the drag, and the stale, stretched picture showed through.
Dragging the right or bottom edge sends no `Moved`, which is why only the
left edge jittered.

**What the patch does** (`src/native/wgpu_integration.rs`,
`run_ui_and_paint`'s event handler): a `Moved` event no longer ends the
resize.

**Custom pointers (#1144, 2026-12-11):** winit makes a custom pointer
image only from the event loop, so `run_ui_and_paint` calls
`egui_winit::operandi_cursor::prepare(event_loop)` each frame; it makes
the app's navigation pointers once. See vendor/egui-winit/OPERANDI-PATCH.md.

Nothing else changes.

**Upgrading eframe/egui:** copy the new eframe release here, re-apply
`operandi.patch` (`patch -p0 < operandi.patch` from this folder, or by
hand), and build. Drop this copy once eframe stops ending the resize on
`Moved` and egui can show custom pointer images.
