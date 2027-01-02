//! Which shortcut actions a key press runs, and running them: the middle
//! of `Operandi::keyboard`, split out of it (split when touched,
//! 2026-12-04) with no change in behaviour.
//!
//! Panel keys (#504 follow-up, Jason 2026-12-04): a key scoped to the
//! Items list (the factory's L, `keymap::default_extra_keys`) works over
//! the Items list, and there it wins over the same key's app-wide job
//! (KM-10/KM-11, IM-22).
//!
//! Two equally specific keys can both match once the user keeps a clash
//! (Jason 2026-12-04, "warn and keep both"): then the user's own key wins
//! over the factory's, as the Input Map's warning says.
use crate::input_devices::frame_panel::FramePanel;
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, Here, KeyMap, Panel};
use crate::{Operandi, mini_properties, pie_menu, viewport_buttons};
use eframe::egui::{Context, Event, Id, Key, Modifiers, Rect};

/// Where the Items list was drawn, and in which pass.
const ITEMS_LIST_RECTS: &str = "items-list-key-rects";
/// Where the Mesh Stack panel was drawn, and in which pass.
const MESH_STACK_RECTS: &str = "mesh-stack-key-rects";
/// Where the Channels panel was drawn (its S, I and O keys, CHL-62/65).
const CHANNELS_LIST_RECTS: &str = "channels-list-key-rects";
/// Where the Shader Tree was drawn (Shift+A over it shows the selection
/// there, #1285).
const SHADER_TREE_RECTS: &str = "shader-tree-key-rects";
/// Where Properties was drawn: Esc's clears work there too (ESC-07).
const PROPERTIES_RECTS: &str = "properties-key-rects";
/// Schematic framing follows the pointer, including in a floating window.
const SCHEMATIC_RECTS: &str = "schematic-key-rects";
/// A Schematic panel at any level (One Schematic 5A): the go-out key.
const SCHEMATIC_PANEL_RECTS: &str = "schematic-panel-key-rects";
/// UV clipboard shortcuts follow the pointer, including in a torn-off view.
const UV_VIEW_RECTS: &str = "uv-view-key-rects";
/// Where any tree list was drawn: its arrow keys walk its rows (#1473).
/// Actions that run again on the system's key repeats while their key is
/// held; every other shortcut runs once per press. Select More from #1851.
/// Select Less mirrors it at the reporter's request (#2619), our own
/// choice until a held key is measured. Tool keys must never be here:
/// holding them is a key toggle (MN-02.6).
const REPEATS_WHILE_HELD: [&str; 2] = ["Select More", "Select Less"];

/// Whether holding `action`'s key keeps running it.
pub(crate) fn repeats_while_held(action: &str) -> bool {
    REPEATS_WHILE_HELD.contains(&action)
}

/// Notes that the Items list (docked or a popover copy) covers `rect` this
/// pass.
pub(crate) fn note_items_list_rect(ctx: &Context, rect: Rect) {
    note_rect(ctx, ITEMS_LIST_RECTS, rect);
}

/// Notes that the Mesh Stack panel covers `rect` this pass (its Ctrl+G
/// groups the picked rows, MSS-Q11).
pub(crate) fn note_mesh_stack_rect(ctx: &Context, rect: Rect) {
    note_rect(ctx, MESH_STACK_RECTS, rect);
}

/// Notes that the Channels panel covers `rect` this pass.
pub(crate) fn note_channels_list_rect(ctx: &Context, rect: Rect) {
    note_rect(ctx, CHANNELS_LIST_RECTS, rect);
}

/// Notes that the Shader Tree covers `rect` this pass.
pub(crate) fn note_shader_tree_rect(ctx: &Context, rect: Rect) {
    note_rect(ctx, SHADER_TREE_RECTS, rect);
}

/// Notes that a Properties panel covers `rect` this pass.
pub(crate) fn note_properties_rect(ctx: &Context, rect: Rect) {
    note_rect(ctx, PROPERTIES_RECTS, rect);
}

