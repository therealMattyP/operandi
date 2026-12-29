//! The Action Center menu, its toolbar label and its commands, all read
//! from core's one table of modes (`action_center_modes.rs`; AC-RULES v6,
//! section 3). A pick is a named mode (both parts), or one entry of the
//! Center or Axis list (that part only). The toolbar menu, the pies, the
//! `action center` command and the workbench presets all make a [`Pick`]
//! and run it through [`Operandi::choose_pick`], so they can't disagree.
use crate::unavailable::Gate;
use crate::*;
use operandi_core::{ActionCenterMenuRow as MenuRow, AxisRule, CentreRule, NamedMode, ViewAnswers};

/// The Action Center button's text with (none) in force.
pub(crate) const AC_BUTTON_OFF: &str = "Action Center";

/// The button's one word for a centre: its list name, but "Border" for
/// Selection Border (so Selection Center Auto Axis reads "Selection", and
/// every Item mode reads "Pivot", its centre).
pub(crate) fn centre_word(rule: CentreRule) -> &'static str {
    match rule {
        CentreRule::Border => "Border",
        rule => rule.name(),
    }
}

/// Every text the Action Center button can show, for its fixed width
/// (UIC-330).
pub(crate) fn action_center_words() -> Vec<&'static str> {
    let mut words: Vec<_> = CentreRule::LIST.into_iter().map(centre_word).collect();
    words.extend([AC_BUTTON_OFF, "Part"]);
    words
}

/// One choice of Action Center.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pick {
    /// A named mode: sets the centre and the axis.
    Mode(&'static NamedMode),
    /// An entry of the Center list: the axis is kept.
    Centre(CentreRule),
    /// An entry of the Axis list: the centre is kept.
    Axis(AxisRule),
}

impl Pick {
    /// The pick a command phrase names (what follows `action center `): a
    /// mode ("selection border"), or `center <rule>` / `axis <rule>`.
    pub(crate) fn named(phrase: &str) -> Option<Self> {
        let phrase = phrase.trim();
        if let Some(rule) = phrase.strip_prefix("center ") {
            return CentreRule::named(rule).map(Self::Centre);
        }
        if let Some(rule) = phrase.strip_prefix("axis ") {
            return AxisRule::named(rule)
                .filter(|a| *a != AxisRule::None)
                .map(Self::Axis);
        }
        NamedMode::named(phrase).map(Self::Mode)
    }
    /// The phrase that names this pick in a command, a pie or a preset.
    pub(crate) fn phrase(self) -> String {
        match self {
            Self::Mode(mode) => mode.phrase(),
            Self::Centre(rule) => format!("center {}", rule.key().replace('_', " ")),
            Self::Axis(rule) => format!("axis {}", rule.key().replace('_', " ")),
        }
    }
    /// The menu text.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Mode(mode) => mode.name,
            Self::Centre(rule) => rule.name(),
            Self::Axis(rule) => rule.name(),
        }
    }
    /// The tooltip (UIC-04).
    fn tip(self) -> &'static str {
        match self {
            Self::Mode(mode) => mode.tip,
            Self::Centre(rule) => match rule {
                CentreRule::Auto => {
                    "Center only: the middle of the box round what the tool moves. Press in the view to move it"
                }
                CentreRule::Selection => "Center only: the middle of the selection",
                CentreRule::Border => {
                    "Center only: the middle of the edges where the selected polygons meet the rest of the mesh"
                }
                CentreRule::Element => {
                    "Center only: the polygon, edge or point you press with a transform tool on"
                }
                CentreRule::Screen => {
                    "Center only: where you press in the view with a transform tool on"
                }
                CentreRule::Origin => {
                    "Center only: the world origin, or the fixed work plane's center"
                }
                CentreRule::Parent => "Center only: the parent item's pivot",
                CentreRule::Local => "Center only: each connected piece about its own middle",
                CentreRule::Pivot => "Center only: the item's own pivot",
            },
            Self::Axis(rule) => match rule {
                AxisRule::None | AxisRule::Auto => "Axes only: the World axes",
                AxisRule::Selection => {
                    "Axes only: follow the selection's shape (X along its longest direction, Z through its thinnest)"
                }
                AxisRule::Element => {
                    "Axes only: from the normal of the polygon, edge or point you press with a transform tool on"
                }
                AxisRule::Screen => "Axes only: face the view as it is now",
                AxisRule::Origin => "Axes only: the World axes, or the fixed work plane's",
                AxisRule::Parent => "Axes only: the parent item's axes",
                AxisRule::Local => "Axes only: each connected piece's own axes",
                AxisRule::Pivot => "Axes only: the item's own axes",
            },
        }
    }
}

