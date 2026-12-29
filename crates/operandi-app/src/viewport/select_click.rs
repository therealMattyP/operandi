//! Selecting with clicks: a click, Shift/Ctrl click, fill press, double
//! clicks for connected polygons and edge loops, Mouse Regions, and the
//! selection status line.
use super::*;

impl Operandi {
    /// Mouse Regions Trigger Selections: a right-click on a point, edge or
    /// polygon switches to that element's mode and selects it. False (and
    /// nothing happens) when the preference is off or nothing is there.
    pub(crate) fn mouse_region_click(&mut self, p: Pos2, r: Rect) -> bool {
        if !self.selection_preferences.mouse_regions {
            return false;
        }
        let Some((item, hit)) = self.pick_closest(p, r) else {
            return false;
        };
        let mode = match hit {
            Component::Vertex(_) => Mode::Vertex,
            Component::Edge(..) => Mode::Edge,
            Component::Polygon(_) => Mode::Polygon,
            _ => return false,
        };
        self.as_one_step(|app| {
            if app.editor.scene.selection.mode != mode {
                app.run(Command::Mode(mode));
            }
            app.click_select(Click {
                hit: Some((item, hit)),
                how: ClickHow::Replace,
                over_skipped_mesh: false,
            });
        });
        true
    }

    /// A right-click that didn't drag: Shift fills between, a mouse region
    /// selects, anything else opens the selection menu.
    pub(super) fn still_right_click(&mut self, p: Pos2, r: Rect, mods: Modifiers) {
        if !self.fill_between_click(p, r, mods) && !self.mouse_region_click(p, r) {
            self.selection_context_requested = true;
        }
    }

    /// Shift + right-click without a drag, in Vertices, Edges and Polygons
    /// mode (#2822, SRB-01): adds the element under the pointer and
    /// everything between it and the last pick. Over empty space it does
    /// nothing, and no menu opens (SRB-06). False when the click isn't one
    /// of these: other keys, Items mode (SRB-07), or a tool that is on,
    /// where this click isn't measured.
    fn fill_between_click(&mut self, p: Pos2, r: Rect, mods: Modifiers) -> bool {
        let shift_only = mods.shift && !(mods.ctrl || mods.alt || mods.command || mods.mac_cmd);
        let mode = self.editor.scene.selection.mode;
        if !shift_only || mode.is_item_selection() || self.tool_on_in_3d() {
            return false;
        }
        // An Instancer's copy in front hides the element behind it.
        if self.pick_replica_copy(p, r).is_none()
            && let Some(&(item, hit)) = self.click_hits(p, r).first()
            && hit != Component::Item
            && self.run_ok(Command::SelectBetweenClick { item, hit })
        {
            self.selection_status();
        }
        true
    }

    /// Runs `work`, whose commands make one undo step: a single click that
    /// switches the mode and selects is taken back by a single Undo.
    pub(crate) fn as_one_step(&mut self, work: impl FnOnce(&mut Self)) {
        let gesture = crate::colour_field::next_gesture();
        let previous = self.editor.history.undo_fold.replace(gesture);
        work(self);
        self.editor.history.undo_fold = previous;
    }
    /// Polygon Selection Fill: Shift+Cmd click (Shift+Ctrl off macOS) on a
    /// polygon inside a selected perimeter (Jason decision 2026-11-01,
    /// SEL-Q-M3); on any other polygon, the row between it and the last pick
    /// (SEL-PHY-03). Returns the gesture when the press belongs to Fill; other
    /// presses, including plain Shift+click, fall through to ordinary picking.
    pub(crate) fn fill_press(
        &mut self,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
    ) -> Option<input::GestureKind> {
        // `command` is Cmd on macOS and Ctrl elsewhere (synthetic events may
        // carry only `mac_cmd`).
        if self.editor.scene.selection.mode != Mode::Polygon
            || !mods.shift
            || !(mods.command || mods.mac_cmd)
            || mods.alt
        {
            return None;
        }
        match self.pick_component(pos, r) {
            Some((item, Component::Polygon(face))) => {
                // The clicked mesh's polygons (any active mesh).
                let before = self.editor.scene.selection.faces_of(item).to_vec();
                if !before.contains(&face) {
                    self.run(Command::SelectionFill { item, face });
                }
                let after = self.editor.scene.selection.faces_of(item).len();
                if after > before.len() + 1 {
                    self.status = format!("Selection Fill: {after} polygons selected");
                } else if !before.is_empty() && !before.contains(&face) {
                    // SEL-PHY-03: outside a selected perimeter (Fill found
                    // nothing but the polygon itself), the click picks the
                    // polygon and selects the row between it and the last
                    // pick.
                    if after == before.len() {
                        self.click_select(Click {
                            hit: Some((item, Component::Polygon(face))),
                            how: ClickHow::Add,
                            over_skipped_mesh: false,
                        });
                    }
                    self.execute("Select Between");
                    self.status = format!(
                        "Select Between: {} polygons selected",
                        self.editor.scene.selection.faces.len()
                    );
                }
            }
            _ => {
                self.status =
                    "Selection Fill: Shift+Cmd click a polygon inside the selected perimeter".into()
            }
        }
        Some(input::GestureKind::Blocked)
    }
    /// A single click still replaces the selection immediately. Remember
    /// the previous polygon seeds in case that click starts a double-click.
    pub(crate) fn remember_polygon_click_seeds(&mut self) {
        let selection = &self.editor.scene.selection;
        self.polygon_click_seeds = (selection.mode == Mode::Polygon
            && selection.component_count() > 1)
            .then(|| crate::PolygonClickSeeds {
                selection: Box::new(selection.clone()),
                view: self.active_view,
                tab: self.scenes.active_tab().id,
                revision: self.editor.revision,
            });
    }

