//! The Schematic panel's tabs (node graph plan 4.7, #1762; spec page 03,
//! NG-450, NG-451, NG-453): one tab per page or graph opened in this
//! panel, above the breadcrumb and the canvas.
//!
//! - Every tab has, in this order, a pin, its name and a close button.
//!   A tab goes away only by its close button (rig pages too); closing
//!   is view only. Tabs drag to reorder; + opens a page or a stack.
//! - A **pinned** tab keeps what it shows. An unpinned stack tab shows
//!   the stack of the mesh picked in the Items list: picking a mesh with
//!   a stack brings forward the tab already showing it, else the unpinned
//!   stack tab takes it, else a new unpinned tab opens. An unpinned stack
//!   tab whose mesh is no longer picked in the list goes away. Picking a
//!   node in a graph selects its item but changes no tab.
//! - Never two tabs on the same page or graph; at most one unpinned
//!   stack tab.
//!
//! A tool preset picked in the Tool Presets list shows the same way, in
//! the unpinned preset tab (plan 5.2, NG-295).
//!
//! Going into a group stays in the same tab (NG-153). Whatever shows a
//! level (a breadcrumb, `graph.openLevel`, a go-in mark) finds its tab
//! or adds one. Session state, per panel; nothing here is saved or undone.

use super::schematic_instances::Domain;
use super::schematic_path::{LevelAddress, MTLX, PRESET, STACK};
use crate::*;
use operandi_core::rigging::graph_groups;
use operandi_core::schematic_pages::{self, PageId};

/// The strip's height, as the panel groups' tab rows (UIC-155).
const STRIP_HEIGHT: f32 = 22.;
/// The pin and close buttons' size.
const BUTTON: f32 = 14.;
/// Space at a tab's ends and between its parts.
const PAD: f32 = 6.;

/// What a tab shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tab {
    /// A rig page.
    Rig(PageId),
    /// A rig page seen from inside one of its node groups, opened by the
    /// group's go-in mark (NG-81; Sylvain, 2026-12-21).
    Group(PageId, u64),
    /// A mesh item's Mesh Stack.
    Stack(u64),
    /// A material level, by its outermost address.
    Material(LevelAddress),
    /// A tool preset's graph, by id (NG-295).
    Preset(String),
}

impl Tab {
    /// Stack and preset tabs follow a list pick while unpinned (NG-451,
    /// NG-295); the others always open pinned.
    fn follows(&self) -> bool {
        matches!(self, Tab::Stack(_) | Tab::Preset(_))
    }
}

/// One tab: what it shows, and whether it is pinned.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub tab: Tab,
    pub pinned: bool,
}

/// A panel's tabs.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tabs {
    pub list: Vec<Entry>,
    pub active: usize,
    /// The last Items list pick this panel answered (`Instances::list_pick`).
    pub seen_pick: u64,
    /// The last Tool Presets list pick it answered (`preset_pick`).
    pub seen_preset: u64,
    /// Where each tab was drawn last frame.
    pub rects: Vec<Rect>,
    /// Whether the panel drew once (a new panel ignores older picks).
    started: bool,
    /// Every tab was closed while the panel showed this: it stays empty
    /// until something else is shown.
    emptied: Option<Tab>,
}

impl Tabs {
    pub(crate) fn active_tab(&self) -> Option<&Tab> {
        self.list.get(self.active).map(|e| &e.tab)
    }

    /// What each tab shows, in order.
    pub(crate) fn tabs(&self) -> Vec<Tab> {
        self.list.iter().map(|e| e.tab.clone()).collect()
    }

    fn position(&self, tab: &Tab) -> Option<usize> {
        self.list.iter().position(|e| e.tab == *tab)
    }

    /// The unpinned tab of `tab`'s kind (a stack or a preset tab).
    fn unpinned_like(&self, tab: &Tab) -> Option<usize> {
        let kind = std::mem::discriminant(tab);
        (self.list.iter()).position(|e| !e.pinned && std::mem::discriminant(&e.tab) == kind)
    }

    /// Makes the tab that shows `here` the active one, adding one when
    /// none does: a stack goes in the unpinned stack tab (or a new
    /// unpinned one), anything else in a new pinned tab.
    pub(crate) fn sync(&mut self, here: Tab) {
        if self.list.is_empty() && self.emptied.as_ref() == Some(&here) {
            return;
        }
        self.emptied = None;
        if self.active_tab() == Some(&here) {
            return;
        }
        if let Some(i) = self.position(&here) {
            self.active = i;
        } else if let Some(i) = self.unpinned_like(&here).filter(|_| here.follows()) {
            self.list[i].tab = here;
            self.active = i;
        } else {
            let pinned = !here.follows();
            self.list.push(Entry { tab: here, pinned });
            self.active = self.list.len() - 1;
        }
    }

