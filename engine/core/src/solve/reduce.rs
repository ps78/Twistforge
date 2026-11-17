//! True reduction for the 4×4×4: the centres one colour per face, the wings paired into edges,
//! then the cube solved as the 3×3×3 it has become (docs/m3-plan.md, "Plan: true N×N
//! reduction").
//!
//! The staged solver places everything but the corners with pure 3-cycles, eight moves or more
//! each. Reduction is shorter because its first stages need not be pure: while the centres are
//! built, the wings and corners may go anywhere, and while the edges are paired, the corners may.
//!
//! **The model.** The searches see each centre place's colour and each wing's place, nothing
//! else. Their moves are the outer block turns (a face, or a face with the layer under it),
//! which the half-turn metric on big cubes counts as one each. Every table below is an exact
//! distance table over a projection of that model, made by applying the compiled turns.
//!
//! **Wing classes.** Turning only the faces, with the `z` faces by halves, splits the 24 wing
//! places into two sets of twelve that never mix, as edge orientation does on a 3×3×3 (found
//! from the turns, not assumed). The two wings of an edge belong to different classes, so once
//! every wing is in its own class, two wings that meet in a slot meet the right way round: the
//! searches never leave an edge flipped alone (the finishing sequences may, hence OLL parity).
//!
//! **The phases** (docs/m3-plan.md, "The 4×4×4, built", has their lengths):
//!
//! 1. *One pair of opposite colours onto one axis.* The whole cube is first turned (a frame,
//!    as every solver here does) so that axis is `y`, choosing the pair and the frame closest
//!    to done. Any turn. C(24, 8) = 735 471 states.
//! 2. *The other two pairs onto `x` and `z`.* Turns that keep phase 1: every face, the wide
//!    turns of `y`, wide half turns of `x` and `z`. C(16, 8) = 12 870.
//! 3. *Every wing into its class.* Turns that keep the centres on their axes: every face, every
//!    wide half turn. C(24, 12) = 2 704 156.
//! 4. *Eight edges paired.* Turns that keep the classes: the faces (`z`'s by halves) and every
//!    wide half turn. Four edges at a time, those closest to paired, keeping the edges already
//!    paired, bounded by a table over four edges' wings with the edges' labels forgotten
//!    (495 · 11 880 = 5 880 600 states, the same for any four edges). Turns that are not wide
//!    never part a pair. A step that cannot pair four within its budget only keeps what is
//!    paired, and the finisher pairs the rest. The step that leaves the last edges also ends
//!    where phase 6 can solve the centres (below).
//! 5. *The last edges, by sequences.* A search for them (10–12 moves deep with eight pairs kept)
//!    does not finish in time, so they are paired as people pair them: `Uw' R U R' F R' F' R
//!    Uw`, which swaps one wing between two slots and keeps the centres and every other pair,
//!    turned all 24 ways and inverted, after whichever setup of up to three face turns pairs
//!    the most edges.
//! 6. *The centres*, by face turns and the sequences of up to four turns that keep every pair
//!    (found by enumeration when the solver is built), down an exact cost table over the
//!    centres (70³ arrangements, one table for each way the pairs can lie on the axes, built
//!    on first use). Those sequences reach a sixth of the arrangements, an invariant (longer
//!    ones add none), so phase 4 ends inside that sixth.
//! 7. *Parity.* An edge flipped alone (OLL parity: the finishing sequences move wings between
//!    classes) or the edges an odd permutation against the corners (PLL parity) is no 3×3×3
//!    state. One sequence for each fixes it, both checked on the solved puzzle when the solver
//!    is built.
//! 8. *The 3×3×3.* The cube, turned so its centres are home, is read by look as a compiled
//!    3×3×3 and solved by two-phase; its face turns are the big cube's outer layers. The
//!    correspondence is checked turn by turn on the solved puzzles when the solver is built.
//!
//! The answer is checked by look like every other (`solve/mod.rs`), and whatever this module
//! cannot do it reports as a failure, so the staged solver and then commutators take over.
//!
//! It also holds what the 5×5×5's reduction ([`super::reduce5`]) shares: the rank functions,
//! the four-wing index, the table fill, the search (over any move type, [`Blocked`]) and the
//! reading as a 3×3×3 ([`Skeleton`]).

use std::ops::ControlFlow;

use crate::appearance::Appearance;
use crate::compile::{CompiledPuzzle, compile};
use crate::cube::cube;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::state::State;

use super::SolveError;
use super::coord::parity;
use super::moves::{Rotation, TurnMove, apply_turns, block, inverse};
use super::twophase::{CubeParts, TwoPhase};

/// "No distance": a projection the moves cannot bring to its goal.
pub(super) const NONE: u8 = u8::MAX;
/// The size of cube this module reduces.
const SIZE: usize = 4;
/// Places in each wing class.
const CLASS: usize = 12;
/// Arrangements of one axis's eight centres: which four hold one colour.
const AXIS_CENTRES: usize = 70;
/// The longest pair-keeping centre sequence enumerated.
const CENTRE_WORD: usize = 4;
/// The longest setup before a last-two-edges sequence.
const SETUP: usize = 3;
/// Edges left for the last-two-edges sequences.
const LAST_EDGES: usize = 4;
/// Nodes one pairing step may visit for one choice of edges before the next is tried.
const STEP_BUDGET: u64 = 1_000_000;
/// Choices of edges a pairing step tries.
const TRIES: usize = 3;
/// Nodes one search may visit before it gives up.
const BUDGET: u64 = 60_000_000;
/// The deepest one search goes.
const MAX_DEPTH: u32 = 24;
/// Progress is reported every this many nodes, and cancellation honoured.
const REPORT_EVERY: u64 = 1 << 16;
/// The axes, by their index in the cube's definition.
const X: usize = 0;
/// See [`X`].
const Y: usize = 1;
/// See [`X`].
const Z: usize = 2;

/// `C(n, k)` for `n, k ≤ 24`, built at compile time for the rank functions' inner loops.
pub(super) const BINOM: [[u32; 25]; 25] = {
    let mut t = [[0u32; 25]; 25];
    let mut n = 0;
    while n < 25 {
        t[n][0] = 1;
        let mut k = 1;
        while k <= n {
            t[n][k] = t[n - 1][k - 1] + if k < n { t[n - 1][k] } else { 0 };
            k += 1;
        }
        n += 1;
    }
    t
};

/// The rank of a set of positions among sets of its size (the combinatorial number system, as
/// `coord::rank_combination`, with the table above instead of a product per term).
pub(super) fn rank(mut mask: u32) -> u32 {
    let mut r = 0;
    let mut k = 0;
    while mask != 0 {
        let i = mask.trailing_zeros() as usize;
        k += 1;
        r += BINOM[i][k];
        mask &= mask - 1;
    }
    r
}

/// The set of `k` positions from `0..n` with this rank.
pub(super) fn unrank(mut r: u32, n: usize, mut k: usize) -> u32 {
    let mut mask = 0;
    for i in (0..n).rev() {
        if k == 0 {
            break;
        }
        if r >= BINOM[i][k] {
            r -= BINOM[i][k];
            mask |= 1 << i;
            k -= 1;
        }
    }
    mask
}

/// Ordered choices of four places from twelve.
pub(super) const ORDERED4: usize = 11_880;
/// Four edges' wings with the edges' labels forgotten: a set of four A-places, and the
/// B-place matched with each in ascending order.
pub(super) const QUADS: usize = 495 * ORDERED4;

/// The rank of distinct places from twelve, in order (12·11·… choices).
pub(super) fn rank_ordered(places: &[usize]) -> usize {
    let mut r = 0;
    for (i, &p) in places.iter().enumerate() {
        let smaller = places[..i].iter().filter(|&&q| q < p).count();
        r = r * (12 - i) + (p - smaller);
    }
    r
}

/// The four places with this rank (the inverse of [`rank_ordered`] for four).
pub(super) fn unrank_ordered4(mut r: usize) -> [usize; 4] {
    let mut digits = [0; 4];
    for i in (0..4).rev() {
        digits[i] = r % (12 - i);
        r /= 12 - i;
    }
    let mut out = [0; 4];
    let mut used = 0u16;
    for i in 0..4 {
        // The digits[i]-th free place.
        let mut d = digits[i];
        let mut p = 0;
        loop {
            if used & (1 << p) == 0 {
                if d == 0 {
                    break;
                }
                d -= 1;
            }
            p += 1;
        }
        used |= 1 << p;
        out[i] = p;
    }
    out
}

/// The index of four edges' wings with their labels forgotten (see [`QUADS`]).
pub(super) fn quad_index(a: [usize; 4], b: [usize; 4]) -> usize {
    let mut pairs = [(a[0], b[0]), (a[1], b[1]), (a[2], b[2]), (a[3], b[3])];
    pairs.sort_unstable();
    let mask: u32 = pairs.iter().map(|&(x, _)| 1 << x).sum();
    rank(mask) as usize * ORDERED4 + rank_ordered(&pairs.map(|(_, y)| y))
}

