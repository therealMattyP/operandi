//! Renders through a kit's renderer (renderer kits slice A; helper
//! protocol 2 in `operandi_core::kit_render`).
//!
//! [`render`] takes the same meshes and settings a Cycles render would,
//! writes them as a render snapshot, runs the kit's helper and reads its
//! pictures back into an [`Image`] whose passes are the ones the Render
//! Outputs read (`kit_outputs`). From there the picture goes the way a
//! Cycles one does: output processing, the Render window, saving.
use super::{Image, Pass, RenderControl, RenderMesh, Settings, kit_outputs, snapshot};
use operandi_core::Result;
use operandi_core::kit_render::{self, HelperLine, KitRenderer};
use operandi_core::render_snapshot;
use std::path::Path;

/// Register the snapshot builder with core, so `operandi.render.snapshot`
/// works wherever this crate is linked. Call once at start-up.
pub fn install() {
    render_snapshot::set_builder(snapshot::build);
}

/// Render one frame with `renderer`. `prepared` is the snapshot's
/// scene-reading part (`snapshot::prepare`, made where the scene is);
/// `base` is the picture a region render paints into.
pub fn render(
    renderer: &KitRenderer,
    prepared: snapshot::Prepared,
    meshes: &[RenderMesh],
    settings: &Settings,
    base: Option<Vec<f32>>,
    control: &RenderControl,
) -> Result<Image> {
    if prepared.needs_baking() {
        control.set_status(Some(format!(
            "{}: baking the materials' pictures",
            renderer.label
        )));
    }
    let snapshot = snapshot::finish(prepared, meshes);
    let names = snapshot.render.outputs.clone();
    let frame = snapshot.frame;
    let snap_dir = render_snapshot::scratch_folder("render-snapshot")?;
    let out_dir = render_snapshot::scratch_folder("render-output")?;
    control.set_status(Some(format!("{}: writing the scene", renderer.label)));
    let result = render_snapshot::write(&snapshot, &snap_dir).and_then(|()| {
        control.set_status(Some(format!("{}: rendering", renderer.label)));
        let total = settings.samples.max(1);
        let finish_or_cancel = || control.cancelled() || control.finish_requested();
        let run = kit_render::run_frame(
            renderer,
            &snap_dir,
            &out_dir,
            frame,
            &names,
            &finish_or_cancel,
            &mut |line| match line {
                HelperLine::Note(n) => control.add_note(n.clone()),
                HelperLine::Progress(p) => control.report_fraction(*p, total),
                HelperLine::Status(s) => {
                    control.set_status(Some(format!("{}: {s}", renderer.label)))
                }
                // The window shows the picture when the frame ends.
                HelperLine::Picture(_) => {}
                HelperLine::Partial(file) => show_partial(&out_dir.join(file), settings, control),
                HelperLine::Tiles(tiles) => control.set_tiles(tiles.clone()),
            },
        );
        control.set_tiles(Vec::new());
        let run = run?;
        for n in &snapshot.notes {
            control.add_note(n.clone());
        }
        for missing in &run.missing {
            control.add_note(format!("{} wrote no {missing} picture", renderer.label));
        }
        if run.cancelled {
            control.add_note(format!("{} (cancelled)", renderer.label));
        }
        read_image(renderer, &run, settings, base)
    });
    control.set_status(None);
    if kit_render::keep_folders() {
        control.add_note(format!(
            "Snapshot kept in {}, pictures in {}",
            snap_dir.display(),
            out_dir.display()
        ));
    } else {
        let _ = std::fs::remove_dir_all(&snap_dir);
        let _ = std::fs::remove_dir_all(&out_dir);
    }
    result
}

/// A `partial:` picture into the Render window: the rendered area of it
/// (the region, or the whole frame). One that can't be read yet (half
/// written, the wrong size) is skipped; the next one comes soon.
fn show_partial(file: &Path, settings: &Settings, control: &RenderControl) {
    let (w, h) = (settings.width, settings.height);
    let Ok(rgba) = read_picture(file, w, h, false) else {
        return;
    };
    match settings.region {
        None => control.show_preview(&rgba),
        Some(r) => {
            let mut area = Vec::with_capacity(r.width as usize * r.height as usize * 4);
            for y in r.y..r.y + r.height {
                let row = (y * w + r.x) as usize * 4;
                area.extend_from_slice(&rgba[row..row + r.width as usize * 4]);
            }
            control.show_preview(&area);
        }
    }
}

