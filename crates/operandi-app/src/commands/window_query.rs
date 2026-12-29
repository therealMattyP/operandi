//! What only the window knows, as JSON for scripts and kits (UIC-163,
//! docs/KITS.md): the views, what is under a point of one, snapping,
//! whether a command can run now, and what window_state.rs reads. Like `operandi.view.camera`, the app
//! answers these; a script outside the app gets "isn't a query".
use crate::command_handlers::Commands;
use crate::*;
use operandi_core::command_registry::{self as table, Area, ArgType, Unit};
use serde_json::{Value, json};

pub(crate) const VIEW_LIST: &str = "operandi.view.list";
pub(crate) const VIEW_PICK: &str = "operandi.view.pick";
pub(crate) const SNAPPING: &str = "operandi.snapping.query";
pub(crate) const COMMAND_STATE: &str = "operandi.command.state";
pub(crate) const PREF: &str = "operandi.pref.query";
pub(crate) const LAYOUT: &str = "operandi.layout.query";
pub(crate) const SHADER_SELECTION: &str = "operandi.shader.selection";
pub(crate) const NODE_SELECTION: &str = "operandi.graph.selection";
pub(crate) const PAINT: &str = "operandi.paint.query";
pub(crate) const ITEM_GROUPS: &str = "operandi.itemGroup.query";
pub(crate) const RENDER_STATUS: &str = "operandi.render.status";

type Answer = std::result::Result<Value, String>;

impl Operandi {
    /// The answer to one of this file's queries, `None` for another line.
    pub(crate) fn window_query(&self, line: &str) -> Option<Answer> {
        let line = line.trim();
        let name = line.split_whitespace().next()?;
        let ask: fn(&Self, &[(String, String)]) -> Answer = match name {
            VIEW_LIST => |a, _| Ok(a.view_list()),
            VIEW_PICK => Self::view_pick,
            SNAPPING => |a, _| Ok(a.snapping_answer()),
            COMMAND_STATE => Self::command_state,
            PREF => Self::pref_query,
            LAYOUT => |a, _| Ok(a.layout_answer()),
            SHADER_SELECTION => |a, _| Ok(a.shader_selection_answer()),
            NODE_SELECTION => |a, _| Ok(a.node_selection_answer()),
            ITEM_GROUPS => |a, _| Ok(a.item_groups_answer()),
            PAINT => |a, _| Ok(a.paint_answer()),
            RENDER_STATUS => |a, _| Ok(a.render_status_answer()),
            _ => return None,
        };
        Some(crate::python_ui::words(&line[name.len()..]).and_then(|words| ask(self, &words)))
    }

    /// A 3D view's camera: the active view's is the live one.
    fn camera_of(&self, view: u32) -> Option<&Camera> {
        if view == self.active_view {
            Some(&self.camera)
        } else {
            self.cameras.get(&view)
        }
    }

    /// Where a view is on screen; `None` until it has been drawn.
    fn rect_of(&self, view: u32) -> Option<Rect> {
        let rect = if view == self.active_view {
            self.viewport_rect
        } else {
            *self.view_rects.get(&view)?
        };
        rect.is_positive().then_some(rect)
    }

    pub(crate) fn view_list(&self) -> Value {
        self.views
            .viewports()
            .into_iter()
            .filter_map(|view| {
                let rect = self.rect_of(view).unwrap_or(Rect::NOTHING);
                let display = if view == self.active_view {
                    &self.display
                } else {
                    self.displays.get(&view).unwrap_or(&self.display)
                };
                let mut answer = crate::view_camera::view_camera(self.camera_of(view)?, rect);
                answer["id"] = json!(view);
                answer["active"] = json!(view == self.active_view);
                answer["style"] = json!(display.menu_label());
                Some(answer)
            })
            .collect()
    }

