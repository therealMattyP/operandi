//! LXO import of the selections on Mesh Operations (LMO-50 to 79): the
//! selection items linked to a step (`selops`) become the rows of its
//! Selection input, in their order, with their Enable, Invert and Blend.
//!
//! Picks by number count on the mesh just below the step (LMO-52). An
//! imported mesh's points and polygons have the same numbers here; edges
//! don't (LMO-53), so theirs are translated, once every step has its place
//! ([`settle_numbers`]). Above steps that number new elements in another
//! order the picks would be wrong, so there the step comes in switched off.
//! A row whose rule isn't measured, or has no match here, is named in the
//! report and its step comes in switched off, because without the row it
//! would change something else.
use super::mesh_stack_import::{PREVIOUS, Setting};
use super::phase1::{Extras, RawItem, Value};
use super::wire::Reader;
use super::{Control, Report, Result};
use crate::mesh_stack::OpStatus;
use crate::meshop_conditional_loop::{LoopMethod, LoopRules};
use crate::meshop_selection::{Blend, SelKind, SelectionSpace};
use crate::meshop_selection_items::{MAX_GROUP_DEPTH, SelLink, SelectionItem};
use crate::meshop_types::SelElement;
use crate::meshops::meshop_coplanar::CoplanarConnect;
use crate::{Mesh, Scene};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The most numbers one Select by Index holds here, and the most edge
/// numbers translated for one scene.
const MOST_NUMBERS: u64 = 10_000_000;

/// The picks of one selection (`DATA`, LMO-50 and 71).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Picks {
    /// First and last number of each run, as the file lists them.
    Numbers(Vec<(u32, u32)>),
    Pattern(Vec<bool>),
}

/// Reads a `DATA` chunk: its number and picks, or `None` for a type
/// nothing here uses.
pub(super) fn read_block(r: &mut Reader<'_>, c: &mut Control<'_>) -> Result<Option<(u32, Picks)>> {
    let number = r.u32()?;
    r.u32()?;
    let picks = match r.string(c)?.as_str() {
        "+intrange" => {
            let text = r.string(c)?;
            let parts = || text.split(',').map(str::trim).filter(|p| !p.is_empty());
            c.charge(parts().count() * size_of::<(u32, u32)>())?;
            let run = |part: &str| {
                let (a, b) = part.split_once('-').unwrap_or((part, part));
                let run = (a.trim().parse().ok()?, b.trim().parse().ok()?);
                (run.0 <= run.1).then_some(run)
            };
            parts().map(run).collect::<Option<_>>().map(Picks::Numbers)
        }
        "+pattern" => {
            let count = r.u32()? as usize;
            if count > (r.data.len() - r.pos) / 4 {
                return Err(r.error("truncated_payload", "A pattern exceeds its data block"));
            }
            c.charge(count)?;
            let mut bits = Vec::with_capacity(count);
            for _ in 0..count {
                bits.push(r.u32()? != 0);
            }
            Some(Picks::Pattern(bits))
        }
        _ => None,
    };
    Ok(picks.map(|picks| (number, picks)))
}

/// A step that picks by number, until [`settle_numbers`] knows the mesh its
/// numbers count on.
pub(super) struct Numbered {
    /// Mesh and Mesh Stack op id.
    pub(super) step: (u64, u64),
    picks: NumberedRows,
}

/// Its rows that count on that mesh.
#[derive(Default)]
struct NumberedRows {
    /// The kinds of element its numbers name.
    kinds: Vec<SelElement>,
    /// The selection items that pick edges, still in the file's numbers.
    edges: Vec<(u64, EdgePicks)>,
}

enum EdgePicks {
    Numbers(Vec<(u32, u32)>),
    Range { start: u32, end: u32, step: u32 },
    Pattern(Vec<bool>),
}

