<!-- help-ids: Polygon Reduction, poly.reduct ; template: tool ; since: 0.1.0 -->
# Polygon Reduction

**Polygon Reduction** reduces the selected polygons toward a target count while keeping their shape.

## How to use

1. Press **3** for Polygons and select the polygons.
2. Click **Polygon Reduction**: **Number** shows how many polygons there
   are now.
3. Drag left or right anywhere in the view: left lowers **Number**, right
   raises it, up to the polygons you started with. You can also type a
   **Number** or drag on the field.
4. UVs come along. Points on a UV seam or a hard edge stay where they are,
   so the seams keep their shape; a mesh made only of seams (a one-segment
   box) can't get any lower.
5. Click in the view (or **Apply**) to keep this reduction and reduce
   again from the result, or click **Drop** to keep it and turn the tool
   off.

## Related

- [Polygon tab](index.md)
- [Selection modes](../selection/selection-modes.md)
