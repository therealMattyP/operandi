# Sculpt HUD

Spec: BRUSH-HUD (BHD-01 to BHD-19). `sculpting/sculpt_hud.rs`,
`sculpting/multires.rs`, 2027-01-01.

- **BHD-Q01 (answered 2027-01-01, BHD-13 to BHD-16).** Turning MultiRes off
  gives the base back without the detail and asks only when a raised level
  was sculpted. Turning it on gives two levels at once. Level 1 is one
  subdivision; our extra button 0 is the base mesh.
- **BHD-Q02 (answered 2027-01-01, BHD-17 to BHD-19).** The weight map brushes
  show the panel, the sliders are even, and it is in the view clicked last.
- **BHD-Q03 (open).** Step goes down to 0.1 % (BHD-09), but our Interpolation
  Step stops at 1 %. What a stroke does below 1 % isn't measured, so the slider
  starts at 1 %.
- **BHD-Q04 (open).** Do the mask, hair and particle brushes show the panel?
  Ours leaves it off for them.
