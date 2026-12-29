//! `operandi.lwFile`: LightWave file exports that write a new file and
//! never change the open document (UIC-160, UIC-162, UIC-225).
//!
//! - `sceneCopy` / `rigCopy`: the selected original items' transform, or
//!   rig and morph, edits saved into a new LWSC 8 sibling of their shot
//!   (lws/copy.rs).
//! - `sourceMaterialX`: an imported LWO3 material's archived network as a
//!   new .mtlx (lw_material.rs).
//! - `bake`: one channel of the selected mesh's current material baked to
//!   a new PNG, optionally on a background thread with progress
//!   (lw_material.rs).
use crate::command_args;
use crate::interchange::lw_material::{self, Bake, Channel, Stage};
use crate::{Editor, Result, Scene};
use std::path::Path;

pub const ACTIONS: &[&str] = &["sceneCopy", "rigCopy", "sourceMaterialX", "bake"];
pub const CHANNELS: &[&str] = &["baseColor", "roughness", "metallic", "opacity", "normalMap"];
const FIELDS: &[&str] = &[
    "action",
    "file",
    "shot",
    "material",
    "uvMap",
    "channel",
    "width",
    "height",
    "padding",
    "imageRoot",
    "background",
    "udim",
];
// Indexes into FIELDS.
const FILE: usize = 1;
const SHOT: usize = 2;
const MATERIAL: usize = 3;
const UV_MAP: usize = 4;
const CHANNEL: usize = 5;
const WIDTH: usize = 6;
const HEIGHT: usize = 7;
const PADDING: usize = 8;
const IMAGE_ROOT: usize = 9;
const BACKGROUND: usize = 10;
const UDIM: usize = 11;

/// A bake to run off the main thread: a snapshot of the scene and the
/// bound arguments. The live editor never crosses threads.
pub struct PendingBake {
    scene: Scene,
    values: Vec<Option<String>>,
}

impl PendingBake {
    pub fn run(self, progress: &mut dyn FnMut(Stage) -> bool) -> Result<String> {
        Invocation {
            action: "bake",
            values: self.values.iter().map(Option::as_deref).collect(),
        }
        .material(&self.scene, progress)
    }
}

/// One bound `operandi.lwFile` line.
pub struct Invocation<'a> {
    action: &'static str,
    values: Vec<Option<&'a str>>,
}

impl<'a> Invocation<'a> {
    pub fn bind(args: &'a [String]) -> Result<Self> {
        let values = command_args::bind("operandi.lwFile", args, FIELDS)?;
        let action = ACTIONS[command_args::choice(
            "action",
            values[0].ok_or("action is required: sceneCopy, rigCopy, sourceMaterialX or bake")?,
            ACTIONS,
        )?];
        if action != "bake" && values[BACKGROUND].is_some() {
            return Err("Only a material bake can run in the background".into());
        }
        let material = matches!(action, "sourceMaterialX" | "bake");
        if material && values[SHOT].is_some() {
            return Err("Material exports take no shot".into());
        }
        if !material && values[MATERIAL..].iter().any(Option::is_some) {
            return Err("Material arguments need action:bake or action:sourceMaterialX".into());
        }
        Ok(Self { action, values })
    }

