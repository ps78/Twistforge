//! Benchmarks for the engine's speed-critical paths (AGENTS.md: a slowdown is a regression).
//!
//! - applying moves to a state: the inner loop of every solver;
//! - compiling a puzzle: paid once per puzzle, but on the phone, before anything shows;
//! - counting states: the compiler's oracle, run in CI for every size;
//! - solving: building each solver's tables (once per puzzle) and solving fixed scrambles;
//! - the Pyraminx and Megaminx, through all of the above;
//! - the shape-shifting cuboids: compiling, turning by poses, the solved check and scrambles,
//!   which test every turn they draw for blocking.
//!
//! Run with `cargo bench -p twistforge-core`.

// `criterion_group!` generates a public function that cannot carry a doc comment.
#![allow(missing_docs)]

use std::hint::black_box;
use std::ops::ControlFlow;

use criterion::{Criterion, criterion_group, criterion_main};
use twistforge_core::appearance::Appearance;
use twistforge_core::compile::compile;
use twistforge_core::count::count_states;
use twistforge_core::cube::cube;
use twistforge_core::cuboid::cuboid;
use twistforge_core::group::DEFAULT_SEED;
use twistforge_core::jam::{self, PoseState};
use twistforge_core::megaminx::megaminx;
use twistforge_core::notation;
use twistforge_core::pyraminx::pyraminx;
use twistforge_core::scramble::scramble;
use twistforge_core::solve::{Method, Solvers};
use twistforge_core::state::State;

/// Applying a fixed nine-move sequence to a 3×3×3 and a 10×10×10 state.
fn apply_moves(c: &mut Criterion) {
    for n in [3, 10] {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        // A fixed sequence touching every axis, outer and inner layers.
        let moves = notation::parse(&puzzle, "R U F' L2 D B 2R 2U' 2F2").unwrap();
        c.bench_function(&format!("apply 9 moves, {n}x{n}x{n}"), |b| {
            let mut state = State::solved(&puzzle);
            b.iter(|| {
                notation::apply(&puzzle, &mut state, black_box(&moves));
            });
        });
    }
}

/// Compiling the 3×3×3 and the 10×10×10 from their definitions.
fn compile_cubes(c: &mut Criterion) {
    for n in [3, 10] {
        let definition = cube(n).unwrap();
        c.bench_function(&format!("compile {n}x{n}x{n}"), |b| {
            b.iter(|| compile(black_box(&definition)).unwrap());
        });
    }
}

/// Counting the states of the 3×3×3 and the 10×10×10.
fn count_cubes(c: &mut Criterion) {
    let mut group = c.benchmark_group("count states");
    group.sample_size(10);
    for n in [3, 10] {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        let appearance = Appearance::plain(&puzzle);
        group.bench_function(format!("{n}x{n}x{n}"), |b| {
            b.iter(|| {
                count_states(&puzzle, &appearance, DEFAULT_SEED, |_| {
                    ControlFlow::Continue(())
                })
                .unwrap()
            });
        });
    }
    group.finish();
}

/// Each cube solver on a fixed scramble, once with its tables built from nothing and once with
/// them already kept.
fn solve_cubes(c: &mut Criterion) {
    let mut group = c.benchmark_group("solve");
    group.sample_size(10);
    for (n, method) in [
        (2, Method::Optimal),
        (3, Method::TwoPhase),
        (3, Method::Commutator),
        (4, Method::Staged),
        (7, Method::Staged),
    ] {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        let appearance = Appearance::plain(&puzzle);
        let mut state = State::solved(&puzzle);
        notation::apply(
            &puzzle,
            &mut state,
            &scramble(&puzzle, 1, puzzle.scramble_length),
        );
        let solve = |solvers: &Solvers| {
            solvers
                .solve(&puzzle, &appearance, &state, method, &mut |_| {
                    ControlFlow::Continue(())
                })
                .unwrap()
        };
        group.bench_function(format!("{n}x{n}x{n} {method:?}, tables and solve"), |b| {
            b.iter(|| solve(&Solvers::new()));
        });
        let warm = Solvers::new();
        solve(&warm);
        group.bench_function(format!("{n}x{n}x{n} {method:?}, solve"), |b| {
            b.iter(|| solve(black_box(&warm)));
        });
    }
    group.finish();
}

