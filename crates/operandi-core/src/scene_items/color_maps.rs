//! Colour maps (spec vertex-maps-2026-12-22/SPEC-COLOUR-MAPS.md, CLR-xx):
//! a named colour per point, with corner values where a polygon has its
//! own.
//!
//! - CLR-01 Two kinds, RGB and RGBA. Both live in
//!   `MeshAttributes::point_colors` / `corner_colors`; an RGB map stores
//!   alpha 1, and the names in `MeshAttributes::rgba_colors` are the RGBA
//!   ones, so every tool that carries colours carries both kinds.
//! - CLR-02 A new map is empty, or holds one colour on every point (Init
//!   Value).
//! - CLR-10 The picked colour maps are `Editor::picked_color_maps`; the
//!   first-picked is the one colour edits write (CLR-29b) and the views'
//!   Vertex Map style shows.
//! - CLR-30, 30a..30c Set Value ([`set_value`]).
//! - CLR-31 Clear and Paste are the Statistics commands
//!   (statistics_edit.rs).
use crate::statistics::MapKind;
use crate::{Command, Editor, Mesh, Mode, Result, Tool};
use glam::{DVec3, DVec4};
use std::collections::{BTreeMap, BTreeSet};

/// What a colour map stores (CLR-01).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorKind {
    Rgb,
    Rgba,
}
impl ColorKind {
    pub const ALL: [ColorKind; 2] = [ColorKind::Rgb, ColorKind::Rgba];
    /// The word scripts use (`vertMap.new type:rgb|rgba`).
    pub fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "rgb" => Some(Self::Rgb),
            "rgba" => Some(Self::Rgba),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Rgb => "RGB Map",
            Self::Rgba => "RGBA Map",
        }
    }
    /// How many values a point has.
    pub fn components(self) -> usize {
        match self {
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }
}

/// The grey Init Value starts from, as the colour field shows it, and the
/// name a new map starts with (CLR-03).
const START_GREY: f64 = 0.9;
pub const START_NAME: &str = "Color";

/// The colour Init Value starts from: `START_GREY`, stored linear, with
/// full alpha (CLR-03).
pub fn start_color() -> DVec4 {
    DVec3::splat(crate::colour_math::srgb_to_linear(START_GREY)).extend(1.)
}

/// Whether `mesh` has a colour map `name`, in either storage.
pub fn exists(mesh: &Mesh, name: &str) -> bool {
    let a = &mesh.attributes;
    a.point_colors.contains_key(name)
        || a.corner_colors.contains_key(name)
        || typed(mesh, name).is_some()
}

fn typed<'a>(mesh: &'a Mesh, name: &str) -> Option<&'a crate::TypedMap> {
    let t = mesh.attributes.typed_maps.get(name)?;
    (MapKind::of_typed(&t.kind) == MapKind::Color).then_some(t)
}

/// Whether colour map `name` is an imported typed map, which colour edits
/// can't write yet.
pub(crate) fn in_typed_storage(mesh: &Mesh, name: &str) -> bool {
    typed(mesh, name).is_some()
}

/// The kind of `mesh`'s colour map `name`, `None` when it has none. A map
/// from before kinds were kept is RGBA when any of its alphas isn't 1.
pub fn kind_of(mesh: &Mesh, name: &str) -> Option<ColorKind> {
    if !exists(mesh, name) {
        return None;
    }
    let a = &mesh.attributes;
    let own_alpha = |c: &DVec4| c.w != 1.;
    let rgba = a.rgba_colors.contains(name)
        || typed(mesh, name).is_some_and(|t| t.kind == "rgba4")
        || (a.point_colors.get(name)).is_some_and(|m| m.values().any(own_alpha))
        || (a.corner_colors.get(name))
            .is_some_and(|rows| rows.iter().flatten().flatten().any(own_alpha));
    Some(if rgba {
        ColorKind::Rgba
    } else {
        ColorKind::Rgb
    })
}

