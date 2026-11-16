//! The generic solver: commutators, for any puzzle whose moves form a group (design.md,
//! "Efficient solver", the generic layer).
//!
//! It solves the puzzle orbit by orbit, the way blindfolded solvers do, with *pure* operations:
//! move sequences that cycle three pieces of one orbit and change nothing else that shows.
//! Nothing here knows the family; everything is found from the compiled moves.
//!
//! **Finding pure 3-cycles.** For moves `A` and `B` whose supports (the positions they change)
//! meet in exactly one position, the commutator `A B A⁻¹ B⁻¹` is a 3-cycle there. The search
//! takes `A = x y x⁻¹` for any two single-layer turns `x`, `y` on different axes and `B` any
//! single-layer turn, which is enough for the corners, edges, wings and every kind of centre of a
//! cube (`[R' D' R, U]`, `[U R' U', 2R]`, `[2R U 2R', 2D]` are of that form). Every candidate is
//! applied and kept only if it really is a pure 3-cycle. Orbits that form leaves empty (every
//! Megaminx's middle edges) get a second search with both halves conjugated. Orbits *carried by
//! the frame*, whose places every move moves as some rotation of the whole puzzle does (a
//! Megaminx's face centres, a Pyraminx's tips), get no search at all.
//!
//! **Covering every 3-cycle.** If `X` is a pure 3-cycle, so is `g X g⁻¹` for every move `g`.
//! A breadth-first search over such conjugates, from all the commutators found, reaches every
//! 3-cycle of an orbit (with every possible twist, where orientation shows), each by its
//! shortest form found. An orbit with no pure 3-cycle at all (an odd cube's middle centres,
//! which only ever turn as a whole) is *rigid*.
//!
//! **Solving.** Pure 3-cycles keep each orbit's permutation parity and orientation sum. So a
//! small breadth-first search first puts the rigid orbits home and makes those invariants
//! right ([`Library::parity_stage`]); then each orbit's pieces are cycled home, choosing among
//! pieces that look alike so that each cycle places as many as it can; then orientation is
//! fixed with pairs of 3-cycles that together only twist. A piece that some move twists alone
//! (a Pyraminx's tip) is left out of the first search and twisted home last
//! ([`Library::twist_alone`]).
//!
//! **Relative purity.** Where an orbit has no pure 3-cycle and too many arrangements for the
//! parity stage (an icosahedron's corners, tips, and several of its edge and centre orbits),
//! its 3-cycles need only leave alone the orbits solved before it: `relative.rs` finds such
//! seeds and an order for those orbits, which are then solved first, in that order
//! ([`Library::stages`]). An orbit carried by the frame whose twist shows gets twist pairs
//! instead, after the parity stage has placed it with the solved twist sum.
//!
//! The solutions are long (each 3-cycle is eight moves or more), but they are always found.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::ControlFlow;

use crate::appearance::Appearance;
use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::state::{OrbitState, State};

use super::moves::{TurnMove, inverse};

mod relative;

/// The most states the parity stage may visit.
const MAX_PARITY_STATES: usize = 2_000_000;

/// How far the arrangements of the rigid orbits may overshoot [`MAX_PARITY_STATES`] before the
/// parity stage gives up without searching. The count is an upper bound (it ignores parity and
/// twist constraints); an FTO's corners count 6!·4⁵ = 737 280 and are reached in 11 520.
const RIGID_SLACK: f64 = 8.0;

/// Up to this many pairs of conjugated turns, the second search (for orbits the first leaves
/// empty) tries them all, which gives the most and shortest seeds. A Megaminx has about a third
/// of this.
const MAX_PAIRS: u64 = 40_000_000;

/// Beyond [`MAX_PAIRS`], the second search stops once every orbit it looks for has this many
/// seeds: conjugation makes every other 3-cycle from them, and a few more keep the conjugates
/// short.
const ENOUGH_SEEDS: usize = 64;

/// The most pairs the second search tests in any case (a bit test each, cheap). A Petaminx, the
/// biggest puzzle offered, needs far fewer to find its seeds.
const MAX_PAIR_TESTS: u64 = 2_000_000_000;

/// Why the generic solver gave up.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CommutatorError {
    /// The caller cancelled.
    Cancelled,
    /// The puzzle has a part these methods cannot reach. A message for a developer.
    Unsolvable(String),
    /// The puzzle has a part these methods are known not to reach: an orbit with no pure
    /// 3-cycle of the forms the library finds, not even one relative to the orbits solved
    /// before it, and too many arrangements to search. No puzzle offered has one now. Not a
    /// bug; a limit, said before searching.
    OutOfReach(String),
}

/// A 3-cycle: the piece at `pos[0]` goes to `pos[1]`, at `pos[1]` to `pos[2]`, at `pos[2]` to
/// `pos[0]`, and the piece leaving `pos[i]` is twisted by `twist[i]`. Kept in a canonical
/// rotation, with the smallest position first.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Cycle {
    pos: [u16; 3],
    twist: [u8; 3],
}

impl Cycle {
    /// The cycle rotated so its smallest position comes first, twists rotated with it, so the
    /// three spellings of one cycle are one key.
    fn canonical(pos: [u16; 3], twist: [u8; 3]) -> Self {
        let r = (0..3).min_by_key(|&i| pos[i]).unwrap();
        Self {
            pos: [pos[r], pos[(r + 1) % 3], pos[(r + 2) % 3]],
            twist: [twist[r], twist[(r + 1) % 3], twist[(r + 2) % 3]],
        }
    }

    /// The positions alone, canonically rotated.
    fn positions(pos: [u16; 3]) -> [u16; 3] {
        Self::canonical(pos, [0; 3]).pos
    }
}

/// How a library entry was made, enough to spell its move sequence again without storing it.
#[derive(Clone, Debug)]
enum Origin {
    /// A commutator, as move indices.
    Seed(Box<[u16]>),
    /// `g`, then the parent, then `g⁻¹`.
    Conjugate { parent: u32, g: u16 },
}

/// One 3-cycle in the library: the cycle it makes, the length of its move sequence, and how it
/// was made.
#[derive(Clone, Debug)]
struct Node {
    cycle: Cycle,
    len: u32,
    origin: Origin,
}

/// The node of each 3-cycle found, by the cycle. The closure looks every conjugate up here, which
/// makes this the hottest map of the build: where the orbit is small enough (a Petaminx's sixty
/// pieces make 216 000 ordered triples), it is a plain array indexed by the positions and twists.
#[derive(Clone, Debug, Default)]
struct CycleIndex {
    /// Positions in the orbit, and orientations that count.
    n: usize,
    k: usize,
    dense: Vec<u32>,
    sparse: HashMap<Cycle, u32>,
}

