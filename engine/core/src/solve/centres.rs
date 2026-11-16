//! The centres of a cube from 6×6×6: one orbit of each ring by search, the others by 3-cycles
//! that are pure on the centres only (docs/m3-plan.md, "Spike: the centres from 6×6×6,
//! measured", and "The centres from 6×6×6, built").
//!
//! A big cube's centres are orbits of 24 places, four to a face. The spike showed that one
//! orbit alone is solved in about sixteen outer block turns down exact tables, and that a
//! search cannot keep a solved orbit while it solves the next. So:
//!
//! **Rings.** An orbit's *ring* is the shallowest outer block that moves it off a face. Turns
//! no deeper than a ring leave every deeper ring solved (a face turn only turns it on its
//! face). Ring by ring, deepest first, one orbit is solved by search in three phases, each a
//! walk down an exact table over which places hold which colours:
//!
//! 1. the `y` colours onto the `y` axis, by any turn (C(24, 8) sets);
//! 2. the `x` colours onto the `x` axis, by the faces, `y`'s blocks and wide half turns of `x`
//!    and `z`, which keep phase 1;
//! 3. every face its own colour, by the faces and wide half turns (C(24, 12) sets).
//!
//! **Wing parity.** A quarter turn of a block as deep as the ring is an odd permutation of the
//! wings in its deepest slice, and no shallower turn moves those wings oddly. So phase 2, the
//! last with such turns, also ends with that wing orbit even: its table carries the parity.
//! After the last ring every wing orbit is even, which is what pure 3-cycles need to finish
//! the wings, and nothing here changes it afterwards.
//!
//! **The other orbits** are solved by 3-cycles of centres that leave every other centre alone
//! and do anything to corners and wings, which are not solved yet. Such a cycle is a
//! commutator `[x y x⁻¹, z]` of outer blocks and single inner slices whose footprints on the
//! centres meet in one place: with wide turns where a single slice is not needed, the
//! shortest is eight outer block turns for the outermost orbit and ten or twelve for the
//! deeper ones. Conjugating by
//! block turns reaches every 3-cycle of an orbit's places, each by its cheapest form found
//! (a shortest-path search, two turns a conjugation). Commutators and their conjugates are
//! even on every orbit, so the wing parities stay.
//!
//! **Several at once.** Where the halves of such a commutator meet in several centre places,
//! it is a 3-cycle at each, in one orbit or several, for the length of one: a wide turn
//! carries a bar of centres. These are kept too, as they are. After the searches, each step
//! takes, of every 3-cycle and every such commutator, the one that puts the most centres on
//! their faces for its length, a centre taken off its face counting against it. A commutator
//! of two middle slices of an odd cube is left out: it would leave the middle centres turned.
//!
//! The cube must come with its colours' home faces meaning something: an odd cube turned so
//! its middle centres are home (the searches never move them, and a 3-cycle that turns the
//! middle slice turns it back); an even cube as it is, with the
//! corners brought to that frame afterwards by face turns (`solve/mod.rs`).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::compile::CompiledPuzzle;
use crate::notation::Turn;
use crate::state::State;

use super::SolveError;
use super::coord::parity;
use super::moves::{TurnMove, block};
use super::reduce::{BINOM, MaskMove, NONE, bfs, rank, unrank};

/// Places in a centre orbit.
const PLACES: usize = 24;
/// Directed 3-cycles of places, by [`key`]: the least place first.
const KEYS: usize = PLACES * PLACES * PLACES;
/// "No 3-cycle found" in a cost table.
const NO_CYCLE: u16 = u16::MAX;
/// What conjugating a cycle by one block turn adds to its length.
const CONJUGATION: u16 = 2;
/// The most centre places the halves of a combined commutator may meet in.
const SHARED: u32 = 4;
/// The phases of a searched orbit.
const PHASES: usize = 3;
/// The axis whose colours phase 1 sorts.
const Y: usize = 1;
/// The axis whose colours phase 2 sorts.
const X: usize = 0;

/// Where each place's content goes.
type Perm = [u8; PLACES];

/// Every centre a commutator moves: its orbit, where it is, where it goes.
type Moves = Vec<(u8, u8, u8)>;

/// The permutation that moves nothing.
fn identity() -> Perm {
    std::array::from_fn(|p| p as u8)
}

