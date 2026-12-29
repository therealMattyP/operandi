//! The Channels panel's rows (spec v1 CHL-20..31, v1.1 CHL-140..151): what
//! each row stands for and the order they come in.
//!
//! By item (CHL-140), under each item node:
//! 1. "(add position)", "(add rotation)", "(add scale)" for items with a
//!    transform: a click adds that entry at the top of the item's
//!    transform stack (CHL-147, `operandi.transform.addEntry`);
//! 2. one node per transform-stack entry, top to bottom (CHL-140.3):
//!    "Position (Item)", "Rotation (Item)", "Scale (Item)" for the item's
//!    own (CHL-141), added entries by their name with a counter, e.g.
//!    "Position (Item) (2)". Each holds the computed "Transform" matrix,
//!    X/Y/Z, Rotation Order in the item's own Rotation, then "(add user
//!    channel)";
//! 3. the item-type group (CHL-142), titled "Mesh", "Camera" ...: the
//!    item's Local, Parent and World matrices (computed, CHL-161), its own
//!    channels in order, user channels last, then "(add user channel)".
//!
//! A channel with channel links gets a +/- (CHL-149) that opens one row
//! per link, "To Item:Channel" or "From Item:Channel".
use crate::anim::channels_list_ui::{Grouping, ViewOptions, display_name, listed_channels};
use crate::camera_light_ui::LocatorGlyph;
use crate::tree_list::{Cell, NameStyle, RowIcon, Selected, TreeRow};
use operandi_core::Scene;
use operandi_core::animation::ChannelKey;
use operandi_core::rig::pivot_part;
use operandi_core::transform_stack::{StackKind, StackSlot};
use std::collections::BTreeSet;

