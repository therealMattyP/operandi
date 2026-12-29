<!-- help-ids: operandi.view3d.toggleAnalysis, operandi.view3d.showChecker, view3d.showDistortion, view3d.showUVBounds, view3d.showweights ; template: concept ; since: 0.1.0 -->
# Analysis views

Analysis views colour or mark your model so you can check its weights, UVs
and shape. They all sit behind one button at the top of each 3D view: the
small bar chart, just before **Show Locators**.

## Pick what to show

1. Right-click the button, or press and hold it. The list opens.
2. Click the views you want. Each click ticks one on or off, and several can
   be on together.
3. Click anywhere else, or right-click the button again, to close the list.

## Switch them all at once

Click the button, or press **Ctrl+Numpad 8** with the pointer over the view,
to turn everything you ticked off. Do it again and the same set comes back. So you can look at your UVs, fix something, and return to
the normal view with one click each way.

The button is lit while any of them is on. Each view shows its own, but they
all share the set that a click brings back, and Operandi remembers it the next
time you start it.

## What each one shows

| View | What you see |
| --- | --- |
| **Weightmaps** | Meshes coloured by the selected weight map. |
| **Edge Weights** | Edges that carry a subdivision weight, brighter and wider for more weight. |
| **UV Distortion** | Polygons coloured by how much the selected UV map stretches or squeezes them. |
| **UV Checker** | A numbered check laid on through the selected UV map. Even squares mean even UVs. |
| **UV Boundaries** | Lines where the selected UV map is cut apart. |
| **Curvature** | Raised edges brighter, creases darker, so dents and bumps stand out. |

## Good to know

- **Weightmaps** replaces the surface colour, so it hides **UV Distortion**
  and **UV Checker** on meshes that have the selected weight map. The list
  says "under Weightmaps" beside them when that happens.
- Views that colour the surface are greyed out with **Wireframe** shading.
- **Curvature** needs **Performance** or **Quality** shading, and doesn't work
  with Ghost or X-Ray. Its strength is in **Viewport Properties**, on the
  **Lux Options** tab.
- The same settings are in **Viewport Properties** (press **O** over the
  view).

## Related

- [Edge Weight](../edge/edge-weight.md)
- [Advanced viewport shading](viewport-shading.md)
- [Keyboard shortcuts](../reference/keyboard-shortcuts.md)
