//! Viewport colour management (Advanced viewport §6): each Advanced view
//! shows its surfaces through OCIO (the default, VCM-01), sRGB (as drawn)
//! or Linear (the raw linear values, no display encoding).
//!
//! OCIO uses the scene's OCIO config (RP-01: Standard, ACES CG, ACES
//! Studio or a file; `$OCIO` wins when set) with its default display and
//! view. The pure-Rust `ocio` crate bakes that display transform once per
//! config into a table the fill shader looks pixels up in
//! (`view_colour.wgsl`). The Standard config's default view is the plain
//! piecewise sRGB curve, clipped at 1 (VCM-02): exactly the picture as
//! drawn, so no table is made and OCIO views draw as sRGB. The table is
//! optional shading: it is made only when a view chooses OCIO, the scene
//! has a config and it fits the card-memory headroom, and goes again under
//! memory pressure or when the config changes; without it OCIO views draw
//! as sRGB.
//! Provisional: VCM-Q01 in docs/SPECIFICATION_QUESTIONS.md.
use super::*;
use crate::view::advanced_view::ColorSpace;
use std::sync::Arc;
use wgpu::util::DeviceExt;

/// Grid points along each axis of the baked table. 33 is the common
/// size for display LUTs (OCIO's own `.cube` bakes default to it).
pub(crate) const LUT_SIZE: u32 = 33;
/// One table entry on the card: an RGBA `f32` (WGSL `vec4<f32>`).
const ENTRY_BYTES: u64 = 16;
/// The scene group binding. It follows the reflection snapshot
/// (`BEHIND_BINDING + 1`) and wire_pull.rs' two bindings, which the world
/// shader declares beside the scene's.
pub(crate) const BINDING: u32 = BEHIND_BINDING + 3;
/// Colour spaces tried, in order, as the source of the display transform:
/// the viewport's values are linear Rec.709 / sRGB primaries. A config
/// without any of them falls back to its `scene_linear` role.
const SOURCE_SPACES: [&str; 4] = [
    "lin_rec709_srgb",
    "Linear Rec.709 (sRGB)",
    "Utility - Linear - sRGB",
    "scene_linear",
];

/// The card bytes of a full table.
pub(crate) const fn lut_bytes() -> u64 {
    (LUT_SIZE as u64).pow(3) * ENTRY_BYTES
}

/// The baked display transform: `LUT_SIZE`³ RGBA entries, red fastest.
/// Entry (r, g, b) holds the display value for the pixel whose
/// sRGB-encoded value is (r, g, b) / (LUT_SIZE - 1).
pub(crate) struct Table {
    pub rgba: Vec<f32>,
    /// "config: display / view", for the log and tests.
    pub label: String,
}

thread_local! {
    /// The config OCIO views draw with now: `$OCIO`, else the scene's
    /// (RP-01, `operandi_core::ocio_config`); `None` for Standard. Set by
    /// the app every frame (`set_config`).
    static CONFIG: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Baked tables by config, so switching back and forth bakes once.
    static TABLES: std::cell::RefCell<std::collections::HashMap<String, Result<Arc<Table>, String>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The config OCIO views use from now on (`None`: Standard, drawn as
/// sRGB). Cheap to call every frame.
pub(crate) fn set_config(source: Option<String>) {
    CONFIG.with(|c| {
        if *c.borrow() != source {
            *c.borrow_mut() = source;
        }
    });
}

/// The config OCIO views use now.
pub(crate) fn config() -> Option<String> {
    CONFIG.with(|c| c.borrow().clone())
}

/// Tests: OCIO views on this thread use the config at `path` (as if
/// `$OCIO` named it).
#[cfg(test)]
pub(crate) fn use_config_for_tests(path: &str) {
    set_config(Some(path.to_owned()));
}

/// The table of the current config, baked on first use; `None` for
/// Standard (VCM-02: its view is the picture as drawn).
pub(crate) fn table() -> Option<Result<Arc<Table>, String>> {
    let source = config()?;
    Some(TABLES.with(|t| {
        t.borrow_mut()
            .entry(source.clone())
            .or_insert_with(|| bake(&source).map(Arc::new))
            .clone()
    }))
}

/// Bakes the default display and view of the config at `path` (a file,
/// an `.ocioz` archive or an `ocio://` built-in).
pub(crate) fn bake(path: &str) -> Result<Table, String> {
    let fail = |e: ocio::Error| format!("OCIO config {path}: {e}");
    let config = ocio::Config::create_from_file(path).map_err(fail)?;
    let source = SOURCE_SPACES
        .into_iter()
        .find(|name| config.get_color_space(name).is_some())
        .ok_or_else(|| format!("OCIO config {path}: no linear sRGB or scene_linear space"))?;
    let display = config.default_display();
    let view = config.default_view(&display);
    let processor = config
        .get_display_view_processor(source, &display, &view)
        .map_err(fail)?;
    let n = LUT_SIZE as usize;
    let step = |i: usize| srgb_decode(i as f32 / (n - 1) as f32);
    let mut rgba = Vec::with_capacity(n * n * n * 4);
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                rgba.extend([step(r), step(g), step(b), 1.]);
            }
        }
    }
    processor
        .default_cpu_processor()
        .apply_rgba_slice(&mut rgba);
    Ok(Table {
        rgba,
        label: format!("{path}: {display} / {view}"),
    })
}

