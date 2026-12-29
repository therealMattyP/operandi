//! The transform items a mesh is written with (LXE-11, ITS-61): its scale,
//! rotation and translation, and the pivot, added and Zero rows of its
//! `TransformStack` in between, in the layout measured for LXO-STACK-Q1.
//! `transform_stack_import.rs` reads the same rows.
use super::export::{Bytes, zxy_angles};
use super::transform_stack_import::{
    ADDED_TYPE, CORE_TYPE, INVERSE_LINK, INVERSE_TYPE, PIVOT_POSITION_TYPE, PIVOT_ROTATION_TYPE,
    POSITION_COMPENSATION_TYPE, ROTATION_COMPENSATION_TYPE, ZERO_TYPE,
};
use crate::scene::{Item, RotationOrder};
use crate::scene_items::item_pivot::{Pivot, PivotRow};
use crate::scene_items::transform_stack::{StackKind, StackSlot, TransformStack};
use crate::{Result, Transform};
use glam::DVec3;

/// One transform item of a mesh.
pub(super) struct Row {
    /// Its item type; a pivot's inverse is a bare `transform`.
    kind: &'static str,
    pub(super) type_word: &'static str,
    /// The values, angles in ZXY order. An inverse has none.
    pub(super) values: Option<(StackKind, DVec3)>,
    /// The name shown for it, for the rows a user can name.
    name: Option<String>,
    /// Where the inverse of this pivot row is in the mesh's rows.
    inverse: Option<usize>,
}

impl Row {
    fn of(kind: StackKind, type_word: &'static str, value: DVec3) -> Self {
        Self {
            kind: match kind {
                StackKind::Position => "translation",
                StackKind::Rotation => "rotation",
                StackKind::Scale => "scale",
            },
            type_word,
            values: Some((kind, value)),
            name: None,
            inverse: None,
        }
    }

    fn core(kind: StackKind, transform: &Transform) -> Self {
        let value = match kind {
            StackKind::Position => transform.translation,
            StackKind::Rotation => zxy_angles(transform),
            StackKind::Scale => transform.scale,
        };
        Self::of(kind, CORE_TYPE, value)
    }

    fn inverse() -> Self {
        Self {
            kind: "transform",
            type_word: INVERSE_TYPE,
            values: None,
            name: None,
            inverse: None,
        }
    }

    fn pivot(row: PivotRow, pivot: &Pivot) -> Self {
        let turn = |angles| in_zxy(pivot.order, angles);
        match row {
            PivotRow::PositionCompensation => Self::of(
                StackKind::Position,
                POSITION_COMPENSATION_TYPE,
                pivot.position_compensation,
            ),
            PivotRow::Position => {
                Self::of(StackKind::Position, PIVOT_POSITION_TYPE, pivot.position)
            }
            PivotRow::RotationCompensation => Self::of(
                StackKind::Rotation,
                ROTATION_COMPENSATION_TYPE,
                turn(pivot.rotation_compensation),
            ),
            PivotRow::Rotation => Self::of(
                StackKind::Rotation,
                PIVOT_ROTATION_TYPE,
                turn(pivot.rotation),
            ),
            PivotRow::RotationInverse | PivotRow::PositionInverse => Self::inverse(),
        }
    }
}

/// `angles` in `order` as the ZXY angles of the same turn.
fn in_zxy(order: RotationOrder, angles: DVec3) -> DVec3 {
    if order == RotationOrder::Zxy {
        return angles;
    }
    RotationOrder::Zxy.angles(order.quat(angles))
}

/// The transform items of `item`, the first to apply first.
pub(super) fn rows(item: &Item) -> Vec<Row> {
    let transform = &item.transform;
    let Some(stack) = &item.transform_stack else {
        return [StackKind::Scale, StackKind::Rotation, StackKind::Position]
            .map(|kind| Row::core(kind, transform))
            .into();
    };
    let mut rows: Vec<Row> = stack
        .slots
        .iter()
        .rev()
        .map(|slot| match slot {
            StackSlot::Primary(kind) => Row::core(*kind, transform),
            StackSlot::Pivot(row) => Row::pivot(*row, &stack.pivot),
            StackSlot::Extra(entry) => {
                let word = if entry.zero { ZERO_TYPE } else { ADDED_TYPE };
                let value = match entry.kind {
                    StackKind::Rotation => in_zxy(transform.rotation_order(), entry.value),
                    StackKind::Position | StackKind::Scale => entry.value,
                };
                Row {
                    name: Some(entry.name.clone()),
                    ..Row::of(entry.kind, word, value)
                }
            }
        })
        .collect();
    link_inverses(stack, &mut rows);
    rows
}

