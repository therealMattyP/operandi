## Build log

- Split when touched: the timeline's `ruler` (186 lines) is now `ruler_ticks`, `ruler_keys`, `ruler_pointer` and `ruler_menu` in `anim/timeline.rs`, in the same order, no behaviour change (branch split-timeline-ruler). The timeline sound's waveform is built on it.