/// The wings of a quad index, labelled in ascending order of A-place.
pub(super) fn quad_unindex(i: usize) -> ([usize; 4], [usize; 4]) {
    let mask = unrank((i / ORDERED4) as u32, 12, 4);
    let mut a = [0; 4];
    let mut k = 0;
    for p in 0..12 {
        if mask & (1 << p) != 0 {
            a[k] = p;
            k += 1;
        }
    }
    (a, unrank_ordered4(i % ORDERED4))
}

/// A permutation of up to 24 places applied to bitmasks of them a byte at a time.
#[derive(Clone)]
pub(super) struct MaskMove(Box<[[u32; 256]; 3]>);

impl MaskMove {
    /// The mask move of `target`: the content of place `p` goes to `target[p]`.
    pub(super) fn new(target: &[u8]) -> Self {
        let mut lut = Box::new([[0u32; 256]; 3]);
        for (byte, table) in lut.iter_mut().enumerate() {
            for (value, out) in table.iter_mut().enumerate() {
                for bit in 0..8 {
                    let p = byte * 8 + bit;
                    if value & (1 << bit) != 0 && p < target.len() {
                        *out |= 1 << target[p];
                    }
                }
            }
        }
        Self(lut)
    }

    /// `mask` with every place moved.
    pub(super) fn apply(&self, mask: u32) -> u32 {
        self.0[0][(mask & 255) as usize]
            | self.0[1][((mask >> 8) & 255) as usize]
            | self.0[2][((mask >> 16) & 255) as usize]
    }
}

/// Exact distances to `goals` over `size` indices by breadth-first search, where
/// `neighbours(i, out)` calls `out` with every index one move from `i` until `out` returns true.
/// The search scans the table depth by depth, so it holds nothing but the table. Once most
/// entries are filled it scans the empty ones instead, each looking for one neighbour at the
/// current depth (the moves are closed under inverses, so a neighbour's neighbour is itself),
/// which stops at the first it finds.
pub(super) fn bfs(
    size: usize,
    goals: impl IntoIterator<Item = usize>,
    neighbours: impl Fn(usize, &mut dyn FnMut(usize) -> bool),
) -> Vec<u8> {
    let mut t = vec![NONE; size];
    let mut filled = 0;
    for g in goals {
        if t[g] == NONE {
            t[g] = 0;
            filled += 1;
        }
    }
    let mut depth = 0u8;
    loop {
        let mut grew = 0;
        if filled * 2 < size {
            for i in 0..size {
                if t[i] != depth {
                    continue;
                }
                neighbours(i, &mut |j| {
                    if t[j] == NONE {
                        t[j] = depth + 1;
                        grew += 1;
                    }
                    false
                });
            }
        } else {
            for i in 0..size {
                if t[i] != NONE {
                    continue;
                }
                let mut found = false;
                neighbours(i, &mut |j| {
                    found = t[j] == depth;
                    found
                });
                if found {
                    t[i] = depth + 1;
                    grew += 1;
                }
            }
        }
        if grew == 0 {
            return t;
        }
        filled += grew;
        depth += 1;
    }
}

/// One turn the searches may make, with what it does to the centres and wings.
#[derive(Clone)]
struct Move {
    /// The turn on the big cube.
    turn: Turn,
    /// Its axis.
    axis: usize,
    /// Which of the axis's four blocks it turns (the tip's face, the far face, the two wide
    /// turns): moves of one axis commute, so the searches take them in this order only.
    block: usize,
    /// Centre place → where its content goes.
    centres: Vec<u8>,
    /// Wing place → where its content goes.
    wings: Vec<u8>,
    /// [`Move::centres`] on masks.
    centre_mask: MaskMove,
    /// [`Move::wings`] on masks.
    wing_mask: MaskMove,
}

impl Move {
    /// Whether this is a face turn (a single outer layer), not a wide one.
    fn is_face(&self) -> bool {
        self.block < 2
    }
}

/// What [`ida`] needs of a move to skip orders that come to the same: one axis's blocks commute,
/// so a search takes them in block order, each block once.
pub(super) trait Blocked {
    /// The move's axis.
    fn axis(&self) -> usize;
    /// Which block of that axis it turns.
    fn block(&self) -> usize;
}

impl Blocked for Move {
    /// See [`Move::axis`].
    fn axis(&self) -> usize {
        self.axis
    }

    /// See [`Move::block`].
    fn block(&self) -> usize {
        self.block
    }
}

/// The searches' model of the cube: each centre place's colour (as the face it belongs on) and
/// each wing's place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Node {
    /// Centre place → the face its colour belongs on.
    colour: [u8; 24],
    /// Wing (by home place) → its place now.
    wing: [u8; 24],
}

/// A fixed sequence of turns, with what it does to the centres and wings.
struct Sequence {
    /// The turns.
    turns: Vec<Turn>,
    /// Wing place → where its content goes.
    wings: [u8; 24],
    /// Centre place → where its content goes.
    centres: [u8; 24],
    /// [`Sequence::centres`] on masks.
    centre_mask: MaskMove,
}

impl Sequence {
    /// The sequence of `turns`, its effect read off the solved state.
    fn new(puzzle: &CompiledPuzzle, turns: Vec<Turn>, wings: usize, centres: usize) -> Self {
        let mut s = State::solved(puzzle);
        apply_turns(puzzle, &mut s, &turns);
        let target = |orbit: usize| -> [u8; 24] {
            let mut t = [0u8; 24];
            for (place, &piece) in s.orbits[orbit].pieces.iter().enumerate() {
                t[piece as usize] = place as u8;
            }
            t
        };
        let (wings, centres) = (target(wings), target(centres));
        Self {
            turns,
            wings,
            centres,
            centre_mask: MaskMove::new(&centres),
        }
    }

    /// A node after this sequence.
    fn apply(&self, node: &Node) -> Node {
        Node {
            colour: permute(&node.colour, &self.centres),
            wing: node.wing.map(|w| self.wings[w as usize]),
        }
    }
}

/// One step of the centre phase: a search move, or a sequence that keeps every pair.
#[derive(Clone, Copy, Debug)]
enum CentreStep {
    /// A search move, by index.
    Move(usize),
    /// A pair-keeping sequence, by index.
    Sequence(usize),
}

/// Which pair of opposite colours (named by the axis whose faces they belong on) lies on each
/// axis once phase 2 is done. The pair on `y` is phase 1's.
type Assignment = [usize; 3];

/// The tables and checks that reduce a 4×4×4, built once per puzzle.
pub struct Reduction {
    /// The corners' orbit of the big cube.
    corners: usize,
    /// The wings' orbit.
    wings_orbit: usize,
    /// The centres' orbit.
    centres_orbit: usize,
    /// Every search move: per axis, the face at the tip, the face at the end, and the two wide
    /// turns, each by a quarter, a half and three quarters.
    moves: Vec<Move>,
    /// The moves of each phase, as indices into `moves`.
    phase1: Vec<usize>,
    /// See [`Reduction::phase1`].
    phase2: Vec<usize>,
    /// See [`Reduction::phase1`].
    phase3: Vec<usize>,
    /// See [`Reduction::phase1`].
    phase4: Vec<usize>,
    /// Face → the axis it lies on.
    face_axis: Vec<usize>,
    /// Axis → its two faces (the tip's first).
    axis_faces: [[u8; 2]; 3],
    /// Centre home place → the face its colour belongs on.
    centre_face: Vec<u8>,
    /// Axis → mask of the centre places on its two faces.
    axis_mask: [u32; 3],
    /// Axis → its eight centre places, ascending.
    axis_places: [[u8; 8]; 3],
    /// Centre place → its index among the sixteen off `y`; `u8::MAX` for places on `y`.
    side_index: Vec<u8>,
    /// Phase 2's moves on the sixteen side places.
    side_moves: Vec<MaskMove>,
    /// The class-A wing places as a mask.
    class_mask: u32,
    /// Wing place → its index among its class's places.
    class_index: Vec<u8>,
    /// Wing place → its edge slot (0..12).
    slot: Vec<u8>,
    /// The class-A wings, one per edge.
    edges: Vec<usize>,
    /// Wing → the wing it pairs with.
    partner: Vec<usize>,
    /// Phase 1: by rank of the pair's eight places.
    pair_table: Vec<u8>,
    /// Phase 2: by rank of one pair's eight places among the sixteen.
    side_table: Vec<u8>,
    /// Phase 3: by rank of the class-A wings' places.
    class_table: Vec<u8>,
    /// Phase 4: four edges paired, their labels forgotten ([`quad_index`]).
    quad_table: Vec<u8>,
    /// The centres under phase 4's turns, per assignment, by [`Reduction::centre_index`]: phase 6's goals.
    centre_tables: Vec<(Assignment, Vec<u8>)>,
    /// Phase 6: the cost of the centres keeping every pair, per centre table, built on first
    /// use ([`Reduction::centre_costs`]).
    centre_costs: Vec<std::sync::OnceLock<Vec<u8>>>,
    /// Axis → byte of a 24-place mask → that byte's places on the axis, as a mask over its
    /// eight (to read a lower-colour mask axis by axis without a loop).
    compress: Box<[[[u8; 256]; 3]; 3]>,
    /// The solved centres in every orientation of the whole cube.
    solved_centres: Vec<[u8; 24]>,
    /// Swaps two edges, keeping everything else: the PLL parity fix.
    parity: Vec<Turn>,
    /// Flips one edge, keeping everything else: the OLL parity fix (needed once the last-two-
    /// edges sequences have moved wings out of their classes).
    oll: Vec<Turn>,
    /// The last-two-edges sequence turned every way and inverted: each swaps a wing between
    /// two slots and keeps the centres and every other pair.
    finishers: Vec<Sequence>,
    /// Sequences that keep every pair (and the wing classes) and move centres, each the
    /// shortest found for what it does to them.
    centre_macros: Vec<Sequence>,
    /// The face turns of the search moves, as indices: the finisher's setups.
    faces: Vec<usize>,
    /// The 3×3×3 the reduced cube is read as.
    skeleton: Skeleton,
}

