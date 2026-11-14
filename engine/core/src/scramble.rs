//! Random-move scrambles.
//!
//! Until the solvers of M3 make random-state scrambles possible, every puzzle is scrambled the way
//! WCA scrambles big cubes: a sequence of random moves. Nothing here knows the family. The rules
//! are stated on axes and layers only:
//!
//! - no two moves in a row turn the same axis, since moves on one axis commute and would merge or
//!   cancel (this also rules out `R L R`);
//! - a move turns a block of up to half the layers from one end of its axis (`R`, `Rw`, `3Lw`),
//!   like WCA's outer-block scrambles, so no move is a whole-puzzle rotation; a tetrahedron's
//!   vertices turn blocks from the tip instead, and never the base ([`ScrambleBlocks`]);
//! - every amount is equally likely.
//!
//! The length is the definition's [`scramble_length`](crate::compile::CompiledPuzzle::scramble_length),
//! and the randomness is seeded by the caller, since the engine has no entropy of its own.

use crate::compile::CompiledPuzzle;
use crate::definition::ScrambleBlocks;
use crate::notation::{Move, Turn, name_turn};
use crate::rng::Rng;

/// A random-move scramble of `length` moves, the same for the same seed.
pub fn scramble(puzzle: &CompiledPuzzle, seed: u64, length: u32) -> Vec<Move> {
    let mut rng = Rng::new(seed);
    let mut moves = Vec::with_capacity(length as usize);
    let mut previous: Option<usize> = None;
    let axes = puzzle.axes.len();
    while moves.len() < length as usize && axes > 0 {
        let axis = match previous {
            // Any axis but the last one: draw from the others and step over it.
            Some(last) if axes > 1 => {
                let pick = rng.below(axes - 1);
                if pick >= last { pick + 1 } else { pick }
            }
            _ => rng.below(axes),
        };
        let info = &puzzle.axes[axis];
        let n = info.layer_count();
        let layers = match puzzle.scramble_blocks {
            ScrambleBlocks::EitherEnd => {
                let depth = 1 + rng.below((n / 2).max(1));
                if rng.coin() {
                    0..=depth - 1
                } else {
                    n - depth..=n - 1
                }
            }
            ScrambleBlocks::FromTip => 0..=rng.below((n - 1).max(1)),
            ScrambleBlocks::EveryLayer => {
                let layer = rng.below(n);
                layer..=layer
            }
            ScrambleBlocks::FaceLetters => {
                let ends: Vec<usize> = puzzle
                    .notation
                    .faces
                    .iter()
                    .filter(|t| t.axis == axis)
                    .map(|t| if t.from_tip { 0 } else { n - 1 })
                    .collect();
                let layer = if ends.is_empty() {
                    0
                } else {
                    ends[rng.below(ends.len())]
                };
                layer..=layer
            }
        };
        let amount = 1 + rng.below(info.order as usize - 1) as u32;
        let turn = Turn {
            axis,
            layers,
            amount,
        };
        if let Some(named) = name_turn(puzzle, &turn) {
            moves.push(named);
            previous = Some(axis);
        }
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::Appearance;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::notation::{apply, format, parse};
    use crate::state::{SolvedLooks, State};

    #[test]
    fn scrambles_are_reproducible_and_never_turn_one_axis_twice_in_a_row() {
        for n in [2, 3, 4, 7, 10] {
            let p = compile(&cube(n).unwrap()).unwrap();
            let a = scramble(&p, 42, p.scramble_length);
            assert_eq!(a, scramble(&p, 42, p.scramble_length));
            assert_ne!(a, scramble(&p, 43, p.scramble_length));
            assert_eq!(a.len(), p.scramble_length as usize);
            for pair in a.windows(2) {
                assert_ne!(pair[0].axis(&p), pair[1].axis(&p));
            }
            for m in &a {
                let turn = m.turn(&p);
                let n = p.axes[turn.axis].layer_count();
                let width = turn.layers.end() - turn.layers.start() + 1;
                assert!(width <= (n / 2).max(1), "{n}: block of {width}");
                assert!(*turn.layers.start() == 0 || *turn.layers.end() == n - 1);
            }
            // The printed scramble reads back as itself.
            let text = format(&p, &a);
            assert_eq!(parse(&p, &text).unwrap(), a, "{text}");
        }
    }

    #[test]
    fn a_scramble_leaves_the_cube_unsolved() {
        let p = compile(&cube(3).unwrap()).unwrap();
        let look = Appearance::plain(&p);
        let solved = SolvedLooks::new(&p, &look);
        for seed in 0..20 {
            let mut state = State::solved(&p);
            apply(&p, &mut state, &scramble(&p, seed, p.scramble_length));
            assert!(!solved.is_solved(&state, &p, &look), "seed {seed}");
        }
    }

    #[test]
    fn cube_scrambles_have_wca_lengths() {
        let lengths: Vec<u32> = (2..=10)
            .map(|n| compile(&cube(n).unwrap()).unwrap().scramble_length)
            .collect();
        assert_eq!(lengths, [15, 25, 40, 60, 80, 100, 120, 140, 160]);
    }
}