    /// A go-in mark opened `tab`: its tab if one shows it, else a new
    /// pinned tab (NG-81: "open in a new tab").
    pub(crate) fn open_new(&mut self, tab: Tab) {
        if let Some(i) = self.position(&tab) {
            self.active = i;
            return;
        }
        self.emptied = None;
        self.list.push(Entry { tab, pinned: true });
        self.active = self.list.len() - 1;
    }

    /// The + button opened `tab`: its tab if one shows it; else the active tab takes
    /// it when unpinned and of the same kind; else a new pinned tab.
    pub(crate) fn open(&mut self, tab: Tab) {
        if let Some(i) = self.position(&tab) {
            self.active = i;
            return;
        }
        let kind = std::mem::discriminant(&tab);
        match self.list.get_mut(self.active) {
            Some(e) if !e.pinned && std::mem::discriminant(&e.tab) == kind => e.tab = tab,
            _ => {
                self.list.push(Entry { tab, pinned: true });
                self.active = self.list.len() - 1;
            }
        }
    }

    /// The pin of tab `i`; unpinning a stack tab pins any other unpinned
    /// stack tab (one at most).
    pub(crate) fn toggle_pin(&mut self, i: usize) {
        let Some(e) = self.list.get_mut(i) else {
            return;
        };
        e.pinned = !e.pinned;
        if e.pinned || !e.tab.follows() {
            return;
        }
        let kind = std::mem::discriminant(&e.tab);
        for (j, other) in self.list.iter_mut().enumerate() {
            if j != i && std::mem::discriminant(&other.tab) == kind {
                other.pinned = true;
            }
        }
    }

    /// Takes tab `i` away; returns the tab to show next when it was the
    /// active one and another is left.
    pub(crate) fn close(&mut self, i: usize) -> Option<Tab> {
        if i >= self.list.len() {
            return None;
        }
        let gone = self.list.remove(i).tab;
        let was_active = i == self.active;
        if i < self.active || self.active >= self.list.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.list.is_empty() {
            self.emptied = Some(gone);
            return None;
        }
        was_active.then(|| self.active_tab().cloned()).flatten()
    }

    /// Drag and drop: tab `from` goes to place `to` (counted before the
    /// move), the active tab staying active.
    pub(crate) fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.list.len() || to == from || to == from + 1 {
            return;
        }
        let active = self.active_tab().cloned();
        let entry = self.list.remove(from);
        let to = if to > from { to - 1 } else { to }.min(self.list.len());
        self.list.insert(to, entry);
        self.active = active.and_then(|a| self.position(&a)).unwrap_or(0);
    }

    /// A pick in the Items list: `item` when it is a mesh with a stack
    /// (`None` for anything else). Returns the tab to show, if any.
    pub(crate) fn list_pick(&mut self, item: Option<u64>) -> Option<Tab> {
        let active = self.active_tab().cloned();
        let stale = |e: &Entry| !e.pinned && matches!(e.tab, Tab::Stack(i) if Some(i) != item);
        let lost_active = self.list.get(self.active).is_some_and(stale);
        self.list.retain(|e| !stale(e));
        if let Some(item) = item {
            self.sync(Tab::Stack(item));
            return Some(Tab::Stack(item));
        }
        if self.list.is_empty() {
            self.emptied = active.filter(|_| lost_active);
            return None;
        }
        let fallback = self.active.min(self.list.len() - 1);
        self.active = active.and_then(|a| self.position(&a)).unwrap_or(fallback);
        lost_active.then(|| self.active_tab().cloned()).flatten()
    }

    /// The layer shown moved from graph `from` to graph `to`: the active tab
    /// goes with it, unless a tab already shows `to`.
    pub(crate) fn material_graph_changed(&mut self, from: u64, to: u64) {
        let [from, to] = [from, to].map(|g| Tab::Material(LevelAddress::of(MTLX, g)));
        if self.position(&to).is_some() {
            return;
        }
        if let Some(entry) = self.list.get_mut(self.active).filter(|e| e.tab == from) {
            entry.tab = to;
        }
    }

    /// Drops the tabs whose page or graph is gone.
    pub(crate) fn retain(&mut self, alive: impl Fn(&Tab) -> bool) {
        let active = self.active_tab().cloned();
        self.list.retain(|e| alive(&e.tab));
        self.active = active.and_then(|a| self.position(&a)).unwrap_or(0);
    }
}