/// The orbits of a 4×4×4 by their shape: corners, wings, centres.
fn cube_orbits(puzzle: &CompiledPuzzle) -> Option<(usize, usize, usize)> {
    let find = |size: usize, stickers: usize| {
        puzzle
            .orbits
            .iter()
            .position(|o| o.pieces.len() == size && o.stickers_per_piece == stickers)
    };
    Some((find(8, 3)?, find(24, 2)?, find(24, 1)?))
}

/// Where each place of `orbit` goes under a turn: from the turn's effect on the solved state.
fn targets(effect: &TurnMove, orbit: usize) -> Vec<u8> {
    effect.orbits[orbit]
        .targets
        .iter()
        .map(|&t| t as u8)
        .collect()
}

/// Iterative deepening from `start`, over the moves `allowed` (indices into `moves`), pruned by
/// `bound` (a lower bound on the moves left, [`NONE`] where the goal cannot be reached), until
/// `goal` holds of a node and the path to it.
#[allow(clippy::too_many_arguments)]
pub(super) fn ida<S: Copy, M: Blocked>(
    moves: &[M],
    allowed: &[usize],
    start: S,
    step: &impl Fn(&S, usize) -> S,
    bound: &impl Fn(&S) -> u8,
    goal: &impl Fn(&S, &[usize]) -> bool,
    budget: u64,
    nodes: &mut u64,
    on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
) -> Result<Vec<usize>, SolveError> {
    let h = bound(&start);
    if h == NONE {
        return Err(SolveError::Failed(
            "a reduction phase cannot reach its goal".into(),
        ));
    }
    let limit = *nodes + budget;
    let mut path = Vec::new();
    for depth in u32::from(h)..=MAX_DEPTH {
        let mut search = Ida {
            moves,
            allowed,
            step,
            bound,
            goal,
            nodes,
            limit,
            on_progress: &mut *on_progress,
            _node: std::marker::PhantomData,
        };
        if search.dfs(&start, depth, None, &mut path)? {
            return Ok(path);
        }
    }
    Err(SolveError::Failed(
        "a reduction phase found nothing within its depth".into(),
    ))
}

/// One depth of [`ida`]: what the recursion carries.
struct Ida<'a, S, M, F, B, G> {
    /// Every search move.
    moves: &'a [M],
    /// The moves this phase may make.
    allowed: &'a [usize],
    /// A node after a move.
    step: &'a F,
    /// The lower bound.
    bound: &'a B,
    /// The goal.
    goal: &'a G,
    /// Nodes visited, across the solve.
    nodes: &'a mut u64,
    /// Where this search gives up.
    limit: u64,
    /// Progress and cancellation.
    on_progress: &'a mut dyn FnMut(Progress) -> ControlFlow<()>,
    /// Ties the node type.
    #[allow(dead_code)]
    _node: std::marker::PhantomData<S>,
}

impl<S, M, F, B, G> Ida<'_, S, M, F, B, G>
where
    S: Copy,
    M: Blocked,
    F: Fn(&S, usize) -> S,
    B: Fn(&S) -> u8,
    G: Fn(&S, &[usize]) -> bool,
{
    /// Searches exactly `depth` more moves from `node`, after `last`.
    fn dfs(
        &mut self,
        node: &S,
        depth: u32,
        last: Option<usize>,
        path: &mut Vec<usize>,
    ) -> Result<bool, SolveError> {
        if depth == 0 {
            return Ok((self.goal)(node, path));
        }
        for &m in self.allowed {
            let mv = &self.moves[m];
            if let Some(l) = last {
                let lm = &self.moves[l];
                // One axis's moves commute: take them in block order, each block once.
                if lm.axis() == mv.axis() && mv.block() <= lm.block() {
                    continue;
                }
            }
            *self.nodes += 1;
            if *self.nodes % REPORT_EVERY == 0 {
                let progress = Progress {
                    depth: path.len() as u32,
                    nodes: *self.nodes,
                };
                if (self.on_progress)(progress).is_break() {
                    return Err(SolveError::Cancelled);
                }
                if *self.nodes > self.limit {
                    return Err(SolveError::Failed(
                        "a reduction phase ran out of nodes".into(),
                    ));
                }
            }
            let next = (self.step)(node, m);
            let h = (self.bound)(&next);
            if h == NONE || u32::from(h) > depth - 1 {
                continue;
            }
            path.push(m);
            if self.dfs(&next, depth - 1, Some(m), path)? {
                return Ok(true);
            }
            path.pop();
        }
        Ok(false)
    }
}

/// The 3×3×3 a reduced cube is read as (docs/m3-plan.md, "The 3×3×3"): its corners are the big
/// cube's, each edge a paired edge and each centre a face's centres, read by look; its face turns
/// are the big cube's outer layers. Shared by the reductions of every size.
pub(super) struct Skeleton {
    /// The 3×3×3, compiled from the cube generator.
    pub(super) small: CompiledPuzzle,
    /// Its corner and edge orbits.
    pub(super) parts: CubeParts,
    /// Its centres' orbit.
    centres: usize,
    /// Two-phase for it.
    two_phase: TwoPhase,
    /// Sticker of the 3×3×3 → the big cube's sticker it is read from: the nearest on its face
    /// of a piece with as many stickers, so a corner's, a middle edge's (or an edge's wing) and
    /// a centre's.
    sticker_map: Vec<usize>,
    /// Colour (as the appearance numbers it) → the face it belongs on.
    colour_face: Vec<u8>,
    /// The big cube's layers per axis.
    size: usize,
}

impl Skeleton {
    /// The 3×3×3 for a cube of `size` layers, checked turn by turn: each face turn of the
    /// 3×3×3, read off the big cube turned by its outer layer, must be the 3×3×3's own. An
    /// error says why the cube cannot be read so (a colour on two faces, or a turn that does
    /// not match).
    pub(super) fn new(
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        size: usize,
    ) -> Result<Self, String> {
        // Colours: each face one colour, the six different.
        let colours = 1 + *appearance.colours.iter().max().unwrap_or(&0) as usize;
        let mut colour_face = vec![u8::MAX; colours];
        for (sticker, s) in puzzle.stickers.iter().enumerate() {
            let c = appearance.colours[sticker] as usize;
            if colour_face[c] == u8::MAX {
                colour_face[c] = s.face as u8;
            } else if colour_face[c] != s.face as u8 {
                return Err("a colour shows on two faces".into());
            }
        }
        let small = compile(&cube(3).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let find = |size: usize, stickers: usize| {
            small
                .orbits
                .iter()
                .position(|o| o.pieces.len() == size && o.stickers_per_piece == stickers)
        };
        let parts = CubeParts {
            corners: find(8, 3).ok_or("no corners on the 3×3×3")?,
            edges: find(12, 2).ok_or("no edges on the 3×3×3")?,
            ud_axis: Y,
            centres: None,
        };
        let centres = find(6, 1).ok_or("no centres on the 3×3×3")?;
        let two_phase = TwoPhase::new(&small, parts)?;
        let sticker_map: Vec<usize> = small
            .stickers
            .iter()
            .map(|s3| {
                puzzle
                    .stickers
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| {
                        // Of the same kind of piece: on a 6×6×6 a centre's sticker is as near
                        // an edge's as a wing's is.
                        s.face == s3.face
                            && puzzle.pieces[s.piece].stickers.len()
                                == small.pieces[s3.piece].stickers.len()
                    })
                    .min_by(|(_, a), (_, b)| {
                        let da = (a.centroid - s3.centroid).length();
                        let db = (b.centroid - s3.centroid).length();
                        da.total_cmp(&db)
                    })
                    .map(|(i, _)| i)
                    .expect("every face has stickers")
            })
            .collect();
        let skeleton = Self {
            small,
            parts,
            centres,
            two_phase,
            sticker_map,
            colour_face,
            size,
        };
        let small = &skeleton.small;
        let solved_small = State::solved(small);
        for axis in 0..3 {
            for layer in [0, 2] {
                for amount in 1..4 {
                    let turn = block(axis, layer..=layer, amount);
                    let mut big = State::solved(puzzle);
                    apply_turns(puzzle, &mut big, &[skeleton.to_big(&turn)]);
                    let mut expected = solved_small.clone();
                    apply_turns(small, &mut expected, &[turn]);
                    // A centre's spin does not show, so the reading leaves it at zero.
                    for (o, orbit) in small.orbits.iter().enumerate() {
                        if orbit.stickers_per_piece == 1 {
                            expected.orbits[o].orientations.fill(0);
                        }
                    }
                    if skeleton.read(puzzle, appearance, &big).as_ref() != Some(&expected) {
                        return Err("a 3×3×3 face turn is not the big cube's outer layer".into());
                    }
                }
            }
        }
        Ok(skeleton)
    }

