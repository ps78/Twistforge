//! Spike: the shape graph of a jamming or bandaged puzzle, and the group its loops generate
//! ([docs/m4-plan.md](../../../docs/m4-plan.md), "Spike: the shape graph", has the question and the
//! measurements).
//!
//! The idea under test: which turns are legal depends only on the puzzle's **shape** (where each
//! piece is, which of its faces carry stickers, which pieces are fused), never on its colours.
//! Then the states split into shape × colouring:
//!
//! - the **shape graph** S: one node per shape, one edge per legal turn;
//! - at the home shape, every sequence that leaves it and comes back acts as a fixed permutation
//!   of the home stickers. These **loops** generate a group G*, and by Schreier's lemma the loops
//!   closed by the edges outside a spanning tree of S generate all of it.
//!
//! So a solver could restore the shape by search in S, then solve the colours in G* with the
//! commutator solver. This spike measures |S|, |G*| and the time each takes, checks the claim on
//! random states, and, where it is small enough, counts every state outright to compare with
//! |S| × |G*|.
//!
//! Bandages are applied here, outside the engine: the puzzle is compiled with every cell a piece
//! (`jamming`), and a turn is refused if it moves only part of a fused group. That handles any
//! group, the L of an edge and its two centres included, which the definition's convex regions
//! cannot.
//!
//! ```text
//! cargo run --release -p twistforge-core --example shape_graph -- cube
//! cargo run --release -p twistforge-core --example shape_graph -- cuboid 2 2 4 [--cap N] [--full N]
//! cargo run --release -p twistforge-core --example shape_graph -- bandaged [--list]
//! ```

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cube::cube;
use twistforge_core::cuboid::cuboid;
use twistforge_core::geometry::Vec3;
use twistforge_core::group::{DEFAULT_CONFIRMATIONS, DEFAULT_SEED, Perm, StabiliserChain};
use twistforge_core::jam::{Matrix, PoseState};
use twistforge_core::notation::Turn;
use twistforge_core::rng::Rng;

/// A sticker or place that does not exist in the home shape.
const NONE: u16 = u16::MAX;

/// How the spike was asked to run.
struct Options {
    /// The most nodes of S to search before giving up.
    cap: usize,
    /// The most states to count outright for the cross-check; 0 skips it.
    full: usize,
    /// Random states on which the claim is checked.
    samples: usize,
    /// Only this bandaged class, if given.
    only: Option<usize>,
}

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

/// A 128-bit hash of a word list: two independent 64-bit hashes, so that a collision among a few
/// million shapes is out of the question for a spike.
fn hash128(words: &[u32]) -> u128 {
    let mut a = DefaultHasher::new();
    words.hash(&mut a);
    let mut b = DefaultHasher::new();
    0x9e37_79b9_u32.hash(&mut b);
    words.hash(&mut b);
    (u128::from(a.finish()) << 64) | u128::from(b.finish())
}

/// A puzzle as the spike searches it: compiled with every cell a piece, plus fused groups.
struct Spike {
    /// A name for the report.
    name: String,
    /// The compiled puzzle; it must jam.
    puzzle: CompiledPuzzle,
    /// Groups of pieces that move as one, each piece in exactly one (a free piece alone).
    units: Vec<Vec<usize>>,
    /// Whether any unit has more than one piece.
    bandaged: bool,
    /// Every turn searched: each block of layers short of a whole axis, by every amount.
    turns: Vec<Turn>,
    /// How many poses the axes generate.
    pose_count: usize,
    /// `compose[a][b]`: rotation `b`, then `a`.
    compose: Vec<Vec<u8>>,
    /// The inverse of each pose.
    inverse: Vec<u8>,
    /// Per piece and pose, which placement that is: two pieces get the same id exactly when
    /// they occupy the same cell with stickers and bare faces in the same places.
    placement: Vec<u32>,
    /// Per sticker and pose, the home sticker whose place it then occupies, or [`NONE`].
    sticker_home: Vec<u16>,
    /// Per sticker and pose, an id of the place it then occupies (for counting states).
    sticker_place: Vec<u32>,
}

