# Sculpt Smooth: the limit on how far a point moves

Spec sculpt-smooth-limit-2027-01-01, SML-01..12.

- **SML-Q1 (open).** Long drags on a curved coarse mesh end up somewhat
  stronger than measured: about 30 % after 80 moves on a coarse ball. Built
  as the rule says (`sculpt.rs` `limited_smooth_sample`, 2027-01-01).
- **SML-Q2 (open).** Ripples only 4 polygons long should keep about 10 % of
  their height after many moves. Ours go flat.
- **SML-Q3 (open).** Pen pressure, **Ctrl**, **Uniform** and **Low Pressure**
  aren't measured with the limit. Pressure, falloffs and masks scale the move
  after the limit (SML-08, our choice). The other three work as before.
- **SML-Q4 (open).** Mouse moves faster than about 110 a second aren't
  measured. Every move smooths once, as before.
- **SML-Q5 (open).** Of the 146 recorded strokes of sculpt-feel-2026-12-04, 74
  match, one fewer than before. `smk-stripes32`, one Smooth dab on wide
  ripples, moves 2.31 mm where 1.71 mm was recorded (2.07 mm before; 0.5 mm is
  allowed). It isn't on the must-match list, and how many samples the recorded
  dab had isn't known (SF-Q9).