pub(crate) fn note_uv_view_rect(ctx: &Context, rect: Rect) {
    note_rect(ctx, UV_VIEW_RECTS, rect);
}

pub(crate) fn note_schematic_rect(ctx: &Context, rect: Rect) {
    note_rect(ctx, SCHEMATIC_RECTS, rect);
}

/// ESC-07: Esc clears its layers with the pointer over the Items list, the
/// Shader Tree or Properties, as over a view. Other panels keep their own
/// Esc.
fn pointer_over_escape_panel(ctx: &Context) -> bool {
    [ITEMS_LIST_RECTS, SHADER_TREE_RECTS, PROPERTIES_RECTS]
        .iter()
        .any(|which| pointer_over(ctx, which, 1))
}

/// Where the Items list, the Shader Tree and Properties were drawn last.
#[cfg(test)]
pub(crate) fn escape_panel_rects(ctx: &Context) -> [Vec<Rect>; 3] {
    [ITEMS_LIST_RECTS, SHADER_TREE_RECTS, PROPERTIES_RECTS].map(|which| {
        ctx.data(|d| d.get_temp::<(u64, Vec<Rect>)>(rect_id(ctx, which)))
            .unwrap_or_default()
            .1
    })
}

impl Operandi {
    /// Whether Esc's shared clears and drops act where the pointer is.
    pub(crate) fn escape_acts_here(&self, ctx: &Context) -> bool {
        ctx.pointer_hover_pos()
            .is_some_and(|p| self.viewport_rect.contains(p))
            || pointer_over_escape_panel(ctx)
    }

    /// Notes that a Schematic panel (any level) covers `rect` this pass:
    /// its keys (the go-out key) work only with the pointer over it.
    pub(crate) fn note_schematic_panel_rect(&self, ctx: &Context, rect: Rect) {
        note_rect(ctx, SCHEMATIC_PANEL_RECTS, rect);
    }
}

/// Floating views and the main window each read their own canvas rects.
fn rect_id(ctx: &Context, which: &str) -> Id {
    if matches!(
        which,
        UV_VIEW_RECTS | SCHEMATIC_RECTS | SCHEMATIC_PANEL_RECTS
    ) {
        Id::new(which).with(ctx.viewport_id())
    } else {
        Id::new(which)
    }
}

fn note_rect(ctx: &Context, which: &str, rect: Rect) {
    let id = rect_id(ctx, which);
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let (drawn, rects) = d.get_temp_mut_or_default::<(u64, Vec<Rect>)>(id);
        if *drawn != pass {
            *drawn = pass;
            rects.clear();
        }
        rects.push(rect);
    });
}

/// Whether the pointer is over the panel noted as `which` as drawn this
/// pass or the one before (keys may be read before the panels are drawn).
fn pointer_over(ctx: &Context, which: &str, pass_age: u64) -> bool {
    let Some(pointer) = ctx.pointer_hover_pos() else {
        return false;
    };
    let pass = ctx.cumulative_pass_nr();
    let id = rect_id(ctx, which);
    let (drawn, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(id))
        .unwrap_or_default();
    drawn >= pass.saturating_sub(pass_age) && rects.iter().any(|r| r.contains(pointer))
}

/// What the shortcut filter needs to know about where the pointer and the
/// keyboard focus are this frame.
pub(crate) struct KeyScope {
    pub(crate) mode: operandi_core::Mode,
    /// A scene list (Items, Shader Tree...) has the keyboard focus.
    pub(crate) scene_focused: bool,
    /// Delete / Backspace act on the view under the pointer.
    pub(crate) viewport_delete: bool,
    pub(crate) pointer_over_view: bool,
    /// The pointer is over a panel where Esc clears as over a view (ESC-07).
    pub(crate) escape_panel: bool,
    pub(crate) pointer_over_uv: bool,
    schematic: bool,
    /// The pointer is over a Schematic panel at any level (5A).
    schematic_panel: bool,
    /// The docked panel under the pointer, when it isn't over a view.
    pub(crate) over_panel: bool,
    pub(crate) hovered_view: u32,
    uv_clipboard: bool,
    /// The Items list's own keys apply: the pointer is over it, or it has
    /// the focus and the pointer is off the views (KM-10).
    pub(crate) items_list: bool,
    /// The pointer is over the Mesh Stack panel.
    pub(crate) mesh_stack: bool,
    /// The pointer is over the Channels panel.
    pub(crate) channels_list: bool,
    /// SS-U03: Escape's default Drop Cube fallback for Smooth Shift.
    pub(crate) smooth_shift_default_drop: Option<&'static (&'static str, &'static str)>,
    pub(crate) escape_drops_tool: bool,
    /// The pointer is over a tree list, off the views: plain arrows are
    /// the list's (#1473).
    pub(crate) tree_list: bool,
}

