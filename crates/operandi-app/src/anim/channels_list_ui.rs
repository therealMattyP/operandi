//! The Channels panel (PanelKind::Channels, spec CHL-xx, v1.1 CHL-130..226):
//! the raw list of every channel of the items it shows, one row per
//! channel (CHL-01). Built on the shared tree list (UIC-130, bible
//! section 10).
//!
//! - Follows the item selection unless Lock is on; Load Selected adds the
//!   selection's items at the top of a locked list (CHL-10..12, 134).
//! - The header is icon buttons (CHL-130..133): Lock, Load Selected, then
//!   Group Members, Animated Only, Transform Channels, Item Channels and
//!   Search; a toggle that is on has an orange frame. The gear at its right
//!   end holds the view options (CHL-200: in the reference it sits in the
//!   tab bar; Operandi's panel tabs are a vertical strip with no room for
//!   it, provisional).
//! - Rows: channels_list_rows.rs (CHL-140..151). Values: flat text,
//!   channel_value_editors.rs and channels_list_values.rs (CHL-220..225).
//!   S marks: channels_list_icons.rs (CHL-160..165). Haul:
//!   channels_list_haul.rs (CHL-180..185).
//! - Columns Name | Value | S | Source | Haul (CHL-170, Jason 2026-12-11:
//!   the reference's order over UIC-135's). Right-click a column header to
//!   hide or show one (CHL-171); drag a header sideways to move it
//!   (CHL-173); drag a divider to resize (CHL-172, UIC-41).
//! - Name click selects the channel (Shift a range, Cmd/Ctrl adds or
//!   removes, UIC-30..32); double-click selects its X/Y/Z set (CHL-211).
//!   The S mark's click keys the channel, never removes a key (CHL-61).
//!
//! The right-click menu is in channels_list_menu.rs (CHL-80..95); user
//! channels in channels_list_user.rs.
use crate::anim::channels_list_haul;
use crate::anim::channels_list_icons::{HeaderIcon, StateMark, icon_button, paint_mark};
pub(crate) use crate::anim::channels_list_rows::RowFor;
use crate::anim::channels_list_rows::{self as rows_of, TRANSFORM_GROUPS};
use crate::form::status::ChannelStatus;
use crate::tree_list::{
    self, ClickHow, Column, Side, TreeEvent, TreeHooks, TreeRow, TreeSpec, TreeState,
};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::channel_state::{self, ChannelState};
use operandi_core::channels::{self, ChannelType, Target};
use operandi_core::transform_stack::StackSlot;
use std::collections::{BTreeSet, HashMap};

/// The columns after Name, in the reference's default order (CHL-170).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Col {
    Value,
    State,
    Source,
    Haul,
}

impl Col {
    pub(crate) const ALL: [Col; 4] = [Col::Value, Col::State, Col::Source, Col::Haul];

    /// The header word and the header menu's name (CHL-171).
    fn heading(self) -> (&'static str, &'static str) {
        match self {
            Col::Value => ("Value", "Value"),
            Col::State => ("S", "State"),
            Col::Source => ("Source", "Source"),
            Col::Haul => ("Haul", "Selectable Channel Hauling"),
        }
    }

    /// Starting widths at a 451 pt panel (CHL-170).
    fn width(self) -> f32 {
        match self {
            Col::Value => 70.,
            Col::State => 20.,
            Col::Source => 75.,
            Col::Haul => 38.,
        }
    }

    fn tip(self) -> &'static str {
        match self {
            Col::Value => "The channel's value now",
            Col::State => "Channel state: click a channel's mark to set a key here",
            Col::Source => {
                "Where the value comes from: keys, an edit not keyed yet, a link, or a render pass"
            }
            Col::Haul => "Which mouse button and drag direction haul the channel in the 3D view",
        }
    }
}

