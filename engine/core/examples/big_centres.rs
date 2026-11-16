//! Spike: the centres of the 6×6×6 and up, orbit by orbit, measured
//! ([docs/m3-plan.md](../../../docs/m3-plan.md), "Plan: true N×N reduction", Order, step 3, has
//! the question and the measurements).
//!
//! The idea under test: a big cube's centre orbits (24 places each) are too many for one joint
//! search, so they are solved **ring by ring, innermost first**. A ring is the orbits whose
//! places lie nearest the face's rim at the same depth; the turns of a ring's search are the
//! outer blocks no deeper than the ring, which move no deeper ring off its face, so a ring once
//! solved stays solved. Within a ring the orbits are solved one after another, each search
//! bringing the orbits before it back to their goal (their tables are part of the bound), or all
//! at once (`JOINT=1`).
//!
//! Each ring goes through the three phases of the 4×4×4's plan, each an exact table per orbit
//! over which places hold which colours:
//!
//! 1. the `y` colours onto the `y` axis, any turn (C(24, 8) sets);
//! 2. the `x` colours onto the `x` axis, with turns that keep phase 1: the faces, `y`'s blocks,
//!    wide half turns of `x` and `z`;
//! 3. every face its own colour, with the faces and wide half turns (C(24, 12) sets, of which
//!    the turns reach a part).
//!
//! The frame is not chosen: every colour goes to its home face, which on an even cube is one of
//! 24 ends a solver could pick, so lengths here are an upper bound for that.
//!
//! ```text
//! cargo run --release -p twistforge-core --example big_centres -- 6 7
//! SCRAMBLES=20 BUDGET=50000000 JOINT=1 cargo run --release -p twistforge-core --example big_centres -- 6
//! ```
//!
//! `SCRAMBLES` (10) is the number of scrambles a size, `BUDGET` (20 000 000) the nodes one
//! search may visit, `JOINT` whether a ring's orbits are searched together, `SUM` whether a search
//! is bounded by the sum of its orbits' distances instead of the largest (then no lower bound:
//! fewer nodes, longer answers). Lengths are in outer block turns (HTM on big cubes).

use std::time::Instant;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cube::cube;
use twistforge_core::notation::Turn;
use twistforge_core::rng::Rng;
use twistforge_core::solve::moves::{TurnMove, block};
use twistforge_core::state::State;

/// "No distance": a set of places the phase's turns cannot bring to the goal.
const NONE: u8 = u8::MAX;
/// The phases.
const PHASES: usize = 3;
/// The deepest one search goes.
const MAX_DEPTH: u32 = 30;
/// The most orbits one search carries.
const WIDTH: usize = 8;

/// `C(n, k)` for `n, k ≤ 24`.
fn binomials() -> [[u32; 25]; 25] {
    let mut t = [[0u32; 25]; 25];
    for n in 0..25 {
        t[n][0] = 1;
        for k in 1..=n {
            t[n][k] = t[n - 1][k - 1] + if k < n { t[n - 1][k] } else { 0 };
        }
    }
    t
}

/// The rank of a set of places among sets of its size (the combinatorial number system).
fn rank(binom: &[[u32; 25]; 25], mut mask: u32) -> usize {
    let mut r = 0;
    let mut k = 0;
    while mask != 0 {
        let i = mask.trailing_zeros() as usize;
        k += 1;
        r += binom[i][k];
        mask &= mask - 1;
    }
    r as usize
}

/// A permutation of 24 places applied to sets of them, a byte at a time.
struct Lut(Box<[[u32; 256]; 3]>);

impl Lut {
    /// The table of `targets`: the content of place `p` goes to `targets[p]`.
    fn new(targets: &[u32]) -> Self {
        let mut lut = Box::new([[0u32; 256]; 3]);
        for (byte, table) in lut.iter_mut().enumerate() {
            for (value, out) in table.iter_mut().enumerate() {
                for bit in 0..8 {
                    if value & (1 << bit) != 0 {
                        *out |= 1 << targets[byte * 8 + bit];
                    }
                }
            }
        }
        Self(lut)
    }

