//! Each rig page's own flow and node display (node graph spec page 02,
//! NG-44; page 04, NG-156, NG-157; Sylvain, 2026-12-20).
//!
//! - **Flow** (`operandi.rig.schematicFlow`): a page runs left to right
//!   or top to bottom. Switching it arranges the whole page along the new
//!   flow (NG-212), in the same undo step: a layout made for one flow
//!   reads badly turned. Picking the flow the page has does nothing.
//! - **Display** (`operandi.rig.schematicDisplay`): the page draws its
//!   nodes compact or expanded. When the new sizes bring two nodes closer
//!   than the safe zone, or make them overlap, the whole page is arranged
//!   again in the same undo step; otherwise every node keeps its place.
//!
//! Both are layout of the page, saved with it (`Workspace::flow`,
//! `Workspace::display`, native v160). The domain's default flow, which a
//! new page starts with, is a user preference kept by the app
//! (Preferences › Node Graph), never in the scene.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::rigging::schematic_layout::Metrics;
use crate::rigging::schematic_pages::{self, PageId, PageView, Workspace};
use crate::{Command, Editor};

type Args = Map<String, Value>;

/// Which way data flows on a page (NG-44).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flow {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

impl Flow {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "horizontal" => Some(Self::Horizontal),
            "vertical" => Some(Self::Vertical),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// How a page draws its nodes (NG-75).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Display {
    /// A name and bare dots; a node expands on double-click (NG-76a).
    Compact,
    /// Every port on its own row.
    Expanded,
}

impl Display {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "compact" => Some(Self::Compact),
            "expanded" => Some(Self::Expanded),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Expanded => "expanded",
        }
    }
}

fn word<'a>(a: &'a Args, name: &str) -> Option<&'a str> {
    a.get(name).and_then(Value::as_str).map(str::trim)
}

/// The optional `flow` and `display` of a line (`operandi.rig.workspaceAdd`
/// gives a new page the domain's defaults).
pub(crate) fn looks(a: &Args) -> Result<(Option<Flow>, Option<Display>), String> {
    let flow = match word(a, "flow") {
        None => None,
        Some(v) => {
            Some(Flow::parse(v).ok_or(format!("flow is horizontal or vertical, not \"{v}\""))?)
        }
    };
    let display = match word(a, "display") {
        None => None,
        Some(v) => {
            Some(Display::parse(v).ok_or(format!("display is compact or expanded, not \"{v}\""))?)
        }
    };
    Ok((flow, display))
}

fn workspace(e: &Editor, ws: u64) -> &Workspace {
    e.scene
        .animation
        .rig
        .workspaces
        .iter()
        .find(|w| w.id == ws)
        .expect("checked by workspace_arg")
}

/// The arguments of the Arrange that goes with a flow or display change:
/// every node on the page (open groups included, each inside first, then
/// the page, NG-212c), drawn the new way, with the line's safe zone.
fn whole_page(view: &PageView, flow: Flow, display: Display, a: &Args) -> Args {
    let mut args = Args::new();
    let keys: Vec<&str> = view.positions.keys().map(String::as_str).collect();
    args.insert("nodes".into(), Value::String(keys.join(",")));
    args.insert("vertical".into(), Value::Bool(flow == Flow::Vertical));
    args.insert("compact".into(), Value::Bool(display == Display::Compact));
    for name in ["safeZone", "sizes"] {
        if let Some(v) = a.get(name) {
            args.insert(name.into(), v.clone());
        }
    }
    args
}

/// The page's display: the line's `compact` for a page that has none
/// saved yet (the app's default), else expanded.
fn display_of(w: &Workspace, a: &Args) -> Display {
    let compact = match a.get("compact") {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(v)) => Some(v == "true"),
        _ => None,
    };
    match (w.display, compact) {
        (Some(d), _) => d,
        (None, Some(true)) => Display::Compact,
        _ => Display::Expanded,
    }
}