/// What a click in the strip asks for.
enum Pick {
    Show(usize),
    Close(usize),
    Pin(usize),
    Move(usize, usize),
    Open(Tab),
    NewPage,
}

impl Operandi {
    /// What the current panel shows, as a tab.
    pub(crate) fn schematic_tab_here(&self) -> Tab {
        let domain = self
            .schematics
            .get(self.schematics.current())
            .map_or(Domain::Rig, |i| i.domain);
        if let (Domain::Preset, Some(id)) = (domain, &self.schematic.preset.id) {
            return Tab::Preset(id.clone());
        }
        match (domain, self.schematic.stack.item) {
            (Domain::Stack, Some(item)) => Tab::Stack(item),
            (Domain::Material, _) => {
                let path = self.schematic_path();
                let outer = path.0.get(1).or(path.here());
                Tab::Material(outer.map_or_else(LevelAddress::rig, |c| c.address.clone()))
            }
            _ => match self.schematic.inside {
                Some(group) => Tab::Group(self.schematic_rig_page(), group),
                None => Tab::Rig(self.schematic_rig_page()),
            },
        }
    }

    /// The rig page shown: the one picked, else the first.
    fn schematic_rig_page(&self) -> PageId {
        let pages = schematic_pages::pages(&self.editor.scene);
        self.schematic
            .page
            .filter(|p| pages.iter().any(|(q, _)| q == p))
            .or(pages.first().map(|p| p.0))
            .unwrap_or(PageId::All)
    }

    fn schematic_stacks(&self) -> Vec<u64> {
        (self.editor.scene.items.iter())
            .filter(|i| i.mesh_stack.as_ref().is_some_and(|s| !s.ops.is_empty()))
            .map(|i| i.id)
            .collect()
    }

    /// Before the panel draws: gone pages and stacks lose their tabs, an
    /// Items list pick moves the unpinned stack tab (NG-451), and the tab
    /// for what the panel shows becomes the active one.
    pub(crate) fn schematic_tabs_frame(&mut self) {
        self.material_follow_layer();
        self.material_follow_group();
        let (serial, picked) = self.schematics.list_pick;
        let pages = schematic_pages::pages(&self.editor.scene);
        let stacks = self.schematic_stacks();
        let materials: Vec<LevelAddress> = (self.schematics.current_mut().tabs.tabs().into_iter())
            .filter_map(|tab| match tab {
                Tab::Material(level) => Some(level),
                _ => None,
            })
            .filter(|level| self.schematic_material_shown(level))
            .collect();
        let scene = &self.editor.scene;
        let tabs = &mut self.schematics.current_mut().tabs;
        tabs.retain(|t| match t {
            // With no page yet the rig shows everything (SC-74).
            Tab::Rig(p) => {
                pages.iter().any(|(q, _)| q == p) || (pages.is_empty() && *p == PageId::All)
            }
            Tab::Group(p, g) => {
                pages.iter().any(|(q, _)| q == p) && graph_groups::group(scene, *g).is_some()
            }
            Tab::Stack(i) => stacks.contains(i),
            Tab::Material(level) => materials.contains(level),
            Tab::Preset(id) => operandi_core::tool_preset_user::source(id).is_some(),
        });
        let (preset_serial, preset) = self.schematics.preset_pick.clone();
        let tabs = &mut self.schematics.current_mut().tabs;
        let mut show = None;
        if !tabs.started {
            tabs.started = true;
            tabs.seen_pick = serial;
            tabs.seen_preset = preset_serial;
        } else if tabs.seen_pick != serial {
            tabs.seen_pick = serial;
            show = tabs.list_pick(picked.filter(|i| stacks.contains(i)));
        } else if tabs.seen_preset != preset_serial {
            // NG-295: the unpinned preset tab takes the preset picked.
            tabs.seen_preset = preset_serial;
            if let Some(id) = preset {
                tabs.sync(Tab::Preset(id.clone()));
                show = Some(Tab::Preset(id));
            }
        }
        if let Some(tab) = show {
            self.schematic_show_tab(&tab);
        }
        // A stack shown that's gone: back to the tab left in front.
        if let Tab::Stack(i) = self.schematic_tab_here()
            && !stacks.contains(&i)
        {
            let front = self.schematics.current_mut().tabs.active_tab().cloned();
            let tab = front.unwrap_or_else(|| Tab::Rig(self.schematic_rig_page()));
            self.schematic_show_tab(&tab);
        }
        // A material shown that's gone: likewise.
        if let Tab::Material(level) = self.schematic_tab_here()
            && !self.schematic_material_shown(&level)
        {
            let front = self.schematics.current_mut().tabs.active_tab().cloned();
            let tab = front.unwrap_or_else(|| Tab::Rig(self.schematic_rig_page()));
            self.schematic_show_tab(&tab);
        }
        // A preset shown that's gone (deleted, or undone away): likewise.
        if let Tab::Preset(id) = self.schematic_tab_here()
            && operandi_core::tool_preset_user::source(&id).is_none()
        {
            let front = self.schematics.current_mut().tabs.active_tab().cloned();
            let tab = front.unwrap_or_else(|| Tab::Rig(self.schematic_rig_page()));
            self.schematic_show_tab(&tab);
        }
        let here = self.schematic_tab_here();
        self.schematics.current_mut().tabs.sync(here);
    }