/// The list's columns for the shown `cols` (CHL-170, 171). Name takes the
/// width left over (CHL-172).
pub(crate) fn spec_for(cols: &[Col]) -> TreeSpec {
    let mut columns = vec![Column::name()];
    columns.extend(
        cols.iter()
            .map(|c| Column::value(c.heading().0, c.width(), c.tip())),
    );
    TreeSpec {
        id: "channels-list",
        columns,
        own_search: false,
        last_fills: false,
    }
}

/// The list with the default columns.
#[cfg(test)]
pub(crate) fn spec() -> TreeSpec {
    spec_for(&Col::ALL)
}

/// How rows are grouped (CHL-20, 23, 200).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Grouping {
    #[default]
    ByItem,
    Flat,
}

/// The panel's view options (not scene data, not undone, CHL-110).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewOptions {
    pub grouping: Grouping,
    /// CHL-30: off in the docked tab by default.
    pub merged: bool,
    pub animated_only: bool,
    pub transforms: bool,
    pub item_channels: bool,
    /// CHL-138, 201: list the picked group's members.
    pub group_members: bool,
    /// CHL-200 Show Add Transform Entries.
    pub add_transforms: bool,
    /// The shown columns after Name, in order (CHL-171, 173).
    pub columns: Vec<Col>,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            grouping: Grouping::ByItem,
            merged: false,
            animated_only: false,
            transforms: true,
            item_channels: true,
            group_members: false,
            add_transforms: true,
            columns: Col::ALL.to_vec(),
        }
    }
}

/// The panel's view state (not scene data, not undone).
#[derive(Default)]
pub(crate) struct ChannelsList {
    pub(crate) tree: TreeState<u32>,
    /// What each row key stood for when last drawn (key = index).
    pub(crate) rows: Vec<RowFor>,
    /// Folded nodes by their row (UIC-35, CHL-27), and opened link lists.
    pub(crate) closed: BTreeSet<String>,
    pub(crate) options: ViewOptions,
    /// CHL-11: the items a locked list keeps showing.
    pub(crate) locked: Option<Vec<u64>>,
    /// A Value-column drag in progress (channel_value_editors.rs).
    pub(crate) value_drag: Option<crate::anim::channel_value_editors::ValueDrag>,
    /// The open Create / Edit / Change Type dialog (channels_list_user.rs).
    pub(crate) user_dialog: Option<crate::anim::channels_list_user::UserDialog>,
}

/// The channel names the panel lists for item `id`, in order: every
/// keyable channel (transforms first, animation.rs), then the channels
/// that hold text or another item (they can't be keyed but can be set).
pub(crate) fn listed_channels(scene: &operandi_core::Scene, id: u64) -> Vec<String> {
    let mut out = animation::keyable_channels(scene, id);
    if scene.item(id).is_none() {
        return out;
    }
    // A pivot's compensation lists once the pivot has been moved or turned.
    let stack = scene.item(id).and_then(|i| i.transform_stack.as_ref());
    out.retain(|n| match operandi_core::rig::pivot_part(n) {
        Some((row, _)) if row.compensates() => {
            stack.is_some_and(|s| s.slots.contains(&StackSlot::Pivot(row)))
        }
        _ => true,
    });
    // Text and divider user channels hold no number, so they aren't keyable.
    for u in scene.animation.rig.user.iter().filter(|u| u.item == id) {
        if !u.ty.numeric() {
            out.push(u.name.clone());
        }
    }
    for c in channels::TABLES.iter().flat_map(|t| t.iter()) {
        let settable_only = matches!(c.ty, ChannelType::Text | ChannelType::ItemRef);
        if settable_only && (c.applies)(scene, Target::Item(id)) && !out.iter().any(|n| n == c.name)
        {
            out.push(c.name.to_string());
        }
    }
    // String and Divider user channels (CHL-74, channels_list_user.rs).
    out.extend(crate::anim::channels_list_user::text_user_channels(
        scene, id,
    ));
    out
}