impl Spike {
    /// Prepares a compiled jamming puzzle with the given fused groups (pieces not named stay
    /// free).
    fn new(name: String, puzzle: CompiledPuzzle, fused: &[Vec<usize>]) -> Self {
        let jam = puzzle.jamming.as_ref().expect("a jamming puzzle");
        let pose_count = jam.poses.len();
        let n = puzzle.pieces.len();
        let mut in_group = vec![false; n];
        let mut units: Vec<Vec<usize>> = Vec::new();
        for group in fused {
            for &p in group {
                assert!(!in_group[p], "piece {p} is fused twice");
                in_group[p] = true;
            }
            units.push(group.clone());
        }
        units.extend((0..n).filter(|&p| !in_group[p]).map(|p| vec![p]));
        let bandaged = units.iter().any(|u| u.len() > 1);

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
        let mut placement = Vec::with_capacity(n * pose_count);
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

        let home: HashMap<[i64; 3], u16> = puzzle
            .stickers
            .iter()
            .enumerate()
            .map(|(i, s)| (quantise(arr(s.centroid)), i as u16))
            .collect();
        let mut places: HashMap<[i64; 3], u32> = HashMap::new();
        let mut sticker_home = Vec::with_capacity(puzzle.stickers.len() * pose_count);
        let mut sticker_place = Vec::with_capacity(puzzle.stickers.len() * pose_count);
        for s in &puzzle.stickers {
            for m in &jam.poses {
                let at = quantise(apply(m, arr(s.centroid)));
                sticker_home.push(home.get(&at).copied().unwrap_or(NONE));
                let next = places.len() as u32;
                sticker_place.push(*places.entry(at).or_insert(next));
            }
        }

        Self {
            name,
            compose: jam.compose.clone(),
            inverse: jam.inverse.clone(),
            puzzle,
            units,
            bandaged,
            turns,
            pose_count,
            placement,
            sticker_home,
            sticker_place,
        }
    }

    /// The placement id of `piece` in `pose`.
    fn place(&self, piece: usize, pose: u8) -> u32 {
        self.placement[piece * self.pose_count + pose as usize]
    }

    /// The shape of a state: every unit's placements, without saying which unit is where.
    fn shape(&self, poses: &[u8]) -> u128 {
        let mut units: Vec<Vec<u32>> = self
            .units
            .iter()
            .map(|u| {
                let mut v: Vec<u32> = u.iter().map(|&p| self.place(p, poses[p])).collect();
                v.sort_unstable();
                v
            })
            .collect();
        units.sort_unstable();
        let mut flat = Vec::with_capacity(poses.len() + units.len());
        for u in units {
            flat.extend(u);
            flat.push(u32::MAX);
        }
        hash128(&flat)
    }

    /// The shape up to a turn of the whole puzzle: the least over every rotation.
    fn shape_up_to_rotation(&self, poses: &[u8]) -> u128 {
        (0..self.pose_count)
            .map(|r| {
                let turned: Vec<u8> = poses.iter().map(|&q| self.compose[r][q as usize]).collect();
                self.shape(&turned)
            })
            .min()
            .expect("at least the identity")
    }

    /// The state after turn `t`, if it is legal: not blocked by the engine's rules, and moving
    /// every fused group wholly or not at all.
    fn try_turn(&self, poses: &[u8], t: usize) -> Option<Vec<u8>> {
        let turn = &self.turns[t];
        let mut state = PoseState {
            poses: poses.to_vec(),
        };
        if self.bandaged {
            let moved = state.turn_pieces(&self.puzzle, turn).ok()?;
            let mut inside = vec![false; poses.len()];
            for p in moved {
                inside[p] = true;
            }
            for u in self.units.iter().filter(|u| u.len() > 1) {
                let count = u.iter().filter(|&&p| inside[p]).count();
                if count != 0 && count != u.len() {
                    return None;
                }
            }
        }
        state.turn(&self.puzzle, turn).ok()?;
        Some(state.poses)
    }

    /// The legal turns from a state, with the shape each leads to.
    fn moves(&self, poses: &[u8]) -> Vec<(usize, u128)> {
        (0..self.turns.len())
            .filter_map(|t| self.try_turn(poses, t).map(|next| (t, self.shape(&next))))
            .collect()
    }

