//! Runs bake items (core `render/bake_items`): one render job per item and UDIM
//! tile, one after another in the Render window. Each bake is kept there
//! like a render, whether or not the item saves files. A texture bake item
//! has a job per texture instead (render_texture_bakes.rs).
use crate::Operandi;
use crate::exr_multilayer::{self, OutputLayer};
use crate::image_viewer::{self, OutputMeta, SaveFormat, Slot, ViewTransform};
use crate::render_finish::Finish;
use crate::render_texture_bakes::{WaitingTexture, bake_texture, is_normal};
use crate::render_ui::{Finished, Job, JobInfo};
use glam::DVec3;
use operandi_core::Scene;
use operandi_core::bake::padding::DilationMap;
use operandi_core::bake_items::checks::{bake_problems, texture_problems};
use operandi_core::bake_items::files::bake_files;
use operandi_core::bake_items::textures::TextureBake;
use operandi_core::bake_items::{
    BakeFormat, BakeItem, BakeKind, BakePlan, BakeRequest, DEFAULT_BORDER, FIRST_TILE,
};
use operandi_core::evaluate::Purpose;
use operandi_core::shader_tree::{NodeId, OutputEffect};
use operandi_core::texture_locator::TangentType;
use operandi_cycles::bake::tangents::{FLAT, tangent_normals};
use operandi_cycles::bake::{BakeMeshes, BakeSetup, BakeSources, Baked, bake_meshes};
use operandi_cycles::{RenderControl, Settings};
use std::collections::VecDeque;
use std::path::PathBuf;

/// The function that bakes; tests swap in a stand-in for Cycles.
pub(crate) type Baker =
    fn(&BakeMeshes, &BakeSetup, &Settings, &RenderControl) -> operandi_core::Result<Baked>;

/// The part of a bake item one job bakes.
#[derive(Clone, Copy)]
enum Part {
    /// Its outputs in this UDIM tile.
    Tile(u32),
    /// This Image Map layer.
    Texture(NodeId),
}

/// Bake items being baked.
#[derive(Default)]
pub(crate) struct BakeRun {
    /// Item ids and parts of the bakes still to start.
    waiting: VecDeque<(u64, Part)>,
    total: usize,
    done: usize,
    /// `RenderState::finished` when the bake now running started.
    started: Option<u64>,
    /// The texture the bake now running goes into.
    texture: Option<WaitingTexture>,
    /// What was wrong with the items, for the status line.
    notes: Vec<String>,
    cancel: bool,
}

/// The files one bake writes.
struct BakeFiles {
    /// One per output, or a single one in a layered format.
    paths: Vec<PathBuf>,
    format: SaveFormat,
}

fn save_format(format: BakeFormat) -> SaveFormat {
    match format {
        BakeFormat::Png8 => SaveFormat::Png8,
        BakeFormat::Png16 => SaveFormat::Png16,
        BakeFormat::Jpeg => SaveFormat::Jpeg,
        BakeFormat::Tiff8 => SaveFormat::Tiff8,
        BakeFormat::Tiff16 => SaveFormat::Tiff16,
        BakeFormat::Exr => SaveFormat::Exr,
        BakeFormat::ExrLayered => SaveFormat::ExrMultilayer,
        BakeFormat::Hdr => SaveFormat::Hdr,
        BakeFormat::Tga => SaveFormat::Tga,
        BakeFormat::Bmp => SaveFormat::Bmp,
    }
}

impl Operandi {
    /// Every frame: takes bakes asked for and moves the running ones on.
    pub(crate) fn bake_frame(&mut self) {
        for request in std::mem::take(&mut self.editor.anim.bake_requests) {
            let busy = self.render.busy();
            match (request, &mut self.render.bakes) {
                (BakeRequest::Cancel, Some(run)) => {
                    run.cancel = true;
                    if let Some(job) = &self.render.job {
                        job.control.cancel();
                    }
                }
                (BakeRequest::Cancel, None) => self.status = "Nothing is baking".into(),
                (BakeRequest::Bake { .. }, Some(_)) => {
                    self.status = "A bake is already running".into()
                }
                (BakeRequest::Bake { .. }, None) if busy => {
                    self.status = "A render is already running".into();
                }
                (
                    BakeRequest::Bake {
                        items,
                        create_folders,
                    },
                    None,
                ) => self.start_bakes(&items, create_folders),
            }
        }
        self.bake_step();
    }

