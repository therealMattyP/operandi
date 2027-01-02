## What's new

- **Top**, **Front**, **Right** and their opposites start in **Wireframe** in new views, as in **Four Views**. **Perspective** still starts in **Performance**. A style you pick in a view stays in its layout.

## Build log

- Flat views start in the built-in Wireframe preset (the maintainer, 2027-01-01, out of #3226). This replaces "every view starts on the same preset" (2026-12-20) for flat views. `Operandi::new_view_display_in` in `settings/viewport_preferences.rs` picks the start from the view's type. A saved **Default for 3D Viewport** still wins. Tests: the last six in `view/preset_switch_tests.rs`.
- At launch a flat view opens in Wireframe, or in Performance if it was left there; never in Quality (the 2026-12-20 rule about heavy scenes stays).
- `make_quad` gave its new views the bare `Settings::default()`, not the new-view look; now it uses the new-view look, and a launch gives views saved with those bare defaults the new start.
- Switching a view's type keeps its style, as measured (FVS-01 to FVS-12): the style belongs to the view, not the type. Test: `a_type_switch_keeps_the_style`.
- Wire opacity and background stay ours; the reference differs in flat views. The reference starts only its four-view layout's flat views in Wireframe (FVS, 2027-01-02); starting every new flat view that way is ours. Splitting a view copies its style, as measured.
- Not hand-checked.