/// One key press as the shortcut filter sees it.
#[derive(Clone, Copy)]
pub(crate) struct KeyPress {
    pub(crate) key: Key,
    pub(crate) modifiers: Modifiers,
    /// A main-row or keypad digit.
    pub(crate) digit: bool,
    /// For a digit: whether it came from the keypad, when known.
    pub(crate) location: Option<bool>,
}

impl Operandi {
    /// Where keys go this frame; also points the panel and corner targets
    /// at what the pointer is over.
    pub(crate) fn key_scope(&mut self, ctx: &Context) -> KeyScope {
        let focus = Id::new("scene-list-focus");
        if self
            .scene_focus_tab
            .is_some_and(|kind| !self.visible_scene_lists.contains_key(&kind))
        {
            ctx.memory_mut(|m| m.surrender_focus(focus));
            self.scene_focus_tab = None;
        }
        let scene_focused = ctx.memory(|m| m.has_focus(focus));
        let viewport_hovered = ctx
            .pointer_hover_pos()
            .is_some_and(|p| self.viewport_rect.contains(p));
        // View shortcuts (Maximise, Frame All, view type, shading, zoom...)
        // act on the view under the pointer, whichever is active (UIC-70).
        let pointer_over_view = self.pointer_over_a_view(ctx);
        // MN-08.2: the pointer picks the panel, not the keyboard focus.
        let hovered_panel = (!pointer_over_view)
            .then(|| ctx.pointer_hover_pos().and_then(|p| self.dock_panel_at(p)))
            .flatten();
        self.panel_target = hovered_panel;
        self.tab_target = self.tab_group_under_pointer(ctx);
        let hovered_view = self.view_under_pointer(ctx);
        // View composition has already run. A UV pane replaced with a
        // 3D pane this pass must stop receiving UV clipboard shortcuts.
        let uv_clipboard = pointer_over(ctx, UV_VIEW_RECTS, 0);
        if uv_clipboard {
            // The keyboard's focus guards run before key_scope, so text
            // fields keep the window's ordinary clipboard events.
            ctx.input_mut(|i| uv_clipboard_key_events(&mut i.events, i.modifiers));
        }
        // Delete / Backspace over a view delete the selection of the
        // selection mode, with the points left unused
        // (input::viewport_delete_action; Jason, 2026-11-21). The pointer
        // picks the target (MN-08.2): a Shader Tree showing beside the view
        // no longer turns the keys off there (bug 2026-11-21, from the
        // docking change of 2026-11-19). With a list focused they delete
        // that list's rows, as before.
        let mode = self.editor.scene.selection.mode;
        let viewport_delete = !scene_focused && pointer_over_view;
        self.corner.target = Some(hovered_view);
        self.corner.target_pointer = ctx.pointer_hover_pos().filter(|_| pointer_over_view);
        // SS-U03: on the factory map, viewport Escape drops armed or live Smooth
        // Shift/Thicken like Q through the default Drop Cube assignment. It is a
        // fallback only: if any other action is bound to the key (available,
        // filtered out or conflicting) or Drop Cube is unbound/rebound, the
        // existing resolution below is left unchanged.
        let smooth_shift_default_drop = (viewport_hovered
            && self
                .editor
                .session
                .live
                .as_ref()
                .is_some_and(|l| l.tool.is_smooth_shift()))
        .then(|| {
            input::ACTIONS.iter().find(|&&(action, chord)| {
                action == "Drop Cube" && self.bindings.get(action).is_some_and(|b| b == chord)
            })
        })
        .flatten();
        let schematic = pointer_over(ctx, SCHEMATIC_RECTS, 0);
        self.schematic.frame_target = schematic;
        self.frame_panel = if pointer_over_view {
            FramePanel::Views
        } else if pointer_over(ctx, ITEMS_LIST_RECTS, 1) {
            FramePanel::ItemsList
        } else if pointer_over(ctx, SHADER_TREE_RECTS, 1) {
            FramePanel::ShaderTree
        } else {
            FramePanel::Views
        };
        KeyScope {
            mode,
            scene_focused,
            viewport_delete,
            pointer_over_view,
            escape_panel: pointer_over_escape_panel(ctx),
            pointer_over_uv: if ctx.viewport_id() == eframe::egui::ViewportId::ROOT {
                pointer_over_view && self.is_uv_view(hovered_view)
            } else {
                // A torn-off UV view: its window notes where it was drawn
                // (per window, see rect_id).
                pointer_over(ctx, UV_VIEW_RECTS, 1)
            },
            schematic,
            schematic_panel: pointer_over(ctx, SCHEMATIC_PANEL_RECTS, 1),
            over_panel: hovered_panel.is_some(),
            hovered_view,
            uv_clipboard,
            mesh_stack: !pointer_over_view && pointer_over(ctx, MESH_STACK_RECTS, 1),
            // Floats over the views as a palette, so no view test here.
            channels_list: pointer_over(ctx, CHANNELS_LIST_RECTS, 1),
            items_list: pointer_over(ctx, ITEMS_LIST_RECTS, 1)
                || (scene_focused
                    && !pointer_over_view
                    && self.scene_focus_tab == Some(crate::panel_registry::PanelKind::Items)),
            smooth_shift_default_drop,
            escape_drops_tool: self.escape_drops_tool(),
            tree_list: !pointer_over_view
                && crate::controls::tree_list_keys::pointer_over_tree_list(ctx),
        }
    }

