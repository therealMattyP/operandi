## Build log

- Huge-scene limit raised with Jason's OK (2026-12-28): `mac b_many_parts
  whole_run seconds` 21.96 -> 60.00 (`tools/huge_scene_limits.txt`). The old
  limit was the 6 December first night plus 20%; since then scene b gained
  first_edit, polygon_mode, the fill and zoomed-picture turns and six
  material steps, so the whole run takes 47 to 50 s on the Mac and failed
  every time. No other limit changed; first_picture seconds and orbit
  stall_ms stay as they are and are being looked into.
