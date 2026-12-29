//! Node graph plan 1.10 (NG-178c): **Add Node Port In** and **Add Node
//! Port Out** on a channel's right-click menu, in Properties and in the
//! Channels list. They run the same `operandi.graph.map` line as a node's
//! hover + IN / + OUT (NG-17c, NG-178), one undo step, and are greyed with
//! the command's own reason when it would refuse (NG-17b).
//!
//! A Mesh Stack step's value (`op<id>.<key>`) maps on its step node
//! (plan 4.11, NG-288c); any other channel on its item's rig node. *Provisional:* a row holding several items' channels maps the
//! first item's. The entries, the channel a row maps and the line live in
//! `form::node_ports`, which the panels' menus share; this side asks the
//! scene why an entry is greyed.

use operandi_core::animation::ChannelKey;
use operandi_core::rigging::rig_node_maps::{self, MapAs};

use crate::*;

use crate::form::node_ports::port_target;

impl Operandi {
    /// Why the entry mapping `keys` as an input (`input`) or an output
    /// can't run now, or `None` when it can: the map command's own refusal
    /// (NG-17b, NG-34), worked out without changing anything.
    pub(crate) fn node_port_why(&self, keys: &[ChannelKey], input: bool) -> Option<String> {
        let Some((item, channel)) = port_target(keys) else {
            return Some("Only an item's channels become node ports".into());
        };
        let scene = &self.editor.scene;
        let model = operandi_core::rig_schematic::build_with_drivers(
            scene,
            &self.editor.eval.driver_catalog(),
        );
        let to = if input { MapAs::Input } else { MapAs::Output };
        rig_node_maps::plan(scene, &model, item, &channel, to).err()
    }

    /// Once a frame: when a Properties channel menu was open, works out
    /// why its node port entries are greyed (`form::rows`, which can't see
    /// the scene), for the menu's next frame.
    pub(crate) fn answer_port_menu(&self) {
        let Some(channels) = crate::form::rows::take_port_menu() else {
            return;
        };
        let keys: Vec<ChannelKey> = channels
            .iter()
            .filter_map(|c| ChannelKey::parse(c).ok())
            .collect();
        let why = [true, false].map(|input| self.node_port_why(&keys, input));
        crate::form::rows::set_port_why(channels, why);
    }
}
