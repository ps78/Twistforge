//! The optimal 3×3×3 solver ([`twistforge_core::solve::optimal`]).
//!
//! The oracle is threefold: the tables' distributions by depth are the published ones (the corner
//! table's are Korf's, and the phase-1 table unfolded over every coordinate gives Kociemba's), every
//! answer solves the cube by look, and no answer is longer than the scramble that made the state, nor
//! than two-phase's. The tables take about half a minute to build in a release build, so these run
//! with `--ignored` there, sharing one build.

use std::ops::ControlFlow;
use std::sync::OnceLock;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cube::cube;
use twistforge_core::notation::{apply, parse};
use twistforge_core::scramble::scramble;
use twistforge_core::solve::moves::apply_turns;
use twistforge_core::solve::optimal::{Optimal, Strength};
use twistforge_core::solve::{Method, Solvers, three_by_three_parts};
use twistforge_core::state::{SolvedLooks, State};

/// The compiled 3×3×3 and its optimal solver, built once for every test here.
fn solver() -> &'static (CompiledPuzzle, Optimal) {
    static SOLVER: OnceLock<(CompiledPuzzle, Optimal)> = OnceLock::new();
    SOLVER.get_or_init(|| {
        let p = compile(&cube(3).unwrap()).unwrap();
        let parts = three_by_three_parts(&p).unwrap();
        let o = Optimal::new(&p, parts, Strength::Standard, 8, &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap();
        (p, o)
    })
}

/// The state that `moves` (in the cube's notation) make from solved.
fn after(p: &CompiledPuzzle, moves: &str) -> State {
    let mut s = State::solved(p);
    apply(p, &mut s, &parse(p, moves).unwrap());
    s
}

/// Solves `state` optimally and checks that the answer solves it by look.
fn solve(state: &State) -> usize {
    let (p, o) = solver();
    let turns = o
        .solve(state, &mut |_| ControlFlow::Continue(()))
        .expect("not cancelled");
    let mut s = state.clone();
    apply_turns(p, &mut s, &turns);
    let look = Appearance::plain(p);
    assert!(
        SolvedLooks::new(p, &look).is_solved(&s, p, &look),
        "the answer does not solve the cube"
    );
    turns.len()
}

#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn the_corner_table_has_korfs_distribution() {
    let (_, o) = solver();
    assert_eq!(
        o.corner_distribution(),
        [
            1, 18, 243, 2_874, 28_000, 205_416, 1_168_516, 5_402_628, 20_776_176, 45_391_616,
            15_139_616, 64_736
        ]
    );
}

#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn the_phase_one_table_unfolds_to_kociembas_distribution() {
    // Folded by the sixteen symmetries that keep the U–D axis (eight rotations, each with or
    // without a reflection), into Kociemba's 64 430 classes; read back over every one of the
    // 2 217 093 120 coordinates it must give the published counts.
    let (_, o) = solver();
    assert_eq!(o.classes(), 64_430);
    assert_eq!(
        o.phase1_unfolded(),
        [
            1,
            4,
            50,
            592,
            7_156,
            87_236,
            1_043_817,
            12_070_278,
            124_946_368,
            821_605_960,
            1_199_128_738,
            58_202_444,
            476
        ]
    );
}

#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn known_positions_get_their_known_lengths() {
    assert_eq!(solve(&after(&solver().0, "")), 0);
    assert_eq!(solve(&after(&solver().0, "R U R' U'")), 4);
    // The checkerboard: six half turns, and no fewer.
    assert_eq!(solve(&after(&solver().0, "U2 D2 F2 B2 L2 R2")), 6);
    // The six-spot (centres swapped round) is a 3×3×3 state only up to rotation; this is the
    // "cube in a cube"'s first half, 6 moves of 6.
    assert_eq!(solve(&after(&solver().0, "F L F U' R U")), 6);
}

#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn no_answer_is_longer_than_the_scramble_or_two_phase() {
    let (p, _) = solver();
    let solvers = Solvers::new();
    for (seed, length) in (0..12).map(|s| (s, 6 + s as u32 % 8)) {
        let mut state = State::solved(p);
        apply(p, &mut state, &scramble(p, seed, length));
        let optimal = solve(&state);
        assert!(
            optimal <= length as usize,
            "seed {seed}: {optimal} > {length}"
        );
        let two = solvers
            .solve(
                p,
                &Appearance::plain(p),
                &state,
                Method::TwoPhase,
                &mut |_| ControlFlow::Continue(()),
            )
            .unwrap();
        assert!(optimal <= two.turns.len(), "seed {seed}");
    }
}

#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn the_tables_read_back_from_their_bytes() {
    let (p, o) = solver();
    let parts = three_by_three_parts(p).unwrap();
    let bytes = o.to_bytes();
    let back = Optimal::from_bytes(p, parts, Strength::Standard, &bytes).unwrap();
    assert_eq!(back.corner_distribution(), o.corner_distribution());
    let state = after(p, "R U2 F' L D B2");
    let turns = back
        .solve(&state, &mut |_| ControlFlow::Continue(()))
        .unwrap();
    assert_eq!(turns.len(), 6);
    let mut corrupt = bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(Optimal::from_bytes(p, parts, Strength::Standard, &corrupt).is_err());
}

#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn a_search_can_be_cancelled() {
    let (p, o) = solver();
    let mut state = State::solved(p);
    apply(p, &mut state, &scramble(p, 7, 40));
    let mut calls = 0;
    let result = o.solve(&state, &mut |_| {
        calls += 1;
        if calls > 3 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    assert!(result.is_err());
}

#[cfg(feature = "threads")]
#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn threads_find_the_answer_one_thread_finds() {
    let (p, o) = solver();
    for seed in 0..4 {
        let mut state = State::solved(p);
        apply(p, &mut state, &scramble(p, 100 + seed, 13));
        let one = o.solve(&state, &mut |_| ControlFlow::Continue(())).unwrap();
        let many = o
            .solve_parallel(&state, 8, &mut |_| ControlFlow::Continue(()))
            .unwrap();
        assert_eq!(one, many, "seed {seed}");
    }
}

#[test]
#[ignore = "builds the optimal tables, half a minute: run in release"]
fn the_dual_lookup_changes_the_nodes_not_the_lengths() {
    // A state and its inverse are equally far from solved, so bounding by both keeps every answer
    // optimal; it may only search fewer nodes.
    let (p, o) = solver();
    let parts = three_by_three_parts(p).unwrap();
    let mut without = Optimal::from_bytes(p, parts, Strength::Standard, &o.to_bytes()).unwrap();
    without.set_dual(false);
    let (mut with_nodes, mut without_nodes) = (0, 0);
    for seed in 0..8 {
        let mut state = State::solved(p);
        apply(p, &mut state, &scramble(p, 200 + seed, 13));
        let (mut a, mut b) = (0, 0);
        let with = o
            .solve(&state, &mut |pr| {
                a = pr.nodes;
                ControlFlow::Continue(())
            })
            .unwrap();
        let plain = without
            .solve(&state, &mut |pr| {
                b = pr.nodes;
                ControlFlow::Continue(())
            })
            .unwrap();
        assert_eq!(with.len(), plain.len(), "seed {seed}");
        assert_eq!(solve(&state), with.len(), "seed {seed}");
        with_nodes += a;
        without_nodes += b;
    }
    assert!(
        with_nodes <= without_nodes,
        "{with_nodes} > {without_nodes}"
    );
}
