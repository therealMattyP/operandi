# Authors

## Design guidance

- **Steve Hill (SteveAHill)** helped shape Mesh Stack selections for edges
  and vertices. His descriptions informed the first batch of 13 selection
  rules, and his feedback guided live falloffs and primitive handles in the
  Mesh Stack and control-point handles for the Tube tool.
  [Mesh Stack proposal](https://github.com/operandi3d/operandi/issues/19) ·
  [Selection rules](https://github.com/operandi3d/operandi/commit/8d91f9156) ·
  [Live falloffs and handles](https://github.com/operandi3d/operandi/commit/8eeba2c09) ·
  [Tube tool feedback](https://github.com/operandi3d/operandi/issues/44)

## Contributions in the public history

This snapshot covers Operandi's public history through
[79b4d5f](https://github.com/operandi3d/operandi/commit/79b4d5f4f6b39da428f050e705b7b1ca5788011c).
It counts each non-merge commit once under its primary Git author and groups
known aliases.

| Contributor | Primary-author commits | Examples |
| --- | ---: | --- |
| Jason Morris (manfriday) | 1,329 | Modeling tools, viewport rendering, Kit API, and the user guide |
| Leonard Billeke (Hesekiel2517) | 272 | Physics solvers, cable modeling and simulation, GPU instancing, VDB volumes, and Gaussian splats |
| Sylvain Bergeon | 54 | Modeling and selection fixes, camera controls, and Alembic import |
| Christian Guay | 31 | Snapping, transform handles, and selection controls |
| Claude | 15 | Work Plane alignment and Vertex Maps |
| therealMattyP | 2 | Shared node canvas, including interaction and drawing |
| Dependabot | 3 | Dependency updates |

Git commit messages also record AI assistance. They name Claude as a
co-author on 1,656 commits and Codex on 99, including 65 that name both.

The count starts after the [November 23, 2026 public history restart](https://github.com/operandi3d/operandi/commit/fdde7c22fcbd55b645a3a91a42d73bad1f4e59aa).
That commit brought the existing project into the public history in one
snapshot. GitHub's Contributors chart credits the snapshot's full line
count to each of its named authors. The commit counts above include work
that was later revised, replaced, or removed. Design guidance, testing,
and feedback are credited by name.

## Thanks

- Leonard, for early testing and feedback that shaped the modelling tools.
- Lukasz Pazera, author of Auto Character System 3 (MIT), which Operandi's
  Auto Rig is ported from.
- Dmytro Holub, author of h3d_propagate_tools (MIT), which Convert to
  Instancer's best-fit placement is ported from.
- Yoshiaki Tazaki ([tazee](https://github.com/tazee)), author of the Smart
  Inset, SelectConditional, AutoPartByDistance, RandomFalloff,
  PartActionCenter, laplacian and SelectWithinSelection kits (GPL-3.0 and
  MPL-2.0), which Smart Inset, Select > Conditional, Auto Part by Distance,
  Random falloff, Part Action Center, Curvature Flow smoothing and Lasso
  Within Selection are ported from, with his agreement. His heat_weight,
  triangulate, skeleton and subdivide kits shaped Heat Weight, CDT
  Triangulation, Straight Skeleton and Loop subdivision.

If you contribute, add your name and what you worked on here in your first pull request.
