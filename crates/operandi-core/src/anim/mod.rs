//! The `anim` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod actors;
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
pub mod curve_mix;
pub mod driving;
pub(crate) mod falloff_channels;
pub mod haul_assign;
pub mod key_bulk;
pub mod kit_channels;
pub mod kit_drivers;
pub mod layer_channels;
pub(crate) mod pose_window;
pub mod time_tick;
pub mod timeline_audio;
pub mod transform_channel;
pub mod wav_sound;