/// `a`, then `b`.
fn then(a: &Perm, b: &Perm) -> Perm {
    std::array::from_fn(|p| b[a[p] as usize])
}

/// The permutation that undoes `a`.
fn undo(a: &Perm) -> Perm {
    let mut out = identity();
    for (p, &t) in a.iter().enumerate() {
        out[t as usize] = p as u8;
    }
    out
}

/// The places a permutation moves.
fn footprint(a: &Perm) -> u32 {
    (0..PLACES)
        .filter(|&p| a[p] as usize != p)
        .map(|p| 1u32 << p)
        .sum()
}

/// The index of the 3-cycle `a → b → c → a`, whichever place it is written from.
fn key(a: usize, b: usize, c: usize) -> usize {
    let (a, b, c) = if a < b && a < c {
        (a, b, c)
    } else if b < c {
        (b, c, a)
    } else {
        (c, a, b)
    };
    (a * PLACES + b) * PLACES + c
}

/// The 3-cycle a permutation is, if it is one.
fn cycle_of(t: &Perm) -> Option<usize> {
    let a = (0..PLACES).find(|&p| t[p] as usize != p)?;
    let b = t[a] as usize;
    let c = t[b] as usize;
    let three = c != a && t[c] as usize == a;
    let rest = (0..PLACES).all(|p| p == a || p == b || p == c || t[p] as usize == p);
    (three && rest).then(|| key(a, b, c))
}

/// One outer block turn and what it does to each centre orbit.
struct BlockTurn {
    /// The turn on the cube.
    turn: Turn,
    /// Its axis.
    axis: usize,
    /// How many layers it turns.
    depth: usize,
    /// Its amount, in quarter turns.
    amount: u32,
    /// Per centre orbit, where each place's content goes.
    perms: Vec<Perm>,
}

/// What the 3-cycle seeds are made of: an outer block turn, or a single inner slice written
/// as two of them.
struct Generator {
    /// Its block turns, in order.
    turns: Vec<usize>,
    /// Its axis.
    axis: usize,
    /// Per centre orbit, where each place's content goes.
    perms: Vec<Perm>,
    /// Per centre orbit, the places it moves.
    footprints: Vec<u32>,
}

/// How a 3-cycle is made.
#[derive(Clone, Copy)]
enum Origin {
    /// Not found.
    None,
    /// A commutator, by its index among the orbit's seeds.
    Seed(u32),
    /// The cycle `parent` between the inverse of block turn `by` and `by`.
    Conjugate {
        /// The block turn after the parent's sequence.
        by: u16,
        /// The parent's key.
        parent: u32,
    },
}

/// One centre orbit and its 3-cycles.
struct Orbit {
    /// Its index among the puzzle's orbits.
    orbit: usize,
    /// The shallowest block that moves it off a face.
    ring: usize,
    /// Each place's face.
    face: [u8; PLACES],
    /// Each place's face's axis.
    axis: [u8; PLACES],
    /// Whether each place's face is the first of its axis.
    first: [bool; PLACES],
    /// Each 3-cycle's length in block turns, by key.
    cost: Vec<u16>,
    /// How each is made.
    origin: Vec<Origin>,
    /// The commutators found, as block turns.
    seeds: Vec<Vec<usize>>,
}

/// The orbit of a ring that is solved by search, with its tables.
struct Searched {
    /// Its index among the centre orbits.
    centre: usize,
    /// The wing orbit whose parity this ring's deepest quarter turns change.
    wings: usize,
    /// Per block turn, the turn on sets of this orbit's places.
    masks: Vec<MaskMove>,
    /// Per phase, the block turns it may make.
    lists: [Vec<usize>; PHASES],
    /// Per block turn, whether it changes the wings' parity.
    flips: Vec<bool>,
    /// Per phase, the distances: by the rank of the set, in phase 2 doubled for the parity.
    tables: [Vec<u8>; PHASES],
}

/// The centres solver of one cube size.
pub struct Centres {
    /// Every outer block turn up to half the cube (on an odd cube, up to its middle slice),
    /// from either end, three amounts each in a row.
    turns: Vec<BlockTurn>,
    /// The centre orbits.
    orbits: Vec<Orbit>,
    /// The searched orbits, deepest ring first.
    searched: Vec<Searched>,
    /// The generators' block turns: what the combined commutators are written in.
    words: Vec<Vec<usize>>,
    /// The commutators whose halves meet in several centre places.
    combined: Vec<Combined>,
}

