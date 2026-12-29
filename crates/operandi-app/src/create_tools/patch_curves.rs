//! Draw Patch, also Duplicate > Patch Curves (PAT-01, PAT-04, measured by
//! hand 2026-12-22): the first click shows a square at the middle of every
//! curve piece, then picking the squares round an outline of three or four
//! pieces makes the patch on the last pick.
//!
//! A curve that shares a point with another one along the way counts as
//! separate pieces between those points; the curve itself isn't cut.
//!
//! Kept from before: ends within 0.1 mm count as shared, because
//! Operandi's drawn curves have their own end points (the reference needs
//! merged points). A shared point along a curve must be one point.
use crate::draw_tools::{DrawKind, DrawTool, GRAB, LastPatch, PatchOptions};
use crate::*;
use operandi_core::curves;
use std::collections::{BTreeMap, BTreeSet};

/// Ends closer than this count as shared (PCH choice, kept for G7 PC-2).
const END_TOLERANCE: f64 = 1e-4;
/// The squares' side on screen, and how near a click takes one.
const SQUARE_SIZE: f32 = 9.;
const SQUARE_REACH: f32 = GRAB * 1.5;
/// The status line when the tool starts.
pub(crate) const START_HINT: &str = "Draw Patch · click in the view to show a square on each curve, then click three or four squares round an outline";

/// A curve's polygon number, and which of its pieces.
pub(crate) type PieceKey = (u32, u32);

/// One piece of an open curve of the active mesh that Draw Patch can pick.
#[derive(Clone)]
struct PatchPiece {
    key: PieceKey,
    /// Sampled world points, first to last.
    samples: Vec<DVec3>,
    /// Where its square sits: the middle of the piece.
    handle: DVec3,
    /// The mesh points at the piece's two ends (local indices).
    ends: [u32; 2],
}

impl PatchPiece {
    fn new(key: PieceKey, samples: Vec<DVec3>, ends: [u32; 2]) -> Self {
        Self {
            key,
            handle: operandi_core::patch::by_length(&samples, 3)[1],
            samples,
            ends,
        }
    }

    /// Its first and last point, the other way round when `reversed`.
    fn span(&self, reversed: bool) -> [DVec3; 2] {
        let (first, last) = (self.samples[0], self.samples[self.samples.len() - 1]);
        if reversed {
            [last, first]
        } else {
            [first, last]
        }
    }
}

/// The points that more than one of these curves use.
fn shared_points<'a>(curves: impl Iterator<Item = &'a [u32]>) -> BTreeSet<u32> {
    let mut first_user = BTreeMap::new();
    let mut shared = BTreeSet::new();
    for (k, points) in curves.enumerate() {
        for &v in points {
            if *first_user.entry(v).or_insert(k) != k {
                shared.insert(v);
            }
        }
    }
    shared
}

/// The pieces of curve `face` between the `shared` points it passes.
fn pieces_of(
    face: u32,
    ids: &[u32],
    control: &[DVec3],
    samples: &[DVec3],
    shared: &BTreeSet<u32>,
) -> Vec<PatchPiece> {
    let end = samples.len() - 1;
    // The mesh point sitting at each end of the drawn curve.
    let nearest = |p: DVec3| -> u32 {
        let away = |k: usize| (control[k] - p).length();
        let near = (0..control.len()).min_by(|&a, &b| away(a).total_cmp(&away(b)));
        ids[near.unwrap_or(0)]
    };
    let places = operandi_core::curve_pieces::point_places(control, samples);
    let mut cuts = vec![(0, nearest(samples[0]))];
    cuts.extend(
        ids.iter()
            .zip(places)
            .filter_map(|(&v, at)| Some((at?, v)))
            .filter(|&(at, v)| at > 0 && at < end && shared.contains(&v)),
    );
    cuts.push((end, nearest(samples[end])));
    cuts.windows(2)
        .filter(|w| w[1].0 > w[0].0)
        .enumerate()
        .map(|(k, w)| {
            let ((from, a), (to, b)) = (w[0], w[1]);
            PatchPiece::new((face, k as u32), samples[from..=to].to_vec(), [a, b])
        })
        .collect()
}

/// Picked pieces running on from one another.
struct Chain<'a> {
    /// Each piece and whether it runs backwards.
    pieces: Vec<(&'a PatchPiece, bool)>,
    /// The last one ends where the first begins.
    closed: bool,
}