    /// `mask` with every place moved.
    fn apply(&self, mask: u32) -> u32 {
        self.0[0][(mask & 255) as usize]
            | self.0[1][((mask >> 8) & 255) as usize]
            | self.0[2][((mask >> 16) & 255) as usize]
    }
}

/// One outer block turn and what it does to each centre orbit.
struct Move {
    /// The turn on the cube.
    turn: Turn,
    /// Its axis.
    axis: usize,
    /// Which of the axis's blocks it turns: moves of one axis commute, so a search takes them
    /// in this order, each block once.
    block: usize,
    /// How many layers it turns.
    depth: usize,
    /// Its amount, in quarter turns.
    amount: u32,
    /// Per centre orbit, the turn on sets of places.
    luts: Vec<Lut>,
}

/// One centre orbit: 24 places, four to a face.
struct Centres {
    /// Its index among the puzzle's orbits.
    orbit: usize,
    /// The shallowest block that moves it off a face: its ring.
    ring: usize,
    /// Each place's face.
    face: Vec<usize>,
    /// Each phase's goal: the places of the `y` axis, of the `x` axis, and of each axis's
    /// first face.
    goals: [u32; PHASES],
    /// Each phase's distances, by the rank of the set.
    tables: [Vec<u8>; PHASES],
}

/// A cube with its centre orbits, the turns and the tables.
struct Model {
    /// The compiled cube.
    puzzle: CompiledPuzzle,
    /// The centre orbits, by ring, deepest first.
    centres: Vec<Centres>,
    /// Every outer block turn.
    moves: Vec<Move>,
    /// Binomials for [`rank`].
    binom: [[u32; 25]; 25],
}

/// Whether a phase may make a move, among those no deeper than the ring.
fn allowed(phase: usize, m: &Move) -> bool {
    match phase {
        0 => true,
        1 => m.depth == 1 || m.axis == 1 || m.amount == 2,
        _ => m.depth == 1 || m.amount == 2,
    }
}

