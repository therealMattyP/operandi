<!-- help-ids: Smooth, xfrm.smooth, Smooth Brush ; template: tool ; since: 0.1.0 -->
# Smooth

**Smooth** evens out bumps: it takes small bumps away and leaves the shape alone, or lets the surface flow smooth along its curvature.

![A sphere smoothed with Strength 1 and Iterations 5](../images/smooth.png)

## How to use

1. Select what you want to change, or nothing to work on the whole mesh.
2. Click **Smooth** in the **Move Tools** section of the **Deform** tool tab, or press **Shift+S** in **Vertices**, **Edges** or **Polygons** mode.
3. Drag left or right in the view to change **Strength**, or type it.
4. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

Many iterations change a closed shape's size a little. **Preserve Volume**
keeps the points on the surface the shape had before: they even out their
spacing, and bumps stay. The size can still change by a fraction of a percent.

With a **Falloff** on, each point goes its weight's share of the way: at 50 %
half of a bump goes, however many **Iterations** you set.

## Average or Curvature Flow

**Method** chooses how a point moves:

- **Average** compares each point with the points it shares an edge with. Bumps a point or two wide go within a few iterations; a wide curve hardly changes. An even shape, such as a plain box, stays as it is. Points can also slide sideways where polygons are uneven.
- **Curvature Flow** follows the surface's angles instead. Noise and small dents go first and the overall shape stays, and points don't slide along the surface. It solves each step in one go, so a high **Strength** such as 20 is still stable: raise **Strength** rather than **Iterations**. Points you didn't select hold the surface in place around the change. A closed piece that is selected as a whole keeps its size.

Curvature Flow works on polygons; lines and loose points stay put.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Method** | **Average** or **Curvature Flow** (see above). | Average |
| **Strength** | How far each pass moves the points, 1 is the normal pull (Average). For Curvature Flow, how long the surface flows per pass; any value up to 100 is stable. | 1 |
| **Iterations** | How many passes to make. | 1 |
| **Lock Boundary** | Points on open borders stay put. | Off |
| **Lock Corner** | Border points used by only one polygon stay put. | On |
| **Preserve Volume** | Keeps the points on the surface the shape had before, so it doesn't shrink (Average only). | Off |
| **Lock Sharp Edges** | Keeps edges sharper than **Sharp Angle** in place. | Off, 60° |
| **Slip UVs** | Moved points take the UVs the surface had where they land, so the texture stays put. Not in Item mode. | Off |

## Smooth Brush

**Smooth Brush** smooths only where you paint. Hold **Control** and
**Smooth** on the **Topology** tab turns into it; click it while it shows.

- Drag over the mesh to smooth it there. Nothing moves until you paint.
- One click takes 10 % of the bumps away in the middle of the brush and less
  toward its edge. Each new stroke takes the same share of what is left.
- **Undo** takes back one stroke and the brush stays on.
- **Shift**-drag lowers what you painted, **Control**-drag erases it.
- Right-drag changes the brush's **Size**.

It starts with **Iterations** at 80 and an **Airbrush** falloff
with a **Size** of 100 pixels and a **Strength** of 10 %. The values you
change come back next time and don't affect plain **Smooth**. While the
brush is on, points stick to the background mesh; dropping it puts your own
falloff and **Constrain to Background** settings back.

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Selection modes](../selection/selection-modes.md)