/// The largest dense index, in entries of 4 bytes: 8 MB, which a Petaminx's wings (sixty pieces
/// with two orientations) just fit. Bigger orbits fall back to a hash map.
const MAX_DENSE: usize = 1 << 21;

impl CycleIndex {
    /// An empty index for an orbit of `n` positions with `k` orientations: dense when every
    /// ordered triple fits in [`MAX_DENSE`] slots, a hash map otherwise.
    fn new(n: usize, k: u8) -> Self {
        let k = usize::from(k.max(1));
        let size = n.pow(3) * k.pow(3);
        Self {
            n,
            k,
            dense: if size <= MAX_DENSE {
                vec![u32::MAX; size]
            } else {
                Vec::new()
            },
            sparse: HashMap::new(),
        }
    }

    /// A cycle's place in the dense array: its positions and twists as digits of one number.
    fn slot(&self, c: &Cycle) -> usize {
        let p = c.pos.map(usize::from);
        let t = c.twist.map(usize::from);
        (((p[0] * self.n + p[1]) * self.n + p[2]) * self.k + t[0]) * self.k * self.k
            + t[1] * self.k
            + t[2]
    }

    /// The node of a cycle, if one is known.
    fn get(&self, c: &Cycle) -> Option<&u32> {
        if self.dense.is_empty() {
            self.sparse.get(c)
        } else {
            let v = &self.dense[self.slot(c)];
            (*v != u32::MAX).then_some(v)
        }
    }

    /// Whether a node is known for this cycle.
    fn contains_key(&self, c: &Cycle) -> bool {
        self.get(c).is_some()
    }

    /// Records the node of a cycle, replacing any earlier one.
    fn insert(&mut self, c: Cycle, id: u32) {
        if self.dense.is_empty() {
            self.sparse.insert(c, id);
        } else {
            let slot = self.slot(&c);
            self.dense[slot] = id;
        }
    }
}

/// A twist pair: the pieces at `pos` twisted in place by `twist`, smaller position first. Only
/// for orbits carried by the frame whose twist shows (relative.rs), which have no 3-cycles.
#[derive(Clone, Debug)]
struct PairNode {
    pos: [u16; 2],
    twist: [u8; 2],
    len: u32,
    origin: Origin,
}

/// The pure 3-cycles of one orbit.
#[derive(Clone, Debug, Default)]
struct OrbitLibrary {
    /// Orientations that count here: 1 where they do not show.
    k: u8,
    nodes: Vec<Node>,
    by_cycle: CycleIndex,
    /// The shortest node for each cycle of positions, whatever its twists.
    shortest: HashMap<[u16; 3], u32>,
    /// Twist pairs, where the orbit has no 3-cycles but its twist must still be fixed.
    pairs: Vec<PairNode>,
    pair_index: HashMap<([u16; 2], [u8; 2]), u32>,
}

/// Every pure 3-cycle of a puzzle that a set of moves can make.
#[derive(Clone, Debug)]
pub struct Library {
    moves: Vec<TurnMove>,
    inverse: Vec<usize>,
    orbits: Vec<OrbitLibrary>,
    /// Per move and orbit: the parity of its permutation and the sum of its twists.
    invariants: Vec<Vec<(u8, u8)>>,
    /// Per orbit and position: a move that twists the piece there and changes nothing else that
    /// shows (a Pyraminx's tip), if there is one.
    lone: Vec<Vec<Option<usize>>>,
    /// Per orbit, the natural logarithm of how many arrangements its pieces can take, at most:
    /// one per rotation for an orbit carried by the frame, `n!` for any other. The parity stage
    /// uses it to tell, before searching, a rigid orbit it cannot place.
    arrangements: Vec<f64>,
    /// The orbits whose 3-cycles (or twist pairs) are pure only relative to the orbits solved
    /// before them, in the order they must be solved (relative.rs). Empty where every orbit
    /// with 3-cycles has pure ones.
    order: Vec<usize>,
    /// Per orbit, whether its 3-cycles never twist a piece though its twist shows: the parity
    /// stage places it whole, as a rigid orbit ([`Library::is_rigid`]).
    locked: Vec<bool>,
}