/// What a row stands for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RowFor {
    /// An item's node (with merged items, the first item's).
    Item(u64),
    /// "(add position)" and its kin ("pos", "rot", "scl"), CHL-147.
    AddTransform(u64, &'static str),
    /// An item's Position, Rotation or Scale node ("pos", "rot", "scl").
    Transform(u64, &'static str),
    /// An added transform-stack entry's node: item and entry id (#1074).
    StackEntry(u64, u32),
    /// The item-type group (CHL-142).
    TypeGroup(u64),
    /// A value Operandi works out (a matrix): shown greyed with its kind's
    /// placeholder, never edited (CHL-161, 222).
    Computed {
        item: u64,
        label: &'static str,
        placeholder: &'static str,
    },
    /// One channel; merged, the same channel of every listed item that
    /// has it (the first item's first).
    Channel(Vec<ChannelKey>),
    /// One channel link of a channel row (CHL-149): "To Item:Channel".
    Link(String),
    /// The greyed "(add user channel)" row (CHL-144, channels_list_user.rs).
    AddUser(u64),
}

/// The transform node groups, in order, with their titles (CHL-21).
pub(crate) const TRANSFORM_GROUPS: [(&str, &str); 3] =
    [("pos", "Position"), ("rot", "Rotation"), ("scl", "Scale")];

/// CHL-142: the item's own matrices, at the top of its type group.
const ITEM_MATRICES: [&str; 5] = [
    "Local",
    "Parent",
    "World Position",
    "World Rotation",
    "World Scale",
];
/// The placeholder a matrix value shows (CHL-222).
pub(crate) const MATRIX: &str = "Matrix4";
/// The internal name of an item's rotation order channel (CHL-141).
const ROTATION_ORDER: &str = "rotOrder";

/// An item type's display name, the title of its type group (CHL-142).
pub(crate) fn type_name(scene: &Scene, id: u64) -> String {
    let Some(item) = scene.item(id) else {
        return "Item".into();
    };
    if item.environment.is_some() {
        return "Environment".into();
    }
    if item.is_dynamics_solver() {
        return "Dynamics Solver".into();
    }
    if item.physics_force().is_some() {
        return "Dynamics Force".into();
    }
    if item.particle_emitter().is_some() {
        return "Particle Emitter".into();
    }
    match LocatorGlyph::of(item) {
        Some(LocatorGlyph::Camera) => "Camera".into(),
        Some(LocatorGlyph::Light(kind)) => format!("{} Light", kind.label()),
        Some(LocatorGlyph::TextureLocator) => "Texture Locator".into(),
        Some(LocatorGlyph::TextureGroup) => "Texture Group".into(),
        Some(LocatorGlyph::GroupLocator) => "Group Locator".into(),
        Some(LocatorGlyph::Locator) => "Locator".into(),
        None if item.is_falloff() => "Falloff".into(),
        None if operandi_core::muscle::is_muscle(item) => "Muscle".into(),
        None => "Mesh".into(),
    }
}

/// The type icon for item `id`'s node and type group (CHL-142, ICONS.md).
pub(crate) fn type_icon(scene: &Scene, id: u64) -> RowIcon {
    match scene.item(id) {
        Some(item) => crate::render::item_icons::row_icon(item),
        None => RowIcon::None,
    }
}

/// Whether item `id` has a transform (CHL-140: environments don't).
fn has_transform(scene: &Scene, id: u64) -> bool {
    scene.item(id).is_some_and(|i| i.environment.is_none())
}

/// Whether `key` passes the header toggles (CHL-14..16, 137): a link
/// driving a channel doesn't make it animated.
pub(crate) fn shown(scene: &Scene, o: &ViewOptions, key: &ChannelKey) -> bool {
    let transform = key.transform_part().is_some() || in_pivot_row(scene, key);
    if transform && !o.transforms || !transform && !o.item_channels {
        return false;
    }
    !o.animated_only
        || scene
            .animation
            .channels
            .get(key)
            .is_some_and(|c| !c.curve.is_empty())
}

/// Each node's channel rows: one node per item, or merged one node for
/// all of them whose rows are the union by name (CHL-31a), each row
/// holding every item's key for that channel.
fn node_channels(
    scene: &Scene,
    items: &[u64],
    o: &ViewOptions,
) -> Vec<(u64, Vec<Vec<ChannelKey>>)> {
    if !o.merged {
        return items
            .iter()
            .map(|&id| {
                let rows = listed_channels(scene, id)
                    .into_iter()
                    .map(|n| vec![ChannelKey::new(id, &n)])
                    .filter(|ks| shown(scene, o, &ks[0]))
                    .collect();
                (id, rows)
            })
            .collect();
    }
    let lists: Vec<(u64, Vec<String>)> = items
        .iter()
        .map(|&id| (id, listed_channels(scene, id)))
        .collect();
    let mut names: Vec<&String> = Vec::new();
    for (_, list) in &lists {
        for n in list {
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    let rows = names
        .into_iter()
        .map(|n| {
            lists
                .iter()
                .filter(|(_, list)| list.contains(n))
                .map(|(id, _)| ChannelKey::new(*id, n))
                .collect::<Vec<_>>()
        })
        .filter(|ks| shown(scene, o, &ks[0]))
        .collect();
    items
        .first()
        .map(|&id| vec![(id, rows)])
        .unwrap_or_default()
}

/// The links of channel `key` (CHL-149): "To Item:Channel" where it drives
/// one, "From Item:Channel" where one drives it.
pub(crate) fn link_texts(scene: &Scene, key: &ChannelKey) -> Vec<String> {
    let name = |id: u64| {
        scene
            .item(id)
            .map_or_else(|| "?".into(), |i| i.name.clone())
    };
    let mut out = Vec::new();
    for p in &scene.animation.rig.pieces {
        let (Some(driven), Some(driver)) = (p.names.get("driven"), p.names.get("driver")) else {
            continue;
        };
        let Some(&from) = p.targets.first() else {
            continue;
        };
        if p.item == key.item && *driven == key.channel {
            out.push(format!("From {}:{driver}", name(from)));
        }
        if from == key.item && *driver == key.channel {
            out.push(format!("To {}:{driven}", name(p.item)));
        }
    }
    out
}

/// The folding key of a channel row's link list (open when in the set).
pub(crate) fn links_fold(key: &ChannelKey) -> String {
    format!("links:{}", key.text())
}

/// Where the rows come from.
pub(crate) struct Source<'a> {
    pub scene: &'a Scene,
    pub items: &'a [u64],
    pub options: &'a ViewOptions,
    /// Folded nodes (and opened link lists, [`links_fold`]).
    pub closed: &'a BTreeSet<String>,
    pub selected: &'a BTreeSet<ChannelKey>,
    pub columns: usize,
}

/// The rows the panel shows, and what each stands for (index = key).
pub(crate) fn build_rows(src: &Source) -> (Vec<TreeRow<u32>>, Vec<RowFor>) {
    let mut out = Rows {
        rows: Vec::new(),
        what: Vec::new(),
        src,
    };
    let o = src.options;
    let merged_count = if o.merged { src.items.len() } else { 1 };
    for (id, channels) in node_channels(src.scene, src.items, o) {
        if o.grouping == Grouping::Flat {
            for keys in channels {
                out.channel(keys, 0);
            }
            continue;
        }
        let name = crate::anim::channel_panel_ui::owner_name(src.scene, id);
        let title = if merged_count > 1 {
            format!("{name} [{merged_count}]")
        } else {
            name.clone()
        };
        let open = !src.closed.contains(&format!("item:{id}"));
        let icon = type_icon(src.scene, id);
        out.node(RowFor::Item(id), title, 0, open, icon);
        if open {
            out.item_body(id, &name, channels);
        }
    }
    (out.rows, out.what)
}

/// Collects rows as `build_rows` makes them.
struct Rows<'a> {
    rows: Vec<TreeRow<u32>>,
    what: Vec<RowFor>,
    src: &'a Source<'a>,
}

impl Rows<'_> {
    fn new_row(&self, depth: usize, name: String) -> TreeRow<u32> {
        TreeRow::new(self.what.len() as u32, depth, name, self.src.columns)
    }

    fn push(&mut self, row: TreeRow<u32>, what: RowFor) {
        self.rows.push(row);
        self.what.push(what);
    }

    /// An item's add rows, transform nodes and type group (CHL-140).
    fn item_body(&mut self, id: u64, name: &str, channels: Vec<Vec<ChannelKey>>) {
        let o = self.src.options;
        let transforms = o.transforms && has_transform(self.src.scene, id);
        if transforms && o.add_transforms {
            for (group, label) in TRANSFORM_GROUPS {
                self.add_transform_row(id, group, label);
            }
        }
        if transforms {
            for slot in stack_slots(self.src.scene, id) {
                let stem = match &slot {
                    // ITS-12: an Inverse row has no channels to list.
                    StackSlot::Pivot(row) => match row.channel_group() {
                        Some(group) => group.to_string(),
                        None => continue,
                    },
                    StackSlot::Primary(k) => k.channel_group().to_string(),
                    StackSlot::Extra(e) => format!("xfrm{}.{}", e.id, e.kind.channel_group()),
                };
                let in_slot: Vec<Vec<ChannelKey>> = channels
                    .iter()
                    .filter(|ks| transform_stem(&ks[0]) == Some(stem.as_str()))
                    .cloned()
                    .collect();
                // CHL-137: Animated Only hides a node with nothing left.
                if in_slot.is_empty() && o.animated_only {
                    continue;
                }
                match slot {
                    StackSlot::Primary(k) => {
                        let group = k.channel_group();
                        self.transform_node(id, name, group, k.label(), in_slot);
                    }
                    StackSlot::Extra(e) => {
                        let title = entry_title(self.src.scene, id, name, e.id);
                        self.entry_node(id, e.id, e.kind, title, in_slot);
                    }
                    StackSlot::Pivot(row) => {
                        if let Some(group) = row.channel_group() {
                            self.transform_node(id, name, group, row.label(), in_slot);
                        }
                    }
                }
            }
        }
        let own: Vec<Vec<ChannelKey>> = channels
            .into_iter()
            .filter(|ks| ks[0].transform_part().is_none() && !in_pivot_row(self.src.scene, &ks[0]))
            .collect();
        if o.item_channels && !(own.is_empty() && o.animated_only) {
            self.type_group(id, own);
        }
    }

    fn transform_node(
        &mut self,
        id: u64,
        name: &str,
        group: &'static str,
        label: &str,
        channels: Vec<Vec<ChannelKey>>,
    ) {
        let open = !self.src.closed.contains(&format!("{group}:{id}"));
        let icon = RowIcon::Icon(transform_icon(group));
        self.node(
            RowFor::Transform(id, group),
            format!("{label} ({name})"),
            1,
            open,
            icon,
        );
        if !open {
            return;
        }
        let o = self.src.options;
        if !o.animated_only {
            self.computed(id, "Transform", 2);
        }
        for keys in channels {
            self.channel(keys, 2);
        }
        if group == "rot" && !o.animated_only && !o.merged {
            let key = ChannelKey::new(id, ROTATION_ORDER);
            if operandi_core::channels::find(
                self.src.scene,
                operandi_core::channels::Target::Item(id),
                ROTATION_ORDER,
            )
            .is_some()
            {
                self.channel(vec![key], 2);
            }
        }
        self.add_user_row(id, 2);
    }

    /// An added stack entry's node: like the item's own, without Rotation
    /// Order (an added Rotation turns in the item's order, provisional).
    fn entry_node(
        &mut self,
        id: u64,
        entry: u32,
        kind: StackKind,
        title: String,
        channels: Vec<Vec<ChannelKey>>,
    ) {
        let open = !self.src.closed.contains(&format!("xfrm{entry}:{id}"));
        let icon = RowIcon::Icon(transform_icon(kind.channel_group()));
        self.node(RowFor::StackEntry(id, entry), title, 1, open, icon);
        if !open {
            return;
        }
        if !self.src.options.animated_only {
            self.computed(id, "Transform", 2);
        }
        for keys in channels {
            self.channel(keys, 2);
        }
        self.add_user_row(id, 2);
    }

    fn type_group(&mut self, id: u64, channels: Vec<Vec<ChannelKey>>) {
        let open = !self.src.closed.contains(&format!("type:{id}"));
        let icon = type_icon(self.src.scene, id);
        let title = type_name(self.src.scene, id);
        self.node(RowFor::TypeGroup(id), title, 1, open, icon);
        if !open {
            return;
        }
        if has_transform(self.src.scene, id) && !self.src.options.animated_only {
            for label in ITEM_MATRICES {
                self.computed(id, label, 2);
            }
        }
        for keys in channels {
            self.channel(keys, 2);
        }
        self.add_user_row(id, 2);
    }

    fn node(&mut self, what: RowFor, title: String, depth: usize, open: bool, icon: RowIcon) {
        let mut row = self.new_row(depth, title);
        row.disclosure = Some(open);
        row.icon = icon;
        // CHL-148: every node title is bold.
        row.style = NameStyle {
            bold: true,
            ..Default::default()
        };
        row.tip = Some(match what {
            RowFor::Item(_) => "Click to select all of this item's channels".into(),
            RowFor::StackEntry(..) => {
                "Click to select its channels; right-click to reset or delete it".into()
            }
            _ => "Click to select all of these channels".into(),
        });
        self.push(row, what);
    }

    /// CHL-147: a click adds an entry of this kind at the top of the
    /// item's transform stack. Drawn greyed like every "(add ...)" row.
    fn add_transform_row(&mut self, item: u64, group: &'static str, label: &str) {
        let mut row = self.new_row(1, format!("(add {})", label.to_lowercase()));
        row.style.dimmed = true;
        row.tip = Some(format!(
            "Click to add another {} at the top of this item's transform stack",
            label.to_lowercase()
        ));
        row.fixed = true;
        row.search_keep = true;
        self.push(row, RowFor::AddTransform(item, group));
    }

    /// A computed matrix row (CHL-161, 222): greyed placeholder.
    fn computed(&mut self, item: u64, label: &'static str, depth: usize) {
        let mut row = self.new_row(depth, label.to_string());
        custom_cells(&mut row);
        row.tip = Some("Worked out by Operandi from the item's transforms; it can't be set".into());
        row.fixed = true;
        self.push(
            row,
            RowFor::Computed {
                item,
                label,
                placeholder: MATRIX,
            },
        );
    }

    /// CHL-144: the greyed row that opens Create User Channel.
    fn add_user_row(&mut self, item: u64, depth: usize) {
        let mut row = self.new_row(
            depth,
            crate::anim::channels_list_user::ADD_ROW_LABEL.to_string(),
        );
        row.style.dimmed = true;
        row.tip = Some("Click to add a channel of your own to this item".into());
        row.fixed = true;
        self.push(row, RowFor::AddUser(item));
    }

    fn channel(&mut self, keys: Vec<ChannelKey>, depth: usize) {
        let scene = self.src.scene;
        let first = keys[0].clone();
        let mut row = self.new_row(depth, display_name(scene, &first));
        custom_cells(&mut row);
        row.selected = if keys.iter().any(|k| self.src.selected.contains(k)) {
            Selected::Yes
        } else {
            Selected::No
        };
        let items = if keys.len() > 1 {
            format!(", {} items", keys.len())
        } else {
            String::new()
        };
        row.tip = Some(format!(
            "{}{items}: click to select the channel, double-click for its set",
            first.channel
        ));
        row.fixed = true;
        // CHL-224: a locked channel greys only its name.
        row.style.dimmed = crate::anim::channel_value_editors::greyed(scene, &keys);
        let links = if keys.len() == 1 {
            link_texts(scene, &first)
        } else {
            Vec::new()
        };
        let open = self.src.closed.contains(&links_fold(&first));
        if !links.is_empty() {
            row.attributes = Some(open);
        }
        self.push(row, RowFor::Channel(keys));
        if open {
            for text in links {
                let mut row = self.new_row(depth + 1, text.clone());
                row.fixed = true;
                self.push(row, RowFor::Link(text));
            }
        }
    }
}

