//! Bandaged cubes through the engine: fused groups in the compiler, the turns they block, the
//! protocol, and the distance-table solver.
//!
//! The oracle is the shape-graph spike (docs/m4-plan.md): the owner's cube has 440 shapes and
//! 2 520 arrangements of colours at home, 1 108 800 states up to a turn of the whole puzzle, a
//! count the spike also confirmed by counting every state. The table must hold exactly that many.

use twistforge_core::bandaged::{BandagedModel, bandaged, bandaged_cube};
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::geometry::Vec3;
use twistforge_core::jam::{self, PoseState, Why};
use twistforge_core::notation::{self, Turn};
use twistforge_core::protocol::{JobEvent, run_job_json};
use twistforge_core::rng::Rng;
use twistforge_core::solve::poses::PoseTable;
use twistforge_core::solve::{Method, Solvers};

/// The owner's cube, compiled.
fn owners() -> CompiledPuzzle {
    compile(&bandaged(BandagedModel::OneFreeCorner)).unwrap()
}

/// Every turn of the 3×3×3: each block short of a whole axis, by each amount.
fn every_turn() -> Vec<Turn> {
    let mut turns = Vec::new();
    for axis in 0..3 {
        for (low, high) in [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2)] {
            for amount in 1..4 {
                turns.push(Turn {
                    axis,
                    layers: low..=high,
                    amount,
                });
            }
        }
    }
    turns
}

/// The state `text` reaches from solved, as a hand makes the moves.
fn after(p: &CompiledPuzzle, text: &str) -> PoseState {
    let mut state = PoseState::solved(p);
    jam::apply_moves(p, &mut state, &notation::parse(p, text).unwrap()).unwrap();
    state
}

/// Runs a job and returns its result, failing the test if the job failed.
fn done(request: serde_json::Value) -> serde_json::Value {
    match run_job_json(
        &request.to_string(),
        |_| std::ops::ControlFlow::Continue(()),
    ) {
        JobEvent::Done { result } => serde_json::to_value(result).unwrap(),
        other => panic!("{request}: {other:?}"),
    }
}

/// Runs a job that must fail, and returns its message.
fn failure(request: serde_json::Value) -> String {
    match run_job_json(
        &request.to_string(),
        |_| std::ops::ControlFlow::Continue(()),
    ) {
        JobEvent::Failed { message } => message,
        other => panic!("{request} should fail: {other:?}"),
    }
}

#[test]
fn the_owners_cube_turns_only_u_f_and_r_at_home() {
    let p = owners();
    let home = PoseState::solved(&p);
    let possible: Vec<(usize, usize, usize)> = every_turn()
        .into_iter()
        .filter(|t| home.clone().turn(&p, t).is_ok())
        .map(|t| (t.axis, *t.layers.start(), *t.layers.end()))
        .collect();
    // R, U, F (layer 0 from each tip) and the rest of the puzzle beyond each, by every amount.
    let mut expected = Vec::new();
    for axis in 0..3 {
        expected.extend([(axis, 0, 0); 3]);
        expected.extend([(axis, 1, 2); 3]);
    }
    expected.sort_unstable();
    let mut possible = possible;
    possible.sort_unstable();
    assert_eq!(possible, expected);
}

#[test]
fn a_turn_that_would_split_a_fused_group_says_so() {
    let p = owners();
    let d = notation::parse(&p, "D").unwrap()[0].turn(&p);
    let blocked = PoseState::solved(&p).turn(&p, &d).unwrap_err();
    assert_eq!(blocked.why, Why::Fused);
    assert_eq!(
        blocked.to_string(),
        "it would split pieces that are fused together"
    );
    // A hand turns what is fused to the layer with it: `M` takes `L` along, as `Lw` does.
    let m = notation::parse(&p, "M").unwrap()[0].turn(&p);
    assert_eq!(PoseState::solved(&p).make(&p, &m).unwrap().layers, 1..=2);
    // Unless the groups it would take in reach every layer.
    let mut state = after(&p, "L B'");
    let r = notation::parse(&p, "R").unwrap()[0].turn(&p);
    assert_eq!(state.make(&p, &r).unwrap_err().why, Why::Fused);
}

#[test]
fn fused_pieces_keep_the_same_pose() {
    let p = owners();
    let groups = &p.jamming.as_ref().unwrap().bandages;
    assert_eq!(groups.len(), 12);
    let turns = every_turn();
    let mut rng = Rng::new(3);
    let mut state = PoseState::solved(&p);
    let mut made = 0;
    while made < 200 {
        if state.turn(&p, &turns[rng.below(turns.len())]).is_err() {
            continue;
        }
        made += 1;
        for group in groups {
            let pose = state.poses[group[0]];
            assert!(group.iter().all(|&piece| state.poses[piece] == pose));
        }
    }
}