/// "drawSize" -> "Draw Size", "pivot.X" -> "Pivot X": a display name
/// from an internal one (provisional until channels carry labels).
pub(crate) fn title_case(name: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch == '.' || ch == '_' {
            out.push(' ');
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower {
            out.push(' ');
        }
        if out.is_empty() || out.ends_with(' ') {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
    }
    out
}

/// A channel row's display name (CHL-29): "Position X", a user channel's
/// username, else the internal name in title case.
pub(crate) fn display_name(scene: &operandi_core::Scene, key: &ChannelKey) -> String {
    if let Some((group, axis)) = key.transform_part() {
        let title = TRANSFORM_GROUPS
            .iter()
            .find(|(g, _)| *g == group)
            .map_or(group, |(_, t)| t);
        return format!("{title} {}", ["X", "Y", "Z"][axis]);
    }
    if let Some((row, axis)) = operandi_core::rig::pivot_part(&key.channel) {
        return format!("{} {}", row.label(), ["X", "Y", "Z"][axis]);
    }
    if let Some(u) = scene
        .animation
        .rig
        .user_channel(key.item, &key.channel)
        .filter(|u| !u.display.is_empty())
    {
        let part = key.channel.strip_prefix(&u.name).unwrap_or("");
        return format!("{}{}", u.display, part.replace('.', " "));
    }
    title_case(&key.channel)
}

/// What a light click runs (CHL-61, 61a): select the row, then key the
/// channels that have no key at `at` yet. A key already there stays:
/// the click never removes one (Jason, 2026-12-11; Remove Key is in the
/// row menu).
pub(crate) fn light_click_lines(
    scene: &operandi_core::Scene,
    at: operandi_core::time_tick::Tick,
    keys: &[ChannelKey],
) -> Vec<String> {
    let all: Vec<String> = keys.iter().map(ChannelKey::text).collect();
    let mut lines = vec![format!(
        "operandi.channel.select channels:{}",
        all.join(",")
    )];
    let unkeyed: Vec<String> = keys
        .iter()
        .filter(|k| channel_state::state(scene, k, at) != ChannelState::Key)
        .map(ChannelKey::text)
        .collect();
    if !unkeyed.is_empty() {
        lines.push(format!(
            "operandi.key.toggle channels:{}",
            unkeyed.join(",")
        ));
    }
    lines
}

/// The Source column (CHL-42, provisional): the active render pass's name
/// when it holds the channel, "keys" for an animated channel, "edit" for
/// an edit not keyed yet, "link" for a driven one, else empty. Operandi
/// has no setup or action layers yet.
pub(crate) fn source(
    scene: &operandi_core::Scene,
    at: operandi_core::time_tick::Tick,
    key: &ChannelKey,
) -> String {
    let addr = operandi_core::render_passes::ChannelAddr::item(key.item, &key.channel);
    if let Some(p) = scene
        .current_pass_group()
        .and_then(|g| g.active_pass())
        .filter(|p| p.values.contains_key(&addr))
    {
        return p.name.clone();
    }
    match channel_state::state(scene, key, at) {
        ChannelState::Key | ChannelState::Animated => "keys",
        ChannelState::Edited => "edit",
        ChannelState::Driven => "link",
        _ => "",
    }
    .into()
}

struct Hooks<'a> {
    app: &'a mut Operandi,
    keys: HashMap<u32, Vec<ChannelKey>>,
    lights: HashMap<u32, Option<ChannelStatus>>,
    /// Computed rows (matrices) and their placeholder (CHL-161, 222).
    computed: HashMap<u32, &'static str>,
    /// Added transform-stack entry nodes: item and entry id (#1074).
    entries: HashMap<u32, (u64, u32)>,
    selected: BTreeSet<u32>,
    columns: Vec<Col>,
    lines: Vec<String>,
    /// What the row menu chose this frame (CHL-80..95).
    chosen: Option<crate::anim::channels_list_menu::Action>,
    /// A column header menu change (CHL-171).
    shown_columns: Option<Vec<Col>>,
}

