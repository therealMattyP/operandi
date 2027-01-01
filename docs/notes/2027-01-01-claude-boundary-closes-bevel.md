## What's new

- **Boundary** right after a **Bevel** shows the boundary edges selected. The bevel is
  kept and the tool closes, as the Convert buttons already did; press **B** to bevel
  again. **Boundary Edges** does the same.

## Build log

- Boundary, Add Boundary and Boundary Edges missed the #2472 fix: the mode changed to
  Edges but Bevel restarted, and the view drew its polygons instead of the new edges
  (reported by Jason). `selections/mode_eligibility.rs` `convert_drops_tool` now covers
  them (UIC-307's exception). Test:
  `boundary_after_a_bevel_selects_both_loops_of_the_ring`. Not checked by hand.
