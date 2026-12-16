//! Arrow keys in a tree list (#1468, #1473): with the pointer over the
//! list, Up and Down select the row above or below, Right opens a closed
//! row (or steps into an open one) and Left closes an open row (or steps
//! out to its parent). The keys become ordinary list events (a plain
//! click, a disclosure), so each panel's own click rules apply.
use super::tree_list::{ClickHow, Selected, TreeEvent, TreeRow, TreeState};
use eframe::egui::{Context, Id, Key, Modifiers, Rect, Ui};
use std::fmt::Debug;
use std::hash::Hash;

/// Where the tree lists drawn this pass are, for the key filter.
fn rects_id() -> Id {
    Id::new("tree-list-key-rects")
}

/// Notes that a tree list covers `rect` this pass.
pub(crate) fn note_tree_list_rect(ctx: &Context, rect: Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let (drawn, rects) = d.get_temp_mut_or_default::<(u64, Vec<Rect>)>(rects_id());
        if *drawn != pass {
            *drawn = pass;
            rects.clear();
        }
        rects.push(rect);
    });
}

/// Whether the pointer is over a tree list drawn this pass or the last
/// (keys may be read before the lists are drawn): plain arrow keys walk
/// its rows then, not the scene (#1473).
pub(crate) fn pointer_over_tree_list(ctx: &Context) -> bool {
    let Some(pointer) = ctx.pointer_hover_pos() else {
        return false;
    };
    let pass = ctx.cumulative_pass_nr();
    let (drawn, rects) = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(rects_id()))
        .unwrap_or_default();
    drawn >= pass.saturating_sub(1) && rects.iter().any(|r| r.contains(pointer))
}

/// The plain arrow pressed this frame over `area`, taken from the input so
/// nothing else acts on it, or `None`.
pub(crate) fn take_arrow(ui: &Ui, area: Rect) -> Option<Key> {
    let over = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| area.contains(p));
    if !over || ui.ctx().wants_keyboard_input() {
        return None;
    }
    [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
    ]
    .into_iter()
    .find(|&key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)))
}

/// The list event `key` makes from the current row: the last clicked row
/// when it is shown, else the primary selected row, else the first
/// selected one. With no current row, Down or Up starts at the first row.
pub(crate) fn arrow_event<K: Copy + Eq + Hash + Debug>(
    rows: &[TreeRow<K>],
    state: &TreeState<K>,
    key: Key,
) -> Option<TreeEvent<K>> {
    let click = |i: usize| TreeEvent::Click {
        key: rows[i].key,
        how: ClickHow::Only,
    };
    let Some(at) = current_row(rows, state) else {
        return (matches!(key, Key::ArrowDown | Key::ArrowUp) && !rows.is_empty())
            .then(|| click(0));
    };
    let row = &rows[at];
    match key {
        Key::ArrowDown => (at + 1 < rows.len()).then(|| click(at + 1)),
        Key::ArrowUp => at.checked_sub(1).map(click),
        Key::ArrowRight => match row.disclosure {
            Some(false) => Some(TreeEvent::Disclosure {
                key: row.key,
                subtree: false,
            }),
            Some(true) => rows
                .get(at + 1)
                .filter(|next| next.depth > row.depth)
                .map(|_| click(at + 1)),
            None => None,
        },
        Key::ArrowLeft => match row.disclosure {
            Some(true) => Some(TreeEvent::Disclosure {
                key: row.key,
                subtree: false,
            }),
            _ => (0..at)
                .rev()
                .find(|&i| rows[i].depth < row.depth)
                .map(click),
        },
        _ => None,
    }
}

/// Where the arrows start from: the last clicked row if it is shown,
/// else the primary selected row, else the first selected row.
fn current_row<K: Copy + Eq>(rows: &[TreeRow<K>], state: &TreeState<K>) -> Option<usize> {
    state
        .anchor
        .and_then(|k| rows.iter().position(|r| r.key == k))
        .or_else(|| rows.iter().position(|r| r.selected == Selected::Primary))
        .or_else(|| rows.iter().position(|r| r.selected != Selected::No))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A, B (open, with B1 and B2), C (closed, has children).
    fn rows() -> Vec<TreeRow<u32>> {
        let mut r = vec![
            TreeRow::new(1, 0, "A", 0),
            TreeRow::new(2, 0, "B", 0),
            TreeRow::new(21, 1, "B1", 0),
            TreeRow::new(22, 1, "B2", 0),
            TreeRow::new(3, 0, "C", 0),
        ];
        r[1].disclosure = Some(true);
        r[4].disclosure = Some(false);
        r
    }

    fn from(key: u32, arrow: Key) -> Option<TreeEvent<u32>> {
        let mut state = TreeState::default();
        state.anchor = Some(key);
        arrow_event(&rows(), &state, arrow)
    }

    fn click(key: u32) -> Option<TreeEvent<u32>> {
        Some(TreeEvent::Click {
            key,
            how: ClickHow::Only,
        })
    }

    #[test]
    fn up_and_down_step_through_the_shown_rows() {
        assert_eq!(from(1, Key::ArrowDown), click(2));
        assert_eq!(from(2, Key::ArrowDown), click(21));
        assert_eq!(from(22, Key::ArrowDown), click(3));
        assert_eq!(from(3, Key::ArrowDown), None, "last row");
        assert_eq!(from(21, Key::ArrowUp), click(2));
        assert_eq!(from(1, Key::ArrowUp), None, "first row");
    }

    #[test]
    fn right_opens_or_steps_in_and_left_closes_or_steps_out() {
        let open = |key| {
            Some(TreeEvent::Disclosure {
                key,
                subtree: false,
            })
        };
        assert_eq!(from(3, Key::ArrowRight), open(3));
        assert_eq!(from(2, Key::ArrowRight), click(21));
        assert_eq!(from(1, Key::ArrowRight), None, "no children");
        assert_eq!(from(2, Key::ArrowLeft), open(2), "closes it");
        assert_eq!(from(22, Key::ArrowLeft), click(2), "to the parent");
    }

    #[test]
    fn without_a_clicked_row_the_selection_is_the_start() {
        let mut r = rows();
        r[3].selected = Selected::Primary;
        let state = TreeState::default();
        assert_eq!(arrow_event(&r, &state, Key::ArrowDown), click(3));
        let none = rows();
        assert_eq!(arrow_event(&none, &state, Key::ArrowDown), click(1));
        assert_eq!(arrow_event(&none, &state, Key::ArrowLeft), None);
    }
}
