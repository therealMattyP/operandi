//! A kit's manifest, `kit.toml` (kits plan K1; docs/KITS.md).
//!
//! A kit is a folder with a `kit.toml` at its top. The manifest says who
//! the kit is (its id, which is also its command namespace), which kit
//! contract it was written for ([`KIT_API_VERSION`]) and what it adds.
//! Contract version 1 adds file importers run by a helper program
//! ([`ImporterDecl`]). Version 2 adds commands made of command lines
//! (`kit_commands::CommandDecl`), a Python part ([`PythonDecl`]) with its
//! own commands ([`PythonCommandDecl`]) and mesh operations
//! ([`MeshOpDecl`]), UI described as data (Kits menu entries,
//! [`MenuDecl`], panels, [`PanelDecl`], and views, [`ViewDecl`]), and
//! declares what the kit reaches outside its folder ([`Permissions`]);
//! version 3 adds outside renderers run by a helper program
//! ([`RendererDecl`], `kit_render`) and Hydra plug-ins for the bundled
//! Hydra kit (`[hydra]`, `kit_hydra`); later versions add more kinds of
//! parts.
//!
//! The manifest is strict: an unknown field is refused, so a typo shows
//! up when the kit is loaded rather than as a part that silently does
//! nothing. An installed kit leaves out just the command, panel or other
//! interface part with the mistake (`kit_partial.rs`). A kit written for a newer contract is refused with a message
//! saying which Operandi it needs, never half-loaded.
use crate::Result;
use crate::kits::kit_command_needs::Needs;
use crate::kits::kit_commands::Effect;
use crate::kits::kit_partial::Partial;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path};
use std::sync::OnceLock;

/// The kit contract this build speaks. A kit names the version it was
/// written for in `api_version`; one newer than this is refused.
///
/// Bump it only when a manifest field or the helper protocol changes
/// meaning (adding an optional field doesn't). Version 1: `[kit]` and
/// `[[importer]]`, helper protocol 1 (docs/KITS.md). Version 2 adds
/// `[[command]]` (`kit_commands`), `[python]` with `[[python.command]]`,
/// `[[meshop]]`, `[permissions]`, menus, panels and views; version 3 adds
/// `[[renderer]]` and helper protocol 2 (`kit_render`,
/// docs/RENDER_SNAPSHOT.md). API 1 and 2 kits load as before.
pub const KIT_API_VERSION: u32 = 3;

/// The Operandi release this build is, which a kit's `min_operandi` is
/// checked against. The app sets its own version at startup
/// ([`set_operandi_version`]); core on its own (tests, tools) uses the core
/// crate's version.
static OPERANDI_VERSION: OnceLock<String> = OnceLock::new();

/// Tell kit checks which Operandi release is running (the app's version,
/// once, at startup). Later calls are ignored.
pub fn set_operandi_version(version: &str) {
    let _ = OPERANDI_VERSION.set(version.to_owned());
}

/// The Operandi release kits are checked against.
pub fn operandi_version() -> &'static str {
    OPERANDI_VERSION
        .get()
        .map_or(env!("CARGO_PKG_VERSION"), String::as_str)
}

/// A release version's numbers (`0.2.0` -> [0, 2, 0]); a pre-release or
/// build suffix (`-dev`, `+abc`) is ignored. None when it isn't one.
pub fn release_numbers(version: &str) -> Option<Vec<u64>> {
    let core = version.trim().split(['-', '+']).next()?;
    core.split('.').map(|n| n.parse().ok()).collect()
}

/// Whether release `have` is `need` or later (missing numbers count as 0).
fn at_least(have: &[u64], need: &[u64]) -> bool {
    let len = have.len().max(need.len());
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..len)
        .map(|i| at(have, i).cmp(&at(need, i)))
        .find(|o| o.is_ne())
        .is_none_or(std::cmp::Ordering::is_gt)
}

/// The first kit API with `[[renderer]]`.
pub const RENDERER_API: u32 = 3;

/// The manifest's file name, at the top of the kit's folder.
pub const MANIFEST_FILE: &str = "kit.toml";

/// Longest kit id: it is also a command namespace.
const MAX_ID_LEN: usize = 32;

/// Formats a helper may hand back: built-in readers whose files carry
/// their own units (OBJ and STL don't, so the user's File I/O units would
/// rescale them).
pub const HELPER_OUTPUTS: [&str; 8] = ["glb", "gltf", "ply", "fbx", "usd", "usda", "usdc", "usdz"];

/// Platform keys a `[importer.helper]` table may use, as
/// `<os>-<arch>` from Rust's `std::env::consts`, plus `any` for a helper
/// that runs everywhere (a script with a `#!` line).
pub const PLATFORMS: [&str; 7] = [
    "any",
    "linux-aarch64",
    "linux-x86_64",
    "macos-aarch64",
    "macos-x86_64",
    "windows-aarch64",
    "windows-x86_64",
];

/// This machine's platform key (`macos-aarch64`).
pub fn this_platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// A parsed, checked `kit.toml`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KitManifest {
    pub kit: KitInfo,
    /// File types the kit can import (`[[importer]]` tables).
    #[serde(default, rename = "importer")]
    pub importers: Vec<ImporterDecl>,
    /// Commands the kit adds (`[[command]]` tables, kit API 2).
    #[serde(default, rename = "command")]
    pub commands: Vec<crate::kit_commands::CommandDecl>,
    /// The kit's Python part (API 2).
    #[serde(default)]
    pub python: Option<PythonDecl>,
    /// What the kit reaches outside its folder (API 2).
    #[serde(default)]
    pub permissions: Permissions,
    /// Mesh operations the Python part computes (`[[meshop]]`, API 2).
    #[serde(default, rename = "meshop")]
    pub meshops: Vec<MeshOpDecl>,
    /// Entries in the Kits menu (`[[menu]]`, API 2).
    #[serde(default, rename = "menu")]
    pub menus: Vec<MenuDecl>,
    /// Panels described as forms (`[[panel]]`, API 2; KIT-4).
    #[serde(default, rename = "panel")]
    pub panels: Vec<PanelDecl>,
    /// Views a layout slot can show (`[[view]]`, API 2; KIT-4): a picture
    /// the kit's outside program writes, drawn by Operandi.
    #[serde(default, rename = "view")]
    pub views: Vec<ViewDecl>,
    /// Outside renderers the kit adds (`[[renderer]]` tables, kit API 3).
    #[serde(default, rename = "renderer")]
    pub renderers: Vec<RendererDecl>,
    /// Hydra render-delegate plug-ins for the bundled Hydra kit's helper
    /// (`[hydra]`, kit API 3; `kit_hydra`).
    #[serde(default)]
    pub hydra: Option<crate::kits::kit_hydra::HydraDecl>,
    /// Item kinds the kit adds (`[[item]]`, kit API 3; `kit_items`).
    #[serde(default, rename = "item")]
    pub items: Vec<ItemKindDecl>,
    /// Material kinds the kit adds to the Shader Tree (`[[material]]`,
    /// kit API 3; `kit_materials`).
    #[serde(default, rename = "material")]
    pub materials: Vec<MaterialKindDecl>,
    /// Forms the kit adds to Operandi's menus, toolbox, toolbars and pies
    /// (`[[form]]`, API 2; `kit_interface`).
    #[serde(default, rename = "form")]
    pub forms: Vec<crate::kits::kit_interface::FormDecl>,
    /// Keys for command lines (`[[keymap]]`, API 2; `kit_interface`).
    #[serde(default, rename = "keymap")]
    pub keymaps: Vec<crate::kits::kit_interface::KeymapDecl>,
    /// Sections in an item's or a tool's Properties (`[[properties]]`,
    /// API 2; `kit_properties`).
    #[serde(default)]
    pub properties: Vec<crate::kits::kit_properties::SectionDecl>,
    /// The kit's page in the Preferences window (`[[setting]]`, API 2;
    /// `kit_setting_rows`).
    #[serde(default, rename = "setting")]
    pub settings: Vec<crate::kits::kit_setting_rows::SettingDecl>,
}

/// One `[[material]]`: a material kind a kit's renderer draws (an Octane
/// material): a name, a label, the stand-in colour Cycles shows and its
/// values (`[[material.field]]`). `operandi.shader.create <kit>.<name>` adds one.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialKindDecl {
    /// lowerCamelCase letters and digits (`universal`).
    pub name: String,
    pub label: String,
    /// The kind's data version, saved on its layers (default 1).
    #[serde(default = "default_item_version")]
    pub version: u32,
    /// The stand-in Diffuse Color, linear RGB 0-1 (default mid grey).
    #[serde(default = "default_material_color")]
    pub color: [f64; 3],
    /// Its values, in Properties order.
    #[serde(default, rename = "field")]
    pub fields: Vec<MeshOpField>,
    /// Makes it a choice of the Material's **Shading Model** while the scene
    /// uses this renderer of the kit (`<kit id>.<renderer>`), instead of an
    /// Add Layer entry. The Material keeps its own settings: the renderer
    /// gets them as OpenPBR inputs with these values, and every other
    /// renderer shades them as Principled.
    #[serde(default)]
    pub renderer: Option<String>,
    /// With `renderer`: Material rows this shader doesn't use, hidden while
    /// it is chosen (`Refraction Roughness`).
    #[serde(default)]
    pub unused: Vec<String>,
    /// Makes it a **node kind** (NG-21c, #1412): a Shader Tree item that
    /// doesn't shade on its own (an Octane texture). Its output, of this
    /// kit port type (`<kit id>.<name>`), wires into other kit layers'
    /// ports on the material board.
    #[serde(default)]
    pub output: Option<String>,
}

fn default_material_color() -> [f64; 3] {
    [0.5; 3]
}

