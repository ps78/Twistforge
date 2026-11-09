//! Relative purity: 3-cycles for the orbits that have no pure ones, found from the compiled moves.
//!
//! On puzzles with many axes (an icosahedron's ten face axes or six vertex axes), two turns'
//! footprints almost never meet in a single piece, so some orbits get no 3-cycle that leaves
//! *everything* else alone. They do not need one. Solved in a suitable order, an orbit's 3-cycles
//! only have to leave alone the orbits solved before it; what they do to the orbits solved after
//! it is put right later. The orbits that have fully pure 3-cycles come last, so the *hard*
//! orbits only have to protect one another, the orbits the parity stage places, and nothing else.
//!
//! **Seeds.** For moves `A` and `B` whose footprints meet in exactly one piece of orbit `o` and
//! not at all in the orbits to protect, the commutator `[A, B]` is a 3-cycle in `o` that leaves
//! those orbits alone (it is the commutator of their restrictions, orbit by orbit). The first
//! tier tries `A`, `B` among the single-layer turns and their conjugates `x y x⁻¹`, as the
//! library's own searches do, but counts the overlap per orbit. Where that leaves some hard orbit
//! without a usable order (puzzles whose every turn is half the puzzle), the second tier takes
//! for `A` an element `Y` that is the identity on the orbits to protect: a power `wᵐ` of a short
//! word `w` (`x y` or `[x, y]`) whose exponent is a multiple of the word's order on each of them
//! (the power trick). Then `[Y, z]` is the identity there too, and a 3-cycle in `o` wherever `z`
//! meets `Y`'s footprint in `o` in one piece.
//!
//! An orbit *carried by the frame* whose twist shows (an odd vertex-turning icosahedron's tips,
//! which only its middle slab moves, as a rotation would) has no 3-cycles at all: the parity
//! stage places it, and its twist is fixed by *twist pairs*, commutators that twist two of its
//! pieces in place, found by the same searches.
//!
//! **The order.** Every seed is applied and its effect checked; what it leaves alone is
//! recorded as a set of orbits. The order of the hard orbits is then chosen so that each has
//! seeds protecting the orbits before it, at the least cost (orbit size times seed length).

use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;

use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::state::State;

use super::super::moves::TurnMove;
use super::{CommutatorError, Cycle};

/// Seeds kept per orbit and per set of orbits the overlap guarantees untouched. A few give the
/// conjugation closure several starting points; more only cost time.
const ATTEMPTS: u8 = 4;

/// Candidates that turn out not to be seeds (an overlap in a piece that only twists in place
/// can make a twist, or a rotation of a carried orbit), tolerated per orbit and guaranteed set.
const FAILURES: u8 = 64;

/// The seeds kept per hard orbit for the closure, shortest first.
const MAX_SEEDS: usize = 32;

/// The longest power `Y = wᵐ` the second tier uses. Its seeds are `2·(|Y| + |z|)` long.
const MAX_POWER_LEN: usize = 40;

/// The most powers the second tier builds, and the most `(Y, z)` pairs it tests.
const MAX_POWERS: usize = 50_000;
const MAX_POWER_PAIRS: u64 = 200_000_000;

/// The most partial orders the choice of order explores before taking the best found.
const MAX_ORDER_NODES: u64 = 200_000;

/// What a seed does to the orbit it is for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Effect {
    /// A 3-cycle.
    Cycle(Cycle),
    /// Two pieces twisted in place: the piece at `pos[i]` gains `twist[i]`. Smaller position
    /// first.
    Pair { pos: [u16; 2], twist: [u8; 2] },
}

/// A checked seed: its moves, its effect on its orbit, and the orbits (of those that matter) it
/// leaves alone, as a bit set by orbit index.
#[derive(Clone, Debug)]
pub(super) struct Seed {
    pub(super) effect: Effect,
    pub(super) moves: Vec<usize>,
    mask: u128,
}

/// The outcome: the hard orbits in the order to solve them, and each one's seeds (indexed by
/// orbit; empty for the others).
#[derive(Clone, Debug, Default)]
pub(super) struct Plan {
    pub(super) order: Vec<usize>,
    pub(super) seeds: Vec<Vec<Seed>>,
}