/// Points each pivot row at its inverse.
fn link_inverses(stack: &TransformStack, rows: &mut [Row]) {
    let at = |row| {
        let slot = StackSlot::Pivot(row);
        stack.slots.iter().rev().position(|s| *s == slot)
    };
    for (row, inverse) in [
        (PivotRow::Position, PivotRow::PositionInverse),
        (PivotRow::Rotation, PivotRow::RotationInverse),
    ] {
        if let Some(i) = at(row) {
            rows[i].inverse = at(inverse);
        }
    }
}

/// One ITEM per row, for every mesh's rows in turn. Meshes have the ids
/// from 1, their transform items the ids from `first`.
pub(super) fn write_items(body: &mut Bytes, stacks: &[Vec<Row>], mut first: u32) -> Result<()> {
    let link = |graph: &str, target: u32, number: usize| {
        let mut s = Bytes::default();
        s.s0(graph);
        s.u32(target);
        s.u32(number as u32);
        s
    };
    for (mesh, rows) in (1..).zip(stacks) {
        for (number, row) in rows.iter().enumerate() {
            let mut p = Bytes::default();
            let name = row.name.as_deref().map(super::export::text);
            p.s0(row.kind);
            // Other apps show this name, not VNAM. A pivot row has none
            // (measured, PIV question 23).
            p.s0(name.as_deref().unwrap_or_default());
            p.u32(first + number as u32);
            if let Some(name) = &name {
                let mut s = Bytes::default();
                s.s0(name);
                p.sub(b"VNAM", &s)?;
            }
            p.sub(b"LINK", &link("xfrmCore", mesh, number))?;
            if let Some(inverse) = row.inverse {
                p.sub(b"LINK", &link(INVERSE_LINK, first + inverse as u32, 0))?;
            }
            body.chunk(b"ITEM", &p)?;
        }
        first += rows.len() as u32;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows measured for a moved and turned pivot: type words from the
    /// first to apply to the last, and which inverse each pivot row has.
    #[test]
    fn a_pivot_s_rows_are_in_the_measured_order() {
        let mut editor = crate::Editor::default();
        editor.dispatch(crate::Command::NewMesh).unwrap();
        let scene = &mut editor.scene;
        let id = scene.active().unwrap().id;
        scene
            .set_pivot_of(
                id,
                Pivot {
                    position: DVec3::X,
                    rotation: DVec3::Y,
                    ..Default::default()
                },
            )
            .unwrap();
        let rows = rows(scene.item(id).unwrap());
        let words: Vec<_> = rows.iter().map(|r| r.type_word).collect();
        assert_eq!(
            words,
            [
                "inv", "core", "inv", "core", "sys", "7", "core", "piv", "pivc"
            ]
        );
        let kinds: Vec<_> = rows.iter().map(|r| &r.kind[..1]).collect();
        assert_eq!(kinds, ["t", "s", "t", "r", "r", "r", "t", "t", "t"]);
        let inverses: Vec<_> = rows.iter().map(|r| r.inverse).collect();
        assert_eq!((inverses[4], inverses[7]), (Some(2), Some(0)));
        assert_eq!(inverses.iter().flatten().count(), 2);
    }

    /// An added row's name goes in the item's own name field.
    #[test]
    fn a_name_is_in_the_name_field() {
        let mut row = Row::of(StackKind::Position, ADDED_TYPE, DVec3::ZERO);
        let written = |row: Row| {
            let mut body = Bytes::default();
            write_items(&mut body, &[vec![row]], 2).unwrap();
            // Past the chunk's id and size.
            body.0[8..].to_vec()
        };
        row.name = Some("Lift".into());
        assert!(written(row).starts_with(b"translation\0Lift\0\0"));
        let unnamed = Row::of(StackKind::Position, PIVOT_POSITION_TYPE, DVec3::ZERO);
        assert!(written(unnamed).starts_with(b"translation\0\0\0"));
    }
}
