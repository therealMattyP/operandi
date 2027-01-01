<!-- help-ids: operandi.sculpt.hud ; template: panel ; since: 0.1.2 -->
# Sculpt HUD

The Sculpt HUD is a small panel at the bottom of the 3D view. It shows while a
sculpt brush or a weight map brush is on, so you can change level or strength without leaving the mesh.

With several 3D views open, it is in the one you last clicked.

## What's on it

| Part | What it does |
|---|---|
| **MultiRes** | Shows **OFF**, or the level you are at and the highest one: **2/3**. Click to turn [multiresolution](multiresolution.md) on, with two levels, or off. |
| Down arrow | Goes one level down. |
| Up arrow | Goes one level up. At the highest level it adds a new one. |
| **0**, **1**, **2**… | Goes straight to that level. 0 is the base mesh. |
| **Offset** | The brush's strength: its **Offset Amount**, or the value or amount of a weight map brush. |
| **Step** | The brush's **Interpolation Step**. |
| **×** | Hides the panel for every brush. |

A greyed part doesn't apply right now. Hover over it to see why.

## Change the strength

1. Drag **Offset** or **Step** sideways, or click anywhere on it to jump there.
2. Hold **Control** to land on multiples of 5 %, or **Shift** for multiples of 10 %.

These are the same settings as in Tool Properties, and each brush keeps its own.
To go past 100 %, type the number in Tool Properties.

## Turn MultiRes off

Turning MultiRes off takes the mesh back to level 0. Anything you sculpted on the
other levels is lost, so the app asks first. One undo brings it all back.

To keep the shape you see instead, use **Apply Multiresolution** in the
**Sculpt Tools** tab.

## Hide it or bring it back

Turn **Sculpt HUD** on or off at the top of the **Sculpt Tools** tab. Your choice
is kept when you restart.

## Related

- [Sculpting basics](basics.md)
- [Multiresolution](multiresolution.md)
