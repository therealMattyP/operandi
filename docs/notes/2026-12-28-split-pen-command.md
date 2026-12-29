## Build log

- Split when touched: Pen's `interactive_pen_command` (267 lines) now hands each command to its own function (`start_pen`, `capture_pen_point`, `end_pen_strip`, `refine_pen_point` and so on) in `curve_tools/pen_interactive.rs`, no behaviour change (branch split-pen-command). Pen adding to a selected hidden mesh (#2764) is built on it.