/// The command lines that put `context` back in force (a workbench pipe
/// preset): a named mode's one line, a mixed pair's two (its centre, then
/// its axis). None for (none), which a preset leaves as it finds it, and
/// for what no phrase names (a Part box side, a Work Plane frame).
pub(crate) fn lines(context: &ActionContext) -> Vec<String> {
    let part = ActionContext {
        center: CenterMode::Part(Default::default()),
        axis: AxisOrientation::World,
    };
    if *context == ActionContext::default() {
        return Vec::new();
    }
    if *context == part {
        return vec!["action center part".to_owned()];
    }
    if let Some(mode) = context.named_mode() {
        return vec![format!("action center {}", mode.phrase())];
    }
    match (context.centre_rule(), context.axis_rule()) {
        (Some(centre), Some(axis)) => [Pick::Centre(centre), Pick::Axis(axis)]
            .map(|p| format!("action center {}", p.phrase()))
            .to_vec(),
        _ => Vec::new(),
    }
}

/// The reason no Action Center can be chosen while a number field holds
/// something invalid.
const FIELD_ERRORS: &str = "Correct or revert invalid numeric fields before changing Action Center";

impl Operandi {
    /// What Screen takes from this view when it is chosen: Automatic's
    /// centre as it is now (the sheet's "before any press: as C-AUTO";
    /// in Items mode the primary item's pivot, ACR-Q34) and the view's
    /// axes, X to the right, Y up, Z toward the viewer.
    pub(crate) fn view_answers(&self) -> ViewAnswers {
        let scene = &self.editor.scene;
        let item_pivot = (scene.selection.mode == Mode::Item)
            .then(|| scene.active().and_then(|i| scene.item_pivot(i.id).ok()))
            .flatten();
        let centre = item_pivot
            .or_else(|| {
                scene
                    .active()
                    .zip(operandi_core::transform_vertices(scene).ok())
                    .and_then(|(item, moved)| {
                        let world = scene.world_matrix(item.id).ok()?;
                        let c = operandi_core::box_centre(
                            moved
                                .iter()
                                .map(|&v| world.transform_point3(item.mesh.vertices[v as usize])),
                        );
                        c.is_finite().then_some(c)
                    })
            })
            .unwrap_or(self.camera.target);
        let screen = self.screen_context(centre);
        match (screen.center, screen.axis) {
            (CenterMode::Screen(screen_centre), AxisOrientation::Screen(screen_axes)) => {
                ViewAnswers {
                    screen_centre,
                    screen_axes,
                }
            }
            _ => ViewAnswers::default(),
        }
    }

    /// The Action Center `pick` puts in force from the current one.
    pub(crate) fn picked_context(&self, pick: Pick) -> ActionContext {
        let current = self.editor.action_context;
        let view = self.view_answers();
        match pick {
            Pick::Mode(mode) => mode.context(current, &view),
            Pick::Centre(rule) => current.with_centre(rule, &view),
            Pick::Axis(rule) => current.with_axis(rule, &view),
        }
    }