/// Every column after Name (index 0) is drawn by the panel: which column
/// is which depends on the shown columns (CHL-171, 173).
fn custom_cells(row: &mut TreeRow<u32>) {
    for c in row.cells.iter_mut().skip(1) {
        *c = Cell::Custom;
    }
}

/// CHL-147: the command an "(add position)" row (or its kin) runs.
pub(crate) fn add_transform_line(item: u64, group: &str) -> String {
    let kind = StackKind::ALL
        .into_iter()
        .find(|k| k.channel_group() == group)
        .unwrap_or(StackKind::Position);
    format!(
        "operandi.transform.addEntry item:{item} kind:{} row:0",
        kind.label().to_lowercase()
    )
}

/// Item `id`'s transform stack, top to bottom: the plain Position /
/// Rotation / Scale when it has none (transform_stack.rs).
fn stack_slots(scene: &Scene, id: u64) -> Vec<StackSlot> {
    match scene.item(id).and_then(|i| i.transform_stack.as_deref()) {
        Some(stack) => stack.slots.clone(),
        None => StackKind::ALL.into_iter().map(StackSlot::Primary).collect(),
    }
}

/// Whether pivot channel `key` belongs to a row of its item's stack, so it
/// lists there (ITS-50). An item whose pivot was never moved has none.
fn in_pivot_row(scene: &Scene, key: &ChannelKey) -> bool {
    pivot_part(&key.channel)
        .is_some_and(|(row, _)| stack_slots(scene, key.item).contains(&StackSlot::Pivot(row)))
}

