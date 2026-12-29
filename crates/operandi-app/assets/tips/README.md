# Tips

What the Tips window shows at launch and from **Help > Tips**
(`src/window_layout/tips_window/`, UIC-334). One tip is two files with the
same name:

- `<name>.json`: the title, one or two sentences, and what goes with them.
- `<name>.png`: the picture, 1200 × 500 pixels (drawn at 600 × 250), see-through
  where the window should show. Only Operandi's own screens, never a user's
  scene.

Tips show in file name order, so the number in front places them. The build
picks new files up by itself. Never rename one that shipped: the name is how
Operandi remembers who has seen it.

```json
{
  "title": "Find anything with {key:Find}",
  "text": "Type part of a name to find a command, an item or a material.",
  "news": true,
  "tryIt": "find",
  "keys": [{ "before": "Tap", "action": "Mini Properties", "at": [150, 30] }]
}
```

- `{key:Action}` becomes the key the user has for that Input Map action.
- `news`: shows once after the update that brings it, also to people who
  turned the tips off. Keep it for the few big things.
- `tryIt`: adds the **Try It** button. The choices are `TryIt` in `tip.rs`.
- `keys`: keys drawn over the picture, centered at `at`; `"down": true` draws
  them held.

Never name another app. The test `every_tip_is_fit_to_ship` checks the names,
the length, the keys and the picture.