impl Hooks<'_> {
    fn state_cell(&mut self, ui: &mut Ui, key: u32, keys: &[ChannelKey], rect: Rect) {
        let mark = StateMark::of(self.lights.get(&key).copied().flatten());
        paint_mark(
            ui.painter(),
            rect.center(),
            mark,
            crate::anim_switch::enabled(),
        );
        let s = &self.app.editor.scene;
        let keyable = keys
            .iter()
            .all(|k| animation::keyable(s, k.item, &k.channel) || k.transform_part().is_some());
        let hit = ui.interact(
            rect,
            ui.id().with(("channels-list-light", key)),
            Sense::click(),
        );
        // CHL-164: the state in words.
        let hit = if keyable && crate::anim_switch::enabled() {
            hit.on_hover_text(format!(
                "{}. Click to set a key here (Remove Key is in the right-click menu)",
                mark.words()
            ))
        } else {
            hit.on_hover_text(mark.words())
        };
        if hit.clicked() && keyable && crate::anim_switch::enabled() {
            let at = self.app.editor.key_time();
            let lines = light_click_lines(&self.app.editor.scene, at, keys);
            self.lines.extend(lines);
        }
        // CHL-80: the S mark opens the same menu as the name.
        hit.context_menu(|ui| {
            if let Some(action) = self.app.channels_menu(ui, keys) {
                self.chosen = Some(action);
            }
        });
    }

    fn value_cell(&mut self, ui: &mut Ui, key: u32, keys: &[ChannelKey], rect: Rect) {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(2., 0.)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        // CHL-50..57, 220: each type shows and edits its own way.
        let selected = self.selected.contains(&key);
        let lines = self.app.channel_value_cell(&mut child, keys, selected);
        self.lines.extend(lines);
    }

    fn haul_cell(&mut self, ui: &mut Ui, key: u32, keys: &[ChannelKey], rect: Rect) {
        let ask = channels_list_haul::cell(
            ui,
            ui.id().with(("channels-haul", key)),
            rect,
            &self.app.editor.scene,
            keys,
            self.selected.contains(&key),
        );
        let lines = self.app.channels_list_haul(keys, ask);
        self.lines.extend(lines);
    }

    /// A computed row's cells: the gear and the greyed placeholder.
    fn computed_cell(&mut self, ui: &mut Ui, col: Col, placeholder: &str, rect: Rect) {
        match col {
            Col::State => paint_mark(ui.painter(), rect.center(), StateMark::Computed, true),
            Col::Value => {
                tree_list::value_text(
                    ui,
                    ui.id().with(("channels-computed", rect.min.y as i32)),
                    rect.shrink2(vec2(2., 0.)),
                    placeholder,
                    crate::typography::standard_font(),
                    theme::weak_text(),
                );
            }
            _ => {}
        }
    }
}

impl TreeHooks<u32> for Hooks<'_> {
    fn has_row_menu(&self, key: u32) -> bool {
        self.keys.contains_key(&key) || self.entries.contains_key(&key)
    }

    fn row_menu(&mut self, ui: &mut Ui, key: u32, _rename: &mut dyn FnMut()) {
        if let Some(&(item, entry)) = self.entries.get(&key) {
            self.lines.extend(entry_menu(ui, item, entry));
            return;
        }
        let Some(keys) = self.keys.get(&key).cloned() else {
            return;
        };
        if let Some(action) = self.app.channels_menu(ui, &keys) {
            self.chosen = Some(action);
        }
    }

    fn cell(&mut self, ui: &mut Ui, column: usize, key: u32, rect: Rect) {
        let Some(&col) = column.checked_sub(1).and_then(|i| self.columns.get(i)) else {
            return;
        };
        if let Some(placeholder) = self.computed.get(&key).copied() {
            self.computed_cell(ui, col, placeholder, rect);
            return;
        }
        let Some(keys) = self.keys.get(&key).cloned() else {
            return;
        };
        match col {
            Col::State => self.state_cell(ui, key, &keys, rect),
            Col::Value => self.value_cell(ui, key, &keys, rect),
            Col::Haul => self.haul_cell(ui, key, &keys, rect),
            Col::Source => {
                let at = self.app.editor.key_time();
                let text = source(&self.app.editor.scene, at, &keys[0]);
                let colour = if self.selected.contains(&key) {
                    theme::orange()
                } else {
                    theme::weak_text()
                };
                tree_list::value_text(
                    ui,
                    ui.id().with(("channels-source", key)),
                    rect,
                    &text,
                    crate::typography::standard_font(),
                    colour,
                );
            }
        }
    }

    /// CHL-103: a drag from a channel row's name carries its channels to
    /// the Schematic or the Groups list.
    fn outward_drag(&mut self, key: u32, response: &Response) -> bool {
        let Some(keys) = self.keys.get(&key) else {
            return false;
        };
        let drag =
            crate::anim::channels_list_drag::payload(keys, &self.app.editor.anim.selected_channels);
        response.dnd_set_drag_payload(drag);
        true
    }

    fn has_header_menu(&self) -> bool {
        true
    }

    /// CHL-171: tick the columns to show; Name always shows.
    fn header_menu(&mut self, ui: &mut Ui) {
        let mut cols = self.columns.clone();
        for col in [Col::Haul, Col::Source, Col::State, Col::Value] {
            let mut on = cols.contains(&col);
            if ui.checkbox(&mut on, col.heading().1).changed() {
                if on {
                    cols.push(col);
                } else {
                    cols.retain(|c| *c != col);
                }
                self.shown_columns = Some(cols.clone());
            }
        }
    }
}

