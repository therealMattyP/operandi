<!-- help-ids: sculpt.push, sculpt.fold, sculpt.clay, sculpt.smooth, sculpt.smudge, sculpt.carve, sculpt.scar, sculpt.flatten, sculpt.tangentPinch, sculpt.centerPinch, sculpt.emboss, sculpt.shrink, sculpt.spin ; template: tutorial ; since: 0.1.2 -->
# Sculpting basics

Sculpting shapes a mesh with brushes. A brush moves the points that are already
there, so the mesh needs plenty of them.

## Get the mesh ready

1. Select the mesh in the [Items list](../panels/items-list.md).
2. Click the brush at the top left of the window. The **Sculpt Tools** tab opens.
3. Click **Add Level** until the mesh is fine enough for the detail you want. Each
   click gives you four times the polygons.

If the mesh has long, thin or uneven polygons, use
[Remesh](../edit/retopology.md) first.

## Sculpt

1. Click a brush, such as **Push**.
2. Right-drag in the view to set its size.
3. Middle-drag to set its strength.
4. Drag on the mesh.
5. Hold **Shift** and drag to smooth. Hold **Control** and drag to do the opposite.
6. Click the brush again to put it away.

Each stroke is one step to undo.

The small panel at the bottom of the view is the [Sculpt HUD](sculpt-hud.md). It
has the brush's strength and the mesh's levels, close to where you work.

If **Smooth** flattens too much or too little, change its **Offset Amount**. For
smoothing with **Shift**, change the **Smooth Amount** of the brush you're using.

## Pick a brush

| Brush | Drag | With **Control** |
|---|---|---|
| **Push** | Raises the surface | Pushes it in |
| [**Inflate**](inflate-brush.md) | Swells it outward | Shrinks it |
| **Clay** | Builds it up as you drag | Cuts it down to a level |
| **Smooth** | Evens it out | Evens it out and keeps the volume |
| **Flatten** | Flattens it to a plane | Pushes it up |
| [**Move**](move-brush.md) | Grabs it and drags it | Drags it the other way |
| **Smudge** | Smears it along the stroke | Slides it the other way |
| **Carve** | Cuts a sharp groove | Raises a ridge |
| **Scar** | Cuts a pinched gash | Raises a welt |
| **Fold** | Makes a hill and a valley | Makes a bump with a trough |
| **Emboss** | Moves the area by a set amount | Moves it the other way |
| **Tangent Pinch**, **Center Pinch** | Pulls points toward the stroke, or toward the middle of the brush | Pushes them apart |
| **Spin** | Swirls it round the brush | Swirls it the other way |
| **Attenuate** | Fades sculpted detail. Needs [levels](multiresolution.md) | Nothing |

The two Pinch brushes share a button. Right-click it to pick one.

## Sculpt both sides at once

Turn on [Symmetry](../interface/symmetry.md) before you start a stroke.

## Keep an area as it is

1. Scroll down the **Sculpt Tools** tab to **Mask**.
2. Click **Mask Paint** and paint over the area. It turns red. Go over it again to make
   the mask stronger.
3. Go back to your brush and sculpt. Where the mask is solid, nothing moves.
4. Click **Clear Mask** when you're done.

**Lock Borders** keeps the open edges of a mesh in place.

## Related

- [Multiresolution](multiresolution.md)
- [Mesh Paint](../modeling/mesh-paint.md) places copies of a mesh; it isn't a sculpt brush
