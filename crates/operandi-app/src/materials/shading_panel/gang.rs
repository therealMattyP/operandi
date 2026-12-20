//! Several Shader Tree layers edited at once (MLE-01..12, UIC-118).
//!
//! Properties draws one layer (or one Texture Locator) as usual: the
//! "primary". Before a row, the panel names the value the row shows with
//! `field` (or `channel`); the row then shows "(mixed)" when the other
//! targets disagree, and a commit to a mixed row (typed, picked, clicked)
//! is remembered even when it leaves the primary as it was. After the
//! rows, `changes` finds what the edit changed on the primary and
//! `apply` writes the same values into each other target.
use super::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::cell::RefCell;

/// Copies one row's value from the first target into the second; true
/// when that changed it.
pub(super) type CopyRow<T> = Box<dyn Fn(&T, &mut T) -> bool>;

/// One section's targets while its rows are drawn.
pub(super) struct GangState<T> {
    primary: T,
    others: Vec<T>,
    /// A new target's values, for the rows' status lights (MLE-09).
    defaults: Option<T>,
    /// The row drawn last, in case its field reports a commit.
    pending: Option<CopyRow<T>>,
    /// Mixed rows committed without changing the primary (MLE-05..07).
    forced: Vec<CopyRow<T>>,
}

/// A kind of target several of which Properties can edit at once.
pub(super) trait Ganged: Clone + PartialEq + Serialize + DeserializeOwned + 'static {
    /// Runs `f` on this kind's section state.
    fn with_state<R>(f: impl FnOnce(&mut Option<GangState<Self>>) -> R) -> R;
}