/// A commutator `[x y x⁻¹, z]` whose halves meet in several centre places: a 3-cycle at each,
/// in one orbit or several, for the length of one.
struct Combined {
    /// Every centre it moves.
    moves: Moves,
    /// Its length in block turns.
    cost: u16,
    /// The generators `x`, `y` and `z`.
    generators: [u16; 3],
}

/// What a step may make.
#[derive(Clone, Copy)]
enum Choice {
    /// A 3-cycle of one orbit, by its key.
    Cycle(usize, usize),
    /// A combined commutator, by its index.
    Combined(usize),
}

/// The inverse of a block turn or generator: both lists hold the three amounts in a row.
fn inverse_index(i: usize) -> usize {
    i - i % 3 + (2 - i % 3)
}

/// Whether a phase may make a turn, among those no deeper than the ring.
fn allowed(phase: usize, t: &BlockTurn) -> bool {
    match phase {
        0 => true,
        1 => t.depth == 1 || t.axis == Y || t.amount == 2,
        _ => t.depth == 1 || t.amount == 2,
    }
}

impl Centres {
    /// The solver for this cube, its cycles found and its tables built, or why there is none.
    pub fn new(puzzle: &CompiledPuzzle) -> Result<Self, String> {
        if puzzle.axes.len() != 3 || puzzle.axes.iter().any(|a| a.order != 4) {
            return Err("the centres solver is for cubes".into());
        }
        let n = puzzle.axes[0].layer_count();
        if n < 6 || puzzle.axes.iter().any(|a| a.layer_count() != n) {
            return Err("the centres solver is for cubes from 6×6×6".into());
        }
        // The searches turn blocks up to half the cube. An odd cube's middle slice, which the
        // 3-cycles of its middle rows need, takes a block one deeper.
        let half = n / 2;
        let depths = n.div_ceil(2);
        let centre_orbits: Vec<usize> = (0..puzzle.orbits.len())
            .filter(|&o| {
                puzzle.orbits[o].pieces.len() == PLACES && puzzle.orbits[o].stickers_per_piece == 1
            })
            .collect();
        let perms_of = |effect: &TurnMove| -> Vec<Perm> {
            centre_orbits
                .iter()
                .map(|&o| std::array::from_fn(|p| effect.orbits[o].targets[p] as u8))
                .collect()
        };
        // Index: ((axis · 2 + end) · depths + depth − 1) · 3 + amount − 1.
        let mut turns = Vec::new();
        let mut effects = Vec::new();
        for axis in 0..3 {
            for end in 0..2 {
                for depth in 1..=depths {
                    for amount in 1..=3 {
                        let layers = if end == 0 {
                            0..=depth - 1
                        } else {
                            n - depth..=n - 1
                        };
                        let effect = TurnMove::new(puzzle, block(axis, layers, amount));
                        turns.push(BlockTurn {
                            turn: effect.turn.clone(),
                            axis,
                            depth,
                            amount,
                            perms: perms_of(&effect),
                        });
                        effects.push(effect);
                    }
                }
            }
        }
        let index = |axis: usize, end: usize, depth: usize, amount: usize| {
            ((axis * 2 + end) * depths + depth - 1) * 3 + amount - 1
        };

        let mut orbits = Vec::new();
        for (c, &o) in centre_orbits.iter().enumerate() {
            let mut face = [0u8; PLACES];
            let mut axis = [0u8; PLACES];
            let mut first = [false; PLACES];
            for p in 0..PLACES {
                let piece = &puzzle.pieces[puzzle.orbits[o].pieces[p]];
                let f = puzzle.stickers[piece.stickers[0]].face;
                let normal = puzzle.faces[f].normal;
                let (a, end) = (0..3)
                    .find_map(|a| {
                        let d = puzzle.axes[a].direction;
                        let dot = normal.x * d.x + normal.y * d.y + normal.z * d.z;
                        (dot.abs() > 0.5).then_some((a, dot > 0.0))
                    })
                    .ok_or("a centre's face lies across no axis")?;
                face[p] = f as u8;
                axis[p] = a as u8;
                first[p] = end;
            }
            let ring = (2..=half)
                .find(|&d| {
                    let t = &turns[index(0, 0, d, 1)].perms[c];
                    (0..PLACES).any(|p| face[t[p] as usize] != face[p])
                })
                .ok_or("a centre orbit no block moves off its face")?;
            orbits.push(Orbit {
                orbit: o,
                ring,
                face,
                axis,
                first,
                cost: vec![NO_CYCLE; KEYS],
                origin: vec![Origin::None; KEYS],
                seeds: Vec::new(),
            });
        }
        if orbits.is_empty() {
            return Err("no centre orbits".into());
        }

        let mut solver = Self {
            turns,
            orbits,
            searched: Vec::new(),
            words: Vec::new(),
            combined: Vec::new(),
        };
        solver.find_cycles(depths, half, &index)?;
        solver.build_tables(puzzle, half, &effects)?;
        Ok(solver)
    }