    pub(crate) fn finish_polygon_click(&mut self) {
        if let Some(seeds) = &mut self.polygon_click_seeds {
            seeds.revision = self.editor.revision;
        }
    }

    pub(crate) fn take_polygon_click_seeds(
        &mut self,
        item: u64,
        face: u32,
    ) -> Option<Box<operandi_core::Selection>> {
        let seeds = self.polygon_click_seeds.take()?;
        (seeds.view == self.active_view
            && seeds.tab == self.scenes.active_tab().id
            && seeds.revision == self.editor.revision
            && seeds.selection.faces_of(item).contains(&face)
            && self.editor.scene.selection.faces_of(item).contains(&face))
        .then_some(seeds.selection)
    }

    /// The second press selects the clicked piece or expands the polygon
    /// selection when the double-click lands on one of its seeds.
    pub(crate) fn polygon_connected_double_click(
        &mut self,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        now: f64,
        delay: f64,
    ) -> Option<input::GestureKind> {
        if self.editor.scene.selection.mode != Mode::Polygon {
            return None;
        }
        // Taken, not peeked: after a double-click, a third press starts over.
        let (first_time, first_pos, _) = self.last_component_press.take()?;
        if mods.ctrl
            || mods.alt
            || mods.command
            || mods.mac_cmd
            || now - first_time > delay
            || first_pos.distance(pos) > EDGE_DOUBLE_CLICK_DISTANCE
        {
            return None;
        }
        // Picked only on the second press, so an ordinary click on a big
        // mesh still costs one pick.
        let Some((item, Component::Polygon(face))) = self.pick_component(pos, r) else {
            return None;
        };
        // UIC-160: report the result of the same command the gesture dispatches.
        let command = match self.take_polygon_click_seeds(item, face) {
            Some(seeds) => Command::SelectPolygonIslands {
                seeds,
                uv_map: None,
            },
            None => Command::SelectConnectedPolygons {
                item,
                face,
                add: mods.shift,
            },
        };
        if self.run_ok(command) {
            let total = self.editor.scene.selection.component_count();
            self.status = format!("Select Connected: {total} selected Polygons");
        }
        Some(input::GestureKind::Blocked)
    }
    /// Edge mode: the second press of a double-click on an edge selects
    /// that edge's loop. With Shift, every selected edge expands into its
    /// loop. The first press was an ordinary click and picked its edge as its own
    /// undo step; the loop is one more "Select Loop" step. Returns the
    /// gesture when the press is that second press; any other press falls
    /// through to ordinary picking (and the caller remembers it as a
    /// possible first press).
    pub(crate) fn edge_loop_double_click(
        &mut self,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        now: f64,
        delay: f64,
    ) -> Option<input::GestureKind> {
        // Taken, not peeked: after a double-click, a third press starts over.
        let (first_time, first_pos, _) = self.last_component_press.take()?;
        if self.editor.scene.selection.mode != Mode::Edge
            || mods.ctrl
            || mods.alt
            || mods.command
            || mods.mac_cmd
            || now - first_time > delay
            || first_pos.distance(pos) > EDGE_DOUBLE_CLICK_DISTANCE
        {
            return None;
        }
        // Picked only on the second press, so an ordinary click on a big
        // mesh still costs one pick.
        let Some(&(item, Component::Edge(a, b))) = self.click_hits(pos, r).first() else {
            return None;
        };
        let selection = &self.editor.scene.selection;
        let before = selection.component_count();
        if mods.shift && before > 1 && selection.edges_of(item).contains(&(a.min(b), a.max(b))) {
            self.run(Command::Selection(SelectionOperation::Loop));
        } else {
            self.run(Command::SelectEdgeLoop {
                item,
                a,
                b,
                add: mods.shift,
            });
        }
        let after = self.editor.scene.selection.component_count();
        // With Shift the first press already added the clicked edge.
        let grew = if mods.shift {
            after > before
        } else {
            after > 1
        };
        self.status = if grew {
            format!("Select Loop: {after} selected Edge")
        } else {
            format!("Edge loop stops here; {after} selected Edge")
        };
        Some(input::GestureKind::Blocked)
    }
    pub(super) fn paint_selection(&mut self, g: &input::Navigation, pos: Pos2, r: Rect) {
        let mode = self.editor.scene.selection.mode;
        // A press on an item drags it to the Items list (#55).
        if mode == Mode::Item && self.select_press_hit {
            return;
        }
        // UIC-161: the editable remove chord was translated at press time.
        let remove = g.modifiers.ctrl;
        // The press already took everything here (`click_hits`). Until the
        // pointer moves there is no stroke to add a visible element for.
        if pos == g.last && self.click_reaches_through() {
            return;
        }
        let steps = g.last.distance(pos).ceil().clamp(1., 8192.) as usize;
        // Selecting doesn't change geometry. Project candidates once per move.
        let candidates = self.pick_candidates(g.last, pos, r);
        let through = self.wireframe_view() && !mode.is_item_selection() && pos != g.last;
        if through && mode == Mode::Vertex {
            // Every candidate is already within reach of the stroke.
            for (item, vertex, _, _) in candidates.points {
                self.paint_selection_hit(item, Component::Vertex(vertex), remove);
            }
            return;
        }
        let surface = self.pick_surface();
        let camera = self.camera.clone();
        let only = self.pick_only();
        // The press picked one element. Cover the start when it becomes a
        // through stroke so all layers at that sample get painted.
        let first = usize::from(!through || g.last != g.start);
        for step in first..=steps {
            let sample = g.last + (pos - g.last) * (step as f32 / steps as f32);
            if through {
                match mode {
                    Mode::Edge => {
                        // Only the closest at each spot, as a click (WFP-32).
                        for (item, edge) in self.hits_through_among(sample, &candidates) {
                            self.paint_selection_hit(item, edge, remove);
                        }
                    }
                    Mode::Polygon => surface.paint_through_polygons(
                        &camera,
                        sample,
                        r,
                        picking::limit(&only),
                        |item, face| {
                            self.paint_selection_hit(item, Component::Polygon(face), remove);
                        },
                    ),
                    _ => {}
                }
            } else {
                let hit = match mode {
                    Mode::Vertex | Mode::Edge => self.pick_among(sample, r, &surface, &candidates),
                    _ => self.pick_component_on(sample, r, &surface),
                };
                if let Some((item, hit)) = hit {
                    self.paint_selection_hit(item, hit, remove);
                }
            }
        }
    }