/// The Pyraminx and the Megaminx families: compiling, counting, and the solvers they have, at the
/// classic sizes and a few bigger ones (the Master Pyraminx, the 10-layer Pyraminx, the
/// Gigaminx). The bigger ones measure the commutator library's build.
fn other_families(c: &mut Criterion) {
    let definitions = [
        pyraminx(3).unwrap(),
        megaminx(3).unwrap(),
        pyraminx(4).unwrap(),
        pyraminx(10).unwrap(),
        megaminx(5).unwrap(),
    ];
    let mut group = c.benchmark_group("pyraminx and megaminx");
    group.sample_size(10);
    for definition in &definitions {
        let name = &definition.name;
        group.bench_function(format!("compile {name}"), |b| {
            b.iter(|| compile(black_box(definition)).unwrap());
        });
        let puzzle = compile(definition).unwrap();
        let appearance = Appearance::plain(&puzzle);
        group.bench_function(format!("count {name}"), |b| {
            b.iter(|| {
                count_states(&puzzle, &appearance, DEFAULT_SEED, |_| {
                    ControlFlow::Continue(())
                })
                .unwrap()
            });
        });
        let mut state = State::solved(&puzzle);
        notation::apply(
            &puzzle,
            &mut state,
            &scramble(&puzzle, 1, puzzle.scramble_length),
        );
        let solve = |solvers: &Solvers| {
            solvers
                .solve(&puzzle, &appearance, &state, Method::Auto, &mut |_| {
                    ControlFlow::Continue(())
                })
                .unwrap()
        };
        group.bench_function(format!("solve {name}, tables and solve"), |b| {
            b.iter(|| solve(&Solvers::new()));
        });
        let warm = Solvers::new();
        solve(&warm);
        group.bench_function(format!("solve {name}, solve"), |b| {
            b.iter(|| solve(black_box(&warm)));
        });
    }
    group.finish();
}

/// The shape-shifting cuboids: compiling, applying unblocked moves by poses, the solved check,
/// and scrambles that test every drawn turn for blocking.
fn cuboids(c: &mut Criterion) {
    let mut group = c.benchmark_group("cuboids");
    group.sample_size(10);
    // Moves that are not blocked on each: half turns and a 2×4 quarter on the 2×3×4, quarter
    // turns that shift its shape on the 4×4×6, the square 10×10 faces on the 10×10×9.
    for ((x, y, z), text) in [
        ((2, 3, 4), "R2 F2 D2 L2 B2 U"),
        ((4, 4, 6), "R U R' U' 2R 2U"),
        ((10, 10, 9), "F R2 U2 B' L2 D2"),
    ] {
        let definition = cuboid(x, y, z).unwrap();
        group.bench_function(format!("compile {x}x{y}x{z}"), |b| {
            b.iter(|| compile(black_box(&definition)).unwrap());
        });
        let puzzle = compile(&definition).unwrap();
        let moves = notation::parse(&puzzle, text).unwrap();
        group.bench_function(format!("apply 6 moves, {x}x{y}x{z}"), |b| {
            b.iter(|| {
                let mut state = PoseState::solved(&puzzle);
                jam::apply_moves(&puzzle, &mut state, black_box(&moves)).unwrap();
                state
            });
        });
        let mut scrambled = PoseState::solved(&puzzle);
        let length = puzzle.scramble_length;
        jam::apply_moves(&puzzle, &mut scrambled, &jam::scramble(&puzzle, 1, length)).unwrap();
        group.bench_function(format!("solved check, {x}x{y}x{z}"), |b| {
            b.iter(|| black_box(&scrambled).is_solved(&puzzle));
        });
        group.bench_function(format!("scramble {x}x{y}x{z}"), |b| {
            b.iter(|| jam::scramble(&puzzle, black_box(7), length));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    apply_moves,
    compile_cubes,
    count_cubes,
    solve_cubes,
    other_families,
    cuboids
);
criterion_main!(benches);
