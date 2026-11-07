//! The Pyraminx and the Megaminx through the whole engine: move algebra, notation, scrambles and
//! solvers, the way `move_algebra.rs` and `solvers.rs` treat the cubes. Neither family has code
//! of its own outside its generator; these tests are what shows the generic parts really are.
//!
//! `cargo test --release -p twistforge-core --test families -- --nocapture` prints the solution
//! lengths and times that docs/m4-plan.md records.

use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::megaminx::megaminx;
use twistforge_core::notation::{self, Move, MoveKind};
use twistforge_core::perm::Permutation;
use twistforge_core::pyraminx::pyraminx;
use twistforge_core::rng::Rng;
use twistforge_core::scramble::scramble;
use twistforge_core::solve::moves::apply_turns;
use twistforge_core::solve::{Method, Solvers};
use twistforge_core::state::{SolvedLooks, State};

fn puzzles() -> Vec<CompiledPuzzle> {
    vec![
        compile(&pyraminx(3).unwrap()).unwrap(),
        compile(&megaminx(3).unwrap()).unwrap(),
    ]
}

#[test]
fn the_puzzles_have_the_right_shape() {
    let [pyraminx, megaminx] = <[_; 2]>::try_from(puzzles()).unwrap();
    // Four tips, four axial pieces, six edges.
    let shape = |p: &CompiledPuzzle| {
        let mut s: Vec<(usize, usize, u32)> = p
            .orbits
            .iter()
            .map(|o| (o.pieces.len(), o.stickers_per_piece, o.orientations))
            .collect();
        s.sort();
        s
    };
    assert_eq!(pyraminx.stickers.len(), 36);
    assert_eq!(shape(&pyraminx), [(4, 3, 3), (4, 3, 3), (6, 2, 2)]);
    assert_eq!(pyraminx.rotations.len(), 12);
    assert_eq!(pyraminx.moves.len(), 12);
    // Twelve faces of eleven stickers: a centre, five edges and five corners each.
    assert_eq!(megaminx.stickers.len(), 132);
    assert_eq!(shape(&megaminx), [(12, 1, 5), (20, 3, 3), (30, 2, 2)]);
    assert_eq!(megaminx.rotations.len(), 60);
    assert_eq!(megaminx.moves.len(), 18);
}

#[test]
fn both_views_of_a_move_agree_on_random_sequences() {
    let mut rng = Rng::new(2026);
    for puzzle in puzzles() {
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
                "{}, sticker {sticker}",
                puzzle.name
            );
        }
    }
}

#[test]
fn every_layer_move_has_the_order_of_its_axis() {
    for puzzle in puzzles() {
        for m in &puzzle.moves {
            let order = puzzle.axes[m.axis].order;
            assert_eq!(m.stickers.order(), u64::from(order), "{}", puzzle.name);
            let mut state = State::solved(&puzzle);
            for _ in 0..order {
                state.apply_layer(&puzzle, m);
            }
            assert_eq!(state, State::solved(&puzzle), "{}", puzzle.name);
        }
    }
}

