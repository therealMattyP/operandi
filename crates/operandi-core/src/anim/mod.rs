//! The `anim` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod anim_camera_channels;
pub mod anim_commands;
pub mod anim_curve;
pub mod anim_edit;
pub mod anim_graph;
pub mod animation;
pub mod apply_channel_preset;
pub(crate) mod channel_haul_drag;
pub mod channel_lock;
pub mod channel_menu_edits;
pub mod channel_set_values;
pub mod channel_sets;
pub mod channel_state;
pub mod channels;
pub(crate) mod falloff_channels;
pub mod haul_assign;
pub mod kit_channels;
pub mod kit_drivers;
pub mod layer_channels;
pub mod time_tick;
pub mod transform_channel;
