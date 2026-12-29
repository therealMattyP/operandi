//! Scene file versions after 203: one entry per new kind of saved data, from
//! the files in `scene-features/`. An entry's version is its place in the
//! order the features landed on `main`, so nobody picks a number
//! (`scene-features/README.md` says how to add one). Versions up to 203 are
//! constants in `persistence.rs`.

use crate::{Result, Scene};

/// One new kind of saved data.
struct Feature {
    name: &'static str,
    /// The first version whose scenes can hold it.
    version: u32,
    /// What a scene that uses it holds, for messages.
    holds: &'static str,
    /// Whether a scene uses it. Runs on every save.
    check: fn(&Scene) -> bool,
}

// A `pub const <NAME>: u32` per feature, and `FEATURES`, oldest first.
include!(concat!(env!("OUT_DIR"), "/scene_features.rs"));

/// The version of the feature called `name` (its file's name), for tests: a
/// number written into a test goes stale when another feature lands first.
pub fn version_of(name: &str) -> Option<u32> {
    let feature = FEATURES.iter().find(|f| f.name == name)?;
    Some(feature.version)
}

/// The newest version this build knows, given the last fixed one.
pub(super) const fn newest_version(last_fixed: u32) -> u32 {
    match FEATURES.last() {
        Some(feature) => feature.version,
        None => last_fixed,
    }
}

/// The version `scene` needs for the features on the list; `None` when it
/// uses none of them.
pub(super) fn version_needed(scene: &Scene) -> Option<u32> {
    newest_used(FEATURES, scene).map(|f| f.version)
}

/// Refuses a scene that holds something its file's `version` can't.
pub(super) fn check_version(scene: &Scene, version: u32) -> Result<()> {
    refuse_undeclared(FEATURES, scene, version)
}

fn newest_used<'a>(features: &'a [Feature], scene: &Scene) -> Option<&'a Feature> {
    features.iter().rev().find(|f| (f.check)(scene))
}

fn refuse_undeclared(features: &[Feature], scene: &Scene, version: u32) -> Result<()> {
    let undeclared = features
        .iter()
        .rev()
        .take_while(|f| f.version > version)
        .find(|f| (f.check)(scene));
    match undeclared {
        Some(f) => Err(format!(
            "This scene holds {}, which requires native version {}",
            f.holds, f.version
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "scene_features_tests.rs"]
mod tests;