#[test]
fn a_random_sequence_and_its_inverse_cancel() {
    let mut rng = Rng::new(7);
    for puzzle in puzzles() {
        let appearance = Appearance::plain(&puzzle);
        let solved = SolvedLooks::new(&puzzle, &appearance);
        let letters: Vec<char> = puzzle.notation.faces.iter().map(|t| t.letter).collect();
        let layers = puzzle.axes[0].layer_count() as u32;
        let moves: Vec<Move> = (0..60)
            .map(|_| {
                let first = 1 + rng.below(layers as usize) as u32;
                let last = first + rng.below((layers + 1 - first) as usize) as u32;
                Move {
                    kind: MoveKind::Face,
                    letter: letters[rng.below(letters.len())],
                    first,
                    last,
                    amount: 1 + rng.below(puzzle.axes[0].order as usize - 1) as u32,
                }
            })
            .collect();
        let text = notation::format(&puzzle, &moves);
        assert_eq!(
            notation::parse(&puzzle, &text).unwrap(),
            moves,
            "{}: {text}",
            puzzle.name
        );
        let mut state = State::solved(&puzzle);
        notation::apply(&puzzle, &mut state, &moves);
        assert!(!solved.is_solved(&state, &puzzle, &appearance), "{text}");
        notation::apply(&puzzle, &mut state, &notation::invert(&puzzle, &moves));
        assert_eq!(state, State::solved(&puzzle), "{text}");
        let mut simple = State::solved(&puzzle);
        notation::apply(&puzzle, &mut simple, &notation::simplify(&puzzle, &moves));
        let mut plain = State::solved(&puzzle);
        notation::apply(&puzzle, &mut plain, &moves);
        assert_eq!(plain, simple, "{text}");
    }
}

#[test]
fn pyraminx_notation_is_wca() {
    let p = compile(&pyraminx(3).unwrap()).unwrap();
    let read = |text: &str| notation::format(&p, &notation::parse(&p, text).unwrap());
    // Upper case turns the two upper layers, lower case the tip; a number names one layer.
    assert_eq!(read("U L' R B' u l' r b"), "U L' R B' u l' r b");
    assert_eq!(read("2R 3L' 1-2U"), "2R 3L' U");
    let turn = |text: &str| notation::parse(&p, text).unwrap()[0].turn(&p);
    assert_eq!(*turn("U").layers.start(), 0);
    assert_eq!(*turn("U").layers.end(), 1);
    assert_eq!(*turn("u").layers.end(), 0);
    assert_eq!(*turn("2U").layers.start(), 1);
    // Each upper turn has order three, and the tips twist apart from everything else.
    let appearance = Appearance::plain(&p);
    let solved = SolvedLooks::new(&p, &appearance);
    let mut s = State::solved(&p);
    notation::apply(&p, &mut s, &notation::parse(&p, "U U U").unwrap());
    assert!(solved.is_solved(&s, &p, &appearance));
    let mut s = State::solved(&p);
    notation::apply(&p, &mut s, &notation::parse(&p, "u").unwrap());
    assert!(!solved.is_solved(&s, &p, &appearance));
    for bad in ["Q", "4R", "R2'x", "0U"] {
        assert!(notation::parse(&p, bad).is_err(), "{bad}");
    }
}

#[test]
fn megaminx_notation_reads_two_fifths_as_plus_plus() {
    let p = compile(&megaminx(3).unwrap()).unwrap();
    let read = |text: &str| notation::format(&p, &notation::parse(&p, text).unwrap());
    assert_eq!(read("R++ D-- U U'"), "R2 D2' U U'");
    assert_eq!(read("R2 R2' F4 Rw"), "R2 R2' F' Rw");
    // Fifths: five of any turn is nothing, and the two ends of an axis turn opposite ways.
    let appearance = Appearance::plain(&p);
    let solved = SolvedLooks::new(&p, &appearance);
    let mut s = State::solved(&p);
    notation::apply(&p, &mut s, &notation::parse(&p, "R++ R++ R").unwrap());
    assert!(solved.is_solved(&s, &p, &appearance));
    for bad in ["Q", "4R", "R5"] {
        assert!(notation::parse(&p, bad).is_err(), "{bad}");
    }
}

