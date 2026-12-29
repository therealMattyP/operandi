## What's new

- **Cloth dropped on resting sand lands on it.** A sheet that fell onto a sand bed used to sink straight through to the ground. The cloth now carries the real mass of the sand it touches, so it stops on the bed like two masses meeting.
- **A sheet made in the app (XPBD) dropped on sand no longer blows the bed apart.** XPBD cloth now steps the frame in as many slices as VBD cloth (one per substep, up to 20) instead of 4 when it meets sand or other cloth.
- **Cloth hit by another cloth carries that cloth's mass too**, so a heavy soft body pushing a light sheet no longer throws the sheet about as hard.
- **Light cloth on sand or snow comes to rest, and so does a heap on a sheet.** A thin, light ribbon dropped on snow sprang about at up to 150 m/s, and the app's parachute threw its box off the snow after about five seconds. A sand heap on a hammock sometimes kept rocking. Cloth now lands on the material and stays there. (Found and fixed in the machine-physics work.)

## Build log

- New test `a_sheet_dropped_on_resting_sand_lands_on_it`: a loose sheet dropped from 45 cm on a 20 cm bed. Before: on the ground (1 cm) from frame 12. After: its middle stays on the sand (0.18 m at frame 12, above 0.14 m through frame 72).
- New test `an_app_sheet_dropped_on_resting_sand_lands_on_it`: the same drop with the app's cloth (XPBD, no stretch, 0.2 kg/m², drag). With 4 slices the sand flew at up to 9 m/s and the sheet at 27 m/s by frame 30; with 20 the sand stays under 1 m/s and the sheet on the bed.
- All earlier cloth↔sand and cloth↔cloth tests pass unchanged.
- Heap and grain flow (from the machine-physics work):
  - Sand and snow stop at the cloth as it was at the slice's start
    (`mpm_cloth.rs`), so a point the material meets keeps meeting it,
    substep after substep, and the cloth took every one of those stops at
    once. Laden with the little material that leant on it, a light point
    took many times the speed it met the material with, the other way, and
    the next slice the material stopped it again, harder.
  - The material now also reports how it moved where it met each cloth
    point: its mean velocity over the stops there, by mass
    (`take_cloth_grain_flow`). Along the push, the push and gravity together
    take the laden point no further than that velocity (`Grains::of` in
    `cloth_grains.rs`), as two masses that meet and stop. What holds up the
    material's weight is left out of the limit, so a heap resting on a sheet
    still weighs on it, and a sheet at rest stays held up.
  - A first try kept the velocity change within the fastest single stop;
    that let resting heaps and sheets sink and shake, because what holds a
    sheet up against its own weight is many slow stops.
  - Test in `cloth_sand_tests.rs`: `a_light_ribbon_dropped_on_resting_sand_comes_to_rest`
    (a 10 cm × 80 cm ribbon of 0.1 g points, XPBD, stiff, with air drag).
    Fails without the change (5 m/s at frame 24). The other sand and cloth
    tests pass; the app sheet dropped on sand settles calmer than before
    (fastest sand 0.1 m/s instead of up to 0.8 m/s). Not hand-checked.
  - The app's parachute rebuilt in a scratch test (13 × 13 canopy at Air
    Drag 10, four 1.2 cm ribbons, a 1 kg box, a snow block): the box stays on
    the snow to frame 150 with both rigid solvers; before, it was thrown up
    from frame 101 to 143. The canopy still flutters in still air before it
    lands. Ribbons narrower than the material's point spacing sink into it.
- With main (#2450, VBD inertia from the inverse mass) `a_heap_on_a_sheet_comes_to_rest` failed: the heap rocked at 2.4 m/s. Ten starts shifted by up to 1.2 cm, at 8 and 16 VBD passes: 3 of 10 rocked (up to 2.4 m/s) before the grain flow limit, all 10 rest under 0.01 m/s after it. main without this PR: all 10 under 0.11 m/s.
- Still open: a light sheet dropped on a resting soft ball keeps the ball whole for twice as long as before, but the run still blows up after about frame 24.
