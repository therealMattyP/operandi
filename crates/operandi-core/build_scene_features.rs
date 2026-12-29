// Shared by build.rs and the tests (`include!`d in both).
//
// Turns the files in `scene-features/` into Rust: each `<name>.feature` file
// is one new kind of saved data, and `numbers.txt` gives the scene file
// version of those that have landed. See `scene-features/README.md`.

/// The last version from before this list. It and everything under it are
/// constants in `src/commands/persistence.rs`.
const LAST_FIXED_VERSION: u32 = 203;

/// One `<name>.feature` file.
#[derive(Debug, PartialEq)]
struct FeatureFile {
    name: String,
    /// The path of its `fn(&Scene) -> bool`.
    check: String,
    /// What a scene that uses it holds.
    holds: String,
}

/// Whether `name` can be a feature's name: it becomes a constant's.
fn is_feature_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A file's lines without blank ones and `#` comments.
fn content_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn parse_feature(name: &str, text: &str) -> Result<FeatureFile, String> {
    if !is_feature_name(name) {
        return Err(format!(
            "{name}.feature: name it with lower case letters, digits and _"
        ));
    }
    let (mut check, mut holds) = (None, None);
    for line in content_lines(text) {
        let (slot, value) = match line.split_once(':') {
            Some(("check", value)) => (&mut check, value.trim()),
            Some(("holds", value)) => (&mut holds, value.trim()),
            _ => {
                return Err(format!(
                    "{name}.feature: expected `check:` or `holds:`, found `{line}`"
                ));
            }
        };
        if value.is_empty() || slot.replace(value.to_owned()).is_some() {
            return Err(format!(
                "{name}.feature: give `check:` and `holds:` once each"
            ));
        }
    }
    let (Some(check), Some(holds)) = (check, holds) else {
        return Err(format!("{name}.feature: needs both `check:` and `holds:`"));
    };
    let is_path = check
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':');
    if !check.starts_with("crate::") || !is_path {
        return Err(format!(
            "{name}.feature: `check:` is a function's full path, `crate::…::has_…`"
        ));
    }
    Ok(FeatureFile {
        name: name.to_owned(),
        check,
        holds,
    })
}

/// `numbers.txt`: `<version> <name>` a line, oldest first.
fn parse_numbers(text: &str) -> Result<Vec<(u32, String)>, String> {
    let mut numbers: Vec<(u32, String)> = Vec::new();
    for line in content_lines(text) {
        let parsed = line
            .split_once(' ')
            .and_then(|(version, name)| Some((version.parse::<u32>().ok()?, name.trim())))
            .filter(|(_, name)| is_feature_name(name));
        let Some((version, name)) = parsed else {
            return Err(format!("numbers.txt: `{line}` isn't `<version> <name>`"));
        };
        let last = numbers.last().map_or(LAST_FIXED_VERSION, |n| n.0);
        if version <= last {
            return Err(format!(
                "numbers.txt: `{line}` must come after version {last}; run scripts/scene-features.py record"
            ));
        }
        if numbers.iter().any(|(_, n)| n == name) {
            return Err(format!("numbers.txt: {name} is listed twice"));
        }
        numbers.push((version, name.to_owned()));
    }
    Ok(numbers)
}

/// Each feature with its version, oldest first: the landed ones as listed,
/// then the others by name, counting on from the list's last number. A
/// number whose feature was backed out is skipped, never given again.
fn number_features(
    mut features: Vec<FeatureFile>,
    numbers: &[(u32, String)],
) -> Vec<(u32, FeatureFile)> {
    features.sort_by(|a, b| a.name.cmp(&b.name));
    let mut next = numbers.last().map_or(LAST_FIXED_VERSION, |n| n.0);
    let mut numbered: Vec<_> = features
        .into_iter()
        .map(|feature| {
            let landed = numbers.iter().find(|(_, name)| *name == feature.name);
            let version = landed.map_or_else(
                || {
                    next += 1;
                    next
                },
                |(version, _)| *version,
            );
            (version, feature)
        })
        .collect();
    numbered.sort_by_key(|(version, _)| *version);
    numbered
}

/// The Rust `src/commands/scene_features.rs` includes.
fn features_as_rust(numbered: &[(u32, FeatureFile)]) -> String {
    let mut rust = String::new();
    for (version, feature) in numbered {
        rust += &format!(
            "/// The first version whose scenes can hold {}.\npub const {}: u32 = {version};\n",
            feature.holds,
            feature.name.to_uppercase(),
        );
    }
    rust += "/// Every feature on the list, oldest first.\nconst FEATURES: &[Feature] = &[\n";
    for (version, FeatureFile { name, check, holds }) in numbered {
        rust += &format!(
            "Feature {{ name: {name:?}, version: {version}, holds: {holds:?}, check: {check} }},\n"
        );
    }
    rust + "];\n"
}

/// Reads the features and their numbers from `dir`.
fn read_scene_features(dir: &std::path::Path) -> Result<Vec<(u32, FeatureFile)>, String> {
    let read = |path: &std::path::Path| {
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut features = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "feature") {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            features.push(parse_feature(&name, &read(&path)?)?);
        }
    }
    let numbers = parse_numbers(&read(&dir.join("numbers.txt"))?)?;
    Ok(number_features(features, &numbers))
}
