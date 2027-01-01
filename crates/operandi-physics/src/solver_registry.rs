//! The kinds of solver on the common interface (`solver_world.rs`), by
//! name: what makes a world of each, and where it steps among them.
//!
//! A new kind adds one line to [`KINDS`] and nothing else outside its own
//! files.

use crate::error::{PhysicsError, Result};
use crate::setup::SimSetup;
use crate::shape_cache::ShapeCache;
use crate::solver_world::{SolverWorld, WorldDesc};

/// Makes a world of a kind from its entry in the setup. It gets the whole
/// setup (its forces, colliders, clock) and the setup's collision shapes.
pub type MakeWorld = fn(&WorldDesc, &SimSetup, &mut ShapeCache) -> Result<Box<dyn SolverWorld>>;

/// When a kind steps among the registered kinds: lower first, kinds of one
/// stage in [`KINDS`] order, worlds of one kind in id order. All of them
/// step after the built-in worlds.
// Until the first kind outside tests registers, nothing names a stage.
#[cfg_attr(not(any(test, feature = "test-worlds")), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Most kinds.
    Main,
    /// After every other registered kind: for one that reads what the
    /// others give (water surfaces, say).
    Last,
}

/// One kind of solver.
pub struct Kind {
    /// The name the setup lists its worlds by. Never changes once a file
    /// can hold it.
    pub name: &'static str,
    pub stage: Stage,
    pub make: MakeWorld,
}

/// Every registered kind. One line per kind.
pub static KINDS: &[Kind] = &[
    Kind {
        name: crate::shallow_solver::KIND,
        stage: Stage::Main,
        make: crate::shallow_solver::make,
    },
    #[cfg(test)]
    Kind {
        name: crate::water_float_tests::SURFACE_KIND,
        stage: Stage::Main,
        make: crate::water_float_tests::make_surface,
    },
    // Last: it reads the water surfaces the others leave.
    Kind {
        name: crate::water_float::FLOAT_KIND,
        stage: Stage::Last,
        make: crate::water_float_world::make,
    },
    #[cfg(any(test, feature = "test-worlds"))]
    Kind {
        name: crate::test_worlds::TEST_KIND,
        stage: Stage::Main,
        make: crate::test_worlds::make,
    },
    #[cfg(any(test, feature = "test-worlds"))]
    Kind {
        name: crate::test_worlds::READER_KIND,
        stage: Stage::Last,
        make: crate::test_worlds::make_reader,
    },
    #[cfg(any(test, feature = "test-worlds"))]
    Kind {
        name: crate::test_worlds::KIT_KIND,
        stage: Stage::Main,
        make: crate::test_worlds::make_kit_rain,
    },
    #[cfg(any(test, feature = "test-worlds"))]
    Kind {
        name: crate::test_worlds::ITEM_KIND,
        stage: Stage::Main,
        make: crate::test_worlds::make_drip,
    },
];

/// The kind named `name`.
pub fn kind(name: &str) -> Option<&'static Kind> {
    #[cfg(test)]
    if hidden::is(name) {
        return None;
    }
    KINDS.iter().find(|k| k.name == name)
}

/// The place of `desc` in the order worlds step in. Kit worlds step
/// after every other: they read the frame and push nothing back.
fn order(desc: &WorldDesc) -> (bool, Stage, usize, u64) {
    let place = KINDS.iter().position(|k| k.name == desc.kind);
    let stage = place.map_or(Stage::Last, |i| KINDS[i].stage);
    (desc.is_kit(), stage, place.unwrap_or(usize::MAX), desc.id)
}

/// A world made for a setup, with what the stepper needs to know of it.
pub(crate) struct Made {
    pub world: Box<dyn SolverWorld>,
    /// `SimSetup::world_key`.
    pub key: u64,
    /// One-way (`WorldDesc::kit`): its pushes and body hook are left out.
    pub kit: bool,
}

/// The setup's worlds in the order they step.
pub(crate) fn in_order(worlds: &[WorldDesc]) -> Vec<&WorldDesc> {
    let mut sorted: Vec<&WorldDesc> = worlds.iter().collect();
    sorted.sort_by_key(|d| order(d));
    sorted
}

/// Makes every world of `setup`, in the order they step.
pub(crate) fn make_all(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Vec<Made>> {
    in_order(&setup.worlds)
        .into_iter()
        .filter_map(|desc| match kind(&desc.kind) {
            Some(kind) => Some((kind.make)(desc, setup, shapes).map(|world| Made {
                world,
                key: setup.world_key(desc),
                kit: desc.is_kit(),
            })),
            // A kit that is missing: its frames stay as they are cached.
            None if desc.is_kit() => None,
            None => Some(Err(unknown(desc))),
        })
        .collect()
}

/// Checks that every world is of a known kind, or a kit's, and named
/// once.
pub(crate) fn validate(worlds: &[WorldDesc]) -> Result<()> {
    for desc in worlds {
        if kind(&desc.kind).is_none() && !desc.is_kit() {
            return Err(unknown(desc));
        }
    }
    let mut names: Vec<(&str, u64)> = worlds.iter().map(|w| (w.kind.as_str(), w.id)).collect();
    names.sort_unstable();
    if let Some(pair) = names.windows(2).find(|w| w[0] == w[1]) {
        return Err(PhysicsError::InvalidSetup(format!(
            "the {} world {} appears twice",
            pair[0].0, pair[0].1
        )));
    }
    Ok(())
}

fn unknown(desc: &WorldDesc) -> PhysicsError {
    PhysicsError::InvalidSetup(format!(
        "world {} is of a kind this build doesn't have: {}",
        desc.id, desc.kind
    ))
}

/// Kinds a test hides on its own thread, to stand for a kit that is
/// missing.
#[cfg(test)]
pub(crate) mod hidden {
    use std::cell::RefCell;

    thread_local! {
        static HIDDEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn set(kinds: &[&str]) {
        HIDDEN.with(|h| *h.borrow_mut() = kinds.iter().map(|k| k.to_string()).collect());
    }

    pub(super) fn is(name: &str) -> bool {
        HIDDEN.with(|h| h.borrow().iter().any(|k| k == name))
    }
}
