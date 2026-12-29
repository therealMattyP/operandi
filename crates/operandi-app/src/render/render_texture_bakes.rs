//! Bakes into the images of Shader Tree textures (core
//! `render/bake_items/textures.rs`). A job per texture makes its map at the
//! image's size and the Render window keeps it like a render; the pixels go
//! into the image in the scene as one undo step. The image's file changes
//! only when the image is saved, as after painting on it.
use crate::render_bake_items::{Baker, add_border, fill_empty};
use crate::render_finish::Finish;
use crate::render_ui::Finished;
use crate::{Operandi, image_viewer};
use operandi_core::Command;
use operandi_core::bake::padding::DilationMap;
use operandi_core::bake_items::DEFAULT_BORDER;
use operandi_core::bake_items::textures::{TextureBake, TextureMap};
use operandi_core::paint::PaintEdit;
use operandi_core::paint::pixels::{Depth, Format, Layout, PaintImage};
use operandi_core::render_outputs::{OutputColorspace, OutputSettings, RenderOutput};
use operandi_core::shader_tree::{NodeId, OutputEffect};
use operandi_cycles::bake::displacement::{displacement, with_own_layers};
use operandi_cycles::bake::tangents::{FLAT, tangent_normals, world_normals};
use operandi_cycles::bake::{BakeMeshes, BakeSetup, Baked};
use operandi_cycles::{RenderControl, Settings};
use std::sync::{Arc, mpsc};

/// What the job that bakes a texture needs to know of it.
pub(crate) struct TextureJob {
    pub bake: TextureBake,
    /// The picture baked into.
    pub layout: Layout,
    /// The renderer reads the image as sRGB, so it is stored that way.
    srgb: bool,
    done: mpsc::Sender<PaintImage>,
}

/// A texture whose bake is running.
pub(crate) struct WaitingTexture {
    name: String,
    layer: NodeId,
    image: u64,
    baked: mpsc::Receiver<PaintImage>,
}

impl Operandi {
    /// Gets `bake` ready: loads its image, which gives the size.
    pub(crate) fn texture_job(
        &mut self,
        bake: TextureBake,
    ) -> Result<(TextureJob, WaitingTexture), String> {
        let named = |e: String| format!("{}: {e}", bake.name);
        let layout = self
            .editor
            .layer_picture(bake.layer)
            .map_err(named)?
            .layout();
        if layout.format == Format::Gray && is_normal(&bake) {
            return Err(named("A grey image can't hold a normal map".into()));
        }
        let srgb = bake.stores_srgb(&self.editor.scene, layout.depth == Depth::F32);
        let (done, baked) = mpsc::channel();
        let waiting = WaitingTexture {
            name: bake.name.clone(),
            layer: bake.layer,
            image: bake.image,
            baked,
        };
        let job = TextureJob {
            bake,
            layout,
            srgb,
            done,
        };
        Ok((job, waiting))
    }

    /// Puts a finished bake into its image, one undo step.
    pub(crate) fn fill_texture(&mut self, texture: WaitingTexture) -> Result<(), String> {
        let WaitingTexture {
            name,
            layer,
            image,
            baked,
        } = texture;
        let named = |e: &str| format!("{name}: {e}");
        let pixels = (baked.try_recv()).map_err(|_| named("The bake made no picture"))?;
        if operandi_core::paint::layer_image(&self.editor.scene, layer) != Some(image) {
            return Err(named("The texture shows another image now"));
        }
        let now = self.editor.layer_picture(layer).map_err(|e| named(&e))?;
        if now.layout() != pixels.layout() {
            return Err(named("The image changed size during the bake"));
        }
        let stored = self.run_ok(Command::Paint(PaintEdit::Stroke {
            image,
            via: Some(layer),
            pixels: Arc::new(pixels),
            label: format!("Bake {name}"),
        }));
        match stored {
            true => Ok(()),
            false => Err(named(&self.status)),
        }
    }
}