/// One `[[item]]`: an item kind (an Octane light, a proxy): a name, a
/// label, the box it draws as and its values (`[[item.field]]`, the
/// `[[meshop.field]]` kinds). `item.create <kit>.<name>` adds one.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemKindDecl {
    /// lowerCamelCase letters and digits (`light`).
    pub name: String,
    pub label: String,
    /// The kind's data version, saved on its items (default 1).
    #[serde(default = "default_item_version")]
    pub version: u32,
    /// The box it draws as, centred on its origin (default 1 m cube).
    #[serde(default = "default_item_size")]
    pub size: [f64; 3],
    /// Its values, in Properties order.
    #[serde(default, rename = "field")]
    pub fields: Vec<MeshOpField>,
    /// The worker callback that draws the item in the viewport (API 4
    /// only): lines, rings, points, polylines and labels in place of its
    /// box (`kit_items`, "Item drawings").
    #[serde(default)]
    pub draw: Option<String>,
    /// The drawing changes with the scene time, so the host asks again when
    /// the frame changes. Without it, scrubbing never calls the kit.
    #[serde(default)]
    pub draw_time: bool,
    /// Other items the drawing is made from (`"children"`: every item
    /// below it; `"links"`: the items its `item` and `items` fields name). Their values,
    /// placement and mesh revisions come in the draw arguments, and the
    /// host asks again when one changes, undo included.
    #[serde(default)]
    pub draw_inputs: Vec<DrawInput>,
}

/// One kind of item a drawing reads (`[[item]] draw_inputs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawInput {
    /// Every item below the drawn one, however deep.
    Children,
    /// The items its `item` and `items` fields name.
    Links,
}

#[cfg(test)]
mod draw_input_tests {
    use super::*;

    #[test]
    fn draw_inputs_read_as_words_and_refuse_others() {
        let decl: ItemKindDecl = toml::from_str(
            "name = \"tree\"\nlabel = \"Tree\"\ndraw = \"draw\"\ndraw_inputs = [\"children\", \"links\"]",
        )
        .unwrap();
        assert_eq!(decl.draw_inputs, [DrawInput::Children, DrawInput::Links]);
        assert!(
            toml::from_str::<ItemKindDecl>(
                "name = \"t\"\nlabel = \"T\"\ndraw_inputs = [\"parents\"]"
            )
            .is_err()
        );
    }
}

fn default_item_version() -> u32 {
    1
}

fn default_item_size() -> [f64; 3] {
    [1.0; 3]
}

/// The largest side a kit item's box may have, metres (the scene's
/// coordinate range, `KitItem::validate`).
const MAX_ITEM_SIZE: f64 = 1e6;

/// One `[[view]]`: a view-area kind (the content arrow lists it, layouts
/// keep it) that shows the picture in `image` with zoom and pan, the
/// values of `info` under it, an optional render region and buttons. The
/// kit names files; Operandi draws (KIT-4).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewDecl {
    /// lowerCamelCase letters and digits; the view's full id is
    /// `<kit id>.<id>`.
    pub id: String,
    /// The tab's title and the content arrow's entry (`Octane Render`).
    pub label: String,
    /// The picture, as a `[[panel.image]]` path. A view with a `stack`
    /// may leave it out.
    #[serde(default)]
    pub image: String,
    /// A JSON file of rows and columns the view draws as a layer stack
    /// with tabs and a timeline track per row, like a compositor's
    /// (docs/KITS.md, "Stack views"), in place of the picture.
    #[serde(default)]
    pub stack: Option<String>,
    /// A JSON file whose values the view shows in a line under the
    /// picture, in the same folders.
    #[serde(default)]
    pub info: Option<String>,
    /// Which values of `info`, as dotted keys (`stats.renderTime`), each
    /// with its label: `[["Samples", "spp"], ...]`.
    #[serde(default)]
    pub info_keys: Vec<[String; 2]>,
    /// A kit command taking `x0 y0 x1 y1` (0..1 of the picture, from its
    /// top left): dragging a rectangle in Region mode runs it; Clear Region
    /// runs it with none.
    #[serde(default)]
    pub region: Option<String>,
    /// Buttons over the picture.
    #[serde(default, rename = "button")]
    pub buttons: Vec<PanelButton>,
    /// Drop-downs in the tool row, after the buttons.
    #[serde(default, rename = "choice")]
    pub choices: Vec<ViewChoice>,
    /// The view's settings (its drop-downs, Fit, 100%, To Render Window and
    /// Region) go in a row under the picture, leaving the top row to the
    /// buttons (Leo, 2026-12-10: the Octane view's top row was too long).
    #[serde(default)]
    pub settings_below: bool,
    /// The picture shows what the active 3D view sees (a renderer that
    /// follows the view, such as the Octane bridge): the 3D view's own
    /// navigation drags (Alt+drag and the rest of the user's preset)
    /// orbit, pan and zoom that view from the picture too, and the
    /// renderer follows.
    #[serde(default)]
    pub navigate: bool,
    /// A shared frame file (docs/KITS.md, "Shared frames"), as an `image`
    /// path: a renderer writes each frame into it in place and the view
    /// samples only what it shows, so even 8K frames stay smooth. The view
    /// shows `image` while the file has no frame, or `shared_on` is false.
    #[serde(default)]
    pub shared: Option<String>,
    /// A dotted key of `info`: the shared frame is shown only while it is
    /// true (the kit says the frame belongs to the scene shown).
    #[serde(default)]
    pub shared_on: Option<String>,
}

/// The top-level menu kit entries go in. A `[[menu]]` path starting with
/// it, or with no top menu at all, lands there.
pub const KITS_MENU: &str = "Kits";

/// Operandi's own top-level menus: kit API 2 doesn't add to them (a kit's
/// entries go in the Kits menu), so a path starting with one is refused
/// rather than quietly moved.
const BUILT_IN_MENUS: [&str; 14] = [
    "File", "Edit", "Select", "Item", "Geometry", "Texture", "Tools", "View", "Layout", "Animate",
    "Render", "Window", "System", "Help",
];

/// One `[[menu]]`: an entry in the Kits menu running a command line
/// (`Kits > Plasticity > Live Link`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuDecl {
    /// Submenus and the entry's label, split by `/`
    /// (`Kits/Plasticity/Live Link`; the leading `Kits/` may be left out).
    pub path: String,
    /// The line it runs: one of the kit's own commands or an Operandi
    /// command, with arguments (`plasticity_link.liveLink on:true`).
    pub command: String,
    /// A suggested key in the Input Map's words (`Ctrl+Shift+L`). Shown
    /// on the entry; the person binds it in the Input Map.
    #[serde(default)]
    pub key: Option<String>,
    /// A separator above the entry.
    #[serde(default)]
    pub separator_before: bool,
}

impl MenuDecl {
    /// The submenus under the Kits menu, then the entry's label.
    pub fn segments(&self) -> Vec<&str> {
        let mut parts: Vec<&str> = self.path.split('/').map(str::trim).collect();
        if parts.len() > 1 && parts[0] == KITS_MENU {
            parts.remove(0);
        }
        parts
    }
}

/// One `[[panel]]`: a form the app draws for the kit (KIT-4: kits
/// describe forms, never pixels). Listed under Layout > Windows/Palettes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelDecl {
    /// lowerCamelCase letters and digits (`link`); the panel's full id is
    /// `<kit id>.<id>`.
    pub id: String,
    /// The window's title.
    pub label: String,
    /// A status line at the top, with this text until the kit sets
    /// another (`operandi.panel_set(panel, "status", text)`).
    #[serde(default)]
    pub status: Option<String>,
    /// Its values, top to bottom.
    #[serde(default, rename = "field")]
    pub fields: Vec<PanelField>,
    /// Buttons under the values.
    #[serde(default, rename = "button")]
    pub buttons: Vec<PanelButton>,
    /// Pictures under the buttons, each read from a file the kit (or the
    /// program it talks to) writes: a renderer's current frame. The app
    /// draws the file and loads it again when it changes; the kit never
    /// draws pixels itself (KIT-4).
    #[serde(default, rename = "image")]
    pub images: Vec<PanelImage>,
    /// The order of the sections its values and buttons name
    /// (`sections = ["Connection", "Import"]`); every named section must be
    /// listed. Left out: the order values, then buttons, first name them.
    #[serde(default)]
    pub sections: Vec<String>,
}

/// One `[[panel.image]]`: the picture in `path`, which starts with one of
/// [`FOLDER_ROOTS`] and lies in a `[permissions] folders` entry
/// (`{cache}/OctaneRender/qkLiveBridge/out/frame.png`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelImage {
    pub path: String,
    /// A caption above the picture.
    #[serde(default)]
    pub label: Option<String>,
}

/// The folder a `[permissions] folders` entry or a `[[panel.image]]` path
/// names on this computer: `{home}` the home folder, `{cache}` the
/// system's cache folder (`~/Library/Caches` on macOS), `{data}` the
/// application data folder (`~/Library/Application Support`),
/// `{documents}` `~/Documents`, `{temp}` the temp folder. `None` for a
/// path that doesn't start with one of them or when there is no home.
pub fn expand_folder(entry: &str) -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let home = || env("HOME").or_else(|| env("USERPROFILE"));
    let (root, rest) = FOLDER_ROOTS
        .iter()
        .find_map(|r| entry.strip_prefix(r).map(|rest| (*r, rest)))?;
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    if !rest.is_empty() && check_inside(rest).is_err() {
        return None;
    }
    let base = match root {
        "{home}" => home()?,
        "{temp}" => std::env::temp_dir(),
        "{documents}" => home()?.join("Documents"),
        "{cache}" if cfg!(target_os = "macos") => home()?.join("Library/Caches"),
        "{cache}" if cfg!(windows) => env("LOCALAPPDATA").or_else(home)?,
        "{cache}" => env("XDG_CACHE_HOME").or_else(|| home().map(|h| h.join(".cache")))?,
        "{data}" if cfg!(target_os = "macos") => home()?.join("Library/Application Support"),
        "{data}" if cfg!(windows) => env("APPDATA").or_else(home)?,
        "{data}" => env("XDG_DATA_HOME").or_else(|| home().map(|h| h.join(".local/share")))?,
        _ => return None,
    };
    Some(if rest.is_empty() {
        base
    } else {
        base.join(rest)
    })
}