impl EdgePicks {
    /// The picked numbers of `count` edges.
    fn of(&self, count: u32) -> Vec<u32> {
        let mut out = match self {
            Self::Numbers(runs) => {
                let mut picked = Vec::new();
                let mut runs = runs.clone();
                runs.sort_unstable();
                // Each edge once, however often the runs name it.
                let mut next = 0;
                for (a, b) in runs {
                    let end = b.saturating_add(1).min(count);
                    picked.extend(a.max(next)..end);
                    next = next.max(end);
                }
                picked
            }
            Self::Range { start, end, step } => {
                let end = end.saturating_add(1).min(count);
                (*start..end).step_by(*step as usize).collect()
            }
            Self::Pattern(bits) => {
                let on = |n: &u32| bits[*n as usize % bits.len()];
                (0..count).filter(on).collect()
            }
        };
        out.dedup();
        out
    }
}

/// A step's Selection input.
#[derive(Default)]
pub(super) struct Selection {
    pub(super) rows: Vec<SelLink>,
    numbered: NumberedRows,
    /// The selections that don't come in, by the file's type.
    pub(super) held: BTreeSet<String>,
}

impl Selection {
    /// What is left to settle once this is the Selection of `step`.
    pub(super) fn numbered(self, step: (u64, u64)) -> Option<Numbered> {
        let picks = self.numbered;
        (!picks.kinds.is_empty()).then_some(Numbered { step, picks })
    }
}

/// What the rows are made from.
pub(super) struct File<'a> {
    pub(super) extras: &'a Extras,
    /// The steps made so far, by the file's items.
    pub(super) made: &'a BTreeMap<u32, (u64, u64)>,
    /// The mesh the step is on.
    pub(super) mesh: u64,
    /// Some of that mesh's polygons were left out, so the file's polygon
    /// and edge numbers mean others here.
    pub(super) gaps: bool,
}

/// The Selection input of operation `op`, whose step here picks `here`:
/// `rows` are the file's selection items, first to run first (LMO-56).
pub(super) fn selection(
    scene: &mut Scene,
    file: &File<'_>,
    op: &RawItem,
    rows: &[&RawItem],
    here: SelElement,
) -> Selection {
    let mut out = Selection::default();
    // LMO-08, LMO-51: the operation says what its rows pick.
    let Some(kind) = file.number(op, "selectionType").and_then(element) else {
        out.held.insert("without a kind".into());
        return out;
    };
    let mut maker = Maker {
        scene,
        file,
        out,
        depth: 0,
    };
    let made = maker.rows(rows, kind);
    let made = match &made[..] {
        [] => vec![],
        _ if kind == here => made,
        // The points or edges of what is picked (MSS-110, MFO-08).
        [row] if size(kind) > size(here) && !row.invert && row.convert.is_none() => {
            let mut row = row.clone();
            row.convert = Some(kind);
            vec![row]
        }
        _ if size(kind) > size(here) => {
            let mut group = maker.group(made);
            group.convert = Some(kind);
            vec![group]
        }
        // Harden takes every edge with a picked point (b5-all), not only
        // those between two. Others that go up aren't measured.
        _ if op.kind == HARDEN && kind == SelElement::Point && here == SelElement::Edge => {
            vec![maker.touching(made, kind)]
        }
        _ => {
            let held = "of another kind than the step takes here";
            maker.out.held.insert(held.into());
            made
        }
    };
    maker.out.rows = made;
    maker.out
}

const HARDEN: &str = "hardedge.meshop.item";

/// Whether a kind is made of another: polygons of edges of points.
fn size(kind: SelElement) -> u8 {
    match kind {
        SelElement::Point => 0,
        SelElement::Edge => 1,
        SelElement::Polygon => 2,
    }
}

/// The kind a `selectionType` code names (LMO-08).
fn element(code: f64) -> Option<SelElement> {
    match &(code as u32).to_be_bytes() {
        b"POLY" => Some(SelElement::Polygon),
        b"EDGE" => Some(SelElement::Edge),
        b"VERX" => Some(SelElement::Point),
        _ => None,
    }
}