    /// Finds every orbit's 3-cycles: the commutators `[x y x⁻¹, z]` whose halves meet in one
    /// centre place, then their conjugates by block turns, cheapest first.
    fn find_cycles(
        &mut self,
        depths: usize,
        half: usize,
        index: &impl Fn(usize, usize, usize, usize) -> usize,
    ) -> Result<(), String> {
        let count = self.orbits.len();
        // The generators, three amounts each in a row: the block turns, then the inner slices.
        let mut generators: Vec<Generator> = Vec::new();
        let mut add = |turns: Vec<usize>, all: &[BlockTurn]| {
            let mut perms = vec![identity(); count];
            for &t in &turns {
                for (c, perm) in perms.iter_mut().enumerate() {
                    *perm = then(perm, &all[t].perms[c]);
                }
            }
            generators.push(Generator {
                axis: all[turns[0]].axis,
                footprints: perms.iter().map(footprint).collect(),
                perms,
                turns,
            });
        };
        for t in 0..self.turns.len() {
            add(vec![t], &self.turns);
        }
        for axis in 0..3 {
            for end in 0..2 {
                for slice in 1..depths {
                    for amount in 1..=3 {
                        // The block down to the slice, then the block above it back.
                        add(
                            vec![
                                index(axis, end, slice + 1, amount),
                                index(axis, end, slice, 4 - amount),
                            ],
                            &self.turns,
                        );
                    }
                }
            }
        }
        let length = |g: usize| generators[g].turns.len() as u16;
        // Whether a generator turns an odd cube's middle slice, and with it the middle
        // centres: its first block turn is then deeper than half the cube.
        let middle: Vec<bool> = generators
            .iter()
            .map(|g| self.turns[g.turns[0]].depth > half)
            .collect();

        // Seeds. Two halves that meet in one place make a 3-cycle there and nothing else.
        let mut combined: HashMap<Moves, (u16, [u16; 3])> = HashMap::new();
        for x in 0..generators.len() {
            for y in 0..generators.len() {
                if generators[x].axis == generators[y].axis {
                    continue;
                }
                let (gx, gy, gxi) = (
                    &generators[x],
                    &generators[y],
                    &generators[inverse_index(x)],
                );
                let half: Vec<Perm> = (0..count)
                    .map(|c| then(&then(&gx.perms[c], &gy.perms[c]), &gxi.perms[c]))
                    .collect();
                let prints: Vec<u32> = half.iter().map(footprint).collect();
                for z in 0..generators.len() {
                    let gz = &generators[z];
                    if middle[y] && middle[z] {
                        // Two middle slices do not commute on the middle centres: such a
                        // commutator would leave them turned.
                        continue;
                    }
                    let shared: u32 = (0..count)
                        .map(|c| (prints[c] & gz.footprints[c]).count_ones())
                        .sum();
                    if shared == 0 || shared > SHARED {
                        continue;
                    }
                    let gzi = &generators[inverse_index(z)];
                    let effect: Vec<Perm> = (0..count)
                        .map(|c| {
                            let h = &half[c];
                            then(&then(&then(h, &gz.perms[c]), &undo(h)), &gzi.perms[c])
                        })
                        .collect();
                    if shared > 1 {
                        // Several 3-cycles at once: kept whole, the shortest for each effect.
                        let moves: Moves = (0..count)
                            .flat_map(|c| {
                                let e = effect[c];
                                (0..PLACES)
                                    .filter(move |&p| e[p] as usize != p)
                                    .map(move |p| (c as u8, p as u8, e[p]))
                            })
                            .collect();
                        let cost = 2 * (2 * length(x) + length(y)) + 2 * length(z);
                        if combined.get(&moves).is_none_or(|&(l, _)| cost < l) {
                            combined.insert(moves, (cost, [x as u16, y as u16, z as u16]));
                        }
                        continue;
                    }
                    let moved: Vec<usize> =
                        (0..count).filter(|&c| effect[c] != identity()).collect();
                    let [c] = moved[..] else { continue };
                    let Some(k) = cycle_of(&effect[c]) else {
                        continue;
                    };
                    let cost = 2 * (2 * length(x) + length(y)) + 2 * length(z);
                    let orbit = &mut self.orbits[c];
                    if cost >= orbit.cost[k] {
                        continue;
                    }
                    let order = [
                        x,
                        y,
                        inverse_index(x),
                        z,
                        x,
                        inverse_index(y),
                        inverse_index(x),
                        inverse_index(z),
                    ];
                    let sequence = order
                        .iter()
                        .flat_map(|&g| generators[g].turns.iter().copied())
                        .collect();
                    orbit.cost[k] = cost;
                    orbit.origin[k] = Origin::Seed(orbit.seeds.len() as u32);
                    orbit.seeds.push(sequence);
                }
            }
        }

        // In a fixed order, so the same cube always gets the same answers.
        let mut combined: Vec<Combined> = combined
            .into_iter()
            .map(|(moves, (cost, generators))| Combined {
                moves,
                cost,
                generators,
            })
            .collect();
        combined.sort_by(|a, b| (a.cost, &a.moves).cmp(&(b.cost, &b.moves)));
        self.combined = combined;
        self.words = generators.iter().map(|g| g.turns.clone()).collect();

        // Conjugates: `g⁻¹ S g` cycles the places `g` takes the cycle of `S` to.
        for c in 0..count {
            let mut queue: BinaryHeap<Reverse<(u16, usize)>> = (0..KEYS)
                .filter(|&k| self.orbits[c].cost[k] != NO_CYCLE)
                .map(|k| Reverse((self.orbits[c].cost[k], k)))
                .collect();
            while let Some(Reverse((cost, k))) = queue.pop() {
                if cost > self.orbits[c].cost[k] {
                    continue;
                }
                let places = [k / (PLACES * PLACES), k / PLACES % PLACES, k % PLACES];
                for (g, turn) in self.turns.iter().enumerate() {
                    let [a, b, d] = places.map(|p| turn.perms[c][p] as usize);
                    let to = key(a, b, d);
                    let orbit = &mut self.orbits[c];
                    if cost + CONJUGATION < orbit.cost[to] {
                        orbit.cost[to] = cost + CONJUGATION;
                        orbit.origin[to] = Origin::Conjugate {
                            by: g as u16,
                            parent: k as u32,
                        };
                        queue.push(Reverse((cost + CONJUGATION, to)));
                    }
                }
            }
            let found = self.orbits[c]
                .cost
                .iter()
                .filter(|&&x| x != NO_CYCLE)
                .count();
            if found != PLACES * (PLACES - 1) * (PLACES - 2) / 3 {
                return Err(format!(
                    "only {found} of a centre orbit's 3-cycles were found"
                ));
            }
        }
        Ok(())
    }

