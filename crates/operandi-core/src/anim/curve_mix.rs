//! What plays beside a curve's own keys: the parts below and above the
//! action layer being edited (spec AL-01..19).
//!
//! `AnimChannel::curve` holds the keys of the layer being edited, because
//! that is what the timeline, the graph editor and scripts work on (AL-13).
//! Its [`Mix`] holds the rest, so [`Curve::value_at`] still gives what
//! plays and [`Curve::set`] still takes the value the user wants to see.
//! Neither is saved: `actors/play.rs` builds the mix from the action.
use super::driving::Driving;
use crate::anim_curve::Curve;
use crate::scene_time::SceneTime;
use crate::time_tick::Tick;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// How a layer joins what is below it (AL-02, AL-04). Fixed once made
/// (AL-19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerKind {
    /// Added to the value below, scale too (AL-02, AL-16).
    Additive,
    /// Takes the place of the value below.
    Override,
}

impl LayerKind {
    pub const NAMES: [(&'static str, LayerKind); 2] = [
        ("additive", LayerKind::Additive),
        ("override", LayerKind::Override),
    ];
    pub fn parse(word: &str) -> Option<LayerKind> {
        let named = |(n, _): &&(&str, LayerKind)| n.eq_ignore_ascii_case(word);
        Self::NAMES.iter().find(named).map(|(_, k)| *k)
    }
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize].0
    }
    pub fn label(self) -> &'static str {
        ["Additive", "Override"][self as usize]
    }
}

/// Why the layer being edited takes no edits of a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// AL-09.
    Locked,
    /// Muted, or another layer is soloed: the edit wouldn't show.
    Silent,
    /// AL-03: the action itself holds nothing for the channel.
    NotInAction,
    /// AL-05.
    NotMasked,
    /// An override layer above hides it: the edit wouldn't show.
    Covered,
    /// DA-03: a driven action plays the channel.
    Driven,
}

impl Closed {
    pub fn reason(self) -> &'static str {
        match self {
            Closed::Locked => "The active layer is locked; unlock it to edit",
            Closed::Silent => "The active layer isn't playing; unmute it or end the solo to edit",
            Closed::NotInAction => {
                "Key this channel in the action first (turn Layers Enabled off), then change it in the layer"
            }
            Closed::NotMasked => "This channel isn't in the active layer's mask",
            Closed::Covered => {
                "An override layer above hides this channel; edit that layer instead"
            }
            Closed::Driven => "A driven action plays this channel; turn its driving off to edit",
        }
    }
}

/// Where a part's value comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Keys(Curve),
    Plain(f64),
}

impl Source {
    pub(crate) fn at(&self, t: Tick) -> f64 {
        match self {
            Source::Keys(c) => c.value_at(t),
            Source::Plain(v) => *v,
        }
    }
    fn slope(&self, t: Tick) -> f64 {
        match self {
            Source::Keys(c) => c.derivative(t),
            Source::Plain(_) => 0.,
        }
    }
}

/// One layer, or the action itself (an override of nothing).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub kind: LayerKind,
    pub source: Source,
}

impl Part {
    fn over(&self, below: f64, t: Tick) -> f64 {
        match self.kind {
            LayerKind::Additive => below + self.source.at(t),
            LayerKind::Override => self.source.at(t),
        }
    }
}

/// The parts around the layer being edited.
#[derive(Clone, Debug, PartialEq)]
pub struct Mix {
    pub kind: LayerKind,
    /// The action, then the playing layers up to the edited one.
    pub below: Vec<Part>,
    /// The playing layers above it, the lowest first.
    pub above: Vec<Part>,
    /// The edited layer's value while it has no keys (AL-14).
    pub plain: Option<f64>,
    /// What an override layer that holds nothing shows (AL-04).
    pub setup: f64,
    /// The edited layer adds nothing here (muted, not masked...).
    pub silent: bool,
    pub closed: Option<Closed>,
    /// DA-03: driven actions play instead of everything above.
    pub driven: Option<Arc<Driving>>,
}

