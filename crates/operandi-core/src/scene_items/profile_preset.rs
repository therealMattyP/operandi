//! Save Profile Preset (BEHAVIOR-PROFILES PR-50..PR-55): turn a drawn curve
//! into a user profile and read profiles back from their files.
//!
//! - A profile file is plain-text JSON ending in `.opprofile` (PR-54;
//!   provisional, PR-Q08: its own small file rather than a cut-down scene
//!   like the other presets, since it holds no scene items). It holds the
//!   PR-04 fields, the normalised points and the original curve.
//! - The curve is sampled to a polyline and laid flat on the plane facing
//!   the chosen axis, as that view shows it: Z (front) reads X across and Y
//!   up, X (side) reads -Z across and Y up, Y (top) reads X across and -Z
//!   up (provisional, PR-Q08).
//! - Normalising (PR-05): a 1D profile runs 0..1 across and starts at out
//!   0, out in the same units; a 2D profile fits a unit box about its
//!   centre (the bounding box's centre with Centering on, the origin with
//!   it off). The drawn size is kept.
//! - Several curves in the item: the first is saved and the caller is told
//!   (PR-55 / PR-Q05, provisional).
use crate::{CustomProfile, Mesh, ProfileAxis, ProfileDimension, ProfileSource, Result};
use glam::{DVec2, DVec3};
use std::path::{Path, PathBuf};

/// File extension of profile files (without the dot).
pub const PROFILE_EXTENSION: &str = "opprofile";
/// The newest file version this build writes and reads.
pub const PROFILE_FILE_VERSION: u32 = 1;
/// Segments per curve span when a smooth curve is sampled.
const STEPS_PER_SPAN: usize = 8;
/// A profile larger than this many points is refused (a guard against a
/// whole mesh's worth of points).
const MAX_POINTS: usize = 4096;

/// What the Save Profile Preset dialog asks for (PR-52).
#[derive(Clone, Debug, PartialEq)]
pub struct SaveProfileOptions {
    /// The file name, without the extension.
    pub name: String,
    pub axis: ProfileAxis,
    pub dimension: ProfileDimension,
    pub label: String,
    pub caption: String,
    /// Move the curve to the origin first (for curves drawn away from it).
    pub centering: bool,
}

/// The curve elements of `mesh` to save from: the selected ones that are
/// curves, else every curve, in order.
pub fn curves_in(mesh: &Mesh, selected: &[u32]) -> Vec<usize> {
    let picked: Vec<usize> = selected
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| f < mesh.faces.len() && mesh.is_polyline(f))
        .collect();
    if picked.is_empty() {
        (0..mesh.faces.len())
            .filter(|&f| mesh.is_polyline(f))
            .collect()
    } else {
        picked
    }
}

fn control_points(mesh: &Mesh, f: usize) -> Vec<DVec3> {
    mesh.faces[f]
        .vertices
        .iter()
        .map(|&v| mesh.vertices[v as usize])
        .collect()
}

/// The dialog's starting values for curve `f` (PR-52): the axis it is
/// flattest along, 2D if closed and 1D if open, Centering on.
pub fn guess_options(mesh: &Mesh, f: usize, name: &str) -> SaveProfileOptions {
    let (_, closed) = crate::curve_convert::curve_of(mesh, f).unwrap_or_default();
    let points = control_points(mesh, f);
    let (lo, hi) = bounds3(&points);
    let extent = hi - lo;
    let axis = if extent.x <= extent.y && extent.x <= extent.z {
        ProfileAxis::X
    } else if extent.y <= extent.z {
        ProfileAxis::Y
    } else {
        ProfileAxis::Z
    };
    SaveProfileOptions {
        name: name.to_owned(),
        axis,
        dimension: if closed {
            ProfileDimension::TwoD
        } else {
            ProfileDimension::OneD
        },
        label: String::new(),
        caption: String::new(),
        centering: true,
    }
}