    /// Lines up `ids`' bakes. An item with a problem that stops it is left
    /// out, and the others still bake.
    fn start_bakes(&mut self, ids: &[u64], create_folders: bool) {
        let mut run = BakeRun::default();
        {
            let scene = self.editor.evaluated(Purpose::Final);
            for item in ids.iter().filter_map(|&id| scene.bake_item(id)) {
                if let Some(folder) = item.missing_folder().filter(|_| create_folders)
                    && let Err(e) = std::fs::create_dir_all(folder)
                {
                    let why = format!("Couldn't make {}: {e}", folder.display());
                    run.notes.push(format!("{}: {why}", item.name));
                }
                let problems = bake_problems(&scene, item);
                let notes = problems
                    .iter()
                    .map(|p| format!("{}: {}", item.name, p.text));
                run.notes.extend(notes);
                if !problems.iter().any(|p| p.stops) {
                    run.waiting
                        .extend(parts(&scene, item).map(|part| (item.id, part)));
                }
            }
        }
        run.total = run.waiting.len();
        self.render.bakes = Some(run);
    }

    /// Notes a finished bake and starts the next one.
    fn bake_step(&mut self) {
        // A tool in use keeps the scene from changing: a baked texture waits
        // for it.
        let waits = |run: &BakeRun| run.texture.is_some() && self.editor.require_idle().is_err();
        if self.render.busy() || self.render.bakes.as_ref().is_some_and(waits) {
            return;
        }
        let Some(mut run) = self.render.bakes.take() else {
            return;
        };
        if run
            .started
            .take()
            .is_some_and(|before| self.render.finished > before)
        {
            if let Some(Err(e)) = &self.render.last {
                let why = if run.cancel { None } else { Some(e.clone()) };
                return self.finish_bakes(run, why);
            }
            if let Some(texture) = run.texture.take()
                && let Err(e) = self.fill_texture(texture)
            {
                return self.finish_bakes(run, Some(e));
            }
            run.done += 1;
        }
        let next = if run.cancel {
            None
        } else {
            run.waiting.pop_front()
        };
        let Some((id, part)) = next else {
            return self.finish_bakes(run, None);
        };
        self.render.open = true;
        // RP-Q9: never two Cycles renders flat out; the Preview waits.
        self.hold_preview_for_final();
        run.started = Some(self.render.finished);
        match self.start_bake(id, part) {
            Ok((name, texture)) => {
                run.texture = texture;
                self.watch_render_card(true);
                self.status = format!("Baking {name}, {} of {}…", run.done + 1, run.total);
                self.render.bakes = Some(run);
            }
            Err(e) => {
                self.release_preview_after_final();
                self.finish_bakes(run, Some(e));
            }
        }
    }

    fn finish_bakes(&mut self, run: BakeRun, error: Option<String>) {
        let bakes = |n: usize| {
            if n == 1 {
                "1 bake".into()
            } else {
                format!("{n} bakes")
            }
        };
        let what = match error {
            Some(e) => format!("Baking stopped after {}: {e}", bakes(run.done)),
            None if run.cancel => format!("Baking cancelled after {}", bakes(run.done)),
            None if run.total == 0 => "Nothing was baked".into(),
            None => format!("Finished {}", bakes(run.done)),
        };
        let lines: Vec<String> = std::iter::once(what).chain(run.notes).collect();
        self.status = lines.join(" · ");
    }

