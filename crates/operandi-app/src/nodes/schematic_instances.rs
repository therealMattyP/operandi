//! Several Schematic panels at once (One Schematic step 5A, handoff Q4),
//! each at its own level with its own page, view and selection.
//!
//! The editors' code reads one state: the rig Schematic's
//! `Operandi::schematic` and the material editors' `Operandi::graph_window`.
//! Those two fields hold the **current** panel's state ("checked out");
//! every other panel's state is parked here. A panel is checked out while
//! it draws, and stays current when the pointer was over it, so commands
//! that name "the Schematic" act on the panel last used (step 5 proposal,
//! D5-2: focused, else last used).
//!
//! Where a panel shows (its **host**): the docked Schematic panel
//! (`PanelKind::Schematic`, one per layout; since step 6 it is also the
//! Node View, #1953), the Schematic's own window (F12) and further windows
//! from `operandi.graph.newWindow`. A panel keeps its state when its host
//! closes; only an extra window's panel ends with its window.
//!
//! What a panel shows (its tabs, level, views and selection) is kept for
//! each open scene (`SceneLevels`), as ids start again in every scene.
//!
//! Session state only: nothing here is saved (layouts keep their panel
//! kinds, NG-82, docs/ONE_SCHEMATIC_HANDOFF.md).
use super::schematic_path::ViewMemory;
use std::collections::BTreeMap;

/// A panel's id: never reused in a session, like item ids.
pub(crate) type InstanceId = u64;

/// The panel the app starts with; its egui ids are today's, unsalted.
pub(crate) const FIRST: InstanceId = 1;

/// Where a panel is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Host {
    /// The docked Schematic panel (`PanelKind::Schematic`).
    Panel,
    /// A Schematic window: 0 is F12's (`operandi.rig.schematicView`),
    /// others come from `operandi.graph.newWindow`.
    Window(u32),
}

impl Host {
    pub(crate) fn name(self) -> String {
        match self {
            Host::Panel => "docked panel".into(),
            Host::Window(0) => "Schematic window".into(),
            Host::Window(n) => format!("window {n}"),
        }
    }
}

/// Which editor a panel's level uses: the rig workspaces, or a material
/// (a Material Group's board or a node graph).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Domain {
    #[default]
    Rig,
    Material,
    /// A mesh item's Mesh Stack (`stack:<id>`, plan 4.1).
    Stack,
    /// A tool preset's graph (`preset:<id>`, plan 5.2).
    Preset,
}

/// One Schematic panel. `P` is its editor state while parked: the rig
/// Schematic's and the material editors' (`main.rs` names the types, so
/// this area needn't reach into `rigging`).
pub(crate) struct Instance<P> {
    pub host: Option<Host>,
    pub domain: Domain,
    /// Follow selection (provisional, step 5 proposal section 1.3): the
    /// panel follows the Shader Tree selection and entry points may move
    /// it to another level. Off, it keeps its level.
    pub follow: bool,
    /// Each level's and page's view for the session (NG-82).
    pub views: ViewMemory,
    /// When it was last used (a counter, larger is later).
    pub used: u64,
    /// Its tabs (NG-450, plan 4.7).
    pub tabs: super::schematic_tabs::Tabs,
    /// Its editor state while another panel is checked out.
    parked: Option<Box<P>>,
}

impl<P> Instance<P> {
    fn new(host: Option<Host>, domain: Domain, follow: bool) -> Self {
        Self {
            host,
            domain,
            follow,
            views: ViewMemory::default(),
            used: 0,
            tabs: Default::default(),
            parked: None,
        }
    }
}

/// What a Schematic panel shows of one scene. Item, layer and graph ids
/// start again in each scene, so none of it may be read with another one.
struct Shown<P> {
    domain: Domain,
    views: ViewMemory,
    tabs: super::schematic_tabs::Tabs,
    state: P,
}

/// What every Schematic panel shows of one open scene, while another scene
/// is edited (`files/scenes.rs`). A panel without an entry starts afresh.
pub(crate) struct SceneLevels<P>(BTreeMap<InstanceId, Shown<P>>);

impl<P> Default for SceneLevels<P> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

