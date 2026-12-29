# `theme/`: the app's colours (app)

The owner file `../theme.rs` holds the app's colour roles (the factory
Classic Grey values) and the live colour functions panels draw with,
including the viewport's selection fill. This folder holds `presets.rs`,
the palettes built into Preferences > Display > Colors, and `lit.rs`, how a
lit button looks (UIC-23): draw one with `theme::lit::button`. User themes are
edited in [`settings/color_theme.rs`](../settings/README.md).

Draw with the live colour functions, never with fixed colour values, or
user themes won't apply. Changing the shared look needs the maintainer's
OK (UI bible).