    /// A state as what shows: the place of every sticker.
    fn look(&self, poses: &[u8]) -> u128 {
        let words: Vec<u32> = self
            .puzzle
            .stickers
            .iter()
            .enumerate()
            .map(|(s, st)| self.sticker_place[s * self.pose_count + poses[st.piece] as usize])
            .collect();
        hash128(&words)
    }
}

/// The shape graph, as far as it was searched.
struct Graph {
    /// One state with each shape, by node.
    reps: Vec<Vec<u8>>,
    /// Node by shape.
    index: HashMap<u128, u32>,
    /// The tree edge each node was reached by: parent node and turn.
    parent: Vec<(u32, u32)>,
    /// Nodes first reached at each depth.
    levels: Vec<usize>,
    /// Legal turns counted (both directions, self-loops included).
    edges: u64,
    /// Whether the search ran to the end rather than stopping at the cap.
    complete: bool,
}

/// Runs `work` on each chunk of `items` on every core and returns the results in order.
fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&[T]) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let size = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(size)
            .map(|chunk| scope.spawn(|| work(chunk)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a worker"))
            .collect()
    })
}

/// Breadth-first search of the shape graph from home, level by level, up to `cap` nodes.
fn search(spike: &Spike, cap: usize) -> Graph {
    let home = PoseState::solved(&spike.puzzle).poses;
    let mut graph = Graph {
        index: HashMap::from([(spike.shape(&home), 0)]),
        reps: vec![home],
        parent: vec![(u32::MAX, u32::MAX)],
        levels: vec![1],
        edges: 0,
        complete: true,
    };
    let mut start = 0;
    while start < graph.reps.len() {
        let end = graph.reps.len();
        let frontier: Vec<u32> = (start as u32..end as u32).collect();
        let found = parallel(&frontier, |chunk| {
            let mut out = Vec::new();
            let mut edges = 0u64;
            for &u in chunk {
                for t in 0..spike.turns.len() {
                    if let Some(next) = spike.try_turn(&graph.reps[u as usize], t) {
                        edges += 1;
                        let key = spike.shape(&next);
                        if !graph.index.contains_key(&key) {
                            out.push((u, t as u32, key, next));
                        }
                    }
                }
            }
            (edges, out)
        });
        let mut new = 0;
        for (edges, out) in found {
            graph.edges += edges;
            for (u, t, key, next) in out {
                if graph.index.contains_key(&key) {
                    continue;
                }
                graph.index.insert(key, graph.reps.len() as u32);
                graph.reps.push(next);
                graph.parent.push((u, t));
                new += 1;
            }
        }
        if new > 0 {
            graph.levels.push(new);
        }
        start = end;
        if graph.reps.len() > cap {
            graph.complete = false;
            break;
        }
    }
    graph
}

/// What the loops at home generate.
struct Loops {
    /// The group they generate.
    chain: StabiliserChain,
    /// Distinct loop permutations looked at.
    distinct: usize,
    /// Of those, how many were needed as generators.
    kept: usize,
    /// Edges whose end state could not be matched to its node's representative piece by piece:
    /// each would disprove the claim that the shape decides everything.
    mismatches: usize,
}

/// The permutation of home stickers made by the loop that goes home → `u` along the tree, takes
/// turn `t` to `next` (a state with shape `v`), and comes back along the tree from `v`.
///
/// The path from home to `v` treats a piece by where it is, never by which it is. So `next` is
/// that path applied to some home-shaped state `g`: a piece that `g` puts in the slot of piece
/// `a`, turned by `G`, ends where the path takes `a`, turned by `P_v[a] · G`. That gives `G`
/// from `next` and the representative `P_v`.
fn loop_perm(spike: &Spike, rep_v: &[u8], next: &[u8]) -> Option<Perm> {
    let slot: HashMap<u32, usize> = rep_v
        .iter()
        .enumerate()
        .map(|(a, &q)| (spike.place(a, q), a))
        .collect();
    let mut g = vec![0u8; next.len()];
    for (p, &q) in next.iter().enumerate() {
        let a = *slot.get(&spike.place(p, q))?;
        g[p] = spike.compose[spike.inverse[rep_v[a] as usize] as usize][q as usize];
        if spike.place(p, g[p]) != spike.place(a, 0) {
            return None;
        }
    }
    let perm: Perm = spike
        .puzzle
        .stickers
        .iter()
        .enumerate()
        .map(|(s, st)| spike.sticker_home[s * spike.pose_count + g[st.piece] as usize])
        .collect();
    (!perm.contains(&NONE)).then_some(perm)
}

