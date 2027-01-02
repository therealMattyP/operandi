# Render Curves: hand check

Scene: a cube, and a mesh item with a **Curve** of four points beside it.

1. Turn on the Preview (F8). The curve doesn't show.
2. Curve item, **Properties**, **Mesh** tab, **Render**: turn on **Render
   Curves**. A round tube shows, with round ends. The 3D view still draws a
   plain line.
3. Drag **Curve Radius**, then undo once: the whole drag goes back.
4. **Curve Units** to **Pixels**, radius 5. Zoom the view in and out with the
   Cycles view on: the line stays as thick on screen.
5. **Polygon Tubes** on, **Curve Sides** 4: a square tube with flat ends.
6. Key **Curve End** 0 % at the first frame and 100 % at the last, and step
   through: the curve draws itself.
7. Add a **Section Cut** across the tube: the cut end is filled.
8. Make an instance of the curve item: it renders the same, and its rows are
   grey with a reason.
9. Save, reopen, render with F9: the same picture.