    /// Starts one bake as the Render window's job; returns its name and the
    /// texture it goes into.
    fn start_bake(
        &mut self,
        id: u64,
        part: Part,
    ) -> Result<(String, Option<WaitingTexture>), String> {
        let Prepared {
            item,
            mut plan,
            texture,
            tile,
        } = {
            let scene = self.editor.evaluated(Purpose::Final);
            Prepared::new(&scene, id, part)?
        };
        self.name_painted_files(&mut plan.scene);
        let texture = texture.map(|t| self.texture_job(t)).transpose()?;
        let (name, width, height) = match &texture {
            Some((job, _)) => (
                format!("{}: {}", item.name, job.bake.name),
                job.layout.width,
                job.layout.height,
            ),
            None => (item.name.clone(), item.width, item.height),
        };
        let setup = BakeSetup {
            uv_map: item.uv_map.clone(),
            targets: plan.targets.clone(),
            tile,
            sources: plan.sources.clone().map(|items| BakeSources {
                items,
                distance: item.distance,
                cage: Some(item.cage.clone()).filter(|c| !c.is_empty()),
            }),
            geometry_only: (texture.as_ref()).is_some_and(|(job, _)| is_normal(&job.bake)),
        };
        let mut meshes = bake_meshes(&plan.scene, &setup)?;
        // Only shading that looks at the camera reads the view.
        let view = self.render_frame(self.render.pixels_per_point).map(|f| f.2);
        let mut settings = operandi_cycles::final_settings(
            &plan.scene,
            width,
            height,
            view.unwrap_or_else(|_| straight_view()),
            &plan.outputs,
        );
        settings.threads = self.render_preferences.render_threads();
        let output_context = operandi_cycles::OutputContext::of(&plan.scene, &settings);
        operandi_cycles::prepare_outputs(
            &mut settings,
            &mut meshes.rendered,
            &plan.outputs,
            &output_context,
        );
        self.start_picture(false, width, height, &mut settings);
        self.render.viewer.show_live();
        let slot = Slot {
            id: self.render.history.reserve_id(),
            ..Default::default()
        };
        let cache = self.render.history.folder.clone();
        self.render.rendering_to = Some(slot.output_file(&cache, 0));
        let info = JobInfo {
            slot: slot.id,
            samples_total: settings.samples,
            triangles: meshes
                .rendered
                .iter()
                .map(|m| m.triangles.len() as u64)
                .sum(),
            camera: format!("{name} (bake)"),
            scene: self.scene_label(),
        };
        let files = (item.save && texture.is_none()).then(|| bake_paths(&plan, &item, tile));
        let finish = Finish {
            outputs: plan.outputs,
            output_context,
            background: None,
            slot_id: slot.id,
            cache,
            thumb_view: self.render.prefs.default_view,
            path: None,
            post: Default::default(),
            image_options: self.file_io_preferences.image(),
        };
        let baker = self.render.baker;
        let (job, waiting) = texture.unzip();
        self.render.job = Some(Job::start(info, move |control| {
            if let Some(job) = job {
                return bake_texture(job, baker, &meshes, &setup, &settings, finish, control);
            }
            let baked = render_bake(baker, &meshes, &setup, &settings, &finish, control)?;
            let tangent = plan.tangent_normal.map(|k| {
                let vectors = TangentType::DpduDpdv;
                (k, tangent_normals(&meshes, &setup, &baked, vectors))
            });
            finish_bake(&finish, baked, tangent, files.as_ref())
        })?);
        Ok((name, waiting))
    }
}

/// The jobs `item` takes: one per UDIM tile, or per texture that can bake.
fn parts(scene: &Scene, item: &BakeItem) -> impl Iterator<Item = Part> {
    let bakes = |layer: &NodeId| {
        let problems = texture_problems(scene, item, *layer);
        !problems.iter().any(|p| p.stops)
    };
    let parts: Vec<Part> = match item.kind {
        BakeKind::Outputs => item.tiles().map(Part::Tile).collect(),
        BakeKind::Textures => {
            let textures = item.textures.iter().copied().filter(bakes);
            textures.map(Part::Texture).collect()
        }
    };
    parts.into_iter()
}

/// What one job reads from the scene.
struct Prepared {
    /// The item, for a texture with its UV map.
    item: BakeItem,
    plan: BakePlan,
    texture: Option<TextureBake>,
    tile: u32,
}

impl Prepared {
    fn new(scene: &Scene, id: u64, part: Part) -> Result<Self, String> {
        let item = scene.bake_item(id).ok_or("The bake item is gone")?;
        Ok(match part {
            Part::Tile(tile) => Self {
                item: item.clone(),
                plan: BakePlan::new(scene, item),
                texture: None,
                tile,
            },
            Part::Texture(layer) => {
                let bake = TextureBake::new(scene, item, layer)?;
                Self {
                    item: bake.item.clone(),
                    plan: bake.plan(scene),
                    texture: Some(bake),
                    tile: FIRST_TILE,
                }
            }
        })
    }
}

/// The view a bake takes when the scene has no camera and the viewport
/// can't be rendered through: straight ahead from the origin.
fn straight_view() -> operandi_cycles::View {
    /// A 90 degree field of view.
    const HALF_HEIGHT_TAN: f64 = 1.0;
    let [x, y, z] = [DVec3::X, DVec3::Y, DVec3::Z];
    operandi_cycles::View::perspective(DVec3::ZERO, x, y, -z, HALF_HEIGHT_TAN)
}

fn bake_paths(plan: &BakePlan, item: &BakeItem, tile: u32) -> BakeFiles {
    let names: Vec<&str> = plan.outputs.iter().map(|o| o.name.as_str()).collect();
    BakeFiles {
        paths: bake_files(&plan.scene, item, &names, tile),
        format: save_format(item.format),
    }
}

/// The bake, then the lamps-only helper bake some outputs need
/// (`Finish::render` for renders).
fn render_bake(
    baker: Baker,
    meshes: &BakeMeshes,
    setup: &BakeSetup,
    settings: &Settings,
    finish: &Finish,
    control: &RenderControl,
) -> operandi_core::Result<Baked> {
    let mut baked = baker(meshes, setup, settings, control)?;
    if let Some(helper) = operandi_cycles::unshadowed_settings(settings, &finish.outputs) {
        control.set_step(Some(operandi_cycles::UNSHADOWED_STEP));
        let done = baker(meshes, setup, &helper, control);
        control.set_step(None);
        operandi_cycles::attach_unshadowed(&mut baked.image, done?.image);
    }
    Ok(baked)
}