/// One `[[panel.button]]`: runs `command`, adding the panel's values for
/// the arguments that command takes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelButton {
    pub label: String,
    pub command: String,
    /// Panels: a built-in icon drawn before the label, by its slug
    /// (`edge-bevel`, the names the icon grid shows; UIC-314); an unknown
    /// slug shows the label alone. Views: a `.svg` or `.png` file inside
    /// the kit folder (`icons/live.svg`); the button then shows only the
    /// picture, with the label as its tooltip.
    #[serde(default)]
    pub icon: Option<String>,
    /// Panels: the foldable section it sits in, as for a panel value
    /// ([`PanelField::section`]); under that section's values.
    #[serde(default)]
    pub section: Option<String>,
    /// Views only: a pick button. Pressed, it stays down, and a click on
    /// the picture runs `command` with `x:` and `y:` (0..1 of the picture
    /// from its top left) instead of panning.
    #[serde(default)]
    pub pick: bool,
    /// Views only: a dotted key of the view's info file; the button shows
    /// pressed while that value is true (Live on, render paused).
    #[serde(default)]
    pub on: Option<String>,
    /// Panels only: the panel applies itself. The button isn't shown; it
    /// runs whenever one of the panel's values changed (once the pointer
    /// is let go, so a dragged number runs it once).
    #[serde(default)]
    pub auto: bool,
}

/// One `[[view.choice]]`: a drop-down in a view's tool row. Picking an
/// entry runs `command` with `value:` and the entry's value.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewChoice {
    /// Its tooltip.
    pub label: String,
    pub command: String,
    /// Fixed entries, `[label, value]` each.
    #[serde(default)]
    pub items: Vec<[String; 2]>,
    /// Or entries the kit writes: a JSON file `{"items": [{"label",
    /// "value"}], "current": value}` in the declared folders, read again
    /// when it changes (a renderer's list of passes).
    #[serde(default)]
    pub file: Option<String>,
    /// With fixed items: a dotted key of the view's info file holding the
    /// current value.
    #[serde(default)]
    pub current: Option<String>,
    /// A row of buttons, one per entry, instead of a drop-down (a
    /// renderer's passes, as Octane Standalone lists them under its
    /// picture); the current one is drawn pressed.
    #[serde(default)]
    pub tabs: bool,
}

/// The panel value key the status line answers to.
pub const PANEL_STATUS: &str = "status";

/// One `[[meshop]]`: an op type in the Mesh Stack, type id
/// `<kit id>.<name>.item`, computed by the Python part's function
/// `function(mesh, values, time)` (kit_meshop.rs).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshOpDecl {
    /// lowerCamelCase letters and digits (`cable`).
    pub name: String,
    pub label: String,
    /// The Add Operator folder, subfolders split by `/` (default `Kits`).
    #[serde(default = "default_meshop_folder")]
    pub folder: String,
    /// The module's function (default: the name).
    #[serde(default)]
    pub function: Option<String>,
    /// It has a Selection input (polygons).
    #[serde(default)]
    pub selection: bool,
    /// Its result depends on the scene time.
    #[serde(default)]
    pub time: bool,
    /// How much of the mesh the function gets (API 1 to 3). Without it,
    /// the points and polygons alone.
    #[serde(default)]
    pub data: Option<MeshOpData>,
    /// Its values, in Properties order.
    #[serde(default, rename = "field")]
    pub fields: Vec<MeshOpField>,
}

/// `data = "full"`: the function gets an `operandi.Mesh` with every map,
/// and what it leaves alone stays (mesh_packet.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MeshOpData {
    Full,
}

pub(crate) fn check_meshop_decls<'a>(
    decls: impl IntoIterator<Item = &'a MeshOpDecl>,
) -> Result<()> {
    let mut op_names = std::collections::BTreeSet::new();
    for op in decls {
        let shaped = !op.name.is_empty()
            && op.name.len() <= MAX_ID_LEN
            && op.name.starts_with(|ch: char| ch.is_ascii_lowercase())
            && op.name.chars().all(|ch| ch.is_ascii_alphanumeric());
        if !shaped {
            return Err(format!(
                "Mesh operation \"{}\" must be 1 to {MAX_ID_LEN} letters and digits, starting lower case",
                op.name
            ));
        }
        if !op_names.insert(op.name.as_str()) {
            return Err(format!("Mesh operation {} is listed twice", op.name));
        }
        if op.label.trim().is_empty() || op.folder.trim().is_empty() {
            return Err(format!(
                "Mesh operation {} needs a label and a folder",
                op.name
            ));
        }
        if let Some(f) = &op.function
            && (f.is_empty() || !f.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        {
            return Err(format!(
                "Mesh operation {}: function \"{f}\" isn't a Python name",
                op.name
            ));
        }
        check_fields(
            &format!("Mesh operation {}", op.name),
            &op.fields,
            &FIELD_KINDS,
        )?;
    }
    Ok(())
}

/// The default of settings that are on unless a kit says otherwise.
fn yes() -> bool {
    true
}

fn default_meshop_folder() -> String {
    "Kits".into()
}

/// `[python]`: the kit's Python part, run on Operandi's Python thread
/// once the kit is on. Operandi puts `<kit>/<path>` on `sys.path`, imports
/// the module named like the kit's id and calls its `start(kit)`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PythonDecl {
    /// The folder inside the kit that holds the module (`python`).
    #[serde(default = "default_python_path")]
    pub path: String,
    /// Commands the module answers (`[[python.command]]`).
    #[serde(default, rename = "command")]
    pub commands: Vec<PythonCommandDecl>,
}

fn default_python_path() -> String {
    "python".into()
}

/// One `[[python.command]]`: `<kit id>.<name>`, answered by the Python
/// part's function of that name.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PythonCommandDecl {
    /// lowerCamelCase letters and digits (`liveLink`).
    pub name: String,
    /// What menus and the kit's panel show (`Live Link`).
    pub label: String,
    #[serde(default)]
    pub description: String,
    /// The arguments it takes, as `name:value` words (`["mode"]`).
    #[serde(default)]
    pub args: Vec<String>,
    /// What its function returns is the command's answer: a script that
    /// runs it waits for it. Without it the returned value is dropped and
    /// the command runs after the script, as it always has.
    #[serde(default)]
    pub answers: bool,
    /// `edit` when left out. `query` answers and changes nothing: a change
    /// it tries is refused, so it never adds an undo step.
    #[serde(default)]
    pub effect: Option<Effect>,
    /// When it can run; its buttons are grey otherwise.
    #[serde(default)]
    pub needs: Needs,
}

impl PythonCommandDecl {
    pub fn is_query(&self) -> bool {
        self.effect == Some(Effect::Query)
    }

    /// Its function's value reaches who ran it.
    pub fn answers(&self) -> bool {
        self.answers || self.is_query()
    }
}

/// `[permissions]`: what the kit says it reaches outside its folder.
/// Shown when it is turned on (the user's trust step). Python isn't
/// sandboxed: this is the kit's promise, which the user weighs.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Permissions {
    /// Programs on this computer it talks to, as `localhost:<port>`.
    /// Kit API 2 allows only this machine.
    pub network: Vec<String>,
    /// Folders outside the kit it reads and writes, starting with one of
    /// [`FOLDER_ROOTS`] (`{cache}/OctaneRender/bridge`).
    pub folders: Vec<String>,
    /// Programs on this computer it starts, by name (`Octane Standalone`):
    /// shown in the trust step like the rest.
    pub programs: Vec<String>,
}

/// Where a `[permissions] folders` entry may start.
pub const FOLDER_ROOTS: [&str; 5] = ["{cache}", "{data}", "{documents}", "{home}", "{temp}"];

/// Local hosts a `[permissions] network` entry may name.
const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

impl Permissions {
    pub fn is_empty(&self) -> bool {
        self.network.is_empty() && self.folders.is_empty() && self.programs.is_empty()
    }
    /// One line for the trust step and the kit list.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if !self.network.is_empty() {
            parts.push(format!("connects to {}", self.network.join(", ")));
        }
        if !self.folders.is_empty() {
            parts.push(format!("uses the folders {}", self.folders.join(", ")));
        }
        if !self.programs.is_empty() {
            parts.push(format!("starts {}", self.programs.join(", ")));
        }
        parts.join("; ")
    }
    fn check(&self) -> Result<()> {
        for entry in &self.network {
            let (host, port) = entry
                .rsplit_once(':')
                .ok_or(format!("Network \"{entry}\" must be host:port"))?;
            if !LOCAL_HOSTS.contains(&host) {
                return Err(format!(
                    "Network \"{entry}\": kit API 2 allows only this computer ({})",
                    LOCAL_HOSTS.join(", ")
                ));
            }
            if port.parse::<u16>().map_or(true, |p| p == 0) {
                return Err(format!("Network \"{entry}\" needs a port 1 to 65535"));
            }
        }
        for name in &self.programs {
            if name.trim().is_empty() || name.chars().any(char::is_control) {
                return Err("A program in [permissions] programs needs a name".into());
            }
        }
        for entry in &self.folders {
            let rest = FOLDER_ROOTS
                .iter()
                .find_map(|r| entry.strip_prefix(r))
                .ok_or(format!(
                    "Folder \"{entry}\" must start with one of {}",
                    FOLDER_ROOTS.join(", ")
                ))?;
            let rest = rest.strip_prefix('/').unwrap_or(rest);
            if !rest.is_empty() {
                check_inside(rest).map_err(|_| {
                    format!("Folder \"{entry}\" must use / between folders and no ..")
                })?;
            }
        }
        Ok(())
    }
}

