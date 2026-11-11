//! Measures the cuboid solver (`solve/shapes.rs`): for each puzzle named, how long its tables
//! take to build, how many shapes lie round home, the orders of H (the shape-keeping turns) and
//! G\* (every loop at home, as far as the loops found generate it), the free turns' puzzle where
//! they make one (`solve/free.rs`: layers and turns a round per axis, and its group's order), and
//! then seeded scrambles: each phase's turns, and the scramble solved with `Auto`, with its
//! method, length and time; the first solve's time includes
//! building the solvers' own tables again, as the first solve in the app does. docs/m4-plan.md
//! has the figures.
//!
//! ```bash
//! cargo run --release -p twistforge-core --example solve_cuboids -- 2 2 4 3 3 5 n5
//! SEEDS=10 cargo run --release -p twistforge-core --example solve_cuboids -- 4 4 6
//! ```
//!
//! Puzzles are `x y z` triples (the shape-shifting cuboids) or `n9`, `n9ii`, `n5` (the
//! cube-shaped 3×3×9, 3×3×9 II and 3×3×5). `SEEDS` sets the scrambles per puzzle (3 by default).

use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::compile::compile;
use twistforge_core::cuboid::{CubeShaped, cube_shaped, cuboid};
use twistforge_core::jam::{self, PoseState};
use twistforge_core::solve::shapes::ShapeSolver;
use twistforge_core::solve::{Method, Solvers};

/// Reads the puzzles from the command line and measures each in turn.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seeds: u64 = std::env::var("SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3);
    let mut i = 0;
    while i < args.len() {
        let definition = match args[i].as_str() {
            "n9" => cube_shaped(CubeShaped::ThreeByThreeByNine),
            "n9ii" => cube_shaped(CubeShaped::ThreeByThreeByNineII),
            "n5" => cube_shaped(CubeShaped::ThreeByThreeByFive),
            _ => {
                let sides: Vec<u32> = args
                    .get(i..i + 3)
                    .expect("three sides")
                    .iter()
                    .map(|a| a.parse().expect("a side is a number"))
                    .collect();
                i += 2;
                cuboid(sides[0], sides[1], sides[2]).expect("sides from 2 to 10")
            }
        };
        i += 1;
        measure(
            &compile(&definition).expect("a generator's definition compiles"),
            seeds,
        );
    }
}

/// Builds the shape solver for `p`, prints what it found, and solves `seeds` scrambles.
fn measure(p: &twistforge_core::compile::CompiledPuzzle, seeds: u64) {
    let started = Instant::now();
    let shapes = ShapeSolver::build(p, &mut |_| ControlFlow::Continue(())).expect("builds");
    println!(
        "{}: build {:.2?}, {} shapes round home{}, |H| {}, |G*| {}, {} loops beyond H{}",
        p.name,
        started.elapsed(),
        shapes.near_shapes(),
        if shapes.complete { " (all)" } else { "" },
        shapes.home_group_order(),
        shapes.order(),
        shapes.loops().len(),
        if shapes.home_group().is_some() {
            ""
        } else {
            ", no compiled H"
        },
    );
    match shapes.free_group() {
        Some(free) => println!(
            "  free turns: {} layers a side, order {}",
            free.puzzle
                .axes
                .iter()
                .map(|a| format!("{}/{}", a.layer_count(), a.order))
                .collect::<Vec<_>>()
                .join(" × "),
            free.order()
        ),
        None => println!("  free turns: none used"),
    }
    let solvers = Solvers::new();
    for seed in 0..seeds {
        let mut state = PoseState::solved(p);
        jam::apply_moves(p, &mut state, &jam::scramble(p, seed, p.scramble_length))
            .expect("a scramble is possible");
        // The two phases apart: how long each one's part of the answer is.
        if let Ok((way, home)) = shapes.restore(p, &state, &mut |_| ControlFlow::Continue(())) {
            let colours = shapes
                .solve_colours(p, &home, &mut |_| ControlFlow::Continue(()))
                .map(|t| t.len().to_string())
                .unwrap_or_else(|e| format!("{e:?}"));
            println!(
                "  seed {seed}: shape {} turns, colours {colours}",
                way.len()
            );
        }
        let started = Instant::now();
        match solvers.solve_poses(p, &state, Method::Auto, &mut |_| ControlFlow::Continue(())) {
            Ok(s) => println!(
                "  seed {seed}: {:?}, {} moves, {:.2?}",
                s.method,
                s.turns.len(),
                started.elapsed()
            ),
            Err(e) => println!("  seed {seed}: {e:?}, {:.2?}", started.elapsed()),
        }
    }
}