    /// Whether the tool counts as live for the shortcut filter.
    fn key_live(&self, action: &str) -> bool {
        (self.editor_tool_active()
            // UIC-306: Grow/Shrink re-target a live
            // transform tool between drags.
            && !(input::keeps_transform(action)
                && self.editor.selection_keeps_tool()
                && !self.pointer_held))
            || self.edge_click.is_some()
            || self.vertex_weld
    }

    /// Where this key press happens, for `binding`'s scope (whether a
    /// tool counts as live depends on the command, UIC-306).
    fn key_here<'a>(&'a self, scope: &KeyScope, command: &str) -> Here<'a> {
        // Frame Selection follows the pointer even if a list has focus.
        let items_list = if command.eq_ignore_ascii_case("Frame Selection") {
            self.frame_panel == FramePanel::ItemsList
        } else {
            scope.items_list
        };
        Here {
            panel: if scope.channels_list {
                Panel::ChannelsList
            } else if (scope.schematic && schematic_frame_line(command).is_some())
                || scope.pointer_over_view
                || scope.pointer_over_uv
                || (scope.escape_panel && command == "Drop Selection")
                || (scope.uv_clipboard && uv_clipboard_line(command).is_some())
            {
                Panel::View
            } else if scope.mesh_stack {
                Panel::MeshStack
            } else if items_list {
                Panel::ItemsList
            } else if scope.schematic_panel {
                Panel::Schematic
            } else {
                Panel::Any
            },
            mode: scope.mode,
            live: self.key_live(command),
            tool: self.editor.session.live.as_ref().map(|l| l.tool.label()),
            region: scope
                .pointer_over_uv
                .then_some(crate::input_devices::keymap::UV_VIEW_REGION),
        }
    }

    /// Whether `binding` runs for this key press: its chord and scope
    /// match, and the few rules that are not scope data yet agree.
    fn key_binding_applies(&self, scope: &KeyScope, binding: &Binding, press: KeyPress) -> bool {
        let command = binding.command.as_str();
        binding.scope.applies(&self.key_here(scope, command))
            && (command != input::UV_TEAR_OFF_ACTION || (scope.pointer_over_uv && !self.pointer_held))
            && !pie_menu::is_pie(command)
            && command != mini_properties::ACTION
            && (command != "Tool Properties"
                || (!scope.scene_focused
                    && self
                        .editor
                        .session
                        .live
                        .as_ref()
                        .is_some_and(|l| l.tool.is_smooth_shift())))
            && (!command.starts_with("Delete Item") || scope.scene_focused || scope.viewport_delete)
            // MN-08: Maximise over a view or any docked panel.
            && (!viewport_buttons::is_maximize(command)
                || scope.pointer_over_view
                || scope.over_panel)
            && (!press.digit || press.location == Some(binding.chord.contains("Numpad")))
            // #1473: over a list, plain arrows walk its rows.
            && !(scope.tree_list && press.modifiers.is_none() && is_arrow(press.key))
            && binding.matches(press.key, press.modifiers)
    }

    /// A press of `key` as the shortcut filter sees it, with the native
    /// layer's word on which of two twin keys it was.
    pub(crate) fn key_press(&self, key: Key, modifiers: Modifiers) -> KeyPress {
        let digit = input::physical_digit(key);
        let reported = digit.and_then(|digit| {
            self.native_numbers
                .iter()
                .find(|n| n.digit == digit && n.pressed)
                .map(|n| n.keypad)
        });
        KeyPress {
            key,
            modifiers,
            digit: digit.is_some(),
            location: input::key_location(digit, reported),
        }
    }

    /// The command that holding this key runs here, if the map has one
    /// (hold_keys.rs). Of two equally specific ones the user's own wins.
    pub(crate) fn hold_command(&self, scope: &KeyScope, press: KeyPress) -> Option<String> {
        let keymap = KeyMap::new(&self.bindings, &self.global_keys.extras).holds();
        let winners = keymap.resolve(|b| self.key_binding_applies(scope, b, press));
        let factory = KeyMap::factory().holds();
        winners
            .iter()
            .find(|b| !factory.bindings.contains(b))
            .or(winners.first())
            .map(|b| b.command.clone())
    }

    /// Runs one line a key is bound to: over a view it acts on that view.
    pub(crate) fn run_key_line(&mut self, scope: &KeyScope, command: &str) {
        if scope.pointer_over_view && viewport_buttons::hovered_view_action(command) {
            self.activate_view(scope.hovered_view);
        }
        let line = self.action_center_key_line(command);
        self.tool_view.hovered = scope.pointer_over_view.then_some(scope.hovered_view);
        self.execute_from(operandi_core::Source::Key, &line);
    }

    /// The commands one key press runs (more than one is a conflict): the
    /// most specific matching bindings (IM-22), so over the Items list its
    /// L (Add Locator) beats Select Loop's.
    pub(crate) fn key_event_commands(&self, scope: &KeyScope, press: KeyPress) -> Vec<String> {
        let KeyPress { key, modifiers, .. } = press;
        let keymap = KeyMap::new(&self.bindings, &self.global_keys.extras);
        let mut winners = keymap.resolve(|b| self.key_binding_applies(scope, b, press));
        if winners.is_empty() {
            // Kits' keys come last: only a chord nothing else uses here.
            winners.extend(
                self.working_kit_keys()
                    .find(|b| self.key_binding_applies(scope, b, press)),
            );
        }
        if winners.len() > 1 {
            let factory = KeyMap::factory();
            if winners.iter().any(|b| !factory.bindings.contains(b)) {
                winners.retain(|b| !factory.bindings.contains(b));
            }
        }
        let mut event_commands: Vec<String> = winners
            .into_iter()
            .filter_map(|b| {
                // Over a Schematic the key groups the selected nodes, which
                // the canvas does itself (NG-215): scene items stay as they
                // are.
                if scope.schematic_panel
                    && key == Key::G
                    && modifiers.command
                    && b.command == "Parent to Group Locator"
                {
                    return None;
                }
                if scope.viewport_delete && b.command.starts_with("Delete Item") {
                    return Some(input::viewport_delete_action(scope.mode).to_owned());
                }
                if scope.uv_clipboard
                    && let Some(line) = uv_clipboard_line(&b.command)
                {
                    // UVT-90/91: require explicitly selected polygons.
                    // The toolbox's Paste can also target all visible polygons.
                    let selected = scope.mode == operandi_core::Mode::Polygon
                        && !self.editor.scene.selection.faces.is_empty();
                    return selected.then(|| line.to_owned());
                }
                if scope.schematic
                    && let Some(line) = schematic_frame_line(&b.command)
                {
                    return Some(line.into());
                }
                Some(b.command.clone())
            })
            .collect();
        event_commands.dedup();
        if let Some(&(action, chord)) = scope.smooth_shift_default_drop
            && input::matches_chord(chord, key, modifiers)
            && !self.bindings.iter().any(|(other, binding)| {
                other != action && input::matches_chord(binding, key, modifiers)
            })
        {
            event_commands.push(action.to_owned());
        }
        // UIC-24 / UIC-66: Esc over a view drops any tool,
        // like Q, when nothing else in the map takes it.
        if event_commands.is_empty()
            && key == Key::Escape
            && modifiers.is_none()
            && (scope.pointer_over_view || scope.escape_panel)
            && scope.escape_drops_tool
        {
            event_commands.push("Drop".to_owned());
        }
        event_commands
    }
}