/// What the search knows of the puzzle.
pub(super) struct Context<'a> {
    pub(super) puzzle: &'a CompiledPuzzle,
    pub(super) moves: &'a [Turn],
    pub(super) effects: &'a [TurnMove],
    pub(super) inverse: &'a [usize],
    /// Orientations that show, per orbit.
    pub(super) k: &'a [u8],
    /// Per orbit, whether its permutation parity shows (no two pieces look alike).
    pub(super) parity_shows: &'a [bool],
    /// The orbits that need 3-cycles (`hard`) and twist pairs (`twisty`), and those the parity
    /// stage places and every seed must leave alone (`rigid`).
    pub(super) hard: &'a [usize],
    pub(super) twisty: &'a [usize],
    pub(super) rigid: &'a [usize],
}

/// Per orbit that matters, its first word in an element's footprint and how many words it has.
struct Layout {
    orbits: Vec<usize>,
    start: Vec<usize>,
    len: Vec<usize>,
    words: usize,
}

impl Layout {
    /// Gives each orbit one bit per piece, rounded up to whole 64-bit words, one after another.
    fn new(puzzle: &CompiledPuzzle, orbits: Vec<usize>) -> Self {
        let mut start = Vec::new();
        let mut len = Vec::new();
        let mut words = 0;
        for &o in &orbits {
            start.push(words);
            let n = puzzle.orbits[o].pieces.len().div_ceil(64);
            len.push(n);
            words += n;
        }
        Self {
            orbits,
            start,
            len,
            words,
        }
    }

    /// The footprint of a state on the orbits that matter: the positions it changes.
    fn footprint(&self, state: &State, k: &[u8]) -> Vec<u64> {
        let mut bits = vec![0u64; self.words];
        for (i, &o) in self.orbits.iter().enumerate() {
            let s = &state.orbits[o];
            for (p, (&piece, &ori)) in s.pieces.iter().zip(&s.orientations).enumerate() {
                if piece as usize != p || (k[o] > 1 && ori % k[o] != 0) {
                    bits[self.start[i] + p / 64] |= 1 << (p % 64);
                }
            }
        }
        bits
    }

    /// How many positions of the `i`-th orbit two footprints share.
    fn overlap(&self, a: &[u64], b: &[u64], i: usize) -> u32 {
        (self.start[i]..self.start[i] + self.len[i])
            .map(|w| (a[w] & b[w]).count_ones())
            .sum()
    }

    /// The orbits a footprint leaves untouched, as a bit set by orbit index.
    fn untouched(&self, a: &[u64]) -> u128 {
        let mut mask = 0;
        for (i, &o) in self.orbits.iter().enumerate() {
            if a[self.start[i]..self.start[i] + self.len[i]]
                .iter()
                .all(|&w| w == 0)
            {
                mask |= 1 << o;
            }
        }
        mask
    }
}

/// The seeds found so far, and how many candidates were checked per orbit and guaranteed set.
struct Store {
    seeds: Vec<Vec<Seed>>,
    /// Seeds found and candidates rejected, per orbit and guaranteed set.
    attempts: HashMap<(usize, u128), (u8, u8)>,
}