    /// Chooses each ring's searched orbit (the one whose 3-cycles are longest) and builds its
    /// tables.
    fn build_tables(
        &mut self,
        puzzle: &CompiledPuzzle,
        depths: usize,
        effects: &[TurnMove],
    ) -> Result<(), String> {
        for ring in (2..=depths).rev() {
            let Some(centre) = (0..self.orbits.len())
                .filter(|&c| self.orbits[c].ring == ring)
                .max_by_key(|&c| {
                    self.orbits[c]
                        .cost
                        .iter()
                        .filter(|&&x| x != NO_CYCLE)
                        .map(|&x| u64::from(x))
                        .sum::<u64>()
                })
            else {
                continue;
            };
            // The wings a quarter turn this deep moves oddly, and one less deep does not.
            let odd = |t: usize, o: usize| {
                effects[t].orbits[o]
                    .cycles
                    .iter()
                    .map(|c| c.len() - 1)
                    .sum::<usize>()
                    % 2
                    == 1
            };
            let (deep, shallow) = (
                (ring - 1) * 3,
                (ring - 2) * 3, // Axis 0, end 0, a quarter turn.
            );
            let wings = (0..puzzle.orbits.len())
                .find(|&o| {
                    puzzle.orbits[o].pieces.len() == PLACES
                        && puzzle.orbits[o].stickers_per_piece == 2
                        && odd(deep, o)
                        && !odd(shallow, o)
                })
                .ok_or("a ring without its wing orbit")?;
            let orbit = &self.orbits[centre];
            let masks: Vec<MaskMove> = self
                .turns
                .iter()
                .map(|t| MaskMove::new(&t.perms[centre]))
                .collect();
            let lists: [Vec<usize>; PHASES] = std::array::from_fn(|phase| {
                (0..self.turns.len())
                    .filter(|&t| self.turns[t].depth <= ring && allowed(phase, &self.turns[t]))
                    .collect()
            });
            let flips: Vec<bool> = self
                .turns
                .iter()
                .map(|t| t.depth == ring && t.amount != 2)
                .collect();
            let goals = Self::goals(orbit);
            let sets = |k: usize| BINOM[PLACES][k] as usize;
            let first = bfs(sets(8), [rank(goals[0]) as usize], |i, out| {
                let mask = unrank(i as u32, PLACES, 8);
                for &t in &lists[0] {
                    if out(rank(masks[t].apply(mask)) as usize) {
                        return;
                    }
                }
            });
            let second = bfs(2 * sets(8), [2 * rank(goals[1]) as usize], |i, out| {
                let mask = unrank((i / 2) as u32, PLACES, 8);
                for &t in &lists[1] {
                    let to = 2 * rank(masks[t].apply(mask)) as usize;
                    if out(to + ((i % 2) ^ usize::from(flips[t]))) {
                        return;
                    }
                }
            });
            let third = bfs(sets(12), [rank(goals[2]) as usize], |i, out| {
                let mask = unrank(i as u32, PLACES, 12);
                for &t in &lists[2] {
                    if out(rank(masks[t].apply(mask)) as usize) {
                        return;
                    }
                }
            });
            self.searched.push(Searched {
                centre,
                wings,
                masks,
                lists,
                flips,
                tables: [first, second, third],
            });
        }
        Ok(())
    }

