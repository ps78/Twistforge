//! Puzzle states: per orbit, which piece is where and how it is turned.
//!
//! This is the representation every solver searches (design.md, "State"). A move is a
//! precomputed transform per orbit ([`crate::compile::OrbitTransform`]); applying it is two array
//! writes per moved piece. "Solved" is decided by what the state *looks like*
//! ([`crate::appearance`]), never by comparing with one hard-coded state.

use std::collections::HashSet;

use crate::appearance::Appearance;
use crate::compile::{CompiledPuzzle, LayerMove, OrbitTransform};

/// A puzzle state.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct State {
    /// One entry per orbit of the compiled puzzle.
    pub orbits: Vec<OrbitState>,
}

/// The state of one orbit.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct OrbitState {
    /// `pieces[i]` is the piece (by its home index in the orbit) at position `i`.
    pub pieces: Vec<u16>,
    /// `orientations[i]` is the orientation of the piece at position `i`: its sticker `j` shows
    /// at the position's sticker `j + orientation` (modulo the sticker count), or, for a
    /// one-sticker piece, it is spun by that many steps.
    pub orientations: Vec<u8>,
}

impl OrbitState {
    /// The solved orbit of `n` pieces.
    pub fn solved(n: usize) -> Self {
        Self {
            pieces: (0..n as u16).collect(),
            orientations: vec![0; n],
        }
    }

    /// Applies a transform in place, walking its cycles, with `k` orientations per piece. This is
    /// the one place a move changes a state: layer moves and the solvers' composite turns both
    /// come through here, so they cannot disagree.
    pub fn apply(&mut self, transform: &OrbitTransform, k: u8) {
        for cycle in &transform.cycles {
            // Each piece moves one step along the cycle; the last wraps round to the first.
            let last = *cycle.last().expect("cycles are not empty") as usize;
            let carried = (self.pieces[last], self.orientations[last]);
            let carried_twist = transform.twists[last];
            for w in (1..cycle.len()).rev() {
                let (from, to) = (cycle[w - 1] as usize, cycle[w] as usize);
                self.pieces[to] = self.pieces[from];
                self.orientations[to] = (self.orientations[from] + transform.twists[from]) % k;
            }
            let first = cycle[0] as usize;
            self.pieces[first] = carried.0;
            self.orientations[first] = (carried.1 + carried_twist) % k;
        }
    }
}

/// What a state looks like: the colour at every sticker position and the spin where it shows.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Look {
    /// The colour shown at each sticker position.
    pub colours: Vec<u16>,
    /// The spin shown at each sticker position: zero where spin does not show.
    pub spins: Vec<u8>,
}

impl State {
    /// The solved state: every piece at home, orientation zero.
    pub fn solved(puzzle: &CompiledPuzzle) -> Self {
        Self {
            orbits: puzzle
                .orbits
                .iter()
                .map(|o| OrbitState {
                    pieces: (0..o.pieces.len() as u16).collect(),
                    orientations: vec![0; o.pieces.len()],
                })
                .collect(),
        }
    }

    /// Applies one step of a layer.
    pub fn apply_layer(&mut self, puzzle: &CompiledPuzzle, layer_move: &LayerMove) {
        for &orbit in &layer_move.touched_orbits {
            let k = puzzle.orbits[orbit].orientations as u8;
            self.orbits[orbit].apply(&layer_move.orbits[orbit], k);
        }
    }

    /// Applies `amount` steps of every layer in `layers` on `axis`.
    pub fn apply_turn(
        &mut self,
        puzzle: &CompiledPuzzle,
        axis: usize,
        layers: std::ops::RangeInclusive<usize>,
        amount: u32,
    ) {
        for layer in layers {
            let m = puzzle.layer_move(axis, layer);
            for _ in 0..amount {
                self.apply_layer(puzzle, m);
            }
        }
    }

