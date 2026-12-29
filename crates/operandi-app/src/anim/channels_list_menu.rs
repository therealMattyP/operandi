//! The Channels panel's right-click menu on a channel row (spec CHL-80..95;
//! bible UIC-07, UIC-146, UIC-160). One menu for a channel's name and its
//! S dot. Entries act on all selected channels when the row is one of
//! them, else on the row's own channels; an entry that can't apply is
//! greyed with its reason, never hidden (CHL-95).
//!
//! Every entry runs the same command lines scripts and the MCP bridge do
//! (UIC-160): copy/paste, `operandi.channel.lock`, `operandi.key.*`,
//! `operandi.channelSet.add`, `operandi.channel.selectItems`...
//!
//! Provisional (docs/SPECIFICATION_QUESTIONS.md "Channels list panel"):
//! Key Set (Operandi has none), Move/Assign Setup values (CHL-90) and the
//! assembly Assign Channel entries (CHL-92) are left out; Bake runs the
//! current range without the range dialog (CHL-87).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::channel_menu_edits::{self, Direction};
use operandi_core::channel_state::{self, ChannelState};

/// One menu entry (CHL-80..94, in menu order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Cut,
    Copy,
    Paste,
    GraphEditor,
    ChannelLinks,
    Groups,
    AddToChannelSet,
    AddToPassGroup,
    LockToggle,
    AddKey,
    RemoveKey,
    NextKey,
    PreviousKey,
    FirstKey,
    LastKey,
    Bake,
    RemoveValue,
    RemoveAll,
    SelectInputItems,
    SelectOutputItems,
    AddToSchematic,
    /// NG-178c: a port for the clicked row's channel on its item's node.
    AddNodePortIn,
    AddNodePortOut,
}

/// The menu's sections; a divider sits between them (CHL-80..94).
pub(crate) const SECTIONS: [&[Entry]; 9] = [
    &[Entry::Cut, Entry::Copy, Entry::Paste],
    &[Entry::GraphEditor, Entry::ChannelLinks, Entry::Groups],
    &[Entry::AddToChannelSet, Entry::AddToPassGroup],
    &[Entry::LockToggle],
    &[Entry::AddKey, Entry::RemoveKey],
    &[
        Entry::NextKey,
        Entry::PreviousKey,
        Entry::FirstKey,
        Entry::LastKey,
    ],
    &[Entry::Bake, Entry::RemoveValue, Entry::RemoveAll],
    &[Entry::SelectInputItems, Entry::SelectOutputItems],
    &[
        Entry::AddToSchematic,
        Entry::AddNodePortIn,
        Entry::AddNodePortOut,
    ],
];

/// What the menu asks the panel to do after it closes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Run these command lines.
    Lines(Vec<String>),
    /// Show the Channel Links window (it is a toggle: only when closed).
    ChannelLinks,
    /// CHL-92: show these channels on the Schematic.
    Schematic(Vec<ChannelKey>),
}

impl Entry {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Entry::Cut => "Cut",
            Entry::Copy => "Copy",
            Entry::Paste => "Paste",
            Entry::GraphEditor => "Graph Editor",
            Entry::ChannelLinks => "Channel Links",
            Entry::Groups => "Groups",
            Entry::AddToChannelSet => "Add to Current Channel Set",
            Entry::AddToPassGroup => "Add to Current Pass Group",
            Entry::LockToggle => "Lock",
            Entry::AddKey => "Add Key",
            Entry::RemoveKey => "Remove Key",
            Entry::NextKey => "Next Key",
            Entry::PreviousKey => "Previous Key",
            Entry::FirstKey => "First Key",
            Entry::LastKey => "Last Key",
            Entry::Bake => "Bake",
            Entry::RemoveValue => "Remove Value",
            Entry::RemoveAll => "Remove All",
            Entry::SelectInputItems => "Select Input Items",
            Entry::SelectOutputItems => "Select Output Items",
            Entry::AddToSchematic => "Add Channel to Schematic",
            Entry::AddNodePortIn => crate::form::node_ports::ENTRIES[0].0,
            Entry::AddNodePortOut => crate::form::node_ports::ENTRIES[1].0,
        }
    }

    /// NG-178c's entries act on the row clicked, not on every selected
    /// channel: a port is one channel of one node. `Some(input)` for them.
    fn node_port(self) -> Option<bool> {
        match self {
            Entry::AddNodePortIn => Some(true),
            Entry::AddNodePortOut => Some(false),
            _ => None,
        }
    }
}

