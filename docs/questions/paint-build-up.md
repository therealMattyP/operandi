# Paint strokes: build-up, dab spacing, tips and Fill

- **PBF-Q1 (open).** Does the Airbrush's 0.212 per dab change with
  Interpolation Step or Size? Measured at Step 5 % and Size 10 only; used at
  every setting (`AIRBRUSH_DAB`, `paint_stroke.rs`, 2027-01-01).
- **PBF-Q2 (open).** The Hard tip at Soft Border values other than 20 %. Full
  strength to 1 - 2 x Soft Border, so 50 % and up all give a cone
  (`Tip::paint_hard_core`).
- **PBF-Q3 (open).** Line, Clone, Smudge, Blur and Sharp aren't measured.
  They keep the old dab spacing (Step x Size); Line and Clone also keep the
  strongest dab and mix the stored numbers. They share the painting brushes'
  tip, so its new starting profile and Hard edge reach them too.
- **PBF-Q4 (open).** The Hard tip was measured in painting only. The sculpt
  brushes keep their own (`Tip::weight`).
- **PBF-Q5 (open).** Pictures placed by a press and drag (Stamp and Text
  tips) and an ink's Stamp keep full strength with the Airbrush.
- **PBF-Q6 (open).** Tips and inks with their own colour: which dab's colour
  a pixel shows as the stroke builds up. The strongest single dab's, as the
  Paintbrush always did.
- **PBF-Q7 (open).** Blend modes other than Normal: only partial strength
  mixes in linear light (PBF-03). The formula itself still works on the
  image's stored numbers, so full strength looks as it did.
- **PBF-Q8 (open).** Turning back in one stroke adds more than the rules
  explain: measured 255 / 251 / 233 for the Airbrush at Density 100 / 50 /
  25 %, the rules give 254 / 242 / 212. Not tuned for.