    /// A 3×3×3 face turn as the big cube's outer layer.
    pub(super) fn to_big(&self, t: &Turn) -> Turn {
        let layer = if *t.layers.start() == 0 {
            0
        } else {
            self.size - 1
        };
        block(t.axis, layer..=layer, t.amount)
    }

    /// Reads a state as the 3×3×3 it looks like, `None` where some place shows colours no piece
    /// of the 3×3×3 has.
    pub(super) fn read(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
    ) -> Option<State> {
        let look = state.look(puzzle, appearance);
        let small = &self.small;
        let mut out = State::solved(small);
        for (o, orbit) in small.orbits.iter().enumerate() {
            let homes: Vec<Vec<u8>> = orbit
                .pieces
                .iter()
                .map(|&p| {
                    small.pieces[p]
                        .stickers
                        .iter()
                        .map(|&s| small.stickers[s].face as u8)
                        .collect()
                })
                .collect();
            let mut used = vec![false; orbit.pieces.len()];
            for (place, &p) in orbit.pieces.iter().enumerate() {
                let seen: Vec<u8> = small.pieces[p]
                    .stickers
                    .iter()
                    .map(|&s| {
                        let c = look.colours[self.sticker_map[s]] as usize;
                        self.colour_face.get(c).copied().unwrap_or(u8::MAX)
                    })
                    .collect();
                let len = seen.len();
                let (h, ori) = (0..homes.len()).find_map(|h| {
                    (0..len)
                        .find(|&o| (0..len).all(|j| seen[(j + o) % len] == homes[h][j]))
                        .map(|o| (h, o))
                })?;
                if used[h] {
                    return None;
                }
                used[h] = true;
                out.orbits[o].pieces[place] = h as u16;
                out.orbits[o].orientations[place] = if len == 1 { 0 } else { ori as u8 };
            }
        }
        Some(out)
    }

    /// The rotation (by index into `rotations`) that brings the centres of a reduced `state`
    /// home, with the 3×3×3 read there; a failure where the state does not read as one.
    pub(super) fn framed(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        rotations: &[Rotation],
        state: &State,
    ) -> Result<(usize, State), SolveError> {
        let solved = State::solved(&self.small);
        rotations
            .iter()
            .enumerate()
            .find_map(|(r, rot)| {
                let mut t = state.clone();
                apply_turns(puzzle, &mut t, &rot.turns);
                let read = self.read(puzzle, appearance, &t)?;
                (read.orbits[self.centres] == solved.orbits[self.centres]).then_some((r, read))
            })
            .ok_or_else(|| SolveError::Failed("the reduced cube does not read as a 3×3×3".into()))
    }

    /// Solves a 3×3×3 read by [`Skeleton::framed`] by two-phase, as turns of the big cube in
    /// that frame.
    pub(super) fn solve(
        &self,
        read: &State,
        target: u32,
        budget: u64,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let turns = self
            .two_phase
            .solve(read, target, budget, on_progress)
            .map_err(|_| SolveError::Cancelled)?;
        Ok(turns.iter().map(|t| self.to_big(t)).collect())
    }
}