/// The sRGB transfer function's inverse (IEC 61966-2-1), as the shader's
/// `view_srgb_decode`.
pub(crate) fn srgb_decode(e: f32) -> f32 {
    if e <= 0.04045 {
        e / 12.92
    } else {
        ((e + 0.055) / 1.055).powf(2.4)
    }
}

/// The table on the card, or a one-entry stand-in that keeps the binding
/// valid (the shader then draws OCIO views as sRGB).
pub(super) struct Lut {
    buffer: wgpu::Buffer,
    /// Card bytes counted against the optional headroom; 0 for the
    /// stand-in.
    bytes: u64,
    /// The config it was baked from (`None` for the stand-in).
    source: Option<String>,
}

impl Lut {
    pub fn placeholder(device: &wgpu::Device) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Operandi viewport colour table (none)"),
                size: ENTRY_BYTES,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
            bytes: 0,
            source: None,
        }
    }

    fn new(device: &wgpu::Device, table: &Table, source: String) -> Self {
        let contents: Vec<u8> = table.rgba.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self {
            buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Operandi viewport colour table (OCIO)"),
                contents: &contents,
                usage: wgpu::BufferUsages::STORAGE,
            }),
            bytes: lut_bytes(),
            source: Some(source),
        }
    }

    pub fn binding(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: BINDING,
            resource: self.buffer.as_entire_binding(),
        }
    }
}

pub(super) fn layout_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: BINDING,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(super) fn world_shader() -> String {
    include_str!("view_colour.wgsl")
        .replace("{binding}", &BINDING.to_string())
        .replace("{size}", &format!("{LUT_SIZE}u"))
}

/// Whether a view's looks show an Advanced surface through OCIO.
fn wants_ocio(world: &WorldDraw) -> bool {
    world.looks.iter().any(|look| {
        look.style == crate::view_display::Style::Advanced
            && look.advanced.color_space == ColorSpace::Ocio
    })
}

impl ViewportGpu {
    #[cfg(test)]
    pub(crate) fn colour_lut_bytes(&self) -> u64 {
        self.colour_lut.bytes
    }

    /// The table on the card for a picture's key: whether there is one,
    /// and which config it came from (two configs' tables are the same
    /// size but draw differently).
    pub(super) fn colour_lut_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = operandi_core::fxhash::FxHasher::default();
        self.colour_lut.bytes.hash(&mut h);
        self.colour_lut.source.hash(&mut h);
        h.finish()
    }

    /// Makes the OCIO table the first time a view needs it and the card
    /// has room, and again when the scene's config changes. Returns
    /// whether the scene group must be rebuilt.
    pub(super) fn sync_colour_lut(&mut self, world: &WorldDraw) -> bool {
        let wanted = config();
        // A table for another config (or none now): give its room back.
        let stale = self.colour_lut.bytes != 0 && self.colour_lut.source != wanted;
        if stale {
            self.optional_surface_headroom += self.colour_lut.bytes;
            self.colour_lut = Lut::placeholder(&self.state.device);
        }
        if self.colour_lut.bytes != 0
            || !wants_ocio(world)
            || lut_bytes() > self.optional_surface_headroom
        {
            return stale;
        }
        let (Some(source), Some(table)) = (wanted, table()) else {
            // Standard: OCIO views draw as sRGB, which is what they show.
            return stale;
        };
        let table = match table {
            Ok(table) => table,
            Err(error) => {
                // Once per config and run: a broken config isn't retried.
                if self.colour_lut_failed.insert(source) {
                    crate::log_ring::log_line!("OCIO views draw as sRGB. {error}");
                }
                return stale;
            }
        };
        self.colour_lut = Lut::new(&self.state.device, &table, source);
        self.optional_surface_headroom -= self.colour_lut.bytes;
        crate::log_ring::log_line!("OCIO viewport colour: {}", table.label);
        true
    }

    /// Memory pressure: OCIO views draw as sRGB until there is room again.
    pub(super) fn drop_colour_lut(&mut self) -> bool {
        if self.colour_lut.bytes == 0 {
            return false;
        }
        self.colour_lut = Lut::placeholder(&self.state.device);
        self.rebuild_scene_group();
        for target in self.targets.values_mut() {
            target.drawn = None;
        }
        true
    }
}