/// The helper's pictures as an [`Image`].
fn read_image(
    renderer: &KitRenderer,
    run: &kit_render::FrameRun,
    settings: &Settings,
    base: Option<Vec<f32>>,
) -> Result<Image> {
    let (w, h) = (settings.width, settings.height);
    let who = &renderer.label;
    let mut rgba = read_picture(&run.combined, w, h, false).map_err(|e| format!("{who}: {e}"))?;
    // A region render keeps the rest of the earlier picture.
    if let (Some(region), Some(mut picture)) = (settings.region, base)
        && picture.len() == rgba.len()
    {
        for y in region.y..region.y + region.height {
            let row = (y * w + region.x) as usize * 4;
            let len = region.width as usize * 4;
            picture[row..row + len].copy_from_slice(&rgba[row..row + len]);
        }
        rgba = picture;
    }
    let mut passes: Vec<(Pass, Vec<f32>)> = Vec::new();
    for (name, file) in &run.outputs {
        let Some(pass) = kit_outputs::name_pass(name) else {
            continue;
        };
        let scalar = render_snapshot::SCALAR_OUTPUTS.contains(&name.as_str());
        let picture =
            read_picture(file, w, h, scalar).map_err(|e| format!("{who}: {name}: {e}"))?;
        passes.push((pass, picture));
    }
    // Asked for but not written: empty, as a Cycles pass with nothing in it.
    for name in &run.missing {
        if let Some(pass) = kit_outputs::name_pass(name) {
            passes.push((pass, vec![0.0; rgba.len()]));
        }
    }
    Ok(Image {
        width: w,
        height: h,
        rgba,
        device: kit_device(who, &renderer.kit_id),
        used_gpu: false,
        // The kit's own business: Operandi doesn't denoise its pictures.
        denoised: false,
        samples: settings.samples,
        light_groups: Vec::new(),
        passes,
        values: Vec::new(),
        cryptomatte_manifests: Vec::new(),
    })
}

/// What a kit renderer's picture names as its device: the renderer and its
/// kit. Operandi doesn't know whether a kit renderer ran on the CPU or the
/// graphics card (3Delight and Arnold use the CPU, Storm the GPU), so it
/// says neither ([`is_kit_device`]).
pub fn kit_device(renderer: &str, kit_id: &str) -> String {
    format!("{renderer} (kit {kit_id})")
}

/// Whether `device` is a kit renderer's ([`kit_device`]).
pub fn is_kit_device(device: &str) -> bool {
    device.ends_with(')') && device.contains(" (kit ")
}

/// A picture the helper wrote, as linear RGBA top row first: EXR (colour
/// channels R, G, B and A, or one channel Y or R for a scalar output) or
/// an sRGB 8-bit PNG (combined only).
pub fn read_picture(path: &Path, width: u32, height: u32, scalar: bool) -> Result<Vec<f32>> {
    let n = width as usize * height as usize;
    let is_png = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"));
    let pixels = if is_png {
        read_png(path)?
    } else {
        read_exr(path, scalar)?
    };
    let (pw, ph, rgba) = pixels;
    if (pw, ph) != (width, height) {
        return Err(format!(
            "{} is {pw} × {ph}; the render is {width} × {height}",
            path.file_name()
                .map_or_else(String::new, |f| f.to_string_lossy().into_owned())
        ));
    }
    debug_assert_eq!(rgba.len(), n * 4);
    Ok(rgba)
}

type Picture = (u32, u32, Vec<f32>);

fn read_exr(path: &Path, scalar: bool) -> Result<Picture> {
    let image = exr::prelude::read_first_flat_layer_from_file(path)
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let layer = &image.layer_data;
    let (w, h) = (layer.size.width(), layer.size.height());
    let n = w * h;
    let channel = |names: &[&str]| -> Option<Vec<f32>> {
        layer
            .channel_data
            .list
            .iter()
            .find(|c| names.iter().any(|n| c.name.eq(n)))
            .map(|c| c.sample_data.values_as_f32().collect())
    };
    let mut rgba = vec![0f32; n * 4];
    if scalar {
        let v = channel(&["Y", "R", "Z", "V"]).ok_or("a scalar output needs a Y or R channel")?;
        for i in 0..n {
            rgba[i * 4..i * 4 + 3].fill(v[i]);
            rgba[i * 4 + 3] = 1.0;
        }
    } else {
        let r = channel(&["R"]).ok_or("no R channel")?;
        let g = channel(&["G"]).unwrap_or_else(|| r.clone());
        let b = channel(&["B"]).unwrap_or_else(|| r.clone());
        let a = channel(&["A"]);
        for i in 0..n {
            rgba[i * 4] = r[i];
            rgba[i * 4 + 1] = g[i];
            rgba[i * 4 + 2] = b[i];
            rgba[i * 4 + 3] = a.as_ref().map_or(1.0, |a| a[i]);
        }
    }
    Ok((w as u32, h as u32, rgba))
}

fn read_png(path: &Path) -> Result<Picture> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let channels = info.color_type.samples();
    let (w, h) = (info.width, info.height);
    let n = w as usize * h as usize;
    let decode = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let mut rgba = vec![0f32; n * 4];
    for i in 0..n {
        let px = &buf[i * channels..i * channels + channels];
        let (rgb, a) = match channels {
            1 => ([px[0]; 3], 255),
            2 => ([px[0]; 3], px[1]),
            3 => ([px[0], px[1], px[2]], 255),
            _ => ([px[0], px[1], px[2]], px[3]),
        };
        for k in 0..3 {
            rgba[i * 4 + k] = decode(rgb[k]);
        }
        rgba[i * 4 + 3] = f32::from(a) / 255.0;
    }
    Ok((w, h, rgba))
}