impl File<'_> {
    fn value(&self, item: &RawItem, key: &str) -> Option<Value> {
        Setting::read(&[item], self.extras, key).map(|s| s.value.clone())
    }
    fn number(&self, item: &RawItem, key: &str) -> Option<f64> {
        match self.value(item, key)? {
            Value::Number(n) => Some(n),
            Value::Text(_) => None,
        }
    }
    fn text(&self, item: &RawItem, key: &str) -> Option<String> {
        match self.value(item, key)? {
            Value::Text(t) => Some(t),
            Value::Number(_) => None,
        }
    }
    fn on(&self, item: &RawItem, key: &str) -> Option<bool> {
        Some(self.number(item, key)? != 0.)
    }
    fn whole(&self, item: &RawItem, key: &str) -> Option<u32> {
        let n = self.number(item, key)?;
        (n.fract() == 0. && (0. ..=f64::from(u32::MAX)).contains(&n)).then_some(n as u32)
    }
    /// Whether `item`'s choice `key` is `word`.
    fn is(&self, item: &RawItem, key: &str, word: &str) -> bool {
        self.text(item, key).is_some_and(|t| t == word)
    }
    /// The row's Blend Mode (LMO-57).
    fn blend(&self, item: &RawItem) -> Option<Blend> {
        match self.text(item, "blendmode")?.as_str() {
            "override" => Some(Blend::Override),
            "add" => Some(Blend::Add),
            "subtract" => Some(Blend::Subtract),
            "multiply" => Some(Blend::Multiply),
            _ => None,
        }
    }
    /// The picks stored under `name`; no numbers when none were ever made.
    fn picks(&self, item: &RawItem, name: &str) -> Option<Picks> {
        match item.blocks.get(name) {
            Some(block) => self.extras.blocks.get(block).cloned(),
            None => Some(Picks::Numbers(vec![])),
        }
    }
}

/// Makes the rows of one step.
struct Maker<'s, 'a> {
    scene: &'s mut Scene,
    file: &'a File<'a>,
    out: Selection,
    /// How many groups the rows being made are in.
    depth: usize,
}

impl Maker<'_, '_> {
    /// `rows` as links that pick in `kind`.
    fn rows(&mut self, rows: &[&RawItem], kind: SelElement) -> Vec<SelLink> {
        // LMO-59: a row that is off is skipped, so losing it changes nothing.
        let on = |i: &&RawItem| self.file.on(i, "enable") != Some(false);
        // LMO-73/74, 107: Convert, Invert and some others work on all the rows above them,
        // which become a group here.
        let last = rows.iter().rposition(|i| on(i) && self.reshapes(i, kind));
        let (mut links, rest) = match last {
            Some(at) => (self.reshaped(rows[at], &rows[..at], kind), &rows[at + 1..]),
            None => (vec![], rows),
        };
        for row in rest {
            let enable = self.file.on(row, "enable") != Some(false);
            // Off: Convert and Invert would need their rows in a group.
            if self.reshapes(row, kind) {
                continue;
            }
            let first = !links.iter().any(|l: &SelLink| l.enable);
            match self.row(row, kind, first) {
                Some(link) => links.push(SelLink { enable, ..link }),
                None if enable => self.hold(row),
                None => {}
            }
        }
        links
    }

    fn hold(&mut self, row: &RawItem) {
        self.out.held.insert(format!("“{}”", row.kind));
    }

    /// Whether `row` works out its result from all the rows above it
    /// together, in a way one row here can't.
    fn reshapes(&self, row: &RawItem, kind: SelElement) -> bool {
        match &*row.kind {
            "convert.selop.item" | "invert.selop.item" => true,
            "growshrink.selop.item" => self.file.blend(row) != Some(Blend::Override),
            "boundaryedges.selop.item" => kind == SelElement::Edge,
            _ => false,
        }
    }

    /// The kind the rows above `row` are read in (LMO-74, LMO-103).
    fn reads(&self, row: &RawItem, kind: SelElement) -> Option<SelElement> {
        match &*row.kind {
            "convert.selop.item" => match self.file.text(row, "type")?.as_str() {
                "vertex" => Some(SelElement::Point),
                "edge" => Some(SelElement::Edge),
                "polygon" => Some(SelElement::Polygon),
                _ => None,
            },
            "boundaryedges.selop.item" => Some(SelElement::Polygon),
            _ => Some(kind),
        }
    }