/// The view options menu (CHL-200), behind the header's gear.
fn options_menu(ui: &mut Ui, o: &mut ViewOptions) {
    ui.gated(
        Some("Operandi has no packages"),
        egui::RadioButton::new(false, "Group by Package"),
    );
    ui.radio_value(&mut o.grouping, Grouping::ByItem, "Group by Item");
    ui.radio_value(&mut o.grouping, Grouping::Flat, "Flat List");
    ui.separator();
    ui.gated(
        Some("Operandi lists every channel; it has no hidden ones"),
        egui::Checkbox::new(&mut true, "Show All"),
    );
    ui.checkbox(&mut o.merged, "Show Merged")
        .on_hover_text("One row per channel for all the listed items, edited together");
    ui.checkbox(&mut o.group_members, "Show Group Members")
        .on_hover_text("List the members of the group picked in the Groups panel");
    ui.separator();
    ui.checkbox(&mut o.add_transforms, "Show Add Transform Entries")
        .on_hover_text("The (add position), (add rotation) and (add scale) rows");
}

impl Operandi {
    /// The items the panel lists now (CHL-10, 11, 138).
    pub(crate) fn channels_list_items(&self) -> Vec<u64> {
        let s = &self.editor.scene;
        if let Some(ids) = &self.channels_list.locked {
            return ids
                .iter()
                .copied()
                .filter(|&id| s.item(id).is_some())
                .collect();
        }
        if self.channels_list.options.group_members
            && let Some(group) = self
                .picked_group()
                .and_then(|g| s.groups.iter().find(|x| x.id == g))
        {
            return group
                .members
                .iter()
                .copied()
                .filter(|&id| s.item(id).is_some())
                .collect();
        }
        s.selected_items()
    }

    /// Lock (CHL-11, 134) and Load Selected (CHL-12): `lock` turns it on
    /// or off; `load` puts the selected items at the top of a locked list.
    pub(crate) fn channels_list_lock(&mut self, lock: bool, load: bool) {
        let items = self.editor.scene.selected_items();
        self.channels_list.locked = match (lock, self.channels_list.locked.take()) {
            (false, _) => None,
            (true, Some(ids)) => {
                if load {
                    let mut out: Vec<u64> = items.clone();
                    out.extend(ids.into_iter().filter(|id| !items.contains(id)));
                    Some(out)
                } else {
                    Some(ids)
                }
            }
            (true, None) => Some(items),
        };
    }

