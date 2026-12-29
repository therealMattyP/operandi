<!-- help-ids: Select Between, Shortest Path, Shortest Path Mode, select.between, select.shortestPath ; template: concept ; since: 0.1.0 -->
# Between and shortest path

Two ways to select the elements between two you picked: **Between** fills the line, ring, row or rectangle from one to the other, **Shortest Path** follows the shortest route from one to the other.

![The rectangle of polygons between two picked polygons on a sphere](../images/select-between.png)

## Between

1. Click one polygon (or edge, or point), then **Shift**-click another.
2. Click **Between** on the **Select** tab, or press **Shift+G**.

Edges fill along one line, or across the ring when they lie side by side;
points fill along one row; polygons fill the row or the whole rectangle. When
two edges or points don't line up, nothing is added.

With more than two picked, only the last two are joined.

**Shift**+right-click does both steps at once in **Vertices**, **Edges** and
**Polygons** mode: it adds the element under the pointer and everything
between it and the last one you selected, as one undo step. Drag instead and
you get the lasso, which adds to the selection.

## Shortest Path

1. Click a start, then **Shift**-click an end.
2. Click **Shortest Path** on the **Select** tab.

![The shortest path of polygons between two picks on a sphere](../images/select-path.png)

**Shortest Path Mode** (on the **Select** tab) makes it automatic: each
**Shift**-click then adds the element and the path to it.

## Related

- [Selection modes](selection-modes.md)
- [Select tab](select-tab.md)