fn bounds3(points: &[DVec3]) -> (DVec3, DVec3) {
    points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

fn bounds2(points: &[DVec2]) -> (DVec2, DVec2) {
    points.iter().fold(
        (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

/// A point as the view facing `axis` shows it.
pub(crate) fn flatten(p: DVec3, axis: ProfileAxis) -> DVec2 {
    match axis {
        ProfileAxis::Z => DVec2::new(p.x, p.y),
        ProfileAxis::X => DVec2::new(-p.z, p.y),
        ProfileAxis::Y => DVec2::new(p.x, -p.z),
    }
}

/// Checks a file name: something to save under, no folder parts.
pub fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name for the profile".into());
    }
    if name.len() > 200
        || name.starts_with('.')
        || name.chars().any(|c| {
            matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
        })
    {
        return Err("Use a plain file name for the profile (no / \\ : * ? \" < > |)".into());
    }
    Ok(name.to_owned())
}

/// The profile curve `f` of `mesh` makes with `options` (PR-52, PR-54).
pub fn profile_from_curve(
    mesh: &Mesh,
    f: usize,
    options: &SaveProfileOptions,
) -> Result<CustomProfile> {
    let name = check_name(&options.name)?;
    let (curve, closed) =
        crate::curve_convert::curve_of(mesh, f).ok_or("Select a curve to save as a profile")?;
    let controls = control_points(mesh, f);
    if controls.len() < 2 {
        return Err("The curve needs at least two points".into());
    }
    let mut sampled = crate::curves::sample(&controls, curve, closed, STEPS_PER_SPAN);
    if closed && sampled.len() > 1 && sampled.first() != sampled.last() {
        sampled.push(sampled[0]);
    }
    if sampled.len() > MAX_POINTS {
        return Err(format!(
            "The curve has more than {MAX_POINTS} points; simplify it first"
        ));
    }
    let flat: Vec<DVec2> = sampled.iter().map(|&p| flatten(p, options.axis)).collect();
    let (lo, hi) = bounds2(&flat);
    let size = hi - lo;
    let points: Vec<DVec2> = match options.dimension {
        ProfileDimension::OneD => {
            if size.x <= 1e-12 {
                return Err(format!(
                    "The curve doesn't run across the {} view; pick another Axis",
                    options.axis.label()
                ));
            }
            let start = flat[0];
            // Left to right, so Reverse Direction means the same thing
            // whichever way the curve was drawn.
            let mut out: Vec<DVec2> = flat
                .iter()
                .map(|&p| DVec2::new((p.x - lo.x) / size.x, (p.y - start.y) / size.x))
                .collect();
            if out.first().unwrap().x > out.last().unwrap().x {
                out.reverse();
                let y0 = out[0].y;
                for q in &mut out {
                    q.y -= y0;
                }
            }
            out
        }
        ProfileDimension::TwoD => {
            let reach = size.max_element();
            if reach <= 1e-12 {
                return Err("The curve has no size".into());
            }
            let centre = if options.centering {
                (lo + hi) / 2.
            } else {
                DVec2::ZERO
            };
            flat.iter().map(|&p| (p - centre) / reach).collect()
        }
    };
    if points.iter().any(|q| !q.is_finite()) {
        return Err("The curve's points aren't usable numbers".into());
    }
    Ok(CustomProfile {
        name,
        label: options.label.trim().to_owned(),
        caption: options.caption.trim().to_owned(),
        dimension: options.dimension,
        axis: options.axis,
        closed,
        points,
        size,
        source: Some(ProfileSource {
            curve,
            closed,
            points: controls,
        }),
    })
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    operandi_profile: u32,
    profile: CustomProfile,
}

/// Writes `profile` into `folder` as `<name>.opprofile`. Refuses to replace
/// a file that is there unless `replace`. Returns the file's path.
pub fn save_profile(folder: &Path, profile: &CustomProfile, replace: bool) -> Result<PathBuf> {
    let name = check_name(&profile.name)?;
    std::fs::create_dir_all(folder).map_err(|e| format!("Can't make {}: {e}", folder.display()))?;
    let path = folder.join(format!("{name}.{PROFILE_EXTENSION}"));
    if path.exists() && !replace {
        return Err(format!("A profile named {name} is already there"));
    }
    let text = serde_json::to_string_pretty(&ProfileFile {
        operandi_profile: PROFILE_FILE_VERSION,
        profile: profile.clone(),
    })
    .map_err(|e| e.to_string())?;
    let temp = path.with_extension(format!("{PROFILE_EXTENSION}-tmp-{}", std::process::id()));
    std::fs::write(&temp, text).map_err(|e| format!("Can't write {}: {e}", temp.display()))?;
    std::fs::rename(&temp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("Can't save {}: {e}", path.display())
    })?;
    Ok(path)
}

/// Reads one profile file. Its name is the file's name, whatever is inside.
pub fn load_profile(path: &Path) -> Result<CustomProfile> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > 4 * 1024 * 1024 {
        return Err(format!("{} is too big for a profile", path.display()));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: ProfileFile =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if file.operandi_profile == 0 || file.operandi_profile > PROFILE_FILE_VERSION {
        return Err(format!("{} was saved by a newer Operandi", path.display()));
    }
    let mut profile = file.profile;
    if profile.points.len() < 2
        || profile.points.len() > MAX_POINTS
        || profile.points.iter().any(|q| !q.is_finite())
    {
        return Err(format!("{} has no usable points", path.display()));
    }
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        profile.name = stem.to_owned();
    }
    Ok(profile)
}