impl Model {
    /// The model of the `n`×`n`×`n` cube, its tables built.
    fn new(n: usize) -> Self {
        let puzzle = compile(&cube(n as u32).expect("a cube size")).expect("the cube compiles");
        let binom = binomials();
        let depths = n / 2;
        // Every outer block turn, from either end of each axis.
        let mut turns = Vec::new();
        for axis in 0..3 {
            for end in 0..2 {
                for depth in 1..=depths {
                    for amount in 1..=3 {
                        let layers = if end == 0 {
                            0..=depth - 1
                        } else {
                            n - depth..=n - 1
                        };
                        turns.push((axis, end * depths + depth - 1, depth, amount, layers));
                    }
                }
            }
        }
        let orbits: Vec<usize> = (0..puzzle.orbits.len())
            .filter(|&o| {
                puzzle.orbits[o].pieces.len() == 24 && puzzle.orbits[o].stickers_per_piece == 1
            })
            .collect();
        let effects: Vec<TurnMove> = turns
            .iter()
            .map(|t| TurnMove::new(&puzzle, block(t.0, t.4.clone(), t.3)))
            .collect();
        let moves: Vec<Move> = turns
            .iter()
            .zip(&effects)
            .map(|(t, e)| Move {
                turn: e.turn.clone(),
                axis: t.0,
                block: t.1,
                depth: t.2,
                amount: t.3,
                luts: orbits
                    .iter()
                    .map(|&o| Lut::new(&e.orbits[o].targets))
                    .collect(),
            })
            .collect();
        let mut centres: Vec<Centres> = orbits
            .iter()
            .enumerate()
            .map(|(c, &o)| {
                let face: Vec<usize> = puzzle.orbits[o]
                    .pieces
                    .iter()
                    .map(|&p| puzzle.stickers[puzzle.pieces[p].stickers[0]].face)
                    .collect();
                // A face's axis and end, from its normal.
                let axis_end = |f: usize| {
                    let normal = puzzle.faces[f].normal;
                    (0..3)
                        .find_map(|a| {
                            let d = puzzle.axes[a].direction;
                            let dot = normal.x * d.x + normal.y * d.y + normal.z * d.z;
                            (dot.abs() > 0.5).then_some((a, usize::from(dot < 0.0)))
                        })
                        .expect("a cube's face lies across an axis")
                };
                let set = |keep: &dyn Fn((usize, usize)) -> bool| -> u32 {
                    (0..24)
                        .filter(|&p| keep(axis_end(face[p])))
                        .map(|p| 1u32 << p)
                        .sum()
                };
                let goals = [
                    set(&|(a, _)| a == 1),
                    set(&|(a, _)| a == 0),
                    set(&|(_, e)| e == 0),
                ];
                let ring = (2..=depths)
                    .find(|&d| {
                        let m = moves
                            .iter()
                            .zip(&effects)
                            .find(|(m, _)| m.depth == d)
                            .expect("a turn of every depth")
                            .1;
                        (0..24).any(|p| face[m.orbits[o].targets[p] as usize] != face[p])
                    })
                    .expect("some block moves a centre off its face");
                let tables = [0, 1, 2].map(|phase| {
                    let list: Vec<usize> = (0..moves.len())
                        .filter(|&m| moves[m].depth <= ring && allowed(phase, &moves[m]))
                        .collect();
                    let k = goals[phase].count_ones() as usize;
                    let mut table = vec![NONE; binom[24][k] as usize];
                    table[rank(&binom, goals[phase])] = 0;
                    let mut frontier = vec![goals[phase]];
                    let mut depth = 0u8;
                    while !frontier.is_empty() {
                        depth += 1;
                        let mut next = Vec::new();
                        for &mask in &frontier {
                            for &m in &list {
                                let to = moves[m].luts[c].apply(mask);
                                let r = rank(&binom, to);
                                if table[r] == NONE {
                                    table[r] = depth;
                                    next.push(to);
                                }
                            }
                        }
                        frontier = next;
                    }
                    table
                });
                Centres {
                    orbit: o,
                    ring,
                    face,
                    goals,
                    tables,
                }
            })
            .collect();
        // The luts are indexed by the orbits' first order: keep each orbit's index with it.
        let mut order: Vec<usize> = (0..centres.len()).collect();
        order.sort_by_key(|&c| std::cmp::Reverse(centres[c].ring));
        let moves = moves
            .into_iter()
            .map(|mut m| {
                let mut luts: Vec<Option<Lut>> = m.luts.drain(..).map(Some).collect();
                m.luts = order
                    .iter()
                    .map(|&c| luts[c].take().expect("each once"))
                    .collect();
                m
            })
            .collect();
        let mut slots: Vec<Option<Centres>> = centres.drain(..).map(Some).collect();
        let centres = order
            .iter()
            .map(|&c| slots[c].take().expect("each once"))
            .collect();
        Self {
            puzzle,
            centres,
            moves,
            binom,
        }
    }
}

/// One search: the orbits it carries, its turns and its count of nodes.
struct Search<'a> {
    /// The cube's model.
    model: &'a Model,
    /// The phase.
    phase: usize,
    /// The orbits carried, the last the one being solved.
    active: &'a [usize],
    /// The turns it may make.
    list: &'a [usize],
    /// Nodes visited.
    nodes: u64,
    /// Where it gives up.
    limit: u64,
    /// Whether the bound is the sum of the orbits' distances (no lower bound, so the answers
    /// are not the shortest) instead of the largest.
    sum: bool,
}