    /// Whether `pick` is in force (its tick), and why it can't be chosen
    /// now, if it can't.
    pub(crate) fn pick_state(&self, pick: Pick) -> (bool, Option<String>) {
        let current = self.editor.action_context;
        let ticked = match pick {
            Pick::Mode(mode) => current.is(mode),
            Pick::Centre(rule) => current.centre_rule() == Some(rule),
            Pick::Axis(rule) => current.axis_rule() == Some(rule),
        };
        let why = if self.field_errors.is_empty() {
            self.editor
                .validate_action_context(self.picked_context(pick))
                .err()
                .map(|e| e.to_string())
        } else {
            Some(FIELD_ERRORS.to_owned())
        };
        (ticked, why)
    }

    /// Choose `pick`: the menu, a pie, a command and a preset all come
    /// here. A Snaps and Precision preset still waiting for its centre
    /// click stops waiting: the choice is the centre now.
    pub(crate) fn choose_pick(&mut self, pick: Pick) {
        self.preset_center_click = false;
        if !self.field_errors.is_empty() {
            self.status = FIELD_ERRORS.into();
            return;
        }
        let context = self.picked_context(pick);
        // Element chosen again keeps its pick (nothing to run).
        let again = context == self.editor.action_context
            && matches!(pick, Pick::Mode(m) if m.centre == CentreRule::Element);
        if !again && !self.run_ok(Command::ActionContext(context)) {
            return;
        }
        // Presses pick or place from now on: say so.
        let element = match pick {
            Pick::Mode(mode) => mode.centre == CentreRule::Element,
            Pick::Centre(rule) => rule == CentreRule::Element,
            Pick::Axis(rule) => rule == AxisRule::Element,
        };
        let screen = match pick {
            Pick::Mode(mode) => mode.centre == CentreRule::Screen,
            Pick::Centre(rule) => rule == CentreRule::Screen,
            Pick::Axis(_) => false,
        };
        if element {
            self.status = "Element: with Move, Rotate or Scale on, press a polygon, edge or point to center on it".into();
        } else if screen {
            self.status =
                "Screen: with Move, Rotate or Scale on, press in the view to place the center"
                    .into();
        }
    }

    /// The line a key runs: an Action Center key names a mode, and when
    /// that mode is already in force the key sets (none) instead, as in
    /// Modo, where pressing the key of the mode in force turns the Action
    /// Center off and another mode's key switches to it (#1814, checked in
    /// Modo 17.1 with the factory keymap). Only keys do this: the menu,
    /// the pies and typed lines pick the mode again, as before.
    pub(crate) fn action_center_key_line(&self, line: &str) -> String {
        let lowered = line.trim().to_lowercase();
        let in_force = lowered
            .strip_prefix("action center ")
            .and_then(NamedMode::named)
            .is_some_and(|m| m.key != "none" && self.editor.action_context.is(m));
        if in_force {
            "action center none".into()
        } else {
            line.into()
        }
    }

    /// Esc over a view with an Action Center in force and no tool on (no
    /// tool session, Pen draft, draw tool, utility or brush) sets it to
    /// (none), as in Modo (#1814, Jason checked it in Modo 2026-12-20): the
    /// first Esc clears the Action Center and keeps the selection, the
    /// second clears the selection. A tool on is dropped first (SC-080), so
    /// the order is tool, Action Center, selection.
    pub(crate) fn escape_clears_action_center(&self) -> bool {
        self.editor.action_context != ActionContext::default()
            && !self.editor.session.has_active_task()
            && self
                .editor
                .session
                .pen_draft
                .as_ref()
                .is_none_or(|d| d.points().is_empty())
            && self.draw.is_none()
            && self.utility.is_none()
            && self.sculpt.brush.is_none()
    }

    /// Set the Action Center to (none) through the menu's own (none) entry.
    pub(crate) fn clear_action_center(&mut self) {
        if let Some(none) = Pick::named("none") {
            self.choose_pick(none);
        }
        if self.editor.action_context == ActionContext::default() {
            self.status = "Action Center: (none)".into();
        }
    }