    /// Each phase's goal for an orbit: the places of the `y` axis, of the `x` axis, and of
    /// each axis's first face.
    fn goals(orbit: &Orbit) -> [u32; PHASES] {
        let set = |keep: &dyn Fn(usize) -> bool| -> u32 {
            (0..PLACES).filter(|&p| keep(p)).map(|p| 1u32 << p).sum()
        };
        [
            set(&|p| orbit.axis[p] as usize == Y),
            set(&|p| orbit.axis[p] as usize == X),
            set(&|p| orbit.first[p]),
        ]
    }

    /// Where the pieces of each phase's goal are now: the sets the tables are over.
    fn sets(orbit: &Orbit, state: &State) -> [u32; PHASES] {
        let pieces = &state.orbits[orbit.orbit].pieces;
        let set = |keep: &dyn Fn(usize) -> bool| -> u32 {
            (0..PLACES)
                .filter(|&p| keep(pieces[p] as usize))
                .map(|p| 1u32 << p)
                .sum()
        };
        [
            set(&|h| orbit.axis[h] as usize == Y),
            set(&|h| orbit.axis[h] as usize == X),
            set(&|h| orbit.first[h]),
        ]
    }

    /// Makes a block turn on the state and notes it.
    fn make(&self, puzzle: &CompiledPuzzle, state: &mut State, t: usize, out: &mut Vec<Turn>) {
        let turn = &self.turns[t].turn;
        state.apply_turn(puzzle, turn.axis, turn.layers.clone(), turn.amount);
        out.push(turn.clone());
    }

    /// Appends a 3-cycle's block turns.
    fn sequence(&self, c: usize, k: usize, out: &mut Vec<usize>) {
        match self.orbits[c].origin[k] {
            Origin::None => unreachable!("only cycles that were found are asked for"),
            Origin::Seed(s) => out.extend(&self.orbits[c].seeds[s as usize]),
            Origin::Conjugate { by, parent } => {
                out.push(inverse_index(by as usize));
                self.sequence(c, parent as usize, out);
                out.push(by as usize);
            }
        }
    }