/// Finds seeds for the hard and twisty orbits and an order to solve the hard ones in. `None`
/// when no order works with the seeds found; the parity stage then reports the puzzle out of
/// reach, as before.
pub(super) fn plan(
    ctx: &Context,
    on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
) -> Result<Option<Plan>, CommutatorError> {
    let puzzle = ctx.puzzle;
    let targets: Vec<usize> = ctx.hard.iter().chain(ctx.twisty).copied().collect();
    if targets.iter().chain(ctx.rigid).any(|&o| o >= 128) {
        return Ok(None);
    }
    let mut matter: Vec<usize> = targets.iter().chain(ctx.rigid).copied().collect();
    matter.sort_unstable();
    let layout = Layout::new(puzzle, matter);
    let target_slots: Vec<(usize, usize)> = targets
        .iter()
        .map(|&o| (o, layout.orbits.iter().position(|&m| m == o).unwrap()))
        .collect();
    let solved = State::solved(puzzle);
    let run = |sequence: &[usize]| {
        let mut s = solved.clone();
        for &m in sequence {
            ctx.effects[m].apply(puzzle, &mut s);
        }
        s
    };

    // The building blocks: single-layer turns and their conjugates x y x⁻¹, each state once.
    let mut seen: HashSet<State> = HashSet::from([solved.clone()]);
    let mut blocks: Vec<(Vec<u64>, Vec<usize>)> = Vec::new();
    let mut singles = 0;
    for pass in 0..2 {
        for x in 0..ctx.moves.len() {
            let sequences: Vec<Vec<usize>> = if pass == 0 {
                vec![vec![x]]
            } else {
                (0..ctx.moves.len())
                    .filter(|&y| ctx.moves[x].axis != ctx.moves[y].axis)
                    .map(|y| vec![x, y, ctx.inverse[x]])
                    .collect()
            };
            for sequence in sequences {
                let s = run(&sequence);
                if seen.insert(s.clone()) {
                    blocks.push((layout.footprint(&s, ctx.k), sequence));
                }
            }
        }
        if pass == 0 {
            singles = blocks.len();
        }
    }
    drop(seen);

    let mut store = Store {
        seeds: vec![Vec::new(); puzzle.orbits.len()],
        attempts: HashMap::new(),
    };

    // First tier: [A, B] over the building blocks (B a single turn where the pairs are many).
    let second = if (blocks.len() as u64).pow(2) <= super::MAX_PAIRS {
        blocks.len()
    } else {
        singles
    };
    let mut tests = 0u64;
    for (fa, a) in &blocks {
        for (fb, b) in &blocks[..second] {
            tests += 1;
            if tests % 1_048_576 == 0
                && on_progress(Progress {
                    depth: 2,
                    nodes: tests,
                })
                .is_break()
            {
                return Err(CommutatorError::Cancelled);
            }
            consider(
                ctx,
                &layout,
                &target_slots,
                &mut store,
                fa,
                a,
                fb,
                b,
                0,
                &run,
            );
        }
    }
    if let Some(plan) = choose(ctx, &store) {
        return Ok(Some(plan));
    }

    // Second tier: [Y, z] with Y a power of a short word, the identity on the orbits to protect.
    let mut words: Vec<Vec<usize>> = Vec::new();
    for x in 0..ctx.moves.len() {
        for y in 0..ctx.moves.len() {
            if ctx.moves[x].axis != ctx.moves[y].axis {
                words.push(vec![x, y]);
                words.push(vec![x, y, ctx.inverse[x], ctx.inverse[y]]);
            }
        }
    }
    let always: u128 = ctx
        .rigid
        .iter()
        .chain(ctx.twisty)
        .fold(0, |m, &o| m | 1 << o);
    let mut powers: Vec<(Vec<u64>, u128, Vec<usize>)> = Vec::new();
    let mut seen: HashSet<State> = HashSet::new();
    'words: for w in &words {
        let s = run(w);
        // The order of the word's restriction to each orbit that matters.
        let orders: Vec<u64> = layout
            .orbits
            .iter()
            .map(|&o| restricted_order(&s, o, ctx.k[o]))
            .collect();
        for &(_, slot) in &target_slots {
            let others: Vec<usize> = (0..layout.orbits.len()).filter(|&i| i != slot).collect();
            let optional: Vec<usize> = others
                .iter()
                .copied()
                .filter(|&i| always >> layout.orbits[i] & 1 == 0)
                .collect();
            let subsets: Vec<u64> = if optional.len() <= 6 {
                (0..1u64 << optional.len()).collect()
            } else {
                vec![(1u64 << optional.len()) - 1]
            };
            for subset in subsets {
                let mut m = 1u64;
                for &i in &others {
                    let pos = optional.iter().position(|&j| j == i);
                    if pos.is_none_or(|p| subset >> p & 1 == 1) {
                        m = lcm(m, orders[i]);
                    }
                }
                if orders[slot] == 0
                    || m % orders[slot] == 0
                    || m as usize * w.len() > MAX_POWER_LEN
                {
                    continue;
                }
                let sequence: Vec<usize> = w
                    .iter()
                    .copied()
                    .cycle()
                    .take(w.len() * m as usize)
                    .collect();
                let y = run(&sequence);
                if seen.insert(y.clone()) {
                    let footprint = layout.footprint(&y, ctx.k);
                    let untouched = layout.untouched(&footprint);
                    powers.push((footprint, untouched, sequence));
                    if powers.len() >= MAX_POWERS {
                        break 'words;
                    }
                }
            }
        }
    }
    drop(seen);
    powers.sort_by_key(|(_, _, s)| s.len());
    let mut tests = 0u64;
    'powers: for (fy, untouched, y) in &powers {
        for (fz, z) in &blocks {
            tests += 1;
            if tests > MAX_POWER_PAIRS {
                break 'powers;
            }
            if tests % 1_048_576 == 0
                && on_progress(Progress {
                    depth: 2,
                    nodes: tests,
                })
                .is_break()
            {
                return Err(CommutatorError::Cancelled);
            }
            consider(
                ctx,
                &layout,
                &target_slots,
                &mut store,
                fy,
                y,
                fz,
                z,
                *untouched,
                &run,
            );
        }
    }
    Ok(choose(ctx, &store))
}