/// Makes the outputs' pictures with their borders, writes the files and
/// keeps the bake for the Render window. `tangent` is the tangent space
/// normal map and its place among the outputs.
fn finish_bake(
    finish: &Finish,
    baked: Baked,
    tangent: Option<(usize, Vec<f32>)>,
    files: Option<&BakeFiles>,
) -> Finished {
    let Baked { mut image, covered } = baked;
    let mut pictures =
        operandi_cycles::output_pictures_in(&finish.outputs, &image, &finish.output_context);
    let map_at = tangent.map(|(k, map)| {
        pictures[k].1 = map;
        k
    });
    let border = DilationMap::cut_corners(&covered, image.width, image.height, DEFAULT_BORDER - 1);
    let groups = image.light_groups.iter_mut().map(|(_, p)| p);
    let all = pictures.iter_mut().map(|(_, p)| p).chain(groups);
    for picture in all.chain([&mut image.rgba]) {
        add_border(picture, &covered, &border);
    }
    if let Some(k) = map_at {
        fill_empty(&mut pictures[k].1, FLAT);
    }
    if let Some(files) = files {
        write_files(finish, &image, &pictures, files)?;
    }
    let mut done = finish.keep(image, pictures)?;
    done.saved = files.and_then(|f| f.paths.first().cloned());
    Ok(done)
}

/// Gives a baked picture its border: solid where the UVs are and around
/// them, transparent black everywhere else.
pub(crate) fn add_border(picture: &mut [f32], covered: &[bool], border: &DilationMap) {
    for (pixel, &covered) in picture.as_chunks_mut::<4>().0.iter_mut().zip(covered) {
        *pixel = match covered {
            true => [pixel[0], pixel[1], pixel[2], 1.0],
            false => [0.0; 4],
        };
    }
    border.apply(picture, 4);
}

/// Makes what a baked picture leaves transparent solid `color`.
pub(crate) fn fill_empty(picture: &mut [f32], color: [f32; 3]) {
    for pixel in picture.as_chunks_mut::<4>().0 {
        if pixel[3] == 0.0 {
            *pixel = [color[0], color[1], color[2], 1.0];
        }
    }
}

fn write_files(
    finish: &Finish,
    image: &operandi_cycles::Image,
    pictures: &[(String, Vec<f32>)],
    files: &BakeFiles,
) -> Result<(), String> {
    let (width, height) = (image.width, image.height);
    if files.format == SaveFormat::ExrMultilayer {
        return write_layers(finish, image, pictures, files);
    }
    for ((path, (_, rgba)), output) in files.paths.iter().zip(pictures).zip(&finish.outputs) {
        image_viewer::save_output(
            path,
            rgba,
            width,
            height,
            files.format,
            OutputMeta::of(output),
            ViewTransform::Srgb,
            finish.image_options,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Every output in one OpenEXR file, the first Final Color as its main
/// picture and the others as layers of their own names.
fn write_layers(
    finish: &Finish,
    image: &operandi_cycles::Image,
    pictures: &[(String, Vec<f32>)],
    files: &BakeFiles,
) -> Result<(), String> {
    let path = files.paths.first().ok_or("There is no file to save to")?;
    let is_final =
        |o: &operandi_core::render_outputs::RenderOutput| o.effect == OutputEffect::FinalColor;
    let main = finish.outputs.iter().position(is_final);
    let encoded: Vec<Vec<f32>> = (finish.outputs.iter().zip(pictures))
        .map(|(output, (_, rgba))| {
            let meta = OutputMeta::of(output);
            match meta.writes_srgb(files.format, ViewTransform::Srgb) {
                true => image_viewer::srgb_floats(rgba),
                false => rgba.clone(),
            }
        })
        .collect();
    let mut layers: Vec<OutputLayer> = (encoded.iter().enumerate())
        .map(|(k, rgba)| OutputLayer {
            name: if Some(k) == main { "" } else { &pictures[k].0 },
            rgba,
            heat_map: finish.outputs[k].effect == OutputEffect::ShadedAaSamples,
        })
        .collect();
    // The main picture first, as a render's file has it.
    layers.sort_by_key(|l| !l.name.is_empty());
    let crypto = operandi_cycles::cryptomatte_layers(&finish.outputs, image);
    exr_multilayer::write(path, image.width, image.height, &layers, &crypto)
}