impl Library {
    /// Finds the pure 3-cycles that `moves` (single-layer turns, closed under inverse) can make.
    pub fn build(
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        moves: &[Turn],
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Self, CommutatorError> {
        let effects: Vec<TurnMove> = moves
            .iter()
            .map(|t| TurnMove::new(puzzle, t.clone()))
            .collect();
        let inverse_of: Vec<usize> = moves
            .iter()
            .map(|t| {
                let inv = inverse(puzzle, t);
                moves
                    .iter()
                    .position(|u| *u == inv)
                    .expect("the moves are closed under inverse")
            })
            .collect();
        let k: Vec<u8> = (0..puzzle.orbits.len())
            .map(|o| shown_orientations(puzzle, appearance, o))
            .collect();
        let mut orbits: Vec<OrbitLibrary> = k
            .iter()
            .zip(&puzzle.orbits)
            .map(|(&k, orbit)| OrbitLibrary {
                k,
                by_cycle: CycleIndex::new(orbit.pieces.len(), k),
                ..Default::default()
            })
            .collect();
        let invariants = effects
            .iter()
            .map(|e| {
                (0..puzzle.orbits.len())
                    .map(|o| {
                        let t = &e.orbits[o];
                        let parity = t.cycles.iter().map(|c| c.len() - 1).sum::<usize>() % 2;
                        let kk = u32::from(k[o].max(1));
                        let sum = t.twists.iter().map(|&x| u32::from(x)).sum::<u32>() % kk;
                        (parity as u8, sum as u8)
                    })
                    .collect()
            })
            .collect();

        let offsets: Vec<usize> = puzzle
            .orbits
            .iter()
            .scan(0, |acc, o| {
                let start = *acc;
                *acc += o.pieces.len();
                Some(start)
            })
            .collect();
        let positions: usize = puzzle.orbits.iter().map(|o| o.pieces.len()).sum();
        let words = positions.div_ceil(64);
        let support = |state: &State| -> Vec<u64> {
            let mut bits = vec![0u64; words];
            for (o, s) in state.orbits.iter().enumerate() {
                for (i, (&piece, &ori)) in s.pieces.iter().zip(&s.orientations).enumerate() {
                    if piece as usize != i || (k[o] > 1 && ori % k[o] != 0) {
                        let g = offsets[o] + i;
                        bits[g / 64] |= 1 << (g % 64);
                    }
                }
            }
            bits
        };
        let solved = State::solved(puzzle);
        // Orbits carried by the frame: every move moves their positions the way some rotation of
        // the whole puzzle does (or not at all), like a Megaminx's face centres or a Pyraminx's
        // tips. The parity stage puts them home; no 3-cycle search is spent on them.
        let carried: Vec<bool> = (0..puzzle.orbits.len())
            .map(|o| {
                let maps = rotation_maps(puzzle, o);
                effects
                    .iter()
                    .all(|e| maps.iter().any(|m| *m == e.orbits[o].targets))
            })
            .collect();
        let arrangements: Vec<f64> = (0..puzzle.orbits.len())
            .map(|o| {
                if carried[o] {
                    let mut maps = rotation_maps(puzzle, o);
                    maps.sort();
                    maps.dedup();
                    (maps.len() as f64).ln()
                } else {
                    (2..=puzzle.orbits[o].pieces.len())
                        .map(|i| (i as f64).ln())
                        .sum()
                }
            })
            .collect();
        // Lone twists: a move whose only visible change is one piece's orientation.
        let mut lone: Vec<Vec<Option<usize>>> = puzzle
            .orbits
            .iter()
            .map(|o| vec![None; o.pieces.len()])
            .collect();
        for (m, e) in effects.iter().enumerate() {
            let mut s = solved.clone();
            e.apply(puzzle, &mut s);
            let changed = support(&s);
            if changed.iter().map(|w| w.count_ones()).sum::<u32>() != 1 {
                continue;
            }
            let bit = changed
                .iter()
                .enumerate()
                .find(|(_, w)| **w != 0)
                .map(|(i, w)| i * 64 + w.trailing_zeros() as usize)
                .expect("one bit is set");
            let o = offsets.partition_point(|&start| start <= bit) - 1;
            let position = bit - offsets[o];
            if lone[o][position].is_none() && s.orbits[o].pieces[position] as usize == position {
                lone[o][position] = Some(m);
            }
        }
        // Distinct layers, by their quarter turn's support.
        let mut layers: Vec<(usize, usize, Vec<u64>)> = Vec::new();
        for (i, t) in moves.iter().enumerate() {
            if t.amount == 1 && t.layers.start() == t.layers.end() {
                let mut s = solved.clone();
                effects[i].apply(puzzle, &mut s);
                layers.push((t.axis, *t.layers.start(), support(&s)));
            }
        }
        let find = |axis: usize, layer: usize, amount: u32| {
            moves.iter().position(|t| {
                t.axis == axis
                    && *t.layers.start() == layer
                    && *t.layers.end() == layer
                    && t.amount == amount
            })
        };

        let mut evaluated = 0u64;
        let mut scratch = solved.clone();
        for x in 0..moves.len() {
            for y in 0..moves.len() {
                if moves[x].axis == moves[y].axis {
                    continue;
                }
                let mut a = solved.clone();
                for &m in &[x, y, inverse_of[x]] {
                    effects[m].apply(puzzle, &mut a);
                }
                let support_a = support(&a);
                for (axis, layer, support_b) in &layers {
                    let meet: u32 = support_a
                        .iter()
                        .zip(support_b)
                        .map(|(p, q)| (p & q).count_ones())
                        .sum();
                    if meet != 1 {
                        continue;
                    }
                    for amount in 1..puzzle.axes[*axis].order {
                        let (Some(b), Some(b_inv)) = (
                            find(*axis, *layer, amount),
                            find(*axis, *layer, puzzle.axes[*axis].order - amount),
                        ) else {
                            continue;
                        };
                        let sequence = [
                            x,
                            y,
                            inverse_of[x],
                            b,
                            x,
                            inverse_of[y],
                            inverse_of[x],
                            b_inv,
                        ];
                        scratch.clone_from(&solved);
                        for &m in &sequence {
                            effects[m].apply(puzzle, &mut scratch);
                        }
                        evaluated += 1;
                        if evaluated % 4096 == 0
                            && on_progress(Progress {
                                depth: 0,
                                nodes: evaluated,
                            })
                            .is_break()
                        {
                            return Err(CommutatorError::Cancelled);
                        }
                        if let Some((o, cycle)) = pure_cycle(&scratch, &k) {
                            let lib = &mut orbits[o];
                            if !lib.by_cycle.contains_key(&cycle) {
                                let id = lib.nodes.len() as u32;
                                lib.by_cycle.insert(cycle, id);
                                lib.nodes.push(Node {
                                    cycle,
                                    len: 8,
                                    origin: Origin::Seed(
                                        sequence.iter().map(|&m| m as u16).collect(),
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }

        // Orbits that found nothing may still have 3-cycles of a richer form, `[x y x⁻¹, z w z⁻¹]`
        // (the edges of every Megaminx need both halves conjugated). Pairs of such elements are
        // many, so this runs only for the orbits left empty and not carried by the frame, and
        // only pairs whose one shared position lies in such an orbit are applied. Where the
        // pairs are few it tries them all; on bigger puzzles it stops once each wanted orbit has
        // enough seeds.
        let wanted: Vec<bool> = (0..orbits.len())
            .map(|o| orbits[o].nodes.is_empty() && !carried[o])
            .collect();
        if wanted.iter().any(|&w| w) {
            let mut seen: HashSet<State> = HashSet::from([solved.clone()]);
            let mut elements: Vec<(Vec<u64>, Vec<usize>)> = Vec::new();
            let mut consider = |sequence: Vec<usize>, scratch: &mut State| {
                scratch.clone_from(&solved);
                for &m in &sequence {
                    effects[m].apply(puzzle, scratch);
                }
                if seen.insert(scratch.clone()) {
                    elements.push((support(scratch), sequence));
                }
            };
            for x in 0..moves.len() {
                consider(vec![x], &mut scratch);
                for y in 0..moves.len() {
                    if moves[x].axis != moves[y].axis {
                        consider(vec![x, y, inverse_of[x]], &mut scratch);
                    }
                }
            }
            // The positions of the wanted orbits, as a mask over the support bits.
            let mut target = vec![0u64; words];
            for o in (0..orbits.len()).filter(|&o| wanted[o]) {
                for g in offsets[o]..offsets[o] + puzzle.orbits[o].pieces.len() {
                    target[g / 64] |= 1 << (g % 64);
                }
            }
            let exhaustive = (elements.len() as u64).pow(2) <= MAX_PAIRS;
            let inverse_sequence =
                |s: &[usize]| -> Vec<usize> { s.iter().rev().map(|&m| inverse_of[m]).collect() };
            let mut tests = 0u64;
            'pairs: for (support_a, a) in &elements {
                if !exhaustive && support_a.iter().zip(&target).all(|(p, t)| p & t == 0) {
                    continue;
                }
                let a_inverse = inverse_sequence(a);
                for (support_b, b) in &elements {
                    tests += 1;
                    if tests > MAX_PAIR_TESTS {
                        break 'pairs;
                    }
                    let mut meet = 0u32;
                    let mut on_target = false;
                    for ((p, q), t) in support_a.iter().zip(support_b).zip(&target) {
                        meet += (p & q).count_ones();
                        on_target |= p & q & t != 0;
                    }
                    if meet != 1 || !on_target {
                        continue;
                    }
                    let sequence: Vec<usize> = a
                        .iter()
                        .chain(b)
                        .chain(&a_inverse)
                        .chain(&inverse_sequence(b))
                        .copied()
                        .collect();
                    scratch.clone_from(&solved);
                    for &m in &sequence {
                        effects[m].apply(puzzle, &mut scratch);
                    }
                    evaluated += 1;
                    if evaluated % 4096 == 0
                        && on_progress(Progress {
                            depth: 0,
                            nodes: evaluated,
                        })
                        .is_break()
                    {
                        return Err(CommutatorError::Cancelled);
                    }
                    if let Some((o, cycle)) = pure_cycle(&scratch, &k) {
                        let lib = &mut orbits[o];
                        if wanted[o] && !lib.by_cycle.contains_key(&cycle) {
                            let id = lib.nodes.len() as u32;
                            lib.by_cycle.insert(cycle, id);
                            lib.nodes.push(Node {
                                cycle,
                                len: sequence.len() as u32,
                                origin: Origin::Seed(sequence.iter().map(|&m| m as u16).collect()),
                            });
                            if !exhaustive
                                && (0..orbits.len())
                                    .all(|o| !wanted[o] || orbits[o].nodes.len() >= ENOUGH_SEEDS)
                            {
                                break 'pairs;
                            }
                        }
                    }
                }
            }
        }

        // Orbits still without 3-cycles, too big for the parity stage to place: look for
        // 3-cycles that are pure relative to the orbits solved before them (relative.rs).
        let limit = (RIGID_SLACK * MAX_PARITY_STATES as f64).ln();
        let mut hard = Vec::new();
        let mut twisty = Vec::new();
        let mut rigid = Vec::new();
        for o in 0..orbits.len() {
            if !orbits[o].nodes.is_empty() {
                continue;
            }
            let twists = if k[o] > 1 && lone[o].iter().any(Option::is_none) {
                (puzzle.orbits[o].pieces.len() - 1) as f64 * f64::from(k[o]).ln()
            } else {
                0.0
            };
            if arrangements[o] + twists <= limit {
                rigid.push(o);
            } else if carried[o] {
                twisty.push(o);
            } else {
                hard.push(o);
            }
        }
        let mut order = Vec::new();
        if !hard.is_empty() || !twisty.is_empty() {
            let parity_shows: Vec<bool> = appearance
                .alike_pieces(puzzle)
                .iter()
                .map(Vec::is_empty)
                .collect();
            let ctx = relative::Context {
                puzzle,
                moves,
                effects: &effects,
                inverse: &inverse_of,
                k: &k,
                parity_shows: &parity_shows,
                hard: &hard,
                twisty: &twisty,
                rigid: &rigid,
            };
            if let Some(plan) = relative::plan(&ctx, on_progress)? {
                for (o, seeds) in plan.seeds.into_iter().enumerate() {
                    let lib = &mut orbits[o];
                    for seed in seeds {
                        let len = seed.moves.len() as u32;
                        let origin = Origin::Seed(seed.moves.iter().map(|&m| m as u16).collect());
                        match seed.effect {
                            relative::Effect::Cycle(cycle) => {
                                if !lib.by_cycle.contains_key(&cycle) {
                                    lib.by_cycle.insert(cycle, lib.nodes.len() as u32);
                                    lib.nodes.push(Node { cycle, len, origin });
                                }
                            }
                            relative::Effect::Pair { pos, twist } => {
                                if !lib.pair_index.contains_key(&(pos, twist)) {
                                    lib.pair_index.insert((pos, twist), lib.pairs.len() as u32);
                                    lib.pairs.push(PairNode {
                                        pos,
                                        twist,
                                        len,
                                        origin,
                                    });
                                }
                            }
                        }
                    }
                }
                order = plan.order;
            }
        }

        // Close each orbit's cycles under conjugation by every move, breadth first.
        for (o, lib) in orbits.iter_mut().enumerate() {
            let kk = lib.k.max(1);
            let mut queue: VecDeque<u32> = (0..lib.nodes.len() as u32).collect();
            let touching: Vec<usize> = (0..moves.len())
                .filter(|&g| effects[g].touched.contains(&o))
                .collect();
            while let Some(id) = queue.pop_front() {
                let node = lib.nodes[id as usize].clone();
                let Cycle { pos, twist } = node.cycle;
                for &g in &touching {
                    let t = &effects[g].orbits[o];
                    let ti = &effects[inverse_of[g]].orbits[o];
                    let to = |p: u16| ti.targets[p as usize] as u16;
                    let new_pos = [to(pos[0]), to(pos[1]), to(pos[2])];
                    let new_twist = if kk > 1 {
                        std::array::from_fn(|i| {
                            let here = new_pos[i] as usize;
                            let next = pos[(i + 1) % 3] as usize;
                            (t.twists[here] + twist[i] + ti.twists[next]) % kk
                        })
                    } else {
                        [0; 3]
                    };
                    let cycle = Cycle::canonical(new_pos, new_twist);
                    if lib.by_cycle.contains_key(&cycle) {
                        continue;
                    }
                    let new_id = lib.nodes.len() as u32;
                    lib.by_cycle.insert(cycle, new_id);
                    lib.nodes.push(Node {
                        cycle,
                        len: node.len + 2,
                        origin: Origin::Conjugate {
                            parent: id,
                            g: g as u16,
                        },
                    });
                    queue.push_back(new_id);
                }
                evaluated += 1;
                if evaluated % 4096 == 0
                    && on_progress(Progress {
                        depth: 1,
                        nodes: evaluated,
                    })
                    .is_break()
                {
                    return Err(CommutatorError::Cancelled);
                }
            }
            // Twist pairs likewise: conjugating moves the positions and keeps the twists.
            let mut queue: VecDeque<u32> = (0..lib.pairs.len() as u32).collect();
            while let Some(id) = queue.pop_front() {
                let node = lib.pairs[id as usize].clone();
                for &g in &touching {
                    let ti = &effects[inverse_of[g]].orbits[o];
                    let to = |p: u16| ti.targets[p as usize] as u16;
                    let (p, q) = (to(node.pos[0]), to(node.pos[1]));
                    let key = if p < q {
                        ([p, q], node.twist)
                    } else {
                        ([q, p], [node.twist[1], node.twist[0]])
                    };
                    if lib.pair_index.contains_key(&key) {
                        continue;
                    }
                    lib.pair_index.insert(key, lib.pairs.len() as u32);
                    lib.pairs.push(PairNode {
                        pos: key.0,
                        twist: key.1,
                        len: node.len + 2,
                        origin: Origin::Conjugate {
                            parent: id,
                            g: g as u16,
                        },
                    });
                    queue.push_back(lib.pairs.len() as u32 - 1);
                }
            }
            for (id, node) in lib.nodes.iter().enumerate() {
                let key = node.cycle.pos;
                let better = match lib.shortest.get(&key) {
                    Some(&old) => lib.nodes[old as usize].len > node.len,
                    None => true,
                };
                if better {
                    lib.shortest.insert(key, id as u32);
                }
            }
        }
        // Orbits whose 3-cycles never twist a piece: a piece keeps its twist through every
        // one of them, so the stage that cycles pieces home cannot turn them, and the parity
        // stage must, as it does a rigid orbit's. A 9×10×10's shape-keeping turns (quarter
        // turns of its square sides, half turns of the rest) flip the four middle edges along
        // its odd side only together, by a quarter turn of the middle slice. Only where the
        // parity stage can place them: otherwise they are left to the 3-cycles as before.
        let locked: Vec<bool> = orbits
            .iter()
            .enumerate()
            .map(|(o, lib)| {
                let n = puzzle.orbits[o].pieces.len();
                lib.k > 1
                    && !lib.nodes.is_empty()
                    && lib.pairs.is_empty()
                    && lib.nodes.iter().all(|node| node.cycle.twist == [0; 3])
                    && !twist_follows_place(&effects, o, n, lib.k)
                    && arrangements[o] + (n - 1) as f64 * f64::from(lib.k).ln() <= limit
            })
            .collect();
        Ok(Self {
            moves: effects,
            inverse: inverse_of,
            orbits,
            invariants,
            lone,
            arrangements,
            order,
            locked,
        })
    }

    /// The orbits to solve with 3-cycles, in the order [`Library::solve_orbits`] must take them:
    /// those whose 3-cycles or twist pairs are only relatively pure first, in their order, then
    /// the rest of `others`.
    pub fn stages(&self, others: &[usize]) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .chain(others.iter().copied().filter(|o| !self.order.contains(o)))
            .collect()
    }

    /// The moves, by index.
    pub fn turn(&self, index: usize) -> &Turn {
        &self.moves[index].turn
    }

    /// Whether the parity stage puts the orbit home whole: it has no pure 3-cycle at all, or
    /// none that twists a piece where its twist shows.
    pub fn is_rigid(&self, orbit: usize) -> bool {
        self.orbits[orbit].nodes.is_empty() || self.locked[orbit]
    }

    /// How many pure 3-cycles (counting twist variants) were found per orbit.
    pub fn cycle_counts(&self) -> Vec<usize> {
        self.orbits.iter().map(|l| l.nodes.len()).collect()
    }

    /// Appends a 3-cycle's move sequence: its seed commutator, wrapped in each conjugating move on
    /// the way back to it.
    fn sequence(&self, orbit: usize, id: u32, out: &mut Vec<usize>) {
        match &self.orbits[orbit].nodes[id as usize].origin {
            Origin::Seed(moves) => out.extend(moves.iter().map(|&m| m as usize)),
            Origin::Conjugate { parent, g } => {
                out.push(*g as usize);
                self.sequence(orbit, *parent, out);
                out.push(self.inverse[*g as usize]);
            }
        }
    }

    /// Appends a twist pair's move sequence, unwrapped as [`Library::sequence`] does for 3-cycles.
    fn pair_sequence(&self, orbit: usize, id: u32, out: &mut Vec<usize>) {
        match &self.orbits[orbit].pairs[id as usize].origin {
            Origin::Seed(moves) => out.extend(moves.iter().map(|&m| m as usize)),
            Origin::Conjugate { parent, g } => {
                out.push(*g as usize);
                self.pair_sequence(orbit, *parent, out);
                out.push(self.inverse[*g as usize]);
            }
        }
    }

    /// Appends a 3-cycle's moves and applies them to `state`.
    fn apply_node(
        &self,
        puzzle: &CompiledPuzzle,
        state: &mut State,
        orbit: usize,
        id: u32,
        out: &mut Vec<usize>,
    ) {
        let start = out.len();
        self.sequence(orbit, id, out);
        for &m in &out[start..] {
            self.moves[m].apply(puzzle, state);
        }
    }

    /// Whether the parity stage must turn the pieces of a rigid orbit the right way: they show
    /// their orientation, and not every one of them has a move that twists it alone. Those that
    /// have (a Pyraminx's tips) are twisted last, by [`Library::twist_alone`]; leaving them out
    /// keeps the search small.
    fn twist_counts(&self, orbit: usize) -> bool {
        self.orbits[orbit].k > 1
            && self.lone[orbit].iter().any(Option::is_none)
            && self.orbits[orbit].pairs.is_empty()
    }

    /// Whether the parity stage must give a rigid orbit's twists the solved sum, and no more:
    /// its twist pairs fix the rest later, and keep the sum.
    fn twist_sum_counts(&self, orbit: usize) -> bool {
        self.orbits[orbit].k > 1 && !self.orbits[orbit].pairs.is_empty()
    }

    /// The sum of an orbit's twists, modulo the orientations that show.
    fn twist_sum(&self, orbit: usize, state: &OrbitState) -> u16 {
        let k = u32::from(self.orbits[orbit].k);
        (state
            .orientations
            .iter()
            .map(|&x| u32::from(x))
            .sum::<u32>()
            % k) as u16
    }

    /// Twists home every piece that has a move turning it alone, once everything else is solved.
    /// Returns move indices, already applied to `state`.
    pub fn twist_alone(&self, puzzle: &CompiledPuzzle, state: &mut State) -> Vec<usize> {
        let mut out = Vec::new();
        for (o, lone) in self.lone.iter().enumerate() {
            let k = self.orbits[o].k;
            if k <= 1 {
                continue;
            }
            for (position, m) in lone.iter().enumerate() {
                let Some(m) = *m else { continue };
                // At most k − 1 turns: each twists the piece by the same non-zero step.
                for _ in 1..k {
                    if state.orbits[o].orientations[position] % k == 0 {
                        break;
                    }
                    self.moves[m].apply(puzzle, state);
                    out.push(m);
                }
            }
        }
        out
    }

    /// Puts the `rigid` orbits home and gives every orbit in `others` the permutation parity and
    /// orientation sum of the solved puzzle, so that pure 3-cycles can finish them. A breadth-
    /// first search over just those features, with the moves that leave every `(orbit,
    /// position)` in `keep` alone. Returns move indices, already applied to `state`.
    pub fn parity_stage(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &mut State,
        rigid: &[usize],
        others: &[usize],
        keep: &[(usize, usize)],
    ) -> Result<Vec<usize>, CommutatorError> {
        // A search over more rigid arrangements than it may visit cannot succeed: say so now
        // rather than after millions of states (the corners of a face-turning icosahedron,
        // 12!·5¹¹, would be such an orbit without their relatively pure 3-cycles).
        let size: f64 = rigid
            .iter()
            .map(|&o| {
                let twists = if self.twist_counts(o) {
                    (puzzle.orbits[o].pieces.len() - 1) as f64 * f64::from(self.orbits[o].k).ln()
                } else if self.twist_sum_counts(o) {
                    f64::from(self.orbits[o].k).ln()
                } else {
                    0.0
                };
                self.arrangements[o] + twists
            })
            .sum();
        if size > (RIGID_SLACK * MAX_PARITY_STATES as f64).ln() {
            return Err(CommutatorError::OutOfReach(
                "an orbit without pure 3-cycles has too many arrangements to search: this puzzle \
                 needs a stronger solver than commutators"
                    .into(),
            ));
        }
        let usable: Vec<usize> = (0..self.moves.len())
            .filter(|&m| {
                keep.iter().all(|&(o, p)| {
                    let t = &self.moves[m].orbits[o];
                    t.targets[p] as usize == p && t.twists[p] == 0
                })
            })
            .collect();
        let alike = appearance.alike_pieces(puzzle);
        // Orbits whose parity matters: no alike pieces to swap for free.
        let parity_orbits: Vec<usize> = others
            .iter()
            .copied()
            .filter(|&o| alike[o].is_empty())
            .collect();
        let sum_orbits: Vec<usize> = others
            .iter()
            .copied()
            .filter(|&o| self.orbits[o].k > 1)
            .collect();
        let features = |s: &State| -> Vec<u16> {
            let mut f = Vec::new();
            for &o in rigid {
                f.extend_from_slice(&s.orbits[o].pieces);
                if self.twist_counts(o) {
                    f.extend(s.orbits[o].orientations.iter().map(|&x| u16::from(x)));
                } else if self.twist_sum_counts(o) {
                    f.push(self.twist_sum(o, &s.orbits[o]));
                }
            }
            for &o in &parity_orbits {
                let p: Vec<u8> = s.orbits[o].pieces.iter().map(|&x| x as u8).collect();
                f.push(u16::from(permutation_parity(&p)));
            }
            for &o in &sum_orbits {
                let k = u32::from(self.orbits[o].k);
                let sum: u32 = s.orbits[o].orientations.iter().map(|&x| u32::from(x)).sum();
                f.push((sum % k) as u16);
            }
            f
        };
        let goal = features(&State::solved(puzzle));
        let start = features(state);
        if start == goal {
            return Ok(Vec::new());
        }
        // The search state: the rigid orbits as they are, the rest as features.
        /// A node of the breadth-first search: the rigid orbits' state, the other orbits' features,
        /// and the move that reached it from its parent.
        #[derive(Clone)]
        struct Node {
            rigid: Vec<OrbitState>,
            bits: Vec<u8>,
            parent: u32,
            mv: u16,
        }
        let encode = |n: &Node| -> Vec<u16> {
            let mut f = Vec::new();
            for (i, &o) in rigid.iter().enumerate() {
                f.extend_from_slice(&n.rigid[i].pieces);
                if self.twist_counts(o) {
                    f.extend(n.rigid[i].orientations.iter().map(|&x| u16::from(x)));
                } else if self.twist_sum_counts(o) {
                    f.push(self.twist_sum(o, &n.rigid[i]));
                }
            }
            f.extend(n.bits.iter().map(|&b| u16::from(b)));
            f
        };
        let first = Node {
            rigid: rigid.iter().map(|&o| state.orbits[o].clone()).collect(),
            bits: start[start.len() - parity_orbits.len() - sum_orbits.len()..]
                .iter()
                .map(|&x| x as u8)
                .collect(),
            parent: u32::MAX,
            mv: 0,
        };
        let mut nodes = vec![first.clone()];
        let mut seen: HashMap<Vec<u16>, u32> = HashMap::from([(encode(&first), 0)]);
        let mut next = 0;
        let found = loop {
            if next >= nodes.len() || nodes.len() > MAX_PARITY_STATES {
                return Err(CommutatorError::Unsolvable(
                    "the parity stage found no way to the solved invariants".into(),
                ));
            }
            let current = nodes[next].clone();
            let id = next as u32;
            next += 1;
            let mut done = None;
            for &m in &usable {
                let effect = &self.moves[m];
                let mut n = current.clone();
                n.parent = id;
                n.mv = m as u16;
                for (i, &o) in rigid.iter().enumerate() {
                    effect.apply_orbit(puzzle, o, &mut n.rigid[i]);
                }
                for (i, &o) in parity_orbits.iter().enumerate() {
                    n.bits[i] ^= self.invariants[m][o].0;
                }
                for (i, &o) in sum_orbits.iter().enumerate() {
                    let j = parity_orbits.len() + i;
                    n.bits[j] = (n.bits[j] + self.invariants[m][o].1) % self.orbits[o].k;
                }
                let key = encode(&n);
                if seen.contains_key(&key) {
                    continue;
                }
                let is_goal = key == goal;
                seen.insert(key, nodes.len() as u32);
                nodes.push(n);
                if is_goal {
                    done = Some(nodes.len() - 1);
                    break;
                }
            }
            if let Some(d) = done {
                break d;
            }
        };
        let mut path = Vec::new();
        let mut at = found as u32;
        while nodes[at as usize].parent != u32::MAX {
            path.push(nodes[at as usize].mv as usize);
            at = nodes[at as usize].parent;
        }
        path.reverse();
        for &m in &path {
            self.moves[m].apply(puzzle, state);
        }
        Ok(path)
    }

    /// Solves each orbit in `orbits` with pure 3-cycles, after [`Library::parity_stage`] has made
    /// that possible. Returns move indices, already applied to `state`.
    pub fn solve_orbits(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &mut State,
        orbits: &[usize],
    ) -> Result<Vec<usize>, CommutatorError> {
        let alike = appearance.alike_pieces(puzzle);
        let mut out = Vec::new();
        for &o in orbits {
            let n = puzzle.orbits[o].pieces.len();
            let mut class: Vec<usize> = (0..n).collect();
            for (c, members) in alike[o].iter().enumerate() {
                for &m in members {
                    class[m] = n + c;
                }
            }
            self.permute(puzzle, state, o, &class, &mut out)?;
            if self.orbits[o].nodes.is_empty() && !self.orbits[o].pairs.is_empty() {
                self.orient_pairs(puzzle, state, o, &mut out)?;
            } else {
                self.orient(puzzle, state, o, &mut out)?;
            }
        }
        Ok(out)
    }

    /// Puts every piece of orbit `o` where one that looks like it belongs (`class` says which look
    /// alike), by 3-cycles. Each step picks the cycle that places the most pieces, then the
    /// shortest.
    fn permute(
        &self,
        puzzle: &CompiledPuzzle,
        state: &mut State,
        o: usize,
        class: &[usize],
        out: &mut Vec<usize>,
    ) -> Result<(), CommutatorError> {
        let lib = &self.orbits[o];
        let n = class.len();
        loop {
            let pieces = &state.orbits[o].pieces;
            let wrong = |i: usize| class[pieces[i] as usize] != class[i];
            let Some(a) = (0..n).find(|&i| wrong(i)) else {
                return Ok(());
            };
            let wants = class[pieces[a] as usize];
            // The best cycle a → b → c: as many pieces placed as possible, then the shortest.
            let mut best: Option<(i32, u32, u32)> = None;
            for b in (0..n).filter(|&b| b != a && class[b] == wants && wrong(b)) {
                for c in (0..n).filter(|&c| c != a && c != b) {
                    let gain = 1
                        + i32::from(class[pieces[b] as usize] == class[c])
                        + i32::from(class[pieces[c] as usize] == class[a])
                        - i32::from(!wrong(c));
                    if gain <= 0 {
                        continue;
                    }
                    let key = Cycle::positions([a as u16, b as u16, c as u16]);
                    // The canonical rotation must keep the direction a → b → c.
                    let Some(&id) = lib.shortest.get(&key) else {
                        continue;
                    };
                    let len = lib.nodes[id as usize].len;
                    if best.is_none_or(|(g, l, _)| gain > g || (gain == g && len < l)) {
                        best = Some((gain, len, id));
                    }
                }
            }
            let Some((_, _, id)) = best else {
                return Err(CommutatorError::Unsolvable(format!(
                    "no 3-cycle places the piece at position {a} of orbit {o}"
                )));
            };
            self.apply_node(puzzle, state, o, id, out);
        }
    }

    /// Fixes an orbit's twists with twist pairs, once its pieces are in place (an orbit carried
    /// by the frame, which the parity stage places with the solved twist sum). Pairs join only
    /// some positions (a rotation keeps the distance between two tips, so no pair joins
    /// opposite ones), so the positions are ranked leaves first along a breadth-first tree of
    /// the pairs: each twisted piece is fixed with a pair whose other piece ranks after it, and
    /// the root, last, is fixed by the sum.
    fn orient_pairs(
        &self,
        puzzle: &CompiledPuzzle,
        state: &mut State,
        o: usize,
        out: &mut Vec<usize>,
    ) -> Result<(), CommutatorError> {
        let lib = &self.orbits[o];
        let k = lib.k;
        let n = puzzle.orbits[o].pieces.len();
        let mut next: Vec<Vec<usize>> = vec![Vec::new(); n];
        for node in &lib.pairs {
            let (p, q) = (node.pos[0] as usize, node.pos[1] as usize);
            next[p].push(q);
            next[q].push(p);
        }
        let mut tree = Vec::with_capacity(n);
        let mut reached = vec![false; n];
        for root in 0..n {
            if reached[root] {
                continue;
            }
            reached[root] = true;
            let first = tree.len();
            tree.push(root);
            let mut at = first;
            while at < tree.len() {
                for &q in &next[tree[at]] {
                    if !reached[q] {
                        reached[q] = true;
                        tree.push(q);
                    }
                }
                at += 1;
            }
            tree[first..].reverse();
        }
        let mut rank = vec![0; n];
        for (r, &p) in tree.iter().enumerate() {
            rank[p] = r;
        }
        loop {
            let ori = &state.orbits[o].orientations;
            let Some(&p) = tree.iter().find(|&&i| ori[i] % k != 0) else {
                return Ok(());
            };
            let want = (k - ori[p] % k) % k;
            // The pair, how often to apply it, whether that fixes its other piece too, and the
            // length: fixing both first, then the shortest.
            let mut best: Option<(u32, u8, bool, u32)> = None;
            for (id, node) in lib.pairs.iter().enumerate() {
                let (there, a, b) = if node.pos[0] as usize == p {
                    (1, node.twist[0], node.twist[1])
                } else if node.pos[1] as usize == p {
                    (0, node.twist[1], node.twist[0])
                } else {
                    continue;
                };
                let q = node.pos[there] as usize;
                if rank[q] < rank[p] {
                    continue;
                }
                let Some(times) = (1..k).find(|&j| (j * a) % k == want) else {
                    continue;
                };
                let fixes = (ori[q] + times * b) % k == 0;
                let len = node.len * u32::from(times);
                if best.is_none_or(|(_, _, f, l)| (fixes && !f) || (fixes == f && len < l)) {
                    best = Some((id as u32, times, fixes, len));
                }
            }
            let Some((id, times, _, _)) = best else {
                return Err(CommutatorError::Unsolvable(format!(
                    "no twist pair fixes position {p} of orbit {o}"
                )));
            };
            for _ in 0..times {
                let start = out.len();
                self.pair_sequence(o, id, out);
                for &m in &out[start..] {
                    self.moves[m].apply(puzzle, state);
                }
            }
        }
    }

    /// Twists the placed pieces of orbit `o` home, two at a time: a 3-cycle followed by the one
    /// that undoes its positions leaves only twists, chosen so the first twisted piece comes home.
    fn orient(
        &self,
        puzzle: &CompiledPuzzle,
        state: &mut State,
        o: usize,
        out: &mut Vec<usize>,
    ) -> Result<(), CommutatorError> {
        let lib = &self.orbits[o];
        let k = lib.k;
        if k <= 1 {
            return Ok(());
        }
        let n = puzzle.orbits[o].pieces.len();
        loop {
            let ori = &state.orbits[o].orientations;
            let twisted: Vec<usize> = (0..n).filter(|&i| ori[i] % k != 0).collect();
            let Some(&p) = twisted.first() else {
                return Ok(());
            };
            let Some(&q) = twisted.get(1) else {
                return Err(CommutatorError::Unsolvable(format!(
                    "a single twisted piece in orbit {o}"
                )));
            };
            let want = (k - ori[p] % k) % k;
            // X = (p → q → r), then Y = (p → r → q): together they only twist. With X's twists
            // (tp, tq, tr) and Y's (up, ur, uq), p gains tp + uq and r gains tr + up.
            let variants = |pos: [u16; 3]| -> Vec<(u32, [u8; 3])> {
                let mut v = Vec::new();
                for t0 in 0..k {
                    for t1 in 0..k {
                        let t2 = (2 * k - t0 - t1) % k;
                        let c = Cycle::canonical(pos, [t0, t1, t2]);
                        if let Some(&id) = lib.by_cycle.get(&c) {
                            v.push((id, [t0, t1, t2]));
                        }
                    }
                }
                v
            };
            let mut best: Option<(u32, u32, u32)> = None;
            for r in (0..n).filter(|&r| r != p && r != q) {
                let (p16, q16, r16) = (p as u16, q as u16, r as u16);
                let xs = variants([p16, q16, r16]);
                if xs.is_empty() {
                    continue;
                }
                let ys = variants([p16, r16, q16]);
                for &(x, [tp, _, tr]) in &xs {
                    for &(y, [up, _, uq]) in &ys {
                        if (tp + uq) % k == want && (tr + up) % k == 0 {
                            let len = lib.nodes[x as usize].len + lib.nodes[y as usize].len;
                            if best.is_none_or(|(_, _, l)| len < l) {
                                best = Some((x, y, len));
                            }
                        }
                    }
                }
            }
            let Some((x, y, _)) = best else {
                return Err(CommutatorError::Unsolvable(format!(
                    "no pair of 3-cycles twists positions {p} and {q} of orbit {o}"
                )));
            };
            self.apply_node(puzzle, state, o, x, out);
            self.apply_node(puzzle, state, o, y, out);
        }
    }
}

/// Whether every move's twists on `orbit` follow from where its pieces go: some twist per
/// position, `f`, with each move taking the piece at `i` to `j` twisted by `f(j) − f(i)`. Then a
/// piece's twist is fixed by its place (a big cube's wings can never flip in place), and a piece
/// put home is turned home. Found by spreading `f` from one position along every move.
fn twist_follows_place(effects: &[TurnMove], orbit: usize, n: usize, k: u8) -> bool {
    let mut f: Vec<Option<u8>> = vec![None; n];
    for start in 0..n {
        if f[start].is_some() {
            continue;
        }
        f[start] = Some(0);
        let mut queue = VecDeque::from([start]);
        while let Some(i) = queue.pop_front() {
            let here = f[i].unwrap_or(0);
            for effect in effects {
                let t = &effect.orbits[orbit];
                let j = t.targets[i] as usize;
                let there = (here + t.twists[i]) % k;
                match f[j] {
                    None => {
                        f[j] = Some(there);
                        queue.push_back(j);
                    }
                    Some(known) if known != there => return false,
                    Some(_) => {}
                }
            }
        }
    }
    true
}

/// How each whole-puzzle rotation moves the positions of `orbit`, in the form of
/// [`crate::compile::OrbitTransform::targets`]: the piece at position `i` goes to `map[i]`.
fn rotation_maps(puzzle: &CompiledPuzzle, orbit: usize) -> Vec<Vec<u32>> {
    puzzle
        .rotations
        .iter()
        .map(|r| {
            puzzle.orbits[orbit]
                .pieces
                .iter()
                .map(|&piece| {
                    let first = puzzle.pieces[piece].stickers[0];
                    let image = r.images()[first] as usize;
                    puzzle.pieces[puzzle.stickers[image].piece].index_in_orbit as u32
                })
                .collect()
        })
        .collect()
}

/// The orientations of an orbit that show: all of them for pieces with several stickers, a
/// centre's spin only where the appearance shows it, otherwise none (1).
pub fn shown_orientations(puzzle: &CompiledPuzzle, appearance: &Appearance, orbit: usize) -> u8 {
    let o = &puzzle.orbits[orbit];
    if o.stickers_per_piece > 1 || appearance.shows_spin(puzzle, orbit) {
        o.orientations as u8
    } else {
        1
    }
}

/// The parity of a permutation given as images.
fn permutation_parity(p: &[u8]) -> u8 {
    let mut seen = vec![false; p.len()];
    let mut parity = 0;
    for start in 0..p.len() {
        let mut len = 0;
        let mut i = start;
        while !seen[i] {
            seen[i] = true;
            i = p[i] as usize;
            len += 1;
        }
        if len > 0 {
            parity ^= (len - 1) & 1;
        }
    }
    parity as u8
}

/// If `state` differs from solved by exactly one 3-cycle of one orbit (ignoring orientation
/// that does not show), that cycle.
fn pure_cycle(state: &State, k: &[u8]) -> Option<(usize, Cycle)> {
    let mut found: Option<(usize, [u16; 3])> = None;
    let mut count = 0;
    for (o, s) in state.orbits.iter().enumerate() {
        for (i, (&piece, &ori)) in s.pieces.iter().zip(&s.orientations).enumerate() {
            if piece as usize != i || (k[o] > 1 && ori % k[o] != 0) {
                if piece as usize == i {
                    return None; // twisted in place: not a 3-cycle
                }
                count += 1;
                if count > 3 {
                    return None;
                }
                match &mut found {
                    None => found = Some((o, [i as u16, 0, 0])),
                    Some((fo, pos)) => {
                        if *fo != o {
                            return None;
                        }
                        pos[count - 1] = i as u16;
                    }
                }
            }
        }
    }
    let (o, set) = found?;
    if count != 3 {
        return None;
    }
    let s = &state.orbits[o];
    // `pieces[q]` came from position `pieces[q]`: the piece leaving a lands where it is now.
    let lands =
        |from: u16| -> Option<u16> { set.iter().copied().find(|&q| s.pieces[q as usize] == from) };
    let a = set[0];
    let b = lands(a)?;
    let c = lands(b)?;
    if lands(c)? != a || b == a || c == a || c == b {
        return None;
    }
    let tw = |at: u16| {
        if k[o] > 1 {
            s.orientations[at as usize] % k[o]
        } else {
            0
        }
    };
    Some((o, Cycle::canonical([a, b, c], [tw(b), tw(c), tw(a)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parity_of_cycles() {
        assert_eq!(permutation_parity(&[0, 1, 2]), 0);
        assert_eq!(permutation_parity(&[1, 0, 2]), 1);
        assert_eq!(permutation_parity(&[1, 2, 0]), 0);
        assert_eq!(permutation_parity(&[1, 2, 3, 0]), 1);
    }

    #[test]
    fn canonical_cycles_keep_their_direction() {
        let c = Cycle::canonical([5, 2, 9], [1, 2, 0]);
        assert_eq!(c.pos, [2, 9, 5]);
        assert_eq!(c.twist, [2, 0, 1]);
        assert_ne!(Cycle::positions([2, 5, 9]), Cycle::positions([2, 9, 5]));
    }
}