    fn paint_selection_hit(&mut self, item: u64, hit: Component, remove: bool) {
        // Most samples land on a component the stroke has already painted.
        if self.paint_changes(item, hit, remove) {
            self.click_select(Click {
                hit: Some((item, hit)),
                how: if remove {
                    ClickHow::Remove
                } else {
                    ClickHow::Add
                },
                over_skipped_mesh: false,
            });
            self.selection_status();
        }
    }

    /// Whether painting `hit` (adding it, or removing it with `remove`)
    /// would change the selection, counting its Symmetry counterpart.
    pub(super) fn paint_changes(&self, item: u64, hit: Component, remove: bool) -> bool {
        let scene = &self.editor.scene;
        let s = &scene.selection;
        // A component of any active mesh paints into that mesh's selection;
        // Shift/Ctrl item paints add and remove items.
        if hit != Component::Item
            && s.item != Some(item)
            && !scene.shown_active_meshes().contains(&item)
        {
            return true;
        }
        // UIC-161: paint uses the selection commands at the displayed stack level.
        if hit != Component::Item
            && s.item == Some(item)
            && let Some(level) = self.editor.stack_level(item)
        {
            let stack = s
                .on_stack
                .as_deref()
                .filter(|st| st.item == item && st.level == level);
            let selected = stack.is_some_and(|st| match hit {
                Component::Vertex(v) => st.vertices.contains(&v),
                Component::Edge(a, b) => st.edges.contains(&(a.min(b), a.max(b))),
                Component::Polygon(f) => st.faces.contains(&f),
                Component::Item => false,
            });
            return selected == remove;
        }
        let selected = |c: Component| match c {
            Component::Vertex(v) => s.vertices_of(item).contains(&v),
            Component::Edge(a, b) => s.edges_of(item).contains(&(a.min(b), a.max(b))),
            Component::Polygon(f) => s.faces_of(item).contains(&f),
            Component::Item => s.item == Some(item) || s.also.contains(&item),
        };
        let mirror = scene.symmetric_counterpart(item, hit, self.editor.symmetry_in(item));
        [Some(hit), mirror]
            .into_iter()
            .flatten()
            .any(|c| selected(c) == remove)
    }
    /// Picks at `p` and applies the click; true when it hit a component.
    /// A click on an Instancer copy selects the whole Instancer (a
    /// double-click picks the copy alone, copy_pick_click.rs).
    pub(crate) fn select_at(&mut self, p: Pos2, r: Rect, mods: Modifiers) -> bool {
        // A copy in front of the meshes wins the click; a glyph, drawn over
        // everything, still wins over the copy.
        let copy_hit = self
            .glyph_at(p, r)
            .is_none()
            .then(|| self.pick_replica_copy(p, r))
            .flatten();
        let how = ClickHow::from_keys(mods.shift, mods.ctrl);
        let picked = match copy_hit {
            Some((rep, _)) => vec![(rep, Component::Item)],
            None => self.click_hits(p, r),
        };
        let hit = picked
            .first()
            .copied()
            .or_else(|| {
                self.pick_reference_member(p, r)
                    .map(|id| (id, Component::Item))
            })
            // UIC-243: Backdrops go through the same click selection service.
            .or_else(|| self.pick_backdrop(p, r).map(|id| (id, Component::Item)));
        // Only a plain click on nothing needs to know what it missed.
        let over_skipped_mesh =
            hit.is_none() && how == ClickHow::Replace && self.on_other_mesh(p, r);
        if !self.click_select(Click {
            hit,
            how,
            over_skipped_mesh,
        }) {
            return hit.is_some();
        }
        // A Wireframe click acts on every point in reach (WFP-03, 40).
        let how_others = match how {
            ClickHow::Remove => ClickHow::Remove,
            ClickHow::Replace | ClickHow::Add => ClickHow::Add,
        };
        for &other in picked.iter().skip(1) {
            self.click_select(Click {
                hit: Some(other),
                how: how_others,
                over_skipped_mesh: false,
            });
        }
        if hit.is_some() {
            // SL-03: Shortest Path Mode adds the path to a Shift+clicked element.
            self.shortest_path_after_click(mods.shift, mods.ctrl);
        }
        self.selection_status();
        // #150: a plain click on a curve opens its Draw tool on it.
        if how == ClickHow::Replace && matches!(hit, Some((_, Component::Polygon(_)))) {
            self.open_curve_tool_on_selection();
        }
        hit.is_some()
    }
    /// Every viewport selection click ends here (AR-23): the hit becomes
    /// a selection change in `click_select::resolve`, so a later selection
    /// style changes one place. False when only the active mesh picks
    /// here (the status line says so).
    pub(crate) fn click_select(&mut self, click: Click) -> bool {
        match click_select::resolve(&self.editor.scene, click) {
            click_select::Outcome::Run(command) => self.run(*command),
            click_select::Outcome::Nothing => {}
            click_select::Outcome::OnlyActiveMeshPicks => {
                self.status =
                    "Only the active mesh picks here (Preferences > Selection: Pick Other \
                     Meshes in Component Modes)"
                        .into();
                return false;
            }
        }
        true
    }
    /// Whether `p` is over a mesh that limited picking (`pick_only`) skips.
    pub(super) fn on_other_mesh(&self, p: Pos2, r: Rect) -> bool {
        let only = self.pick_only();
        !only.is_empty()
            && self
                .pick_surface()
                .pick(&self.camera, p, r)
                .is_some_and(|(id, _, _)| !only.contains(&id))
    }
    /// "N selected <mode>" in the status line.
    pub(super) fn selection_status(&mut self) {
        let s = &self.editor.scene.selection;
        // Components count over every active mesh.
        self.status = format!(
            "{} selected {:?}",
            match s.mode {
                // Picks on a Mesh Stack's result (MSS-30) count too.
                Mode::Vertex | Mode::Edge | Mode::Polygon => {
                    s.component_count()
                        + self.editor.stack_selection().map_or(0, |st| match s.mode {
                            Mode::Vertex => st.vertices.len(),
                            Mode::Edge => st.edges.len(),
                            _ => st.faces.len(),
                        })
                }
                Mode::Item | Mode::Center | Mode::Pivot => usize::from(s.item.is_some()),
            },
            s.mode
        );
    }
}