    /// What this state looks like under `appearance`.
    pub fn look(&self, puzzle: &CompiledPuzzle, appearance: &Appearance) -> Look {
        let mut colours = vec![0u16; puzzle.stickers.len()];
        let mut spins = vec![0u8; puzzle.stickers.len()];
        for (orbit_id, (orbit, state)) in puzzle.orbits.iter().zip(&self.orbits).enumerate() {
            let spin_shows = appearance.shows_spin(puzzle, orbit_id);
            for (position, (&home, &o)) in state.pieces.iter().zip(&state.orientations).enumerate()
            {
                let at = &puzzle.pieces[orbit.pieces[position]].stickers;
                let from = &puzzle.pieces[orbit.pieces[home as usize]].stickers;
                let len = at.len();
                for (j, &sticker) in from.iter().enumerate() {
                    let shown_at = if len == 1 {
                        at[0]
                    } else {
                        at[(j + o as usize) % len]
                    };
                    colours[shown_at] = appearance.colours[sticker];
                    if spin_shows {
                        spins[shown_at] = o;
                    }
                }
            }
        }
        Look { colours, spins }
    }

    /// Whether this state looks like `other` (indistinguishable pieces may be swapped).
    pub fn looks_like(
        &self,
        other: &Self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
    ) -> bool {
        self.look(puzzle, appearance) == other.look(puzzle, appearance)
    }
}

/// The looks of the solved puzzle in every orientation in space. A state is solved when it looks
/// like one of them.
#[derive(Clone, Debug)]
pub struct SolvedLooks {
    looks: HashSet<Look>,
}

impl SolvedLooks {
    /// Finds every look of the solved puzzle turned as a whole: the closure of turning all layers
    /// of each axis.
    pub fn new(puzzle: &CompiledPuzzle, appearance: &Appearance) -> Self {
        let solved = State::solved(puzzle);
        let mut seen = HashSet::from([solved.clone()]);
        let mut queue = vec![solved];
        while let Some(state) = queue.pop() {
            for (axis_id, axis) in puzzle.axes.iter().enumerate() {
                let mut next = state.clone();
                next.apply_turn(puzzle, axis_id, 0..=axis.layer_count() - 1, 1);
                if seen.insert(next.clone()) {
                    queue.push(next);
                }
            }
        }
        Self {
            looks: seen.iter().map(|s| s.look(puzzle, appearance)).collect(),
        }
    }

    /// Whether `state` is solved.
    pub fn is_solved(
        &self,
        state: &State,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
    ) -> bool {
        self.looks.contains(&state.look(puzzle, appearance))
    }

    /// How many different solved looks there are (24 for a plain cube).
    pub fn len(&self) -> usize {
        self.looks.len()
    }

    /// Never true: the solved puzzle itself is always one look.
    pub fn is_empty(&self) -> bool {
        self.looks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;

    #[test]
    fn four_quarter_turns_are_nothing_and_one_is_not_solved() {
        let p = compile(&cube(3).unwrap()).unwrap();
        let a = Appearance::plain(&p);
        let solved = SolvedLooks::new(&p, &a);
        assert_eq!(solved.len(), 24);
        let mut s = State::solved(&p);
        s.apply_turn(&p, 0, 0..=0, 1);
        assert!(!solved.is_solved(&s, &p, &a));
        s.apply_turn(&p, 0, 0..=0, 3);
        assert_eq!(s, State::solved(&p));
    }

    #[test]
    fn a_rotated_cube_is_still_solved() {
        let p = compile(&cube(4).unwrap()).unwrap();
        let a = Appearance::plain(&p);
        let solved = SolvedLooks::new(&p, &a);
        let mut s = State::solved(&p);
        s.apply_turn(&p, 1, 0..=3, 1);
        assert!(solved.is_solved(&s, &p, &a));
        assert_ne!(s, State::solved(&p));
    }

    #[test]
    fn the_look_follows_the_sticker_permutation() {
        // Applying a move to a state and reading its look must agree with permuting the solved
        // colours by the move's sticker permutation: the two views of a move are one move.
        let p = compile(&cube(5).unwrap()).unwrap();
        let a = Appearance::plain(&p);
        for m in &p.moves {
            let mut s = State::solved(&p);
            s.apply_layer(&p, m);
            let look = s.look(&p, &a);
            for (sticker, &target) in m.stickers.images().iter().enumerate() {
                assert_eq!(look.colours[target as usize], a.colours[sticker]);
            }
        }
    }
}