/// Every Schematic panel of the session.
pub(crate) struct Instances<P> {
    list: BTreeMap<InstanceId, Instance<P>>,
    /// The panel whose state is in `Operandi::schematic` / `graph_window`.
    current: InstanceId,
    next: InstanceId,
    clock: u64,
    /// Extra windows open now (`Host::Window(n)`, n ≥ 1), in opening order.
    pub windows: Vec<u32>,
    next_window: u32,
    /// The hosts entry points chose since the last frame, for their reveal
    /// after the frame's panels drew (a script may run several entry
    /// points between two frames).
    pub reveal: Vec<Host>,
    /// A panel is drawing: the current panel may not change until it is
    /// done (its editor holds the checked-out state).
    pub drawing: bool,
    /// Windows opened mid-draw, and the panel whose level each copies.
    pub copy_from: BTreeMap<InstanceId, InstanceId>,
    /// The last pick in the Items list: a counter, and the item picked
    /// then. Each panel's unpinned stack tab answers it once (NG-451).
    pub list_pick: (u64, Option<u64>),
    /// The last pick in the Tool Presets list: a counter, and the preset
    /// picked then. Each panel's unpinned preset tab answers it once
    /// (NG-295).
    pub preset_pick: (u64, Option<String>),
}

impl<P> Instances<P> {
    /// An item was picked in the Items list (`None`: nothing is picked).
    pub(crate) fn list_picked(&mut self, item: Option<u64>) {
        self.list_pick = (self.list_pick.0 + 1, item);
    }

    /// A preset was picked in the Tool Presets list.
    pub(crate) fn preset_picked(&mut self, id: &str) {
        self.preset_pick = (self.preset_pick.0 + 1, Some(id.to_owned()));
    }
}

impl<P> Default for Instances<P> {
    fn default() -> Self {
        let mut list = BTreeMap::new();
        list.insert(FIRST, Instance::new(None, Domain::Rig, true));
        Self {
            list,
            current: FIRST,
            next: FIRST + 1,
            clock: 0,
            windows: Vec::new(),
            next_window: 1,
            reveal: Vec::new(),
            drawing: false,
            copy_from: BTreeMap::new(),
            list_pick: (0, None),
            preset_pick: (0, None),
        }
    }
}

impl<P: Default> Instances<P> {
    pub(crate) fn current(&self) -> InstanceId {
        self.current
    }

    pub(crate) fn get(&self, id: InstanceId) -> Option<&Instance<P>> {
        self.list.get(&id)
    }

    pub(crate) fn current_mut(&mut self) -> &mut Instance<P> {
        self.list
            .get_mut(&self.current)
            .expect("the current Schematic panel exists")
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = InstanceId> + '_ {
        self.list.keys().copied()
    }

    /// The panel `host` shows. A host shown for the first time takes the
    /// current panel when that one isn't shown anywhere yet (so the panel
    /// an entry point set up is the one that appears), else a new panel
    /// at `domain`, following the selection.
    pub(crate) fn for_host(&mut self, host: Host, domain: Domain) -> InstanceId {
        if let Some(id) = self.with_host(host) {
            return id;
        }
        let current = self.current;
        if let Some(i) = self.list.get_mut(&current)
            && i.host.is_none()
        {
            i.host = Some(host);
            i.domain = domain;
            return current;
        }
        self.add(Some(host), domain, true)
    }

    /// Moves the panel shown in `from` to `to` (the rig Schematic docked
    /// from its window, or back): it keeps its page, views and selection,
    /// as the one Schematic did before step 5.
    pub(crate) fn rehost(&mut self, from: Host, to: Host) -> Option<InstanceId> {
        if self.with_host(to).is_some() {
            return None;
        }
        let id = self.with_host(from)?;
        self.list.get_mut(&id)?.host = Some(to);
        Some(id)
    }

    /// The panel `host` shows, if it has one.
    pub(crate) fn with_host(&self, host: Host) -> Option<InstanceId> {
        self.list
            .iter()
            .find(|(_, i)| i.host == Some(host))
            .map(|(id, _)| *id)
    }

    /// A new panel; its state is fresh (the caller may copy into it).
    pub(crate) fn add(&mut self, host: Option<Host>, domain: Domain, follow: bool) -> InstanceId {
        let id = self.next;
        self.next += 1;
        let mut instance = Instance::new(host, domain, follow);
        instance.parked = Some(Box::default());
        self.list.insert(id, instance);
        id
    }

    /// A new extra window's host number.
    pub(crate) fn new_window(&mut self) -> u32 {
        let n = self.next_window;
        self.next_window += 1;
        self.windows.push(n);
        n
    }

