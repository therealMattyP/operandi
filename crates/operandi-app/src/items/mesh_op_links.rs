//! Link buttons on a Mesh Stack step's X/Y/Z values (#3135; UIC-56,
//! UIC-57): the chain the same rows have in Tool Properties, so Size,
//! Segments and the like change together.
//!
//! A step's form is a flat list of fields (`meshop_types::Field`), so a
//! group is found by its labels: "Size X", "Size Y" and "Size Z" of one
//! kind. An X and Y pair links too. The link is per kind of step and group,
//! for the session, as Tool Properties' is.
use crate::items::mesh_stack_ui::is_number_field;
use crate::link_mode::LinkMode;
use crate::*;
use operandi_core::meshop_types::{Field, FieldKind};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

const AXES: [&str; 3] = [" X", " Y", " Z"];

/// The links picked on step, effector and falloff forms.
#[derive(Debug, Default)]
pub(crate) struct StepLinks {
    modes: BTreeMap<String, LinkMode>,
    last: Option<LinkedEdit>,
}

/// The last linked edit. The next one starts from `from` while nothing else
/// changed the values, so a drag through zero, or whole numbers rounded on
/// the way, doesn't lose the proportion.
#[derive(Clone, Debug)]
struct LinkedEdit {
    /// The values' owner and group: two steps never share an edit.
    of: String,
    mode: LinkMode,
    from: [f64; 3],
    made: [f64; 3],
}

/// What a number row draws for its link.
pub(crate) enum RowLink<'a> {
    /// Not in a group.
    Off,
    /// A later row of a group: room for the button, so the fields line up.
    Room,
    /// The group's first row, with the button.
    Button(&'a mut LinkMode),
}

impl RowLink<'_> {
    /// The number row with this link: [`number_d`](crate::form::rows::number_d)
    /// for a row in no group.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn number<T: egui::emath::Numeric>(
        self,
        ui: &mut Ui,
        key: &str,
        label: &str,
        value: &mut T,
        default: T,
        unit: crate::form::Unit,
        range: std::ops::RangeInclusive<T>,
        tip: &str,
    ) -> egui::Response {
        use crate::form::rows::{linked_number_d, number_d};
        let button = match self {
            Self::Off => return number_d(ui, label, value, default, unit, range, tip),
            Self::Room => None,
            Self::Button(mode) => Some(mode),
        };
        linked_number_d(ui, key, label, value, default, unit, range, tip, button)
    }
}

#[cfg(test)]
impl StepLinks {
    pub(crate) fn picked(&self, group: &str) -> LinkMode {
        self.modes.get(group).copied().unwrap_or_default()
    }
    pub(crate) fn pick(&mut self, group: &str, mode: LinkMode) {
        self.modes.insert(group.to_owned(), mode);
    }
}

impl StepLinks {
    fn mode(&mut self, group: &str) -> &mut LinkMode {
        self.modes.entry(group.to_owned()).or_default()
    }

    /// The link of row `axis` of `group`.
    pub(crate) fn row(&mut self, group: &str, axis: usize) -> RowLink<'_> {
        match axis {
            0 => RowLink::Button(self.mode(group)),
            _ => RowLink::Room,
        }
    }

    /// `old` once its `axis` goes to `value`, linked as `group`'s button or
    /// the Enter pressed this frame says. `fit` makes a value one its row
    /// can hold. `owner` is the item or step the values are on.
    pub(crate) fn edit(
        &mut self,
        ui: &Ui,
        (owner, group): (&str, &str),
        old: [f64; 3],
        (axis, value): (usize, f64),
        fit: impl Fn(usize, f64) -> f64,
    ) -> [f64; 3] {
        let mode = crate::form::rows::linked_edit_mode(ui, *self.mode(group));
        self.spread(format!("{owner} {group}"), mode, old, (axis, value), fit)
    }

    fn spread(
        &mut self,
        of: String,
        mode: LinkMode,
        old: [f64; 3],
        (axis, value): (usize, f64),
        fit: impl Fn(usize, f64) -> f64,
    ) -> [f64; 3] {
        let from = match &self.last {
            Some(l) if l.of == of && l.mode == mode && same(l.made, old) => l.from,
            _ => old,
        };
        let mut made = mode.apply(from, axis, value);
        for (a, v) in made.iter_mut().enumerate() {
            if a == axis {
                continue;
            }
            // Only a linked edit reaches the other rows.
            *v = match mode {
                LinkMode::Independent => old[a],
                _ => fit(a, *v),
            };
        }
        self.last = (mode != LinkMode::Independent).then_some(LinkedEdit {
            of,
            mode,
            from,
            made,
        });
        made
    }
}

