//! Measures how well jamming scrambles mix: for each puzzle named, over seeded scrambles, how
//! many of the bonds between pieces that touch at home (`Jamming::bonds`) are still intact at the
//! end, and which pieces they join most often. A scramble that never pulls two neighbours apart
//! has left that part of the puzzle as it was.
//!
//! ```bash
//! cargo run --release -p twistforge-core --example scramble_bonds -- n9 n9ii n5 4 4 6
//! ```
//!
//! Puzzles are `x y z` triples (the shape-shifting cuboids) or `n9`, `n9ii`, `n5` (the
//! cube-shaped 3×3×9, 3×3×9 II and 3×3×5). `SEEDS` sets the scrambles per puzzle (20 by default).

use std::collections::HashMap;
use std::time::Instant;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cuboid::{CubeShaped, cube_shaped, cuboid};
use twistforge_core::jam::{self, PoseState};

/// Reads the puzzles from the command line and measures each in turn.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seeds: u64 = std::env::var("SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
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

/// Scrambles `p` with `seeds` seeds and prints the bonds left intact, and those never broken.
fn measure(p: &CompiledPuzzle, seeds: u64) {
    let bonds = p.jamming.as_ref().expect("a jamming puzzle").bonds();
    let mut counts: HashMap<(usize, usize), u64> = HashMap::new();
    let (mut total, mut never, mut worst, mut moves) = (0, 0, 0, 0);
    let mut time = 0.0;
    for seed in 0..seeds {
        let start = Instant::now();
        let scramble = jam::scramble(p, seed, p.scramble_length);
        time += start.elapsed().as_secs_f64();
        moves += scramble.len();
        let mut state = PoseState::solved(p);
        let mut whole = bonds.clone();
        for m in &scramble {
            jam::apply_moves(p, &mut state, std::slice::from_ref(m)).expect("a possible move");
            whole.retain(|&(a, b)| state.poses[a] == state.poses[b]);
        }
        total += bonds
            .iter()
            .filter(|&&(a, b)| state.poses[a] == state.poses[b])
            .count();
        never += whole.len();
        worst = worst.max(whole.len());
        for &bond in &whole {
            *counts.entry(bond).or_default() += 1;
        }
    }
    let mut often: Vec<_> = counts.into_iter().collect();
    often.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let always = often.iter().filter(|(_, c)| *c == seeds).count();
    println!(
        "{}: {} bonds; intact at the end: mean {:.1}; never broken: mean {:.1}, worst {worst}, \
         in every scramble {always}; mean length {:.1}; {:.1} ms a scramble",
        p.name,
        bonds.len(),
        total as f64 / seeds as f64,
        never as f64 / seeds as f64,
        moves as f64 / seeds as f64,
        time * 1e3 / seeds as f64,
    );
    for ((a, b), c) in often.iter().take(8) {
        let centre = |i: usize| {
            let v = p.pieces[i].cell.iter().flat_map(|f| &f.polygon.vertices);
            let (n, s) = v.fold((0.0, [0.0; 3]), |(n, s), v| {
                (n + 1.0, [s[0] + v.x, s[1] + v.y, s[2] + v.z])
            });
            format!("({:.2} {:.2} {:.2})", s[0] / n, s[1] / n, s[2] / n)
        };
        println!("  {c}/{seeds}: {a} {} – {b} {}", centre(*a), centre(*b));
    }
}
