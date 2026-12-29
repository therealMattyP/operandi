## What's new

- **Edge weights** now reach LightWave. In an LWO3 export, and when you send
  a mesh with the LightWave Bridge, each crease arrives with the same shape
  in Layout. Opening an LWO3 file brings LightWave's edge weights in as
  Operandi edge weights.

## Build log

- Storage read from cubes Jason saved in Modeler: a per-polygon weight map
  "Edge Weight", one value per polygon on the corner where the edge starts.
  The value scale was measured in Layout 2025.0.5 against Operandi's
  Catmull-Clark (same shapes within 0.0002). `interchange/lwo_edge_weight.rs`
  holds the table, used by `lwo_write.rs` `edge_weights` and `lwo.rs`
  `add_edge_weights`. Tests: `edge_weights_round_trip_in_lwo3`,
  `edge_weights_are_stored_like_lightwave`, `lwo_edge_weight::tests`.
  LWO2 is unmeasured, so it still names them as not exported. Negative
  weights have no LightWave counterpart and are named too.
