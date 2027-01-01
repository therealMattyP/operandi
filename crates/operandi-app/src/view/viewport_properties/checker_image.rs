//! Viewport Properties: which picture the view's UV Checker shows
//! (UVC-06, 11, 18): one of ours, or any picture file. The rows follow the
//! Matcap ones, and run `operandi.view3d.checkerImage` (UIC-164).
use super::view3d::braced;
use super::*;
use crate::graphics::checker_picture::{BUILT_IN, Picture};

pub(super) const COMMAND: &str = "operandi.view3d.checkerImage";
#[cfg(test)]
pub(super) const KEYS: [&str; 3] = [key::CHECKER_IMAGE, key::CHECKER_FILE, key::CHECKER_LOAD];
/// The menu's last entry: any picture file.
const CUSTOM: usize = BUILT_IN.len();

/// The menu of pictures, then for Custom Image the file's path and a button
/// to choose one.
pub(super) fn rows() -> Vec<Row> {
    let mut names: Vec<&str> = BUILT_IN.iter().map(|(_, label, _)| *label).collect();
    names.push("Custom Image");
    vec![
        Row::choice(key::CHECKER_IMAGE, "Checker Image", &names, 0)
            .tip("The picture Show UV Checker puts on the meshes (whole view). Picking one turns the checker on")
            .not_channel(),
        Row::text(key::CHECKER_FILE, "Custom Checker", "")
            .when(When::ChoiceIn(key::CHECKER_IMAGE, vec![CUSTOM]))
            .tip("A PNG, JPEG or EXR picture that fills one UV tile and repeats in the others")
            .not_channel(),
        Row::button(key::CHECKER_LOAD, "Load Checker…")
            .when(When::ChoiceIn(key::CHECKER_IMAGE, vec![CUSTOM]))
            .tip("Choose the checker's picture file"),
    ]
}

pub(super) fn fill(values: &mut Values, picture: Picture) {
    values.set(key::CHECKER_IMAGE, Value::Choice(picture.menu_index()));
    let path = picture.path().map(|p| p.display().to_string());
    values.set(key::CHECKER_FILE, Value::Text(path.unwrap_or_default()));
}

/// The command an edited row runs, if `k` is one of these rows.
pub(super) fn line(values: &Values, k: &str) -> Option<String> {
    let image = values.text(key::CHECKER_FILE).trim().to_owned();
    let custom = |image: &str| match image {
        "" => format!("{COMMAND} name:custom"),
        _ => format!("{COMMAND} name:custom image:{}", braced(image)),
    };
    match k {
        key::CHECKER_IMAGE => Some(match BUILT_IN.get(values.choice(k)) {
            Some((name, ..)) => format!("{COMMAND} name:{name}"),
            None => custom(&image),
        }),
        // An empty field changes nothing.
        key::CHECKER_FILE => (!image.is_empty()).then(|| custom(&image)),
        key::CHECKER_LOAD => Some(custom("")),
        _ => None,
    }
}

impl Operandi {
    /// `operandi.view3d.checkerImage name:<built-in|custom> [image:<path>]`,
    /// or `?`. `name:custom` without an image opens the file chooser
    /// (UIC-162). Like the other view settings it is not an undo step.
    /// False when `text` isn't this command.
    pub(super) fn view3d_checker_image(&mut self, text: &str) -> bool {
        let Ok(args) = command::tokens(text) else {
            return false;
        };
        if !args
            .first()
            .is_some_and(|c| c.eq_ignore_ascii_case(COMMAND))
        {
            return false;
        }
        if let Err(why) = self.run_checker_image(&args[1..]) {
            self.refuse_view3d(why);
        }
        true
    }

    fn run_checker_image(&mut self, args: &[String]) -> Result<()> {
        let usage = || format!("Use {COMMAND} name:<name|custom> [image:<path>], or ?");
        let (mut name, mut image) = (None, None);
        for arg in args {
            match arg.split_once(':') {
                Some((k, v)) if k.eq_ignore_ascii_case("name") => name = Some(v),
                Some((k, v)) if k.eq_ignore_ascii_case("image") => image = Some(v),
                None if name.is_none() => name = Some(arg.as_str()),
                _ => return Err(usage()),
            }
        }
        let name = name.ok_or_else(usage)?;
        let current = self.display.settings.drawing.checker_picture;
        if name == "?" {
            self.status = match current.path() {
                None => format!("name:{}", BUILT_IN[current.menu_index()].0),
                Some(p) => format!("name:custom image:{}", braced(&p.display().to_string())),
            };
            return Ok(());
        }
        if !name.eq_ignore_ascii_case("custom") {
            let picture = Picture::named(name).ok_or_else(|| {
                let names = BUILT_IN.map(|(k, ..)| k).join(", ");
                format!("No checker image {name}: use custom or one of {names}")
            })?;
            self.show_checker_picture(picture);
            return Ok(());
        }
        let Some(image) = image else {
            let path = current.path();
            let folder = path.and_then(|p| p.parent().map(|p| p.to_path_buf()));
            self.choose(
                crate::file_chooser::Choose::Image {
                    folder: folder.unwrap_or_default(),
                },
                crate::file_chooser::Purpose::CheckerImage,
            );
            return Ok(());
        };
        let picture = Picture::file(std::path::Path::new(image));
        if picture.missing() {
            return Err(format!("Not a picture Operandi can read: {image}"));
        }
        self.show_checker_picture(picture);
        Ok(())
    }

    /// The file chooser's answer.
    pub(crate) fn checker_file_chosen(&mut self, path: &std::path::Path) {
        let picture = Picture::file(path);
        if picture.missing() {
            self.refuse_view3d(format!(
                "Not a picture Operandi can read: {}",
                path.display()
            ));
        } else {
            self.show_checker_picture(picture);
        }
    }

    /// Shows `picture` in the active 3D view at once (UVC-11). A UV view has
    /// no model to put it on, so from there it goes to every 3D view.
    fn show_checker_picture(&mut self, picture: Picture) {
        let set = |settings: &mut view_display::Settings| {
            settings.drawing.checker_picture = picture;
            settings.drawing.checker = true;
        };
        set(&mut self.display.settings);
        if self.is_uv_view(self.active_view) {
            for display in self.displays.values_mut() {
                set(&mut display.settings);
            }
        }
        self.status = "Ready".into();
    }
}

#[cfg(test)]
#[path = "checker_image_tests.rs"]
mod tests;