fn texts(keys: &[ChannelKey]) -> String {
    keys.iter()
        .map(ChannelKey::text)
        .collect::<Vec<_>>()
        .join(",")
}

impl Operandi {
    /// The channels the menu acts on for a click on a row holding `row`:
    /// the whole channel selection when the row is in it (CHL-80), else
    /// just the row.
    pub(crate) fn channels_menu_targets(&self, row: &[ChannelKey]) -> Vec<ChannelKey> {
        let selected = &self.editor.anim.selected_channels;
        if row.iter().any(|k| selected.contains(k)) {
            selected.iter().cloned().collect()
        } else {
            row.to_vec()
        }
    }

    /// Why `entry` can't apply to `targets` now, or `None` when it can
    /// (CHL-95: greyed, with this as the hover text).
    pub(crate) fn channels_menu_why(&self, entry: Entry, targets: &[ChannelKey]) -> Option<String> {
        let s = &self.editor.scene;
        let at = self.editor.key_time();
        let any_key = targets
            .iter()
            .any(|k| channel_state::state(s, k, at) == ChannelState::Key);
        let any_curve = targets.iter().any(|k| s.animation.is_animated(k));
        let keyable = targets
            .iter()
            .any(|k| animation::keyable(s, k.item, &k.channel) || k.transform_part().is_some());
        let animating = crate::anim_switch::enabled();
        let why = match entry {
            Entry::Paste if self.editor.anim.channel_clipboard.is_empty() => "Copy channels first",
            Entry::AddToChannelSet if s.current_channel_set().is_none() => {
                "No current channel set (make one in the Channels panel)"
            }
            Entry::AddToPassGroup if s.current_pass_group().is_none() => "No current pass group",
            Entry::AddKey if !(keyable && animating) => "These channels can't be keyed",
            // CHL-63: Remove Key is unavailable with no key at this time.
            Entry::RemoveKey if !any_key => "No key at the current time",
            Entry::NextKey | Entry::PreviousKey | Entry::FirstKey | Entry::LastKey
                if !any_curve =>
            {
                "These channels have no keys"
            }
            Entry::Bake if !any_curve => "These channels have no keys",
            Entry::RemoveValue if !any_curve => "These channels have no keys",
            Entry::SelectInputItems
                if channel_menu_edits::linked_items(s, targets, Direction::Input).is_empty() =>
            {
                "Nothing drives these channels"
            }
            Entry::SelectOutputItems
                if channel_menu_edits::linked_items(s, targets, Direction::Output).is_empty() =>
            {
                "These channels drive nothing"
            }
            _ => return None,
        };
        Some(why.to_owned())
    }

    /// The label of the Lock entry: Unlock when every target is locked.
    pub(crate) fn channels_menu_locked(&self, targets: &[ChannelKey]) -> bool {
        !targets.is_empty()
            && targets
                .iter()
                .all(|k| self.editor.scene.is_channel_locked(k))
    }

