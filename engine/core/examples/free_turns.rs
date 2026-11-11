//! Spike: the free turns of a jamming puzzle, measured
//! ([docs/m4-plan.md](../../../docs/m4-plan.md), "Seventh slice: the free turns", has the question
//! and the measurements).
//!
//! The idea under test: on a jamming puzzle some turns are possible in every state (*free*
//! turns), and every other possible turn either leaves the shape alone or leads to a shape that
//! one or two free turns also lead to. Then every shape the puzzle reaches is the home shape
//! moved by the free turns, which form a group, and restoring the shape is an ordinary group
//! puzzle (`solve/free.rs` builds on that).
//!
//! This walks the puzzle at random by any possible turn of any block of layers, and at every
//! state tries every such turn. A turn no state refused is free. Every other turn, where it was
//! possible, is sorted by the shape it leads to: the same shape, a shape one free turn leads to,
//! a shape two free turns lead to (looked at for the first `DEEP` states that need it), or
//! none of these. `--open` keeps the walk to states with nothing across a cut, as a scramble
//! does: on a cuboid with sides of both parities a quarter turn of a 3×4 layer leaves a state
//! that only allows turning back, and with those states in, no turn at all is free.
//!
//! ```text
//! cargo run --release -p twistforge-core --example free_turns -- 4 4 6 3 5 7 n9ii
//! WALKS=10 LENGTH=40 cargo run --release -p twistforge-core --example free_turns -- --open 3 4 5
//! ```
//!
//! Puzzles are `x y z` triples (the shape-shifting cuboids) or `n9`, `n9ii`, `n5` (the
//! cube-shaped 3×3×9, 3×3×9 II and 3×3×5). `WALKS` (20), `LENGTH` (60) and `DEEP` (40) set the
//! number of walks, their length and the states looked at two free turns deep.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::time::Instant;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cuboid::{CubeShaped, cube_shaped, cuboid};
use twistforge_core::geometry::Vec3;
use twistforge_core::jam::{Matrix, PoseState, Why};
use twistforge_core::notation::Turn;
use twistforge_core::rng::Rng;