/// Tests the commutator `[A, B]` for every target orbit where the footprints meet in one piece,
/// and keeps it as a seed if applying it confirms the effect. `known` are orbits `A` is already
/// known to leave alone.
#[allow(clippy::too_many_arguments)]
fn consider(
    ctx: &Context,
    layout: &Layout,
    target_slots: &[(usize, usize)],
    store: &mut Store,
    fa: &[u64],
    a: &[usize],
    fb: &[u64],
    b: &[usize],
    known: u128,
    run: &dyn Fn(&[usize]) -> State,
) {
    let mut guaranteed: Option<u128> = None;
    for &(o, slot) in target_slots {
        if known >> o & 1 == 1 || layout.overlap(fa, fb, slot) != 1 {
            continue;
        }
        let g = *guaranteed.get_or_insert_with(|| {
            let mut mask = known;
            for i in 0..layout.orbits.len() {
                if layout.overlap(fa, fb, i) == 0 {
                    mask |= 1 << layout.orbits[i];
                }
            }
            mask
        });
        let (found, failed) = *store.attempts.get(&(o, g)).unwrap_or(&(0, 0));
        if found >= ATTEMPTS || failed >= FAILURES {
            continue;
        }
        let sequence: Vec<usize> = a
            .iter()
            .chain(b)
            .copied()
            .chain(a.iter().rev().map(|&m| ctx.inverse[m]))
            .chain(b.iter().rev().map(|&m| ctx.inverse[m]))
            .collect();
        let s = run(&sequence);
        let seed = check(ctx, layout, &s, o, sequence);
        let tally = store.attempts.entry((o, g)).or_insert((0, 0));
        if seed.is_some() {
            tally.0 += 1;
        } else {
            tally.1 += 1;
        }
        if let Some(seed) = seed {
            let kept = &mut store.seeds[o];
            let redundant = kept.iter().any(|k| {
                k.effect == seed.effect
                    && k.mask & seed.mask == seed.mask
                    && k.moves.len() <= seed.moves.len()
            });
            if !redundant {
                kept.push(seed);
            }
        }
    }
}

