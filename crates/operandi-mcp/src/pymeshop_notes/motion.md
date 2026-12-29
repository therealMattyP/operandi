# Secondary motion: history and state

Two things let a script react to motion: `history` (the scene at earlier
frames) and `state` (values kept from the frame before). Use them for
jiggle, lag, follow-through and small springs. Write the motion as a
formula with channels that runs on its own; never set points frame by
frame from outside.

## history

Ask for it in the header, next to `# channels:`:

    # history: 1.0                   seconds back (default 0.5, 0 to 4)
    # watch:
    #   arm: item = "Arm"            an item by name, or by id (arm: item = 12)
    #   bend: channel = "Arm:rot.Z"  an item channel, item:channel, as operandi.rig.linkAdd names it

Without either header line `history` is `None`. With one:

- `history.times`: seconds, oldest first, one frame apart; the last is
  `scene_time`. `history.fps`, `history.seconds`.
- `history.self`: this item's `Pose` at each time.
- `history["arm"]`: a watched item's Poses; `history["bend"]`: a watched
  channel's values (as stored: radians for rotations, metres).
- A `Pose` has `.matrix` (world, 4 rows of 4, position in the last column),
  `.position` (world xyz), `.transform(p)` (item space to world),
  `.inverse_transform(p)` (world to item space) and `.local(other)` (this
  pose seen from another Pose or matrix).
- `history.velocity(name)`: world units a second over the last frame
  (`"self"` by default); `history.names()` lists the watched names.

The op runs again whenever a watched value changes at any time in the
window, so a keyed arm that moves makes the op follow. An item or channel
that isn't there is an error naming the watch line; an item name used
twice in the scene must be watched by id.

## state

`state` is a dict the script fills; what is in it after the run is kept
for the next frame. `state_reset` is True when there is nothing to carry
on from:

    def run(mesh, channels):
        if state_reset:
            state["v"] = 0.0
        state["v"] += 0.1
        ...

- Kept per op, in memory only (not saved with the scene), as a snapshot
  after every frame. Frame F starts from frame F-1's snapshot, so playing
  from the start builds it up, and scrubbing back inside what was played
  is exact. A jump to a frame whose previous one wasn't played starts over
  (`state_reset`): run the motion over `history` instead (the Jiggle
  Follow preset does both).
- Changing the code, a channel, the history header or the input's
  topology starts it over. Point positions alone don't.
- Keep numbers, text, True/False, None, lists, tuples, dicts and numpy
  arrays. Snapshots share a memory budget of about 256 MB; past it the
  oldest go. For ~50k points prefer one flat list or a numpy array per
  value over a dict per point.
- MDD export (File > MDD Point Cache > Export Cache) runs the frames in
  order, so it bakes a state script from its first frame.
