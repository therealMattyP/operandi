//! The `anim` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub(crate) mod action_layers_bar;
pub(crate) mod actor_poses_bar;
pub(crate) mod actors_bar;
#[cfg(test)]
pub(crate) mod actors_bar_tests;
pub(crate) mod anim_keys;
pub(crate) mod anim_switch;
pub(crate) mod anim_ui;
#[cfg(test)]
pub(crate) mod anim_ui_tests;
#[cfg(test)]
pub(crate) mod animated_scene_frames_tests;
pub(crate) mod channel_haul_panel;
pub(crate) mod channel_haul_ui;
#[cfg(test)]
pub(crate) mod channel_haul_ui_tests;
pub(crate) mod channel_haul_view;
#[cfg(test)]
pub(crate) mod channel_haul_view_tests;
pub(crate) mod channel_links_ui;
#[cfg(test)]
pub(crate) mod channel_panel_tests;
pub(crate) mod channel_panel_ui;
pub(crate) mod channel_row;
pub(crate) mod channel_value_editors;
#[cfg(test)]
pub(crate) mod channel_value_editors_tests;
pub(crate) mod channels_list_drag;
#[cfg(test)]
pub(crate) mod channels_list_drag_tests;
pub(crate) mod channels_list_haul;
pub(crate) mod channels_list_icons;
pub(crate) mod channels_list_menu;
#[cfg(test)]
pub(crate) mod channels_list_menu_tests;
pub(crate) mod channels_list_rows;
pub(crate) mod channels_list_ui;
#[cfg(test)]
pub(crate) mod channels_list_ui_tests;
pub(crate) mod channels_list_user;
#[cfg(test)]
pub(crate) mod channels_list_user_tests;
#[cfg(test)]
pub(crate) mod channels_list_v11_tests;
pub(crate) mod channels_list_values;
pub(crate) mod clip_picker;
pub(crate) mod driven_actions_menu;
#[cfg(test)]
pub(crate) mod morph_frames_tests;
pub(crate) mod onion_skins_bar;
#[cfg(test)]
pub(crate) mod onion_skins_tests;
pub(crate) mod onion_view;
pub(crate) mod physics_cache_bar;
pub(crate) mod playback_clock;
pub(crate) mod playblast_alpha;
pub(crate) mod playblast_look;
#[cfg(test)]
pub(crate) mod playblast_look_tests;
pub(crate) mod playblast_output;
pub(crate) mod playblast_view;
#[cfg(test)]
pub(crate) mod playblast_view_tests;
pub(crate) mod properties_haul;
#[cfg(test)]
pub(crate) mod properties_haul_tests;
pub(crate) mod sound;
#[cfg(test)]
pub(crate) mod time_settings_tests;
pub(crate) mod timeline;
#[cfg(test)]
pub(crate) mod timeline_drag_tests;