impl Reduction {
    /// Builds every table and checks the parity sequence and the reading as a 3×3×3. An error
    /// says why this puzzle cannot be reduced (not a 4×4×4, or an appearance whose centres or
    /// wings do not match a face each).
    pub fn new(puzzle: &CompiledPuzzle, appearance: &Appearance) -> Result<Self, String> {
        if puzzle.axes.len() != 3
            || puzzle
                .axes
                .iter()
                .any(|a| a.order != 4 || a.layer_count() != SIZE)
        {
            return Err("reduction is built for the 4×4×4".into());
        }
        let (corners, wings_orbit, centres_orbit) =
            cube_orbits(puzzle).ok_or("not a 4×4×4's orbits")?;

        // Faces and axes, from the stickers' normals.
        let face_count = puzzle.faces.len();
        let mut face_axis = vec![usize::MAX; face_count];
        let mut axis_faces = [[u8::MAX; 2]; 3];
        for s in &puzzle.stickers {
            if face_axis[s.face] != usize::MAX {
                continue;
            }
            for (k, axis) in puzzle.axes.iter().enumerate() {
                let along = s.normal.dot(axis.direction);
                if along.abs() > 0.9 {
                    face_axis[s.face] = k;
                    axis_faces[k][usize::from(along < 0.0)] = s.face as u8;
                }
            }
        }
        if face_count != 6 || face_axis.contains(&usize::MAX) {
            return Err("the faces do not lie on the axes".into());
        }

        let piece_faces = |orbit: usize, place: usize| -> Vec<usize> {
            let piece = &puzzle.pieces[puzzle.orbits[orbit].pieces[place]];
            piece
                .stickers
                .iter()
                .map(|&s| puzzle.stickers[s].face)
                .collect()
        };
        let centre_face: Vec<u8> = (0..24)
            .map(|p| piece_faces(centres_orbit, p)[0] as u8)
            .collect();
        let mut axis_mask = [0u32; 3];
        let mut axis_places = [[0u8; 8]; 3];
        let mut filled = [0usize; 3];
        for p in 0..24 {
            let k = face_axis[centre_face[p] as usize];
            axis_mask[k] |= 1 << p;
            axis_places[k][filled[k]] = p as u8;
            filled[k] += 1;
        }
        if filled != [8, 8, 8] {
            return Err("the centres are not eight to an axis".into());
        }

        // The search moves.
        let mut moves = Vec::new();
        for axis in 0..3 {
            let blocks = [0..=0, SIZE - 1..=SIZE - 1, 0..=1, SIZE - 2..=SIZE - 1];
            for (b, layers) in blocks.into_iter().enumerate() {
                for amount in 1..4 {
                    let turn = block(axis, layers.clone(), amount);
                    let effect = TurnMove::new(puzzle, turn.clone());
                    let centres = targets(&effect, centres_orbit);
                    let wings = targets(&effect, wings_orbit);
                    moves.push(Move {
                        turn,
                        axis,
                        block: b,
                        centre_mask: MaskMove::new(&centres),
                        wing_mask: MaskMove::new(&wings),
                        centres,
                        wings,
                    });
                }
            }
        }
        let select = |keep: &dyn Fn(&Move) -> bool| -> Vec<usize> {
            (0..moves.len()).filter(|&i| keep(&moves[i])).collect()
        };
        let half = |m: &Move| m.turn.amount == 2;
        let phase1 = select(&|_| true);
        let phase2 = select(&|m| m.is_face() || m.axis == Y || half(m));
        let phase3 = select(&|m| m.is_face() || half(m));
        let phase4 = select(&|m| half(m) || (m.is_face() && m.axis != Z));

        // Wing classes: the places phase 4's turns connect.
        let mut class_of = [u8::MAX; 24];
        let mut next = 0u8;
        for start in 0..24 {
            if class_of[start] != u8::MAX {
                continue;
            }
            let mut stack = vec![start];
            class_of[start] = next;
            while let Some(p) = stack.pop() {
                for &i in &phase4 {
                    let q = moves[i].wings[p] as usize;
                    if class_of[q] == u8::MAX {
                        class_of[q] = next;
                        stack.push(q);
                    }
                }
            }
            next += 1;
        }
        if next != 2 {
            return Err("the wings do not fall into two classes".into());
        }
        let class_mask: u32 = (0..24).filter(|&p| class_of[p] == 0).map(|p| 1 << p).sum();
        let mut class_index = vec![0u8; 24];
        let mut counts = [0u8; 2];
        for p in 0..24 {
            let c = class_of[p] as usize;
            class_index[p] = counts[c];
            counts[c] += 1;
        }
        if counts != [CLASS as u8; 2] {
            return Err("the wing classes are not twelve each".into());
        }

        // Edge slots and partners: wings on the same two faces share a slot; wings showing the
        // same two colours are partners, one of each class.
        let mut slot = vec![0u8; 24];
        let mut slot_faces: Vec<Vec<usize>> = Vec::new();
        for (p, s) in slot.iter_mut().enumerate() {
            let mut f = piece_faces(wings_orbit, p);
            f.sort_unstable();
            *s = match slot_faces.iter().position(|x| *x == f) {
                Some(i) => i as u8,
                None => {
                    slot_faces.push(f);
                    (slot_faces.len() - 1) as u8
                }
            };
        }
        if slot_faces.len() != 12 {
            return Err("the wings do not lie in twelve slots".into());
        }
        let wing_colours = |p: usize| {
            let mut c = appearance.piece_colours(puzzle, puzzle.orbits[wings_orbit].pieces[p]);
            c.sort_unstable();
            c
        };
        let mut partner = vec![usize::MAX; 24];
        for a in 0..24 {
            let same: Vec<usize> = (0..24)
                .filter(|&b| b != a && wing_colours(b) == wing_colours(a))
                .collect();
            if same.len() != 1 || class_of[same[0]] == class_of[a] {
                return Err("the wings do not pair one of each class by colour".into());
            }
            partner[a] = same[0];
        }
        let edges: Vec<usize> = (0..24).filter(|&p| class_of[p] == 0).collect();

        // Phase 1: the eight places of one pair; the goal is the faces of `y`.
        let pair_table = bfs(
            BINOM[24][8] as usize,
            [rank(axis_mask[Y]) as usize],
            |i, out| {
                let mask = unrank(i as u32, 24, 8);
                for &m in &phase1 {
                    if out(rank(moves[m].centre_mask.apply(mask)) as usize) {
                        return;
                    }
                }
            },
        );

        // Phase 2: one pair's eight places among the sixteen off `y`.
        let mut side_index = vec![u8::MAX; 24];
        let mut sides = 0;
        for (p, index) in side_index.iter_mut().enumerate() {
            if axis_mask[Y] & (1 << p) == 0 {
                *index = sides;
                sides += 1;
            }
        }
        let mut side_moves = Vec::new();
        for &m in &phase2 {
            let mut map = vec![0u8; 16];
            for p in 0..24 {
                if side_index[p] != u8::MAX {
                    let q = side_index[moves[m].centres[p] as usize];
                    if q == u8::MAX {
                        return Err("a phase-2 turn moves a side centre onto y".into());
                    }
                    map[side_index[p] as usize] = q;
                }
            }
            side_moves.push(MaskMove::new(&map));
        }
        let side_mask = |k: usize| -> u32 {
            (0..24)
                .filter(|&p| axis_mask[k] & (1 << p) != 0)
                .map(|p| 1 << side_index[p])
                .sum()
        };
        let side_goals = [rank(side_mask(X)) as usize, rank(side_mask(Z)) as usize];
        let side_table = bfs(BINOM[16][8] as usize, side_goals, |i, out| {
            let mask = unrank(i as u32, 16, 8);
            for mm in &side_moves {
                if out(rank(mm.apply(mask)) as usize) {
                    return;
                }
            }
        });

        // Phase 3: the class-A wings' places.
        let class_table = bfs(
            BINOM[24][12] as usize,
            [rank(class_mask) as usize],
            |i, out| {
                let mask = unrank(i as u32, 24, 12);
                for &m in &phase3 {
                    if out(rank(moves[m].wing_mask.apply(mask)) as usize) {
                        return;
                    }
                }
            },
        );

        // Phase 4: four edges' wings, A-places then B-places, their labels forgotten.
        let class_places: [Vec<u8>; 2] = [
            (0..24u8).filter(|&p| class_of[p as usize] == 0).collect(),
            (0..24u8).filter(|&p| class_of[p as usize] == 1).collect(),
        ];
        let class_moves: Vec<[Vec<u8>; 2]> = phase4
            .iter()
            .map(|&m| {
                std::array::from_fn(|c| {
                    class_places[c]
                        .iter()
                        .map(|&p| class_index[moves[m].wings[p as usize] as usize])
                        .collect()
                })
            })
            .collect();
        let slot_of = |c: usize, i: usize| slot[class_places[c][i] as usize];
        let mut quad_goals = Vec::new();
        for r in 0..BINOM[12][4] as usize {
            let mask = unrank(r as u32, 12, 4);
            let a: Vec<usize> = (0..12).filter(|&p| mask & (1 << p) != 0).collect();
            let b: Vec<usize> = a
                .iter()
                .map(|&ai| {
                    (0..CLASS)
                        .find(|&bi| slot_of(1, bi) == slot_of(0, ai))
                        .expect("a B-place")
                })
                .collect();
            quad_goals.push(quad_index(
                [a[0], a[1], a[2], a[3]],
                [b[0], b[1], b[2], b[3]],
            ));
        }
        let quad_table = bfs(QUADS, quad_goals, |i, out| {
            let (a, b) = quad_unindex(i);
            for cm in &class_moves {
                if out(quad_index(
                    a.map(|x| cm[0][x] as usize),
                    b.map(|x| cm[1][x] as usize),
                )) {
                    return;
                }
            }
        });

        // Phase 4's centre tables: the compression of masks onto each axis's eight places, then
        // a table for each way the three pairs can lie on the axes (`y` keeps its own; `x` and
        // `z` hold the other two either way round), its goals the solved cube's centres turned
        // as a whole so their pairs lie so.
        let mut compress = Box::new([[[0u8; 256]; 3]; 3]);
        for k in 0..3 {
            for (i, &p) in axis_places[k].iter().enumerate() {
                let (byte, bit) = (p as usize / 8, p as usize % 8);
                for (value, slot) in compress[k][byte].iter_mut().enumerate() {
                    if value & (1 << bit) != 0 {
                        *slot |= 1 << i;
                    }
                }
            }
        }
        let solved_centres: Vec<[u8; 24]> = super::moves::rotations(puzzle)
            .iter()
            .map(|r| {
                let mut s = State::solved(puzzle);
                apply_turns(puzzle, &mut s, &r.turns);
                std::array::from_fn(|p| centre_face[s.orbits[centres_orbit].pieces[p] as usize])
            })
            .collect();
        let index_of = |mask: u32| -> usize {
            (0..3).fold(0, |acc, k| {
                let m = compress[k][0][(mask & 255) as usize]
                    | compress[k][1][((mask >> 8) & 255) as usize]
                    | compress[k][2][((mask >> 16) & 255) as usize];
                acc * AXIS_CENTRES + rank(m.into()) as usize
            })
        };
        let mut centre_tables = Vec::new();
        for pair_y in 0..3 {
            let others: Vec<usize> = (0..3).filter(|&k| k != pair_y).collect();
            for assignment in [
                [others[0], pair_y, others[1]],
                [others[1], pair_y, others[0]],
            ] {
                let goals: Vec<usize> = solved_centres
                    .iter()
                    .filter(|c| {
                        (0..24).all(|p| {
                            face_axis[c[p] as usize]
                                == assignment[face_axis[centre_face[p] as usize]]
                        })
                    })
                    .map(|c| index_of(lower_mask(c, &assignment, &axis_faces)))
                    .collect();
                let table = bfs(AXIS_CENTRES.pow(3), goals, |i, out| {
                    let mut mask = 0u32;
                    let mut rest = i;
                    for k in (0..3).rev() {
                        let m = unrank((rest % AXIS_CENTRES) as u32, 8, 4);
                        rest /= AXIS_CENTRES;
                        for (j, &p) in axis_places[k].iter().enumerate() {
                            if m & (1 << j) != 0 {
                                mask |= 1 << p;
                            }
                        }
                    }
                    for &m in &phase4 {
                        if out(index_of(moves[m].centre_mask.apply(mask))) {
                            return;
                        }
                    }
                });
                centre_tables.push((assignment, table));
            }
        }

        let skeleton = Skeleton::new(puzzle, appearance, SIZE)?;

        let mut reduction = Self {
            corners,
            wings_orbit,
            centres_orbit,
            moves,
            phase1,
            phase2,
            phase3,
            phase4,
            face_axis,
            axis_faces,
            centre_face,
            axis_mask,
            axis_places,
            side_index,
            side_moves,
            class_mask,
            class_index,
            slot,
            edges,
            partner,
            pair_table,
            side_table,
            class_table,
            quad_table,
            centre_costs: (0..6).map(|_| std::sync::OnceLock::new()).collect(),
            centre_tables,
            compress,
            solved_centres,
            parity: Vec::new(),
            oll: Vec::new(),
            finishers: Vec::new(),
            centre_macros: Vec::new(),
            faces: Vec::new(),
            skeleton,
        };
        reduction.check(puzzle, appearance)?;
        Ok(reduction)
    }

    /// Finds the parity sequences good and builds the other sequences.
    fn check(&mut self, puzzle: &CompiledPuzzle, appearance: &Appearance) -> Result<(), String> {
        // The parity sequence, r2 U2 r2 Uw2 r2 u2: it must keep the corners and centres, keep
        // every edge paired and swap two edges.
        let r2 = block(X, 1..=1, 2);
        let parity = vec![
            r2.clone(),
            block(Y, 0..=0, 2),
            r2.clone(),
            block(Y, 0..=1, 2),
            r2,
            block(Y, 1..=1, 2),
        ];
        let mut s = State::solved(puzzle);
        apply_turns(puzzle, &mut s, &parity);
        let node = self.node(&s);
        let read = self
            .skeleton
            .read(puzzle, appearance, &s)
            .ok_or("the parity sequence leaves the cube unreadable as a 3×3×3")?;
        let edges = &read.orbits[self.skeleton.parts.edges].pieces;
        let moved = edges
            .iter()
            .enumerate()
            .filter(|&(i, &p)| p as usize != i)
            .count();
        if s.orbits[self.corners] != State::solved(puzzle).orbits[self.corners]
            || node.colour != self.solved_centres[0]
            || !self.edges.iter().all(|&e| self.paired(&node, e))
            || moved != 2
        {
            return Err("the parity sequence does not swap just two edges".into());
        }
        self.parity = parity;
        self.faces = (0..self.moves.len())
            .filter(|&i| self.moves[i].is_face())
            .collect();
        self.build_sequences(puzzle, appearance)?;
        Ok(())
    }