/// `picks` as a chain, each piece starting where the one before ends, or
/// `None` when they don't meet that way (or one no longer exists).
fn chain<'a>(candidates: &'a [PatchPiece], picks: &[PieceKey]) -> Option<Chain<'a>> {
    let meet = |p: DVec3, q: DVec3| (p - q).length() <= END_TOLERANCE;
    let pieces: Vec<&PatchPiece> = picks
        .iter()
        .map(|key| candidates.iter().find(|c| c.key == *key))
        .collect::<Option<_>>()?;
    let first = *pieces.first()?;
    let from = |reversed: bool| {
        let [begin, mut at] = first.span(reversed);
        let mut out = vec![(first, reversed)];
        for piece in &pieces[1..] {
            let turned = [false, true]
                .into_iter()
                .find(|&t| meet(piece.span(t)[0], at))?;
            at = piece.span(turned)[1];
            out.push((*piece, turned));
        }
        Some(Chain {
            pieces: out,
            closed: meet(at, begin),
        })
    };
    let (ahead, back) = (from(false), from(true));
    match (&ahead, &back) {
        (Some(a), Some(b)) if b.closed && !a.closed => back,
        (None, _) => back,
        _ => ahead,
    }
}

/// What a click on a piece's square does (PAT-01).
#[derive(Debug, PartialEq)]
enum PiecePick {
    /// Already picked: nothing.
    Nothing,
    /// The picks so far.
    Picked(Vec<PieceKey>),
    /// The outline is closed: make the patch.
    Outline(Vec<PieceKey>),
}

fn pick_piece(candidates: &[PatchPiece], picks: &[PieceKey], key: PieceKey) -> PiecePick {
    if picks.contains(&key) {
        return PiecePick::Nothing;
    }
    let mut out = picks.to_vec();
    out.push(key);
    match chain(candidates, &out) {
        Some(c) if c.closed && out.len() >= 3 => PiecePick::Outline(out),
        Some(_) if out.len() < 4 => PiecePick::Picked(out),
        // It doesn't go on from the last one: it replaces the picks.
        _ => PiecePick::Picked(vec![key]),
    }
}

impl Operandi {
    /// The pieces of the active mesh's open curves.
    fn patch_candidates(&self) -> Vec<PatchPiece> {
        let Some(item) = self.editor.scene.active().filter(|i| i.is_mesh()) else {
            return Vec::new();
        };
        let m = &item.mesh;
        let open: Vec<(usize, operandi_core::curves::CurveKind)> = (0..m.faces.len())
            .filter_map(|f| match m.attributes.representations.get(f) {
                Some(operandi_core::PolygonRepresentation::Polyline {
                    closed: false,
                    curve,
                }) => Some((f, *curve)),
                _ => None,
            })
            .collect();
        let shared = shared_points(open.iter().map(|&(f, _)| m.faces[f].vertices.as_slice()));
        let mut out = Vec::new();
        for (f, curve) in open {
            let ids = &m.faces[f].vertices;
            let world = |v: &u32| {
                let p = m.vertices[*v as usize];
                self.editor.scene.world_point(item.id, p)
            };
            let control: Vec<DVec3> = ids.iter().map(world).collect();
            let samples = curves::sample(&control, curve, false, curves::FREEZE_STEPS);
            if samples.len() >= 2 {
                out.extend(pieces_of(f as u32, ids, &control, &samples, &shared));
            }
        }
        out
    }

