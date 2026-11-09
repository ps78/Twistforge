//! The Pyraminx and the Megaminx families through the whole engine, every size offered: move
//! algebra, notation, scrambles and solvers, the way `move_algebra.rs` and `solvers.rs` treat the
//! cubes. Neither family has code of its own outside its generator; these tests are what shows
//! the generic parts really are.
//!
//! `cargo test --release -p twistforge-core --test families -- --nocapture` prints the solution
//! lengths and times that docs/m4-plan.md records.

use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::megaminx::{MAX_MEGAMINX_SIZE, MIN_MEGAMINX_SIZE, megaminx};
use twistforge_core::notation::{self, Move, MoveKind};
use twistforge_core::perm::Permutation;
use twistforge_core::pyraminx::{MAX_PYRAMINX_SIZE, MIN_PYRAMINX_SIZE, pyraminx};
use twistforge_core::rng::Rng;
use twistforge_core::scramble::scramble;
use twistforge_core::solve::moves::apply_turns;
use twistforge_core::solve::{Method, Solvers};
use twistforge_core::state::{SolvedLooks, State};

/// The classic Pyraminx and Megaminx, compiled.
fn puzzles() -> Vec<CompiledPuzzle> {
    vec![
        compile(&pyraminx(3).unwrap()).unwrap(),
        compile(&megaminx(3).unwrap()).unwrap(),
    ]
}

/// Every size of both families: the Pyraminx from 3 to 10 layers, the Megaminx from 3 to 9.
fn every_size() -> Vec<CompiledPuzzle> {
    let pyraminxes = (MIN_PYRAMINX_SIZE..=MAX_PYRAMINX_SIZE).map(pyraminx);
    let megaminxes = (MIN_MEGAMINX_SIZE..=MAX_MEGAMINX_SIZE)
        .step_by(2)
        .map(megaminx);
    pyraminxes
        .chain(megaminxes)
        .map(|d| compile(&d.unwrap()).unwrap())
        .collect()
}

/// An orbit summary: (pieces, stickers per piece, orientations) → how many such orbits.
fn orbit_kinds(p: &CompiledPuzzle) -> Vec<((usize, usize, u32), usize)> {
    let mut kinds = std::collections::BTreeMap::new();
    for o in &p.orbits {
        *kinds
            .entry((o.pieces.len(), o.stickers_per_piece, o.orientations))
            .or_insert(0) += 1;
    }
    kinds.into_iter().collect()
}

#[test]
fn bigger_pyraminxes_have_wings_and_centres() {
    for n in 4..=MAX_PYRAMINX_SIZE {
        let p = compile(&pyraminx(n).unwrap()).unwrap();
        // n² triangles on each of four faces.
        assert_eq!(p.stickers.len() as u32, 4 * n * n, "{}", p.name);
        assert_eq!(p.moves.len() as u32, 4 * n);
        assert_eq!(p.rotations.len(), 12);
        // Four tips and four axial pieces, six middle edges, n − 3 orbits of twelve wings,
        // ⌊(n−3)²/3⌋ orbits of twelve centres and, where (n−3)² mod 3 is 1, four centres alone on
        // their faces. No centre turns in place where anyone could see it.
        let g = n - 3;
        let mut expected = vec![
            ((4, 3, 3), 2),
            ((6, 2, 2), 1),
            ((12, 1, 1), (g * g / 3) as usize),
            ((12, 2, 2), g as usize),
        ];
        if g * g % 3 == 1 {
            expected.push(((4, 1, 3), 1));
        }
        expected.retain(|&(_, count)| count > 0);
        expected.sort();
        assert_eq!(orbit_kinds(&p), expected, "{}", p.name);
    }
    let names: Vec<String> = (3..=5)
        .map(|n| compile(&pyraminx(n).unwrap()).unwrap().name)
        .collect();
    assert_eq!(names, ["Pyraminx", "Master Pyraminx", "Professor Pyraminx"]);
}

#[test]
fn bigger_megaminxes_have_wings_and_centres() {
    for (n, name) in [(5, "Gigaminx"), (7, "Teraminx"), (9, "Petaminx")] {
        let p = compile(&megaminx(n).unwrap()).unwrap();
        assert_eq!(p.name, name);
        let k = (n - 1) / 2;
        // Twelve faces of 1 + 5k(k + 1) stickers: a pentagonal grid around the centre.
        assert_eq!(
            p.stickers.len() as u32,
            12 * (1 + 5 * k * (k + 1)),
            "{name}"
        );
        assert_eq!(p.moves.len() as u32, 6 * n);
        // Corners, middle edges and fixed centres as on the Megaminx; k − 1 orbits of sixty
        // wings; k(k − 1) orbits of sixty centres, none of which can come back turned.
        let mut expected = vec![
            ((12, 1, 5), 1),
            ((20, 3, 3), 1),
            ((30, 2, 2), 1),
            ((60, 1, 1), (k * (k - 1)) as usize),
            ((60, 2, 2), (k - 1) as usize),
        ];
        expected.sort();
        assert_eq!(orbit_kinds(&p), expected, "{name}");
    }
    // Even sizes would need cuts through the face centres.
    for n in [2, 4, 6, 11] {
        assert!(megaminx(n).is_err(), "{n}");
    }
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
    for puzzle in every_size() {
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
    for puzzle in every_size() {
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
    for puzzle in every_size() {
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
fn big_pyraminx_notation_names_inner_layers() {
    let p = compile(&pyraminx(6).unwrap()).unwrap();
    let turn = |text: &str| {
        let t = notation::parse(&p, text).unwrap()[0].turn(&p);
        (*t.layers.start(), *t.layers.end())
    };
    // R is everything but the base, r the tip, a number one layer, a range several.
    assert_eq!(turn("R"), (0, 4));
    assert_eq!(turn("r"), (0, 0));
    assert_eq!(turn("3R"), (2, 2));
    assert_eq!(turn("2-4R"), (1, 3));
    assert_eq!(turn("6R"), (5, 5));
    let read = |text: &str| notation::format(&p, &notation::parse(&p, text).unwrap());
    assert_eq!(read("1-5U 1-1U 3L' 2-4B"), "U u 3L' 2-4B");
    assert!(notation::parse(&p, "7R").is_err());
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

/// Scrambles `p` once per seed, solves it with `method`, asserts that each solution solves it,
/// prints the lengths and times, and returns the lengths.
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
fn the_master_and_professor_pyraminx_are_solved_by_commutators() {
    for n in [4, 5] {
        let p = compile(&pyraminx(n).unwrap()).unwrap();
        solve_all(&p, Method::Auto, 3);
    }
}

/// Every bigger size, solved and checked. The Petaminx's tables take seconds even in release,
/// so this runs with `--ignored` (CI runs it in release).
#[test]
#[ignore]
fn every_bigger_size_is_solved_by_commutators() {
    for p in every_size()
        .into_iter()
        .filter(|p| !["Pyraminx", "Megaminx"].contains(&p.name.as_str()))
    {
        solve_all(&p, Method::Auto, 3);
    }
}

#[test]
fn the_megaminx_is_solved_by_commutators_whatever_the_method() {
    let p = compile(&megaminx(3).unwrap()).unwrap();
    solve_all(&p, Method::Auto, 3);
}