/// The seed a state makes for orbit `o`, if it is one: a 3-cycle there (a twist pair for an
/// orbit carried by the frame), and every invariant the parity stage sets left as it was.
fn check(ctx: &Context, layout: &Layout, s: &State, o: usize, moves: Vec<usize>) -> Option<Seed> {
    let k = ctx.k;
    let effect = if ctx.twisty.contains(&o) {
        twist_pair(s, o, k[o])?
    } else {
        Effect::Cycle(three_cycle(s, o, k[o])?)
    };
    for (j, orbit) in s.orbits.iter().enumerate() {
        if ctx.parity_shows[j] && odd(&orbit.pieces) {
            return None;
        }
        let kj = u32::from(k[j]);
        if kj > 1
            && orbit
                .orientations
                .iter()
                .map(|&x| u32::from(x))
                .sum::<u32>()
                % kj
                != 0
        {
            return None;
        }
    }
    let mut mask = 0u128;
    for &j in &layout.orbits {
        if j != o && is_identity(s, j, k[j]) {
            mask |= 1 << j;
        }
    }
    Some(Seed {
        effect,
        moves,
        mask,
    })
}

/// Chooses the order of the hard orbits: the twisty ones first (the parity stage has placed
/// them), then the hard ones, each with seeds that leave alone every orbit before it, the rigid
/// and twisty ones included. Among the orders that work, the one with the least total cost.
fn choose(ctx: &Context, store: &Store) -> Option<Plan> {
    let always: u128 = ctx.rigid.iter().fold(0, |m, &o| m | 1 << o);
    let all_twisty: u128 = ctx.twisty.iter().fold(0, |m, &o| m | 1 << o);
    let best_len = |o: usize, need: u128| -> Option<usize> {
        store.seeds[o]
            .iter()
            .filter(|s| s.mask & need == need)
            .map(|s| s.moves.len())
            .min()
    };
    let mut order: Vec<usize> = Vec::new();
    let mut needs: Vec<(usize, u128)> = Vec::new();
    for &o in ctx.twisty {
        let need = (always | all_twisty) & !(1 << o);
        best_len(o, need)?;
        order.push(o);
        needs.push((o, need));
    }

    // Branch and bound over the orders of the hard orbits.
    /// The branch and bound's state: the orbits to order, the cost of solving one next, and the
    /// cheapest complete order found.
    struct Search<'s> {
        hard: &'s [usize],
        cost: &'s dyn Fn(usize, u128) -> Option<u64>,
        best: Option<(u64, Vec<usize>)>,
        nodes: u64,
    }
    /// Extends the order `path` (`done` has a bit per orbit already solved) by each orbit that
    /// can come next, cheapest first, pruning at the best total so far or once the node limit is
    /// spent.
    fn go(search: &mut Search, done: u128, path: &mut Vec<usize>, cost: u64) {
        search.nodes += 1;
        if search.best.as_ref().is_some_and(|(c, _)| cost >= *c) || search.nodes > MAX_ORDER_NODES {
            return;
        }
        if path.len() == search.hard.len() {
            search.best = Some((cost, path.clone()));
            return;
        }
        let mut next: Vec<(u64, usize)> = search
            .hard
            .iter()
            .filter(|&&o| done >> o & 1 == 0)
            .filter_map(|&o| (search.cost)(o, done).map(|c| (c, o)))
            .collect();
        next.sort_unstable();
        for (c, o) in next {
            path.push(o);
            go(search, done | 1 << o, path, cost + c);
            path.pop();
        }
    }
    let base = always | all_twisty;
    let cost = |o: usize, done: u128| -> Option<u64> {
        let n = ctx.puzzle.orbits[o].pieces.len() as u64;
        best_len(o, done).map(|l| n * l as u64)
    };
    let mut search = Search {
        hard: ctx.hard,
        cost: &cost,
        best: None,
        nodes: 0,
    };
    go(&mut search, base, &mut Vec::new(), 0);
    let (_, hard_order) = search.best?;
    let mut done = base;
    for &o in &hard_order {
        needs.push((o, done));
        done |= 1 << o;
    }
    order.extend(hard_order);

    let mut seeds = vec![Vec::new(); ctx.puzzle.orbits.len()];
    for (o, need) in needs {
        let mut usable: Vec<Seed> = store.seeds[o]
            .iter()
            .filter(|s| s.mask & need == need)
            .cloned()
            .collect();
        usable.sort_by_key(|s| s.moves.len());
        usable.truncate(MAX_SEEDS);
        seeds[o] = usable;
    }
    Some(Plan { order, seeds })
}

