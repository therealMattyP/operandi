//! Addresses for forms written inside other forms (the Form Editor's
//! "edit the toolbox as it looks", Jason 2026-12-22).
//!
//! Most toolbox tabs keep their buttons in rows and button stacks that
//! are written inline, inside the tab's own file, so they have no id of
//! their own. The Form Editor names one by its outer form's id and the
//! control's place, joined with `#`: `toolbox.create#1` is the inline
//! form in control 1 of `toolbox.create`, and `toolbox.create#1#2` the one
//! in control 2 of that. Saved form ids never hold `#` (file names
//! replace it), so the two can't be confused. Every `operandi.form.*`
//! line that takes `form:` takes these too: an edit changes the outer
//! form and saves it.
use super::command_form::{Form, FormRef};

/// What joins an outer form's id to the place of an inline form in it.
pub(crate) const MARK: char = '#';

/// `id` split into its saved form's id and the places of the inline
/// forms inside it (none for a plain id). A part after `#` that isn't a
/// whole number makes the address name nothing: `None`.
pub(crate) fn split(id: &str) -> Option<(&str, Vec<usize>)> {
    let mut parts = id.split(MARK);
    let root = parts.next().unwrap_or_default();
    let places = parts
        .map(|p| p.trim().parse::<usize>().ok())
        .collect::<Option<Vec<usize>>>()?;
    Some((root, places))
}

/// The saved form an address lives in (`id` itself for a plain id).
pub(crate) fn root(id: &str) -> &str {
    id.split(MARK).next().unwrap_or(id)
}

/// The address of the inline form in control `place` of `id`.
pub(crate) fn child(id: &str, place: usize) -> String {
    format!("{id}{MARK}{place}")
}

/// The address one level out (`None` for a saved form's own id), with the
/// place of this inline form in it.
pub(crate) fn parent(id: &str) -> Option<(&str, usize)> {
    let (outer, last) = id.rsplit_once(MARK)?;
    Some((outer, last.trim().parse().ok()?))
}

/// True for an inline form's address.
pub(crate) fn is_inline(id: &str) -> bool {
    id.contains(MARK)
}

/// The inline form in control `place` of `form`.
pub(crate) fn inline_at(form: &Form, place: usize) -> Option<&Form> {
    match form.controls.get(place)?.form.as_ref()? {
        FormRef::Inline(inner) => Some(inner),
        FormRef::Id(_) => None,
    }
}

/// The form at `places` inside `form` (`form` itself for none).
pub(crate) fn walk<'a>(form: &'a Form, places: &[usize]) -> Option<&'a Form> {
    places
        .iter()
        .try_fold(form, |f, &place| inline_at(f, place))
}

/// The same, to change it.
pub(crate) fn walk_mut<'a>(form: &'a mut Form, places: &[usize]) -> Option<&'a mut Form> {
    let mut at = form;
    for &place in places {
        at = match at.controls.get_mut(place)?.form.as_mut()? {
            FormRef::Inline(inner) => inner,
            FormRef::Id(_) => return None,
        };
    }
    Some(at)
}

/// Moves control `from` of the form at `from_places` to place `to` of the
/// form at `to_places`, both inside `root`. `to` is the place it ends up
/// at once removed (the end of the list is allowed). A control can't go
/// inside itself. Returns the control's new place and the destination's
/// places after the move (they shift when the move came from before the
/// destination in an outer list).
pub(crate) fn move_between(
    root: &mut Form,
    from_places: &[usize],
    from: usize,
    to_places: &[usize],
    to: usize,
) -> Result<(usize, Vec<usize>), String> {
    // Moving a row into itself (or into something inside it) has no
    // sensible meaning.
    let mut own = from_places.to_vec();
    own.push(from);
    if to_places.starts_with(&own) {
        return Err("A control can't move inside itself".into());
    }
    let source = walk_mut(root, from_places).ok_or("That form isn't there any more")?;
    if from >= source.controls.len() {
        return Err(format!("There is no control {from} to move"));
    }
    let control = source.controls.remove(from);
    // Taking it out shifts a destination that sat after it in the same list.
    let mut dest = to_places.to_vec();
    if dest.len() > from_places.len()
        && dest.starts_with(from_places)
        && dest[from_places.len()] > from
    {
        dest[from_places.len()] -= 1;
    }
    let Some(target) = walk_mut(root, &dest) else {
        return Err("The place to move to isn't there".into());
    };
    let at = to.min(target.controls.len());
    target.controls.insert(at, control);
    Ok((at, dest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::command_form::{Control, Style};

    fn button(line: &str) -> Control {
        Control {
            command: Some(line.into()),
            ..Default::default()
        }
    }

    fn row(lines: &[&str]) -> Control {
        let mut inner = Form::parse(r#"{"id":"row","style":"horizontal"}"#).unwrap();
        inner.id.clear();
        inner.controls = lines.iter().map(|l| button(l)).collect();
        Control {
            form: Some(FormRef::Inline(Box::new(inner))),
            ..Default::default()
        }
    }

    fn tab() -> Form {
        let mut f = Form::parse(r#"{"id":"toolbox.t"}"#).unwrap();
        f.controls = vec![button("A"), row(&["B", "C"]), row(&["D"])];
        f
    }

    fn lines(f: &Form) -> Vec<String> {
        f.controls
            .iter()
            .map(|c| c.command.clone().unwrap_or_else(|| "row".into()))
            .collect()
    }

    #[test]
    fn addresses_split_and_walk_into_inline_forms() {
        assert_eq!(split("toolbox.t"), Some(("toolbox.t", vec![])));
        assert_eq!(split("toolbox.t#1#0"), Some(("toolbox.t", vec![1, 0])));
        assert_eq!(split("toolbox.t#x"), None);
        assert_eq!(parent("toolbox.t#1#0"), Some(("toolbox.t#1", 0)));
        assert_eq!(parent("toolbox.t"), None);
        let f = tab();
        assert_eq!(
            walk(&f, &[1]).map(lines),
            Some(vec!["B".into(), "C".into()])
        );
        assert!(walk(&f, &[0]).is_none(), "a button isn't a form");
        assert!(walk(&f, &[1, 0]).is_none());
        assert_eq!(walk(&f, &[2]).map(|r| r.style), Some(Style::Horizontal));
    }

    /// A button from the outer list into a later row: the row's place
    /// shifts up by one once the button is out.
    #[test]
    fn moving_out_of_an_outer_list_shifts_a_later_destination() {
        let mut f = tab();
        let (at, dest) = move_between(&mut f, &[], 0, &[2], 1).unwrap();
        assert_eq!((at, dest.clone()), (1, vec![1]));
        assert_eq!(lines(walk(&f, &dest).unwrap()), ["D", "A"]);
        assert_eq!(f.controls.len(), 2);
        // Row to row, and back out to the outer list's end.
        let (at, _) = move_between(&mut f, &[0], 0, &[1], 0).unwrap();
        assert_eq!(at, 0);
        assert_eq!(lines(walk(&f, &[0]).unwrap()), ["C"]);
        assert_eq!(lines(walk(&f, &[1]).unwrap()), ["B", "D", "A"]);
        move_between(&mut f, &[1], 2, &[], 9).unwrap();
        assert_eq!(lines(&f), ["row", "row", "A"]);
    }

    #[test]
    fn a_row_cant_move_into_itself() {
        let mut f = tab();
        assert!(move_between(&mut f, &[], 1, &[1], 0).is_err());
        assert_eq!(f, tab(), "nothing changed");
    }
}
