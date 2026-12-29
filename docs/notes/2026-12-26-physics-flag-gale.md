## What's new

- **Wind** now blows on cloth through its **Drag**: a flag flaps in a steady
  wind instead of standing stiff downwind. Cloth with **Drag** set to 0 is
  pulled by the wind as before.

## Build log

- A cloth with air drag meets each Wind as moving air
  (`ForceField::wind_air`): the triangle drag in `aerodynamics` reads the
  cloth's velocity against it, and `pushes_on_sheet` no longer pulls the
  cloth's points toward the wind's speed. Before, the drag read still air
  (it only damped) and the wind pulled every point alike, so the showcase
  flag's free edge swung 2 cm at 15 m/s; now it swings 6 to 21 cm and flaps
  3 to 9 times a second for drag 0.2 to 3. The graphics card does the same
  (`wind_air`, `force_push` in `cloth_gpu.wgsl`).
- A Wind scaled by a value keeps pulling points (the air has no per-point
  share). A Wind with strength 0 or below blows no air; strength gates the
  air, the cloth's drag sets how hard it pushes.
- Existing scenes: every cloth with drag (default 0.2) in a Wind flaps more
  and is pushed downwind a little less (a flag reaches 1.1 m instead of
  1.2 m at 5 m/s).
- Tests: `cloth_wind_tests` (a flag flaps: 1.4 mm before, 68 mm after; a
  cloth without drag is still pulled; still air leaves a flag hanging). Not
  checked in the app yet.