/// One `[[panel.field]]`: a value and how the panel shows it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelField {
    /// Its name, also the argument it fills on a button's command (`first`).
    pub key: String,
    pub label: String,
    /// One of [`PANEL_FIELD_KINDS`].
    pub kind: String,
    /// The default; the kind's own default when left out.
    #[serde(default)]
    pub default: Option<toml::Value>,
    /// `count`: the range (default 0 to 1000).
    #[serde(default)]
    pub min: Option<u32>,
    #[serde(default)]
    pub max: Option<u32>,
    /// `choice`: the names (the value is the index). The kit may change
    /// them while it runs (`<key>.choices`, kit_panel.rs).
    #[serde(default)]
    pub choices: Vec<String>,
    /// `file`: the extensions the Browse… panel offers (`["exr", "png"]`);
    /// none offers every file.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// `file`: Browse… asks for a folder instead of a file.
    #[serde(default)]
    pub folder: bool,
    /// `file`: Browse… asks where to save (a new file) instead of for an
    /// existing one.
    #[serde(default)]
    pub save: bool,
    /// The foldable section the value sits in (`Connection`). Values and
    /// buttons without one come first, with no bar.
    #[serde(default)]
    pub section: Option<String>,
    /// Whether the value comes back after a restart (kit_panel.rs
    /// `kept_values`). `false` for a password, or a value that only means
    /// something while the kit runs.
    #[serde(default = "yes")]
    pub remember: bool,
}

/// What a `[[panel.field]]` kind may be.
pub const PANEL_FIELD_KINDS: [&str; 9] = [
    "distance", "angle", "percent", "number", "count", "choice", "check", "text", "file",
];

/// Whether a panel field of `kind` holds text: `text`, or `file` (a path,
/// with a Browse… button).
pub fn is_text_kind(kind: &str) -> bool {
    matches!(kind, "text" | "file")
}

/// Longest panel id.
const MAX_PANEL_ID: usize = 32;

/// The `[kit]` table.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KitInfo {
    /// Lower-case letters, digits and `_`, starting with a letter
    /// (`step_import`). It is the kit's command namespace and the folder
    /// it installs into, and scenes name it in kit items.
    pub id: String,
    /// The name people see (`STEP Import`).
    pub name: String,
    /// The kit's own version, shown in the kit list (`0.3.1`).
    pub version: String,
    /// The kit contract it was written for ([`KIT_API_VERSION`]).
    pub api_version: u32,
    /// An SPDX licence expression (`GPL-3.0-or-later`). A helper program
    /// may use any licence; see docs/KITS.md.
    pub licence: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub homepage: Option<String>,
    /// Public GitHub owner/repository for user-requested renderer kit updates.
    #[serde(default)]
    pub update_repo: Option<String>,
    /// A known issue people should hear about before they turn the kit
    /// on (`3Delight currently renders materials too shiny ...`): one or
    /// two sentences the install and turn-on dialogs show. Optional, so
    /// kits without it load unchanged; no new kit API.
    #[serde(default)]
    pub notice: Option<String>,
    /// The oldest Operandi release the kit works with (`0.2.0`); an older
    /// Operandi refuses it with "needs Operandi 0.2.0 or newer". For
    /// features that came without a new kit API.
    #[serde(default)]
    pub min_operandi: Option<String>,
}

impl KitInfo {
    pub(super) fn check_metadata(&self) -> Result<()> {
        check_id(&self.id)?;
        if let Some(repo) = &self.update_repo {
            super::kit_get::updates::check_repo(repo)?;
        }
        if self.api_version == 0 {
            return Err("api_version starts at 1".into());
        }
        for (field, value) in [
            ("name", &self.name),
            ("version", &self.version),
            ("licence", &self.licence),
        ] {
            if value.trim().is_empty() {
                return Err(format!("[kit] needs a {field}"));
            }
        }
        Ok(())
    }
}

/// One `[[importer]]`: a file type the kit's helper program turns into a
/// file Operandi reads itself.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImporterDecl {
    /// What the file type is called in the Import dialog (`STEP files`).
    pub label: String,
    /// Extensions without the dot, lower case (`["step", "stp"]`).
    pub extensions: Vec<String>,
    /// What the helper writes: one of [`HELPER_OUTPUTS`].
    pub output: String,
    /// Seconds before a helper that hasn't finished is stopped.
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    /// The helper program per platform ([`PLATFORMS`]), as a path inside
    /// the kit folder (`bin/macos-aarch64/step-helper`).
    pub helper: BTreeMap<String, String>,
    /// `[[importer.option]]`: values File > Import asks for in a dialog
    /// before the helper runs, written the way `[[meshop.field]]` is
    /// (kinds [`OPTION_KINDS`]). The helper reads them from the JSON file
    /// named by `OPERANDI_KIT_OPTIONS` (kit_import.rs).
    #[serde(default, rename = "option")]
    pub options: Vec<MeshOpField>,
    /// `structure = true`: the helper also answers `structure <in>
    /// <out.json>` with the file's tree, and File > Import lets the person
    /// pick parts before importing (kit_structure.rs).
    #[serde(default)]
    pub structure: bool,
    /// `structure_option = "<key>"`: the Import Structure panel opens only
    /// when that `check` option is on or that `choice` option isn't at
    /// its first entry; otherwise File > Import imports straight away.
    /// Needs `structure = true`. Without it the panel always opens.
    #[serde(default)]
    pub structure_option: Option<String>,
}

/// What an `[[importer.option]]` kind may be: the `[[meshop.field]]`
/// kinds without the item links (there's no scene to pick from yet).
pub const OPTION_KINDS: [&str; 8] = [
    "distance", "angle", "percent", "number", "count", "choice", "check", "text",
];

fn default_timeout() -> u64 {
    600
}

/// One `[[renderer]]` (kit API 3): an outside renderer the kit's helper
/// program runs, one process per frame, reading a render snapshot
/// (docs/RENDER_SNAPSHOT.md) and writing pictures back (`kit_render`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RendererDecl {
    /// Its id within the kit, shaped like a kit id; the full id is
    /// `<kit id>.<name>` (`moonray.moonray`).
    pub name: String,
    /// What the Render item's Renderer choice shows (`MoonRay`).
    pub label: String,
    /// The scene form the helper reads: only `ors` (the default) so far;
    /// `usd` is reserved.
    #[serde(default = "default_snapshot")]
    pub snapshot: String,
    /// The outputs it can make, from [`crate::render_snapshot::OUTPUT_NAMES`];
    /// `combined` is always implied.
    #[serde(default = "default_outputs")]
    pub outputs: Vec<String>,
    /// Seconds one frame may take before the helper is stopped.
    #[serde(default = "default_render_timeout")]
    pub timeout_seconds: u64,
    /// Seconds a cancelled helper gets to write what it has and exit.
    #[serde(default = "default_cancel_grace")]
    pub cancel_grace_seconds: u64,
    /// The helper lists its renderers itself (`<helper> list`,
    /// `kit_render::discover`): each one it lists becomes a Renderer
    /// entry, with the settings and outputs it declares. This entry's
    /// own name, label and outputs stand in when the list can't be read.
    #[serde(default)]
    pub discover: bool,
    /// The helper also runs live sessions (`<helper> live <folder>`,
    /// `kit_live`), so the Preview window can draw with this renderer
    /// rather than Cycles.
    #[serde(default)]
    pub live: bool,
    /// One of the kit's `[[python.command]]`s, run for each frame in place
    /// of a helper program (`kit_render_job`).
    #[serde(default)]
    pub command: Option<String>,
    /// Another of them, which draws the Preview window live, in place of a
    /// helper with `live = true` (`kit_live_command`).
    #[serde(default)]
    pub live_command: Option<String>,
    /// Its settings (`[[renderer.setting]]`), with the fields a helper's
    /// `list` gives them. What a `discover` helper lists wins.
    #[serde(default, rename = "setting")]
    pub settings: Vec<toml::Value>,
    /// Buttons among them (`[[renderer.button]]`), likewise.
    #[serde(default, rename = "button")]
    pub buttons: Vec<crate::kit_render::RendererButton>,
    /// Shared rows of the Render item it doesn't use
    /// ([`crate::kit_render::IGNORABLE_ROWS`]); they grey out.
    #[serde(default)]
    pub ignores: Vec<String>,
    /// Rows it says it uses ([`crate::kit_render::USABLE_ROWS`]): Cycles'
    /// own stay live, a light's Shadow Color shows.
    #[serde(default)]
    pub uses: Vec<String>,
    /// The helper program per platform, as for `[importer.helper]`.
    #[serde(default)]
    pub helper: BTreeMap<String, String>,
}

fn default_snapshot() -> String {
    "ors".into()
}
fn default_outputs() -> Vec<String> {
    vec!["combined".into()]
}
fn default_render_timeout() -> u64 {
    MAX_TIMEOUT
}
fn default_cancel_grace() -> u64 {
    5
}

/// What a renderer's command gets its frame in.
const RENDER_JOB_ARG: &str = "job";
/// What a renderer's live command gets its session in.
const LIVE_SESSION_ARG: &str = "session";