fn fold(parts: &[Part], start: f64, t: Tick) -> f64 {
    parts.iter().fold(start, |v, p| p.over(v, t))
}

impl Mix {
    /// What plays at `t` when the edited layer's keys give `keyed`.
    pub(crate) fn play(&self, keyed: Option<f64>, t: Tick) -> f64 {
        if let Some(driven) = &self.driven {
            return driven.value_at(t);
        }
        let below = fold(&self.below, 0., t);
        let own = keyed.or(self.plain);
        let here = match self.kind {
            _ if self.silent => below,
            LayerKind::Additive => below + own.unwrap_or(0.),
            LayerKind::Override => own.unwrap_or(self.setup),
        };
        fold(&self.above, here, t)
    }

    /// What the edited layer has to hold at `t` for `shown` to play there
    /// (AL-02, AL-08; for an override too, which AL-17 recommends).
    pub(crate) fn own(&self, shown: f64, t: Tick) -> f64 {
        let above: f64 = self.above.iter().map(|p| p.source.at(t)).sum();
        let below = match self.kind {
            LayerKind::Additive => fold(&self.below, 0., t),
            LayerKind::Override => 0.,
        };
        shown - above - below
    }

    /// How fast the parts around the edited layer change at `t`, per second.
    pub(crate) fn slope_around(&self, t: Tick) -> f64 {
        let above: f64 = self.above.iter().map(|p| p.source.slope(t)).sum();
        let below = match self.kind {
            LayerKind::Additive => self.below.iter().fold(0., |v, p| match p.kind {
                LayerKind::Additive => v + p.source.slope(t),
                LayerKind::Override => p.source.slope(t),
            }),
            LayerKind::Override => 0.,
        };
        above + below
    }

    /// Every curve in it, for a channel's key times.
    pub(crate) fn curves(&self) -> impl Iterator<Item = &Curve> {
        let parts = self.below.iter().chain(&self.above);
        parts.filter_map(|p| match &p.source {
            Source::Keys(c) => Some(c),
            Source::Plain(_) => None,
        })
    }
}

impl Curve {
    /// The first and last key time of all that plays here, layers included.
    pub fn key_span(&self) -> Option<(Tick, Tick)> {
        let around = self.mix.iter().flat_map(|m| m.curves());
        let driven = self.mix.as_ref().and_then(|m| m.driven.as_ref()?.span());
        std::iter::once(self)
            .chain(around)
            .filter_map(|c| Some((c.keys.first()?.time, c.keys.last()?.time)))
            .chain(driven)
            .reduce(|(a, b), (x, y)| (a.min(x), b.max(y)))
    }

    /// One curve without layers that plays the same on every frame from
    /// `first` to `last`, with a key on each; `None` where nothing is keyed.
    pub(crate) fn key_per_frame(
        &self,
        time: &SceneTime,
        (first, last): (Tick, Tick),
    ) -> Option<Curve> {
        self.key_span()?;
        let mut out = Curve {
            stepped: self.stepped,
            ..Default::default()
        };
        let frame = |t| crate::animation::frames(time.rate, t);
        for f in frame(first).floor() as i64..=frame(last).ceil() as i64 {
            let t = time.rate.tick_of(f);
            out.set(t, self.value_at(t));
        }
        Some(out)
    }

    /// The curve for a file or preset that has no action layers: itself
    /// where none plays, else what plays, over the scene range and all keys.
    pub fn for_export(&self, time: &SceneTime) -> Curve {
        if self.mix.is_none() {
            return self.clone();
        }
        let (first, last) = self.key_span().unwrap_or((time.start, time.end));
        let range = (first.min(time.start), last.max(time.end));
        self.key_per_frame(time, range).unwrap_or_else(|| {
            let mut plain = Curve::default();
            plain.set(time.start, self.value_at(time.start));
            plain
        })
    }
}