    /// A row over `above` that [`Self::reshapes`]: its own result from
    /// everything above, then that blended with what was above (LMO-107).
    fn reshaped(&mut self, row: &RawItem, above: &[&RawItem], kind: SelElement) -> Vec<SelLink> {
        let on = |i: &&&RawItem| self.file.on(i, "enable") != Some(false);
        let outline = row.kind == "boundaryedges.selop.item";
        if outline && above.iter().filter(on).count() == 0 {
            // With no rows above, the open edges of the mesh (LMO-103).
            let border = self.add(SelKind::Border {}, Some(row.label()));
            return vec![self.own(row, SelLink::new(border))];
        }
        let from = self.reads(row, kind);
        let blend = self.file.blend(row);
        // Polygons above an outline are read as polygons anyway.
        let plain = |i: &&&RawItem| outline && self.reads(i, kind) == from;
        let mut others = above.iter().filter(|i| !plain(i));
        let nested = others.any(|i| on(&i) && self.reshapes(i, kind));
        // A file can't nest without end, or read the same rows twice at every
        // level. What Convert does above an outline isn't one rule.
        let twice = blend != Some(Blend::Override) && from != Some(kind);
        let fits = self.depth + 1 < MAX_GROUP_DEPTH && !(nested && (twice || outline));
        let (Some(from), Some(blend), true) = (from, blend, fits) else {
            self.hold(row);
            return vec![];
        };
        self.depth += 1;
        let inner = self.rows(above, from);
        let plain = if twice {
            self.rows(above, kind)
        } else {
            inner.clone()
        };
        self.depth -= 1;
        if !inner.iter().any(|l| l.enable) {
            self.hold(row);
            return inner;
        }
        let read = self.group(inner);
        let made = match &*row.kind {
            "invert.selop.item" => SelLink {
                invert: true,
                ..read.clone()
            },
            "growshrink.selop.item" => {
                let Some(rule) = self.file.rule(row, kind, false) else {
                    self.hold(row);
                    return vec![];
                };
                let grown = SelLink::new(self.add(rule, None));
                self.group(vec![read.clone(), over(grown, Blend::Override)])
            }
            _ if outline => self.outline(&read),
            _ => SelLink {
                convert: (from != kind).then_some(from),
                ..read.clone()
            },
        };
        let own = self.own(row, made);
        if blend == Blend::Override {
            return vec![own];
        }
        let above = if twice { self.group(plain) } else { read };
        vec![over(above, Blend::Override), own]
    }

    /// `link` with `row`'s own Invert and Blend.
    fn own(&self, row: &RawItem, link: SelLink) -> SelLink {
        let invert = self.file.on(row, "invert") == Some(true);
        SelLink {
            invert: link.invert != invert,
            blend: self.file.blend(row).unwrap_or(Blend::Override),
            ..link
        }
    }

    /// The outline of the polygons `read` picks: their edges that another
    /// polygon has too, or that are open.
    fn outline(&mut self, read: &SelLink) -> SelLink {
        let edges = |link: SelLink| SelLink {
            convert: Some(SelElement::Polygon),
            ..link
        };
        let mut others = read.clone();
        others.invert = true;
        let others = self.group(vec![over(others, Blend::Override)]);
        let open = SelLink::new(self.add(SelKind::Border {}, None));
        let beside = self.group(vec![
            over(edges(others), Blend::Override),
            over(open, Blend::Add),
        ]);
        let theirs = over(edges(read.clone()), Blend::Override);
        self.group(vec![theirs, over(beside, Blend::Multiply)])
    }

    fn group(&mut self, rows: Vec<SelLink>) -> SelLink {
        let resolved = vec![];
        let item = self.add(SelKind::Group { rows, resolved }, None);
        SelLink::new(item)
    }