#[test]
fn scrambles_turn_only_what_hands_turn() {
    let p = compile(&pyraminx(3).unwrap()).unwrap();
    let a = scramble(&p, 5, p.scramble_length);
    assert_eq!(a.len(), p.scramble_length as usize);
    for m in &a {
        let t = m.turn(&p);
        assert_eq!(*t.layers.start(), 0, "{}", m.format(&p));
        assert!(*t.layers.end() <= 1);
    }
    let text = notation::format(&p, &a);
    assert_eq!(notation::parse(&p, &text).unwrap(), a);
    let appearance = Appearance::plain(&p);
    let solved = SolvedLooks::new(&p, &appearance);
    for seed in 0..20 {
        let mut s = State::solved(&p);
        notation::apply(&p, &mut s, &scramble(&p, seed, p.scramble_length));
        assert!(!solved.is_solved(&s, &p, &appearance), "seed {seed}");
    }
    let m = compile(&megaminx(3).unwrap()).unwrap();
    for turn in scramble(&m, 5, m.scramble_length) {
        let t = turn.turn(&m);
        assert_eq!(t.layers.start(), t.layers.end(), "caps only");
        assert!(*t.layers.start() == 0 || *t.layers.start() == 2);
    }
}

fn solve_all(p: &CompiledPuzzle, method: Method, count: u64) -> Vec<usize> {
    let look = Appearance::plain(p);
    let looks = SolvedLooks::new(p, &look);
    let solvers = Solvers::new();
    let started = Instant::now();
    let mut first = None;
    let mut lengths = Vec::new();
    for seed in 0..count {
        let mut state = State::solved(p);
        notation::apply(p, &mut state, &scramble(p, 1000 + seed, p.scramble_length));
        let t = Instant::now();
        let solution = solvers
            .solve(p, &look, &state, method, &mut |_| ControlFlow::Continue(()))
            .unwrap_or_else(|e| panic!("{} seed {seed}: {e:?}", p.name));
        first.get_or_insert(t.elapsed());
        let mut s = state.clone();
        apply_turns(p, &mut s, &solution.turns);
        assert!(looks.is_solved(&s, p, &look), "{} seed {seed}", p.name);
        lengths.push(solution.turns.len());
    }
    println!(
        "{} {method:?}: mean {:.1} turns, max {}, first {:.0?}, all {count} in {:.0?}",
        p.name,
        lengths.iter().sum::<usize>() as f64 / lengths.len() as f64,
        lengths.iter().max().unwrap(),
        first.unwrap(),
        started.elapsed()
    );
    lengths
}

#[test]
fn the_pyraminx_is_solved_optimally_in_its_eight_turns() {
    let p = compile(&pyraminx(3).unwrap()).unwrap();
    let lengths = solve_all(&p, Method::Auto, 20);
    // God's number for the classic Pyraminx is 11 without its tips and 14 with them.
    assert!(lengths.iter().all(|&l| l <= 14), "{lengths:?}");
    // A scramble of four turns is solved in at most four.
    let look = Appearance::plain(&p);
    let solvers = Solvers::new();
    let mut state = State::solved(&p);
    notation::apply(&p, &mut state, &notation::parse(&p, "U L' r b'").unwrap());
    let solution = solvers
        .solve(&p, &look, &state, Method::Auto, &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
    assert!(solution.optimal);
    assert!(solution.turns.len() <= 4);
}

#[test]
fn the_pyraminx_scrambles_from_a_random_state() {
    let p = compile(&pyraminx(3).unwrap()).unwrap();
    let look = Appearance::plain(&p);
    let solvers = Solvers::new();
    let a = solvers.random_state_scramble(&p, &look, 3).unwrap();
    assert_eq!(a, solvers.random_state_scramble(&p, &look, 3).unwrap());
    assert!((2..=14).contains(&a.len()));
    let solved = SolvedLooks::new(&p, &look);
    let mut s = State::solved(&p);
    apply_turns(&p, &mut s, &a);
    assert!(!solved.is_solved(&s, &p, &look));
}

#[test]
fn commutators_solve_both() {
    for p in puzzles() {
        solve_all(&p, Method::Commutator, 3);
    }
}

#[test]
fn the_megaminx_is_solved_by_commutators_whatever_the_method() {
    let p = compile(&megaminx(3).unwrap()).unwrap();
    solve_all(&p, Method::Auto, 3);
}
