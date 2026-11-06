//! What every solver shares: turns with their effect precomputed, and the puzzle's frame in space.
//!
//! A solver searches over *turns* (an axis, a block of layers, an amount), not over the compiled
//! layer moves one step at a time, so each turn's effect on every orbit is composed once here and
//! applied in one pass.
//!
//! The *frame* is how solvers cope with the puzzle being turned as a whole. Each solver wants
//! some pieces at home (the reference corner, or a 3×3×3's centres) before it starts. A whole-
//! puzzle rotation `r` puts them there; the solver then solves `s·r` with moves `M`, and the
//! answer for `s` itself is `r M r⁻¹`: every move of `M` renamed through the rotation. That leaves
//! the puzzle solved but turned as a whole, which looks solved, so no rotation ever appears in a
//! solution.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use crate::compile::{CompiledPuzzle, OrbitTransform};
use crate::notation::Turn;
use crate::state::{OrbitState, State};

/// A turn and what it does to each orbit.
#[derive(Clone, Debug)]
pub struct TurnMove {
    /// The turn.
    pub turn: Turn,
    /// One transform per orbit of the puzzle, the identity where the turn leaves it alone.
    pub orbits: Vec<OrbitTransform>,
    /// The orbits it changes.
    pub touched: Vec<usize>,
}

impl TurnMove {
    /// Composes the effect of `turn` by applying it to the solved state and reading off where
    /// each piece went: from solved, the piece at home `h` ends where `targets[h]` says.
    pub fn new(puzzle: &CompiledPuzzle, turn: Turn) -> Self {
        let mut state = State::solved(puzzle);
        state.apply_turn(puzzle, turn.axis, turn.layers.clone(), turn.amount);
        let orbits: Vec<OrbitTransform> = state
            .orbits
            .iter()
            .map(|o| {
                let n = o.pieces.len();
                let mut targets = vec![0u32; n];
                let mut twists = vec![0u8; n];
                for (position, (&piece, &ori)) in o.pieces.iter().zip(&o.orientations).enumerate() {
                    targets[piece as usize] = position as u32;
                    twists[piece as usize] = ori;
                }
                OrbitTransform::new(targets, twists)
            })
            .collect();
        let touched = (0..orbits.len())
            .filter(|&o| !orbits[o].is_identity())
            .collect();
        Self {
            turn,
            orbits,
            touched,
        }
    }

    /// Applies the turn to a state.
    pub fn apply(&self, puzzle: &CompiledPuzzle, state: &mut State) {
        for &o in &self.touched {
            state.orbits[o].apply(&self.orbits[o], puzzle.orbits[o].orientations as u8);
        }
    }

    /// Applies the turn to one orbit's state only.
    pub fn apply_orbit(&self, puzzle: &CompiledPuzzle, orbit: usize, state: &mut OrbitState) {
        state.apply(&self.orbits[orbit], puzzle.orbits[orbit].orientations as u8);
    }
}

/// A turn of a single layer: what the generic solvers search with.
pub fn single(axis: usize, layer: usize, amount: u32) -> Turn {
    Turn {
        axis,
        layers: layer..=layer,
        amount,
    }
}

/// A turn of a block of layers.
pub fn block(axis: usize, layers: RangeInclusive<usize>, amount: u32) -> Turn {
    Turn {
        axis,
        layers,
        amount,
    }
}

/// The inverse of a turn.
pub fn inverse(puzzle: &CompiledPuzzle, turn: &Turn) -> Turn {
    let order = puzzle.axes[turn.axis].order;
    Turn {
        axis: turn.axis,
        layers: turn.layers.clone(),
        amount: (order - turn.amount % order) % order,
    }
}

/// Applies turns to a state.
pub fn apply_turns(puzzle: &CompiledPuzzle, state: &mut State, turns: &[Turn]) {
    for t in turns {
        state.apply_turn(puzzle, t.axis, t.layers.clone(), t.amount);
    }
}

/// One whole-puzzle rotation: the turns that make it and what it does to the state.
#[derive(Clone, Debug)]
pub struct Rotation {
    /// Whole-axis turns, in order.
    pub turns: Vec<Turn>,
    /// Single-layer turn → the same turn seen through this rotation (`r t r⁻¹`).
    renames: HashMap<(usize, usize, u32), (usize, usize, u32)>,
}

impl Rotation {
    /// The turn that does, after this rotation, what `turn` does before it (see the module
    /// documentation): `r t r⁻¹`, applied as one turn.
    pub fn rename(&self, turn: &Turn) -> Turn {
        if self.turns.is_empty() {
            return turn.clone();
        }
        let mut layers = Vec::new();
        let mut renamed = (0, 0);
        for layer in turn.layers.clone() {
            let (axis, l, amount) = self.renames[&(turn.axis, layer, turn.amount)];
            layers.push(l);
            renamed = (axis, amount);
        }
        let (low, high) = (*layers.iter().min().unwrap(), *layers.iter().max().unwrap());
        debug_assert_eq!(high - low + 1, layers.len(), "a block stays a block");
        Turn {
            axis: renamed.0,
            layers: low..=high,
            amount: renamed.1,
        }
    }
}