    /// The elements that touch what `rows` pick in `kind`: all but those
    /// made only of what they don't pick.
    fn touching(&mut self, rows: Vec<SelLink>, kind: SelElement) -> SelLink {
        let mut others = self.group(rows);
        others.invert = true;
        let mut apart = self.group(vec![others]);
        apart.convert = Some(kind);
        apart.invert = true;
        apart
    }

    /// A new selection item. (`SelectionItems::add` looks through every
    /// name, which a file with very many rows would make slow.)
    fn add(&mut self, kind: SelKind, label: Option<String>) -> u64 {
        let items = &mut self.scene.selection_items;
        let id = items.next_id;
        items.next_id += 1;
        let name = label.filter(|l| !l.is_empty());
        let name = name.unwrap_or_else(|| kind.label().to_owned());
        items.items.push(SelectionItem { id, name, kind });
        id
    }

    /// One row that stands by itself; `None` when it can't come in.
    /// `first`: no row before it counts.
    fn row(&mut self, row: &RawItem, kind: SelElement, first: bool) -> Option<SelLink> {
        let blend = self.file.blend(row)?;
        if row.kind == "border.selop.item" && kind == SelElement::Polygon {
            // LMO-102: every polygon with an open edge.
            let open = self.add(SelKind::Border {}, Some(row.label()));
            let touching = self.touching(vec![SelLink::new(open)], SelElement::Edge);
            return Some(self.own(row, touching));
        }
        let numbered = matches!(
            &*row.kind,
            "index.selop.item" | "selbyrange.selop.item" | "pattern.selop.item"
        );
        let (what, edges) = if numbered {
            if self.file.gaps && kind != SelElement::Point {
                return None;
            }
            let (what, picks) = self.file.numbered(row)?;
            if !self.out.numbered.kinds.contains(&kind) {
                self.out.numbered.kinds.push(kind);
            }
            (what, picks.filter(|_| kind == SelElement::Edge))
        } else {
            (self.file.rule(row, kind, first)?, None)
        };
        let space = what.measures_geometry().then_some(SelectionSpace::Model);
        let convert = set_kind(row, self.file).filter(|own| *own != kind);
        let item = self.add(what, Some(row.label()));
        if let Some(picks) = edges {
            self.out.numbered.edges.push((item, picks));
        }
        // LMO-104: Soft is every edge that isn't stored as hard.
        let soft = row.kind == "hardedge.selop.item" && !self.file.is(row, "type", "hard");
        Some(SelLink {
            invert: (self.file.on(row, "invert") == Some(true)) != soft,
            blend,
            convert,
            space,
            ..SelLink::new(item)
        })
    }
}

fn over(link: SelLink, blend: Blend) -> SelLink {
    SelLink { blend, ..link }
}

/// A polygon tag of the type PICK names a set of polygons, also on a step
/// that picks something else (LMO-70).
fn set_kind(row: &RawItem, file: &File<'_>) -> Option<SelElement> {
    let picks = row.kind == "pmodel.polygonTagSelOp.item" && file.is(row, "ptagName", "PICK");
    picks.then_some(SelElement::Polygon)
}

/// Rows that pick nothing, whatever the mesh has.
fn nothing() -> SelKind {
    let pattern = "0".into();
    SelKind::Pattern { pattern }
}

fn index(numbers: &[(u32, u32)]) -> SelKind {
    let run = |&(a, b): &(u32, u32)| match a == b {
        true => a.to_string(),
        false => format!("{a}-{b}"),
    };
    SelKind::Index {
        index: numbers.iter().map(run).collect::<Vec<_>>().join(","),
        made_on: None,
    }
}

