//! Measures the optimal 3×3×3 solver (`solve/optimal.rs`): how long its tables take to build,
//! their symmetry classes and distance distributions (the oracle: the corner table's published
//! counts, and the phase-1 distribution unfolded over every coordinate), then seeded random-move
//! scrambles solved, each with its length, nodes and time. docs/m5-plan.md has the figures.
//!
//! ```bash
//! STRENGTH=strong THREADS=16 cargo run --release -p twistforge-core --features threads --example optimal -- tables.bin 5 30
//! ```
//!
//! The arguments: a file for the tables (read if it exists, else built and written), how many
//! scrambles, and how many random moves each. `STRENGTH` is `standard` (the default) or `strong`;
//! `THREADS` the search's threads (the tables always fill on every core); `DUAL=off` leaves out the
//! inverse state's bounds, to measure what they gain.

use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::compile::compile;
use twistforge_core::cube::cube;
use twistforge_core::notation::{apply, format, name_turn};
use twistforge_core::scramble::scramble;
use twistforge_core::solve::optimal::{Optimal, Strength};
use twistforge_core::solve::three_by_three_parts;
use twistforge_core::state::State;

/// Builds or reads the tables, prints what they hold, then solves the scrambles.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args
        .first()
        .cloned()
        .unwrap_or_else(|| "optimal333.bin".into());
    let count: u64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(3);
    let length: u32 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(30);
    let p = compile(&cube(3).expect("a 3×3×3")).expect("compiles");
    let parts = three_by_three_parts(&p).expect("a 3×3×3");
    let strength = std::env::var("STRENGTH")
        .ok()
        .and_then(|s| Strength::named(&s))
        .unwrap_or(Strength::Standard);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let started = Instant::now();
    let mut optimal = match std::fs::File::open(&path) {
        Ok(file) => Optimal::read_from(&p, parts, strength, &mut std::io::BufReader::new(file))
            .expect("the tables read back"),
        Err(_) => {
            let o = Optimal::new(&p, parts, strength, threads, &mut |pr| {
                eprintln!(
                    "  depth {} filled {} at {:.1?}",
                    pr.depth,
                    pr.nodes,
                    started.elapsed()
                );
                ControlFlow::Continue(())
            })
            .expect("builds");
            let file = std::fs::File::create(&path).expect("creates the tables' file");
            o.write_to(&mut std::io::BufWriter::new(file))
                .expect("writes the tables");
            o
        }
    };
    // `DUAL=off` measures the search without the inverse state's bounds.
    let dual = std::env::var("DUAL").as_deref() != Ok("off");
    optimal.set_dual(dual);
    println!(
        "tables: {:.2?}, {} classes, dual lookup {}",
        started.elapsed(),
        optimal.classes(),
        if dual { "on" } else { "off" }
    );
    println!("corners by depth: {:?}", optimal.corner_distribution());
    println!(
        "phase-1 entries by depth: {:?}",
        optimal.phase1_distribution()
    );
    if std::env::var("UNFOLD").is_ok() && strength == Strength::Standard {
        println!(
            "phase-1 coordinates by depth: {:?}",
            optimal.phase1_unfolded()
        );
    }
    for seed in 0..count {
        let mut state = State::solved(&p);
        let moves = scramble(&p, seed, length);
        apply(&p, &mut state, &moves);
        let started = Instant::now();
        let mut nodes = 0;
        let threads: usize = std::env::var("THREADS")
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(1);
        let mut report = |pr: twistforge_core::enumerate::Progress| {
            nodes = pr.nodes;
            ControlFlow::Continue(())
        };
        let turns = if threads > 1 {
            optimal.solve_parallel(&state, threads, &mut report)
        } else {
            optimal.solve(&state, &mut report)
        }
        .expect("not cancelled");
        println!(
            "seed {seed}: {} moves, {nodes} nodes, {:.2?}: {}",
            turns.len(),
            started.elapsed(),
            format(
                &p,
                &turns
                    .iter()
                    .filter_map(|t| name_turn(&p, t))
                    .collect::<Vec<_>>()
            )
        );
    }
}