    /// Whether a tab may show `level`: a material of this scene, or the
    /// empty material level (no material picked yet).
    fn schematic_material_shown(&self, level: &LevelAddress) -> bool {
        *level == LevelAddress::rig() || self.schematic_material_name(level).is_some()
    }

    /// A tab's name (NG-450): the rig page's, the mesh's stack, the
    /// material's.
    pub(crate) fn schematic_tab_label(&self, tab: &Tab) -> String {
        match tab {
            Tab::Rig(p) => schematic_pages::pages(&self.editor.scene)
                .into_iter()
                .find(|(q, _)| q == p)
                .map_or_else(|| "Workspace".into(), |(_, n)| n),
            Tab::Group(p, g) => {
                let page = self.schematic_tab_label(&Tab::Rig(*p));
                let group = graph_groups::group(&self.editor.scene, *g)
                    .map_or_else(|| format!("group {g}"), |g| g.name.clone());
                format!("{page} › {group}")
            }
            Tab::Stack(i) => {
                let name = self.editor.scene.item(*i).map(|i| i.name.clone());
                format!("{} Stack", name.unwrap_or_else(|| format!("item {i}")))
            }
            Tab::Preset(id) => operandi_core::tool_preset_user::source(id)
                .and_then(|t| t.get("label").and_then(|v| v.as_str()).map(str::to_owned))
                .unwrap_or_else(|| id.clone()),
            Tab::Material(level) => self
                .schematic_material_name(level)
                .unwrap_or_else(|| "Material".into()),
        }
    }

