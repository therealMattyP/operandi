# Sculpt Spin and Center Pinch

Spec brush-fixes-2027-01-01 SPIN-AND-CENTER-PINCH, SPN-01..10.

- **SPN-Q1 (open).** A long Spin line, 81 points, comes out stronger by the rule
  than measured, about 0.24 against 0.18 m, if the moves were 75 ms apart. The
  real timing of that run isn't known.
- **SPN-Q2 (open).** A shorter Center Pinch, 6 moves, pulls about 10 % less by
  the rule than measured (0.0312 m).
- **SPN-Q3 (open).** On uneven ground nothing is measured. Distances from the
  spot are taken across the view, as before (`sculpt.rs` `distance_across`,
  2027-01-01).
- **SPN-Q4 (open).** The 8 Spin strokes among the 146 of sculpt-feel-2026-12-04
  have no times recorded, so `sculpt_feel_cases.rs` gives every move 0.034 s and
  they don't match (`spin-dab-amt10` did before). They need recording again with
  times to say anything.
