//! The mode bar's option panels in the Snapping popover's frame (Jason,
//! 2026-12-25): Work Plane Settings (`work_plane_popover.rs`) and Symmetry
//! (`symmetry_popover.rs`). Each opens under its button, closes on an
//! outside click, pins with its circle, and a pinned one comes back next
//! launch (UIC-62/64/181/185/187). A panel only draws its rows; opening,
//! closing and remembering live here.
use crate::prefs_file::PrefsFile;
use crate::snapping::{HeaderAction, PopoverState, popover_header, show_popover};
use crate::*;
use serde::{Deserialize, Serialize};

/// The same width as the Snapping popover.
const WIDTH: f32 = 300.;
/// Work Plane Settings is mostly buttons, which span it: just wide enough for
/// Align Work Plane to Selection with its key.
const WORK_PLANE_WIDTH: f32 = 240.;
/// The popup frame's margin and edge around it.
const FRAME: f32 = 14.;
/// Kept free above and below the rows, so a short window scrolls them
/// instead of cutting off the last ones.
const SCREEN_MARGIN: f32 = 60.;

/// Which panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionPopover {
    Symmetry,
    WorkPlane,
}

impl OptionPopover {
    pub(crate) const ALL: [Self; 2] = [Self::Symmetry, Self::WorkPlane];

    /// The panel's area on screen.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Symmetry => "symmetry-popover",
            Self::WorkPlane => "work-plane-popover",
        }
    }
    fn width(self) -> f32 {
        match self {
            Self::Symmetry => WIDTH,
            Self::WorkPlane => WORK_PLANE_WIDTH,
        }
    }
    /// With its frame, for placing it under its button.
    pub(crate) fn outer_width(self) -> f32 {
        self.width() + FRAME
    }
    fn name(self) -> &'static str {
        match self {
            Self::Symmetry => "Symmetry options",
            Self::WorkPlane => "Work Plane Settings",
        }
    }
}

/// Every option panel between frames.
#[derive(Default)]
pub(crate) struct OptionPopovers([Slot; OptionPopover::ALL.len()]);

#[derive(Default)]
struct Slot {
    /// `None` while closed.
    state: Option<PopoverState>,
    /// The pinned place last saved (or loaded).
    saved: PinnedPlace,
}

impl OptionPopovers {
    pub(crate) fn state(&self, which: OptionPopover) -> Option<PopoverState> {
        self.0[which as usize].state
    }
    pub(crate) fn set_state(&mut self, which: OptionPopover, state: Option<PopoverState>) {
        self.0[which as usize].state = state;
    }
}

/// A pinned popover's place, so it comes back next launch (UIC-64).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PinnedPlace {
    version: u8,
    pinned_at: Option<[f32; 2]>,
}
impl Default for PinnedPlace {
    fn default() -> Self {
        Self {
            version: 1,
            pinned_at: None,
        }
    }
}
impl PrefsFile for PinnedPlace {
    const INVALID: &'static str = "Invalid pinned panel place";
    fn valid(&self) -> bool {
        self.version == 1
            && self
                .pinned_at
                .is_none_or(|[x, y]| x.is_finite() && y.is_finite())
    }
}

impl Operandi {
    /// Open the panel at `at` (under its button), or at the pointer.
    /// Pressed again while open and not pinned, it closes.
    pub(crate) fn open_option_popover(&mut self, which: OptionPopover, at: Option<Pos2>) {
        let open = self.option_popovers.state(which);
        // UIC-181: one unpinned popover at a time.
        self.close_unpinned_option_popovers();
        if open.is_some_and(|s| !s.pinned) {
            return;
        }
        if self.snapping_options.is_some() && !self.snapping_pinned {
            self.close_snapping_options();
        }
        if self.panel_popovers.mesh_constraint.is_some()
            && !self.panel_popovers.mesh_constraint_pinned
        {
            self.close_mesh_constraint_popover();
        }
        if self.corner.properties.view.is_some() && !self.corner.properties.pinned {
            self.close_view_properties();
        }
        let state = PopoverState {
            at: at.unwrap_or(Pos2::new(f32::NAN, f32::NAN)),
            pinned: open.is_some(),
            entered: false,
            // The click on the button isn't a click outside.
            opening: at.is_some(),
        };
        self.option_popovers.set_state(which, Some(state));
    }