/// Every whole-puzzle rotation (24 for a cube), the identity first, each as the shortest
/// sequence of whole-axis quarter turns, with its renaming of single-layer turns.
pub fn rotations(puzzle: &CompiledPuzzle) -> Vec<Rotation> {
    // Sticker permutations: images[s] is where the sticker at s goes.
    let stickers = puzzle.stickers.len();
    let then = |a: &[u32], b: &[u32]| -> Vec<u32> { a.iter().map(|&x| b[x as usize]).collect() };
    let turn_perm = |t: &Turn| -> Vec<u32> {
        let mut p: Vec<u32> = (0..stickers as u32).collect();
        for layer in t.layers.clone() {
            let m = puzzle.layer_move(t.axis, layer);
            for _ in 0..t.amount {
                p = then(&p, m.stickers.images());
            }
        }
        p
    };
    // Every single-layer turn by its sticker permutation, to recognise renamed turns.
    let mut by_perm: HashMap<Vec<u32>, (usize, usize, u32)> = HashMap::new();
    for (axis, info) in puzzle.axes.iter().enumerate() {
        for layer in 0..info.layer_count() {
            for amount in 1..info.order {
                by_perm.insert(
                    turn_perm(&single(axis, layer, amount)),
                    (axis, layer, amount),
                );
            }
        }
    }
    let whole: Vec<(Turn, Vec<u32>)> = puzzle
        .axes
        .iter()
        .enumerate()
        .map(|(axis, info)| {
            let t = block(axis, 0..=info.layer_count() - 1, 1);
            let p = turn_perm(&t);
            (t, p)
        })
        .collect();
    let identity: Vec<u32> = (0..stickers as u32).collect();
    let mut seen: HashMap<Vec<u32>, usize> = HashMap::from([(identity.clone(), 0)]);
    let mut found: Vec<(Vec<Turn>, Vec<u32>)> = vec![(Vec::new(), identity)];
    let mut next = 0;
    while next < found.len() {
        let (turns, perm) = found[next].clone();
        next += 1;
        for (t, p) in &whole {
            let q = then(&perm, p);
            if !seen.contains_key(&q) {
                seen.insert(q.clone(), found.len());
                let mut longer = turns.clone();
                longer.push(t.clone());
                found.push((longer, q));
            }
        }
    }
    found
        .into_iter()
        .map(|(turns, r)| {
            let mut r_inverse = vec![0u32; stickers];
            for (s, &t) in r.iter().enumerate() {
                r_inverse[t as usize] = s as u32;
            }
            let mut renames = HashMap::new();
            if !turns.is_empty() {
                for (perm, &key) in &by_perm {
                    // r, then t, then r⁻¹, as sticker images.
                    let conjugate: Vec<u32> = r
                        .iter()
                        .map(|&x| r_inverse[perm[x as usize] as usize])
                        .collect();
                    let image = by_perm[&conjugate];
                    renames.insert(key, image);
                }
            }
            Rotation { turns, renames }
        })
        .collect()
}

/// The first rotation after which `wanted` holds of the state, with the state it gives.
pub fn find_frame(
    puzzle: &CompiledPuzzle,
    rotations: &[Rotation],
    state: &State,
    wanted: impl Fn(&State) -> bool,
) -> Option<(usize, State)> {
    rotations.iter().enumerate().find_map(|(i, r)| {
        let mut s = state.clone();
        apply_turns(puzzle, &mut s, &r.turns);
        wanted(&s).then_some((i, s))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;

    #[test]
    fn a_turn_move_does_what_its_layers_do() {
        let p = compile(&cube(4).unwrap()).unwrap();
        for turn in [single(0, 0, 1), block(1, 0..=1, 2), single(2, 2, 3)] {
            let mut a = State::solved(&p);
            a.apply_turn(&p, turn.axis, turn.layers.clone(), turn.amount);
            let mut b = State::solved(&p);
            b.apply_turn(&p, 0, 3..=3, 1);
            let mut c = b.clone();
            b.apply_turn(&p, turn.axis, turn.layers.clone(), turn.amount);
            TurnMove::new(&p, turn).apply(&p, &mut c);
            assert_eq!(b, c);
            assert_ne!(a, State::solved(&p));
        }
    }

    #[test]
    fn renaming_through_a_rotation_commutes_with_it() {
        // r t r⁻¹ applied to s, then r, equals s then r then t.
        for n in [2, 3, 4] {
            let p = compile(&cube(n).unwrap()).unwrap();
            let rs = rotations(&p);
            assert_eq!(rs.len(), 24);
            for r in &rs {
                for t in [
                    single(0, 0, 1),
                    block(1, 0..=n as usize - 2, 3),
                    single(2, 1, 2),
                ] {
                    let renamed = r.rename(&t);
                    let mut a = State::solved(&p);
                    apply_turns(&p, &mut a, &[renamed]);
                    apply_turns(&p, &mut a, &r.turns);
                    let mut b = State::solved(&p);
                    apply_turns(&p, &mut b, &r.turns);
                    apply_turns(&p, &mut b, &[t]);
                    assert_eq!(a, b);
                }
            }
        }
    }
}