/// A transform channel's node: "pos" for `pos.X`, "xfrm3.pos" for an
/// added entry's `xfrm3.pos.X`, "pivot.pos" for the pivot's `pivot.pos.X`;
/// `None` for other channels.
pub(crate) fn transform_stem(key: &ChannelKey) -> Option<&str> {
    if key.transform_part().is_none() {
        pivot_part(&key.channel)?;
    }
    key.channel.rsplit_once('.').map(|(stem, _)| stem)
}

/// CHL-141: an added entry's node title: its name, with a counter when it
/// still has the default "<Kind> (<item>)" name: the item's own entry of
/// that kind is (1), added ones count up from the bottom of the stack.
pub(crate) fn entry_title(scene: &Scene, id: u64, item: &str, entry: u32) -> String {
    let slots = stack_slots(scene, id);
    let Some(e) = slots.iter().find_map(|s| match s {
        StackSlot::Extra(e) if e.id == entry => Some(e),
        _ => None,
    }) else {
        return String::new();
    };
    let plain = format!("{} ({item})", e.kind.label());
    if e.name != plain {
        return e.name.clone();
    }
    let below = slots
        .iter()
        .rev()
        .take_while(|s| !matches!(s, StackSlot::Extra(x) if x.id == entry))
        .filter(|s| matches!(s, StackSlot::Extra(x) if x.kind == e.kind))
        .count();
    format!("{plain} ({})", below + 2)
}