#[test]
fn the_compiler_checks_the_bandages() {
    let message = |groups: Vec<Vec<Vec3>>| {
        let mut d = bandaged_cube("test", &[]).unwrap();
        d.bandages = groups;
        compile(&d).unwrap_err().0
    };
    let third = 2.0 / 3.0;
    let ufr = Vec3::new(third, third, third);
    let uf = Vec3::new(0.0, third, third);
    let ur = Vec3::new(third, third, 0.0);
    assert!(message(vec![vec![ufr]]).contains("fewer than two"));
    assert!(message(vec![vec![ufr, uf], vec![ufr, ur]]).contains("fused twice"));
    assert!(message(vec![vec![ufr, Vec3::new(1.0 / 3.0, 0.0, 0.0)]]).contains("on a cut"));
    assert!(bandaged_cube("test", &["UFR+UQ"]).is_err());
    let mut plain = twistforge_core::cube::cube(3).unwrap();
    plain.bandages = vec![vec![ufr, uf]];
    assert!(
        compile(&plain)
            .unwrap_err()
            .0
            .contains("only for a jamming puzzle")
    );
}

#[test]
fn the_protocol_offers_the_owners_cube() {
    let puzzle = serde_json::json!({"family": "bandaged", "model": "one-free-corner"});
    let compiled = done(serde_json::json!({"kind": "compile", "puzzle": puzzle}));
    assert_eq!(compiled["name"], "Bandaged 3×3×3 · one free corner");
    assert_eq!(
        compiled["jamming"]["bandages"].as_array().unwrap().len(),
        12
    );
    let message = failure(serde_json::json!({
        "kind": "algorithm", "puzzle": puzzle, "moves": "L B' R"
    }));
    assert!(message.contains("fused"), "{message}");
    let solved = done(serde_json::json!({"kind": "solve", "puzzle": puzzle, "moves": ""}));
    assert_eq!(solved["moves"], "");
}

#[test]
fn scrambles_of_the_owners_cube_are_full_length_and_possible() {
    let p = owners();
    for seed in 0..20 {
        let moves = jam::scramble(&p, seed, p.scramble_length);
        // The drawn moves, and at most three quarters as many again that pull neighbours apart.
        let length = p.scramble_length as usize;
        assert!(
            (length..=length * 7 / 4).contains(&moves.len()),
            "seed {seed}: {} moves",
            moves.len()
        );
        let mut state = PoseState::solved(&p);
        jam::apply_moves(&p, &mut state, &moves).unwrap();
        assert!(!state.is_solved(&p), "seed {seed}");
    }
}

/// A cube whose bottom two thirds are fused into one block: only `U` (and the block below it)
/// turns, so it has four states up to a turn of the whole puzzle. Small enough to build a table
/// in a debug build.
fn only_u() -> CompiledPuzzle {
    let mut d = bandaged_cube("only U", &[]).unwrap();
    let t = 2.0 / 3.0;
    let mut below = Vec::new();
    for y in [0.0, -t] {
        for x in [-t, 0.0, t] {
            for z in [-t, 0.0, t] {
                below.push(Vec3::new(x, y, z));
            }
        }
    }
    d.bandages = vec![below];
    compile(&d).unwrap()
}

#[test]
fn a_tiny_bandaged_cube_is_solved_from_its_table() {
    let p = only_u();
    let table = PoseTable::build(&p, &mut |_| std::ops::ControlFlow::Continue(())).unwrap();
    assert_eq!(table.len(), 4);
    assert!(table.optimal);
    let solvers = Solvers::new();
    for (scramble, length) in [("U", 1), ("U2", 1), ("U'", 1), ("U U", 1), ("", 0)] {
        let state = after(&p, scramble);
        let solution = solvers
            .solve_poses(&p, &state, Method::Auto, &mut |_| {
                std::ops::ControlFlow::Continue(())
            })
            .unwrap();
        assert_eq!(solution.turns.len(), length, "{scramble}");
        assert_eq!(solution.method, Method::Optimal);
    }
    let not_here = solvers.solve_poses(&p, &PoseState::solved(&p), Method::Commutator, &mut |_| {
        std::ops::ControlFlow::Continue(())
    });
    assert!(not_here.is_err());
}

#[test]
#[ignore = "builds a table of 1.1 million states: run in release"]
fn the_owners_cube_has_the_states_the_spike_counted() {
    let p = owners();
    let table = PoseTable::build(&p, &mut |_| std::ops::ControlFlow::Continue(())).unwrap();
    assert_eq!(table.len(), 1_108_800);
    assert!(table.optimal);
}

#[test]
#[ignore = "builds a table of 1.1 million states: run in release"]
fn scrambles_of_the_owners_cube_are_solved_optimally() {
    let puzzle = serde_json::json!({"family": "bandaged", "model": "one-free-corner"});
    for seed in 1..=10 {
        let scramble =
            done(serde_json::json!({"kind": "scramble", "puzzle": puzzle, "seed": seed}));
        let moves = scramble["moves"].as_str().unwrap();
        let solved = done(serde_json::json!({"kind": "solve", "puzzle": puzzle, "moves": moves}));
        assert_eq!(solved["method"], "optimal");
        assert_eq!(solved["optimal"], true);
        let solution = solved["moves"].as_str().unwrap();
        let length = solution.split_whitespace().count();
        assert!(
            length <= moves.split_whitespace().count(),
            "{moves} → {solution}"
        );
        let check = done(serde_json::json!({
            "kind": "algorithm", "puzzle": puzzle, "moves": format!("{moves} {solution}")
        }));
        assert_eq!(check["solved"], true, "{moves} → {solution}");
    }
}