    /// The turns of a sequence written in the puzzle's own notation.
    fn parse(puzzle: &CompiledPuzzle, text: &str) -> Result<Vec<Turn>, String> {
        crate::notation::parse(puzzle, text)
            .map_err(|e| format!("{text}: {e:?}"))
            .map(|moves| moves.iter().map(|m| m.turn(puzzle)).collect())
    }

    /// The number of slots whose two wings are not partners.
    fn unpaired_slots(&self, n: &Node) -> usize {
        (0..24)
            .filter(|&w| {
                self.slot[n.wing[w] as usize] != self.slot[n.wing[self.partner[w]] as usize]
            })
            .map(|w| self.slot[n.wing[w] as usize])
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }

    /// Builds and checks the OLL parity fix, the finishers and the centre sequences.
    fn build_sequences(
        &mut self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
    ) -> Result<(), String> {
        let solved = self.node(&State::solved(puzzle));

        // OLL parity: one edge flipped, everything else as it was, as the 3×3×3 reads it.
        let oll = Self::parse(puzzle, "Rw2 B2 U2 Lw U2 Rw' U2 Rw U2 F2 Rw F2 Lw' B2 Rw2")?;
        let mut s = State::solved(puzzle);
        apply_turns(puzzle, &mut s, &oll);
        let n = self.node(&s);
        let read = self
            .skeleton
            .read(puzzle, appearance, &s)
            .ok_or("the OLL parity sequence leaves the cube unreadable as a 3×3×3")?;
        let flips: u32 = read.orbits[self.skeleton.parts.edges]
            .orientations
            .iter()
            .map(|&o| u32::from(o))
            .sum();
        if n.colour != solved.colour || self.unpaired_slots(&n) != 0 || flips != 1 {
            return Err("the OLL parity sequence does not flip just one edge".into());
        }
        self.oll = oll;

        // The finishers: Uw' R U R' F R' F' R Uw swaps a wing between FR and FL.
        let base = Self::parse(puzzle, "Uw' R U R' F R' F' R Uw")?;
        let back: Vec<Turn> = base.iter().rev().map(|t| inverse(puzzle, t)).collect();
        let mut seen = std::collections::HashSet::new();
        for r in super::moves::rotations(puzzle) {
            for word in [&base, &back] {
                let turns: Vec<Turn> = word.iter().map(|t| r.rename(t)).collect();
                let seq = Sequence::new(puzzle, turns, self.wings_orbit, self.centres_orbit);
                let n = seq.apply(&solved);
                if n.colour != solved.colour || self.unpaired_slots(&n) != 2 {
                    return Err("the last-two-edges sequence does not swap one wing".into());
                }
                if seen.insert(seq.wings) {
                    self.finishers.push(seq);
                }
            }
        }

        // The centre sequences: words of phase-4 moves that begin and end with a wide turn and
        // keep every slot's two wings together, the shortest for each effect on the centres.
        let mut mate = [0u8; 24];
        for (p, m) in mate.iter_mut().enumerate() {
            *m = (0..24u8)
                .find(|&q| q as usize != p && self.slot[q as usize] == self.slot[p])
                .expect("two wings to a slot");
        }
        let mut best: std::collections::HashMap<[u8; 24], Vec<usize>> = Default::default();
        let identity: [u8; 24] = std::array::from_fn(|p| p as u8);
        let mut word = Vec::new();
        self.enumerate_centre_words(&mut word, identity, identity, &mate, &mut best);
        let mut macros: Vec<(usize, Vec<usize>)> =
            best.into_values().map(|w| (w.len(), w)).collect();
        macros.sort();
        for (_, w) in macros {
            let turns = w.iter().map(|&m| self.moves[m].turn.clone()).collect();
            self.centre_macros.push(Sequence::new(
                puzzle,
                turns,
                self.wings_orbit,
                self.centres_orbit,
            ));
        }
        Ok(())
    }

    /// Extends `word` by phase-4 moves up to [`CENTRE_WORD`] long, recording every word that
    /// begins and ends wide and keeps the slots (`mate` gives each wing place's slot-mate),
    /// shortest first for each effect on the centres.
    fn enumerate_centre_words(
        &self,
        word: &mut Vec<usize>,
        wings: [u8; 24],
        centres: [u8; 24],
        mate: &[u8; 24],
        best: &mut std::collections::HashMap<[u8; 24], Vec<usize>>,
    ) {
        if let Some(&last) = word.last() {
            let keeps = (0..24).all(|p| {
                self.slot[wings[p] as usize] == self.slot[wings[mate[p] as usize] as usize]
            });
            if word.len() >= 2 && !self.moves[last].is_face() && keeps {
                let moved = (0..24).any(|p| centres[p] as usize != p);
                let shorter = best.get(&centres).is_none_or(|w| w.len() > word.len());
                if moved && shorter {
                    best.insert(centres, word.clone());
                }
            }
        }
        if word.len() == CENTRE_WORD {
            return;
        }
        for &m in &self.phase4 {
            let mv = &self.moves[m];
            match word.last() {
                None if mv.is_face() => continue,
                Some(&l) if self.moves[l].axis == mv.axis && mv.block <= self.moves[l].block => {
                    continue;
                }
                _ => {}
            }
            word.push(m);
            let w = wings.map(|t| mv.wings[t as usize]);
            let c = centres.map(|t| mv.centres[t as usize]);
            self.enumerate_centre_words(word, w, c, mate, best);
            word.pop();
        }
    }

    /// The setup (face turns, at most [`SETUP`]) and finisher that pair the most edges, the
    /// shortest setup among equals; `None` where none pairs any.
    fn best_swap(&self, wing: &[u8; 24]) -> Option<(Vec<usize>, usize)> {
        let count = |w: &[u8; 24]| {
            self.edges
                .iter()
                .filter(|&&e| self.slot[w[e] as usize] == self.slot[w[self.partner[e]] as usize])
                .count()
        };
        let before = count(wing);
        let mut best: Option<(usize, usize, Vec<usize>, usize)> = None;
        let mut setup = Vec::new();
        self.try_setups(wing, &mut setup, &mut |w, setup| {
            for (f, fin) in self.finishers.iter().enumerate() {
                let after = count(&w.map(|x| fin.wings[x as usize]));
                if after <= before {
                    continue;
                }
                let better = best
                    .as_ref()
                    .is_none_or(|b| after > b.0 || (after == b.0 && setup.len() < b.1));
                if better {
                    best = Some((after, setup.len(), setup.to_vec(), f));
                }
            }
        });
        best.map(|(_, _, setup, f)| (setup, f))
    }

    /// Calls `visit` with the wings after every setup of face turns up to [`SETUP`] long.
    fn try_setups(
        &self,
        wing: &[u8; 24],
        setup: &mut Vec<usize>,
        visit: &mut dyn FnMut(&[u8; 24], &[usize]),
    ) {
        visit(wing, setup);
        if setup.len() == SETUP {
            return;
        }
        for &m in &self.faces {
            if let Some(&l) = setup.last() {
                let (lm, mv) = (&self.moves[l], &self.moves[m]);
                if lm.axis == mv.axis && mv.block <= lm.block {
                    continue;
                }
            }
            setup.push(m);
            let w = wing.map(|x| self.moves[m].wings[x as usize]);
            self.try_setups(&w, setup, visit);
            setup.pop();
        }
    }