/// The transform nodes' icons (CHL-141, ICONS.md; placeholders).
fn transform_icon(group: &str) -> crate::icons::Icon {
    match group {
        "pos" | "pivot.pos" | "pivot.posComp" => crate::icons::Icon::Move,
        "rot" | "pivot.rot" | "pivot.rotComp" => crate::icons::Icon::Rotate,
        _ => crate::icons::Icon::Scale,
    }
}

/// Whether the rows have a node for item `id`'s transform row `group`.
fn lists_node(rows: &[RowFor], id: u64, group: &str) -> bool {
    rows.iter()
        .any(|r| matches!(r, RowFor::Transform(i, g) if *i == id && *g == group))
}

/// The keys of every channel row under the node at `index`.
pub(crate) fn channels_under(rows: &[RowFor], index: usize) -> Vec<String> {
    #[derive(PartialEq)]
    enum Part {
        All,
        Transform(String),
        Own,
    }
    let (id, part) = match rows.get(index) {
        Some(RowFor::Item(id)) => (*id, Part::All),
        Some(RowFor::Transform(id, g)) => (*id, Part::Transform(g.to_string())),
        Some(RowFor::StackEntry(id, e)) => {
            let group = rows.iter().find_map(|r| match r {
                RowFor::Channel(ks) if ks[0].item == *id => transform_stem(&ks[0])
                    .filter(|s| s.starts_with(&format!("xfrm{e}.")))
                    .map(str::to_string),
                _ => None,
            });
            match group {
                Some(g) => (*id, Part::Transform(g)),
                None => return Vec::new(),
            }
        }
        Some(RowFor::TypeGroup(id)) => (*id, Part::Own),
        _ => return Vec::new(),
    };
    rows.iter()
        .filter_map(|r| match r {
            RowFor::Channel(ks) if ks.iter().any(|k| k.item == id) => Some(ks),
            _ => None,
        })
        .filter(|ks| match &part {
            Part::All => true,
            Part::Transform(g) => transform_stem(&ks[0]) == Some(g.as_str()),
            // A pivot row's channels are under that row, not here.
            Part::Own => transform_stem(&ks[0])
                .is_none_or(|g| g.starts_with("pivot.") && !lists_node(rows, id, g)),
        })
        .flat_map(|ks| ks.iter().map(ChannelKey::text))
        .collect()
}

