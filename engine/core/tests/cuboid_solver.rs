//! The cuboid solver ([`twistforge_core::solve::shapes`]): the shape first, then the colours.
//!
//! The oracle is the shape-graph spike (docs/m4-plan.md, "Spike: the shape graph"): where every
//! shape of a cuboid is known, the loops at home generate a group whose order the spike measured,
//! and for the 2×2×3 it also counted every state outright. The shape solver must find the same
//! groups. Beyond that, every solution must solve: each is replayed here move by move with the
//! full rules and must end looking solved, apart from the check the solver makes itself.
//!
//! The free turns ([`twistforge_core::solve::free`]) have an oracle of their own: where they are
//! the turns of a cube, their group must have the order of that cube with every centre told
//! apart, times its 24 orientations.

use std::ops::ControlFlow;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cuboid::{CubeShaped, cube_shaped, cuboid};
use twistforge_core::jam::{self, PoseState};
use twistforge_core::notation::Turn;
use twistforge_core::protocol::{JobEvent, run_job_json};
use twistforge_core::rng::Rng;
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
    // Seeds 3 and 4 need the loops from scrambles (docs/decisions.md, 2026-11-11).
    let p = compile(&cube_shaped(CubeShaped::ThreeByThreeByFive)).unwrap();
    solve_scrambles(&p, 0..6);
}

#[test]
#[ignore = "searches thousands of shapes: run in release"]
fn a_two_by_four_by_six_is_solved() {
    // Seeds 2 and 8 were beyond the loops found at home until the scrambles' loops were
    // gathered until they settled (docs/decisions.md, 2026-11-16); seed 46 is a shape the
    // descent brings home only from the puzzle turned whole.
    let p = shifting(2, 4, 6);
    solve_scrambles(&p, 0..9);
    solve_scrambles(&p, 46..47);
}

#[test]
#[ignore = "searches thousands of shapes: run in release"]
fn the_loops_found_on_a_two_by_four_by_six_reach_every_colouring_its_scrambles_do() {
    // With four scrambles' loops the group came out half this, and one scramble in five ended
    // with colours beyond it. Twice is what the loops of forty scrambles generate too.
    let s = ShapeSolver::build(&shifting(2, 4, 6), &mut keep_going).unwrap();
    assert_eq!(s.order().to_string(), "639106080130990080");
}

/// The layers and order of each axis of a puzzle's free turns, and the order of their group.
fn free_turns(p: &CompiledPuzzle) -> (Vec<(usize, u32)>, String) {
    let s = ShapeSolver::build(p, &mut keep_going).unwrap();
    let free = s
        .free_group()
        .unwrap_or_else(|| panic!("{}: the free turns make a puzzle", p.name));
    let axes = free
        .puzzle
        .axes
        .iter()
        .map(|a| (a.layer_count(), a.order))
        .collect();
    (axes, free.order().to_string())
}

#[test]
#[ignore = "samples scrambles of a hundred pieces: run in release"]
fn the_free_turns_of_a_four_by_four_by_six_are_a_four_by_four_by_fours() {
    // Each cap turns with the layer under it, so the long axis has four free layers too. The
    // order is the 4×4×4's with every centre told apart, times 24.
    let (axes, order) = free_turns(&shifting(4, 4, 6));
    assert_eq!(axes, [(4, 4), (4, 4), (4, 4)]);
    assert_eq!(
        order,
        "16972688908618238933770849245964147960401887232000000000"
    );
}

#[test]
#[ignore = "samples scrambles: run in release"]
fn the_free_turns_of_the_three_by_three_by_nines_are_a_three_by_three_by_threes() {
    // The thin layers turn freely only a third of the cube at a time. The order is the
    // 3×3×3's with every centre's spin told apart, times 24.
    for model in [
        CubeShaped::ThreeByThreeByNine,
        CubeShaped::ThreeByThreeByNineII,
        CubeShaped::ThreeByThreeByFive,
    ] {
        let (axes, order) = free_turns(&compile(&cube_shaped(model)).unwrap());
        assert_eq!(axes, [(3, 4), (3, 4), (3, 4)], "{model:?}");
        assert_eq!(order, "2125922464947725402112000", "{model:?}");
    }
}

#[test]
#[ignore = "samples scrambles: run in release"]
fn free_turns_keep_to_halves_where_quarters_would_jam() {
    // A 3×5×7 shifts shape by quarter turns of its 5×7 sides alone; a 3×4×5 by those of its
    // 3×5 sides, the only layers whose sides are of one parity.
    assert_eq!(free_turns(&shifting(3, 5, 7)).0, [(3, 4), (5, 2), (5, 2)]);
    assert_eq!(free_turns(&shifting(3, 4, 5)).0, [(3, 2), (4, 4), (3, 2)]);
}

