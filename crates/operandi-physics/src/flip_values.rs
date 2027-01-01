//! Values on liquid particles: a liquid's particles come and go inside a
//! step (seeding, thinning, open walls, emitters), so their values are
//! taken off before the step and put back by particle id after it. A
//! particle the liquid makes to fill itself (reseeding a thin voxel,
//! bridging a sheet, topping up a narrow band) takes the values of the
//! particle nearest it when it was made ([`adopt`]), so a blue part stays
//! blue where it is refilled. Any other new particle (an emitter's, a
//! source's) gets the liquid's given values; a name it isn't given starts
//! at its default (`values::default_of`). PHYS-Q41, *provisional*.

use std::collections::HashMap;

use crate::flip::FlipFrame;
use crate::values::{Channel, Values, default_of};

/// Puts `old` (the values of the particles `old_ids` before the step)
/// back onto `frame`'s particles by id; new particles get `given`.
pub(crate) fn follow(frame: &mut FlipFrame, old_ids: &[u64], old: Values, given: &[(String, f32)]) {
    if old_ids == frame.ids.as_slice()
        && frame.kin.0.is_empty()
        && (given.iter()).all(|(n, _)| old.get(n).is_some())
    {
        frame.values = old;
        return;
    }
    let at: HashMap<u64, usize> = (old_ids.iter().enumerate())
        .map(|(i, id)| (*id, i))
        .collect();
    let kin = std::mem::take(&mut frame.kin);
    let from: Vec<Option<usize>> = (frame.ids.iter())
        .map(|id| {
            kin.root(*id, |k| at.contains_key(&k))
                .and_then(|k| at.get(&k).copied())
        })
        .collect();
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

/// Which particle each particle made during a step was made beside.
#[derive(Clone, Debug, Default)]
pub(crate) struct Kin(pub(crate) HashMap<u64, u64>);

/// Bookkeeping for the step, not state: two frames with different kin
/// are the same frame.
impl PartialEq for Kin {
    fn eq(&self, _: &Kin) -> bool {
        true
    }
}

/// The most hops from a particle to the one it was first made beside.
const MOST_HOPS: usize = 64;

impl Kin {
    /// The particle `id` came from, through the ones made beside each
    /// other, that `known` knows (`id` itself when it does).
    pub(crate) fn root(&self, id: u64, known: impl Fn(u64) -> bool) -> Option<u64> {
        let mut at = id;
        for _ in 0..MOST_HOPS {
            if known(at) {
                return Some(at);
            }
            at = *self.0.get(&at)?;
        }
        None
    }
}

/// Voxels around a new particle to look in for its nearest older one.
const ADOPT_REACH: i64 = 2;

/// Records, for each particle from index `first` on (just made to fill
/// the liquid), the nearest particle before `first` within
/// [`ADOPT_REACH`] voxels, whose values it takes.
pub(crate) fn adopt(d: &crate::smoke_advect::Dims, frame: &mut FlipFrame, first: usize) {
    if first >= frame.len() || first == 0 {
        return;
    }
    let cell = |p: [f32; 3]| [0, 1, 2].map(|a| ((p[a] - d.origin[a]) / d.dx).floor() as i64);
    let mut bins: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, p) in frame.positions[..first].iter().enumerate() {
        bins.entry(cell(*p)).or_default().push(i);
    }
    for i in first..frame.len() {
        let p = frame.positions[i];
        let c = cell(p);
        let r = ADOPT_REACH;
        let near = (-r..=r)
            .flat_map(|x| (-r..=r).flat_map(move |y| (-r..=r).map(move |z| [x, y, z])))
            .filter_map(|o| bins.get(&[c[0] + o[0], c[1] + o[1], c[2] + o[2]]))
            .flatten()
            .min_by(|&&a, &&b| {
                let far = |j: usize| {
                    let q = frame.positions[j];
                    (0..3).map(|k| (q[k] - p[k]).powi(2)).sum::<f32>()
                };
                far(a).total_cmp(&far(b)).then(a.cmp(&b))
            });
        if let Some(&j) = near {
            frame.kin.0.insert(frame.ids[i], frame.ids[j]);
        }
    }
}