/// CHL-211: a channel and the others of its set: X/Y/Z of a transform,
/// R/G/B of a colour, the components of a user vector.
pub(crate) fn related(scene: &Scene, rows: &[RowFor], keys: &[ChannelKey]) -> Vec<String> {
    let stem = |k: &ChannelKey| -> Option<String> {
        if let Some(stem) = transform_stem(k) {
            return Some(format!("{}:{stem}", k.item));
        }
        if let Some(u) = scene
            .animation
            .rig
            .user
            .iter()
            .find(|u| u.item == k.item && u.channel_names().contains(&k.channel))
            .filter(|u| u.channel_names().len() > 1)
        {
            return Some(format!("{}:user:{}", k.item, u.name));
        }
        let (base, part) = k.channel.split_once('.')?;
        matches!(part, "r" | "g" | "b").then(|| format!("{}:{base}", k.item))
    };
    let wanted: BTreeSet<String> = keys.iter().filter_map(stem).collect();
    let mut out: Vec<String> = rows
        .iter()
        .filter_map(|r| match r {
            RowFor::Channel(ks) => Some(ks),
            _ => None,
        })
        .flatten()
        .filter(|k| stem(k).is_some_and(|s| wanted.contains(&s)))
        .map(ChannelKey::text)
        .collect();
    for k in keys {
        if !out.contains(&k.text()) {
            out.push(k.text());
        }
    }
    out
}

/// CHL-150: the Name column's header: the first item's name, "Item, etc."
/// for more than one, "Name" for an empty list.
pub(crate) fn name_heading(scene: &Scene, items: &[u64]) -> String {
    match items {
        [] => "Name".into(),
        [one] => crate::anim::channel_panel_ui::owner_name(scene, *one),
        [first, ..] => format!(
            "{}, etc.",
            crate::anim::channel_panel_ui::owner_name(scene, *first)
        ),
    }
}