/// Longest a renderer may ask for per frame: 7 days.
const MAX_RENDER_TIMEOUT: u64 = 7 * MAX_TIMEOUT;
/// Longest cancel grace: a minute.
const MAX_CANCEL_GRACE: u64 = 60;

impl RendererDecl {
    /// The helper for `platform`, else the `any` one.
    pub fn helper_for(&self, platform: &str) -> Option<&str> {
        self.helper
            .get(platform)
            .or_else(|| self.helper.get("any"))
            .map(String::as_str)
    }

    /// The settings the manifest declares, read as a helper's list is.
    pub fn declared_settings(&self) -> Vec<crate::kit_render::RendererSetting> {
        let rows = self.settings.iter();
        super::renderer_setting::from_list(
            rows.filter_map(|s| serde_json::to_value(s).ok()).collect(),
        )
    }

    /// Settings nobody could show are the author's mistake: say which.
    fn check_settings(&self, who: &str) -> Result<()> {
        let mut keys = std::collections::BTreeSet::new();
        for (n, s) in self.settings.iter().enumerate() {
            let key = s.get("key").and_then(toml::Value::as_str).unwrap_or("");
            let row = serde_json::to_value(s).map_err(|e| e.to_string())?;
            if super::renderer_setting::from_list(vec![row]).is_empty() {
                return Err(format!(
                    "{who}: setting {} \"{key}\" needs a key, a label, a type (bool, int, float or string) and a default of that type",
                    n + 1
                ));
            }
            if !keys.insert(key) {
                return Err(format!("{who}: two settings have the key \"{key}\""));
            }
        }
        Ok(())
    }

    /// Either a helper program or a command of the kit renders its frames.
    fn check_program(&self, who: &str) -> Result<()> {
        if self.command.is_none() {
            if self.live_command.is_some() {
                return Err(format!("{who}: live_command needs a command too"));
            }
            if self.helper.is_empty() {
                return Err(format!("{who} names no helper and no command"));
            }
            return check_helpers(&self.helper);
        }
        if !self.helper.is_empty() {
            return Err(format!("{who}: give a helper or a command, not both"));
        }
        if self.discover || self.live {
            return Err(format!(
                "{who}: discover and live need a helper, not a command (a command draws live with live_command)"
            ));
        }
        Ok(())
    }

    /// The outputs it makes, `combined` first and each once.
    pub fn output_names(&self) -> Vec<String> {
        let mut out = vec!["combined".to_owned()];
        for o in &self.outputs {
            if !out.contains(o) {
                out.push(o.clone());
            }
        }
        out
    }

    fn check(&self, api_version: u32) -> Result<()> {
        let who = format!("Renderer \"{}\"", self.name);
        if api_version < RENDERER_API {
            return Err(format!(
                "{who}: renderers need kit API {RENDERER_API} (api_version = {RENDERER_API})"
            ));
        }
        if !id_shaped(&self.name) {
            return Err(format!(
                "{who}: name must be 1 to {MAX_ID_LEN} lower-case letters, digits or _, starting with a letter"
            ));
        }
        if self.label.trim().is_empty() {
            return Err(format!("{who} needs a label"));
        }
        match self.snapshot.as_str() {
            "ors" => {}
            "none" if self.command.is_some() => {}
            "none" => {
                return Err(format!(
                    "{who}: only a renderer with a command can say snapshot = \"none\""
                ));
            }
            "usd" => {
                return Err(format!(
                    "{who}: snapshot = \"usd\" isn't available yet; use \"ors\""
                ));
            }
            other => {
                return Err(format!("{who}: snapshot must be \"ors\", not \"{other}\""));
            }
        }
        for o in &self.outputs {
            if !crate::render_snapshot::OUTPUT_NAMES.contains(&o.as_str()) {
                return Err(format!(
                    "{who}: unknown output \"{o}\" (outputs come from: {})",
                    crate::render_snapshot::OUTPUT_NAMES.join(", ")
                ));
            }
        }
        if self.timeout_seconds == 0 || self.timeout_seconds > MAX_RENDER_TIMEOUT {
            return Err(format!(
                "{who}: timeout_seconds must be 1 to {MAX_RENDER_TIMEOUT}"
            ));
        }
        if self.cancel_grace_seconds > MAX_CANCEL_GRACE {
            return Err(format!(
                "{who}: cancel_grace_seconds must be 0 to {MAX_CANCEL_GRACE}"
            ));
        }
        for (field, rows, known) in [
            ("ignores", &self.ignores, crate::kit_render::IGNORABLE_ROWS),
            ("uses", &self.uses, crate::kit_render::USABLE_ROWS),
        ] {
            if let Some(row) = rows.iter().find(|r| !known.contains(&r.as_str())) {
                return Err(format!(
                    "{who}: {field} can't hold \"{row}\"; it takes {}",
                    known.join(", ")
                ));
            }
        }
        self.check_settings(&who)?;
        self.check_program(&who)
    }
}

/// Longest wait a manifest may ask for: a day.
const MAX_TIMEOUT: u64 = 24 * 60 * 60;

impl ImporterDecl {
    /// The helper for `platform`, else the `any` one.
    pub fn helper_for(&self, platform: &str) -> Option<&str> {
        self.helper
            .get(platform)
            .or_else(|| self.helper.get("any"))
            .map(String::as_str)
    }
}

/// One value a kit asks for: an `[[importer.option]]` row (the same
/// fields as kit API 2's `[[meshop.field]]`, kit_fields.rs checks them).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshOpField {
    /// The saved name (`radius`).
    pub key: String,
    pub label: String,
    /// One of [`FIELD_KINDS`].
    pub kind: String,
    /// The default; a kind's own default when left out.
    #[serde(default)]
    pub default: Option<toml::Value>,
    /// `count`: the range (default 0 to 1000).
    #[serde(default)]
    pub min: Option<u32>,
    #[serde(default)]
    pub max: Option<u32>,
    /// `choice`: the names (the value is the index).
    #[serde(default)]
    pub choices: Vec<String>,
    /// A sentence of help, shown as the field's tooltip.
    #[serde(default)]
    pub hint: Option<String>,
    /// `[[material.field]]` only: the kit port type (`<kit id>.<name>`,
    /// NG-21b) a node kind's output wires into it with on the material
    /// board (#1412). The value stays for when nothing is wired.
    #[serde(default)]
    pub port: Option<String>,
    /// A Shading Model's (`[[material]] renderer`) field: the Material row
    /// it sits under. Without it, under Shading Model.
    #[serde(default)]
    pub after: Option<String>,
}

impl MeshOpField {
    /// The least and most a `count` may be.
    pub fn count_range(&self) -> (u32, u32) {
        const MOST: u32 = 1000;
        (self.min.unwrap_or(0), self.max.unwrap_or(MOST))
    }
}

/// The kinds a field may be.
pub const FIELD_KINDS: [&str; 10] = [
    "distance", "angle", "percent", "number", "count", "choice", "check", "text", "item", "items",
];

/// The kinds a `[[material]]` field may be: [`FIELD_KINDS`] and `color`,
/// three linear RGB numbers (a colour picker in the Shader Tree).
pub const MATERIAL_FIELD_KINDS: [&str; 11] = [
    "distance", "angle", "percent", "number", "count", "choice", "check", "text", "item", "items",
    "color",
];

/// Refuse a `[kit]` table that needs a newer kit API or a newer Operandi
/// than this build, with what to update.
pub(super) fn refuse_newer(kit: &toml::Value, supported_api: u32) -> Result<()> {
    if let Some(v) = kit.get("api_version").and_then(toml::Value::as_integer)
        && v > i64::from(supported_api)
    {
        return Err(format!(
            "This kit needs kit API {v}; this Operandi has API {supported_api}. Update Operandi to use it."
        ));
    }
    let Some(min) = kit.get("min_operandi") else {
        return Ok(());
    };
    let Some(need) = min.as_str().and_then(release_numbers) else {
        return Err(format!(
            "min_operandi = {min} must be an Operandi version in quotes, like \"0.2.0\""
        ));
    };
    let running = operandi_version();
    match release_numbers(running) {
        Some(have) if !at_least(&have, &need) => Err(format!(
            "This kit needs Operandi {} or newer; this is Operandi {running}. Update Operandi to use it.",
            min.as_str().unwrap_or_default().trim()
        )),
        _ => Ok(()),
    }
}

impl KitManifest {
    /// Read and check a manifest's text.
    pub fn parse(text: &str) -> Result<Self> {
        // Look at what the kit needs first, so a kit for a newer contract or
        // a newer Operandi says so rather than giving an unknown-field error.
        if let Ok(table) = text.parse::<toml::Table>()
            && let Some(kit) = table.get("kit")
        {
            refuse_newer(kit, KIT_API_VERSION)?;
        }
        let manifest: KitManifest =
            toml::from_str(text).map_err(|e| format!("{MANIFEST_FILE}: {}", e.message()))?;
        manifest.check()?;
        Ok(manifest)
    }

    /// An API 4 kit's manifest: its `[kit]` and the tables it shares with
    /// API 1–3, read and checked as theirs are.
    pub(super) fn with_parts(kit: &KitInfo, mut parts: toml::Table) -> Result<Self> {
        // The strict reader needs a [kit]; the caller already read the real one.
        let stand_in = toml::toml! {
            id = "kit"
            name = ""
            version = ""
            api_version = 4
            licence = ""
        };
        parts.insert("kit".into(), toml::Value::Table(stand_in));
        let mut manifest: Self = toml::Value::Table(parts)
            .try_into()
            .map_err(|e: toml::de::Error| format!("{MANIFEST_FILE}: {}", e.message()))?;
        manifest.kit = kit.clone();
        manifest.check()?;
        Ok(manifest)
    }