    /// The cost in turns of solving the centres from each state of `assignment`'s centre table
    /// with face turns and pair-keeping sequences, built on first use: a breadth-first search by
    /// cost from the solved states (every sequence's inverse does the inverse to the centres
    /// and is as long, so the costs out of a state are the costs into it).
    fn centre_costs(&self, slot: usize) -> &[u8] {
        self.centre_costs[slot].get_or_init(|| {
            let table = &self.centre_tables[slot].1;
            let mut cost = vec![NONE; table.len()];
            let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); 64];
            for (i, &d) in table.iter().enumerate() {
                if d == 0 {
                    cost[i] = 0;
                    buckets[0].push(i as u32);
                }
            }
            for d in 0..buckets.len() {
                let here = std::mem::take(&mut buckets[d]);
                for i in here {
                    if usize::from(cost[i as usize]) != d {
                        continue;
                    }
                    let mask = self.centre_unindex(i as usize);
                    for (next, c) in self.centre_steps(mask) {
                        let j = self.centre_index(next);
                        let total = d + c as usize;
                        if total < buckets.len()
                            && (cost[j] == NONE || usize::from(cost[j]) > total)
                        {
                            cost[j] = total as u8;
                            buckets[total].push(j as u32);
                        }
                    }
                }
            }
            cost
        })
    }

    /// Every step of the centre phase from a lower-colour mask: the mask it leads to and its
    /// cost in turns, in the order [`Reduction::solve_centres`] names them.
    fn centre_steps(&self, mask: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        let faces = self
            .faces
            .iter()
            .map(move |&m| (self.moves[m].centre_mask.apply(mask), 1));
        let sequences = self
            .centre_macros
            .iter()
            .map(move |s| (s.centre_mask.apply(mask), s.turns.len() as u32));
        faces.chain(sequences)
    }

    /// The 24-place lower-colour mask of a centre table index.
    fn centre_unindex(&self, index: usize) -> u32 {
        let mut mask = 0u32;
        let mut rest = index;
        for k in (0..3).rev() {
            let m = unrank((rest % AXIS_CENTRES) as u32, 8, 4);
            rest /= AXIS_CENTRES;
            for (j, &p) in self.axis_places[k].iter().enumerate() {
                if m & (1 << j) != 0 {
                    mask |= 1 << p;
                }
            }
        }
        mask
    }

    /// Solves the centres (as the lower-colour mask `lower`, under the centre table numbered
    /// `slot`) down the cost table: face turns and pair-keeping sequences only.
    fn solve_centres(&self, lower: u32, slot: usize) -> Result<Vec<CentreStep>, SolveError> {
        let costs = self.centre_costs(slot);
        let mut mask = lower;
        let mut path = Vec::new();
        loop {
            let d = costs[self.centre_index(mask)];
            if d == NONE {
                return Err(SolveError::Failed(
                    "the centres cannot be solved keeping the pairs".into(),
                ));
            }
            if d == 0 {
                return Ok(path);
            }
            let faces = &self.faces;
            let (k, next) = self
                .centre_steps(mask)
                .enumerate()
                .find(|&(_, (next, c))| {
                    let e = costs[self.centre_index(next)];
                    e != NONE && u32::from(e) + c == u32::from(d)
                })
                .map(|(k, (next, _))| (k, next))
                .expect("a cost table always has a way down");
            path.push(if k < faces.len() {
                CentreStep::Move(faces[k])
            } else {
                CentreStep::Sequence(k - faces.len())
            });
            mask = next;
        }
    }

    /// The searches' model of a state.
    fn node(&self, state: &State) -> Node {
        let centres = &state.orbits[self.centres_orbit].pieces;
        let wings = &state.orbits[self.wings_orbit].pieces;
        let mut wing = [0u8; 24];
        for (place, &piece) in wings.iter().enumerate() {
            wing[piece as usize] = place as u8;
        }
        Node {
            colour: std::array::from_fn(|p| self.centre_face[centres[p] as usize]),
            wing,
        }
    }

    /// `node` after move `m`.
    fn step(&self, node: &Node, m: usize) -> Node {
        let mv = &self.moves[m];
        let mut colour = [0u8; 24];
        for p in 0..24 {
            colour[mv.centres[p] as usize] = node.colour[p];
        }
        Node {
            colour,
            wing: node.wing.map(|w| mv.wings[w as usize]),
        }
    }

    /// `node` after every move of `path`.
    fn replay(&self, node: &Node, path: &[usize]) -> Node {
        path.iter().fold(*node, |n, &m| self.step(&n, m))
    }

    /// Whether the edge whose class-A wing is `e` is paired.
    fn paired(&self, node: &Node, e: usize) -> bool {
        self.slot[node.wing[e] as usize] == self.slot[node.wing[self.partner[e]] as usize]
    }

    /// The mask of centre places whose colour belongs on axis `pair`'s faces.
    fn pair_mask(&self, node: &Node, pair: usize) -> u32 {
        (0..24)
            .filter(|&p| self.face_axis[node.colour[p] as usize] == pair)
            .map(|p| 1 << p)
            .sum()
    }

    /// The same, as a mask over the sixteen places off `y` (`None` where one is on `y`).
    fn side_mask(&self, node: &Node, pair: usize) -> Option<u32> {
        let mut m = 0;
        for p in 0..24 {
            if self.face_axis[node.colour[p] as usize] == pair {
                let i = self.side_index[p];
                if i == u8::MAX {
                    return None;
                }
                m |= 1 << i;
            }
        }
        Some(m)
    }

    /// The mask of wing places holding class-A wings.
    fn class_mask_of(&self, node: &Node) -> u32 {
        self.edges.iter().map(|&w| 1u32 << node.wing[w]).sum()
    }

    /// The phase-4 pair distance for four edges (by their class-A wings).
    fn pair4(&self, wing: &[u8; 24], e: [usize; 4]) -> u8 {
        let a = e.map(|w| self.class_index[wing[w] as usize] as usize);
        let b = e.map(|w| self.class_index[wing[self.partner[w]] as usize] as usize);
        self.quad_table[quad_index(a, b)]
    }

    /// The index of a phase-4 centre mask into a centre table.
    fn centre_index(&self, mask: u32) -> usize {
        (0..3).fold(0, |acc, k| {
            let c = &self.compress[k];
            let m = c[0][(mask & 255) as usize]
                | c[1][((mask >> 8) & 255) as usize]
                | c[2][((mask >> 16) & 255) as usize];
            acc * AXIS_CENTRES + rank(m.into()) as usize
        })
    }

    /// Reduces and solves `state`, turned by the frames in `rotations` as needed. The turns
    /// are for `state` itself (no rotation among them).
    #[allow(clippy::too_many_arguments)]
    pub fn solve(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        rotations: &[Rotation],
        state: &State,
        target: u32,
        budget: u64,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let mut nodes = 0u64;

        // The frame and the pair for phase 1: closest to done.
        let mut best = (u8::MAX, 0, 0);
        for (r, rot) in rotations.iter().enumerate() {
            let mut s = state.clone();
            apply_turns(puzzle, &mut s, &rot.turns);
            let node = self.node(&s);
            for pair in 0..3 {
                let d = self.pair_table[rank(self.pair_mask(&node, pair)) as usize];
                if d < best.0 {
                    best = (d, r, pair);
                }
            }
        }
        let (_, frame, pair_y) = best;
        let mut s = state.clone();
        apply_turns(puzzle, &mut s, &rotations[frame].turns);
        let mut node = self.node(&s);
        let mut path: Vec<usize> = Vec::new();
        let moves = &self.moves;

        // Phase 1.
        let p1 = ida(
            moves,
            &self.phase1,
            self.pair_mask(&node, pair_y),
            &|&m, i| moves[i].centre_mask.apply(m),
            &|&m| self.pair_table[rank(m) as usize],
            &|&m, _| m == self.axis_mask[Y],
            BUDGET,
            &mut nodes,
            on_progress,
        )?;
        node = self.replay(&node, &p1);
        path.extend(p1);

        // Phase 2: the other pairs onto `x` and `z`.
        let others: [usize; 2] = {
            let o: Vec<usize> = (0..3).filter(|&k| k != pair_y).collect();
            [o[0], o[1]]
        };
        let side_start = self
            .side_mask(&node, others[0])
            .ok_or_else(|| SolveError::Failed("phase 1 left a side colour on y".into()))?;
        let mut side_at = vec![0usize; moves.len()];
        for (j, &m) in self.phase2.iter().enumerate() {
            side_at[m] = j;
        }
        let p2 = ida(
            moves,
            &self.phase2,
            side_start,
            &|&m, i| self.side_moves[side_at[i]].apply(m),
            &|&m| self.side_table[rank(m) as usize],
            &|&m, _| self.side_table[rank(m) as usize] == 0,
            BUDGET,
            &mut nodes,
            on_progress,
        )?;
        node = self.replay(&node, &p2);
        path.extend(p2);
        let assignment: Assignment = if self.pair_mask(&node, others[0]) & self.axis_mask[X] != 0 {
            [others[0], pair_y, others[1]]
        } else {
            [others[1], pair_y, others[0]]
        };

        // Phase 3: every wing into its class, ending where phase 4 can solve the centres.
        let table = &self
            .centre_tables
            .iter()
            .find(|(a, _)| *a == assignment)
            .expect("a centre table for every assignment")
            .1;
        let start3 = node;
        let p3 = ida(
            moves,
            &self.phase3,
            self.class_mask_of(&node),
            &|&m, i| moves[i].wing_mask.apply(m),
            &|&m| self.class_table[rank(m) as usize],
            &|&m, p| {
                m == self.class_mask && {
                    let n = self.replay(&start3, p);
                    let lower = lower_mask(&n.colour, &assignment, &self.axis_faces);
                    table[self.centre_index(lower)] != NONE
                }
            },
            BUDGET,
            &mut nodes,
            on_progress,
        )?;
        node = self.replay(&node, &p3);
        path.extend(p3);

        // Phase 4: edges paired four at a time, keeping what is paired, until four are left.
        let paired = |wing: &[u8; 24], e: usize| {
            self.slot[wing[e] as usize] == self.slot[wing[self.partner[e]] as usize]
        };
        let group = |v: &[usize]| -> Vec<[usize; 4]> {
            let mut g: Vec<[usize; 4]> = v
                .chunks(4)
                .filter(|c| c.len() == 4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect();
            if v.len() % 4 != 0 && v.len() >= 4 {
                let n = v.len();
                g.push([v[n - 4], v[n - 3], v[n - 2], v[n - 1]]);
            }
            g
        };
        // The centres must end where sequences that keep every pair can solve them: those
        // states are a sixth of all (an invariant ties them to the wings), and the step that
        // leaves the last edges makes sure of it.
        let slot = self
            .centre_tables
            .iter()
            .position(|(a, _)| *a == assignment)
            .expect("a centre table for every assignment");
        let costs = self.centre_costs(slot);
        let reachable = |n: &Node| {
            costs[self.centre_index(lower_mask(&n.colour, &assignment, &self.axis_faces))] != NONE
        };
        loop {
            let unpaired: Vec<usize> = self
                .edges
                .iter()
                .copied()
                .filter(|&e| !paired(&node.wing, e))
                .collect();
            let done = unpaired.len() <= LAST_EDGES;
            if done && reachable(&node) {
                break;
            }
            let kept: Vec<usize> = self
                .edges
                .iter()
                .copied()
                .filter(|&e| paired(&node.wing, e))
                .collect();
            // Four unpaired edges at a time, the closest to paired first; once only the last
            // edges are left, no new pair, only the centres into the reachable states.
            let mut candidates: Vec<(u8, [usize; 4])> = Vec::new();
            let n = unpaired.len();
            if !done {
                for i in 0..n {
                    for j in i + 1..n {
                        for k in j + 1..n {
                            for l in k + 1..n {
                                let t = [unpaired[i], unpaired[j], unpaired[k], unpaired[l]];
                                candidates.push((self.pair4(&node.wing, t), t));
                            }
                        }
                    }
                }
                candidates.sort();
            }
            let groups = group(&kept);
            let mut found = None;
            // Where no choice pairs four within its budget, the last try only keeps what is
            // paired and brings the centres where they can be solved, and the finisher pairs
            // the rest.
            let mut tries: Vec<Option<[usize; 4]>> = candidates
                .iter()
                .take(TRIES)
                .map(|&(_, t)| Some(t))
                .collect();
            tries.push(None);
            let mut gave_up = false;
            for target in tries {
                gave_up = target.is_none();
                let last = target.is_none() || n - 4 <= LAST_EDGES;
                let attempt = ida(
                    moves,
                    &self.phase4,
                    node,
                    &|n: &Node, i| self.step(n, i),
                    &|n: &Node| {
                        let mut h = target.map_or(0, |t| self.pair4(&n.wing, t));
                        for g in &groups {
                            if h == NONE {
                                break;
                            }
                            h = h.max(self.pair4(&n.wing, *g));
                        }
                        h
                    },
                    &|n: &Node, _| {
                        target
                            .iter()
                            .flatten()
                            .chain(&kept)
                            .all(|&e| paired(&n.wing, e))
                            && (!last || reachable(n))
                    },
                    STEP_BUDGET,
                    &mut nodes,
                    on_progress,
                );
                match attempt {
                    Ok(p4) => {
                        found = Some(p4);
                        break;
                    }
                    Err(SolveError::Failed(_)) => continue,
                    Err(e) => return Err(e),
                }
            }
            let p4 = found
                .ok_or_else(|| SolveError::Failed("no pairing step within its budget".into()))?;
            node = self.replay(&node, &p4);
            path.extend(p4);
            if gave_up {
                break;
            }
        }

        // From here on the turns are collected as they are, since sequences join the moves.
        let mut turns: Vec<Turn> = path.iter().map(|&m| self.moves[m].turn.clone()).collect();

        // Phase 5: the last edges, by the last-two-edges sequences after face turns.
        loop {
            let unpaired = self
                .edges
                .iter()
                .filter(|&&e| !paired(&node.wing, e))
                .count();
            if unpaired == 0 {
                break;
            }
            let (setup, f) = self.best_swap(&node.wing).ok_or_else(|| {
                SolveError::Failed("no last-two-edges sequence pairs an edge".into())
            })?;
            node = self.replay(&node, &setup);
            turns.extend(setup.iter().map(|&m| self.moves[m].turn.clone()));
            node = self.finishers[f].apply(&node);
            turns.extend(self.finishers[f].turns.iter().cloned());
        }

        // Phase 6: the centres, by sequences that keep every pair.
        let lower = lower_mask(&node.colour, &assignment, &self.axis_faces);
        for step in self.solve_centres(lower, slot)? {
            match step {
                CentreStep::Move(m) => {
                    node = self.step(&node, m);
                    turns.push(self.moves[m].turn.clone());
                }
                CentreStep::Sequence(c) => {
                    node = self.centre_macros[c].apply(&node);
                    turns.extend(self.centre_macros[c].turns.iter().cloned());
                }
            }
        }
        debug_assert!(self.edges.iter().all(|&e| paired(&node.wing, e)));
        apply_turns(puzzle, &mut s, &turns);

        // Parity, then the 3×3×3 in the frame where the centres are home.
        for attempt in 0..3 {
            let (r, read) = self.skeleton.framed(puzzle, appearance, rotations, &s)?;
            let flips: u32 = read.orbits[self.skeleton.parts.edges]
                .orientations
                .iter()
                .map(|&o| u32::from(o))
                .sum();
            if flips % 2 == 1 {
                if attempt == 2 {
                    return Err(SolveError::Failed("OLL parity survived its fix".into()));
                }
                apply_turns(puzzle, &mut s, &self.oll);
                turns.extend(self.oll.iter().cloned());
                continue;
            }
            let to_u8 = |v: &[u16]| v.iter().map(|&x| x as u8).collect::<Vec<u8>>();
            let corners = to_u8(&read.orbits[self.skeleton.parts.corners].pieces);
            let edges = to_u8(&read.orbits[self.skeleton.parts.edges].pieces);
            if parity(&corners) != parity(&edges) {
                if attempt == 2 {
                    return Err(SolveError::Failed("PLL parity survived its fix".into()));
                }
                apply_turns(puzzle, &mut s, &self.parity);
                turns.extend(self.parity.iter().cloned());
                continue;
            }
            let small_turns = self.skeleton.solve(&read, target, budget, on_progress)?;
            turns.extend(small_turns.iter().map(|t| rotations[r].rename(t)));
            break;
        }
        Ok(turns.iter().map(|t| rotations[frame].rename(t)).collect())
    }
}