/// The Schreier–Sims chain of a set of generators.
fn chain_of(degree: usize, generators: &[Perm]) -> StabiliserChain {
    let base: Vec<u16> = (0..degree as u16).collect();
    StabiliserChain::build(
        degree,
        generators,
        &base,
        DEFAULT_SEED,
        DEFAULT_CONFIRMATIONS,
        |_| ControlFlow::Continue(()),
    )
    .expect("never cancelled")
}

/// Every loop closed by an edge outside the spanning tree, and the group they generate.
fn loops(spike: &Spike, graph: &Graph) -> Loops {
    let degree = spike.puzzle.stickers.len();
    let mut generators: Vec<Perm> = Vec::new();
    let mut chain = chain_of(degree, &generators);
    let mut seen: HashSet<Perm> = HashSet::new();
    let mut mismatches = 0;
    let nodes: Vec<u32> = (0..graph.reps.len() as u32).collect();
    for block in nodes.chunks(1 << 14) {
        let found = parallel(block, |chunk| {
            let mut out: HashSet<Perm> = HashSet::new();
            let mut bad = 0;
            for &u in chunk {
                for t in 0..spike.turns.len() {
                    let Some(next) = spike.try_turn(&graph.reps[u as usize], t) else {
                        continue;
                    };
                    let v = graph.index[&spike.shape(&next)];
                    if graph.parent[v as usize] == (u, t as u32) {
                        continue;
                    }
                    match loop_perm(spike, &graph.reps[v as usize], &next) {
                        Some(perm) => {
                            out.insert(perm);
                        }
                        None => bad += 1,
                    }
                }
            }
            (bad, out)
        });
        for (bad, out) in found {
            mismatches += bad;
            for perm in out {
                if seen.insert(perm.clone()) && !chain.contains(&perm) {
                    generators.push(perm);
                    chain = chain_of(degree, &generators);
                }
            }
        }
    }
    Loops {
        chain,
        distinct: seen.len(),
        kept: generators.len(),
        mismatches,
    }
}

/// Checks the claim on random states: a state's legal turns, and the shapes they lead to, must
/// be those of its node's representative. Returns states checked and how many disagreed (or
/// were missing from S).
fn check_claim(spike: &Spike, graph: &Graph, samples: usize) -> (usize, usize) {
    let mut rng = Rng::new(7);
    let mut poses = PoseState::solved(&spike.puzzle).poses;
    let mut bad = 0;
    let mut checked = 0;
    let mut steps = 0;
    while checked < samples && steps < samples * 200 {
        steps += 1;
        let t = rng.below(spike.turns.len());
        let Some(next) = spike.try_turn(&poses, t) else {
            continue;
        };
        poses = next;
        if steps % 7 != 0 {
            continue;
        }
        checked += 1;
        match graph.index.get(&spike.shape(&poses)) {
            Some(&v) => {
                if spike.moves(&poses) != spike.moves(&graph.reps[v as usize]) {
                    bad += 1;
                }
            }
            None => bad += 1,
        }
    }
    (checked, bad)
}

/// Counts every state outright, by what shows, up to `cap`; `None` past it.
fn count_states(spike: &Spike, cap: usize) -> Option<u64> {
    let home = PoseState::solved(&spike.puzzle).poses;
    let mut seen: HashSet<u128> = HashSet::from([spike.look(&home)]);
    let mut frontier = vec![home];
    while !frontier.is_empty() {
        let found = parallel(&frontier, |chunk| {
            let mut out = Vec::new();
            for poses in chunk {
                for t in 0..spike.turns.len() {
                    if let Some(next) = spike.try_turn(poses, t) {
                        out.push((spike.look(&next), next));
                    }
                }
            }
            out
        });
        frontier = Vec::new();
        for out in found {
            for (key, next) in out {
                if seen.insert(key) {
                    frontier.push(next);
                }
            }
        }
        if seen.len() > cap {
            return None;
        }
    }
    Some(seen.len() as u64)
}