    /// Read an installed kit's `<dir>/kit.toml`, leaving out the parts with
    /// a mistake (`kit_partial.rs`).
    pub fn read_installed(dir: &Path) -> Result<Partial> {
        let text = Self::read_text(dir)?;
        let table: toml::Table =
            toml::from_str(&text).map_err(|e| format!("{MANIFEST_FILE}: {}", e.message()))?;
        if let Some(kit) = table.get("kit") {
            refuse_newer(kit, KIT_API_VERSION)?;
        }
        super::kit_partial::read(table, |table| {
            let manifest: Self = toml::Value::Table(table)
                .try_into()
                .map_err(|e: toml::de::Error| format!("{MANIFEST_FILE}: {}", e.message()))?;
            manifest.check()?;
            Ok(manifest)
        })
    }

    fn read_text(dir: &Path) -> Result<String> {
        let path = dir.join(MANIFEST_FILE);
        std::fs::read_to_string(&path).map_err(|e| format!("Can't read {}: {e}", path.display()))
    }

    /// Read and check `<dir>/kit.toml`.
    pub fn read(dir: &Path) -> Result<Self> {
        Self::parse(&Self::read_text(dir)?)
    }

    /// A `[[menu]]` command or `[[panel.button]]` line: the kit's own
    /// command (arguments it declares) or an Operandi command.
    pub(super) fn check_line(&self, line: &str, what: &str) -> Result<()> {
        let head = line
            .split_whitespace()
            .next()
            .ok_or(format!("{what} needs a command"))?;
        // One of the kit's command-line commands (`[[command]]`, any name).
        if self
            .commands
            .iter()
            .any(|c| c.name.eq_ignore_ascii_case(head))
        {
            return Ok(());
        }
        if let Some((ns, name)) = head.split_once('.')
            && ns == self.kit.id
        {
            let python = self.python.as_ref().map_or(&[][..], |p| &p.commands[..]);
            return if python.iter().any(|c| c.name == name) {
                Ok(())
            } else {
                Err(format!(
                    "{what}: {head} isn't one of this kit's commands ([[command]] or [[python.command]])"
                ))
            };
        }
        if crate::command_registry::find(head).is_some()
            || crate::command_registry::is_window_command(head)
        {
            return Ok(());
        }
        Err(format!(
            "{what}: {head} is neither one of this kit's commands nor an Operandi command"
        ))
    }

