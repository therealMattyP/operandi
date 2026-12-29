//! Values on liquid particles: a liquid's particles come and go inside a
//! step (seeding, thinning, open walls, emitters), so their values are
//! taken off before the step and put back by particle id after it. A
//! particle that is new gets the liquid's given values; a name it isn't
//! given starts at its default (`values::default_of`). PHYS-Q41,
//! *provisional*.

use std::collections::HashMap;

use crate::flip::FlipFrame;
use crate::values::{Channel, Values, default_of};

/// Puts `old` (the values of the particles `old_ids` before the step)
/// back onto `frame`'s particles by id; new particles get `given`.
pub(crate) fn follow(frame: &mut FlipFrame, old_ids: &[u64], old: Values, given: &[(String, f32)]) {
    if old_ids == frame.ids.as_slice() && (given.iter()).all(|(n, _)| old.get(n).is_some()) {
        frame.values = old;
        return;
    }
    let at: HashMap<u64, usize> = (old_ids.iter().enumerate())
        .map(|(i, id)| (*id, i))
        .collect();
    let from: Vec<Option<usize>> = frame.ids.iter().map(|id| at.get(id).copied()).collect();
    let mut names: Vec<&str> = old.channels.iter().map(|c| c.name.as_str()).collect();
    for (name, _) in given {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    let channels = names
        .into_iter()
        .map(|name| {
            let fresh = (given.iter())
                .find(|(n, _)| n == name)
                .map_or_else(|| default_of(name), |g| g.1);
            let data = old.get(name);
            Channel {
                name: name.to_string(),
                data: (from.iter())
                    .map(|k| k.zip(data).map_or(fresh, |(k, d)| d[k]))
                    .collect(),
            }
        })
        .collect();
    frame.values = Values { channels };
}

/// The liquid's values before a step, taken off its frame, with the ids
/// they belong to.
pub(crate) fn take(frame: &mut FlipFrame) -> (Vec<u64>, Values) {
    (frame.ids.clone(), std::mem::take(&mut frame.values))
}
