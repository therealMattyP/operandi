//! The files a bake item writes (bake items spec v2, section 6): one per
//! output and UDIM tile, or one layered OpenEXR per tile.
//!
//! The pattern may hold `<output>`, `<FFFF>` (the frame, as many digits as
//! there are Fs), `<pass>` and `<LR>`; a part in `[ ]` is left out when a
//! name inside it has nothing to say.
use super::{BakeFormat, BakeItem};
use crate::Scene;
use std::path::PathBuf;

/// What the parts of a pattern stand for in one picture.
struct Parts<'a> {
    /// `None` in a layered file, which holds them all.
    output: Option<&'a str>,
    frame: i64,
    /// The active render passes; `None` without any.
    pass: Option<&'a str>,
}

impl Parts<'_> {
    /// What `<name>` stands for: `None` for a name patterns don't have,
    /// `Some(None)` for one with nothing to say here.
    fn value(&self, name: &str) -> Option<Option<String>> {
        let digits = name.len();
        match name {
            "output" => Some(self.output.map(file_part)),
            "pass" => Some(self.pass.map(file_part)),
            // No stereo renders: neither eye.
            "LR" => Some(None),
            _ if digits > 0 && name.bytes().all(|b| b == b'F') => {
                let sign = if self.frame < 0 { "-" } else { "" };
                let frame = self.frame.unsigned_abs();
                Some(Some(format!("{sign}{frame:0digits$}")))
            }
            _ => None,
        }
    }
}

/// `text` as part of a file name: what separates folders or names a drive
/// becomes `_`; spaces stay.
fn file_part(text: &str) -> String {
    text.replace(['/', '\\', ':'], "_")
}

/// `text` with its `<...>` parts filled in, and whether each of them had
/// something to say.
fn fill(text: &str, parts: &Parts) -> (String, bool) {
    let (mut out, mut all_apply) = (String::new(), true);
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let value = rest
            .find('>')
            .and_then(|end| Some((end, parts.value(&rest[1..end])?)));
        match value {
            Some((end, value)) => {
                all_apply &= value.is_some();
                out.push_str(&value.unwrap_or_default());
                rest = &rest[end + 1..];
            }
            // Not one of ours: kept as typed.
            None => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    (out, all_apply)
}

/// The file name `pattern` makes.
fn file_name(pattern: &str, parts: &Parts) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some((before, after)) = rest.split_once('[') {
        let Some((inside, after)) = after.split_once(']') else {
            break;
        };
        out.push_str(&fill(before, parts).0);
        let (text, applies) = fill(inside, parts);
        if applies {
            out.push_str(&text);
        }
        rest = after;
    }
    out.push_str(&fill(rest, parts).0);
    out
}

/// The files `item` writes for `tile`: one per name in `outputs`, in the
/// same order, or a single one in a layered format.
pub fn bake_files(scene: &Scene, item: &BakeItem, outputs: &[&str], tile: u32) -> Vec<PathBuf> {
    let frame = crate::animation::frames(scene.time.rate, scene.time.current).round() as i64;
    let pass = active_passes(scene);
    let file = |output: Option<&str>| {
        let parts = Parts {
            output,
            frame,
            pass: pass.as_deref(),
        };
        let name = file_name(&item.pattern, &parts);
        let tile = match item.udim {
            true => format!("_{tile}"),
            false => String::new(),
        };
        let extension = item.format.extension();
        PathBuf::from(&item.folder).join(format!("{name}{tile}.{extension}"))
    };
    match item.format {
        BakeFormat::ExrLayered => vec![file(None)],
        _ => outputs.iter().map(|&o| file(Some(o))).collect(),
    }
}

/// The names of the active render passes, one per pass group.
fn active_passes(scene: &Scene) -> Option<String> {
    let groups = scene.render_passes.groups.iter();
    let names: Vec<&str> = groups
        .filter_map(|g| Some(g.active_pass()?.name.as_str()))
        .collect();
    (!names.is_empty()).then(|| names.join("_"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(pattern: &str, pass: Option<&str>) -> String {
        let parts = Parts {
            output: Some("Final Color Output"),
            frame: 15,
            pass,
        };
        file_name(pattern, &parts)
    }

    #[test]
    fn a_pattern_s_parts_are_filled_in() {
        assert_eq!(name("img", None), "img");
        assert_eq!(name("img.png", None), "img.png");
        assert_eq!(name("img_<output>", None), "img_Final Color Output");
        assert_eq!(name("img_<FFFF>", None), "img_0015");
        assert_eq!(name("img_<F>", None), "img_15");
        assert_eq!(name("<pass>_img", Some("Red/Blue")), "Red_Blue_img");
        assert_eq!(name("a<b>c <", None), "a<b>c <");
    }

    #[test]
    fn a_bracketed_part_goes_when_it_does_not_apply() {
        assert_eq!(name("img[_<pass>]_<FF>", None), "img_15");
        assert_eq!(name("img[_<pass>]_<FF>", Some("Red")), "img_Red_15");
        assert_eq!(
            name("img[_<LR>][_<output>]", None),
            "img_Final Color Output"
        );
        assert_eq!(name("img[_<FF>", None), "img[_15");
    }
}