    /// What `entry` does to `targets`.
    pub(crate) fn channels_menu_action(&self, entry: Entry, targets: &[ChannelKey]) -> Action {
        let list = texts(targets);
        let go = |to: &str| {
            vec![
                format!("operandi.channel.select channels:{list}"),
                format!("operandi.time.go to:{to}"),
            ]
        };
        let lines = match entry {
            // CHL-80: Cut copies, then returns the channels to their defaults.
            Entry::Cut => vec![
                format!("operandi.channel.copy channels:{list}"),
                format!("operandi.key.reset channels:{list}"),
            ],
            Entry::Copy => vec![format!("operandi.channel.copy channels:{list}")],
            Entry::Paste => vec![format!("operandi.channel.paste channels:{list}")],
            Entry::GraphEditor => vec!["operandi.panel.popover panel:graphEditor".into()],
            Entry::Groups => vec!["operandi.panel.popover panel:groups".into()],
            Entry::ChannelLinks => return Action::ChannelLinks,
            Entry::AddToChannelSet => vec![format!("operandi.channelSet.add channels:{list}")],
            Entry::AddToPassGroup => {
                vec![format!("operandi.passGroup.addChannels channels:{list}")]
            }
            Entry::LockToggle => vec![format!(
                "operandi.channel.lock channels:{list} lock:{}",
                !self.channels_menu_locked(targets)
            )],
            Entry::AddKey => vec![format!("operandi.key.set channels:{list}")],
            Entry::RemoveKey => vec![format!("operandi.key.remove channels:{list}")],
            Entry::NextKey => go("nextKey"),
            Entry::PreviousKey => go("prevKey"),
            Entry::FirstKey => go("firstKey"),
            Entry::LastKey => go("lastKey"),
            Entry::Bake => vec![format!("operandi.key.bake channels:{list}")],
            Entry::RemoveValue => vec![format!("operandi.key.removeValue channels:{list}")],
            Entry::RemoveAll => vec![format!("operandi.key.reset channels:{list}")],
            Entry::SelectInputItems => {
                vec![format!(
                    "operandi.channel.selectItems direction:input channels:{list}"
                )]
            }
            Entry::SelectOutputItems => {
                vec![format!(
                    "operandi.channel.selectItems direction:output channels:{list}"
                )]
            }
            Entry::AddToSchematic => return Action::Schematic(targets.to_vec()),
            Entry::AddNodePortIn | Entry::AddNodePortOut => {
                let input = entry.node_port() == Some(true);
                crate::form::node_ports::node_port_line(targets, input)
                    .into_iter()
                    .collect()
            }
        };
        Action::Lines(lines)
    }

    /// Draws the menu for a click on a row holding `row` and returns what
    /// was chosen, if anything.
    pub(crate) fn channels_menu(&mut self, ui: &mut Ui, row: &[ChannelKey]) -> Option<Action> {
        let targets = self.channels_menu_targets(row);
        let mut chosen = None;
        for (i, section) in SECTIONS.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for &entry in *section {
                // NG-178c: a node port is the clicked row's channel.
                let keys = if entry.node_port().is_some() {
                    row
                } else {
                    &targets[..]
                };
                let why = match entry.node_port() {
                    Some(input) => self.node_port_why(keys, input),
                    None => self.channels_menu_why(entry, keys),
                };
                let label = if entry == Entry::LockToggle && self.channels_menu_locked(&targets) {
                    "Unlock"
                } else {
                    entry.label()
                };
                if ui.gated(why.as_deref(), egui::Button::new(label)).clicked() {
                    chosen = Some(self.channels_menu_action(entry, keys));
                    ui.close();
                }
            }
            // CHL-93, 94: the user channel entries follow the Schematic one
            // (channels_list_user.rs runs or opens what they pick).
            if i + 1 == SECTIONS.len() {
                ui.separator();
                if self.user_channel_menu(ui, &targets) {
                    ui.close();
                }
            }
        }
        chosen
    }

    /// Does what the menu chose.
    pub(crate) fn channels_menu_run(&mut self, action: Action) {
        match action {
            Action::Lines(lines) => {
                for l in lines {
                    self.execute(&l);
                }
            }
            Action::ChannelLinks => {
                if !self.links.open {
                    self.execute("operandi.rig.links");
                }
            }
            Action::Schematic(keys) => self.channels_to_schematic(&keys),
        }
    }

    /// CHL-92: the channels become ports on the Schematic's current page
    /// (a first page is made when there is none), and the Schematic opens.
    fn channels_to_schematic(&mut self, keys: &[ChannelKey]) {
        use operandi_core::schematic_pages::PageId;
        self.schematic_route_rig();
        if !self.schematic.open {
            self.execute("operandi.rig.schematicView");
        }
        let drag = crate::form::rows::ChannelDrag {
            channels: keys.iter().map(ChannelKey::text).collect(),
            selected: false,
        };
        let Some(line) = self.schematic_channels_line(&drag, Pos2::ZERO) else {
            return;
        };
        let page = self.schematic.page.or_else(|| {
            self.editor
                .scene
                .animation
                .rig
                .workspaces
                .first()
                .map(|w| PageId::Saved(w.id))
        });
        match page {
            Some(PageId::Saved(ws)) => {
                self.schematic.page = Some(PageId::Saved(ws));
                self.schematic_run(vec![line.replace("{ws}", &ws.to_string())]);
            }
            _ => {
                self.schematic.after_save.push(line);
                let looks = self.new_page_looks();
                self.schematic_run(vec![format!(
                    "operandi.rig.workspaceAdd name:Workspace{looks}"
                )]);
            }
        }
    }
}