/// CLR-01/02: adds a colour map, empty or with `value` on every point. An
/// RGB map keeps alpha 1. Refuses a name the mesh already uses for a
/// colour map.
pub fn new_map(mesh: &mut Mesh, name: &str, kind: ColorKind, value: Option<DVec4>) -> Result<()> {
    if name.trim().is_empty() {
        return Err("A colour map needs a name".into());
    }
    if exists(mesh, name) {
        return Err(format!(
            "This mesh already has a colour map \u{201c}{name}\u{201d}"
        ));
    }
    if value.is_some_and(|v| !v.is_finite()) {
        return Err("The colour values must be numbers".into());
    }
    let values: BTreeMap<u32, DVec4> = match value {
        Some(v) => {
            let v = of_kind(v, kind);
            (0..mesh.vertices.len() as u32).map(|i| (i, v)).collect()
        }
        None => BTreeMap::new(),
    };
    let a = &mut *mesh.attributes;
    a.point_colors.insert(name.to_owned(), values);
    // A stale name from a map that is gone must not decide this one's kind.
    a.rgba_colors.remove(name);
    if kind == ColorKind::Rgba {
        a.rgba_colors.insert(name.to_owned());
    }
    Ok(())
}

/// `c` as a map of `kind` stores it: RGB keeps alpha 1.
pub(crate) fn of_kind(c: DVec4, kind: ColorKind) -> DVec4 {
    match kind {
        ColorKind::Rgb => c.truncate().extend(1.),
        ColorKind::Rgba => c,
    }
}

/// CLR-30: Set Value on the points `points` of map `name`: component
/// `component` (0 R, 1 G, 2 B, 3 A) becomes `value`; the others become 0
/// where the point had no value. CLR-30a: corners of those points that have
/// a value of their own get the component too.
pub fn set_value(
    mesh: &mut Mesh,
    name: &str,
    points: &[u32],
    component: usize,
    value: f64,
) -> Result<()> {
    let kind =
        kind_of(mesh, name).ok_or_else(|| format!("No colour map \u{201c}{name}\u{201d}"))?;
    if component >= kind.components() {
        return Err(match kind {
            ColorKind::Rgb => "The component is 0 (R), 1 (G) or 2 (B)".into(),
            ColorKind::Rgba => "The component is 0 (R), 1 (G), 2 (B) or 3 (A)".into(),
        });
    }
    if !value.is_finite() {
        return Err("The value must be a number".into());
    }
    if in_typed_storage(mesh, name) {
        return Err("This colour map's storage can't be edited yet".into());
    }
    let n = mesh.vertices.len();
    let a = &mut *mesh.attributes;
    let map = a.point_colors.entry(name.to_owned()).or_default();
    for &v in points.iter().filter(|&&v| (v as usize) < n) {
        let c = map.entry(v).or_insert(of_kind(DVec4::ZERO, kind));
        c[component] = value;
    }
    if let Some(rows) = a.corner_colors.get_mut(name) {
        let mut chosen = vec![false; n];
        for &v in points.iter().filter(|&&v| (v as usize) < n) {
            chosen[v as usize] = true;
        }
        for (face, row) in mesh.faces.iter().zip(rows) {
            for (&v, c) in face.vertices.iter().zip(row) {
                if let Some(c) = c.as_mut().filter(|_| chosen[v as usize]) {
                    c[component] = value;
                }
            }
        }
    }
    Ok(())
}

impl Editor {
    /// The colour-map commands; `Ok(Some(cmd))` hands any other command on.
    pub(crate) fn route_color_commands(&mut self, cmd: Command) -> Result<Option<Command>> {
        match cmd {
            Command::NewColorMap { name, kind, value } => {
                self.new_color_map(name, kind, value).map(|()| None)
            }
            Command::PickColorMaps(names) => self.pick_color_maps(names).map(|()| None),
            Command::SetColorMapValue { component, value } => {
                self.set_color_map_value(component, value).map(|()| None)
            }
            Command::EditColorMap(edit) => self.edit_picked_color_map(edit).map(|()| None),
            cmd => Ok(Some(cmd)),
        }
    }

