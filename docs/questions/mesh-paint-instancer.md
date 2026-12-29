# Mesh Paint Instancer: which Instancer a stroke adds to

The rules are MPR-01..11 (`duplication/painted_instancer.rs`, 2026-12-26).

- **MPR-Q01 (answered 2026-12-27, MPR-11).** Painting with several sources when
  only single-source Instancers exist: the reference adds to the first
  source's own, which loses the others. Deliberate difference: Operandi
  follows MPR-08 there too and makes one Instancer for the whole set.
- **MPR-Q02 (answered 2026-12-27, MPR-09).** Which Instancer takes the points
  when two or more copy the same source? The one linked to it first. Operandi
  takes the one made first (lowest id). Deliberate difference: link order isn't
  stored, so when someone points an older Instancer at this source by hand,
  Operandi adds to that one, where the reference puts it last and adds to the
  other. Too rare to be worth new data in the scene file.
- **MPR-Q03 (partly answered 2026-12-27, MPR-10).** With the cloud deleted and
  the Instancer kept, the next stroke makes a new set. Open: points that come
  from a mesh with polygons, from a mesh with a Mesh Stack, or from a cloud
  something else uses too. Operandi makes a new Instancer there and leaves that
  mesh alone.
