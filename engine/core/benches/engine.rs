//! Benchmarks for the engine's speed-critical paths (AGENTS.md: a slowdown is a regression).
//!
//! - applying moves to a state: the inner loop of every solver;
//! - compiling a puzzle: paid once per puzzle, but on the phone, before anything shows;
//! - counting states: the compiler's oracle, run in CI for every size.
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
use twistforge_core::group::DEFAULT_SEED;
use twistforge_core::notation;
use twistforge_core::state::State;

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

fn compile_cubes(c: &mut Criterion) {
    for n in [3, 10] {
        let definition = cube(n).unwrap();
        c.bench_function(&format!("compile {n}x{n}x{n}"), |b| {
            b.iter(|| compile(black_box(&definition)).unwrap());
        });
    }
}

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

criterion_group!(benches, apply_moves, compile_cubes, count_cubes);
criterion_main!(benches);