/// Measures one puzzle and prints a report.
fn measure(spike: &Spike, options: &Options) {
    println!("## {}", spike.name);
    println!(
        "pieces {}, units {}, turns searched {}, poses {}, stickers {}",
        spike.puzzle.pieces.len(),
        spike.units.len(),
        spike.turns.len(),
        spike.pose_count,
        spike.puzzle.stickers.len()
    );
    let clock = Instant::now();
    let graph = search(spike, options.cap);
    let searched = clock.elapsed();
    let home_up_to = spike.shape_up_to_rotation(&graph.reps[0]);
    let classes: HashSet<u128> = graph
        .reps
        .iter()
        .map(|r| spike.shape_up_to_rotation(r))
        .collect();
    let home_shaped = graph
        .reps
        .iter()
        .filter(|r| spike.shape_up_to_rotation(r) == home_up_to)
        .count();
    println!(
        "S: {}{} nodes ({} up to rotation, {} home-shaped in some rotation), {} legal turns, \
         depth {}, {:.2?}",
        if graph.complete { "" } else { "≥ " },
        graph.reps.len(),
        classes.len(),
        home_shaped,
        graph.edges,
        graph.levels.len() - 1,
        searched
    );
    println!("S by depth: {:?}", graph.levels);
    let at_home = spike.moves(&graph.reps[0]).len();
    println!("legal turns at home: {at_home}");
    if !graph.complete {
        println!("S incomplete: no loops, no claim check\n");
        return;
    }
    let clock = Instant::now();
    let found = loops(spike, &graph);
    let order = found.chain.order();
    println!(
        "G*: order {order}, {} generators kept of {} distinct loops, {} mismatches, {:.2?}",
        found.kept,
        found.distinct,
        found.mismatches,
        clock.elapsed()
    );
    let total = order.mul_small(graph.reps.len() as u32);
    println!("|S| × |G*| = {total}");
    let clock = Instant::now();
    let (checked, bad) = check_claim(spike, &graph, options.samples);
    println!(
        "claim: {bad} of {checked} random states disagree with their node, {:.2?}",
        clock.elapsed()
    );
    if options.full > 0 {
        let clock = Instant::now();
        match count_states(spike, options.full) {
            Some(n) => println!("counted outright: {n} states, {:.2?}", clock.elapsed()),
            None => println!("counted outright: more than {}", options.full),
        }
    }
    println!();
}

/// Where a 3×3×3 piece sits, as -1, 0, 1 per axis (x to R, y to U, z to F).
fn cell(puzzle: &CompiledPuzzle, piece: usize) -> [i32; 3] {
    let mut sum = [0.0; 3];
    let mut count = 0.0;
    for f in &puzzle.pieces[piece].cell {
        for v in &f.polygon.vertices {
            let v = arr(*v);
            for i in 0..3 {
                sum[i] += v[i];
            }
            count += 1.0;
        }
    }
    sum.map(|s| (s / count * 1.5).round() as i32)
}

/// A 3×3×3 position by its face letters, such as `UFR`, `UF` or `U`.
fn position_name(c: [i32; 3]) -> String {
    let mut out = String::new();
    for (axis, plus, minus) in [(1, 'U', 'D'), (2, 'F', 'B'), (0, 'R', 'L')] {
        match c[axis] {
            1 => out.push(plus),
            -1 => out.push(minus),
            _ => {}
        }
    }
    if out.is_empty() { "core".into() } else { out }
}

/// A bandaging as a canonical list of groups of positions.
type Bandaging = Vec<Vec<[i32; 3]>>;

/// The bandaging with every position's coordinates permuted by `perm`, in canonical order.
fn permuted(b: &Bandaging, perm: [usize; 3]) -> Bandaging {
    let mut out: Bandaging = b
        .iter()
        .map(|g| {
            let mut g: Vec<[i32; 3]> = g.iter().map(|c| perm.map(|i| c[i])).collect();
            g.sort_unstable();
            g
        })
        .collect();
    out.sort_unstable();
    out
}