    /// Closes extra window `n` and forgets its panel (unless it is the
    /// current one, which the caller checks out of first).
    pub(crate) fn close_window(&mut self, n: u32) {
        self.windows.retain(|w| *w != n);
        let host = Host::Window(n);
        if let Some(id) = self.with_host(host)
            && id != self.current
        {
            self.list.remove(&id);
        }
    }

    /// Marks `id` as used now.
    pub(crate) fn touch(&mut self, id: InstanceId) {
        self.clock += 1;
        let clock = self.clock;
        if let Some(i) = self.list.get_mut(&id) {
            i.used = clock;
        }
    }

    /// Of the panels `shown` accepts at `domain` (and following the
    /// selection, when `following`), the current one, else the one used
    /// last.
    pub(crate) fn pick(
        &self,
        domain: Domain,
        following: bool,
        shown: impl Fn(Host) -> bool,
    ) -> Option<InstanceId> {
        let fits = |i: &Instance<P>| {
            i.domain == domain && (!following || i.follow) && i.host.is_some_and(&shown)
        };
        if self.list.get(&self.current).is_some_and(fits) {
            return Some(self.current);
        }
        self.list
            .iter()
            .filter(|(_, i)| fits(i))
            .max_by_key(|(_, i)| i.used)
            .map(|(id, _)| *id)
    }

    /// Makes `id` current: its parked state comes out, the current panel's
    /// state goes in. The caller swaps the editors' fields (`swap_state`).
    fn exchange(&mut self, id: InstanceId, out: P) -> Option<P> {
        let incoming = self.list.get_mut(&id)?.parked.take()?;
        if let Some(i) = self.list.get_mut(&self.current) {
            i.parked = Some(Box::new(out));
        }
        self.current = id;
        Some(*incoming)
    }

    /// Another scene is edited from now on: every panel's tabs, views and
    /// state go into `scene`, and the ones it held come out. `current` is
    /// the current panel's state (the editors' fields). Hosts, windows and
    /// Follow selection belong to the session and stay.
    fn swap_scene(&mut self, scene: &mut SceneLevels<P>, current: &mut P) {
        let mut incoming = std::mem::take(&mut scene.0);
        let (pick, preset) = (self.list_pick.0, self.preset_pick.0);
        for (id, i) in &mut self.list {
            let mut new = incoming.remove(id).unwrap_or_else(|| Shown {
                domain: Domain::default(),
                views: ViewMemory::default(),
                tabs: Default::default(),
                state: P::default(),
            });
            // Picks made while another scene was edited aren't for this one.
            new.tabs.seen_pick = pick;
            new.tabs.seen_preset = preset;
            std::mem::swap(&mut i.domain, &mut new.domain);
            std::mem::swap(&mut i.views, &mut new.views);
            std::mem::swap(&mut i.tabs, &mut new.tabs);
            let state = i.parked.as_deref_mut().unwrap_or(current);
            std::mem::swap(state, &mut new.state);
            scene.0.insert(*id, new);
        }
    }
}

impl crate::Operandi {
    /// Puts what the Schematic panels show in `scene` and takes out what
    /// it held (a default one: every panel starts afresh, at the rig).
    pub(crate) fn schematic_swap_scene(&mut self, scene: &mut SceneLevels<crate::PanelState>) {
        let open = self.schematic.open;
        let frame_target = self.schematic.frame_target;
        let reveal = self.graph_window.reveal;
        let mut current = (
            std::mem::take(&mut self.schematic),
            std::mem::take(&mut self.graph_window),
        );
        self.schematics.swap_scene(scene, &mut current);
        (self.schematic, self.graph_window) = current;
        self.schematic.open = open;
        self.schematic.frame_target = frame_target;
        self.graph_window.reveal = reveal;
        // The Shader Tree's selection now isn't a new pick to follow.
        let selected = self.shading.selected.last().copied();
        self.graph_window.followed = selected;
        for i in self.schematics.list.values_mut() {
            if let Some(state) = &mut i.parked {
                state.1.followed = selected;
            }
        }
    }

    /// The scene being edited gave way to another one in its own tab.
    pub(crate) fn schematic_start_afresh(&mut self) {
        self.schematic_swap_scene(&mut SceneLevels::default());
    }

