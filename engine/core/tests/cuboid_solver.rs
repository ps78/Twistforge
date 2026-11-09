//! The cuboid solver ([`twistforge_core::solve::shapes`]): the shape first, then the colours.
//!
//! The oracle is the shape-graph spike (docs/m4-plan.md, "Spike: the shape graph"): where every
//! shape of a cuboid is known, the loops at home generate a group whose order the spike measured,
//! and for the 2×2×3 it also counted every state outright. The shape solver must find the same
//! groups. Beyond that, every solution must solve: each is replayed here move by move with the
//! full rules and must end looking solved, apart from the check the solver makes itself.

use std::ops::ControlFlow;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cuboid::{CubeShaped, cube_shaped, cuboid};
use twistforge_core::jam::{self, PoseState};
use twistforge_core::notation::Turn;
use twistforge_core::protocol::{JobEvent, run_job_json};
use twistforge_core::solve::shapes::{ShapeSolver, merge_turns};
use twistforge_core::solve::{Method, Solution, Solvers};

/// The compiled shape-shifting `x`×`y`×`z` cuboid.
fn shifting(x: u32, y: u32, z: u32) -> CompiledPuzzle {
    compile(&cuboid(x, y, z).unwrap()).unwrap()
}

/// A progress callback that never cancels.
fn keep_going(_: twistforge_core::enumerate::Progress) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// The state a seeded scramble of `p` reaches.
fn scrambled(p: &CompiledPuzzle, seed: u64) -> PoseState {
    let mut state = PoseState::solved(p);
    jam::apply_moves(p, &mut state, &jam::scramble(p, seed, p.scramble_length)).unwrap();
    assert!(!state.is_solved(p), "{} seed {seed}", p.name);
    state
}

/// Replays `turns` on `state` with the full rules and asserts that each is possible and that the
/// end looks solved.
fn assert_solves(p: &CompiledPuzzle, state: &PoseState, turns: &[Turn]) {
    let mut s = state.clone();
    for (i, t) in turns.iter().enumerate() {
        s.turn(p, t)
            .unwrap_or_else(|b| panic!("{}: move {i} of the solution is blocked: {b}", p.name));
    }
    assert!(s.is_solved(p), "{}: the solution does not solve", p.name);
}

/// Solves seeded scrambles of `p` with `Auto`, checks each solution, and returns them.
fn solve_scrambles(p: &CompiledPuzzle, seeds: std::ops::Range<u64>) -> Vec<Solution> {
    let solvers = Solvers::new();
    seeds
        .map(|seed| {
            let state = scrambled(p, seed);
            let solution = solvers
                .solve_poses(p, &state, Method::Auto, &mut keep_going)
                .unwrap_or_else(|e| panic!("{} seed {seed}: {e:?}", p.name));
            assert_solves(p, &state, &solution.turns);
            solution
        })
        .collect()
}

#[test]
fn the_loops_at_home_generate_the_groups_the_spike_measured() {
    for ((x, y, z), order) in [
        ((2, 2, 3), "1935360"),
        ((2, 2, 4), "1625702400"),
        ((2, 3, 4), "191102976"),
        ((3, 3, 4), "5285816586731520000"),
        ((2, 2, 5), "78033715200"),
        ((2, 2, 6), "65548320768000"),
    ] {
        let p = shifting(x, y, z);
        let s = ShapeSolver::build(&p, &mut keep_going).unwrap();
        assert!(s.complete, "{}: every shape is known", p.name);
        assert_eq!(s.order().to_string(), order, "{}", p.name);
    }
}

#[test]
fn the_shape_keeping_turns_compile_as_an_ordinary_puzzle() {
    // A cuboid with equal sides keeps its shape: H is the cube's group, labelled, times the 24
    // turns of the whole cube that slices make.
    let p = shifting(3, 3, 3);
    let s = ShapeSolver::build(&p, &mut keep_going).unwrap();
    assert_eq!(s.near_shapes(), 1);
    assert_eq!(
        s.home_group_order().to_string(),
        "1038048078587756544000",
        "24 × 43 252 003 274 489 856 000"
    );
    let h = s.home_group().expect("H compiles");
    assert!(h.puzzle.axes.iter().all(|a| a.order == 4));
    // A 2×3×4 has no square face: every axis turns by halves at home.
    let p = shifting(2, 3, 4);
    let s = ShapeSolver::build(&p, &mut keep_going).unwrap();
    let h = s.home_group().expect("H compiles");
    assert!(h.puzzle.axes.iter().all(|a| a.order == 2));
    assert_eq!(s.home_group_order().to_string(), "2654208");
    // A 2×2×4's square layers turn by quarters, the others by halves.
    let p = shifting(2, 2, 4);
    let s = ShapeSolver::build(&p, &mut keep_going).unwrap();
    let orders: Vec<u32> = s
        .home_group()
        .unwrap()
        .puzzle
        .axes
        .iter()
        .map(|a| a.order)
        .collect();
    assert_eq!(orders, [2, 2, 4]);
}