impl File<'_> {
    /// Index, Range and Pattern: the row for points and polygons, and the
    /// same picks for edges, which still need their numbers. An empty
    /// Select by Index has none, and does nothing here either (MSS-13).
    fn numbered(&self, row: &RawItem) -> Option<(SelKind, Option<EdgePicks>)> {
        match &*row.kind {
            "index.selop.item" => {
                let Picks::Numbers(runs) = self.picks(row, "selection")? else {
                    return None;
                };
                let count: u64 = runs.iter().map(|(a, b)| u64::from(b - a) + 1).sum();
                let kind = (count <= MOST_NUMBERS).then(|| index(&runs))?;
                let edges = (!runs.is_empty()).then_some(EdgePicks::Numbers(runs));
                Some((kind, edges))
            }
            "pattern.selop.item" => {
                let Picks::Pattern(bits) = self.picks(row, "pattern")? else {
                    return None;
                };
                if bits.is_empty() {
                    return None;
                }
                let words = bits.iter().map(|on| if *on { "1" } else { "0" });
                let pattern = words.collect::<Vec<_>>().join(",");
                Some((SelKind::Pattern { pattern }, Some(EdgePicks::Pattern(bits))))
            }
            _ => {
                let key = |key| self.whole(row, key);
                let (start, end, step) = (key("start")?, key("end")?, key("step")?);
                // LMO-72: n is taken when n - start + 1 divides by the step.
                let start = start.checked_add(step.checked_sub(1)?)?;
                let kind = match (start, end) {
                    _ if start > end => nothing(),
                    // An End of 0 means the last one here.
                    (0, 0) => index(&[(0, 0)]),
                    _ => SelKind::Range { start, end, step },
                };
                Some((kind, Some(EdgePicks::Range { start, end, step })))
            }
        }
    }

    /// The rows that pick by a rule, where theirs is measured and ours the
    /// same (docs/questions/lxo-mesh-operations.md has the others).
    fn rule(&self, row: &RawItem, kind: SelElement, first: bool) -> Option<SelKind> {
        Some(match &*row.kind {
            "previous.selop" => {
                // LMO-66: the source must run before this step.
                let (mesh, source) = *self.made.get(&row.link(PREVIOUS)?)?;
                let name = self.text(row, "name")?;
                (mesh == self.mesh).then_some(SelKind::Previous { source, name })?
            }
            "useselectionset.selop.item" => SelKind::SelectionSet {
                name: self.text(row, "name")?,
            },
            "pmodel.polygonTagSelOp.item" => {
                let name = self.text(row, "ptagValue")?;
                match self.text(row, "ptagName")?.as_str() {
                    "MATR" => SelKind::PolygonTag { tag: 0, name },
                    "PART" => SelKind::PolygonTag { tag: 1, name },
                    "PICK" => SelKind::SelectionSet { name },
                    _ => return None,
                }
            }
            "boundaryedges.selop.item" if !first => SelKind::BoundaryEdges {},
            "border.selop.item" => SelKind::Border {},
            "connect.selop.item" => SelKind::Connected {},
            "coplanar.selop.item" => SelKind::Coplanar {
                angle: self.number(row, "angle")?.to_degrees(),
                connect: match self.text(row, "connect")?.as_str() {
                    "none" => CoplanarConnect::None,
                    "polygon" => CoplanarConnect::Polygon,
                    "select" => CoplanarConnect::Select,
                    _ => return None,
                },
                range: self.number(row, "range")?,
            },
            "growshrink.selop.item" => {
                let steps = self.number(row, "steps")?;
                let fits = steps.fract() == 0. && steps.abs() <= f64::from(i32::MAX);
                let steps = fits.then_some(steps as i32)?;
                SelKind::GrowShrink { steps }
            }
            "hardedge.selop.item" if self.is(row, "type", "hard") => SelKind::HardEdges {},
            "hardedge.selop.item" if self.is(row, "type", "soft") && kind == SelElement::Edge => {
                SelKind::HardEdges {}
            }
            "loop.selop.item" => SelKind::Loop {},
            "ring.selop.item" => SelKind::Ring {},
            "selop.loopConditional.item" => SelKind::ConditionalLoop(self.loop_rules(row)?),
            "selop.vmap.item"
                if self.is(row, "MapType", "Weight") && self.is(row, "Method", "Component") =>
            {
                let min = self.number(row, "ValueToSelect")?;
                // LMO-76: a Maximum below the Minimum doesn't count here.
                let max = match self.on(row, "UseMaximum")? {
                    true => self.number(row, "Maximum").filter(|max| *max >= min)?,
                    false => min - 1.,
                };
                let map = self.text(row, "MapName")?;
                SelKind::VertexMapValue { map, min, max }
            }
            _ => return None,
        })
    }

    fn loop_rules(&self, row: &RawItem) -> Option<LoopRules> {
        let on = |key| self.on(row, key);
        let whole = |key| self.whole(row, key);
        Some(LoopRules {
            loop_both_dirs: on("loopBothDirs")?,
            direction_ab: on("directionAB")?,
            method: match self.text(row, "method")?.as_str() {
                "middle" => LoopMethod::Middle,
                "angle" => LoopMethod::Angle,
                "dot" => LoopMethod::Dot,
                _ => return None,
            },
            cap_loop_count: whole("capLoopCount")?,
            stop_at_selection: on("stopAtSelection")?,
            stop_at_selection_count: whole("stopAtSelectionCount")?,
            stop_at_shared_polygon: on("stopAtSharedPolygon")?,
            stop_at_sharp_angles: on("stopAtSharpAngles")?,
            stop_at_selection_set: on("stopAtSelectionSet")?,
            stop_at_set_name: self.text(row, "stopAtSetName")?,
            stop_at_set_count: whole("stopAtSetCount")?,
            stop_at_seam_map: on("stopAtSeamMap")?,
            stop_at_seam_name: self.text(row, "stopAtSeamName")?,
            stop_at_seam_count: whole("stopAtSeamCount")?,
            stop_at_length: on("stopAtLength")?,
            stop_at_length_tolerance: self.number(row, "stopAtLengthTolerance")?,
        })
    }
}