    /// The header (CHL-130..133): Lock, Load Selected on the left; Group
    /// Members, Animated Only, Transform, Item Channels, a gap, Search on
    /// the right; the options gear last (CHL-200, provisional place).
    fn channels_list_header(&mut self, ui: &mut Ui, state: &mut TreeState<u32>) {
        let mut locked = self.channels_list.locked.is_some();
        let mut load = false;
        let mut o = self.channels_list.options.clone();
        let mut search = state.search.open;
        tree_list::tool_row(ui, state, false, |ui, side| {
            if side == Side::Left {
                if icon_button(ui, HeaderIcon::Lock, Some(locked), None)
                    .on_hover_text(TIP_LOCK)
                    .clicked()
                {
                    locked = !locked;
                }
                let why = crate::unavailable::unless(locked, "Only while the list is locked");
                if icon_button(ui, HeaderIcon::LoadSelected, None, why)
                    .on_hover_text(TIP_LOAD)
                    .clicked()
                {
                    load = true;
                }
                return;
            }
            // Right to left: the gear, Search, a gap, then the toggles.
            let gear = icon_button(ui, HeaderIcon::Gear, None, None)
                .on_hover_text("View options: grouping, merged rows, add-transform rows");
            egui::Popup::menu(&gear).show(|ui| options_menu(ui, &mut o));
            if icon_button(ui, HeaderIcon::Search, Some(search), None)
                .on_hover_text(TIP_SEARCH)
                .clicked()
            {
                search = !search;
            }
            ui.add_space(6.);
            let toggles: [(HeaderIcon, &mut bool, &str); 4] = [
                (HeaderIcon::ItemChannels, &mut o.item_channels, TIP_ITEM),
                (HeaderIcon::Transform, &mut o.transforms, TIP_TRANSFORM),
                (HeaderIcon::AnimatedOnly, &mut o.animated_only, TIP_ANIMATED),
                (HeaderIcon::GroupMembers, &mut o.group_members, TIP_MEMBERS),
            ];
            for (icon, on, tip) in toggles {
                if icon_button(ui, icon, Some(*on), None)
                    .on_hover_text(tip)
                    .clicked()
                {
                    *on = !*on;
                }
            }
        });
        // CHL-190: closing the search row removes the filter.
        if state.search.open && !search {
            state.search.text.clear();
        }
        state.search.open = search;
        self.channels_list_lock(locked, load);
        self.channels_list.options = o;
    }

    /// The panel (PanelKind::Channels).
    pub(crate) fn channels_list_panel(&mut self, ui: &mut Ui, _area: Rect) {
        let mut state = std::mem::take(&mut self.channels_list.tree);
        self.channels_list_header(ui, &mut state);
        let columns = self.channels_list.options.columns.clone();
        let spec = spec_for(&columns);
        let items = self.channels_list_items();
        let (rows, what) = rows_of::build_rows(&rows_of::Source {
            scene: &self.editor.scene,
            items: &items,
            options: &self.channels_list.options,
            closed: &self.channels_list.closed,
            selected: &self.editor.anim.selected_channels,
            columns: spec.columns.len(),
        });
        state.name_heading = Some(rows_of::name_heading(&self.editor.scene, &items));
        state.reorder_columns = true;
        self.channels_list.rows = what.clone();
        let mut editors = std::mem::take(&mut self.text_editors);
        let mut hooks = self.channels_list_hooks(&rows, &what, columns);
        let events = tree_list::show(ui, &spec, &mut state, &rows, &mut hooks, &mut editors);
        let (mut lines, chosen, shown) = (hooks.lines, hooks.chosen, hooks.shown_columns);
        // Keep the text fields the value cells registered while drawing.
        self.text_editors.extend(editors);
        self.channels_list.tree = state;
        if let Some(cols) = shown {
            self.channels_list.options.columns = cols;
        }
        if let Some((from, to)) = self.channels_list.tree.moved_column.take() {
            self.channels_list_move_column(from, to);
        }
        for event in events {
            lines.extend(self.channels_list_event(event));
        }
        if escape_over(ui) {
            // CHL-213: Esc over the panel clears the item selection.
            lines.push(CLEAR_ITEMS.into());
        }
        crate::anim::channels_list_drag::ghost(ui.ctx(), &self.editor.anim.selected_channels);
        self.channels_list_run(lines);
        if let Some(action) = chosen {
            self.channels_menu_run(action);
        }
    }