/// Bakes `job`'s texture and keeps the picture for the Render window.
pub(crate) fn bake_texture(
    job: TextureJob,
    baker: Baker,
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    settings: &Settings,
    mut finish: Finish,
    control: &RenderControl,
) -> Finished {
    let baked = match job.bake.map {
        TextureMap::Displacement if setup.sources.is_some() => {
            heights(baker, meshes, setup, settings, &finish, control)?
        }
        _ => baker(meshes, setup, settings, control)?,
    };
    let mut rgba = match job.bake.map {
        TextureMap::Value(_) => value_picture(&finish, &baked)?,
        TextureMap::Displacement if setup.sources.is_none() => value_picture(&finish, &baked)?,
        _ => texture_picture(&job.bake, meshes, setup, &baked),
    };
    let Baked { image, covered } = baked;
    let (width, height) = (image.width, image.height);
    add_border(
        &mut rgba,
        &covered,
        &DilationMap::cut_corners(&covered, width, height, DEFAULT_BORDER - 1),
    );
    match job.bake.map {
        TextureMap::TangentNormal => fill_empty(&mut rgba, FLAT),
        TextureMap::WorldNormal | TextureMap::Displacement => fill_empty(&mut rgba, [0.0; 3]),
        // Clear, so the layers below show there (TBE-06).
        TextureMap::Value(_) => {}
    }
    let mut pixels = PaintImage::new(job.layout)?;
    let stored = job.srgb.then(|| image_viewer::srgb_floats(&rgba));
    let stored = stored.as_deref().unwrap_or(&rgba);
    for (i, pixel) in stored.as_chunks::<4>().0.iter().enumerate() {
        pixels.set(i, *pixel);
    }
    // The scene may be gone by now; the Render window still keeps it.
    let _ = job.done.send(pixels);
    finish.outputs = vec![shown_output(&job.bake)];
    finish.keep(image, vec![(job.bake.name, rgba)])
}

/// How far the sources lie from the surface. Those with Displacement layers
/// of their own show those instead, which takes a render (TBE-10).
fn heights(
    baker: Baker,
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    settings: &Settings,
    finish: &Finish,
    control: &RenderControl,
) -> Result<Baked, String> {
    let mut baked = displacement(meshes, setup, settings, control)?;
    let own = with_own_layers(meshes, setup, settings.width, settings.height);
    if !own.contains(&true) {
        return Ok(baked);
    }
    let values = value_picture(finish, &baker(meshes, setup, settings, control)?)?;
    let pixels = baked.image.rgba.as_chunks_mut::<4>().0.iter_mut();
    let values = values.as_chunks::<4>().0.iter();
    for ((pixel, value), own) in pixels.zip(values).zip(own) {
        if own {
            *pixel = *value;
        }
    }
    Ok(baked)
}

/// The texture's map before its border.
fn texture_picture(
    bake: &TextureBake,
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    baked: &Baked,
) -> Vec<f32> {
    let mut rgba = match bake.map {
        TextureMap::TangentNormal => tangent_normals(meshes, setup, baked, bake.tangent),
        TextureMap::WorldNormal => world_normals(meshes, setup, baked),
        TextureMap::Displacement | TextureMap::Value(_) => baked.image.rgba.clone(),
    };
    if bake.invert_green {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[1] = 1.0 - pixel[1];
        }
    }
    rgba
}

/// The value the bake asked for as its one output.
fn value_picture(finish: &Finish, baked: &Baked) -> Result<Vec<f32>, String> {
    let context = &finish.output_context;
    let mut pictures =
        operandi_cycles::output_pictures_in(&finish.outputs, &baked.image, context).into_iter();
    let (_, rgba) = pictures.next().ok_or("The bake made no picture")?;
    Ok(rgba)
}

/// Whether `bake` makes a normal map, which needs no shading.
pub(crate) fn is_normal(bake: &TextureBake) -> bool {
    matches!(
        bake.map,
        TextureMap::TangentNormal | TextureMap::WorldNormal
    )
}

/// Stands for the texture as the Render window's main picture, shown as
/// the plain numbers it holds.
fn shown_output(bake: &TextureBake) -> RenderOutput {
    RenderOutput {
        id: bake.layer,
        name: bake.name.clone(),
        effect: OutputEffect::FinalColor,
        settings: OutputSettings {
            colorspace: OutputColorspace::Linear,
            ..Default::default()
        },
        in_group: false,
    }
}