/// Whether Enter was pressed this frame. A field also reports a change for
/// each key typed in it, before its value is confirmed; that is no edit to
/// spread.
fn entered(ui: &Ui) -> bool {
    ui.input(|i| i.key_pressed(Key::Enter))
}

fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(a, b)| (a - b).abs() <= 1e-9 * a.abs().max(1.))
}

/// The rows of `fields` linked with row `at`, X first: their places in
/// `fields`. `None` for a row that stands alone.
fn group_of(fields: &[Field], at: usize) -> Option<Vec<usize>> {
    let field = &fields[at];
    if !is_number_field(&field.kind) {
        return None;
    }
    let name = AXES.iter().find_map(|a| field.label.strip_suffix(a))?;
    let mut rows = Vec::new();
    for axis in AXES {
        let found = fields.iter().position(|f| {
            f.label.strip_suffix(axis) == Some(name) && same_kind(&f.kind, &field.kind)
        });
        match found {
            Some(row) => rows.push(row),
            None => break,
        }
    }
    (rows.len() > 1 && rows.contains(&at)).then_some(rows)
}

/// Whether two rows hold the same sort of number (counts may differ in
/// their limits).
fn same_kind(a: &FieldKind, b: &FieldKind) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// One form's links while its rows are drawn.
pub(crate) struct FormLinks<'a> {
    pub(crate) links: &'a mut StepLinks,
    /// The step type, which the picked links belong to.
    pub(crate) form: &'a str,
    /// The step or effector itself.
    pub(crate) owner: String,
    pub(crate) fields: &'a [Field],
    pub(crate) values: &'a Value,
}

impl FormLinks<'_> {
    fn group_name(&self, rows: &[usize]) -> String {
        format!("{} {}", self.form, self.fields[rows[0]].key)
    }

    /// The link of field `at`'s row.
    pub(crate) fn row(&mut self, at: usize) -> RowLink<'_> {
        let Some(rows) = group_of(self.fields, at) else {
            return RowLink::Off;
        };
        let axis = rows.iter().position(|&r| r == at).unwrap_or_default();
        let group = self.group_name(&rows);
        self.links.row(&group, axis)
    }

    /// After field `at`'s row was drawn: when it put a new value in
    /// `changes`, or Enter confirmed the one it had, adds what its link
    /// gives the other rows. Rows greyed by `greyed` keep their value.
    pub(crate) fn spread(
        &mut self,
        ui: &Ui,
        at: usize,
        greyed: impl Fn(&str) -> bool,
        changes: &mut Map<String, Value>,
    ) {
        let Some(value) = changes.get(&*self.fields[at].key).and_then(Value::as_f64) else {
            return;
        };
        let Some(rows) = group_of(self.fields, at) else {
            return;
        };
        let group = self.group_name(&rows);
        let axis = rows.iter().position(|&r| r == at).unwrap_or_default();
        let mut old = [0.; 3];
        for (slot, &row) in old.iter_mut().zip(&rows) {
            *slot = (self.values.get(&*self.fields[row].key))
                .and_then(Value::as_f64)
                .unwrap_or_default();
        }
        if value == old[axis] && !entered(ui) {
            return;
        }
        let fit = |a: usize, v: f64| match rows.get(a).map(|&r| &self.fields[r]) {
            Some(f) if greyed(&f.key) => old[a],
            Some(f) => match f.kind {
                FieldKind::Count { min, max } => v.round().clamp(min.into(), max.into()),
                _ => v,
            },
            // A pair has no third row.
            None => old[a],
        };
        let made = self
            .links
            .edit(ui, (&self.owner, &group), old, (axis, value), fit);
        for (a, &row) in rows.iter().enumerate() {
            if a == axis || made[a] == old[a] {
                continue;
            }
            let f = &self.fields[row];
            let v = match f.kind {
                FieldKind::Count { .. } => Value::from(made[a] as u32),
                _ => Value::from(made[a]),
            };
            changes.insert(f.key.to_string(), v);
        }
    }
}