impl Search<'_> {
    /// The bound of a node: the largest of its orbits' distances, or their sum.
    fn bound(&self, node: &[u32; WIDTH]) -> u8 {
        let mut h = 0u8;
        for (i, &c) in self.active.iter().enumerate() {
            let d = self.model.centres[c].tables[self.phase][rank(&self.model.binom, node[i])];
            if d == NONE {
                return NONE;
            }
            h = if self.sum { h + d } else { h.max(d) };
        }
        h
    }

    /// Searches exactly `depth` more turns from `node`, after `last`. `None` when out of nodes.
    fn dfs(
        &mut self,
        node: &[u32; WIDTH],
        depth: u32,
        last: Option<usize>,
        path: &mut Vec<usize>,
    ) -> Option<bool> {
        if depth == 0 {
            return Some(self.bound(node) == 0);
        }
        for &m in self.list {
            let mv = &self.model.moves[m];
            if let Some(l) = last {
                let lm = &self.model.moves[l];
                if lm.axis == mv.axis && mv.block <= lm.block {
                    continue;
                }
            }
            self.nodes += 1;
            if self.nodes > self.limit {
                return None;
            }
            let mut next = [0u32; WIDTH];
            for (i, &c) in self.active.iter().enumerate() {
                next[i] = mv.luts[c].apply(node[i]);
            }
            let h = self.bound(&next);
            if h == NONE || u32::from(h) > depth - 1 {
                continue;
            }
            path.push(m);
            if self.dfs(&next, depth - 1, Some(m), path)? {
                return Some(true);
            }
            path.pop();
        }
        Some(false)
    }
}

/// What one kind of search (a ring, a phase, how many orbits carried) came to over the
/// scrambles.
#[derive(Default, Clone)]
struct Tally {
    /// Searches run.
    runs: u64,
    /// Searches that ran out of nodes or depth.
    failed: u64,
    /// Turns, summed over the searches that finished.
    turns: u64,
    /// The longest.
    longest: usize,
    /// Nodes, summed over all.
    nodes: u64,
    /// The most nodes one took.
    most: u64,
}

