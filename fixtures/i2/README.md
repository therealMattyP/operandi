# I2 history fixtures

Expected scenes, stages, sessions and documents for the I2 live-history
tests (October 2026), read by core's `tests/i2_*.rs`, `history_completion`,
`checkpoint_boundary`, `stab0*`, `shared_payloads`, `mode_availability`,
`bridge_s1`, `mesh_slot`, `set_position_basic`, `polygon_quadruple_basic`
and a few `operandi-app` tests (most of them load `i2/expectations/graphs/G0.json`,
a one-cube scene).

The sibling folders `i2-simple`, `i2-gap-plan`, `i2-routing-clarification`
and `i2-initial-begin-correction` are later rounds of the same work.

The JSON is stored compact (one line a file). The tests parse it, so
formatting doesn't matter; to read one, pretty-print it
(`python3 -m json.tool <file>`). Until 2026-12-11 these lived pretty-printed
under `docs/i2*` with their authoring notes and freeze manifests (8.5 MB,
about 380k lines); those notes are in git history.