    /// The piece whose square is under `pos`.
    fn patch_square_at(&self, pieces: &[PatchPiece], pos: Pos2, r: Rect) -> Option<PieceKey> {
        pieces
            .iter()
            .filter_map(|c| {
                let (q, _) = self.camera.project(c.handle, r)?;
                let away = q.distance(pos);
                (away <= SQUARE_REACH).then_some((c.key, away))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(key, _)| key)
    }

    pub(crate) fn patch_press(
        &mut self,
        pos: Pos2,
        r: Rect,
        button: u8,
    ) -> Option<input::GestureKind> {
        let tool = self.draw.clone()?;
        if button != 0 {
            return Some(input::GestureKind::Blocked);
        }
        let candidates = self.patch_candidates();
        if !tool.patch_zones {
            self.status = if candidates.is_empty() {
                "Draw Patch: this mesh has no open curves; draw three or four first".into()
            } else {
                "Draw Patch · click three or four squares round an outline".into()
            };
            if let Some(t) = self.draw.as_mut() {
                t.patch_zones = true;
            }
            return Some(input::GestureKind::Blocked);
        }
        let Some(key) = self.patch_square_at(&candidates, pos, r) else {
            return Some(input::GestureKind::Blocked);
        };
        match pick_piece(&candidates, &tool.picks, key) {
            PiecePick::Nothing => {}
            PiecePick::Picked(picks) => {
                self.status = if picks.len() <= tool.picks.len() {
                    "Draw Patch: that curve doesn't go on from the last one, so the picks start again from it".into()
                } else {
                    format!("Draw Patch: {} picked", picks.len())
                };
                if let Some(t) = self.draw.as_mut() {
                    t.picks = picks;
                    t.last_patch = None;
                }
            }
            PiecePick::Outline(picks) => {
                let built = self.add_patch(&candidates, &picks, &tool.patch);
                let last_patch = built.then(|| self.last_patch(picks));
                if let Some(t) = self.draw.as_mut() {
                    t.picks.clear();
                    t.last_patch = last_patch;
                }
            }
        }
        Some(input::GestureKind::Blocked)
    }

    /// The patch just made, to rebuild when an option changes.
    fn last_patch(&mut self, picks: Vec<PieceKey>) -> LastPatch {
        LastPatch {
            picks,
            mark: self.editor.history_mark(),
            step_mark: self.editor.history.undo.last().map(|s| s.mark),
        }
    }

    /// Undo while Draw Patch has picks clears them and the squares (PAT-01).
    /// Returns whether there were any.
    pub(crate) fn undo_patch_picks(&mut self) -> bool {
        let Some(tool) = self
            .draw
            .as_mut()
            .filter(|t| t.kind == DrawKind::Patch && !t.picks.is_empty())
        else {
            return false;
        };
        tool.picks.clear();
        tool.patch_zones = false;
        self.status = START_HINT.into();
        true
    }

    /// Builds the patch on the picked outline as one undo step (PC-5).
    fn add_patch(
        &mut self,
        candidates: &[PatchPiece],
        picks: &[PieceKey],
        o: &PatchOptions,
    ) -> bool {
        let Some(item) = self.editor.scene.active().map(|i| i.id) else {
            return false;
        };
        let Some(mut outline) = chain(candidates, picks).filter(|c| c.closed) else {
            self.status = "Draw Patch: a picked curve no longer exists".into();
            return false;
        };
        // PAT-04: Parallel runs along the first pick. With three, the
        // triangles meet between the first two picks, Parallel runs along
        // both and Perpendicular along the third, which is the side the
        // grid starts from.
        let mut counts = (o.parallel, o.perpendicular);
        let mut spacing = (o.type2, o.type1);
        if outline.pieces.len() == 3 {
            outline.pieces.rotate_right(1);
            counts = (counts.1, counts.0);
            spacing = (spacing.1, spacing.0);
        }
        let mut sides: Vec<Vec<DVec3>> = Vec::new();
        let mut starts: Vec<u32> = Vec::new();
        let mut finishes: Vec<u32> = Vec::new();
        for (piece, reversed) in &outline.pieces {
            let mut samples = piece.samples.clone();
            let [mut start, mut finish] = piece.ends;
            if *reversed {
                samples.reverse();
                (start, finish) = (finish, start);
            }
            sides.push(samples);
            starts.push(start);
            finishes.push(finish);
        }
        let boundary: Vec<&[DVec3]> = sides.iter().map(|c| c.as_slice()).collect();
        let grid = operandi_core::patch::coons_patch(
            &boundary, counts.0, counts.1, spacing.0, spacing.1, o.make_uvs,
        );
        let mut grid = match grid {
            Ok(g) => g,
            Err(e) => {
                self.status = e;
                return false;
            }
        };
        // PCH-05 / PC-8 choice: face the viewer; Flip reverses.
        let mesh = &mut grid.mesh;
        let toward_viewer = self.camera.basis().0 - mesh.vertices[0];
        let facing = mesh.normal(0).dot(toward_viewer) >= 0.;
        if !o.freeze {
            return self.add_live_patch(item, &sides, &starts, &finishes, facing == o.flip);
        }
        if facing == o.flip {
            for f in &mut mesh.faces {
                f.vertices.reverse();
                if let Some(uv) = &mut f.uv {
                    uv.reverse();
                }
            }
        }
        // PC-5: the corners are the curves' own points.
        let weld: Vec<(u32, u32)> = grid.corners.iter().copied().zip(starts).collect();
        debug_assert_eq!(weld.len(), sides.len());
        self.run_ok(Command::AddGeometry(Box::new(operandi_core::AddGeometry {
            item: Some(item),
            mesh: grid.mesh,
            label: "Draw Patch".into(),
            weld,
            join: Vec::new(),
        })))
    }

    /// PC-7 Freeze off: one live patch polygon on the loop's corners, which
    /// are the curves' own points; each corner's two curve ends are joined
    /// into one point so moving it moves both curves. `reverse` turns the
    /// patch round (facing), keeping the first curve as its first side.
    fn add_live_patch(
        &mut self,
        item: u64,
        chain: &[Vec<DVec3>],
        starts: &[u32],
        finishes: &[u32],
        reverse: bool,
    ) -> bool {
        let n = chain.len();
        let order: Vec<usize> = match (reverse, n) {
            (false, _) => (0..n).collect(),
            (true, 3) => vec![1, 0, 2],
            (true, _) => vec![1, 0, 3, 2],
        };
        let mut mesh = operandi_core::Mesh {
            vertices: order.iter().map(|&k| chain[k][0]).collect(),
            ..Default::default()
        };
        mesh.faces.push(operandi_core::Face {
            vertices: (0..n as u32).collect(),
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        });
        mesh.attributes.representations = vec![operandi_core::PolygonRepresentation::Patch];
        let weld = order
            .iter()
            .enumerate()
            .map(|(new, &k)| (new as u32, starts[k]))
            .collect();
        let join = (0..n)
            .map(|k| (finishes[k], starts[(k + 1) % n]))
            .filter(|(a, b)| a != b)
            .collect();
        self.run_ok(Command::AddGeometry(Box::new(operandi_core::AddGeometry {
            item: Some(item),
            mesh,
            label: "Draw Patch".into(),
            weld,
            join,
        })))
    }

    /// Changing an option rebuilds the last patch in place while nothing
    /// else has been done since: the live preview of PC-7 with Freeze on.
    pub(crate) fn rebuild_patch(&mut self) {
        let Some(tool) = self.draw.clone() else {
            return;
        };
        let Some(last) = tool.last_patch.clone() else {
            return;
        };
        if self.editor.recorded_since(last.mark)
            || self
                .editor
                .history
                .undo
                .last()
                .is_none_or(|s| Some(s.mark) != last.step_mark || s.label != "Draw Patch")
        {
            if let Some(t) = self.draw.as_mut() {
                t.last_patch = None;
            }
            return;
        }
        self.run(Command::Undo);
        self.editor.history.redo.clear();
        let candidates = self.patch_candidates();
        let ok = self.add_patch(&candidates, &last.picks, &tool.patch);
        let rebuilt = ok.then(|| self.last_patch(last.picks));
        if let Some(t) = self.draw.as_mut() {
            t.last_patch = rebuilt;
        }
    }

    #[cfg(test)]
    pub(crate) fn patch_pieces_for_test(&self) -> Vec<(PieceKey, DVec3)> {
        let pieces = self.patch_candidates();
        pieces.iter().map(|p| (p.key, p.handle)).collect()
    }

    #[cfg(test)]
    pub(crate) fn rebuild_patch_for_test(&mut self) {
        self.rebuild_patch();
    }

    /// A square on every piece once the first click came: blue, and the
    /// active handle's colour under the pointer and once picked (PAT-01).
    pub(crate) fn draw_patch_squares(&self, tool: &DrawTool, painter: &egui::Painter, r: Rect) {
        if !tool.patch_zones {
            return;
        }
        let pieces = self.patch_candidates();
        let pointer = painter.ctx().pointer_hover_pos();
        let hovered = pointer.and_then(|p| self.patch_square_at(&pieces, p, r));
        for piece in &pieces {
            let Some((at, _)) = self.camera.project(piece.handle, r) else {
                continue;
            };
            let lit = hovered == Some(piece.key) || tool.picks.contains(&piece.key);
            let color = if lit {
                theme::viewport::handle_active()
            } else {
                theme::viewport::handles()[2]
            };
            let square = Rect::from_center_size(at, Vec2::splat(SQUARE_SIZE));
            painter.rect_filled(square, 0., color);
        }
    }
}
