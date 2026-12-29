## What's new

- **Kits** with a mistake in one command, panel or menu entry still load. Only that part is left out, and **System > Kits…** says which and why.
- **Pie menus** opened from a button stay open after a very quick click, such as a trackpad tap.

## Build log

- Installed kits leave out interface rows with a mistake, and what runs a left-out command. Everything else in `kit.toml`, installing and packing stay strict. `kits/kit_partial.rs`; tests `kit_partial::`.
- A pie opened while its frame is drawn ignores that frame's clicks, which came before it (UIC-19, tap keeps it open). `menus/pie_menu.rs` `run_events`; test `a_quick_click_on_a_button_leaves_its_pie_open`.