    /// UIC-181: another popover opens.
    pub(crate) fn close_unpinned_option_popovers(&mut self) {
        for slot in &mut self.option_popovers.0 {
            slot.state = slot.state.filter(|s| s.pinned);
        }
    }

    /// At launch: Snapping and the option panels come back where they were
    /// pinned (UIC-64). Mesh Constraint loads with its settings.
    pub(crate) fn restore_pinned_popovers(&mut self) {
        self.restore_snapping_popover();
        for which in OptionPopover::ALL {
            let saved = PinnedPlace::load(&self.option_popover_path(which));
            let state = saved.pinned_at.map(|[x, y]| PopoverState {
                at: Pos2::new(x, y),
                pinned: true,
                entered: false,
                opening: false,
            });
            self.option_popovers.0[which as usize] = Slot { state, saved };
        }
    }

    fn option_popover_path(&self, which: OptionPopover) -> std::path::PathBuf {
        let paths = self.environment.paths();
        match which {
            OptionPopover::Symmetry => paths.symmetry_popover(),
            OptionPopover::WorkPlane => paths.work_plane_popover(),
        }
    }

    /// The open panels, each frame.
    pub(crate) fn option_popovers_frame(&mut self, ctx: &Context) {
        for which in OptionPopover::ALL {
            if let Some(state) = self.option_popovers.state(which) {
                // WP-35a: unpinned, it hides behind Rotate, Offset or Edit
                // Work Plane and is back once that closes. The click that
                // closes the dialog isn't a click outside.
                if which == OptionPopover::WorkPlane
                    && !state.pinned
                    && self.work_plane_dialog.is_some()
                {
                    let hidden = PopoverState {
                        entered: false,
                        opening: true,
                        ..state
                    };
                    self.option_popovers.set_state(which, Some(hidden));
                    continue;
                }
                let fallback = self.viewport_rect.left_top() + vec2(40., 40.);
                let click_off = self.ui_preferences.click_off();
                let next = show_popover(ctx, which.id(), state, fallback, click_off, |ui| {
                    self.option_popover_ui(ui, which, state.pinned)
                });
                let next = next.map(|s| PopoverState {
                    opening: false,
                    ..s
                });
                self.option_popovers.set_state(which, next);
            }
            self.save_option_popover_place(ctx, which);
        }
    }

    /// Save where it is pinned, once a drag of it ends.
    fn save_option_popover_place(&mut self, ctx: &Context, which: OptionPopover) {
        let path = self.option_popover_path(which);
        let slot = &mut self.option_popovers.0[which as usize];
        let pinned_at = slot.state.filter(|s| s.pinned).map(|s| [s.at.x, s.at.y]);
        if pinned_at == slot.saved.pinned_at || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        slot.saved.pinned_at = pinned_at;
        if let Err(error) = slot.saved.save(&path) {
            self.status = format!("Could not save where {} is pinned: {error}", which.name());
        }
    }

    /// UIC-181: no title bar (the button names it), only the pin circle;
    /// then the rows. Settings, not channels, so no status lights
    /// (UIC-112), as in the Snapping popover.
    fn option_popover_ui(
        &mut self,
        ui: &mut Ui,
        which: OptionPopover,
        pinned: bool,
    ) -> HeaderAction {
        use crate::form::rows;
        // Before the strip is drawn: it moves where the next row goes.
        // Without it the rows stop at egui's default popup height, which
        // hides the last section.
        let height = ui.ctx().content_rect().height() - SCREEN_MARGIN;
        ui.set_max_height(height.max(SCREEN_MARGIN));
        ui.set_width(which.width());
        ui.spacing_mut().item_spacing.y = 2.;
        let action = popover_header(ui, pinned);
        ScrollArea::vertical().show(ui, |ui| {
            rows::plain(|| {
                rows::scope(ui, which.id(), |ui| match which {
                    OptionPopover::Symmetry => self.symmetry_popover_rows(ui),
                    OptionPopover::WorkPlane => rows::wide(|| self.work_plane_popover_rows(ui)),
                });
            });
        });
        action
    }
}