    pub fn action(&self) -> &'static str {
        self.action
    }

    fn required(&self, i: usize) -> Result<&str> {
        self.values[i]
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("{} is required", FIELDS[i]))
    }

    fn ready(editor: &Editor) -> Result<()> {
        if !editor.backup_ready() || editor.session.has_active_task() {
            return Err("Finish the active tool or selection before exporting".into());
        }
        Ok(())
    }

    /// With `background:true`, the bake to hand to a worker thread.
    pub fn background(&self, editor: &Editor) -> Result<Option<PendingBake>> {
        if !command_args::boolean("background", self.values[BACKGROUND].unwrap_or("false"))? {
            return Ok(None);
        }
        Self::ready(editor)?;
        Ok(Some(PendingBake {
            scene: editor.scene.clone(),
            values: self.values.iter().map(|v| v.map(str::to_owned)).collect(),
        }))
    }

    pub fn execute(
        &self,
        editor: &mut Editor,
        progress: &mut dyn FnMut(Stage) -> bool,
    ) -> Result<String> {
        Self::ready(editor)?;
        match self.action {
            "sceneCopy" | "rigCopy" => self.scene_copy(&editor.scene),
            _ => self.material(&editor.scene, progress),
        }
    }

    fn scene_copy(&self, scene: &Scene) -> Result<String> {
        let file = Path::new(self.required(FILE)?);
        let original = Path::new(self.values[SHOT].ok_or("Choose the original LWSC 8 shot")?);
        if self.action == "rigCopy" {
            let saved = super::lws::save_rig_copy(scene, original, file)?;
            if saved.items == 0 {
                return Ok("No changes to selected rig controls. No file written".into());
            }
            return Ok(format!(
                "Saved selected rig edits to {}. Motion channels changed {}. Setup vectors changed {}. Morph amounts changed {}. Source objects unchanged.",
                file.display(),
                saved.channels,
                saved.rest_vectors,
                saved.morphs
            ));
        }
        let saved = super::lws::save_layout_copy(scene, original, file)?;
        if saved.items == 0 {
            return Ok("No changes to selected transforms. No file written".into());
        }
        let mut message = format!(
            "Saved selected transforms to {}. Motion channels changed {}. Pivot positions changed {}.",
            file.display(),
            saved.channels,
            saved.pivots
        );
        if saved.folded > 0 {
            message.push_str(" Pivot rotation converted to static rotation and scale.");
        }
        Ok(message)
    }

    fn material(&self, scene: &Scene, progress: &mut dyn FnMut(Stage) -> bool) -> Result<String> {
        let output = Path::new(self.required(FILE)?);
        let material = self.required(MATERIAL)?;
        let (mut status, notes) = if self.action == "sourceMaterialX" {
            if self.values[UV_MAP..].iter().any(Option::is_some) {
                return Err("Source MaterialX takes only material and file".into());
            }
            let notes = lw_material::write_source(scene, material, output)?;
            (
                format!("Converted archived {material} to {}", output.display()),
                notes,
            )
        } else {
            self.bake(scene, material, output, progress)?
        };
        for note in notes {
            status.push('\n');
            status.push_str(&note);
        }
        Ok(status)
    }

    fn bake(
        &self,
        scene: &Scene,
        material: &str,
        output: &Path,
        progress: &mut dyn FnMut(Stage) -> bool,
    ) -> Result<(String, Vec<String>)> {
        let selected = scene.selected_items();
        let [item] = selected.as_slice() else {
            return Err("Select one mesh to bake".into());
        };
        let channel = [
            Channel::BaseColor,
            Channel::Roughness,
            Channel::Metallic,
            Channel::Opacity,
            Channel::NormalMap,
        ][command_args::choice("channel", self.required(CHANNEL)?, CHANNELS)?];
        let number = |i: usize| {
            self.required(i)?
                .parse::<u32>()
                .map_err(|_| format!("{} needs a non-negative whole number", FIELDS[i]))
        };
        let job = Bake {
            item: *item,
            material,
            uv_map: self.required(UV_MAP)?,
            channel,
            size: [number(WIDTH)?, number(HEIGHT)?],
            padding: if self.values[PADDING].is_some() {
                number(PADDING)?
            } else {
                0
            },
            image_root: self.values[IMAGE_ROOT]
                .filter(|s| !s.is_empty())
                .map(Path::new),
            output,
        };
        // Zero keeps the strict single-tile layout check.
        let udim = if self.values[UDIM].is_some() {
            number(UDIM)?
        } else {
            0
        };
        let report = if udim == 0 {
            lw_material::bake(scene, &job, progress)?
        } else {
            lw_material::bake_tile(scene, &job, udim, progress)?
        };
        let tile = if udim == 0 {
            String::new()
        } else {
            format!(" on tile {udim}")
        };
        Ok((
            format!(
                "Baked {material} {channel:?}{tile} from the current material to {} ({} covered, {} clipped, {} pictures)",
                output.display(),
                report.covered,
                report.clipped,
                report.images
            ),
            report.notes,
        ))
    }
}

impl Editor {
    /// Runs one `operandi.lwFile` line in the foreground (scripts, tests).
    pub fn lw_file_line(&mut self, args: &[String]) -> Result<String> {
        Invocation::bind(args)?.execute(self, &mut |_| true)
    }
}
