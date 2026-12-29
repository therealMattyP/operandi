//! The channel graph answers as the plain search over all pieces did.
use super::*;

/// Whether `piece` is on a loop, asked piece by piece (the rule as it was
/// first written).
fn loops_plainly(pieces: &[Piece], piece: &Piece) -> bool {
    let Some(out) = output(piece) else {
        return false;
    };
    let mut seen = HashSet::new();
    let mut stack = inputs(piece);
    while let Some(k) = stack.pop() {
        if k == out {
            return true;
        }
        if !seen.insert(k.clone()) {
            continue;
        }
        for p in pieces {
            if channel_piece(p) && p.flag("enable") && output(p).as_ref() == Some(&k) {
                stack.extend(inputs(p));
            }
        }
    }
    false
}

/// The evaluation order, looking through all pieces for each input.
fn order_plainly(pieces: &[&Piece]) -> Vec<usize> {
    fn visit(i: usize, pieces: &[&Piece], seen: &mut [bool], order: &mut Vec<usize>) {
        if std::mem::replace(&mut seen[i], true) {
            return;
        }
        for input in inputs(pieces[i]) {
            for (j, p) in pieces.iter().enumerate() {
                if output(p).as_ref() == Some(&input) {
                    visit(j, pieces, seen, order);
                }
            }
        }
        order.push(i);
    }
    let (mut seen, mut order) = (vec![false; pieces.len()], vec![]);
    for i in 0..pieces.len() {
        visit(i, pieces, &mut seen, &mut order);
    }
    order
}

fn link(id: u64, driver: u64, driven: u64) -> Piece {
    let mut p = Piece::new(id, "link", driven, vec![driver]);
    p.names.insert("driven".into(), "pos.X".into());
    p.names.insert("driver".into(), "pos.X".into());
    p
}

/// A small repeatable number source.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

#[test]
fn random_rigs_loop_and_order_as_before() {
    const RIGS: u64 = 2_000;
    let mut looped = 0;
    for seed in 0..RIGS {
        let mut n = Numbers(seed);
        let items = 2 + n.below(9);
        let count = 1 + n.below(14);
        let pieces: Vec<Piece> = (1..=count)
            .map(|id| {
                let mut p = link(id, n.below(items), n.below(items));
                if n.below(6) == 0 {
                    p.values.insert("enable".into(), 0.);
                }
                p
            })
            .collect();
        let graph = ChannelGraph::new(&pieces);
        for p in pieces.iter().filter(|p| p.flag("enable")) {
            let plain = loops_plainly(&pieces, p);
            looped += usize::from(plain);
            assert_eq!(graph.loops(p), plain, "rig {seed}, piece {}", p.id);
        }
        let all: Vec<&Piece> = pieces.iter().collect();
        assert_eq!(
            evaluation_order(&Scene::default(), &all),
            order_plainly(&all),
            "rig {seed}"
        );
    }
    assert!(looped > 100, "the rigs have loops: {looped}");
}

#[test]
fn a_piece_between_two_loops_is_on_neither() {
    let pieces = [
        link(1, 1, 2),
        link(2, 2, 1),
        link(3, 2, 3),
        link(4, 3, 4),
        link(5, 4, 5),
        link(6, 5, 4),
    ];
    let graph = ChannelGraph::new(&pieces);
    let on: Vec<u64> = pieces
        .iter()
        .filter(|p| graph.loops(p))
        .map(|p| p.id)
        .collect();
    assert_eq!(on, [1, 2, 5, 6]);
}