    /// Solves one ring's searched orbit: down each phase's table in turn.
    fn search(
        &self,
        puzzle: &CompiledPuzzle,
        state: &mut State,
        searched: &Searched,
        out: &mut Vec<Turn>,
    ) -> Result<(), SolveError> {
        let orbit = &self.orbits[searched.centre];
        for phase in 0..PHASES {
            let mut mask = Self::sets(orbit, state)[phase];
            let wings: Vec<u8> = state.orbits[searched.wings]
                .pieces
                .iter()
                .map(|&p| p as u8)
                .collect();
            let mut odd = usize::from(phase == 1 && parity(&wings) == 1);
            let table = &searched.tables[phase];
            let at = |mask: u32, odd: usize| {
                if phase == 1 {
                    2 * rank(mask) as usize + odd
                } else {
                    rank(mask) as usize
                }
            };
            let mut left = table[at(mask, odd)];
            if left == NONE {
                return Err(SolveError::Failed(format!(
                    "a centre orbit cannot reach the goal of phase {}",
                    phase + 1
                )));
            }
            while left > 0 {
                let step = searched.lists[phase].iter().find_map(|&t| {
                    let to = searched.masks[t].apply(mask);
                    let parity = odd ^ usize::from(phase == 1 && searched.flips[t]);
                    (table[at(to, parity)] == left - 1).then_some((t, to, parity))
                });
                let (t, to, parity) = step.expect("an exact table has a way down");
                self.make(puzzle, state, t, out);
                (mask, odd, left) = (to, parity, left - 1);
            }
        }
        Ok(())
    }

    /// One step of the centres left after the searches: of every orbit's 3-cycles and every
    /// combined commutator, the one that puts the most centres on their faces for its length
    /// (a centre taken off its face counts against it). `false` once every centre is home.
    fn step(
        &self,
        puzzle: &CompiledPuzzle,
        state: &mut State,
        out: &mut Vec<Turn>,
    ) -> Result<bool, SolveError> {
        let colours: Vec<[u8; PLACES]> = self
            .orbits
            .iter()
            .map(|orbit| {
                let pieces = &state.orbits[orbit.orbit].pieces;
                std::array::from_fn(|p| orbit.face[pieces[p] as usize])
            })
            .collect();
        let wrong = |c: usize, p: usize| colours[c][p] != self.orbits[c].face[p];
        if !(0..self.orbits.len()).any(|c| (0..PLACES).any(|p| wrong(c, p))) {
            return Ok(false);
        }
        // The best so far: centres gained, length, which.
        let mut best: Option<(i32, i32, Choice)> = None;
        let mut offer = |gain: i32, cost: u16, choice: Choice| {
            let cost = i32::from(cost);
            let better = best
                .is_none_or(|(g, l, _)| gain * l > g * cost || (gain * l == g * cost && gain > g));
            if gain > 0 && better {
                best = Some((gain, cost, choice));
            }
        };
        for (c, orbit) in self.orbits.iter().enumerate() {
            let colour = &colours[c];
            // a → b → d → a: the content of a goes to b, of b to d, of d to a.
            for a in (0..PLACES).filter(|&a| wrong(c, a)) {
                for b in (0..PLACES).filter(|&b| b != a && wrong(c, b)) {
                    if orbit.face[b] != colour[a] {
                        continue;
                    }
                    for d in (0..PLACES).filter(|&d| d != a && d != b) {
                        let gain = 1
                            + i32::from(orbit.face[d] == colour[b])
                            + i32::from(orbit.face[a] == colour[d])
                            - i32::from(!wrong(c, d));
                        let k = key(a, b, d);
                        if orbit.cost[k] != NO_CYCLE {
                            offer(gain, orbit.cost[k], Choice::Cycle(c, k));
                        }
                    }
                }
            }
        }
        for (i, combined) in self.combined.iter().enumerate() {
            let gain: i32 = combined
                .moves
                .iter()
                .map(|&(c, from, to)| {
                    let (c, from, to) = (c as usize, from as usize, to as usize);
                    let colour = colours[c][from];
                    i32::from(self.orbits[c].face[to] == colour)
                        - i32::from(self.orbits[c].face[from] == colour)
                })
                .sum();
            offer(gain, combined.cost, Choice::Combined(i));
        }
        let Some((_, _, choice)) = best else {
            return Err(SolveError::Failed(
                "nothing places a centre that is out of place".into(),
            ));
        };
        let mut turns = Vec::new();
        match choice {
            Choice::Cycle(c, k) => self.sequence(c, k, &mut turns),
            Choice::Combined(i) => {
                let [x, y, z] = self.combined[i].generators.map(usize::from);
                let (xi, yi, zi) = (inverse_index(x), inverse_index(y), inverse_index(z));
                for g in [x, y, xi, z, x, yi, xi, zi] {
                    turns.extend(&self.words[g]);
                }
            }
        }
        for t in turns {
            self.make(puzzle, state, t, out);
        }
        Ok(true)
    }

