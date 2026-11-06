//! Move algebra on every cube size (design.md, "Testing strategy").
//!
//! The compiled puzzle describes each move twice: as a sticker permutation (for the renderer)
//! and as per-orbit transforms (for states and solvers). These tests check that the two always
//! agree, that every layer move has its axis's order, and that a sequence followed by its
//! inverse is nothing.

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::compile;
use twistforge_core::cube::cube;
use twistforge_core::notation::{self, Move, MoveKind};
use twistforge_core::perm::Permutation;
use twistforge_core::rng::Rng;
use twistforge_core::state::{SolvedLooks, State};

#[test]
fn both_views_of_a_move_agree_on_random_sequences() {
    let mut rng = Rng::new(2026);
    for n in 2..=10 {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        let appearance = Appearance::plain(&puzzle);
        let mut state = State::solved(&puzzle);
        let mut stickers = Permutation::identity(puzzle.stickers.len());
        for _ in 0..200 {
            let m = &puzzle.moves[rng.below(puzzle.moves.len())];
            state.apply_layer(&puzzle, m);
            stickers = stickers.then(&m.stickers);
        }
        let look = state.look(&puzzle, &appearance);
        for (sticker, &position) in stickers.images().iter().enumerate() {
            assert_eq!(
                look.colours[position as usize], appearance.colours[sticker],
                "{n}×{n}×{n}, sticker {sticker}"
            );
        }
    }
}

#[test]
fn every_layer_move_has_the_order_of_its_axis() {
    for n in 2..=10 {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        for m in &puzzle.moves {
            assert_eq!(m.stickers.order(), 4, "{n}×{n}×{n}");
            let mut state = State::solved(&puzzle);
            for _ in 0..4 {
                state.apply_layer(&puzzle, m);
            }
            assert_eq!(
                state,
                State::solved(&puzzle),
                "{n}×{n}×{n}: four turns of a layer"
            );
        }
    }
}

#[test]
fn a_random_sequence_and_its_inverse_cancel() {
    let mut rng = Rng::new(7);
    for n in 2..=10 {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        let appearance = Appearance::plain(&puzzle);
        let solved = SolvedLooks::new(&puzzle, &appearance);
        let faces = ['R', 'L', 'U', 'D', 'F', 'B'];
        let moves: Vec<Move> = (0..60)
            .map(|_| {
                let first = 1 + rng.below(n as usize) as u32;
                let last = first + rng.below((n + 1 - first) as usize) as u32;
                Move {
                    kind: MoveKind::Face,
                    letter: faces[rng.below(6)],
                    first,
                    last,
                    amount: 1 + rng.below(3) as u32,
                }
            })
            .collect();
        // Printing and parsing back gives the same moves.
        let text = notation::format(&puzzle, &moves);
        assert_eq!(notation::parse(&puzzle, &text).unwrap(), moves, "{text}");

        let mut state = State::solved(&puzzle);
        notation::apply(&puzzle, &mut state, &moves);
        assert!(!solved.is_solved(&state, &puzzle, &appearance), "{text}");
        notation::apply(&puzzle, &mut state, &notation::invert(&puzzle, &moves));
        assert_eq!(state, State::solved(&puzzle), "{text}");

        // Simplifying never changes what a sequence does.
        let mut plain = State::solved(&puzzle);
        notation::apply(&puzzle, &mut plain, &moves);
        let mut simple = State::solved(&puzzle);
        notation::apply(&puzzle, &mut simple, &notation::simplify(&puzzle, &moves));
        assert_eq!(plain, simple, "{text}");
    }
}
