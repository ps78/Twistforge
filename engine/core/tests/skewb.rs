//! The Skewb mechanism in its three shells (the Skewb, the Skewb Ultimate, the Skewb Diamond):
//! notation, scrambles and the optimal solver. Their state counts are in `group_orders.rs`.
//!
//! `cargo test --release -p twistforge-core --test skewb -- --nocapture` prints the solution
//! lengths and times that docs/m4-plan.md records.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::notation;
use twistforge_core::octahedron::face_octahedron;
use twistforge_core::scramble::scramble;
use twistforge_core::skewb::{skewb, skewb_ultimate};
use twistforge_core::solve::moves::{apply_turns, single};
use twistforge_core::solve::{Method, Solvers};
use twistforge_core::state::{SolvedLooks, State};

/// The three puzzles of the mechanism, compiled.
fn puzzles() -> Vec<CompiledPuzzle> {
    [skewb(), skewb_ultimate(), face_octahedron(2).unwrap()]
        .iter()
        .map(|d| compile(d).unwrap())
        .collect()
}

/// Solves `state` with the automatic choice of solver, which must be the optimal one.
fn solve(p: &CompiledPuzzle, solvers: &Solvers, state: &State) -> Vec<notation::Turn> {
    let look = Appearance::plain(p);
    let solution = solvers
        .solve(p, &look, state, Method::Auto, &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap_or_else(|e| panic!("{}: {e:?}", p.name));
    assert_eq!(solution.method, Method::Optimal, "{}", p.name);
    assert!(solution.optimal);
    let mut s = state.clone();
    apply_turns(p, &mut s, &solution.turns);
    assert!(
        SolvedLooks::new(p, &look).is_solved(&s, p, &look),
        "{}",
        p.name
    );
    solution.turns
}

#[test]
fn the_skewbs_compile_to_the_published_pieces() {
    let [skewb, ultimate, diamond] = puzzles().try_into().unwrap();
    // Eight corners and six centres each. The Ultimate's centres reach over four faces (most of
    // two, a sliver of two more), so their turn in place shows.
    for p in [&skewb, &ultimate, &diamond] {
        assert_eq!(p.pieces.len(), 14, "{}", p.name);
    }
    assert_eq!(skewb.stickers.len(), 30);
    assert_eq!(ultimate.faces.len(), 12);
    let centres = |p: &CompiledPuzzle| {
        p.orbits
            .iter()
            .find(|o| o.pieces.len() == 6)
            .map(|o| o.stickers_per_piece)
    };
    assert_eq!(centres(&skewb), Some(1));
    assert_eq!(centres(&ultimate), Some(4));
}

#[test]
fn wca_notation_names_the_four_corner_turns() {
    let p = compile(&skewb()).unwrap();
    let moves = notation::parse(&p, "R U' L B").unwrap();
    assert_eq!(notation::format(&p, &moves), "R U' L B");
    // UFR is in no named layer: the four named turns never move it, so it fixes the puzzle.
    let held = p
        .pieces
        .iter()
        .filter(|piece| piece.layers.iter().all(|&l| l == 1))
        .count();
    assert_eq!(held, 1);
}

#[test]
fn every_state_near_solved_is_solved_in_its_distance() {
    // A breadth-first search of the eight turns that leave the held corner alone gives each
    // state's true distance; the solver must match it exactly.
    for p in puzzles() {
        let solvers = Solvers::new();
        let held = p
            .pieces
            .iter()
            .find(|piece| piece.layers.iter().all(|&l| l == 1))
            .expect("a piece in no named layer");
        let turns: Vec<_> = (0..4)
            .flat_map(|axis| (1..3).map(move |a| single(axis, 1 - held.layers[axis], a)))
            .collect();
        let mut seen = HashMap::from([(State::solved(&p), 0usize)]);
        let mut frontier = vec![State::solved(&p)];
        for depth in 1..=4 {
            let mut next = Vec::new();
            for s in &frontier {
                for t in &turns {
                    let mut n = s.clone();
                    apply_turns(&p, &mut n, std::slice::from_ref(t));
                    if !seen.contains_key(&n) {
                        seen.insert(n.clone(), depth);
                        next.push(n);
                    }
                }
            }
            frontier = next;
        }
        for (state, &depth) in seen.iter().filter(|(_, d)| **d >= 3) {
            assert_eq!(solve(&p, &solvers, state).len(), depth, "{}", p.name);
        }
    }
}

#[test]
fn scrambles_are_solved_optimally_and_quickly() {
    for p in puzzles() {
        let solvers = Solvers::new();
        let started = Instant::now();
        let mut lengths = Vec::new();
        for seed in 0..20 {
            let mut state = State::solved(&p);
            notation::apply(&p, &mut state, &scramble(&p, 500 + seed, p.scramble_length));
            let turns = solve(&p, &solvers, &state);
            // The Skewbs scramble by the named halves only, so the solution needs no others. (The
            // Skewb Diamond is the octahedron family's, scrambled from both ends of each axis.)
            if p.name != "Skewb Diamond" {
                assert!(turns.iter().all(|t| t.layers == (0..=0)), "{}", p.name);
            }
            lengths.push(turns.len());
        }
        let max = *lengths.iter().max().unwrap();
        // God's number for the Skewb is 11 (Jaap Scherphuis).
        assert!(p.name != "Skewb" || max <= 11, "{max}");
        println!(
            "{}: mean {:.1} turns, max {max}, 20 in {:.0?}",
            p.name,
            lengths.iter().sum::<usize>() as f64 / lengths.len() as f64,
            started.elapsed()
        );
    }
}
