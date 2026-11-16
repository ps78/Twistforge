//! Every solver against every cube size: the solution, applied to the scramble, must leave the
//! puzzle looking solved (design.md, "Testing strategy": solvers). Lengths are bounded so that a
//! regression in solution quality fails too.
//!
//! `cargo test --release -p twistforge-core --test solvers -- --nocapture` prints the lengths and
//! times that docs/m3-plan.md records.

use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::compile;
use twistforge_core::cube::cube;
use twistforge_core::notation::{self, name_turn};
use twistforge_core::scramble::scramble;
use twistforge_core::solve::moves::apply_turns;
use twistforge_core::solve::{Method, Solvers};
use twistforge_core::state::{SolvedLooks, State};

/// Solves `count` random-move scrambles of the n×n×n with `method`; returns the outer-block
/// half-turn lengths of the simplified solutions.
fn run(n: u32, method: Method, count: u64) -> Vec<u32> {
    let p = compile(&cube(n).unwrap()).unwrap();
    let look = Appearance::plain(&p);
    let looks = SolvedLooks::new(&p, &look);
    let solvers = Solvers::new();
    let mut lengths = Vec::new();
    let started = Instant::now();
    let mut first = None;
    for seed in 0..count {
        let mut state = State::solved(&p);
        notation::apply(
            &p,
            &mut state,
            &scramble(&p, 1000 + seed, p.scramble_length),
        );
        let t = Instant::now();
        let solution = solvers
            .solve(
                &p,
                &look,
                &state,
                method,
                &mut |_| ControlFlow::Continue(()),
            )
            .unwrap_or_else(|e| panic!("{n}×{n}×{n} seed {seed}: {e:?}"));
        if first.is_none() {
            first = Some(t.elapsed());
        }
        if method != Method::Auto {
            // Asked for by name, a method answers itself or not at all.
            assert_eq!(solution.method, method, "{n}×{n}×{n} seed {seed}");
        }
        let mut s = state.clone();
        apply_turns(&p, &mut s, &solution.turns);
        assert!(looks.is_solved(&s, &p, &look), "{n}×{n}×{n} seed {seed}");
        let named: Vec<_> = solution
            .turns
            .iter()
            .filter_map(|t| name_turn(&p, t))
            .collect();
        let simplified = notation::simplify(&p, &named);
        lengths.push(notation::metrics(&p, &simplified).htm);
    }
    let mean = lengths.iter().sum::<u32>() as f64 / lengths.len() as f64;
    println!(
        "{n}×{n}×{n} {method:?}: mean {mean:.1} HTM, max {}, first solve {:.0?} (tables), all {count} in {:.0?}",
        lengths.iter().max().unwrap(),
        first.unwrap(),
        started.elapsed()
    );
    lengths
}

#[test]
fn the_two_by_two_is_optimal() {
    let lengths = run(2, Method::Auto, 20);
    assert!(lengths.iter().all(|&l| l <= 11));
}

#[test]
fn two_phase_is_short() {
    let lengths = run(3, Method::Auto, 20);
    assert!(lengths.iter().all(|&l| l <= 23), "{lengths:?}");
}

#[test]
fn two_phase_solves_a_cube_its_first_phase_already_solves() {
    // One quarter turn from solved, the first phase's path is the whole solution and the second
    // has nothing to add: the two must still be joined.
    let p = compile(&cube(3).unwrap()).unwrap();
    let look = Appearance::plain(&p);
    let solvers = Solvers::new();
    for moves in ["R", "U'", "F", "R U", "L F' D"] {
        let mut state = State::solved(&p);
        notation::apply(&p, &mut state, &notation::parse(&p, moves).unwrap());
        let solution = solvers
            .solve(&p, &look, &state, Method::TwoPhase, &mut |_| {
                ControlFlow::Continue(())
            })
            .unwrap_or_else(|e| panic!("{moves}: {e:?}"));
        assert!(
            solution.turns.len() <= moves.split(' ').count(),
            "{moves}: {} turns",
            solution.turns.len()
        );
    }
}

#[test]
fn commutators_solve_every_size() {
    for n in 2..=7 {
        run(n, Method::Commutator, 3);
    }
}

#[test]
fn every_big_cube_is_solved_in_stages() {
    // By name: `Auto` reduces these, with tables that take long in a debug build.
    for n in 4..=7 {
        run(n, Method::Staged, 3);
    }
}

/// Reduction builds its tables in about two seconds in a release build, far longer in a debug
/// one, so it runs with `--ignored` (CI runs it in release).
#[test]
#[ignore]
fn the_four_by_four_is_reduced() {
    let lengths = run(4, Method::Reduction, 30);
    assert!(lengths.iter().all(|&l| l <= 150), "{lengths:?}");
    let mean = lengths.iter().sum::<u32>() as f64 / lengths.len() as f64;
    assert!(mean <= 115.0, "mean {mean}");
}

/// The 5×5×5's tables take about two and a half seconds in a release build.
#[test]
#[ignore]
fn the_five_by_five_is_reduced() {
    let lengths = run(5, Method::Reduction, 30);
    assert!(lengths.iter().all(|&l| l <= 200), "{lengths:?}");
    let mean = lengths.iter().sum::<u32>() as f64 / lengths.len() as f64;
    assert!(mean <= 155.0, "mean {mean}");
}

/// From 6×6×6: the centres ([`twistforge_core::solve::centres`]), the edges paired and the
/// 3×3×3 ([`twistforge_core::solve::edges`]). Well under staged on every size, every scramble
/// answered by it, and bounded where the lengths are recorded (docs/m3-plan.md).
#[test]
#[ignore]
fn the_bigger_cubes_are_reduced() {
    for n in 6..=10 {
        let count = if n <= 7 { 10 } else { 3 };
        let reduced = run(n, Method::Reduction, count);
        let staged = run(n, Method::Staged, count);
        assert!(
            reduced.iter().sum::<u32>() * 10 < staged.iter().sum::<u32>() * 7,
            "{n}: {reduced:?} against {staged:?}"
        );
        let mean = reduced.iter().sum::<u32>() as f64 / reduced.len() as f64;
        match n {
            6 => assert!(mean <= 300.0, "mean {mean}"),
            7 => assert!(mean <= 465.0, "mean {mean}"),
            _ => {}
        }
    }
}

/// The biggest cubes take seconds in a debug build, so they run with `--ignored` (CI runs them
/// in release).
#[test]
#[ignore]
fn the_biggest_cubes() {
    for n in 8..=10 {
        run(n, Method::Auto, 3);
        run(n, Method::Commutator, 1);
    }
}