/// `m · v`.
fn apply(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// A vector as an array.
fn arr(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

/// A point as a hash key, on a grid far finer than any two places and far coarser than rounding.
fn quantise(v: [f64; 3]) -> [i64; 3] {
    v.map(|c| (c * 1e6).round() as i64)
}

/// A 128-bit hash of a word list: two independent 64-bit hashes, enough for a spike.
fn hash128(words: &[u32]) -> u128 {
    let mut a = DefaultHasher::new();
    words.hash(&mut a);
    let mut b = DefaultHasher::new();
    0x9e37_79b9_u32.hash(&mut b);
    words.hash(&mut b);
    (u128::from(a.finish()) << 64) | u128::from(b.finish())
}

/// A state visited on a walk: its poses, and where each turn leads from it (`None` if the turn
/// is refused).
type Visited = (Vec<u8>, Vec<Option<Vec<u8>>>);

/// How the spike was asked to run.
struct Options {
    /// How many walks from solved.
    walks: usize,
    /// How many turns each walk makes.
    length: usize,
    /// For how many states the shapes two free turns away are worked out.
    deep: usize,
    /// Whether the walk keeps to states with nothing across a cut.
    open: bool,
}

/// A puzzle as the spike walks it.
struct Lab {
    /// The compiled puzzle; it must jam.
    puzzle: CompiledPuzzle,
    /// Every turn tried: each block of layers short of a whole axis, by every amount.
    turns: Vec<Turn>,
    /// How many poses the axes generate.
    pose_count: usize,
    /// Per piece and pose, which placement that is: the same id exactly when two pieces occupy
    /// the same cell with stickers and bare faces in the same places.
    placement: Vec<u32>,
}

impl Lab {
    /// Prepares a compiled jamming puzzle: its turns and its placements.
    fn new(puzzle: CompiledPuzzle) -> Self {
        let jam = puzzle.jamming.as_ref().expect("a jamming puzzle");
        let pose_count = jam.poses.len();
        let mut turns = Vec::new();
        for (axis, a) in puzzle.axes.iter().enumerate() {
            let last = a.layer_count() - 1;
            for low in 0..=last {
                for high in low..=last {
                    if low == 0 && high == last {
                        continue;
                    }
                    for amount in 1..a.order {
                        turns.push(Turn {
                            axis,
                            layers: low..=high,
                            amount,
                        });
                    }
                }
            }
        }
        type Face = ([i64; 3], [i64; 3], bool);
        let mut ids: HashMap<Vec<Face>, u32> = HashMap::new();
        let mut placement = Vec::new();
        for piece in &puzzle.pieces {
            for m in &jam.poses {
                let mut faces: Vec<Face> = piece
                    .cell
                    .iter()
                    .map(|f| {
                        (
                            quantise(apply(m, arr(f.polygon.centroid()))),
                            quantise(apply(m, arr(f.plane.normal))),
                            f.sticker.is_some(),
                        )
                    })
                    .collect();
                faces.sort_unstable();
                let next = ids.len() as u32;
                placement.push(*ids.entry(faces).or_insert(next));
            }
        }
        Self {
            puzzle,
            turns,
            pose_count,
            placement,
        }
    }

    /// The shape of a state: every piece's placement, without saying which piece is where.
    fn shape(&self, poses: &[u8]) -> u128 {
        let mut v: Vec<u32> = poses
            .iter()
            .enumerate()
            .map(|(p, &q)| self.placement[p * self.pose_count + q as usize])
            .collect();
        v.sort_unstable();
        hash128(&v)
    }

    /// The state after turn `t`, if the engine's rules allow it.
    fn try_turn(&self, poses: &[u8], t: usize) -> Option<Vec<u8>> {
        let mut state = PoseState {
            poses: poses.to_vec(),
        };
        state.turn(&self.puzzle, &self.turns[t]).ok()?;
        Some(state.poses)
    }

    /// Whether nothing lies across a cut: no turn of one layer is refused for that.
    fn open(&self, poses: &[u8]) -> bool {
        let state = PoseState {
            poses: poses.to_vec(),
        };
        self.puzzle.axes.iter().enumerate().all(|(axis, a)| {
            (0..a.layer_count()).all(|layer| {
                let turn = Turn {
                    axis,
                    layers: layer..=layer,
                    amount: 1,
                };
                !matches!(
                    state.turn_pieces(&self.puzzle, &turn),
                    Err(b) if matches!(b.why, Why::Across)
                )
            })
        })
    }

    /// A turn as axis, layers and amount.
    fn name(&self, t: usize) -> String {
        let turn = &self.turns[t];
        format!(
            "{}[{}..{}]×{}",
            self.puzzle.axes[turn.axis].name,
            turn.layers.start(),
            turn.layers.end(),
            turn.amount
        )
    }
}

/// Walks the puzzle, finds its free turns, and sorts every other possible turn by the shape it
/// leads to.
fn measure(lab: &Lab, options: &Options) {
    let started = Instant::now();
    let p = &lab.puzzle;
    let count = lab.turns.len();
    println!("\n{}: {} pieces, {count} turns", p.name, p.pieces.len());

    // The walks: at every state, every turn tried.
    let mut refused = vec![0u32; count];
    let mut states: Vec<Visited> = Vec::new();
    let mut seen = HashSet::new();
    for walk in 0..options.walks {
        let mut rng = Rng::new(1000 + walk as u64);
        let mut poses = PoseState::solved(p).poses;
        for _ in 0..options.length {
            let next: Vec<Option<Vec<u8>>> = (0..count)
                .map(|t| {
                    lab.try_turn(&poses, t)
                        .filter(|n| !options.open || lab.open(n))
                })
                .collect();
            for (t, n) in next.iter().enumerate() {
                refused[t] += u32::from(n.is_none());
            }
            let possible: Vec<usize> = (0..count).filter(|&t| next[t].is_some()).collect();
            if possible.is_empty() {
                break;
            }
            let following = next[possible[rng.below(possible.len())]]
                .clone()
                .expect("possible");
            if seen.insert(lab.shape(&poses)) {
                states.push((poses, next));
            }
            poses = following;
        }
    }
    let free: Vec<usize> = (0..count).filter(|&t| refused[t] == 0).collect();
    println!(
        "  {} shapes visited; free turns: {} of {count}",
        states.len(),
        free.len()
    );
    for (axis, a) in p.axes.iter().enumerate() {
        let mut blocks: Vec<(usize, usize, Vec<u32>)> = Vec::new();
        for turn in free.iter().map(|&t| &lab.turns[t]) {
            if turn.axis != axis {
                continue;
            }
            let (low, high) = (*turn.layers.start(), *turn.layers.end());
            match blocks.iter_mut().find(|b| (b.0, b.1) == (low, high)) {
                Some(b) => b.2.push(turn.amount),
                None => blocks.push((low, high, vec![turn.amount])),
            }
        }
        let text: Vec<String> = blocks
            .iter()
            .map(|(low, high, amounts)| format!("{low}..{high}:{amounts:?}"))
            .collect();
        println!(
            "    {} ({} layers): {}",
            a.name,
            a.layer_count(),
            text.join("  ")
        );
    }

    // Every possible turn that is not free: where does it lead?
    let is_free: Vec<bool> = refused.iter().map(|&r| r == 0).collect();
    let (mut same, mut one, mut two, mut beyond, mut unsorted) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut strays: HashMap<usize, u32> = HashMap::new();
    let mut deep_left = options.deep;
    for (poses, next) in &states {
        let here = lab.shape(poses);
        let ring1: HashSet<u128> = free
            .iter()
            .map(|&t| lab.shape(next[t].as_ref().expect("a free turn")))
            .collect();
        let mut ring2: Option<HashSet<u128>> = None;
        for t in (0..count).filter(|&t| !is_free[t]) {
            let Some(after) = &next[t] else { continue };
            let key = lab.shape(after);
            if key == here {
                same += 1;
                continue;
            }
            if ring1.contains(&key) {
                one += 1;
                continue;
            }
            if ring2.is_none() && deep_left > 0 {
                deep_left -= 1;
                let mut set = HashSet::new();
                for &a in &free {
                    let mid = next[a].as_ref().expect("a free turn");
                    for &b in &free {
                        // In an open walk a free turn can still lead out of the open states.
                        if let Some(end) = lab.try_turn(mid, b) {
                            set.insert(lab.shape(&end));
                        }
                    }
                }
                ring2 = Some(set);
            }
            match &ring2 {
                Some(set) if set.contains(&key) => two += 1,
                Some(_) => {
                    beyond += 1;
                    *strays.entry(t).or_default() += 1;
                }
                None => unsorted += 1,
            }
        }
    }
    println!(
        "  other possible turns: shape unchanged {same}, as one free turn {one}, as two {two}, \
         none of these {beyond}, not looked at two deep {unsorted}"
    );
    let mut strays: Vec<(usize, u32)> = strays.into_iter().collect();
    strays.sort_by_key(|&(t, n)| (std::cmp::Reverse(n), t));
    for (t, n) in strays.iter().take(8) {
        println!("    none of these: {} ({n} times)", lab.name(*t));
    }
    println!("  {:.1?}", started.elapsed());
}

/// Reads the options and the puzzles from the command line and measures each puzzle in turn.
fn main() {
    let number = |name: &str, default: usize| {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let mut options = Options {
        walks: number("WALKS", 20),
        length: number("LENGTH", 60),
        deep: number("DEEP", 40),
        open: false,
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let definition = match args[i].as_str() {
            "--open" => {
                options.open = true;
                i += 1;
                continue;
            }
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
        let puzzle = compile(&definition).expect("a generator's definition compiles");
        measure(&Lab::new(puzzle), &options);
    }
}
