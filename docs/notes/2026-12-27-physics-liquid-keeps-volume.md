## What's new

- Liquid no longer swells while bodies move through it. Ice cubes bobbing
  in a glass of water used to raise the water by about a centimetre a
  second, so the ice seemed to sink deeper and deeper into it.

## Build log

- The volume correction (`flip_pressure.rs` `volume_targets`) only ever
  pushed particles out of a voxel holding more than its share. A body
  moving through the liquid leaves voxels behind it with fewer particles,
  and nothing drew them in again: the liquid spread over more voxels and
  its level rose.
- `hold_deep_fill` now watches the voxels deep inside the liquid and away
  from bodies. When they hold, on average, more than 5 % fewer particles
  than their share, each of them that is short draws in what it misses,
  gently (`DEEP_THINNING_RATE`; at twice the rate a stone resting on the
  floor of a pool kept rocking). Liquid with a narrow band keeps its own
  volume hold (`hold_band_volume`) and is left as it was.
- Tried first and dropped:
  - Each thinned voxel drawing in on its own: a single voxel's count is
    too noisy, and a calm pool was squeezed down by 1 cm.
  - An even inflow in every liquid voxel: it lowered the pressure all
    through the liquid, and a light box on the floor of a tank stayed
    down for 2.5 seconds on AVBD.
  - Drawing in beside bodies: it sucked a box lying on the floor onto it.
- Measured in a 0.6 × 0.4 m basin with three 10 cm boxes of 800 kg/m³:
  after 4 seconds the level is 0.233 m without the change (and still
  rising), 0.205 m with it; Archimedes says 0.209. A calm basin keeps its
  level (0.197 m either way).
- Showcase probes before and after (headless, 4 s each):
  - Ice in a glass (30 cm glass, 15 cm of water, three 6 cm cubes of
    800 kg/m³): water at 20.1 cm and rising without the change, 18.3 cm
    after 8 s with it (Archimedes: 17.6 cm); the cubes stand 1.2 cm out
    of it.
  - Beer: the beer settles at 57 mm instead of 66 mm; its particles fill
    54 mm of the glass. The foam head is about a quarter smaller.
  - Honey and the rubber duck: no change beyond the run-to-run spread.
  - Waterfall: the pool keeps about 9 % more water particles at 3 s;
    spray and mist alike.
- Test: `bobbing_boxes_do_not_make_the_water_swell` (fails without the
  change: 0.225 m at frame 72 against 0.209).
- `a_dropped_box_that_reaches_the_floor_comes_up_again`: the heavy box
  lying on the floor may now sit up to a millimetre higher (the film under
  it), instead of having to be at or below the floor's height.