fn is_arrow(key: Key) -> bool {
    matches!(
        key,
        Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
    )
}

fn schematic_frame_line(command: &str) -> Option<&'static str> {
    if command.eq_ignore_ascii_case("Frame All") {
        Some("operandi.rig.schematicFit selected:false")
    } else if command.eq_ignore_ascii_case("Frame Selection") {
        Some("operandi.rig.schematicFit selected:true")
    } else {
        None
    }
}

/// UVT-341 / UIC-160: the editable clipboard bindings choose commands
/// for the view under the pointer.
fn uv_clipboard_line(action: &str) -> Option<&'static str> {
    match action {
        "Copy Selection" => Some("operandi.uv.copy"),
        "Cut Selection" => Some("operandi.uv.cut"),
        "Paste Selection" => Some("operandi.uv.paste mode:selection"),
        _ => None,
    }
}

/// The window can report clipboard presses as semantic events, in place
/// of their keys. Feed these through the same input map as physical keys
/// so remaps and unbound shortcuts apply to both forms of the event.
fn uv_clipboard_key_events(events: &mut Vec<Event>, held: Modifiers) {
    let mut chords =
        ["Cmd+C", "Cmd+X", "Cmd+V"].map(|chord| clipboard_event_key(events, held, chord));
    events.retain_mut(|event| {
        let index = match event {
            Event::Copy => 0,
            Event::Cut => 1,
            Event::Paste(_) => 2,
            _ => return true,
        };
        let (key, modifiers, reported) = &mut chords[index];
        if std::mem::replace(reported, true) {
            return false;
        }
        *event = Event::Key {
            key: *key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: *modifiers,
        };
        true
    });
}

fn clipboard_event_key(
    events: &[Event],
    held: Modifiers,
    default_chord: &str,
) -> (Key, Modifiers, bool) {
    let (default, key) = input::chord(default_chord).expect("clipboard key");
    // The platform can send only Cut/Copy/Paste on press even with Shift
    // or Alt held. If the keys were released this frame, the release still
    // has the chord's modifiers even when the frame no longer reports them.
    let native_key = events
        .iter()
        .filter_map(|event| match event {
            Event::Key {
                key: native,
                pressed,
                modifiers,
                ..
            } if *native == key && modifiers.command => Some((*modifiers, *pressed)),
            _ => None,
        })
        .max_by_key(|&(_, pressed)| pressed);
    let (modifiers, has_press) = native_key.unwrap_or((held, false));
    let modifiers = if modifiers.command {
        modifiers
    } else {
        default
    };
    (key, modifiers, has_press)
}