    /// Solves every centre orbit of `state` by look (each face's centres one colour, the home
    /// colour) and leaves every wing orbit an even permutation. Returns the turns, already
    /// made on `state`. An odd cube must come with its middle centres home.
    pub fn solve(
        &self,
        puzzle: &CompiledPuzzle,
        state: &mut State,
    ) -> Result<Vec<Turn>, SolveError> {
        let mut out = Vec::new();
        for searched in &self.searched {
            self.search(puzzle, state, searched, &mut out)?;
        }
        while self.step(puzzle, state, &mut out)? {}
        Ok(out)
    }

    /// Whether every centre shows its face's colour and every wing orbit is even: what
    /// [`Centres::solve`] promises.
    pub fn done(&self, puzzle: &CompiledPuzzle, state: &State) -> bool {
        let centres = self.orbits.iter().all(|orbit| {
            let pieces = &state.orbits[orbit.orbit].pieces;
            (0..PLACES).all(|p| orbit.face[pieces[p] as usize] == orbit.face[p])
        });
        let wings = (0..puzzle.orbits.len())
            .filter(|&o| {
                puzzle.orbits[o].pieces.len() == PLACES && puzzle.orbits[o].stickers_per_piece == 2
            })
            .all(|o| {
                let pieces: Vec<u8> = state.orbits[o].pieces.iter().map(|&p| p as u8).collect();
                parity(&pieces) == 0
            });
        centres && wings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::rng::Rng;

    #[test]
    fn a_cycle_has_one_key_whichever_place_it_starts_from() {
        assert_eq!(key(3, 7, 5), key(7, 5, 3));
        assert_eq!(key(3, 7, 5), key(5, 3, 7));
        assert_ne!(key(3, 7, 5), key(3, 5, 7));
    }

    #[test]
    fn the_amounts_of_a_turn_invert_in_place() {
        assert_eq!(inverse_index(6), 8);
        assert_eq!(inverse_index(7), 7);
        assert_eq!(inverse_index(8), 6);
    }

    /// The tables take seconds in a debug build, so this runs with `--ignored` (CI runs it in
    /// release).
    #[test]
    #[ignore]
    fn the_centres_of_big_cubes_are_solved_and_the_wings_left_even() {
        for n in [6usize, 7, 8] {
            let p = compile(&cube(n as u32).unwrap()).unwrap();
            let solver = Centres::new(&p).unwrap();
            // With wide turns the shortest cycle is eight block turns.
            let shortest = |o: &Orbit| *o.cost.iter().min().unwrap();
            let costs: Vec<u16> = solver.orbits.iter().map(shortest).collect();
            println!("{n}: shortest 3-cycle of each centre orbit {costs:?}");
            assert_eq!(costs.iter().min(), Some(&8), "{n}");
            let mut rng = Rng::new(n as u64);
            for _ in 0..5 {
                let mut s = State::solved(&p);
                let mut made = 0;
                while made < 200 {
                    // Blocks short of the middle slice, so an odd cube's middle centres stay
                    // home.
                    let t = &solver.turns[rng.below(solver.turns.len())];
                    if t.depth <= n / 2 {
                        s.apply_turn(&p, t.turn.axis, t.turn.layers.clone(), t.turn.amount);
                        made += 1;
                    }
                }
                let before = s.clone();
                let turns = solver.solve(&p, &mut s).unwrap();
                assert!(solver.done(&p, &s), "{n}");
                // An odd cube's middle centres are where they were.
                for (o, orbit) in p.orbits.iter().enumerate() {
                    if orbit.pieces.len() == 6 {
                        assert_eq!(s.orbits[o].pieces, before.orbits[o].pieces, "{n}");
                    }
                }
                let mut again = before;
                super::super::moves::apply_turns(&p, &mut again, &turns);
                assert_eq!(again, s, "{n}: the turns returned are the turns made");
            }
        }
    }
}