    /// The strip of tabs, in the panel groups' tab style (UIC-155): pin,
    /// name and close on each, dragged to reorder, + at the end (NG-450).
    pub(crate) fn schematic_tab_strip(&mut self, ui: &mut Ui) {
        let tabs = self.schematics.current_mut().tabs.clone();
        let (strip, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), STRIP_HEIGHT), Sense::hover());
        let painter = ui.painter_at(strip);
        painter.rect_filled(strip, 0., theme::workspace::tab_strip());
        let mut pick = None;
        let mut rects = Vec::new();
        let mut bodies = Vec::new();
        let mut x = strip.left();
        for (i, entry) in tabs.list.iter().enumerate() {
            let label = self.schematic_tab_label(&entry.tab);
            let (tab, asked, body) = self.schematic_tab(
                ui,
                &painter,
                (i, entry),
                label,
                (x, strip.top()),
                i == tabs.active,
            );
            rects.push(tab);
            bodies.push(body);
            x = tab.right() + 1.;
            if let Some(p) = asked {
                pick = Some(p);
            }
        }
        // A tab dragged and let go moves; while dragged, a line marks where.
        let pointer = ui.input(|i| i.pointer.latest_pos());
        for (from, body) in bodies.iter().enumerate() {
            let Some(p) = pointer.filter(|_| body.dragged() || body.drag_stopped()) else {
                continue;
            };
            let to = drop_place(&rects, p.x);
            if body.drag_stopped() {
                pick = Some(Pick::Move(from, to));
            } else {
                let at = rects.get(to).map_or(x, |r| r.left()) - 1.;
                let line = Stroke::new(2_f32, theme::chrome::active());
                painter.vline(at, strip.y_range(), line);
            }
        }
        self.schematics.current_mut().tabs.rects = rects;
        let plus = Rect::from_min_size(pos2(x + 2., strip.top()), Vec2::splat(STRIP_HEIGHT));
        let button = ui
            .put(plus, Button::new("+").frame(false))
            .on_hover_text("Open a rig page or a Mesh Stack in a tab");
        egui::Popup::menu(&button).show(|ui| {
            if let Some(p) = self.schematic_tab_menu(ui) {
                pick = Some(p);
                ui.close();
            }
        });
        if let Some(p) = pick {
            self.schematic_tab_pick(p);
        }
    }

    /// One tab of the strip at `at`: its rect, and what a click on it
    /// asks for.
    fn schematic_tab(
        &self,
        ui: &mut Ui,
        painter: &egui::Painter,
        (i, entry): (usize, &Entry),
        label: String,
        at: (f32, f32),
        active: bool,
    ) -> (Rect, Option<Pick>, Response) {
        let palette_text = theme::workspace::tab_text();
        let colour = if active {
            theme::orange()
        } else {
            palette_text
        };
        let galley = painter.layout_no_wrap(label, crate::typography::standard_font(), colour);
        let width = PAD * 4. + BUTTON * 2. + galley.size().x;
        let tab = Rect::from_min_size(pos2(at.0, at.1), vec2(width, STRIP_HEIGHT));
        let body = ui.interact(
            tab,
            self.schematic_salt("tab").with(i),
            Sense::click_and_drag(),
        );
        let button_at =
            |x: f32| Rect::from_center_size(pos2(x, tab.center().y), Vec2::splat(BUTTON));
        let pin_rect = button_at(tab.left() + PAD + BUTTON / 2.);
        let close_rect = button_at(tab.right() - PAD - BUTTON / 2.);
        let pin = ui
            .interact(
                pin_rect,
                self.schematic_salt("tab pin").with(i),
                Sense::click(),
            )
            .on_hover_text(pin_hint(entry));
        let close = ui
            .interact(
                close_rect,
                self.schematic_salt("tab close").with(i),
                Sense::click(),
            )
            .on_hover_text("Close this tab (what it shows is kept)");
        let top = CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        };
        let fill = if active {
            theme::workspace::tab()
        } else {
            theme::workspace::tab_strip()
        };
        painter.rect_filled(tab, top, fill);
        if active {
            let line = Rect::from_min_max(tab.min, pos2(tab.right(), tab.top() + 2.));
            painter.rect_filled(line, top, theme::chrome::active());
        }
        let ink = |r: &Response| {
            if r.hovered() {
                theme::text()
            } else {
                palette_text
            }
        };
        let pin_ink = if entry.pinned {
            theme::orange()
        } else {
            ink(&pin)
        };
        paint_pin(painter, pin_rect, entry.pinned, pin_ink);
        paint_close(painter, close_rect, ink(&close));
        let text_at = pos2(
            pin_rect.right() + PAD,
            tab.center().y - galley.size().y / 2.,
        );
        painter.galley(text_at, galley, colour);
        let pick = if pin.clicked() {
            Some(Pick::Pin(i))
        } else if close.clicked() {
            Some(Pick::Close(i))
        } else if body.clicked() {
            Some(Pick::Show(i))
        } else {
            None
        };
        (tab, pick, body)
    }

    /// The + button's entries: the rig pages, New Page…, every Mesh Stack.
    fn schematic_tab_menu(&self, ui: &mut Ui) -> Option<Pick> {
        let mut pick = None;
        ui.label(egui::RichText::new("Rig").weak());
        let mut pages = schematic_pages::pages(&self.editor.scene);
        if pages.is_empty() {
            pages.push((PageId::All, "Workspace".into()));
        }
        for (id, name) in pages {
            if ui.button(name).clicked() {
                pick = Some(Pick::Open(Tab::Rig(id)));
            }
        }
        if ui
            .button("New Page…")
            .on_hover_text("Add an empty rig page, asking for its name\noperandi.rig.workspaceAdd")
            .clicked()
        {
            pick = Some(Pick::NewPage);
        }
        let stacks = operandi_core::stack_level::levels(&self.editor);
        if !stacks.is_empty() {
            ui.separator();
            ui.label(egui::RichText::new("Mesh Stacks").weak());
        }
        for (id, name) in stacks {
            if ui
                .button(format!("{name} Stack"))
                .on_hover_text(format!("operandi.graph.openLevel level:stack:{id}"))
                .clicked()
            {
                pick = Some(Pick::Open(Tab::Stack(id)));
            }
        }
        pick
    }

    fn schematic_tab_pick(&mut self, pick: Pick) {
        let tabs = &mut self.schematics.current_mut().tabs;
        let show = match pick {
            Pick::Show(i) => {
                tabs.active = i;
                tabs.active_tab().cloned()
            }
            Pick::Close(i) => tabs.close(i),
            Pick::Pin(i) => {
                tabs.toggle_pin(i);
                None
            }
            Pick::Move(from, to) => {
                tabs.move_tab(from, to);
                None
            }
            Pick::Open(tab) => {
                tabs.open(tab);
                tabs.active_tab().cloned()
            }
            Pick::NewPage => {
                self.schematic.ask_new_page();
                self.schematics.current_mut().domain = Domain::Rig;
                None
            }
        };
        if let Some(tab) = show {
            self.schematic_show_tab(&tab);
        }
    }

    /// Shows what `tab` holds in the current panel.
    pub(crate) fn schematic_show_tab(&mut self, tab: &Tab) {
        let result = match tab {
            Tab::Rig(page) => {
                let r = self.schematic_open_level(&LevelAddress::rig(), None);
                self.schematic.page = Some(*page);
                r
            }
            Tab::Group(page, group) => {
                let r = self.schematic_open_level(&LevelAddress::rig(), None);
                self.schematic.page = Some(*page);
                self.schematic_go_to_group(Some(*group));
                r
            }
            Tab::Stack(item) => self.schematic_open_level(&LevelAddress::of(STACK, *item), None),
            Tab::Material(level) => self.schematic_open_level(level, None),
            Tab::Preset(id) => self.schematic_open_level(&LevelAddress::named(PRESET, id), None),
        };
        if let Err(e) = result {
            self.status = e;
        }
    }

    /// Every tab was closed: what to do next (NG-450).
    pub(crate) fn schematic_tabs_empty_hint(&mut self, ui: &mut Ui) {
        ui.add_space(12.);
        ui.vertical_centered(|ui| {
            ui.weak("No tab open. + opens a rig page or a Mesh Stack; picking a mesh with a Mesh Stack in the Items list opens its stack.");
        });
    }
}

