//! What a step says when its Selection input picks nothing: the step does
//! nothing (PG-04, MSS-15), and without a word about it a wrong group name
//! or an impossible rule looks like a step that worked.
use crate::Mesh;
use crate::meshop_selection::{SelKind, SelOp, group_set};
use crate::meshop_types::{OpNote, SelElement};

/// The note on a step whose `rows` pick none of `input`'s `element`s.
pub(crate) fn note(rows: &[SelOp], input: &Mesh, element: SelElement) -> OpNote {
    let mut text = format!(
        "Its Selection picks no {}, so this step does nothing",
        element.plural()
    );
    for why in rows
        .iter()
        .filter(|r| r.enable)
        .filter_map(|r| unknown_group(&r.kind, input))
    {
        text.push_str(". ");
        text.push_str(&why);
    }
    OpNote {
        item: 0,
        text,
        problem: false,
    }
}

/// Why a Select by Previous Operation row finds nothing, when the step it
/// names makes no group of that name. A group that is there but empty is
/// kept as an empty set, so it isn't reported as unknown.
fn unknown_group(kind: &SelKind, input: &Mesh) -> Option<String> {
    let SelKind::Previous { source, name } = kind else {
        return None;
    };
    let sets = &input.attributes.polygon_sets;
    if sets.contains_key(&group_set(*source, name)) {
        return None;
    }
    let prefix = group_set(*source, "");
    let known: Vec<&str> = sets
        .keys()
        .filter_map(|k| k.strip_prefix(prefix.as_str()))
        .collect();
    let has = if known.is_empty() {
        "that step makes no groups here".to_string()
    } else {
        format!("the groups that step makes here are {}", known.join(", "))
    };
    Some(format!(
        "Select by Previous Operation asks for a group named “{name}”, but {has}"
    ))
}