    /// `[[python.command]]`: names shaped and unique, labels given,
    /// argument names plain.
    fn check_python_commands(&self) -> Result<()> {
        let py_commands = self.python.as_ref().map_or(&[][..], |p| &p.commands[..]);
        let mut names = std::collections::BTreeSet::new();
        for c in py_commands {
            let shaped = !c.name.is_empty()
                && c.name.len() <= MAX_ID_LEN
                && c.name.starts_with(|ch: char| ch.is_ascii_lowercase())
                && c.name.chars().all(|ch| ch.is_ascii_alphanumeric());
            if !shaped {
                return Err(format!(
                    "Command \"{}\" must be 1 to {MAX_ID_LEN} letters and digits, starting lower case (liveLink)",
                    c.name
                ));
            }
            if !names.insert(c.name.as_str()) {
                return Err(format!("Command {} is listed twice", c.name));
            }
            if c.label.trim().is_empty() {
                return Err(format!("Command {} needs a label", c.name));
            }
            if matches!(c.effect, Some(Effect::Ui | Effect::SideEffect)) {
                return Err(format!(
                    "Command {}: effect is \"edit\" or \"query\" here",
                    c.name
                ));
            }
            c.needs.check(&c.name)?;
            for a in &c.args {
                if a.is_empty() || !a.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                    return Err(format!(
                        "Command {}: argument \"{a}\" must be letters, digits or _",
                        c.name
                    ));
                }
            }
        }
        Ok(())
    }

    /// `[[item]]`: names shaped and unique, labels given, boxes sensible,
    /// fields checked.
    fn check_items(&self) -> Result<()> {
        if !self.items.is_empty() && self.kit.api_version < 3 {
            return Err("[[item]] needs api_version = 3".into());
        }
        if let Some(item) = self
            .items
            .iter()
            .find(|i| i.draw.is_some() || i.draw_time || !i.draw_inputs.is_empty())
        {
            return Err(format!(
                "Item kind {}: draw needs an API 4 kit (api_version = 4) with a [runtime] worker",
                item.name
            ));
        }
        check_item_decls(&self.items)
    }

    /// `[[material]]`: names shaped and unique, labels given, colours in
    /// 0-1, fields checked.
    fn check_materials(&self) -> Result<()> {
        if !self.materials.is_empty() && self.kit.api_version < 3 {
            return Err("[[material]] needs api_version = 3".into());
        }
        let mut names = std::collections::BTreeSet::new();
        for m in &self.materials {
            let shaped = !m.name.is_empty()
                && m.name.len() <= MAX_ID_LEN
                && m.name.starts_with(|ch: char| ch.is_ascii_lowercase())
                && m.name.chars().all(|ch| ch.is_ascii_alphanumeric());
            if !shaped {
                return Err(format!(
                    "Material kind \"{}\" must be 1 to {MAX_ID_LEN} letters and digits, starting lower case",
                    m.name
                ));
            }
            if !names.insert(m.name.as_str()) {
                return Err(format!("Material kind {} is listed twice", m.name));
            }
            if m.label.trim().is_empty() {
                return Err(format!("Material kind {} needs a label", m.name));
            }
            if !m.color.iter().all(|c| (0.0..=1.0).contains(c)) {
                return Err(format!(
                    "Material kind {}: color must be three numbers 0 to 1",
                    m.name
                ));
            }
            check_fields(
                &format!("Material kind {}", m.name),
                &m.fields,
                &MATERIAL_FIELD_KINDS,
            )?;
            self.check_material_ports(m)?;
            self.check_shading_model(m)?;
        }
        Ok(())
    }

    /// A `[[material]]` with `renderer`, a Shading Model of the Material: its
    /// renderer is the kit's, and the rows it names are the Material's.
    fn check_shading_model(&self, m: &MaterialKindDecl) -> Result<()> {
        let fail = |why: String| Err(format!("Material kind {}: {why}", m.name));
        let after = m.fields.iter().find(|f| f.after.is_some());
        let Some(renderer) = &m.renderer else {
            return if after.is_some() || !m.unused.is_empty() {
                fail("after and unused need a renderer".into())
            } else {
                Ok(())
            };
        };
        let own = renderer
            .strip_prefix(&self.kit.id)
            .and_then(|rest| rest.strip_prefix('.'));
        if !own.is_some_and(|name| self.renderers.iter().any(|r| r.name == name)) {
            return fail(format!("renderer \"{renderer}\" isn't one of this kit's"));
        }
        if m.output.is_some() || m.fields.iter().any(|f| f.port.is_some()) {
            return fail("a Shading Model can't have an output or ports".into());
        }
        let channels = crate::openpbr::CHANNELS;
        // Reflection Type and Shading Model are rows without a channel. The
        // menu itself can't be hidden.
        let has = |row: &str| row == "Reflection Type" || channels.iter().any(|(n, _)| *n == row);
        let after = m.fields.iter().filter_map(|f| f.after.as_ref());
        let after = after.filter(|row| *row != "Shading Model");
        if let Some(row) = m.unused.iter().chain(after).find(|row| !has(row)) {
            return fail(format!("the Material has no row {row}"));
        }
        // `item.channel` finds a Material's own channel first.
        let taken = |key: &str| {
            let mut names = channels
                .iter()
                .map(|(n, _)| n.to_lowercase().replace(' ', "_"));
            names.any(|n| n == key)
        };
        if let Some(f) = m.fields.iter().find(|f| taken(&f.key)) {
            return fail(format!(
                "{} is a Material channel, so its field needs another key",
                f.key
            ));
        }
        Ok(())
    }

    /// A `[[material]]`'s `output` and its fields' `port`s name kit port
    /// types of this kit (`<kit id>.<name>`, NG-21b).
    fn check_material_ports(&self, m: &MaterialKindDecl) -> Result<()> {
        let own = |ty: &str| {
            ty.strip_prefix(&self.kit.id)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|name| {
                    !name.is_empty()
                        && name.len() <= MAX_ID_LEN
                        && name.starts_with(|ch: char| ch.is_ascii_lowercase())
                        && name.chars().all(|ch| ch.is_ascii_alphanumeric())
                })
        };
        let named = m.output.iter().map(|t| ("output", t)).chain(
            m.fields
                .iter()
                .filter_map(|f| f.port.as_ref().map(|t| (f.key.as_str(), t))),
        );
        for (what, ty) in named {
            if !own(ty) {
                return Err(format!(
                    "Material kind {}: {what} port \"{ty}\" must be {}.<name>, a lower-case name of letters and digits",
                    m.name, self.kit.id
                ));
            }
        }
        Ok(())
    }

    /// `[[meshop]]`: a Python part to compute them, names shaped and
    /// unique, labels and folders given, fields checked.
    fn check_meshops(&self) -> Result<()> {
        if !self.meshops.is_empty() && self.python.is_none() {
            return Err("[[meshop]] needs a [python] part to compute it".into());
        }
        check_meshop_decls(&self.meshops)
    }

    fn check_menus(&self) -> Result<()> {
        let mut paths = std::collections::BTreeSet::new();
        for m in &self.menus {
            let parts = m.segments();
            if parts.iter().any(|p| p.is_empty()) {
                return Err(format!(
                    "Menu \"{}\": every part of the path needs a name (Kits/Toy/Add Pair)",
                    m.path
                ));
            }
            if BUILT_IN_MENUS.contains(&parts[0]) && parts[0] != KITS_MENU {
                return Err(format!(
                    "Menu \"{}\": kits add entries to the {KITS_MENU} menu only",
                    m.path
                ));
            }
            if parts.len() > 4 {
                return Err(format!(
                    "Menu \"{}\" is nested too deep (at most 3 submenus)",
                    m.path
                ));
            }
            if !paths.insert(parts.join("/")) {
                return Err(format!("Menu \"{}\" is listed twice", m.path));
            }
            self.check_line(&m.command, &format!("Menu \"{}\"", m.path))?;
            if let Some(key) = &m.key
                && (key.trim().is_empty() || key.len() > 32)
            {
                return Err(format!("Menu \"{}\": key \"{key}\" isn't a key", m.path));
            }
        }
        Ok(())
    }

    /// `path` lies in one of the kit's `[permissions] folders`.
    fn in_declared_folder(&self, path: &str) -> bool {
        expand_folder(path).is_some()
            && self.permissions.folders.iter().any(|f| {
                let f = f.trim_end_matches('/');
                path.strip_prefix(f)
                    .is_some_and(|rest| rest.starts_with('/') && rest.len() > 1)
            })
    }

    /// A button's icon: a `.svg` or `.png` file inside the kit folder.
    fn check_icon(icon: Option<&String>, owner: &str) -> Result<()> {
        let Some(icon) = icon else { return Ok(()) };
        let lower = icon.to_ascii_lowercase();
        let inside = !icon.is_empty()
            && !icon.starts_with('/')
            && !icon.contains('\\')
            && !icon.split('/').any(|p| p == ".." || p.is_empty());
        if !inside || !(lower.ends_with(".svg") || lower.ends_with(".png")) {
            return Err(format!(
                "{owner}: icon \"{icon}\" must be a .svg or .png file inside the kit folder (a relative path, no ..)"
            ));
        }
        Ok(())
    }

    fn check_views(&self) -> Result<()> {
        let mut ids = std::collections::BTreeSet::new();
        for v in &self.views {
            let shaped = !v.id.is_empty()
                && v.id.len() <= MAX_ID_LEN
                && v.id.starts_with(|ch: char| ch.is_ascii_lowercase())
                && v.id.chars().all(|ch| ch.is_ascii_alphanumeric());
            if !shaped {
                return Err(format!(
                    "View \"{}\" must be 1 to {MAX_ID_LEN} letters and digits, starting lower case",
                    v.id
                ));
            }
            if !ids.insert(v.id.as_str()) {
                return Err(format!("View {} is listed twice", v.id));
            }
            if v.label.trim().is_empty() {
                return Err(format!("View {} needs a label", v.id));
            }
            let owner = format!("View {}", v.id);
            if v.image.is_empty() && v.stack.is_none() {
                return Err(format!("{owner} needs an image or a stack"));
            }
            let image = (!v.image.is_empty()).then_some(("image", &v.image));
            for (what, path) in image
                .into_iter()
                .chain(v.stack.iter().map(|p| ("stack", p)))
                .chain(v.info.iter().map(|i| ("info", i)))
                .chain(v.shared.iter().map(|p| ("shared", p)))
            {
                if !self.in_declared_folder(path) {
                    return Err(format!(
                        "{owner}: {what} \"{path}\" must lie in a [permissions] folders entry, with / between folders and no .."
                    ));
                }
            }
            if v.shared_on.is_some() && (v.shared.is_none() || v.info.is_none()) {
                return Err(format!(
                    "{owner}: shared_on needs a shared file and an info file"
                ));
            }
            if !v.info_keys.is_empty() && v.info.is_none() {
                return Err(format!("{owner}: info_keys needs an info file"));
            }
            if let Some(r) = &v.region {
                let head = r.split_whitespace().next().unwrap_or("");
                let python = self.python.as_ref().map_or(&[][..], |p| &p.commands[..]);
                let own = head.split_once('.').is_some_and(|(ns, name)| {
                    ns == self.kit.id && python.iter().any(|c| c.name == name)
                });
                if !own {
                    return Err(format!(
                        "{owner}: region \"{r}\" must be one of this kit's [[python.command]]s"
                    ));
                }
            }
            for b in &v.buttons {
                if b.label.trim().is_empty() {
                    return Err(format!("{owner}: a button needs a label"));
                }
                self.check_line(&b.command, &format!("{owner} button {}", b.label))?;
                Self::check_icon(b.icon.as_ref(), &format!("{owner} button {}", b.label))?;
                if let Some(key) = &b.on
                    && v.info.is_none()
                {
                    return Err(format!(
                        "{owner} button {}: on = \"{key}\" needs an info file",
                        b.label
                    ));
                }
            }
            for c in &v.choices {
                let what = format!("{owner} choice {}", c.label);
                if c.label.trim().is_empty() {
                    return Err(format!("{owner}: a choice needs a label"));
                }
                self.check_line(&c.command, &what)?;
                match (&c.file, c.items.is_empty()) {
                    (Some(f), true) => {
                        if !self.in_declared_folder(f) {
                            return Err(format!(
                                "{what}: file \"{f}\" must lie in a [permissions] folders entry, with / between folders and no .."
                            ));
                        }
                    }
                    (None, false) => {}
                    _ => {
                        return Err(format!("{what}: give either items or a file"));
                    }
                }
                if c.current.is_some() && v.info.is_none() {
                    return Err(format!("{what}: current needs an info file"));
                }
            }
        }
        Ok(())
    }

    pub(super) fn check(&self) -> Result<()> {
        let k = &self.kit;
        k.check_metadata()?;
        let api2 = self.python.is_some()
            || !self.meshops.is_empty()
            || !self.menus.is_empty()
            || !self.panels.is_empty()
            || !self.views.is_empty()
            || !self.settings.is_empty()
            || !self.permissions.is_empty();
        if api2 && k.api_version < 2 {
            return Err(
                "[python], [[meshop]], [[menu]], [[panel]], [[view]], [[setting]] and [permissions] need api_version = 2"
                    .into(),
            );
        }
        if let Some(py) = &self.python {
            check_inside(&py.path)?;
        }
        self.check_python_commands()?;
        self.permissions.check()?;
        self.check_meshops()?;
        self.check_items()?;
        self.check_materials()?;
        self.check_menus()?;
        self.check_panels()?;
        self.check_views()?;
        self.check_interface()?;
        self.check_properties()?;
        crate::kits::kit_setting_rows::check_decls(&self.settings)?;
        let mut seen = std::collections::BTreeSet::new();
        for imp in &self.importers {
            if imp.label.trim().is_empty() {
                return Err("An [[importer]] needs a label".into());
            }
            if imp.extensions.is_empty() {
                return Err(format!("Importer \"{}\" lists no extensions", imp.label));
            }
            for ext in &imp.extensions {
                check_extension(ext)?;
                if !seen.insert(ext.as_str()) {
                    return Err(format!(".{ext} is listed by two importers"));
                }
            }
            if !HELPER_OUTPUTS.contains(&imp.output.as_str()) {
                return Err(format!(
                    "Importer \"{}\": output must be one of {}",
                    imp.label,
                    HELPER_OUTPUTS.join(", ")
                ));
            }
            if imp.timeout_seconds == 0 || imp.timeout_seconds > MAX_TIMEOUT {
                return Err(format!(
                    "Importer \"{}\": timeout_seconds must be 1 to {MAX_TIMEOUT}",
                    imp.label
                ));
            }
            if imp.helper.is_empty() {
                return Err(format!("Importer \"{}\" names no helper", imp.label));
            }
            check_fields(
                &format!("Importer \"{}\"", imp.label),
                &imp.options,
                &OPTION_KINDS,
            )?;
            if imp.structure
                && imp
                    .options
                    .iter()
                    .any(|o| o.key == crate::kit_structure::INCLUDE_OPTION)
            {
                return Err(format!(
                    "Importer \"{}\": the option key \"{}\" is Operandi's when structure is on",
                    imp.label,
                    crate::kit_structure::INCLUDE_OPTION
                ));
            }
            if let Some(key) = &imp.structure_option {
                if k.api_version < 2 {
                    return Err(format!(
                        "Importer \"{}\": structure_option needs api_version = 2 or later",
                        imp.label
                    ));
                }
                if !imp.structure {
                    return Err(format!(
                        "Importer \"{}\": structure_option needs structure = true",
                        imp.label
                    ));
                }
                if !imp
                    .options
                    .iter()
                    .any(|o| &o.key == key && matches!(o.kind.as_str(), "check" | "choice"))
                {
                    return Err(format!(
                        "Importer \"{}\": structure_option \"{key}\" must name a check or choice option",
                        imp.label
                    ));
                }
            }
            check_helpers(&imp.helper)?;
        }
        self.check_renderers()?;
        if let Some(hydra) = &self.hydra {
            hydra.check(k.api_version)?;
        }
        crate::kit_commands::check_decls(k.api_version, &self.commands)?;
        Ok(())
    }

    fn check_renderers(&self) -> Result<()> {
        let mut names = std::collections::BTreeSet::new();
        for r in &self.renderers {
            r.check(self.kit.api_version)?;
            for b in &r.buttons {
                let what = format!("Renderer \"{}\", button \"{}\"", r.name, b.label);
                if b.label.trim().is_empty() {
                    return Err(format!("{what} needs a label"));
                }
                self.check_line(&b.command, &what)?;
            }
            let runs = [
                ("command", &r.command, RENDER_JOB_ARG),
                ("live_command", &r.live_command, LIVE_SESSION_ARG),
            ];
            for (field, name, arg) in runs {
                let Some(name) = name else { continue };
                let who = format!("Renderer \"{}\"", r.name);
                let commands = self.python.as_ref().map_or(&[][..], |p| &p.commands[..]);
                let command = commands.iter().find(|c| c.name == *name).ok_or_else(|| {
                    format!(
                        "{who}: {field} \"{name}\" must be one of this kit's [[python.command]]s"
                    )
                })?;
                if !command.args.iter().any(|a| a == arg) {
                    return Err(format!(
                        "{who}: {field} \"{name}\" needs \"{arg}\" in its args"
                    ));
                }
            }
            if !names.insert(r.name.as_str()) {
                return Err(format!("Two renderers are named \"{}\"", r.name));
            }
        }
        Ok(())
    }

    fn check_panels(&self) -> Result<()> {
        let mut ids = std::collections::BTreeSet::new();
        for p in &self.panels {
            let shaped = !p.id.is_empty()
                && p.id.len() <= MAX_PANEL_ID
                && p.id.starts_with(|ch: char| ch.is_ascii_lowercase())
                && p.id.chars().all(|ch| ch.is_ascii_alphanumeric());
            if !shaped {
                return Err(format!(
                    "Panel \"{}\" must be 1 to {MAX_PANEL_ID} letters and digits, starting lower case",
                    p.id
                ));
            }
            if !ids.insert(p.id.as_str()) {
                return Err(format!("Panel {} is listed twice", p.id));
            }
            if p.label.trim().is_empty() {
                return Err(format!("Panel {} needs a label", p.id));
            }
            let owner = format!("Panel {}", p.id);
            let mut keys = std::collections::BTreeSet::new();
            for f in &p.fields {
                let named = f.key.starts_with(|c: char| c.is_ascii_alphabetic())
                    && f.key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !named {
                    return Err(format!(
                        "{owner}: value \"{}\" must be letters, digits or _, starting with a letter",
                        f.key
                    ));
                }
                if f.key == PANEL_STATUS {
                    return Err(format!(
                        "{owner}: \"{PANEL_STATUS}\" is the status line's name; call the value something else"
                    ));
                }
                if !keys.insert(f.key.as_str()) {
                    return Err(format!("{owner}: value {} is listed twice", f.key));
                }
                if !PANEL_FIELD_KINDS.contains(&f.kind.as_str()) {
                    return Err(format!(
                        "{owner}: {} has kind \"{}\"; use one of {}",
                        f.key,
                        f.kind,
                        PANEL_FIELD_KINDS.join(", ")
                    ));
                }
                if f.kind != "file" && (f.folder || f.save || !f.extensions.is_empty()) {
                    return Err(format!(
                        "{owner}: only a file value takes extensions, folder or save ({})",
                        f.key
                    ));
                }
                if f.kind == "choice" && f.choices.is_empty() {
                    return Err(format!("{owner}: choice {} lists no choices", f.key));
                }
                if crate::kit_panel::default_value(f).is_err() {
                    return Err(format!(
                        "{owner}: the default of {} doesn't fit a {}",
                        f.key, f.kind
                    ));
                }
            }
            if p.fields.is_empty()
                && p.buttons.is_empty()
                && p.images.is_empty()
                && p.status.is_none()
            {
                return Err(format!(
                    "{owner} shows nothing: give it a field, a button, an image or a status"
                ));
            }
            for img in &p.images {
                if !self.in_declared_folder(&img.path) {
                    return Err(format!(
                        "{owner}: image \"{}\" must lie in a [permissions] folders entry, with / between folders and no ..",
                        img.path
                    ));
                }
            }
            let sections = p
                .fields
                .iter()
                .map(|f| &f.section)
                .chain(p.buttons.iter().map(|b| &b.section));
            for s in sections.flatten() {
                if s.trim().is_empty() {
                    return Err(format!("{owner}: a section needs a name"));
                }
                if !p.sections.is_empty() && !p.sections.contains(s) {
                    return Err(format!(
                        "{owner}: section \"{s}\" isn't in its sections list"
                    ));
                }
            }
            for (i, s) in p.sections.iter().enumerate() {
                if p.sections[..i].contains(s) {
                    return Err(format!("{owner}: section \"{s}\" is listed twice"));
                }
            }
            for b in &p.buttons {
                if b.label.trim().is_empty() {
                    return Err(format!("{owner}: a button needs a label"));
                }
                self.check_line(&b.command, &format!("{owner} button {}", b.label))?;
                if b.pick || b.on.is_some() {
                    return Err(format!(
                        "{owner} button {}: pick and on are for [[view.button]]s",
                        b.label
                    ));
                }
            }
        }
        Ok(())
    }
}