#[test]
#[ignore = "builds a table of 1.7 million states: run in release"]
fn the_two_by_two_by_three_is_solved_optimally_from_its_table() {
    let p = shifting(2, 2, 3);
    for solution in solve_scrambles(&p, 0..3) {
        assert_eq!(solution.method, Method::Optimal);
        assert!(solution.turns.len() <= 12, "{}", solution.turns.len());
    }
}

#[test]
fn a_cuboid_with_equal_sides_gets_the_cube_solvers() {
    let p = shifting(3, 3, 3);
    for solution in solve_scrambles(&p, 0..3) {
        assert_eq!(solution.method, Method::Shape);
        assert!(
            solution.turns.len() <= 24,
            "two-phase: {}",
            solution.turns.len()
        );
    }
}

#[test]
fn cuboids_with_few_shapes_are_solved() {
    for (x, y, z) in [(2, 2, 4), (2, 3, 4), (3, 3, 4), (2, 2, 6), (2, 3, 3)] {
        let p = shifting(x, y, z);
        for solution in solve_scrambles(&p, 0..3) {
            assert_eq!(solution.method, Method::Shape, "{}", p.name);
        }
    }
}

#[test]
#[ignore = "searches thousands of shapes: run in release"]
fn a_shape_shifted_three_by_three_by_five_is_brought_home_and_solved() {
    solve_scrambles(&shifting(3, 3, 5), 0..4);
}

#[test]
#[ignore = "searches thousands of shapes: run in release"]
fn the_cube_shaped_three_by_three_by_five_is_solved() {
    let p = compile(&cube_shaped(CubeShaped::ThreeByThreeByFive)).unwrap();
    solve_scrambles(&p, 0..3);
}

#[test]
#[ignore = "searches thousands of shapes: run in release"]
fn a_two_by_four_by_six_is_solved() {
    solve_scrambles(&shifting(2, 4, 6), 0..4);
}

#[test]
fn merging_turns_keeps_what_they_do() {
    let p = shifting(2, 2, 4);
    let t = |axis: usize, layers: std::ops::RangeInclusive<usize>, amount: u32| Turn {
        axis,
        layers,
        amount,
    };
    let merged = merge_turns(
        &p,
        vec![
            t(2, 0..=0, 1),
            t(2, 0..=0, 1),
            t(1, 0..=0, 2),
            t(1, 0..=0, 2),
            t(0, 1..=1, 2),
        ],
    );
    assert_eq!(merged, vec![t(2, 0..=0, 2), t(0, 1..=1, 2)]);
    // Merged or not, a sequence reaches the same state.
    let state = scrambled(&p, 7);
    let turns = vec![t(1, 0..=0, 2), t(1, 0..=0, 1), t(1, 0..=0, 1)];
    let mut a = state.clone();
    for turn in &turns {
        a.turn(&p, turn).unwrap();
    }
    let mut b = state;
    for turn in merge_turns(&p, turns) {
        b.turn(&p, &turn).unwrap();
    }
    assert_eq!(a, b);
}

#[test]
fn the_protocol_solves_a_cuboid_shape_first() {
    let puzzle = serde_json::json!({"family": "cuboid", "size": [2, 2, 4]});
    let scramble = match run_job_json(
        &serde_json::json!({"kind": "scramble", "puzzle": puzzle, "seed": 5}).to_string(),
        |_| ControlFlow::Continue(()),
    ) {
        JobEvent::Done { result } => serde_json::to_value(result).unwrap(),
        other => panic!("{other:?}"),
    };
    let moves = scramble["moves"].as_str().unwrap();
    let solved = match run_job_json(
        &serde_json::json!({"kind": "solve", "puzzle": puzzle, "moves": moves}).to_string(),
        |_| ControlFlow::Continue(()),
    ) {
        JobEvent::Done { result } => serde_json::to_value(result).unwrap(),
        other => panic!("{other:?}"),
    };
    assert_eq!(solved["method"], "shape");
    assert_eq!(solved["optimal"], false);
    let solution = solved["moves"].as_str().unwrap();
    let check = match run_job_json(
        &serde_json::json!({
            "kind": "algorithm",
            "puzzle": puzzle,
            "moves": format!("{moves} {solution}"),
        })
        .to_string(),
        |_| ControlFlow::Continue(()),
    ) {
        JobEvent::Done { result } => serde_json::to_value(result).unwrap(),
        other => panic!("{other:?}"),
    };
    assert_eq!(check["solved"], true, "{moves} → {solution}");
}
