## Build log

- Huge-scene Mac limits re-measured with Jason's OK (2026-12-28), because
  the 6 December baseline made the nightly fail every run by a few percent.
  `scripts/huge-scene-test.sh --machine mac --write-limits` on main
  c0bec1b82, three scenes, three runs each; each limit is the highest run
  plus 20% with the usual floors (`tools/huge_scene_limits.txt`). Of 171
  existing Mac limits 24 went up, 102 went down, 45 stayed; 114 new ones
  cover actions that had none (first_edit, polygon_mode, draw counts);
  the two idle-packer steps (idle_pack, orbit_packed) get none, as before.
  Scene b's first_picture seconds, frame_p95_ms and stall_ms keep their old
  limits: the 28 December nightly measured 6.2 s there against about 5 s
  the evening before, and that is being looked at first. No windows-box
  line changed. Three raises rest on one slower run each (scene c import
  and move_point stall, scene a orbit stall).