/// Every bandaged 3×3×3 of the owner's kind: the `UFR` corner free, one edge fused with its two
/// centres, every other visible piece fused to exactly one neighbour, and at home exactly the
/// `U`, `F` and `R` faces turn. Found by trying every such fusing, not by reasoning, so the
/// reasoning in the write-up can be checked against it.
fn owner_bandagings(puzzle: &CompiledPuzzle, spike: &Spike) -> Vec<Bandaging> {
    let visible: Vec<usize> = (0..puzzle.pieces.len())
        .filter(|&p| !puzzle.pieces[p].stickers.is_empty())
        .collect();
    let at: Vec<[i32; 3]> = (0..puzzle.pieces.len()).map(|p| cell(puzzle, p)).collect();
    let nonzero = |c: [i32; 3]| c.iter().filter(|&&x| x != 0).count();
    let touch = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>() == 1;
    let free = *visible
        .iter()
        .find(|&&p| at[p] == [1, 1, 1])
        .expect("the UFR corner");

    let mut found: Vec<Vec<Vec<usize>>> = Vec::new();
    for &edge in visible.iter().filter(|&&p| nonzero(at[p]) == 2) {
        let centres: Vec<usize> = visible
            .iter()
            .copied()
            .filter(|&p| nonzero(at[p]) == 1 && touch(at[p], at[edge]))
            .collect();
        let triple = vec![edge, centres[0], centres[1]];
        let rest: Vec<usize> = visible
            .iter()
            .copied()
            .filter(|p| *p != free && !triple.contains(p))
            .collect();
        let mut pairs = Vec::new();
        matchings(
            &rest,
            &at,
            &mut vec![false; rest.len()],
            &mut pairs,
            &mut |pairs| {
                let mut groups = vec![triple.clone()];
                groups.extend(pairs.iter().map(|&(a, b)| vec![a, b]));
                found.push(groups);
            },
        );
    }
    println!(
        "fusings with one free corner, one edge+centres triple, the rest in pairs: {}",
        found.len()
    );

    // The R, U and F layers, and the rest of the puzzle beyond each: turning the rest is the same
    // motion seen from the other side, so it is free exactly when the face is.
    let expected: Vec<usize> = (0..spike.turns.len())
        .filter(|&t| {
            let layers = &spike.turns[t].layers;
            (*layers.start(), *layers.end()) == (0, 0) || (*layers.start(), *layers.end()) == (1, 2)
        })
        .collect();
    let mut kept: Vec<Bandaging> = Vec::new();
    for groups in found {
        let test = Spike::new(String::new(), puzzle.clone(), &groups);
        let home = PoseState::solved(puzzle).poses;
        let legal: Vec<usize> = (0..test.turns.len())
            .filter(|&t| test.try_turn(&home, t).is_some())
            .collect();
        if legal == expected {
            let b: Bandaging = groups
                .iter()
                .map(|g| g.iter().map(|&p| at[p]).collect())
                .collect();
            kept.push(permuted(&b, [0, 1, 2]));
        }
    }
    println!("of which exactly U, F and R turn at home: {}", kept.len());
    kept
}

/// Calls `found` with every way of pairing all of `cells` into touching pairs.
fn matchings(
    cells: &[usize],
    at: &[[i32; 3]],
    used: &mut Vec<bool>,
    pairs: &mut Vec<(usize, usize)>,
    found: &mut impl FnMut(&[(usize, usize)]),
) {
    let Some(i) = used.iter().position(|&u| !u) else {
        found(pairs);
        return;
    };
    used[i] = true;
    for j in i + 1..cells.len() {
        let (a, b) = (at[cells[i]], at[cells[j]]);
        if !used[j] && (0..3).map(|k| (a[k] - b[k]).abs()).sum::<i32>() == 1 {
            used[j] = true;
            pairs.push((cells[i], cells[j]));
            matchings(cells, at, used, pairs, found);
            pairs.pop();
            used[j] = false;
        }
    }
    used[i] = false;
}