/// `mesh`'s edges in the file's order: polygon by polygon, around each from
/// its first corner, every edge where it is met first (LMO-53).
fn edge_order(mesh: &Mesh) -> Vec<(u32, u32)> {
    let mut seen = HashSet::new();
    (0..mesh.faces.len())
        .flat_map(|f| mesh.element_spans(f))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .filter(|edge| seen.insert(*edge))
        .collect()
}

/// The steps that give points, edges and polygons the same numbers as the
/// file's program does, new ones too (measured: u4, d6m, u3). Every other
/// step that makes or removes elements numbers them differently, or isn't
/// compared yet (LMO-55).
const SAME_NUMBERS: &[(&str, &[SelElement])] = &[
    (
        "mirror.clone.item",
        &[SelElement::Point, SelElement::Edge, SelElement::Polygon],
    ),
    (
        "pmodel.meshmerge",
        &[SelElement::Point, SelElement::Edge, SelElement::Polygon],
    ),
    ("pmodel.triangulate.item", &[SelElement::Point]),
];

/// Turns the edge numbers of `steps` from the file's into Operandi's, on
/// the mesh below each step. A step is switched off and listed when its
/// numbers could name other elements here: after steps that number
/// differently, or steps in `lost`, which don't do here what they did there.
pub(super) fn settle_numbers(
    scene: &mut Scene,
    steps: Vec<Numbered>,
    mut lost: BTreeSet<(u64, u64)>,
    report: &mut Report,
) {
    let runtime = crate::mesh_stack::Runtime::default();
    // Opening a file never runs a script by itself.
    let ops = scene.items.iter().filter_map(|i| i.mesh_stack.as_ref());
    let scripts = ops
        .flat_map(|s| &s.ops)
        .any(|op| op.kind.type_id() == crate::meshop_python::PYTHON_MESHOP);
    let mut left = MOST_NUMBERS;
    for Numbered { step, picks } in steps {
        let below = Below {
            scene,
            runtime: (!scripts).then_some(&runtime),
            lost: &lost,
        };
        let made = below.mesh(step, &picks.kinds).and_then(|mesh| {
            let edges = picks.edges.iter();
            let row = |(item, picks): &(u64, EdgePicks)| {
                left = left.checked_sub(mesh.faces.len() as u64 + 1)?;
                Some((*item, our_edges(&mesh, picks)?))
            };
            edges.map(row).collect::<Option<Vec<_>>>()
        });
        if let Some(made) = made {
            for (item, kind) in made {
                if let Some(item) = scene.selection_items.get_mut(item) {
                    item.kind = kind;
                }
            }
            continue;
        }
        let stack = scene.item_mut(step.0).and_then(|i| i.mesh_stack.as_mut());
        let op = stack.and_then(|s| s.ops.iter_mut().find(|o| o.id == step.1));
        if let Some(op) = op.filter(|op| op.enabled) {
            op.enabled = false;
            lost.insert(step);
            report.omit(
                "picks by number on what other mesh operations made, which Operandi numbers \
                 differently (their steps come in switched off: pick again)",
            );
        }
    }
}

