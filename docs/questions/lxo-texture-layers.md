# LXO import: texture layer settings

Texture layers come in by LSS-08 and the material preset rules (LXP §4, §7).
Asked of research 2026-12-27 and measured the same day (spec
LXO-TEXTURE-LAYERS v3, LTL-01..110). A changed setting that still isn't
measured keeps Operandi's starting value and the import report counts it
(`lxo/texture_import.rs`, the `*_UNREAD` tables).

- **LTX-Q01 (answered, LTL-10..18, 110..113).** The Texture Locator's stored
  words and units. Still open: `triplanarBlending`, `overscan`,
  `useRealSize`. Random Texture Offsets with a strength can't be reproduced
  (a fixed random shift per item), so it is listed.
- **LTX-Q02 (answered, LTL-20, 21).** A texture parented to an item follows
  it with all its parents; `worldXfrm` 0 leaves only its own place.
- **LTX-Q03 (answered, LTL-30..36).** `alpha`, `rgba`, `swizzling`,
  `pixBlend`. `sourceLow` and `sourceHigh` showed no effect: listed.
- **LTX-Q04 (partly answered, LTL-40..42).** `alphaMode` and the usual
  `colorspace` names. Open: names outside sRGB, linear and raw (read as
  Default, with a note), `udim`, and whether `(default)` is linear on
  single-number effects, as LXP §4.2 has it and Operandi reads it.
- **LTX-Q05, Q07 (answered, LTL-01..03, 100, 101).** Numbers, choices and
  switches count from the action list only; without one, the built-in value.
- **LTX-Q06 (answered, LTL-60, 61, 61b).** Weave: its channels and formula.
  New and imported ones draw the measured yarns; older ones keep theirs.
- **LTX-Q08 (decided by the maintainer 2026-12-27; LTL-12..17, 90..132).** New
  and imported textures draw as measured; layers saved before keep their look
  (`measured` on the locator, the picture's settings and Weave). Not measured
  yet, so drawn as before on new layers too: patterns on Triplanar;
  Front, Implicit UV and Light Probe; environments; a group's separate UV and
  Size switches on patterns (each does its own part).
- **LTX-Q09 (open).** The units of gradient inputs LTL-51 doesn't list
  (`diffAmount`, `backFacing`, `thickness`, `incidenceNobump`, `screenY`
  ...). Those gradients are left out and listed.