/// An array after a permutation of its places: the content of place `p` goes to `target[p]`.
pub(super) fn permute(values: &[u8; 24], target: &[u8; 24]) -> [u8; 24] {
    let mut out = [0u8; 24];
    for p in 0..24 {
        out[target[p] as usize] = values[p];
    }
    out
}

/// The centre places holding, on each axis, the colour of the lower-numbered face of the pair
/// that `assignment` puts there.
fn lower_mask(colour: &[u8; 24], assignment: &Assignment, axis_faces: &[[u8; 2]; 3]) -> u32 {
    let lower: [u8; 3] = std::array::from_fn(|k| axis_faces[assignment[k]][0]);
    (0..24)
        .filter(|&p| lower.contains(&colour[p]))
        .map(|p| 1 << p)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_of_places_rank_and_unrank_both_ways() {
        for (n, k) in [(24, 8), (16, 8), (24, 12), (12, 4), (8, 4)] {
            for r in (0..BINOM[n][k]).step_by(997) {
                let mask = unrank(r, n, k);
                assert_eq!(mask.count_ones() as usize, k);
                assert_eq!(rank(mask), r);
            }
        }
    }

    #[test]
    fn ordered_places_rank_and_unrank_both_ways() {
        for r in 0..ORDERED4 {
            let p = unrank_ordered4(r);
            assert_eq!(rank_ordered(&p), r);
        }
    }

    #[test]
    fn a_quad_index_forgets_the_labels() {
        for i in (0..QUADS).step_by(4099) {
            let (a, b) = quad_unindex(i);
            assert_eq!(quad_index(a, b), i);
            // The same four pairs listed in another order.
            let (a2, b2) = ([a[2], a[0], a[3], a[1]], [b[2], b[0], b[3], b[1]]);
            assert_eq!(quad_index(a2, b2), i);
        }
    }

    #[test]
    fn the_fill_is_exact_whichever_way_it_scans() {
        // A ring of 101 places, one step either way: the distance to place 0 is the shorter
        // way round, and most of the ring is filled by the backward scan.
        let n = 101;
        let t = bfs(n, [0], |i, out| {
            if !out((i + 1) % n) {
                out((i + n - 1) % n);
            }
        });
        for (i, &d) in t.iter().enumerate() {
            assert_eq!(usize::from(d), i.min(n - i));
        }
    }
}
