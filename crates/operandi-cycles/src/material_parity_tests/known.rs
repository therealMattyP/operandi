//! What `material_parity_tests` lets pass, in two lists that only shrink.
use std::collections::BTreeSet;

/// "case: part" lines Hydra doesn't get yet, under `#` lines with the
/// reason. The failing test prints new ones in this form.
pub(super) fn lost() -> BTreeSet<String> {
    lines(include_str!("known_missing.txt"))
}

/// Settings that change nothing in the material Cycles is sent, in any
/// situation: Operandi only stores them, or they reach Cycles with the mesh
/// or the render settings.
pub(super) fn not_in_cycles() -> BTreeSet<String> {
    lines(include_str!("not_in_cycles.txt"))
}

fn lines(list: &str) -> BTreeSet<String> {
    let lines = list.lines().map(str::trim);
    lines
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}