    /// The toolbar button's text: one word for the centre in use (Jason,
    /// 2026-12-20, replacing N31's "Action Center: Pivot · Parent Axis").
    /// Plain "Action Center" for (none). The menu keeps the full names.
    pub(crate) fn action_center_label(&self) -> &'static str {
        let context = self.editor.action_context;
        if context == ActionContext::default() {
            return AC_BUTTON_OFF;
        }
        match context.centre_rule() {
            Some(rule) => centre_word(rule),
            // Part, which the rule sheet doesn't have.
            None => context.center.label(),
        }
    }

    /// One entry of the menu: ticked when in force (UIC-01), greyed with
    /// its reason when it can't be chosen.
    fn pick_entry(&mut self, ui: &mut Ui, pick: Pick) {
        let (ticked, why) = self.pick_state(pick);
        // #144: a mode with its own key (Alt+A, Alt+S, Alt+W) shows it at
        // the entry's right end (UIC-22).
        let key = match pick {
            Pick::Mode(mode) => self.menu_shortcut(&format!("Action Center {}", mode.name)),
            _ => String::new(),
        };
        let response = ui
            .gated(
                why.as_deref(),
                Button::selectable(ticked, pick.text()).shortcut_text(key.trim_start()),
            )
            .on_hover_text(pick.tip());
        if response.clicked() {
            self.choose_pick(pick);
            ui.close();
        }
    }

    /// The Action Center menu (the toolbar button's): core's menu rows,
    /// top to bottom. Part, which the rule sheet doesn't have, sits at the
    /// foot of the Center list: it changes the centre only.
    pub(crate) fn action_center_menu(&mut self, ui: &mut Ui) {
        self.menu_owned_input = true;
        let current = self.editor.action_context;
        ui.label(format!(
            "Center: {} · Axis: {}",
            current.centre_name(),
            current.axis_name()
        ));
        if self.editor.session.live.is_some()
            && self.editor.validate_action_context(current).is_err()
        {
            ui.weak("Drop or Cancel the current tool to change its center or axes.");
        }
        for row in operandi_core::action_center_menu() {
            match row {
                MenuRow::Mode(mode) => self.pick_entry(ui, Pick::Mode(mode)),
                MenuRow::Separator => {
                    ui.separator();
                }
                MenuRow::Centres => {
                    ui.menu_button("Center", |ui| {
                        for rule in CentreRule::LIST {
                            self.pick_entry(ui, Pick::Centre(rule));
                        }
                        ui.separator();
                        let current = self.editor.action_context;
                        self.part_center_menu(ui, current);
                    });
                }
                MenuRow::Axes => {
                    ui.menu_button("Axis", |ui| {
                        for rule in AxisRule::LIST {
                            self.pick_entry(ui, Pick::Axis(rule));
                        }
                    });
                }
            }
        }
        ui.weak("Center and axis changes update the active tool.");
    }

    /// The menu as text, one line per row, for its order test: `✓` on the
    /// entries in force, the lists' entries indented under them.
    #[cfg(test)]
    pub(crate) fn action_center_menu_text(&self) -> Vec<String> {
        let line = |pick: Pick, indent: &str| {
            let (ticked, _) = self.pick_state(pick);
            format!("{indent}{}{}", if ticked { "✓ " } else { "" }, pick.text())
        };
        let mut out = Vec::new();
        for row in operandi_core::action_center_menu() {
            match row {
                MenuRow::Mode(mode) => out.push(line(Pick::Mode(mode), "")),
                MenuRow::Separator => out.push("―".to_owned()),
                MenuRow::Centres => {
                    out.push("Center ▸".to_owned());
                    out.extend(CentreRule::LIST.map(|r| line(Pick::Centre(r), "  ")));
                    out.push("  ―".to_owned());
                    out.push("  Part ▸".to_owned());
                }
                MenuRow::Axes => {
                    out.push("Axis ▸".to_owned());
                    out.extend(AxisRule::LIST.map(|r| line(Pick::Axis(r), "  ")));
                }
            }
        }
        out
    }
}