/// `[[item]]` declarations, API 3 or 4: names shaped and unique, labels
/// given, boxes sensible, fields checked.
pub(crate) fn check_item_decls(items: &[ItemKindDecl]) -> Result<()> {
    let mut names = std::collections::BTreeSet::new();
    for item in items {
        let shaped = !item.name.is_empty()
            && item.name.len() <= MAX_ID_LEN
            && item.name.starts_with(|ch: char| ch.is_ascii_lowercase())
            && item.name.chars().all(|ch| ch.is_ascii_alphanumeric());
        if !shaped {
            return Err(format!(
                "Item kind \"{}\" must be 1 to {MAX_ID_LEN} letters and digits, starting lower case",
                item.name
            ));
        }
        if !names.insert(item.name.as_str()) {
            return Err(format!("Item kind {} is listed twice", item.name));
        }
        if item.label.trim().is_empty() {
            return Err(format!("Item kind {} needs a label", item.name));
        }
        if !item
            .size
            .iter()
            .all(|s| s.is_finite() && *s > 0.0 && *s <= MAX_ITEM_SIZE)
        {
            return Err(format!(
                "Item kind {}: size must be three lengths above 0 and up to {MAX_ITEM_SIZE} m",
                item.name
            ));
        }
        check_fields(
            &format!("Item kind {}", item.name),
            &item.fields,
            &FIELD_KINDS,
        )?;
    }
    Ok(())
}

/// Checks `[[meshop.field]]` or `[[importer.option]]` tables: keys are
/// letters, digits or `_` and unique, kinds are among `kinds`, a choice
/// has choices, and each default fits its kind. Errors start with `owner`.
pub(crate) fn check_fields<'a>(
    owner: &str,
    fields: impl IntoIterator<Item = &'a MeshOpField>,
    kinds: &[&str],
) -> Result<()> {
    let mut keys = std::collections::BTreeSet::new();
    for field in fields {
        if field.key.is_empty()
            || !field
                .key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!(
                "{owner}: value \"{}\" must be letters, digits or _",
                field.key
            ));
        }
        if !keys.insert(field.key.as_str()) {
            return Err(format!("{owner}: value {} is listed twice", field.key));
        }
        if !kinds.contains(&field.kind.as_str()) {
            return Err(format!(
                "{owner}: {} has kind \"{}\"; use one of {}",
                field.key,
                field.kind,
                kinds.join(", ")
            ));
        }
        if field.kind == "choice" && field.choices.is_empty() {
            return Err(format!("{owner}: choice {} lists no choices", field.key));
        }
        if field.port.is_some() && kinds != MATERIAL_FIELD_KINDS {
            return Err(format!(
                "{owner}: {} has a port; only [[material.field]] values take wires",
                field.key
            ));
        }
        if let Err(reason) = crate::kit_fields::default_value(field) {
            return Err(format!(
                "{owner}: the default of {} doesn't fit a {} ({reason})",
                field.key, field.kind
            ));
        }
    }
    Ok(())
}

/// A `[*.helper]` table's platform keys and paths.
fn check_helpers(helper: &BTreeMap<String, String>) -> Result<()> {
    for (platform, path) in helper {
        if !PLATFORMS.contains(&platform.as_str()) {
            return Err(format!(
                "Unknown helper platform \"{platform}\" (use {})",
                PLATFORMS.join(", ")
            ));
        }
        check_inside(path)?;
    }
    Ok(())
}

/// Lower-case letters, digits and `_`, starting with a letter, at most
/// [`MAX_ID_LEN`] long: the shape of kit ids and renderer names.
pub(super) fn id_shaped(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A kit id: lower-case letters, digits and `_`, starting with a letter,
/// not one of Operandi's own command namespaces.
pub fn check_id(id: &str) -> Result<()> {
    if !id_shaped(id) {
        return Err(format!(
            "Kit id \"{id}\" must be 1 to {MAX_ID_LEN} lower-case letters, digits or _, starting with a letter"
        ));
    }
    let built_in = crate::command_runtime::ALWAYS_RESERVED.contains(&id)
        || crate::command_registry::COMMANDS.iter().any(|e| {
            e.name
                .split_once('.')
                .is_some_and(|(head, _)| head.eq_ignore_ascii_case(id))
        });
    if built_in {
        return Err(format!(
            "Kit id \"{id}\" is one of Operandi's own command namespaces"
        ));
    }
    Ok(())
}

fn check_extension(ext: &str) -> Result<()> {
    let shaped = !ext.is_empty()
        && ext.len() <= 16
        && ext
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if !shaped {
        return Err(format!(
            "Extension \"{ext}\" must be lower-case letters and digits, without the dot"
        ));
    }
    // KIT-1: one table built-ins and kits share; in contract 1 a kit adds
    // new file types and can't take over a built-in one.
    if crate::interchange::IMPORT_EXTENSIONS.contains(&ext) || ext == "opscene" || ext == "lxo" {
        return Err(format!(".{ext} files are read by Operandi itself"));
    }
    Ok(())
}

/// A relative path that stays inside the kit's folder.
pub fn check_inside(path: &str) -> Result<()> {
    let p = Path::new(path);
    let inside = !path.is_empty()
        && !path.contains('\\')
        && p.components().all(|c| matches!(c, Component::Normal(_)));
    if inside {
        Ok(())
    } else {
        Err(format!(
            "\"{path}\" must be a path inside the kit folder, with / between folders"
        ))
    }
}