    /// Makes panel `id` current: its editor state moves into
    /// `self.schematic` / `self.graph_window` and the current panel's is
    /// parked. Host flags stay with the app: the F12 window's `open`, the
    /// Frame keys' `frame_target` and the Node View's `reveal` belong to
    /// the window or the frame, not to a panel.
    pub(crate) fn schematic_checkout(&mut self, id: InstanceId) {
        if id == self.schematics.current()
            || self.schematics.get(id).is_none()
            || self.schematics.drawing
        {
            return;
        }
        let open = self.schematic.open;
        let frame_target = self.schematic.frame_target;
        let reveal = self.graph_window.reveal;
        let out = (
            std::mem::take(&mut self.schematic),
            std::mem::take(&mut self.graph_window),
        );
        match self.schematics.exchange(id, out) {
            Some((rig, material)) => {
                self.schematic = rig;
                self.graph_window = material;
            }
            None => unreachable!("a panel that isn't current is parked"),
        }
        self.schematic.open = open;
        self.schematic.frame_target = frame_target;
        self.graph_window.reveal = reveal;
    }

    /// The panel `host` draws. The docked Schematic panel and F12's window
    /// are one Schematic's two places (only one shows at a time): the
    /// first time one of them draws, it takes over the other's panel.
    pub(crate) fn schematic_instance_for(&mut self, host: Host) -> InstanceId {
        let partner = match host {
            Host::Panel => Some(Host::Window(0)),
            Host::Window(0) => Some(Host::Panel),
            _ => None,
        };
        if self.schematics.with_host(host).is_none()
            && let Some(other) = partner
            && !self.schematic_host_shown(other)
            && self.schematic_host_at_rig(other)
            && let Some(id) = self.schematics.rehost(other, host)
        {
            return id;
        }
        self.schematics.for_host(host, Domain::Rig)
    }

    /// Whether `host`'s panel shows the rig: only then do the docked panel
    /// and F12's window share it. The docked panel at a material level
    /// (the Node View since #1953) keeps it.
    fn schematic_host_at_rig(&self, host: Host) -> bool {
        self.schematics
            .with_host(host)
            .and_then(|id| self.schematics.get(id))
            .is_some_and(|i| i.domain == Domain::Rig)
    }

    /// Whether `host` is on screen now.
    pub(crate) fn schematic_host_shown(&self, host: Host) -> bool {
        use crate::panel_registry::PanelKind;
        match host {
            Host::Panel => self.registry_panel_open(PanelKind::Schematic),
            Host::Window(0) => self.schematic.open,
            Host::Window(n) => self.schematics.windows.contains(&n),
        }
    }

    /// The panel a rig command acts on ("the Schematic" at the rig level:
    /// `operandi.rig.schematicFit`, Add to Schematic): the current panel
    /// when it shows the rig, else the rig panel used last, else F12's
    /// window's. It becomes current.
    pub(crate) fn schematic_route_rig(&mut self) {
        let shown = |h| self.schematic_host_shown(h);
        let id = self
            .schematics
            .pick(Domain::Rig, false, shown)
            .unwrap_or_else(|| self.schematic_instance_for(Host::Window(0)));
        self.schematic_checkout(id);
    }

    /// The panel a material entry point opens (Window ▸ Node View, its
    /// key, Show as Nodes, Show Graph): a shown panel already at a
    /// material level with Follow selection on, the current one first,
    /// else the last used; else the docked panel when it follows the
    /// selection (it was the Node View tab's job, #1953); else a new window, so a panel with Follow selection
    /// off keeps its level (acceptance criterion 5). It becomes current
    /// and is revealed after the frame's panels drew (`reveal`).
    pub(crate) fn schematic_route_material(&mut self) {
        let shown = |h| self.schematic_host_shown(h);
        let id = match self.schematics.pick(Domain::Material, true, shown) {
            Some(id) => id,
            None => {
                let tab = self.schematic_instance_for(Host::Panel);
                if self.schematics.get(tab).is_some_and(|i| i.follow) {
                    tab
                } else {
                    let n = self.schematics.new_window();
                    self.schematics
                        .add(Some(Host::Window(n)), Domain::Material, true)
                }
            }
        };
        self.schematic_checkout(id);
        let i = self.schematics.current_mut();
        i.domain = Domain::Material;
        if let Some(host) = i.host
            && !self.schematics.reveal.contains(&host)
        {
            self.schematics.reveal.push(host);
        }
    }

    /// The current panel follows the selection (Follow selection on).
    pub(crate) fn schematic_follows(&self) -> bool {
        self.schematics
            .get(self.schematics.current())
            .is_none_or(|i| i.follow)
    }
}