thread_local! {
    static LAYERS: RefCell<Option<GangState<Node>>> = const { RefCell::new(None) };
    /// The shared block draws Ignore Scale Group and Locator (MLE-02):
    /// every selected layer is a texture.
    static SHARED_TEXTURE_ROWS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Ganged for Node {
    fn with_state<R>(f: impl FnOnce(&mut Option<GangState<Self>>) -> R) -> R {
        LAYERS.with(|s| f(&mut s.borrow_mut()))
    }
}

/// Starts a section: its rows edit `primary` and `others` together.
pub(super) fn begin<T: Ganged>(primary: T, others: Vec<T>, defaults: Option<T>) {
    // A commit flag left from another panel's field isn't this section's.
    crate::value_display::take_mixed_commit();
    T::with_state(|s| {
        *s = Some(GangState {
            primary,
            others,
            defaults,
            pending: None,
            forced: Vec::new(),
        });
    });
}

/// Ends the section; returns the rows committed while mixed.
pub(super) fn end<T: Ganged>() -> Vec<CopyRow<T>> {
    T::with_state(|s| {
        let Some(mut state) = s.take() else {
            return Vec::new();
        };
        settle(&mut state);
        state.forced
    })
}

/// Whether a section of `T` is being drawn.
pub(super) fn active<T: Ganged>() -> bool {
    T::with_state(|s| s.is_some())
}

/// The ids of the layers the current section edits, primary first.
pub(super) fn layer_ids() -> Vec<NodeId> {
    Node::with_state(|s| {
        s.as_ref()
            .map(|s| {
                std::iter::once(&s.primary)
                    .chain(&s.others)
                    .map(|n| n.id)
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Whether the shared block draws the texture rows (MLE-02).
pub(super) fn shared_texture_rows() -> bool {
    SHARED_TEXTURE_ROWS.with(std::cell::Cell::get)
}
pub(super) fn set_shared_texture_rows(on: bool) {
    SHARED_TEXTURE_ROWS.with(|c| c.set(on));
}

/// The next row shows the value `get` finds (`None`: the row doesn't
/// apply to that target).
pub(super) fn field<T: Ganged, V: Clone + PartialEq + 'static>(get: fn(&mut T) -> Option<&mut V>) {
    mark::<T>(Box::new(move |from, to| {
        let mut from = from.clone();
        match (get(&mut from), get(to)) {
            (Some(a), Some(b)) if *a != *b => {
                *b = a.clone();
                true
            }
            _ => false,
        }
    }));
}

/// The next row shows component `k` of what `get` finds.
pub(super) fn item<T, A, V>(get: fn(&mut T) -> &mut A, k: usize)
where
    T: Ganged,
    A: std::ops::IndexMut<usize, Output = V> + 'static,
    V: Clone + PartialEq + 'static,
{
    mark::<T>(Box::new(move |from, to| {
        let a = get(&mut from.clone())[k].clone();
        let b = &mut get(to)[k];
        if *b == a {
            return false;
        }
        *b = a;
        true
    }));
}

/// The next row shows the layer channel `name` (a Properties row of the
/// same name).
pub(super) fn channel(name: &'static str) {
    if !active::<Node>() {
        return;
    }
    mark::<Node>(Box::new(move |from, to| {
        let value = from
            .clone()
            .channels()
            .into_iter()
            .find(|(n, _)| *n == name)
            .map(|(_, c)| channel_value(&c));
        let Some(value) = value else {
            return false;
        };
        for (n, c) in to.channels() {
            if n == name {
                if channel_value(&c) == value {
                    return false;
                }
                set_channel(c, &value);
                return true;
            }
        }
        false
    }));
}

/// The next row shows what `copy` copies (several values at once).
pub(super) fn custom<T: Ganged>(copy: CopyRow<T>) {
    mark(copy);
}

/// Sets up the next row's "(mixed)" and status light from `copy`.
fn mark<T: Ganged>(copy: CopyRow<T>) {
    T::with_state(|s| {
        let Some(s) = s else {
            return;
        };
        settle(s);
        let differs = |a: &T, b: &T| copy(a, &mut b.clone());
        let mixed = s.others.iter().any(|o| differs(&s.primary, o));
        crate::value_display::mixed_layers(mixed);
        // MLE-09: the status light turns Mixed when some targets are at
        // the default and some aren't.
        if mixed && let Some(d) = &s.defaults {
            let edited: Vec<bool> = std::iter::once(&s.primary)
                .chain(&s.others)
                .map(|t| differs(d, t))
                .collect();
            if edited.iter().any(|e| *e) && edited.iter().any(|e| !*e) {
                crate::form::rows::set_status(crate::form::status::ChannelStatus::Mixed);
            }
        }
        s.pending = Some(copy);
    });
}

/// The row drawn last is done: keep it if its field reported a commit.
fn settle<T>(s: &mut GangState<T>) {
    let pending = s.pending.take();
    if crate::value_display::take_mixed_commit()
        && let Some(copy) = pending
    {
        s.forced.push(copy);
    }
}

/// One step of a path into a target's saved form.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    Key(String),
    Index(usize),
}

/// One value an edit changed: where, and the new value (`None`: removed).
pub(super) type Change = (Vec<Step>, Option<Value>);

/// What changed between `before` and `after`, value by value. Lists of
/// the same length are compared item by item when `lists` is set (a
/// transform's X, Y and Z); otherwise a list is one value (a colour, a
/// gradient's keys).
pub(super) fn changes<T: Serialize>(before: &T, after: &T, lists: bool) -> Vec<Change> {
    let (Ok(a), Ok(b)) = (serde_json::to_value(before), serde_json::to_value(after)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    diff(&mut Vec::new(), Some(&a), Some(&b), lists, &mut out);
    out
}

fn diff(
    path: &mut Vec<Step>,
    a: Option<&Value>,
    b: Option<&Value>,
    lists: bool,
    out: &mut Vec<Change>,
) {
    match (a, b) {
        (Some(Value::Object(x)), Some(Value::Object(y))) => {
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                path.push(Step::Key(k.clone()));
                diff(path, x.get(k), y.get(k), lists, out);
                path.pop();
            }
        }
        (Some(Value::Array(x)), Some(Value::Array(y))) if lists && x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                path.push(Step::Index(i));
                diff(path, Some(p), Some(q), lists, out);
                path.pop();
            }
        }
        _ if a == b => {}
        _ => out.push((path.clone(), b.cloned())),
    }
}

/// `target` with `changes` written in, skipping any whose place it lacks
/// (another kind of layer) and any `keep` refuses. `None` when the result
/// isn't a valid target.
pub(super) fn apply<T: Serialize + DeserializeOwned>(
    target: &T,
    changes: &[Change],
    keep: impl Fn(&[Step]) -> bool,
) -> Option<T> {
    let mut value = serde_json::to_value(target).ok()?;
    for (path, new) in changes.iter().filter(|(p, _)| keep(p)) {
        set(&mut value, path, new.as_ref());
    }
    serde_json::from_value(value).ok()
}

/// Writes `new` at `path` in `value` when its parent is there.
fn set(value: &mut Value, path: &[Step], new: Option<&Value>) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut at = value;
    for step in parents {
        let next = match (step, at) {
            (Step::Key(k), Value::Object(map)) => map.get_mut(k),
            (Step::Index(i), Value::Array(list)) => list.get_mut(*i),
            _ => None,
        };
        let Some(next) = next else {
            return;
        };
        at = next;
    }
    match (last, at, new) {
        (Step::Key(k), Value::Object(map), Some(v)) => {
            map.insert(k.clone(), v.clone());
        }
        (Step::Key(k), Value::Object(map), None) => {
            map.remove(k);
        }
        (Step::Index(i), Value::Array(list), Some(v)) if *i < list.len() => {
            list[*i] = v.clone();
        }
        _ => {}
    }
}

/// Whether `path` starts with the keys `prefix`.
pub(super) fn starts_with(path: &[Step], prefix: &[&str]) -> bool {
    path.len() >= prefix.len()
        && path
            .iter()
            .zip(prefix)
            .all(|(s, p)| matches!(s, Step::Key(k) if k == p))
}

/// Every target after the edit: the primary's changes and the mixed rows
/// committed, written into each of `others`. Only those that change, by
/// their place in `others`.
pub(super) fn spread<T: Ganged>(
    before: &T,
    after: &T,
    others: &[T],
    forced: &[CopyRow<T>],
    lists: bool,
    keep: impl Fn(&[Step], &T) -> bool,
) -> Vec<(usize, T)> {
    let found = if before == after {
        Vec::new()
    } else {
        changes(before, after, lists)
    };
    others
        .iter()
        .enumerate()
        .filter_map(|(k, other)| {
            let mut next = if found.is_empty() {
                other.clone()
            } else {
                apply(other, &found, |p| keep(p, other))?
            };
            for copy in forced {
                copy(after, &mut next);
            }
            (next != *other).then_some((k, next))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Sample {
        a: f64,
        v: [f64; 3],
        name: Option<String>,
    }

    #[test]
    fn changes_go_value_by_value_and_skip_what_a_target_lacks() {
        let before = Sample {
            a: 1.,
            v: [1., 2., 3.],
            name: None,
        };
        let mut after = before.clone();
        after.v[1] = 9.;
        let other = Sample {
            a: 5.,
            v: [4., 5., 6.],
            name: Some("x".into()),
        };
        // Item by item: only Y is written.
        let found = changes(&before, &after, true);
        let out = apply(&other, &found, |_| true).unwrap();
        assert_eq!(out.v, [4., 9., 6.]);
        assert_eq!(out.a, 5.);
        // A list as one value: the whole list goes over.
        let found = changes(&before, &after, false);
        let out = apply(&other, &found, |_| true).unwrap();
        assert_eq!(out.v, [1., 9., 3.]);
        // A removed value is removed.
        let mut named = before.clone();
        named.name = Some("y".into());
        let found = changes(&named, &before, true);
        assert_eq!(apply(&other, &found, |_| true).unwrap().name, None);
    }
}