/// One row of a falloff's vector `v`, linked: draws it with `draw` and
/// spreads what it changed over the other two.
pub(crate) fn vector_row(
    ui: &mut Ui,
    links: &mut StepLinks,
    of: (&str, &str),
    v: &mut glam::DVec3,
    axis: usize,
    draw: impl FnOnce(&mut Ui, &mut f64, RowLink<'_>) -> egui::Response,
) {
    let old = v.to_array();
    let row = draw(ui, &mut v[axis], links.row(of.1, axis));
    if v[axis] != old[axis] || (row.changed() && entered(ui)) {
        *v = links.edit(ui, of, old, (axis, v[axis]), |_, v| v).into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(key: &'static str, label: &'static str, kind: FieldKind) -> Field {
        Field::new(key, label, kind)
    }

    #[test]
    fn rows_link_by_name_and_kind() {
        let count = FieldKind::Count { min: 1, max: 9 };
        let fields = [
            field("a", "Size X", FieldKind::Distance),
            field("on", "On", FieldKind::Check),
            field("b", "Size Y", FieldKind::Distance),
            field("c", "Size Z", FieldKind::Distance),
            field("d", "Tile X", count.clone()),
            field("e", "Tile Y", count),
            field("f", "Lone X", FieldKind::Number),
            field("g", "Mixed X", FieldKind::Number),
            field("h", "Mixed Y", FieldKind::Angle),
            field("i", "Radius", FieldKind::Distance),
        ];
        for row in [0, 2, 3] {
            assert_eq!(group_of(&fields, row), Some(vec![0, 2, 3]));
        }
        assert_eq!(group_of(&fields, 5), Some(vec![4, 5]));
        for row in [1, 6, 7, 8, 9] {
            assert_eq!(group_of(&fields, row), None, "{}", fields[row].label);
        }
    }

    #[test]
    fn a_proportion_survives_zero_and_rounding() {
        let mut links = StepLinks::default();
        let whole = |_: usize, v: f64| v.round().max(0.);
        let start = [2., 4., 6.];
        let mut now = start;
        for x in [1., 0., 1., 3., 2.] {
            let of = "step size".to_owned();
            now = links.spread(of, LinkMode::Proportional, now, (0, x), whole);
        }
        assert_eq!(now, start);
        // Another step with the same values starts from its own.
        links.spread("a".into(), LinkMode::Proportional, start, (0, 0.), whole);
        let other = links.spread("b".into(), LinkMode::Proportional, [0.; 3], (0, 5.), whole);
        assert_eq!(other, [5., 0., 0.]);
    }

    #[test]
    fn an_unlinked_edit_leaves_the_other_rows() {
        let mut links = StepLinks::default();
        let clamp = |_: usize, v: f64| v.clamp(0., 1.);
        let made = links.spread(
            "s".into(),
            LinkMode::Independent,
            [1., 5., 9.],
            (1, 7.),
            clamp,
        );
        assert_eq!(made, [1., 7., 9.]);
    }
}