/// Where a tab let go at `x` goes: before the first tab whose middle is
/// right of `x`, else at the end.
fn drop_place(rects: &[Rect], x: f32) -> usize {
    (rects.iter())
        .position(|r| x < r.center().x)
        .unwrap_or(rects.len())
}

fn pin_hint(entry: &Entry) -> &'static str {
    match (entry.pinned, &entry.tab) {
        (true, _) => "Pinned: this tab keeps what it shows until you close it. Click to unpin.",
        (false, Tab::Stack(_)) => {
            "Not pinned: this tab shows the stack of the mesh picked in the Items list, and goes away when another item is picked. Click to pin."
        }
        (false, _) => "Not pinned: + may replace what it shows. Click to pin.",
    }
}

/// A push pin, upright and filled when pinned, tilted and hollow when
/// not. Placeholder drawing until the icon studio has a pin icon.
fn paint_pin(painter: &egui::Painter, rect: Rect, pinned: bool, colour: Color32) {
    const TILT_DEGREES: f32 = 40.;
    let scale = rect.width() / 20.;
    let angle = if pinned {
        0.
    } else {
        TILT_DEGREES.to_radians()
    };
    let (sin, cos) = angle.sin_cos();
    let at = |x: f32, y: f32| {
        let (dx, dy) = (x - 10., y - 10.);
        rect.center() + vec2(dx * cos - dy * sin, dx * sin + dy * cos) * scale
    };
    let stroke = Stroke::new(1.5_f32, colour);
    let head = vec![
        at(8., 3.),
        at(12., 3.),
        at(12., 8.),
        at(15., 11.5),
        at(5., 11.5),
        at(8., 8.),
    ];
    let fill = if pinned { colour } else { Color32::TRANSPARENT };
    painter.add(egui::Shape::convex_polygon(head, fill, stroke));
    painter.line_segment([at(6.5, 3.), at(13.5, 3.)], stroke);
    painter.line_segment([at(10., 11.5), at(10., 17.5)], stroke);
}

/// A close cross. Placeholder drawing until the icon studio has one.
fn paint_close(painter: &egui::Painter, rect: Rect, colour: Color32) {
    let r = rect.shrink(rect.width() * 0.25);
    let stroke = Stroke::new(1.5_f32, colour);
    painter.line_segment([r.left_top(), r.right_bottom()], stroke);
    painter.line_segment([r.right_top(), r.left_bottom()], stroke);
}