/// `operandi.rig.schematicFlow workspace:<id> flow:horizontal|vertical
/// [compact:] [safeZone:]` (NG-156): sets the page's flow and arranges
/// the whole page along it, one undo step.
fn flow_command(e: &mut Editor, a: &Args) -> Result<(), String> {
    let ws = schematic_pages::workspace_arg(e, a)?;
    let text = word(a, "flow").ok_or("Give flow (horizontal or vertical)")?;
    let flow =
        Flow::parse(text).ok_or(format!("flow is horizontal or vertical, not \"{text}\""))?;
    let w = workspace(e, ws);
    if w.flow == Some(flow) {
        return Ok(());
    }
    let display = display_of(w, a);
    let m = Metrics::default();
    let view = schematic_pages::page(&e.scene, PageId::Saved(ws), &m);
    let plan = schematic_pages::arrange_plan(e, ws, &whole_page(&view, flow, display, a), &m)?;
    e.anim_step("Flow", |e| {
        let w = schematic_pages::workspace_mut(&mut e.scene, ws);
        w.flow = Some(flow);
        schematic_pages::apply_plan(w, plan);
        Ok(true)
    })?;
    Ok(())
}

/// `operandi.rig.schematicDisplay workspace:<id> display:compact|expanded
/// [vertical:] [safeZone:]` (NG-157): sets the page's display; when the
/// new sizes crowd two nodes, arranges the whole page too, one undo step.
fn display_command(e: &mut Editor, a: &Args) -> Result<(), String> {
    let ws = schematic_pages::workspace_arg(e, a)?;
    let text = word(a, "display").ok_or("Give display (compact or expanded)")?;
    let display =
        Display::parse(text).ok_or(format!("display is compact or expanded, not \"{text}\""))?;
    let w = workspace(e, ws);
    let flow = match (w.flow, a.get("vertical")) {
        (Some(f), _) => f,
        (None, Some(Value::Bool(true))) => Flow::Vertical,
        (None, Some(Value::String(v))) if v == "true" => Flow::Vertical,
        _ => Flow::Horizontal,
    };
    if w.display == Some(display) {
        return Ok(());
    }
    let m = Metrics::default();
    let view = schematic_pages::page(&e.scene, PageId::Saved(ws), &m);
    let args = whole_page(&view, flow, display, a);
    let shape = schematic_pages::arrange_shape(w, &args);
    let sizes = schematic_pages::arrange_sizes(&args)?;
    let size = |k: &str| schematic_pages::node_size(&view, &m, (shape, &sizes), k);
    let plan = if crowded(&view, &size, shape.safe_zone()) {
        Some(schematic_pages::arrange_plan(e, ws, &args, &m)?)
    } else {
        None
    };
    e.anim_step("Node Display", |e| {
        let w = schematic_pages::workspace_mut(&mut e.scene, ws);
        w.display = Some(display);
        if let Some(plan) = plan {
            schematic_pages::apply_plan(w, plan);
        }
        Ok(true)
    })?;
    Ok(())
}

/// Whether two nodes of `view`, at `size`, sit closer than `safe` or
/// overlap (NG-157). Nodes inside closed groups count like the others.
pub fn crowded(view: &PageView, size: &dyn Fn(&str) -> [f32; 2], safe: f32) -> bool {
    // A hair under the safe zone, so nodes Arrange placed exactly one safe
    // zone apart aren't crowded by rounding.
    const SLACK: f32 = 1.;
    let gap = (safe - SLACK).max(0.);
    let boxes: Vec<[f32; 4]> = view
        .positions
        .iter()
        .map(|(k, p)| {
            let [w, h] = size(k);
            [p[0], p[1], w, h]
        })
        .collect();
    boxes.iter().enumerate().any(|(i, a)| {
        boxes[i + 1..].iter().any(|b| {
            a[0] < b[0] + b[2] + gap
                && b[0] < a[0] + a[2] + gap
                && a[1] < b[1] + b[3] + gap
                && b[1] < a[1] + a[3] + gap
        })
    })
}

/// The page's flow, or `default` when it has none saved (a page not
/// saved yet, or saved before pages had their own flow).
pub fn page_flow(scene: &crate::Scene, page: PageId, default: Flow) -> Flow {
    saved(scene, page).and_then(|w| w.flow).unwrap_or(default)
}

/// The page's display, or `default` as for [`page_flow`].
pub fn page_display(scene: &crate::Scene, page: PageId, default: Display) -> Display {
    saved(scene, page)
        .and_then(|w| w.display)
        .unwrap_or(default)
}

fn saved(scene: &crate::Scene, page: PageId) -> Option<&Workspace> {
    let PageId::Saved(ws) = page else {
        return None;
    };
    scene.animation.rig.workspaces.iter().find(|w| w.id == ws)
}

/// The commands of this file.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>, String> {
    match name {
        "operandi.rig.schematicFlow" => flow_command(e, a)?,
        "operandi.rig.schematicDisplay" => display_command(e, a)?,
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}
