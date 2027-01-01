# Tips

What the Tips window shows at launch and from **Help > Tips**, and the Tips
panel (**Window > Panels > Tips**)
(`src/window_layout/tips_window/`, UIC-334). One tip is two files with the
same name:

- `<name>.json`: the title, one or two sentences, and what goes with them.
- `<name>.png`: the picture, 1200 × 500 pixels (drawn at 600 × 250), see-through
  where the window should show. Only Operandi's own screens, never a user's
  scene.

A launch shows the tips someone hasn't seen yet, newest `added` first; tips of
one day go in file name order. Someone new gets them all in file name order, so
the number in front places them there. The build
picks new files up by itself. Never rename one that shipped: the name is how
Operandi remembers who has seen it.

```json
{
  "title": "Find anything with {key:Find}",
  "text": "Type part of a name to find a command, an item or a material.",
  "added": "2026-12-25",
  "news": true,
  "tryIt": "find",
  "keys": [{ "before": "Tap", "action": "Mini Properties", "at": [150, 30] }]
}
```

- `{key:Action}` becomes the key the user has for that Input Map action.
- `added`: the day it is written. Don't change it later.
- `news`: shows once after the update that brings it, also to people who
  turned the tips off. Keep it for the few big things.
- `tryIt`: adds the **Try It** button. The choices are `TryIt` in `tip.rs`.
- `keys`: keys drawn over the picture, centered at `at`; `"down": true` draws
  them held. `"fixed": "Space"` instead of `action` draws a key that is
  always the same. A tip about an action with no key set isn't shown.

Never name another app. The test `every_tip_is_fit_to_ship` checks the names,
the length, the keys and the picture.