    /// `view:` and `x:` `y:` (points from the view's top left corner);
    /// left out, the pointer's last place over a view.
    fn view_pick(&self, words: &[(String, String)]) -> Answer {
        let number = |key: &str| -> std::result::Result<Option<f32>, String> {
            words
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| {
                    v.parse()
                        .ok()
                        .filter(|n: &f32| n.is_finite())
                        .ok_or_else(|| format!("{key} must be a number, not \"{v}\""))
                })
                .transpose()
        };
        let asked = match words.iter().find(|(k, _)| k == "view") {
            None => None,
            Some((_, v)) => Some(
                v.parse::<u32>()
                    .ok()
                    .filter(|id| self.views.viewports().contains(id))
                    .ok_or_else(|| format!("No 3D view {v}"))?,
            ),
        };
        let (view, rect, point) = match (number("x")?, number("y")?) {
            (Some(x), Some(y)) => {
                let view = asked.unwrap_or(self.active_view);
                let Some(rect) = self.rect_of(view) else {
                    return Ok(Value::Null);
                };
                (view, rect, rect.min + eframe::egui::vec2(x, y))
            }
            (None, None) => {
                let Some(found) = self.pointer_view(asked) else {
                    return Ok(Value::Null);
                };
                found
            }
            _ => return Err("Give both x and y, or neither for the pointer".into()),
        };
        if !rect.contains(point) {
            return Ok(Value::Null);
        }
        let camera = self
            .camera_of(view)
            .ok_or_else(|| format!("No 3D view {view}"))?;
        Ok(self.pick_answer(view, camera, rect, point))
    }

    /// The view the pointer was last over, with its rect and the point.
    fn pointer_view(&self, asked: Option<u32>) -> Option<(u32, Rect, Pos2)> {
        let point = self.nav_pointer?;
        self.views
            .viewports()
            .into_iter()
            .filter(|view| asked.is_none_or(|id| id == *view))
            .filter_map(|view| Some((view, self.rect_of(view)?, point)))
            .find(|(_, rect, _)| rect.contains(point))
    }

    fn pick_answer(&self, view: u32, camera: &Camera, rect: Rect, point: Pos2) -> Value {
        let (origin, direction) = camera.ray(point, rect);
        let hit =
            self.pick_surface()
                .polygon_under(camera, point, rect)
                .map(|(item, face, distance)| {
                    // Items mode picks what is drawn, whose polygons are not
                    // the mesh's own, so their numbers would mislead.
                    let own = self.editor.scene.selection.mode != Mode::Item;
                    json!({
                        "item": item,
                        "face": own.then_some(face),
                        "distance": distance,
                        "position": (origin + direction * distance).to_array(),
                    })
                });
        json!({
            "view": view,
            "x": point.x - rect.min.x,
            "y": point.y - rect.min.y,
            "origin": origin.to_array(),
            "direction": direction.to_array(),
            "hit": hit,
        })
    }

    /// `targets` are the ones for the selection mode in use, also while
    /// snapping is off.
    pub(crate) fn snapping_answer(&self) -> Value {
        let s = &self.snapping;
        json!({
            "on": s.enabled,
            "targets": s.active(self.editor.scene.selection.mode),
            "inner_range": s.inner_range,
            "outer_range": s.outer_range,
            "fixed_grid": s.use_fixed_grid.then_some(s.grid_size),
        })
    }

    /// The layout showing and the ones there are, in the switcher's order.
    pub(crate) fn layout_answer(&self) -> Value {
        json!({"name": self.layouts.current, "names": self.layouts.names()})
    }

    fn pref_query(&self, words: &[(String, String)]) -> Answer {
        let name = words.iter().find(|(k, _)| k == "name");
        self.pref_answer(name.map(|(_, v)| v.as_str()).ok_or("Give name:")?)
    }

    /// What a button running the line would show (UIC-223).
    fn command_state(&self, words: &[(String, String)]) -> Answer {
        let line = words
            .iter()
            .find(|(k, _)| k == "line")
            .map(|(_, v)| v.as_str())
            .ok_or("Give line:{the command line}")?;
        let state = self
            .line_state(line)
            .ok_or_else(|| format!("No command {line}"))?;
        Ok(json!({
            "enabled": state.unavailable.is_none(),
            "reason": state.unavailable,
            "lit": state.on,
        }))
    }

    fn show_window_query(&mut self, line: &str) {
        match self.window_query(line) {
            Some(Ok(answer)) => self.status = answer.to_string(),
            Some(Err(error)) => self.refuse(&error),
            None => {}
        }
    }
}

const PICK_ARGS: &[table::Arg] = &[
    table::opt("view", ArgType::Int, Unit::None, None),
    table::opt("x", ArgType::Float, Unit::None, None),
    table::opt("y", ArgType::Float, Unit::None, None),
];
const PREF_ARGS: &[table::Arg] = &[table::arg("name", ArgType::Text, Unit::None)];
const STATE_ARGS: &[table::Arg] = &[table::arg("line", ArgType::Text, Unit::None)];

/// Registers the queries, so they are listed and typing one shows its
/// answer.
pub(crate) fn register(r: &mut Commands) {
    let queries = [
        table::script(
            VIEW_LIST,
            Area::View,
            "Reads every 3D view as JSON: id, active, style, and its eye as operandi.view.camera gives it.",
        ),
        table::script(
            VIEW_PICK,
            Area::View,
            "Reads what is under a point of a 3D view as JSON: the view, the ray through the point, and the item and polygon it hits. x: and y: count from the view's top left corner; without them it is the pointer's last place.",
        )
        .args(PICK_ARGS)
        .example("operandi.view.pick x:100 y:100"),
        table::script(
            SNAPPING,
            Area::View,
            "Reads snapping as JSON: on, the targets ticked for this selection mode, and the ranges in screen pixels.",
        ),
        table::script(
            COMMAND_STATE,
            Area::Help,
            "Reads whether a command line can run now as JSON: enabled, the reason when it can't, and lit (its button shows as on).",
        )
        .args(STATE_ARGS)
        .example("operandi.command.state line:{poly.flip}"),
        table::script(
            PREF,
            Area::Preferences,
            "Reads one preference as JSON, by its pref.value name and in the same units: percentages as fractions, angles in radians, colors as #rrggbb.",
        )
        .args(PREF_ARGS)
        .example("operandi.pref.query name:updates.channel"),
        table::script(
            LAYOUT,
            Area::View,
            "Reads the layout showing as JSON: its name, and the names of every layout.",
        ),
        table::script(
            SHADER_SELECTION,
            Area::Shading,
            "Reads the Shader Tree's selected rows as JSON: layers in the order they were clicked, render, environment and graph.",
        ),
        table::script(
            NODE_SELECTION,
            Area::Items,
            "Reads the nodes selected in the Schematic used last as JSON: the level it shows, and their keys.",
        ),
        table::script(
            ITEM_GROUPS,
            Area::Items,
            "Reads the item groups as JSON: picked (the one picked in the Groups tab, or null) and every group's id, name and members.",
        ),
        table::script(
            PAINT,
            Area::Tools,
            "Reads the paint tool that is on and its brush settings as JSON, under the names operandi.paint.set takes.",
        ),
        table::script(
            RENDER_STATUS,
            Area::Render,
            "Reads whether a render runs as JSON: its file, its progress in samples, and how the last render ended.",
        ),
    ];
    for entry in queries {
        r.add_host_command(entry.operandi().query(), |a, c| a.show_window_query(c.line))
            .unwrap_or_else(|e| panic!("{e}"));
    }
}