    /// CLR-01/02: a colour map named `name` on every active mesh, which
    /// becomes the picked colour map; a used name is numbered (VML-21). One
    /// undo step.
    fn new_color_map(&mut self, name: String, kind: ColorKind, value: Option<DVec4>) -> Result<()> {
        self.require_idle()?;
        let name = name.trim().to_owned();
        let ids = self.scene.active_meshes();
        if ids.is_empty() {
            return Err("Select a mesh to add a colour map to".into());
        }
        let name = self.free_map_name(&ids, MapKind::Color, &name);
        let before = self.scene.clone();
        for id in ids {
            let Some(item) = self.scene.item_mut(id) else {
                continue;
            };
            if let Err(e) = new_map(&mut item.mesh, &name, kind, value) {
                self.scene = before;
                return Err(e);
            }
        }
        self.pick_color_maps(vec![name])?;
        self.record(format!("New {}", kind.label()), before);
        Ok(())
    }

    /// CLR-10: the picked colour maps, by name, so the pick carries to
    /// another mesh with a map of that name.
    fn pick_color_maps(&mut self, names: Vec<String>) -> Result<()> {
        if names.iter().any(|n| n.trim().is_empty()) {
            return Err("A colour map needs a name".into());
        }
        let mut unique: Vec<String> = Vec::with_capacity(names.len());
        for n in names {
            if !unique.contains(&n) {
                unique.push(n);
            }
        }
        // The Vertex Color tool's result so far stays in the map it was made
        // in, as a step; the tool then waits for a click on the new pick.
        let restart = unique.first() != self.picked_color_maps.first()
            && (self.session.live.as_ref())
                .is_some_and(|l| l.applied && l.tool == Tool::VertexColor);
        if restart {
            self.dispatch(Command::Drop)?;
        }
        self.color_map_shown = !unique.is_empty();
        self.picked_color_maps = unique;
        // No map to colour (none picked, or not on this mesh): the tool ends.
        if restart
            && self
                .scene
                .active()
                .is_some_and(|i| self.check_start_vertex_color(&i.mesh).is_ok())
        {
            self.dispatch(Command::Activate(Tool::VertexColor))?;
        }
        Ok(())
    }

    /// The colour map edits write and the views show: the first-picked one
    /// (CLR-29b).
    pub fn edit_color_map(&self) -> Option<&str> {
        self.picked_color_maps.first().map(String::as_str)
    }

    /// The points Set Value writes on mesh `id`: the current mode's selected
    /// points, or the points of its selected edges (CLR-30c) or polygons
    /// (CLR-30b); every point when nothing is selected on any mesh (CLR-30c).
    fn color_value_points(&self, id: u64) -> Vec<u32> {
        let selection = &self.scene.selection;
        let Some(item) = self.scene.item(id) else {
            return Vec::new();
        };
        if selection.component_count() == 0 {
            return (0..item.mesh.vertices.len() as u32).collect();
        }
        let points: BTreeSet<u32> = match selection.mode {
            Mode::Vertex => selection.vertices_of(id).iter().copied().collect(),
            Mode::Edge => (selection.edges_of(id).iter())
                .flat_map(|&(a, b)| [a, b])
                .collect(),
            Mode::Polygon => (selection.faces_of(id).iter())
                .filter_map(|&f| item.mesh.faces.get(f as usize))
                .flat_map(|face| face.vertices.iter().copied())
                .collect(),
            Mode::Item | Mode::Center | Mode::Pivot => BTreeSet::new(),
        };
        points.into_iter().collect()
    }

