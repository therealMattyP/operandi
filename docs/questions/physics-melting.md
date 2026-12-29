# Physics: material that melts

- **PHYS-Q63 (open).** Melting material bodies (`mpm_melt.rs`) are
  Operandi's own: no spec covers them. Each point keeps its temperature as
  the `temperature` value (kelvin above the ambient air, like smoke's),
  takes on the hottest smoke or fire around it at the Heat Exchange rate,
  evens out with its neighbours at the Conduction rate, and is solid below
  the softening range around the Melting Point and a viscous melt above it
  (a Maxwell model on the material's own stiffness). The names, defaults
  (melting point 300 K, softening 40 K, melt viscosity 1 Pa·s, heat
  exchange 1/s, conduction 2/s) and units are provisional. Hot bodies
  don't heat the material yet, and the material doesn't heat the smoke
  (2026-12-25).