/// `picks` on `mesh` in Operandi's edge numbers.
fn our_edges(mesh: &Mesh, picks: &EdgePicks) -> Option<SelKind> {
    let theirs = edge_order(mesh);
    let ours = mesh.edges();
    let mut numbers = Vec::new();
    for n in picks.of(u32::try_from(theirs.len()).ok()?) {
        numbers.push(ours.binary_search(&theirs[n as usize]).ok()? as u32);
    }
    numbers.sort_unstable();
    Some(match numbers.is_empty() {
        true => nothing(),
        false => index(&runs(&numbers)),
    })
}

/// Finds the mesh a step's numbers count on.
struct Below<'a> {
    scene: &'a Scene,
    /// Runs the steps; `None` when they may not run.
    runtime: Option<&'a crate::mesh_stack::Runtime>,
    lost: &'a BTreeSet<(u64, u64)>,
}

impl Below<'_> {
    /// The mesh below step `op` of `mesh`, when its elements of `kinds`
    /// have the numbers the file means.
    fn mesh(&self, (mesh, op): (u64, u64), kinds: &[SelElement]) -> Option<crate::Shared<Mesh>> {
        let mut item = self.scene.item(mesh)?.clone();
        let stack = item.mesh_stack.as_mut()?;
        let at = stack.ops.iter().position(|o| o.id == op)?;
        stack.ops.truncate(at);
        let ops = stack.ops.clone();
        if ops.iter().any(|o| self.lost.contains(&(mesh, o.id))) {
            return None;
        }
        let mut now = item.mesh.shared().clone();
        if !ops.iter().any(|o| o.enabled) {
            return Some(now);
        }
        let result = self.runtime?.current(self.scene, &item)?;
        let failed = |s: &OpStatus| matches!(s, OpStatus::Failed(_));
        if result.statuses.iter().any(failed) {
            return None;
        }
        for (at, op) in ops.iter().enumerate().filter(|(_, o)| o.enabled) {
            let next = self.runtime?.op_result(mesh, at)?;
            let type_id = op.kind.type_id();
            let known = SAME_NUMBERS.iter().find(|(id, _)| *id == type_id);
            let same = known.is_some_and(|(_, same)| kinds.iter().all(|k| same.contains(k)));
            if !(same && keeps(&now, &next) || unchanged(&now, &next)) {
                return None;
            }
            now = next;
        }
        Some(now)
    }
}

/// Whether `after` only moves `before`'s points or changes its maps.
fn unchanged(before: &Mesh, after: &Mesh) -> bool {
    let corners = |m: &Mesh, f: usize| m.element_spans(f).collect::<Vec<_>>();
    before.vertices.len() == after.vertices.len()
        && before.faces.len() == after.faces.len()
        && (0..before.faces.len()).all(|f| corners(before, f) == corners(after, f))
}

/// Whether `after` still has `before`'s points, any new ones after them.
fn keeps(before: &Mesh, after: &Mesh) -> bool {
    after.vertices.len() >= before.vertices.len()
        && (before.vertices.iter().zip(after.vertices.iter())).all(|(a, b)| a == b)
}

/// Sorted `numbers` as runs.
fn runs(numbers: &[u32]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &n in numbers {
        match out.last_mut() {
            Some((_, end)) if *end + 1 == n => *end = n,
            _ => out.push((n, n)),
        }
    }
    out
}