#[test]
#[ignore = "builds the free turns' solvers: run in release"]
fn the_cuboids_the_search_could_not_bring_home_are_solved() {
    // Sides two apart and of one parity, which shift shape freely: the owner's 4×4×6, a
    // 5×5×7, one with three different sides, and two with a side of the other parity.
    for ((x, y, z), longest) in [
        ((4, 4, 6), 900),
        ((5, 5, 7), 1_400),
        ((3, 5, 7), 700),
        ((3, 4, 5), 400),
        ((4, 5, 6), 1_400),
    ] {
        let p = shifting(x, y, z);
        for solution in solve_scrambles(&p, 0..4) {
            assert_eq!(solution.method, Method::Shape, "{}", p.name);
            assert!(
                solution.turns.len() <= longest,
                "{}: {} turns",
                p.name,
                solution.turns.len()
            );
        }
    }
}

#[test]
#[ignore = "builds the free turns' solvers: run in release"]
fn the_cube_shaped_three_by_three_by_nines_are_solved() {
    for model in [
        CubeShaped::ThreeByThreeByNine,
        CubeShaped::ThreeByThreeByNineII,
    ] {
        let p = compile(&cube_shaped(model)).unwrap();
        for solution in solve_scrambles(&p, 0..4) {
            assert!(
                solution.turns.len() <= 900,
                "{}: {} turns",
                p.name,
                solution.turns.len()
            );
        }
    }
}

/// The state `steps` random turns reach: any block of layers by any amount, each drawn until
/// one is possible. Unlike a scramble, such a walk turns caps and inner layers on their own.
fn walked(p: &CompiledPuzzle, seed: u64, steps: usize) -> PoseState {
    let mut rng = Rng::new(seed);
    let mut state = PoseState::solved(p);
    for _ in 0..steps {
        loop {
            let axis = rng.below(p.axes.len());
            let last = p.axes[axis].layer_count() - 1;
            let low = rng.below(last + 1);
            let high = low + rng.below(last + 1 - low);
            if low == 0 && high == last {
                continue;
            }
            let turn = Turn {
                axis,
                layers: low..=high,
                amount: 1 + rng.below(p.axes[axis].order as usize - 1) as u32,
            };
            if state.turn(p, &turn).is_ok() {
                break;
            }
        }
    }
    state
}

#[test]
#[ignore = "builds the free turns' solvers: run in release"]
fn caps_turned_apart_from_what_they_sit_on_are_solved() {
    // A scramble seldom turns a cap alone, and then the whole puzzle comes home with the free
    // turns. Walks of any possible turns do turn them: the inside comes home piece for piece,
    // and the caps are what the colours have left.
    for (x, y, z) in [(4, 4, 6), (3, 3, 5), (5, 5, 7), (3, 5, 7)] {
        let p = shifting(x, y, z);
        let solvers = Solvers::new();
        for seed in 0..6 {
            let state = walked(&p, seed, 40);
            let solution = solvers
                .solve_poses(&p, &state, Method::Auto, &mut keep_going)
                .unwrap_or_else(|e| panic!("{} walk {seed}: {e:?}", p.name));
            assert_solves(&p, &state, &solution.turns);
        }
    }
}

#[test]
#[ignore = "builds the free turns' solvers: run in release"]
fn a_puzzle_its_layers_have_turned_whole_is_solved_by_the_free_turns() {
    // Walk 9 of a 3×5×7 carries every piece a quarter round the long axis: it stands 5 wide and
    // 3 high, where no free turn can take it, and every piece lies where no cluster of the free
    // puzzle does. Taken first for a cap turned onto cubes it does not belong on. Turned whole,
    // it is read and brought home by the free turns.
    let p = shifting(3, 5, 7);
    let state = walked(&p, 9, 40);
    let solution = Solvers::new()
        .solve_poses(&p, &state, Method::Auto, &mut keep_going)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(solution.method, Method::Shape);
    assert!(
        solution.turns.len() <= 400,
        "{} turns",
        solution.turns.len()
    );
    assert_solves(&p, &state, &solution.turns);
}

#[test]
#[ignore = "builds a 9×10×10's tables, half a minute: run in release"]
fn the_nine_by_ten_by_ten_is_solved() {
    // Its shape-keeping turns flip the four middle edges along its odd side only together, and
    // no 3-cycle of theirs flips any: the commutator solver now puts that orbit home in its
    // parity stage. Before, it gave up on the twists, and the word tables over every loop at
    // home were too big to take over.
    let p = shifting(9, 10, 10);
    for solution in solve_scrambles(&p, 0..2) {
        assert_eq!(solution.method, Method::Shape);
        assert!(
            solution.turns.len() <= 1_600,
            "{} turns",
            solution.turns.len()
        );
    }
}

#[test]
#[ignore = "builds the free turns' solvers: run in release"]
fn a_shape_one_turn_from_home_is_solved_in_one_turn() {
    // Near home the way down the table is tried beside the free turns, and the shorter kept;
    // and of the two quarter turns that bring the shape home, the table takes the one that
    // leaves the colours solved.
    let p = shifting(4, 4, 6);
    let mut state = PoseState::solved(&p);
    state
        .turn(
            &p,
            &Turn {
                axis: 0,
                layers: 0..=0,
                amount: 1,
            },
        )
        .unwrap();
    let solution = Solvers::new()
        .solve_poses(&p, &state, Method::Auto, &mut keep_going)
        .unwrap();
    assert_solves(&p, &state, &solution.turns);
    assert_eq!(solution.turns.len(), 1);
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