/// Whether orbit `o` of `s` is as solved, ignoring orientations that do not show.
fn is_identity(s: &State, o: usize, k: u8) -> bool {
    let orbit = &s.orbits[o];
    orbit
        .pieces
        .iter()
        .enumerate()
        .all(|(i, &p)| p as usize == i)
        && (k <= 1 || orbit.orientations.iter().all(|&x| x % k == 0))
}

/// The 3-cycle orbit `o` of `s` makes, if it is exactly one (pieces twisted in place excluded).
fn three_cycle(s: &State, o: usize, k: u8) -> Option<Cycle> {
    let orbit = &s.orbits[o];
    let mut moved = [0u16; 3];
    let mut count = 0;
    for (i, (&p, &ori)) in orbit.pieces.iter().zip(&orbit.orientations).enumerate() {
        if p as usize != i {
            if count == 3 {
                return None;
            }
            moved[count] = i as u16;
            count += 1;
        } else if k > 1 && ori % k != 0 {
            return None;
        }
    }
    if count != 3 {
        return None;
    }
    let lands = |from: u16| {
        moved
            .iter()
            .copied()
            .find(|&q| orbit.pieces[q as usize] == from)
    };
    let a = moved[0];
    let b = lands(a)?;
    let c = lands(b)?;
    if lands(c)? != a || b == a || c == a || b == c {
        return None;
    }
    let tw = |at: u16| {
        if k > 1 {
            orbit.orientations[at as usize] % k
        } else {
            0
        }
    };
    Some(Cycle::canonical([a, b, c], [tw(b), tw(c), tw(a)]))
}

/// The twist pair orbit `o` of `s` makes, if it is exactly one: no piece moved, two twisted.
fn twist_pair(s: &State, o: usize, k: u8) -> Option<Effect> {
    if k <= 1 {
        return None;
    }
    let orbit = &s.orbits[o];
    let mut found = Vec::new();
    for (i, (&p, &ori)) in orbit.pieces.iter().zip(&orbit.orientations).enumerate() {
        if p as usize != i {
            return None;
        }
        if ori % k != 0 {
            found.push((i as u16, ori % k));
            if found.len() > 2 {
                return None;
            }
        }
    }
    let [(p, a), (q, b)] = found[..] else {
        return None;
    };
    Some(Effect::Pair {
        pos: [p, q],
        twist: [a, b],
    })
}

/// Whether a permutation, given as the piece at each position, is odd.
fn odd(pieces: &[u16]) -> bool {
    let mut seen = vec![false; pieces.len()];
    let mut parity = false;
    for start in 0..pieces.len() {
        let mut i = start;
        let mut len = 0;
        while !seen[i] {
            seen[i] = true;
            i = pieces[i] as usize;
            len += 1;
        }
        if len > 0 && len % 2 == 0 {
            parity = !parity;
        }
    }
    parity
}

/// The order of what `s` does to orbit `o`: the least common multiple of its cycles' lengths,
/// counted on stickers (a cycle whose pieces come back twisted takes longer to close). 0 when it
/// would not fit.
fn restricted_order(s: &State, o: usize, k: u8) -> u64 {
    let orbit = &s.orbits[o];
    let k = u64::from(k.max(1));
    let mut seen = vec![false; orbit.pieces.len()];
    let mut order = 1u64;
    for start in 0..orbit.pieces.len() {
        let (mut i, mut len, mut twist) = (start, 0u64, 0u64);
        while !seen[i] {
            seen[i] = true;
            twist += u64::from(orbit.orientations[i]);
            i = orbit.pieces[i] as usize;
            len += 1;
        }
        if len == 0 {
            continue;
        }
        let closes = len * (k / gcd(twist % k, k));
        order = lcm(order, closes);
        if order > 1 << 20 {
            return 0;
        }
    }
    order
}

/// Greatest common divisor, by Euclid's algorithm.
fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Least common multiple, dividing first so it overflows as late as possible, as when an
/// element's order is built from the orders of its cycles.
fn lcm(a: u64, b: u64) -> u64 {
    a / gcd(a, b) * b
}
