## Build log

- `scripts/scene-features.py`: `record` now lets the newest line in main's
  history win. Train dec27-o numbered section_cut twice (227, then 228 once
  measured_textures joined), and the next `record` gave it 227 again, the
  same as measured_textures. `check` also refuses two features on one
  version. The self-test replays the case (`twice`) and fails without the
  fix. Not hand-checked beyond `record` on train dec27-p (229, 230, as main
  expects).
