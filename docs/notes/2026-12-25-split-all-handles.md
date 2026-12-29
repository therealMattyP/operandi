## Build log

- `viewport/handles.rs` `all_handles` split, no behaviour change: `radial_bound_handles`, `transform_tool_handles`, `live_handle_origin` and `box_bound_handles` hold what it had inline, and it leaves the function-size allowlist. Groundwork for shapes on a tilted work plane (#2306).