    /// CLR-30 Set Value on the picked colour map, on every active mesh that
    /// has it: the selection's points, or all with nothing selected. One
    /// step.
    fn set_color_map_value(&mut self, component: usize, value: f64) -> Result<()> {
        self.require_idle()?;
        let name = (self.edit_color_map().map(str::to_owned))
            .ok_or("Pick a colour map in the Vertex Maps list first")?;
        if !matches!(
            self.scene.selection.mode,
            Mode::Vertex | Mode::Edge | Mode::Polygon
        ) {
            return Err("Set Value works in Vertex, Edge or Polygon mode".into());
        }
        let before = self.scene.clone();
        let mut any = false;
        for id in self.scene.active_meshes() {
            let points = self.color_value_points(id);
            let Some(item) = self.scene.item_mut(id) else {
                continue;
            };
            if points.is_empty() || !exists(&item.mesh, &name) {
                continue;
            }
            if let Err(e) = set_value(&mut item.mesh, &name, &points, component, value) {
                self.scene = before;
                return Err(e);
            }
            any = true;
        }
        if !any {
            return Err("No selected mesh has the picked colour map".into());
        }
        self.record("Set Colour Value".into(), before);
        Ok(())
    }
}

/// The script lines for colour maps, `None` for any other line:
/// - `vertMap.new name type:rgb|rgba init:true color:"r g b [a]"`,
/// - `select.vertexMap name type:rgb|rgba mode:set|add|remove` (no
///   name picks none),
/// - `operandi.colorMap.setValue component value` (0 R, 1 G, 2 B, 3 A).
pub(crate) fn script_command(
    e: &Editor,
    name: &str,
    a: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<Command>> {
    use crate::command_exec::{opt_bool, opt_str, req_num, req_str};
    let kind =
        || -> Result<Option<ColorKind>> { Ok(opt_str(a, "type")?.and_then(ColorKind::parse)) };
    Ok(Some(match name {
        "vertMap.new" => {
            let Some(kind) = kind()? else {
                return Ok(None);
            };
            // CLR-02: Init Value off leaves the map empty.
            let color = opt_str(a, "color")?;
            let value = match (opt_bool(a, "init")?, color) {
                (Some(false), _) | (None, None) => None,
                (Some(true), None) => Some(start_color()),
                (_, Some(text)) => Some(parse_color(text, kind)?),
            };
            Command::NewColorMap {
                name: req_str(a, "name")?.to_owned(),
                kind,
                value,
            }
        }
        "select.vertexMap" => {
            if kind()?.is_none() {
                return Ok(None);
            }
            let map = opt_str(a, "name")?.map(str::to_owned);
            let mode = opt_str(a, "mode")?.unwrap_or("set").to_ascii_lowercase();
            let mut picked = e.picked_color_maps.clone();
            match (mode.as_str(), map) {
                ("set", Some(m)) => picked = vec![m],
                ("add", Some(m)) => picked.push(m),
                ("remove", Some(m)) => picked.retain(|p| *p != m),
                ("set" | "add" | "remove", None) => picked.clear(),
                _ => return Err("mode is set, add or remove".into()),
            }
            Command::PickColorMaps(picked)
        }
        "operandi.colorMap.setValue" => {
            let component = req_num(a, "component")?;
            if ![0., 1., 2., 3.].contains(&component) {
                return Err("component is 0 (R), 1 (G), 2 (B) or 3 (A)".into());
            }
            Command::SetColorMapValue {
                component: component as usize,
                value: req_num(a, "value")?,
            }
        }
        _ => return Ok(None),
    }))
}

/// `r g b` for an RGB map, `r g b` or `r g b a` for RGBA (alpha 1 unless
/// given, CLR-03).
fn parse_color(text: &str, kind: ColorKind) -> Result<DVec4> {
    let values: Vec<f64> = text
        .split([' ', ','])
        .filter(|w| !w.is_empty())
        .map(|w| w.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<_>>()
        .ok_or("color is numbers, e.g. {0.2 0.4 0.6}")?;
    match (kind, values.as_slice()) {
        (_, &[r, g, b]) => Ok(DVec4::new(r, g, b, 1.)),
        (ColorKind::Rgba, &[r, g, b, a]) => Ok(DVec4::new(r, g, b, a)),
        (ColorKind::Rgb, _) => Err("An RGB map's color is three numbers: r g b".into()),
        (ColorKind::Rgba, _) => Err("An RGBA map's color is three or four numbers: r g b a".into()),
    }
}