/// Measures one size.
fn measure(n: usize, scrambles: usize, budget: u64, joint: bool, sum: bool) {
    let started = Instant::now();
    let model = Model::new(n);
    println!(
        "\n{n}×{n}×{n}: {} centre orbits, {} block turns, tables in {:.1} s",
        model.centres.len(),
        model.moves.len(),
        started.elapsed().as_secs_f64()
    );
    let mut rings: Vec<usize> = model.centres.iter().map(|c| c.ring).collect();
    rings.dedup();
    for (c, centres) in model.centres.iter().enumerate() {
        let stats: Vec<String> = centres
            .tables
            .iter()
            .map(|t| {
                let reached = t.iter().filter(|&&d| d != NONE).count();
                let deepest = t.iter().filter(|&&d| d != NONE).max().expect("the goal");
                format!("{reached} sets, {deepest} deep")
            })
            .collect();
        println!("  orbit {c} (ring {}): {}", centres.ring, stats.join(" | "));
    }
    // Per ring, phase and step.
    let mut tallies: Vec<Vec<Vec<Tally>>> = rings
        .iter()
        .map(|&r| {
            let count = model.centres.iter().filter(|c| c.ring == r).count();
            vec![vec![Tally::default(); count]; PHASES]
        })
        .collect();
    let mut totals = Vec::new();
    let mut unsolved = 0;
    let mut rng = Rng::new(0x5eed + n as u64);
    let solving = Instant::now();
    'scrambles: for _ in 0..scrambles {
        // Each orbit's three sets, and the real state beside them as the oracle.
        let mut sets: Vec<[u32; PHASES]> = model.centres.iter().map(|c| c.goals).collect();
        let mut state = State::solved(&model.puzzle);
        let make = |m: usize, sets: &mut Vec<[u32; PHASES]>, state: &mut State| {
            let mv = &model.moves[m];
            for (c, s) in sets.iter_mut().enumerate() {
                for set in s.iter_mut() {
                    *set = mv.luts[c].apply(*set);
                }
            }
            state.apply_turn(
                &model.puzzle,
                mv.turn.axis,
                mv.turn.layers.clone(),
                mv.turn.amount,
            );
        };
        for _ in 0..20 * n {
            make(rng.below(model.moves.len()), &mut sets, &mut state);
        }
        let mut total = 0;
        for (r, &ring) in rings.iter().enumerate() {
            let members: Vec<usize> = (0..model.centres.len())
                .filter(|&c| model.centres[c].ring == ring)
                .collect();
            for phase in 0..PHASES {
                let list: Vec<usize> = (0..model.moves.len())
                    .filter(|&m| model.moves[m].depth <= ring && allowed(phase, &model.moves[m]))
                    .collect();
                let steps: Vec<usize> = if joint {
                    vec![members.len() - 1]
                } else {
                    (0..members.len()).collect()
                };
                for step in steps {
                    let active = &members[..=step];
                    let mut node = [0u32; WIDTH];
                    for (i, &c) in active.iter().enumerate() {
                        node[i] = sets[c][phase];
                    }
                    let mut search = Search {
                        model: &model,
                        phase,
                        active,
                        list: &list,
                        nodes: 0,
                        limit: budget,
                        sum,
                    };
                    let h = search.bound(&node);
                    let mut path = Vec::new();
                    let mut found = false;
                    if h != NONE {
                        for depth in u32::from(h)..=MAX_DEPTH {
                            match search.dfs(&node, depth, None, &mut path) {
                                Some(true) => {
                                    found = true;
                                    break;
                                }
                                Some(false) => {}
                                None => break,
                            }
                        }
                    }
                    let tally = &mut tallies[r][phase][step];
                    tally.runs += 1;
                    tally.nodes += search.nodes;
                    tally.most = tally.most.max(search.nodes);
                    if !found {
                        tally.failed += 1;
                        unsolved += 1;
                        if h == NONE {
                            println!("  ring {ring}, phase {}: no way to the goal", phase + 1);
                        }
                        continue 'scrambles;
                    }
                    tally.turns += path.len() as u64;
                    tally.longest = tally.longest.max(path.len());
                    total += path.len();
                    for &m in &path {
                        make(m, &mut sets, &mut state);
                    }
                }
            }
        }
        // The oracle: on the real state, every centre shows its face's colour.
        for centres in &model.centres {
            let pieces = &state.orbits[centres.orbit].pieces;
            assert!(
                (0..24).all(|p| centres.face[pieces[p] as usize] == centres.face[p]),
                "the centres are not solved on the real cube"
            );
        }
        totals.push(total);
    }
    for (r, &ring) in rings.iter().enumerate() {
        for (phase, steps) in tallies[r].iter().enumerate() {
            for (step, t) in steps.iter().enumerate() {
                if t.runs == 0 {
                    continue;
                }
                let done = (t.runs - t.failed).max(1);
                println!(
                    "  ring {ring} phase {} orbits {}: {:5.1} turns mean, {:2} at most, {:>10} nodes mean, {:>10} at most, {} of {} failed",
                    phase + 1,
                    step + 1,
                    t.turns as f64 / done as f64,
                    t.longest,
                    t.nodes / t.runs,
                    t.most,
                    t.failed,
                    t.runs
                );
            }
        }
    }
    if !totals.is_empty() {
        println!(
            "  all centres: {:.1} turns mean, {} at most, over {} scrambles ({} not finished), {:.1} s a scramble",
            totals.iter().sum::<usize>() as f64 / totals.len() as f64,
            totals.iter().max().expect("not empty"),
            totals.len(),
            unsolved,
            solving.elapsed().as_secs_f64() / scrambles as f64
        );
    } else {
        println!("  no scramble finished ({unsolved} failed)");
    }
}

/// A number from the environment, or its default.
fn env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Measures the sizes named on the command line (6 and 7 by default).
fn main() {
    let mut sizes: Vec<usize> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    if sizes.is_empty() {
        sizes = vec![6, 7];
    }
    let scrambles = env("SCRAMBLES", 10) as usize;
    let budget = env("BUDGET", 20_000_000);
    let joint = env("JOINT", 0) != 0;
    let sum = env("SUM", 0) != 0;
    for n in sizes {
        measure(n, scrambles, budget, joint, sum);
    }
}