/// Names a bandaging's groups, such as `UFL+UF`.
fn bandaging_name(b: &Bandaging) -> String {
    let mut names: Vec<String> = b
        .iter()
        .map(|g| {
            let mut g = g.clone();
            g.sort_by_key(|c| std::cmp::Reverse(c.iter().filter(|&&x| x != 0).count()));
            g.iter()
                .map(|&c| position_name(c))
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect();
    names.sort();
    names.join(" ")
}

/// The 3×3×3 compiled with every cell a piece, so that pieces can be fused.
fn jamming_cube() -> CompiledPuzzle {
    let mut definition = cube(3).expect("the 3×3×3");
    definition.jamming = true;
    compile(&definition).expect("compiles")
}

/// Runs the spike on the owner's kind of bandaged 3×3×3: every fusing, grouped by the three
/// turns about the free corner (and mirror images marked), each class measured once.
fn bandaged(options: &Options, list_only: bool) {
    let puzzle = jamming_cube();
    let plain = Spike::new(String::new(), puzzle.clone(), &[]);
    let all = owner_bandagings(&puzzle, &plain);
    let rotations = [[0, 1, 2], [1, 2, 0], [2, 0, 1]];
    let mirrors = [[0, 2, 1], [2, 1, 0], [1, 0, 2]];
    let mut classes: BTreeMap<Bandaging, usize> = BTreeMap::new();
    for b in &all {
        let canonical = rotations
            .iter()
            .map(|&r| permuted(b, r))
            .min()
            .expect("three");
        *classes.entry(canonical).or_default() += 1;
    }
    let mirror_of = |b: &Bandaging| {
        mirrors
            .iter()
            .flat_map(|&m| rotations.iter().map(move |&r| permuted(&permuted(b, m), r)))
            .min()
            .expect("nine")
    };
    println!(
        "classes up to turns about the free corner: {}\n",
        classes.len()
    );
    let keys: Vec<Bandaging> = classes.keys().cloned().collect();
    for (i, b) in keys.iter().enumerate() {
        let mirror = mirror_of(b);
        let partner = keys.iter().position(|k| *k == mirror);
        println!(
            "[{i}] {}{}",
            bandaging_name(b),
            match partner {
                Some(j) if j == i => " (its own mirror image)".to_owned(),
                Some(j) => format!(" (mirror image of [{j}])"),
                None => String::new(),
            }
        );
    }
    println!();
    if list_only {
        return;
    }
    let at: Vec<[i32; 3]> = (0..puzzle.pieces.len()).map(|p| cell(&puzzle, p)).collect();
    for (i, b) in keys.iter().enumerate() {
        if options.only.is_some_and(|only| only != i) {
            continue;
        }
        let groups: Vec<Vec<usize>> = b
            .iter()
            .map(|g| {
                g.iter()
                    .map(|c| at.iter().position(|a| a == c).expect("a piece there"))
                    .collect()
            })
            .collect();
        let spike = Spike::new(format!("bandaged [{i}]"), puzzle.clone(), &groups);
        measure(&spike, options);
    }
}

/// Reads the command line and runs.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str, default: usize| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .map_or(default, |v| v.parse().expect("a number"))
    };
    let options = Options {
        cap: flag("--cap", 2_000_000),
        full: flag("--full", 0),
        samples: flag("--samples", 2_000),
        only: args
            .iter()
            .position(|a| a == "--only")
            .map(|i| args[i + 1].parse().expect("a class")),
    };
    match args.first().map(String::as_str) {
        Some("cube") => {
            let spike = Spike::new("3×3×3 (sanity)".into(), jamming_cube(), &[]);
            measure(&spike, &options);
        }
        Some("cuboid") => {
            let side = |i: usize| args[i].parse::<u32>().expect("a side");
            let (x, y, z) = (side(1), side(2), side(3));
            let puzzle = compile(&cuboid(x, y, z).expect("a cuboid")).expect("compiles");
            let spike = Spike::new(format!("{x}×{y}×{z}"), puzzle, &[]);
            measure(&spike, &options);
        }
        Some("bandaged") => bandaged(&options, args.iter().any(|a| a == "--list")),
        _ => eprintln!(
            "usage: shape_graph cube | cuboid X Y Z | bandaged [--list] [--cap N] [--full N] [--samples N]"
        ),
    }
}