/// Every profile file in `root` and the folders below it (a few levels;
/// hidden folders skipped), sorted by shown name. Files that can't be read
/// are skipped.
pub fn find_profiles(root: &Path) -> Vec<(PathBuf, CustomProfile)> {
    fn walk(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, CustomProfile)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_none_or(|n| n.starts_with('.'));
            if hidden || out.len() >= 2000 {
                continue;
            }
            if path.is_dir() {
                if depth < 6 {
                    walk(&path, depth + 1, out);
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(PROFILE_EXTENSION))
                && let Ok(profile) = load_profile(&path)
            {
                out.push((path, profile));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out.sort_by(|a, b| {
        a.1.shown_name()
            .to_lowercase()
            .cmp(&b.1.shown_name().to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CurveKind, PolygonRepresentation};

    fn mesh_with_curve(points: &[DVec3], closed: bool) -> Mesh {
        let mut mesh = Mesh::default();
        crate::meshop_curve_common::push_curve(&mut mesh, points, CurveKind::Line, closed, None);
        assert!(matches!(
            mesh.attributes.representations.first(),
            Some(PolygonRepresentation::Polyline { .. })
        ));
        mesh
    }

    #[test]
    fn an_open_curve_saves_as_a_normalised_1d_profile() {
        // A ramp drawn right to left, 2 m wide, in the front view.
        let mesh = mesh_with_curve(
            &[
                DVec3::new(3., 1., 0.),
                DVec3::new(2., 1.5, 0.),
                DVec3::new(1., 1., 0.),
            ],
            false,
        );
        let options = guess_options(&mesh, 0, "Ridge");
        assert_eq!(options.axis, ProfileAxis::Z);
        assert_eq!(options.dimension, ProfileDimension::OneD);
        let p = profile_from_curve(&mesh, 0, &options).unwrap();
        assert_eq!(p.points.len(), 3);
        assert_eq!(p.points[0], DVec2::ZERO);
        assert!((p.points[1] - DVec2::new(0.5, 0.25)).length() < 1e-12);
        assert!((p.points[2] - DVec2::new(1., 0.)).length() < 1e-12);
        assert_eq!(p.size, DVec2::new(2., 0.5));
        assert_eq!(p.source.as_ref().unwrap().points.len(), 3);
    }

    #[test]
    fn a_closed_curve_guesses_2d_on_its_flat_axis() {
        let mesh = mesh_with_curve(
            &[
                DVec3::new(5., 0., 0.),
                DVec3::new(7., 0., 0.),
                DVec3::new(7., 0., 1.),
                DVec3::new(5., 0., 1.),
            ],
            true,
        );
        let options = guess_options(&mesh, 0, "Slab");
        assert_eq!(options.axis, ProfileAxis::Y);
        assert_eq!(options.dimension, ProfileDimension::TwoD);
        let p = profile_from_curve(&mesh, 0, &options).unwrap();
        // Centred, fitted to a unit box, closed back to its start.
        assert_eq!(p.points.len(), 5);
        let (lo, hi) = bounds2(&p.points);
        assert!((lo - DVec2::new(-0.5, -0.25)).length() < 1e-12);
        assert!((hi - DVec2::new(0.5, 0.25)).length() < 1e-12);
    }

    #[test]
    fn files_round_trip_and_refuse_bad_input() {
        let root = std::env::temp_dir().join(format!(
            "operandi-profiles-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mesh = mesh_with_curve(&[DVec3::ZERO, DVec3::new(1., 1., 0.)], false);
        let p = profile_from_curve(&mesh, 0, &guess_options(&mesh, 0, "Ramp")).unwrap();
        let path = save_profile(&root.join("Sub"), &p, false).unwrap();
        assert!(save_profile(&root.join("Sub"), &p, false).is_err());
        save_profile(&root.join("Sub"), &p, true).unwrap();
        assert_eq!(load_profile(&path).unwrap(), p);
        let found = find_profiles(&root);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.name, "Ramp");
        std::fs::write(root.join("Broken.opprofile"), "nope").unwrap();
        std::fs::write(
            root.join("Future.opprofile"),
            r#"{"operandi_profile":99,"profile":{}}"#,
        )
        .unwrap();
        assert_eq!(find_profiles(&root).len(), 1);
        assert!(load_profile(&root.join("Broken.opprofile")).is_err());
        assert!(check_name("a/b").is_err() && check_name("  ").is_err());
        assert!(
            profile_from_curve(
                &mesh,
                0,
                &SaveProfileOptions {
                    name: "Up".into(),
                    axis: ProfileAxis::X,
                    ..guess_options(&mesh, 0, "Up")
                }
            )
            .is_err()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