    /// The per-frame hooks: each channel row's keys and state, each
    /// computed row's placeholder.
    fn channels_list_hooks(
        &mut self,
        rows: &[TreeRow<u32>],
        what: &[RowFor],
        columns: Vec<Col>,
    ) -> Hooks<'_> {
        let mut keys = HashMap::new();
        let mut lights = HashMap::new();
        let mut computed = HashMap::new();
        let mut entries = HashMap::new();
        for (i, w) in what.iter().enumerate() {
            match w {
                RowFor::Channel(ks) => {
                    keys.insert(i as u32, ks.clone());
                    lights.insert(i as u32, self.row_light(ks).and_then(|l| l.status()));
                }
                RowFor::Computed { placeholder, .. } => {
                    computed.insert(i as u32, *placeholder);
                }
                RowFor::StackEntry(item, entry) => {
                    entries.insert(i as u32, (*item, *entry));
                }
                _ => {}
            }
        }
        let selected = rows
            .iter()
            .filter(|r| r.selected == tree_list::Selected::Yes)
            .map(|r| r.key)
            .collect();
        Hooks {
            app: self,
            keys,
            lights,
            computed,
            entries,
            selected,
            columns,
            lines: Vec::new(),
            chosen: None,
            shown_columns: None,
        }
    }

    /// CHL-173: column `from` moves to `to` (indices count Name, which
    /// stays first).
    fn channels_list_move_column(&mut self, from: usize, to: usize) {
        let cols = &mut self.channels_list.options.columns;
        if let (Some(f), Some(t)) = (from.checked_sub(1), to.checked_sub(1))
            && f < cols.len()
            && t < cols.len()
        {
            let c = cols.remove(f);
            cols.insert(t, c);
        }
    }

    /// What a list event does, as command lines (selection is a UI
    /// command, no undo step, CHL-110).
    pub(crate) fn channels_list_event(&mut self, event: TreeEvent<u32>) -> Vec<String> {
        match event {
            TreeEvent::Disclosure { key, .. } => {
                let fold = match self.channels_list.rows.get(key as usize) {
                    Some(RowFor::Item(id)) => format!("item:{id}"),
                    Some(RowFor::Transform(id, g)) => format!("{g}:{id}"),
                    Some(RowFor::StackEntry(id, e)) => format!("xfrm{e}:{id}"),
                    Some(RowFor::TypeGroup(id)) => format!("type:{id}"),
                    _ => return Vec::new(),
                };
                toggle(&mut self.channels_list.closed, fold);
                Vec::new()
            }
            // CHL-149: the +/- opens a channel's link rows.
            TreeEvent::Attributes(key) => {
                if let Some(RowFor::Channel(ks)) = self.channels_list.rows.get(key as usize) {
                    let fold = rows_of::links_fold(&ks[0]);
                    toggle(&mut self.channels_list.closed, fold);
                }
                Vec::new()
            }
            TreeEvent::Click { key, how } => self.channels_list_click(key, how),
            // CHL-211: the channel and the rest of its set.
            TreeEvent::DoubleClick(key) => match self.channels_list.rows.get(key as usize) {
                Some(RowFor::Channel(ks)) => {
                    let all = rows_of::related(&self.editor.scene, &self.channels_list.rows, ks);
                    vec![format!(
                        "operandi.channel.select channels:{}",
                        all.join(",")
                    )]
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn channels_list_click(&mut self, key: u32, how: ClickHow) -> Vec<String> {
        let rows = &self.channels_list.rows;
        let add = how == ClickHow::Toggle;
        let list: Vec<String> = match rows.get(key as usize) {
            Some(RowFor::Channel(ks)) if add => {
                // UIC-32: Cmd/Ctrl adds or removes this one row.
                self.channels_list.tree.anchor = Some(key);
                return ks
                    .iter()
                    .map(|k| format!("operandi.channel.select channel:{} add:true", k.text()))
                    .collect();
            }
            Some(RowFor::Channel(ks)) if how == ClickHow::Range => self
                .channels_list_range(key)
                .unwrap_or_else(|| ks.iter().map(ChannelKey::text).collect()),
            Some(RowFor::Channel(ks)) => ks.iter().map(ChannelKey::text).collect(),
            Some(RowFor::AddUser(item)) => {
                let item = *item;
                self.channels_list.open_create(item);
                return Vec::new();
            }
            // CHL-147: no dialog; the entry goes on top of the stack.
            Some(RowFor::AddTransform(item, group)) => {
                return vec![rows_of::add_transform_line(*item, group)];
            }
            Some(_) => rows_of::channels_under(rows, key as usize),
            None => Vec::new(),
        };
        if list.is_empty() {
            return Vec::new();
        }
        self.channels_list.tree.anchor = Some(key);
        vec![format!(
            "operandi.channel.select channels:{} add:{add}",
            list.join(",")
        )]
    }

    /// UIC-31: the channel rows from the anchor to `to`, either way round.
    fn channels_list_range(&self, to: u32) -> Option<Vec<String>> {
        let from = self.channels_list.tree.anchor?;
        let (a, b) = (from.min(to) as usize, from.max(to) as usize);
        let rows = self.channels_list.rows.get(a..=b)?;
        Some(
            rows.iter()
                .filter_map(|r| match r {
                    RowFor::Channel(ks) => Some(ks.iter().map(ChannelKey::text)),
                    _ => None,
                })
                .flatten()
                .collect(),
        )
    }
}

/// CHL-213: what Esc over the panel runs.
pub(crate) const CLEAR_ITEMS: &str = "select.item";

/// Esc pressed with the pointer over the panel, no menu open and no field
/// being typed in.
fn escape_over(ui: &Ui) -> bool {
    ui.ui_contains_pointer()
        && ui.input(|i| i.key_pressed(Key::Escape))
        && ui.memory(|m| m.focused().is_none())
        && !egui::Popup::is_any_open(ui.ctx())
}

/// Adds `fold` to the set, or takes it out.
fn toggle(set: &mut BTreeSet<String>, fold: String) {
    if !set.remove(&fold) {
        set.insert(fold);
    }
}

/// Header tooltips (CHL-131): a title, then a sentence or two.
const TIP_LOCK: &str = "Lock\n\nKeep this list as it is when the item selection changes.";
const TIP_LOAD: &str =
    "Load Selected\n\nWhile the list is locked, add the selected items' channels at the top.";
const TIP_MEMBERS: &str = "Load Group Members\n\nWhen on, list the items of the group picked in \
     the Groups panel; when off, only the selected items' own channels.";
const TIP_ANIMATED: &str = "Load Animated Only\n\nWhen on, list only channels that have keys.";
const TIP_TRANSFORM: &str =
    "Load Transform Channels\n\nList each item's position, rotation and scale.";
const TIP_ITEM: &str =
    "Load Item Channels\n\nList each item's own channels: everything that isn't a transform.";
const TIP_SEARCH: &str = "Search\n\nShow or hide the search row.";

/// An added transform entry's right-click menu (#1074): Reset and Delete,
/// each one undo step.
fn entry_menu(ui: &mut Ui, item: u64, entry: u32) -> Vec<String> {
    let mut out = Vec::new();
    if ui
        .button("Reset Transform")
        .on_hover_text("Puts the entry back to no move, no turn or 100%")
        .clicked()
    {
        out.push(format!(
            "operandi.transform.resetEntry item:{item} entry:{entry}"
        ));
        ui.close();
    }
    if ui
        .button("Delete Transform")
        .on_hover_text("Removes the entry from the item's transform stack")
        .clicked()
    {
        out.push(format!(
            "operandi.transform.deleteEntry item:{item} entry:{entry}"
        ));
        ui.close();
    }
    out
}
