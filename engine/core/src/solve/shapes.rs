//! Jamming puzzles too big for a pose table (the shape-shifting and cube-shaped cuboids): restore
//! the shape, then solve the colours in the group of loops at home.
//!
//! The spike on the shape graph (docs/m4-plan.md) found that which turns a jamming puzzle allows
//! depends only on its *shape*: where its pieces lie, which faces carry stickers, which pieces
//! are fused, never the colours. So a state splits into a shape and a colouring, and solving
//! splits in two:
//!
//! - **Phase 1, the shape** ([`ShapeSolver::restore`]). Round home a breadth-first table gives
//!   every shape's exact distance, and a solution walks down it. Farther out the *free turns* do
//!   it where they can ([`super::free`]): the turns nothing ever blocks form a group, every shape
//!   a scramble reaches is the home shape moved by them, and bringing it back is an ordinary
//!   group puzzle solved by look, which has no dead ends. That same pass brings home, piece for
//!   piece, everything the free turns carry rigidly (a 4×4×6's inner 4×4×4, colours and all),
//!   so that phase 2 is left with what rides on it (the caps). Where the free turns are not
//!   enough (a 2×4×6 has two kinds of states, each with its own), a search over shapes walks in
//!   instead, led by an estimate: over the pieces, how many moves each would need alone to reach
//!   a placement some piece has at home. Each step takes a single move that lowers the estimate;
//!   where none does, a commutator or conjugate of two moves; where neither does, a short
//!   best-first search. The estimate does not see every dead end, so a failed descent is tried
//!   again with random improving moves, up to [`DESCENTS`] times and [`MAX_WALK_NODES`] shapes.
//!   Either way, a shape whose layers have carried the whole puzzle round, which looks solved
//!   in that orientation too, may come home only once it is turned whole first: both try that
//!   where the shape as it is does not come home (`ShapeSolver::free_way`,
//!   `ShapeSolver::walk_in_turned`).
//! - **Phase 2, the colours** ([`ShapeSolver::solve_colours`]). Every turn sequence that leaves
//!   the home shape and comes back (a *loop*) moves the home stickers by a fixed permutation,
//!   whatever the colours, and the loops form a group G\*. The shape-keeping turns (half turns,
//!   and quarter turns of square layers) form a subgroup H that the engine compiles as an
//!   ordinary puzzle with the same axes and cuts ([`HomeGroup`]), so the group solvers apply to
//!   it: the cube's own for a cuboid with equal sides, commutators otherwise. A colouring H
//!   cannot reach is first moved into H by a short product of loops. Where that or the group
//!   solvers fail (some half-turn-only groups have orbits no commutator reaches), word tables
//!   over a stabiliser chain ([`super::words`]) solve it, which works for any group: over the
//!   rider loops alone where they hold the colouring, else over all of G\*. Each of these
//!   answers is made with the full rules and must look solved before it is taken.
//!
//! The loops are found three ways. As the spike found them: breadth-first over shapes from home,
//! each edge outside the search tree closing one (Schreier's lemma); where the search reaches
//! every shape, that gives all of G\*, and the tests compare its order with the spike's. With
//! free turns, as *rider loops* (`ShapeSolver::shadow_loops`): wherever a turn that is not
//! free is possible, it and the free turn to the same shape differ by a loop that moves only
//! what rides on the rigid part, which is exactly what phase 1 by the free turns leaves; these
//! loops are short. And without free turns, by random walks out past the table and phase 1
//! back, which close the long loops the colourings phase 1 brings home need. A loop is kept
//! only when the group so far does not already hold it. The loops found may still generate less
//! than G\*; a state outside them is reported as beyond reach, never solved wrongly. Every
//! solution is replayed with the full rules and checked by look before it is returned
//! ([`super::Solvers::solve_poses`]).
//!
//! Where both ways home apply (the table and the free turns), [`ShapeSolver::solve`] takes both
//! through phase 2 and keeps the shorter answer: a shape one turn from home is solved in one.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::f64::consts::TAU;
use std::ops::ControlFlow;
use std::sync::OnceLock;

use crate::appearance::Appearance;
use crate::bigint::BigUint;
use crate::compile::{CompiledPuzzle, compile};
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, PuzzleDefinition, ScrambleBlocks,
};
use crate::enumerate::Progress;
use crate::geometry::{Plane, Rotation, Vec3};
use crate::group::{Perm, StabiliserChain};
use crate::jam::{Jamming, NO_POSE, PoseState};
use crate::notation::Turn;
use crate::rng::Rng;
use crate::state::{OrbitState, State};

use super::free::FreeGroup;
use super::poses::{Blocks, Model, apply, quantise};
use super::words::Words;
use super::{Method, SolveError, Solvers};

/// The most shapes the breadth-first table round home holds. Its levels are kept whole: the
/// level that would pass this is left out.
pub const MAX_NEAR_SHAPES: usize = 6_000;

/// The most shapes the search for loops keeps a state for.
const MAX_LOOP_SHAPES: usize = 1_500;

/// Once this many loops in a row are already in the group, the search for more stops, unless
/// every shape is known.
const LOOPS_SETTLED: usize = 300;

/// The most random walks [`ShapeSolver::sample_loops`] takes.
const MAX_WALKS: usize = 400;

/// Once this many random walks in a row add nothing to the group, no more are taken.
const WALKS_SETTLED: usize = 24;

/// Once this many short walks in a row add no rider loop, no more are taken
/// ([`ShapeSolver::shadow_loops`]). More than for the long walks: these are cheap, and each
/// finds only what a few turns can do.
const RIDERS_SETTLED: usize = 120;

/// The most short walks taken for rider loops.
const MAX_RIDER_WALKS: usize = 2_000;

/// The longest of those walks, in turns.
const RIDER_WALK: usize = 6;

/// How many free turns from home the search for rider loops looks at every shape
/// ([`ShapeSolver::shadow_loops`]).
const RIDER_SEARCH_DEPTH: usize = 2;

/// The most turns that search tries, for a puzzle of up to 64 pieces; a bigger one gets
/// proportionally fewer, since each costs more.
const RIDER_SEARCH_TURNS: u64 = 300_000;

/// The most scrambles brought home when the solver is built, for the loops they make
/// ([`ShapeSolver::scramble_loops`]).
const MAX_SCRAMBLE_LOOPS: u64 = 40;

/// Once this many scrambles in a row came home and added nothing to the group, no more are
/// tried, on a puzzle whose phase 1 is the search. A 2×4×6's group lacked half of what one
/// scramble in five needs, and of the first forty scrambles here only the eighteenth brings the
/// loop that closes it; the seeds are fixed, and the tests check the group's order.
const SCRAMBLES_SETTLED: usize = 24;

/// The same where phase 1 is the free turns: they bring home piece for piece everything they
/// carry rigidly, so the scrambles' loops add only what rides on it, and four have always been
/// enough (the sweep's scrambles all solve). More only cost time: a 3×3×9 II took 10.7 s to
/// build with twenty-four, 4.6 s with four.
const SCRAMBLES_SETTLED_FREE: usize = 4;

/// Descents phase 1 may take to bring a scramble home for its loop: fewer than a solve's, since
/// a scramble that needs more is passed over.
const SCRAMBLE_DESCENTS: usize = 2;

/// Scrambles the free turns must bring home when the solver is built, to be trusted with phase 1.
const FREE_PROBES: u64 = 3;

/// The most shapes a best-first search out of a dead end may visit before it gives up.
pub const MAX_SEARCH_SHAPES: usize = 4_000;

/// Descents tried from a far shape before phase 1 gives up (see `ShapeSolver::walk_in`).
pub const DESCENTS: usize = 16;

/// The most shapes phase 1 looks at, over all its descents, before it gives up, for a puzzle of
/// up to 64 pieces: what bounds its time on a puzzle it cannot bring home. A bigger puzzle gets
/// proportionally fewer, since each shape costs more to look at ([`ShapeSolver::walk_budget`]).
pub const MAX_WALK_NODES: u64 = 150_000;

/// The most products of loops tried when moving a state into H.
const MAX_COSET_WORDS: usize = 20_000;

/// Random elements in a row that must sift to the identity before a group's chain is taken as
/// complete (see [`crate::group`]). Fewer than the counts use: these chains only decide which
/// solver to try, and every answer is checked by look anyway.
const CONFIRMATIONS: u32 = 32;

/// A way found by phase 1: its turns, and the poses it reaches.
type Way = (Vec<Turn>, Vec<u8>);

/// What [`ShapeSolver::solve_colours`] answers for a colouring the loops found do not reach.
const BEYOND: &str =
    "the colours are beyond the loops found at home: this puzzle needs a longer search for them";

/// No sticker: a place no sticker has at home.
const NONE: u32 = u32::MAX;

/// A turn sequence from the home shape back to it, and what it does to the home stickers.
#[derive(Clone, Debug)]
pub struct Loop {
    /// The turns, every one possible from any state of the home shape on.
    pub turns: Vec<Turn>,
    /// `perm[s]` is the home place (as the sticker whose home it is) that sticker `s`'s place
    /// goes to.
    pub perm: Perm,
}

/// The shape-keeping turns at home as an ordinary compiled puzzle (H), and how its stickers
/// and amounts match the jamming puzzle's.
pub struct HomeGroup {
    /// The puzzle: the same faces, axes and cuts, each axis turning by the step that keeps the
    /// shape.
    pub puzzle: CompiledPuzzle,
    /// Per sticker of the jamming puzzle, the same sticker in `puzzle`, or [`NONE`]: a part cut
    /// its own way (a 3×3×9 II's centre strips) has stickers the ordinary puzzle, which leaves
    /// that part whole, does not. They ride on the sticker it has there.
    sticker: Vec<u32>,
    /// Per layer move of `puzzle`, what the jamming puzzle's turn of that layer does to its own
    /// stickers.
    layer_perms: Vec<Perm>,
    /// Per axis, how many of the jamming puzzle's steps one of H's steps is.
    step: Vec<u32>,
    /// The group solvers for `puzzle`, with their tables.
    solvers: Solvers,
    /// The stabiliser chain of H on the jamming puzzle's stickers.
    chain: StabiliserChain,
}

/// Everything phase 1 and phase 2 need for one jamming puzzle, built once.
pub struct ShapeSolver {
    /// Moves, placements and what each move turns, in a fixed frame.
    model: Model,
    /// Per sticker and pose (flattened), the place it is then at: centroid and normal.
    place_of: Vec<u32>,
    /// Per place, the sticker at home there, or [`NONE`].
    home_at: Vec<u32>,
    /// The solved shape.
    home: u64,
    /// The solved shape of the pieces that show ([`Model::visible_shape`]): where phase 1 by the
    /// free turns ends, since they cannot tell how a core wholly inside lies.
    home_visible: u64,
    /// Per placement, the fewest moves that bring a piece in it to a placement some piece has
    /// at home, the piece moved alone and nothing blocking: what leads the search for the shape.
    reach: Vec<u8>,
    /// Shapes near home and their distance from it, in moves: every shape within
    /// `radius` moves.
    near: HashMap<u64, u8>,
    /// How far `near` is complete.
    radius: u8,
    /// Whether `near` holds every shape the puzzle has.
    pub complete: bool,
    /// The loops found that H does not already hold.
    loops: Vec<Loop>,
    /// The stabiliser chain of G\* (or of what the loops found generate), on stickers.
    chain: StabiliserChain,
    /// H as a compiled puzzle, where one can be made.
    home_group: Option<HomeGroup>,
    /// H's turns of one layer, as loops: what generates H for the word tables where H is not a
    /// compiled puzzle (a 3×3×9 II's centre strips are regions, which an ordinary puzzle cannot
    /// hold).
    home_turns: Vec<Loop>,
    /// The order of H on the stickers, labelled: what the loops add shows against it.
    h_order: BigUint,
    /// The stabiliser-chain solver over G\*, built when first needed.
    words: OnceLock<Result<Words, String>>,
    /// The turns nothing ever blocks, as a puzzle of their own, where the table round home does
    /// not hold every shape and they make one ([`super::free`]): phase 1's way home from afar.
    free: Option<FreeGroup>,
    /// The rider loops: short loops that leave everything the free turns carry rigidly where it
    /// was and move only what rides on it ([`Self::shadow_loops`]).
    riders: Vec<Loop>,
    /// The stabiliser chain of the group the rider loops generate, on stickers.
    rider_chain: Option<StabiliserChain>,
    /// The stabiliser-chain solver over that group, built when first needed.
    rider_words: OnceLock<Result<Words, String>>,
}

/// The pose data of a jamming puzzle, or why there is none.
fn jamming(puzzle: &CompiledPuzzle) -> Result<&Jamming, SolveError> {
    puzzle
        .jamming
        .as_ref()
        .ok_or_else(|| SolveError::Unavailable("not a jamming puzzle".into()))
}

/// `a` then `b`, on permutations given by images.
fn then(a: &[u16], b: &[u16]) -> Perm {
    a.iter().map(|&x| b[x as usize]).collect()
}

/// The inverse of a permutation given by images.
fn invert(a: &[u16]) -> Perm {
    let mut out = vec![0u16; a.len()];
    for (i, &x) in a.iter().enumerate() {
        out[x as usize] = i as u16;
    }
    out
}

/// The turn that undoes `turn`.
fn undo(puzzle: &CompiledPuzzle, turn: &Turn) -> Turn {
    let order = puzzle.axes[turn.axis].order;
    Turn {
        axis: turn.axis,
        layers: turn.layers.clone(),
        amount: order - turn.amount % order,
    }
}

/// The turns that undo `turns`, in order.
fn undo_all(puzzle: &CompiledPuzzle, turns: &[Turn]) -> Vec<Turn> {
    turns.iter().rev().map(|t| undo(puzzle, t)).collect()
}

/// Turns of the same block in a row merged into one, and turns by nothing dropped. Merging
/// never makes a sequence impossible: a turn's rules look at where it starts and where it ends,
/// and the merged turn starts and ends where the two did.
pub fn merge_turns(puzzle: &CompiledPuzzle, turns: Vec<Turn>) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::with_capacity(turns.len());
    for t in turns {
        let order = puzzle.axes[t.axis].order;
        match out.last_mut() {
            Some(last) if last.axis == t.axis && last.layers == t.layers => {
                last.amount = (last.amount + t.amount) % order;
                if last.amount == 0 {
                    out.pop();
                }
            }
            _ if t.amount % order != 0 => out.push(t),
            _ => {}
        }
    }
    out
}

/// A search for shapes: what it found and how it got there.
struct Found {
    /// Per shape found, its key.
    keys: Vec<u64>,
    /// Per shape found, a state of that shape (the poses, flattened).
    states: Vec<u8>,
    /// Per shape found, the shape it was reached from and the move, or `None` for the start.
    parent: Vec<Option<(u32, u32)>>,
    /// Shape key to index.
    index: HashMap<u64, u32>,
}

impl Found {
    /// A search that has found only `start`.
    fn new(key: u64, start: &[u8]) -> Self {
        Self {
            keys: vec![key],
            states: start.to_vec(),
            parent: vec![None],
            index: HashMap::from([(key, 0)]),
        }
    }

    /// Adds a shape reached from `from` by move `turn`, with a state of it. Its index.
    fn add(&mut self, key: u64, state: &[u8], from: u32, turn: u32) -> u32 {
        let i = self.keys.len() as u32;
        self.keys.push(key);
        self.states.extend_from_slice(state);
        self.parent.push(Some((from, turn)));
        self.index.insert(key, i);
        i
    }

    /// The state kept for shape `i`.
    fn state(&self, i: u32, n: usize) -> &[u8] {
        &self.states[i as usize * n..(i as usize + 1) * n]
    }

    /// The moves from the start to shape `i`.
    fn path(&self, mut i: u32) -> Vec<u32> {
        let mut moves = Vec::new();
        while let Some((from, turn)) = self.parent[i as usize] {
            moves.push(turn);
            i = from;
        }
        moves.reverse();
        moves
    }
}

impl ShapeSolver {
    /// Searches the shapes round home, finds the loops and H, and builds their chains.
    pub fn build(
        puzzle: &CompiledPuzzle,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Self, SolveError> {
        let jam = jamming(puzzle)?;
        let model = Model::new(puzzle, jam, Blocks::FixedFrame);
        let pose_count = jam.poses.len();

        // Places: where a sticker can be, by centroid and outward normal.
        let mut places: HashMap<([i64; 3], [i64; 3]), u32> = HashMap::new();
        let mut place_of = Vec::with_capacity(puzzle.stickers.len() * pose_count);
        for s in &puzzle.stickers {
            for m in &jam.poses {
                let c = quantise(apply(m, [s.centroid.x, s.centroid.y, s.centroid.z]));
                let d = quantise(apply(m, [s.normal.x, s.normal.y, s.normal.z]));
                let next = places.len() as u32;
                place_of.push(*places.entry((c, d)).or_insert(next));
            }
        }
        let mut home_at = vec![NONE; places.len()];
        for s in 0..puzzle.stickers.len() {
            home_at[place_of[s * pose_count] as usize] = s as u32;
        }
        let solved = PoseState::grid(puzzle).poses;
        let reach = reach(puzzle, jam, &model);
        let mut codes = Vec::new();
        let home = model.shape(&solved, &mut codes);
        let home_visible = model.visible_shape(&solved, &mut codes);

        let mut solver = Self {
            place_of,
            home_at,
            home,
            home_visible,
            reach,
            near: HashMap::from([(home, 0)]),
            radius: 0,
            complete: false,
            loops: Vec::new(),
            chain: StabiliserChain::build(puzzle.stickers.len(), &[], &base(puzzle), 0, 1, |_| {
                ControlFlow::Continue(())
            })
            .map_err(|_| SolveError::Cancelled)?,
            home_group: None,
            home_turns: Vec::new(),
            h_order: BigUint::one(),
            words: OnceLock::new(),
            free: None,
            riders: Vec::new(),
            rider_chain: None,
            rider_words: OnceLock::new(),
            model,
        };
        let found = solver.search_near(puzzle, jam, &solved, on_progress)?;
        if !solver.complete {
            let free = FreeGroup::new(puzzle, jam, &solver.model, on_progress)?;
            solver.free = solver.trusted(puzzle, free, on_progress)?;
        }
        solver.find_loops(puzzle, jam, &found, on_progress)?;
        Ok(solver)
    }

    /// The breadth-first search over shapes from home, in whole levels up to
    /// [`MAX_NEAR_SHAPES`]: fills `near`, and returns what it found for the loops.
    fn search_near(
        &mut self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        solved: &[u8],
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Found, SolveError> {
        let n = puzzle.pieces.len();
        let mut found = Found::new(self.home, solved);
        let mut level: Vec<u32> = vec![0];
        let mut depth: u8 = 0;
        let (mut codes, mut child) = (Vec::new(), Vec::with_capacity(n));
        self.complete = true;
        'levels: while !level.is_empty() {
            let mut next: Vec<(u64, Vec<u8>, u32, u32)> = Vec::new();
            let mut seen: HashMap<u64, ()> = HashMap::new();
            for &i in &level {
                // A level that will not fit is left out whole, so there is no need to finish
                // it: on a big cuboid that level is most of the search.
                if found.keys.len() + next.len() > MAX_NEAR_SHAPES {
                    self.complete = false;
                    break 'levels;
                }
                let state = found.state(i, n).to_vec();
                let legal = self.model.legal(puzzle, &state);
                for (t, _) in legal.iter().enumerate().filter(|&(_, &ok)| ok) {
                    self.model.apply_into(jam, t, &state, &mut child);
                    let key = self.model.shape(&child, &mut codes);
                    if found.index.contains_key(&key) || seen.contains_key(&key) {
                        continue;
                    }
                    seen.insert(key, ());
                    next.push((key, child.clone(), i, t as u32));
                }
                if on_progress(Progress {
                    depth: u32::from(depth) + 1,
                    nodes: found.keys.len() as u64,
                })
                .is_break()
                {
                    return Err(SolveError::Cancelled);
                }
            }
            if next.is_empty() {
                break;
            }
            if found.keys.len() + next.len() > MAX_NEAR_SHAPES {
                self.complete = false;
                break;
            }
            depth += 1;
            level = next
                .into_iter()
                .map(|(key, state, from, t)| {
                    self.near.insert(key, depth);
                    found.add(key, &state, from, t)
                })
                .collect();
            self.radius = depth;
        }
        Ok(found)
    }

    /// The loops: every edge between shapes the search kept a state for, outside its tree, closes
    /// one (the path to its start, the move, the path back from its end). The length-one loops
    /// from home are H's turns; the rest are kept only where they add to the group.
    fn find_loops(
        &mut self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        found: &Found,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(), SolveError> {
        let n = puzzle.pieces.len();
        let degree = puzzle.stickers.len();
        let base = base(puzzle);
        let shapes = found.keys.len().min(MAX_LOOP_SHAPES) as u32;
        let mut child = Vec::with_capacity(n);
        let mut codes = Vec::new();
        let paths: Vec<Vec<u32>> = (0..shapes).map(|i| found.path(i)).collect();
        let turns = |moves: &[u32]| -> Vec<Turn> {
            moves
                .iter()
                .map(|&m| self.model.turns[m as usize].clone())
                .collect()
        };

        // H: the moves from home that keep the home shape.
        let solved = found.state(0, n).to_vec();
        let legal = self.model.legal(puzzle, &solved);
        let mut h_moves: Vec<Loop> = Vec::new();
        for (t, _) in legal.iter().enumerate().filter(|&(_, &ok)| ok) {
            self.model.apply_into(jam, t, &solved, &mut child);
            if self.model.shape(&child, &mut codes) == self.home {
                let perm = self
                    .perm_of(puzzle, &child)
                    .expect("a state of the home shape has its stickers at home");
                h_moves.push(Loop {
                    turns: vec![self.model.turns[t].clone()],
                    perm,
                });
            }
        }
        let h_perms: Vec<Perm> = h_moves.iter().map(|l| l.perm.clone()).collect();
        let h_chain = StabiliserChain::build(degree, &h_perms, &base, 1, CONFIRMATIONS, |p| {
            on_progress(p)
        })
        .map_err(|_| SolveError::Cancelled)?;
        self.h_order = h_chain.order();
        self.home_group = HomeGroup::new(puzzle, &h_moves, h_chain.clone());
        self.home_turns = h_moves
            .iter()
            .filter(|l| l.turns[0].layers.start() == l.turns[0].layers.end())
            .cloned()
            .collect();

        // G*: H and every loop it does not hold yet.
        let mut generators = h_perms;
        let mut chain = h_chain;
        let mut settled = 0;
        let mut sticker_at: Vec<u32> = vec![NONE; self.home_at.len()];
        'shapes: for v in 0..shapes {
            let state = found.state(v, n).to_vec();
            let legal = self.model.legal(puzzle, &state);
            for (t, _) in legal.iter().enumerate().filter(|&(_, &ok)| ok) {
                self.model.apply_into(jam, t, &state, &mut child);
                let key = self.model.shape(&child, &mut codes);
                let Some(&w) = found.index.get(&key) else {
                    continue;
                };
                if w >= shapes || found.parent[w as usize] == Some((v, t as u32)) {
                    continue;
                }
                if v == 0 && w == 0 {
                    continue; // H's own moves, already in
                }
                // Where each sticker is in the kept state of the end shape.
                let end = found.state(w, n);
                for (s, sticker) in puzzle.stickers.iter().enumerate() {
                    let at = self.place(s, end[sticker.piece]);
                    sticker_at[at as usize] = s as u32;
                }
                let perm: Perm = puzzle
                    .stickers
                    .iter()
                    .enumerate()
                    .map(|(s, sticker)| {
                        sticker_at[self.place(s, child[sticker.piece]) as usize] as u16
                    })
                    .collect();
                if chain.contains(&perm) {
                    // With every shape known, every loop is looked at: that is what makes the
                    // group exact. Otherwise the search stops once loops stop adding to it.
                    settled += 1;
                    if !self.complete && settled >= LOOPS_SETTLED {
                        break 'shapes;
                    }
                    continue;
                }
                settled = 0;
                let mut moves = paths[v as usize].clone();
                moves.push(t as u32);
                let mut turned = turns(&moves);
                turned.extend(undo_all(puzzle, &turns(&paths[w as usize])));
                self.loops.push(Loop {
                    turns: turned,
                    perm: perm.clone(),
                });
                generators.push(perm);
                chain = StabiliserChain::build(degree, &generators, &base, 1, CONFIRMATIONS, |p| {
                    on_progress(p)
                })
                .map_err(|_| SolveError::Cancelled)?;
            }
            if on_progress(Progress {
                depth: 0,
                nodes: u64::from(v),
            })
            .is_break()
            {
                return Err(SolveError::Cancelled);
            }
        }
        if self.free.is_some() {
            self.shadow_loops(puzzle, &mut generators, &mut chain, on_progress)?;
        } else {
            self.sample_loops(puzzle, jam, &mut generators, &mut chain, on_progress)?;
        }
        if !self.complete {
            self.scramble_loops(puzzle, &mut generators, &mut chain, on_progress)?;
        }
        self.chain = chain;
        Ok(())
    }

    /// Loops from scrambles: scrambles brought home by phase 1, the scramble and the way back
    /// making a loop, kept where it adds to the group, until [`SCRAMBLES_SETTLED`] in a row that
    /// came home add nothing, or [`MAX_SCRAMBLE_LOOPS`] were tried. The scrambler pulls pieces
    /// apart wherever a short run of turns can (`jam::scramble`), and the colourings its
    /// scrambles reach are what phase 2 is asked to solve; the edges round home and short random
    /// walks find some of the loops they need only by luck. A 3×3×5's group came out an eighth
    /// of what its scrambles reach: a quarter of them could not be solved. A fixed four was not
    /// enough either: a 2×4×6's group came out half of what one scramble in five needs. A
    /// scramble phase 1 does not bring home within [`SCRAMBLE_DESCENTS`] is passed over and does
    /// not count: here it would only cost time.
    fn scramble_loops(
        &mut self,
        puzzle: &CompiledPuzzle,
        generators: &mut Vec<Perm>,
        chain: &mut StabiliserChain,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(), SolveError> {
        let degree = puzzle.stickers.len();
        let base = base(puzzle);
        let mut settled = 0;
        let enough = if self.free.is_some() {
            SCRAMBLES_SETTLED_FREE
        } else {
            SCRAMBLES_SETTLED
        };
        for seed in 0..MAX_SCRAMBLE_LOOPS {
            if settled >= enough {
                break;
            }
            let scramble =
                crate::jam::scramble(puzzle, 0x006c_6f6f_7073 + seed, puzzle.scramble_length);
            // A scramble starts from solved, which is the grid state but on a puzzle solved off
            // the grid, whose scrambles start by turning onto it.
            let mut walked = PoseState::solved(puzzle);
            if crate::jam::apply_moves(puzzle, &mut walked, &scramble).is_err() {
                continue;
            }
            let way =
                self.restore_with(puzzle, &walked, SCRAMBLE_DESCENTS, false, true, on_progress);
            let (back, home) = match way {
                Ok(way) => way,
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                Err(_) => continue,
            };
            let Some(perm) = self.perm_of(puzzle, &home.poses) else {
                continue;
            };
            if chain.contains(&perm) {
                settled += 1;
                continue;
            }
            settled = 0;
            let mut turns: Vec<Turn> = scramble.iter().map(|m| m.turn(puzzle)).collect();
            turns.extend(back);
            self.loops.push(Loop {
                turns: merge_turns(puzzle, turns),
                perm: perm.clone(),
            });
            generators.push(perm);
            *chain = StabiliserChain::build(degree, generators, &base, 1, CONFIRMATIONS, |p| {
                on_progress(p)
            })
            .map_err(|_| SolveError::Cancelled)?;
        }
        Ok(())
    }

    /// The free turns' puzzle, if it brings scrambles home: [`FREE_PROBES`] scrambles, each
    /// restored by the free turns alone. On a puzzle whose states come in kinds with different
    /// free turns (a 2×4×6) the turns free everywhere reach too little, and phase 1 is left to
    /// the search, as if there were none.
    fn trusted(
        &self,
        puzzle: &CompiledPuzzle,
        free: Option<FreeGroup>,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Option<FreeGroup>, SolveError> {
        let Some(free) = free else {
            return Ok(None);
        };
        for seed in 0..FREE_PROBES {
            // From solved, as the scramble was made.
            let mut state = PoseState::solved(puzzle);
            let scramble =
                crate::jam::scramble(puzzle, 0x0070_726f_6265 + seed, puzzle.scramble_length);
            if crate::jam::apply_moves(puzzle, &mut state, &scramble).is_err() {
                return Ok(None);
            }
            let mut codes = Vec::new();
            if self.model.shape(&state.poses, &mut codes) == self.home {
                continue;
            }
            let way = free.restore(puzzle, &self.model, &state, self.home_visible, on_progress)?;
            if way.is_none() {
                return Ok(None);
            }
        }
        Ok(Some(free))
    }

    /// What a turn that is not free amounts to beside the free turns: its *twin*, and the loop
    /// the two make. The turn takes `now` to `next`, and `shadow` is free turns from home to
    /// the shape of `now`. Every turn that is not free either leaves the shape alone or leads to
    /// the shape some free turn leads to ([`super::free`]): that free turn is its twin, and
    /// nothing is its twin in the first case ([`FreeGroup::twins`] names the free turns it can
    /// be). Of several twins the one is taken that moves the most bearers as the turn did
    /// (`bearers`, [`FreeGroup::bearers`]: the pieces phase 1 pins when not every piece can be),
    /// then the deepest classes of pieces (`depths`, [`FreeGroup::depths`]), then the most
    /// pieces. The loop is the
    /// shadow, the turn, its twin undone, the shadow undone: it puts back whatever the free
    /// turns carry rigidly and leaves only the riders moved (a 4×4×6's caps turned on the cube
    /// they sit on). `None` if the turn has no twin; no loop if it cannot be made from the
    /// solved puzzle or does not end on the home shape.
    #[allow(clippy::too_many_arguments)]
    fn shadowed(
        &self,
        puzzle: &CompiledPuzzle,
        free: &FreeGroup,
        depths: &[usize],
        bearers: &[bool],
        now: &[u8],
        next: &[u8],
        turn: &Turn,
        shadow: &[Turn],
    ) -> Option<(Option<Turn>, Option<Loop>)> {
        let mut codes = Vec::new();
        // How well a twin's state agrees with the turn's: how few bearers they put differently
        // (phase 1 pins those first), then the depth of the deepest piece they put differently
        // (none is best), then how few pieces.
        let agreement = |twin: &[u8]| {
            let apart = twin
                .iter()
                .zip(next)
                .enumerate()
                .filter(|(_, (x, y))| x != y);
            let deepest = apart.clone().map(|(p, _)| depths[p]).min();
            (
                std::cmp::Reverse(apart.clone().filter(|&(p, _)| bearers[p]).count()),
                deepest.unwrap_or(usize::MAX),
                std::cmp::Reverse(apart.count()),
            )
        };
        let key = self.model.shape(next, &mut codes);
        // Doing nothing is a twin where the turn leaves the shape alone.
        let mut twin = (key == self.model.shape(now, &mut codes)).then(|| (agreement(now), None));
        for a in free.twins(turn) {
            let mut s = PoseState {
                poses: now.to_vec(),
            };
            if s.turn(puzzle, &a).is_err() || self.model.shape(&s.poses, &mut codes) != key {
                continue;
            }
            let score = agreement(&s.poses);
            if twin.as_ref().is_none_or(|(best, _)| score > *best) {
                twin = Some((score, Some(a)));
            }
        }
        let (_, twin) = twin?;
        // The loop, made from the solved puzzle: `now` may have riders moved already, by turns
        // earlier in a walk, and what the loop does must be the loop's own doing.
        let mut turns = shadow.to_vec();
        turns.push(turn.clone());
        turns.extend(twin.iter().map(|a| undo(puzzle, a)));
        turns.extend(undo_all(puzzle, shadow));
        let mut end = PoseState::grid(puzzle);
        let found = turns
            .iter()
            .all(|t| end.turn(puzzle, t).is_ok())
            .then(|| self.perm_of(puzzle, &end.poses))
            .flatten()
            .map(|perm| Loop {
                turns: merge_turns(puzzle, turns),
                perm,
            });
        Some((twin, found))
    }

    /// The rider loops ([`Self::shadowed`]): the loops that generate what is left to solve after
    /// phase 1 has brought home, piece for piece, everything the free turns carry rigidly. They
    /// are looked for where turns that are not free are possible, which is mostly near home
    /// (such a turn needs what it turns to lie symmetrically), in two ways:
    ///
    /// - **Every shape within [`RIDER_SEARCH_DEPTH`] free turns of home**, breadth-first, with
    ///   every turn that is not free tried at each: a 3×5×7 with both its 5×7 sides turned a
    ///   quarter has only the middle row of each cap left to turn, which no turn at home does.
    ///   Bounded by [`RIDER_SEARCH_TURNS`].
    /// - **Random walks** out from home, any possible turn at each step and half the draws from
    ///   the turns that are not free, each with its *shadow*: the walk with every such turn left
    ///   out or replaced by its twin, which is free turns to the same shapes. The nearer home
    ///   the turn, the shorter its loop: so the walks start short ([`RIDER_WALK`] turns at most)
    ///   and double in length, up to a scramble's, each time [`RIDERS_SETTLED`] walks in a row
    ///   (fewer on a big puzzle) have added nothing. Far from home such turns are rare, but
    ///   they do happen, and what they do there is not always something a turn near home does.
    ///
    /// Loops are kept where they add to the group.
    fn shadow_loops(
        &mut self,
        puzzle: &CompiledPuzzle,
        generators: &mut Vec<Perm>,
        chain: &mut StabiliserChain,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(), SolveError> {
        let Some(free) = &self.free else {
            return Ok(());
        };
        let depths = free.depths(puzzle.pieces.len());
        let bearers = free.bearers();
        let unbound: Vec<usize> = (0..self.model.turns.len())
            .filter(|&t| free.is_free(&self.model.turns[t]))
            .collect();
        // The turns that are not free: every block of layers short of a whole axis, the blocks
        // in the middle too, which the search over shapes leaves out. Everything between two
        // caps turns where neither cap turns alone.
        let mut bound: Vec<Turn> = Vec::new();
        for (axis, a) in puzzle.axes.iter().enumerate() {
            let last = a.layer_count() - 1;
            for low in 0..=last {
                for high in low..=last {
                    for amount in 1..a.order {
                        let turn = Turn {
                            axis,
                            layers: low..=high,
                            amount,
                        };
                        if (low, high) != (0, last) && !free.is_free(&turn) {
                            bound.push(turn);
                        }
                    }
                }
            }
        }
        // A turn made with the full rules, or `None` if it is blocked.
        let made = |poses: &[u8], turn: &Turn| {
            let mut s = PoseState {
                poses: poses.to_vec(),
            };
            s.turn(puzzle, turn).is_ok().then_some(s.poses)
        };
        // Walks of each length go on until this many in a row add nothing: fewer on a big
        // puzzle, where each costs more.
        let settle = (RIDERS_SETTLED * 64 / puzzle.pieces.len().max(64)).max(24);
        let degree = puzzle.stickers.len();
        let base = base(puzzle);
        let mut riders: Vec<Loop> = Vec::new();
        // Keeps a loop if it adds to the group, and says whether it did.
        let mut keep = |found: Loop,
                        riders: &mut Vec<Loop>,
                        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>|
         -> Result<bool, SolveError> {
            if chain.contains(&found.perm) {
                return Ok(false);
            }
            generators.push(found.perm.clone());
            riders.push(found);
            *chain = StabiliserChain::build(
                degree,
                generators,
                &base,
                1,
                CONFIRMATIONS,
                &mut *on_progress,
            )
            .map_err(|_| SolveError::Cancelled)?;
            Ok(true)
        };

        // Every shape near home by free turns.
        let budget = RIDER_SEARCH_TURNS * 64 / puzzle.pieces.len().max(64) as u64;
        let mut tried = 0u64;
        let mut codes = Vec::new();
        let mut seen: HashSet<u64> = HashSet::from([self.home]);
        let mut level: Vec<(Vec<u8>, Vec<Turn>)> =
            vec![(PoseState::grid(puzzle).poses, Vec::new())];
        'search: for depth in 0..=RIDER_SEARCH_DEPTH {
            let mut next_level = Vec::new();
            for (now, shadow) in &level {
                for turn in &bound {
                    tried += 1;
                    let Some(next) = made(now, turn) else {
                        continue;
                    };
                    if let Some((_, Some(found))) =
                        self.shadowed(puzzle, free, &depths, bearers, now, &next, turn, shadow)
                    {
                        keep(found, &mut riders, on_progress)?;
                    }
                }
                if depth < RIDER_SEARCH_DEPTH {
                    for &t in &unbound {
                        tried += 1;
                        let Some(next) = self.try_move(puzzle, now, t) else {
                            continue;
                        };
                        if seen.insert(self.model.shape(&next, &mut codes)) {
                            let mut way = shadow.clone();
                            way.push(self.model.turns[t].clone());
                            next_level.push((next, way));
                        }
                    }
                }
                if tried > budget {
                    break 'search;
                }
                if on_progress(Progress {
                    depth: depth as u32,
                    nodes: tried,
                })
                .is_break()
                {
                    return Err(SolveError::Cancelled);
                }
            }
            level = next_level;
        }

        // Random walks.
        let mut rng = Rng::new(0x7269_6465_7273);
        let mut longest = RIDER_WALK;
        let mut settled = 0;
        for walk in 0..MAX_RIDER_WALKS {
            if settled >= settle {
                if longest >= puzzle.scramble_length as usize {
                    break;
                }
                longest = (2 * longest).min(puzzle.scramble_length as usize);
                settled = 0;
            }
            let mut added = false;
            let mut now = PoseState::grid(puzzle).poses;
            let mut shadow: Vec<Turn> = Vec::new();
            for _ in 0..1 + rng.below(longest) {
                // A possible turn, drawn until one is: half the draws from those not free,
                // which are what make riders move.
                let mut drawn = None;
                for _ in 0..24 {
                    let turn = if !bound.is_empty() && rng.coin() {
                        &bound[rng.below(bound.len())]
                    } else {
                        &self.model.turns[rng.below(self.model.turns.len())]
                    };
                    if let Some(next) = made(&now, turn) {
                        drawn = Some((turn, next));
                        break;
                    }
                }
                let Some((turn, next)) = drawn else {
                    break;
                };
                if free.is_free(turn) {
                    shadow.push(turn.clone());
                    now = next;
                    continue;
                }
                let Some((twin, found)) =
                    self.shadowed(puzzle, free, &depths, bearers, &now, &next, turn, &shadow)
                else {
                    // A turn the free turns do not shadow: nothing more from this walk.
                    break;
                };
                if let Some(found) = found {
                    added |= keep(found, &mut riders, on_progress)?;
                }
                shadow.extend(twin);
                now = next;
            }
            settled = if added { 0 } else { settled + 1 };
            if on_progress(Progress {
                depth: 0,
                nodes: walk as u64,
            })
            .is_break()
            {
                return Err(SolveError::Cancelled);
            }
        }
        if !riders.is_empty() {
            let perms: Vec<Perm> = riders.iter().map(|l| l.perm.clone()).collect();
            self.rider_chain = Some(
                StabiliserChain::build(degree, &perms, &base, 1, CONFIRMATIONS, &mut *on_progress)
                    .map_err(|_| SolveError::Cancelled)?,
            );
            self.loops.extend(riders.iter().cloned());
            self.riders = riders;
        }
        Ok(())
    }

    /// More loops, from random walks: random moves out from home, past the table, then phase 1
    /// back home ([`Self::restore`]). The two ways differ, so the walk and the way back make a
    /// loop, which is kept where it adds to the group. The edges of the search round home only
    /// close short loops; the colourings phase 1 brings home from far shapes need longer ones
    /// (a 3×3×5's do). Stops after [`WALKS_SETTLED`] walks in a row add nothing, or after
    /// [`MAX_WALKS`].
    fn sample_loops(
        &mut self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        generators: &mut Vec<Perm>,
        chain: &mut StabiliserChain,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(), SolveError> {
        if self.complete || self.radius == 0 {
            return Ok(());
        }
        let degree = puzzle.stickers.len();
        let base = base(puzzle);
        let mut rng = Rng::new(0x006c_6f6f_7073);
        let mut child = Vec::new();
        let mut settled = 0;
        for walk in 0..MAX_WALKS {
            if settled >= WALKS_SETTLED {
                break;
            }
            let mut now = PoseState::grid(puzzle).poses;
            let mut moves: Vec<usize> = Vec::new();
            let reach = 4 * usize::from(self.radius) + 4;
            let length = usize::from(self.radius) + 1 + rng.below(reach);
            for _ in 0..length {
                let legal: Vec<usize> = self
                    .model
                    .legal(puzzle, &now)
                    .iter()
                    .enumerate()
                    .filter(|&(_, &ok)| ok)
                    .map(|(t, _)| t)
                    .collect();
                if legal.is_empty() {
                    break;
                }
                let t = legal[rng.below(legal.len())];
                self.model.apply_into(jam, t, &now, &mut child);
                std::mem::swap(&mut now, &mut child);
                moves.push(t);
            }
            // One greedy descent: a walk whose way home is hard is skipped, not searched for. It
            // counts as a walk that added nothing: where phase 1 cannot bring short walks home,
            // it will not bring scrambles home either, and the walks would only cost time.
            let walked = PoseState { poses: now };
            let Ok((back, home)) = self.restore_with(puzzle, &walked, 1, false, true, &mut |_| {
                ControlFlow::Continue(())
            }) else {
                settled += 1;
                continue;
            };
            let Some(perm) = self.perm_of(puzzle, &home.poses) else {
                continue;
            };
            if chain.contains(&perm) {
                settled += 1;
                continue;
            }
            settled = 0;
            let mut turns: Vec<Turn> = moves.iter().map(|&m| self.model.turns[m].clone()).collect();
            turns.extend(back);
            self.loops.push(Loop {
                turns: merge_turns(puzzle, turns),
                perm: perm.clone(),
            });
            generators.push(perm);
            *chain = StabiliserChain::build(degree, generators, &base, 1, CONFIRMATIONS, |p| {
                on_progress(p)
            })
            .map_err(|_| SolveError::Cancelled)?;
            if on_progress(Progress {
                depth: 0,
                nodes: walk as u64,
            })
            .is_break()
            {
                return Err(SolveError::Cancelled);
            }
        }
        Ok(())
    }

    /// The place sticker `s` is at when its piece has `pose`.
    fn place(&self, s: usize, pose: u8) -> u32 {
        self.place_of[s * self.model.pose_count + pose as usize]
    }

    /// Where each home sticker is now, as the sticker whose home that is: `perm[s]` for sticker
    /// `s`. `None` unless every sticker is at a home place (the home shape, stickers outward).
    fn perm_of(&self, puzzle: &CompiledPuzzle, poses: &[u8]) -> Option<Perm> {
        puzzle
            .stickers
            .iter()
            .enumerate()
            .map(|(s, sticker)| {
                let home = self.home_at[self.place(s, poses[sticker.piece]) as usize];
                (home != NONE).then_some(home as u16)
            })
            .collect()
    }

    /// The order of G\* as far as the loops found generate it.
    pub fn order(&self) -> BigUint {
        self.chain.order()
    }

    /// The order of H, the shape-keeping turns.
    pub fn home_group_order(&self) -> BigUint {
        self.h_order.clone()
    }

    /// The shapes in the table round home.
    pub fn near_shapes(&self) -> usize {
        self.near.len()
    }

    /// The loops found beyond H's turns.
    pub fn loops(&self) -> &[Loop] {
        &self.loops
    }

    /// The free turns as a puzzle of their own, where they make one.
    pub fn free_group(&self) -> Option<&FreeGroup> {
        self.free.as_ref()
    }

    /// H as a compiled puzzle, where one can be made.
    pub fn home_group(&self) -> Option<&HomeGroup> {
        self.home_group.as_ref()
    }

    /// Both phases: turns that solve `state`. Where the free turns bring the shape home they
    /// are tried first; where the shape is in the table round home, the way down the table is
    /// tried too (a few turns, where the free turns take a whole solve of their puzzle), and the
    /// shorter answer is kept. Where the free turns do not reach the shape, the search does
    /// phase 1.
    pub fn solve(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let mut best: Option<Vec<Turn>> = None;
        let mut failure: Option<SolveError> = None;
        let mut codes = Vec::new();
        let near = self
            .near
            .contains_key(&self.model.shape(&state.poses, &mut codes));
        let freed = self.free_way(puzzle, state, on_progress)?;
        let mut ways: Vec<(Vec<Turn>, PoseState)> = freed.into_iter().collect();
        if near || ways.is_empty() {
            match self.restore_with(puzzle, state, DESCENTS, true, false, on_progress) {
                Ok(way) => ways.push(way),
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                Err(e) => failure = Some(e),
            }
        }
        for (mut turns, home) in ways {
            match self.solve_colours(puzzle, &home, on_progress) {
                Ok(colours) => {
                    turns.extend(colours);
                    let turns = merge_turns(puzzle, turns);
                    if best.as_ref().is_none_or(|b| turns.len() < b.len()) {
                        best = Some(turns);
                    }
                }
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                Err(e) => failure = Some(e),
            }
        }
        best.ok_or_else(|| {
            failure.unwrap_or_else(|| SolveError::Failed("no way home was tried".into()))
        })
    }

    /// Phase 1 by the free turns ([`FreeGroup::restore`]), or `None` where they do not reach the
    /// shape. Turns that are not free can add up to a turn of the whole puzzle the free turns
    /// cannot make: a 3×5×7 whose layers have carried everything a quarter round its long axis
    /// stands 5 wide and 3 high, and every piece lies where no cluster of F ever does. Such a
    /// shape looks solved once it comes home in that orientation, so where the free turns
    /// cannot read the shape as it is, it is turned whole first (never blocked), each of the
    /// rotations [`whole_turns`] makes, and read again.
    fn free_way(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Option<(Vec<Turn>, PoseState)>, SolveError> {
        let Some(free) = &self.free else {
            return Ok(None);
        };
        if let Some(way) =
            free.restore(puzzle, &self.model, state, self.home_visible, on_progress)?
        {
            return Ok(Some(way));
        }
        for whole in whole_turns(puzzle) {
            let mut turned = state.clone();
            if whole.iter().any(|t| turned.turn(puzzle, t).is_err())
                || free.strays(&self.model, &turned.poses) > 0
            {
                continue;
            }
            if let Some((rest, reached)) =
                free.restore(puzzle, &self.model, &turned, self.home_visible, on_progress)?
            {
                let mut turns = whole;
                turns.extend(rest);
                return Ok(Some((turns, reached)));
            }
        }
        Ok(None)
    }

    /// Phase 1: turns that bring `state` to the home shape, and the state they reach.
    pub fn restore(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(Vec<Turn>, PoseState), SolveError> {
        self.restore_with(puzzle, state, DESCENTS, true, true, on_progress)
    }

    /// [`Self::restore`] with at most `descents` descents from outside the table, best-first
    /// searches out of dead ends only with `escape`, and the free turns only with `freely`.
    fn restore_with(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        descents: usize,
        escape: bool,
        freely: bool,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(Vec<Turn>, PoseState), SolveError> {
        let jam = jamming(puzzle)?;
        let n = puzzle.pieces.len();
        let mut codes = Vec::new();
        let mut turns = Vec::new();
        let mut now = state.poses.clone();
        if !self.near.contains_key(&self.model.shape(&now, &mut codes)) {
            // The free turns first: where they reach the shape they bring it straight home.
            let freed = if freely {
                self.free_way(puzzle, state, on_progress)?
            } else {
                None
            };
            let (path, reached) = match freed {
                Some((path, reached)) => (path, reached.poses),
                None => self.walk_in_turned(puzzle, jam, state, descents, escape, on_progress)?,
            };
            turns.extend(path);
            now = reached;
        }
        // The free turns end where everything that shows is home; a core inside may still lie
        // otherwise, out of the table's reach, and nothing that shows needs it home.
        if !self.near.contains_key(&self.model.shape(&now, &mut codes))
            && self.model.visible_shape(&now, &mut codes) == self.home_visible
        {
            return Ok((turns, PoseState { poses: now }));
        }
        // Down the table, a move one closer at a time. Of the moves that reach home, one that
        // leaves the puzzle looking solved is taken where there is one: a side turned by a
        // quarter comes home by a quarter either way, and only one of them needs no phase 2.
        let mut child = Vec::with_capacity(n);
        let mut left = self.near[&self.model.shape(&now, &mut codes)];
        while left > 0 {
            let legal = self.model.legal(puzzle, &now);
            let mut step = None;
            for (t, _) in legal.iter().enumerate().filter(|&(_, &ok)| ok) {
                self.model.apply_into(jam, t, &now, &mut child);
                let key = self.model.shape(&child, &mut codes);
                if self.near.get(&key) != Some(&(left - 1)) {
                    continue;
                }
                if left > 1 || jam.looks_like_grid(&child) {
                    step = Some(t);
                    break;
                }
                step = step.or(Some(t));
            }
            let step = step.ok_or_else(|| {
                SolveError::Failed("no move brings the shape closer to home".into())
            })?;
            self.model.apply_into(jam, step, &now, &mut child);
            std::mem::swap(&mut now, &mut child);
            turns.push(self.model.turns[step].clone());
            left -= 1;
        }
        Ok((turns, PoseState { poses: now }))
    }

    /// How far a shape looks from home: over its pieces, the moves each would need alone to
    /// reach a home placement ([`reach`]). Zero only at home.
    fn estimate(&self, poses: &[u8]) -> usize {
        poses
            .iter()
            .enumerate()
            .map(|(p, &q)| usize::from(self.reach[self.model.placement_of(p, q) as usize]))
            .sum()
    }

    /// Makes move `t` with the full rules, or `None` if it is blocked.
    fn try_move(&self, puzzle: &CompiledPuzzle, poses: &[u8], t: usize) -> Option<Vec<u8>> {
        let mut s = PoseState {
            poses: poses.to_vec(),
        };
        s.turn(puzzle, &self.model.turns[t]).ok()?;
        Some(s.poses)
    }

    /// The estimate of a shape, or zero when it is in the table round home: the goal of the
    /// descent.
    fn goal_estimate(&self, poses: &[u8], codes: &mut Vec<u64>) -> usize {
        if self.near.contains_key(&self.model.shape(poses, codes)) {
            0
        } else {
            self.estimate(poses)
        }
    }

    /// From a shape outside the table, a descent led by [`Self::estimate`] until it meets the
    /// table: the moves, and the state reached. Each step takes what lowers the estimate:
    /// a single move if one does; else a commutator `A B A⁻¹ B⁻¹` or a conjugate `A B A⁻¹` of two
    /// moves, which move few pieces, as a big cube's centres need; else whatever a short
    /// best-first search finds lower. A descent can still end in a dead end the estimate does
    /// not see, so the first takes the best move each time and the later ones, up to
    /// [`DESCENTS`], a random improving one.
    fn walk_in(
        &self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        start: &[u8],
        descents: usize,
        escape: bool,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Way, SolveError> {
        let mut rng = Rng::new(0x7368_6170_6573);
        let mut nodes = 0u64;
        for descent in 0..descents {
            if nodes > self.walk_budget(puzzle) {
                break;
            }
            let random = (descent > 0).then_some(&mut rng);
            if let Some(found) =
                self.descend(puzzle, jam, start, random, escape, &mut nodes, on_progress)?
            {
                return Ok(found);
            }
        }
        Err(SolveError::Unavailable(format!(
            "the shape is too far from home: {descents} descents found no way back"
        )))
    }

    /// [`Self::walk_in`] from the shape as it is or turned whole first. Turns that are not free
    /// add up to turns of the whole puzzle: a 2×4×6 has two kinds of states, its thin side along
    /// one axis or another, the one kind the other turned a quarter round its long axis, and a
    /// descent towards home as it was held may find no way from the other kind. It looks solved
    /// in either orientation, so where the descent from the shape as it is fails, it starts
    /// again from the shape turned whole: one orientation per value of the estimate (the
    /// rotations that keep the outline look alike to it), the lowest first.
    fn walk_in_turned(
        &self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        state: &PoseState,
        descents: usize,
        escape: bool,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Way, SolveError> {
        let first = match self.walk_in(puzzle, jam, &state.poses, descents, escape, on_progress) {
            Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
            Err(e) => e,
            found => return found,
        };
        let mut turned: Vec<(usize, Vec<Turn>, Vec<u8>)> = Vec::new();
        let mut estimates = HashSet::from([self.estimate(&state.poses)]);
        for whole in whole_turns(puzzle) {
            let mut s = state.clone();
            if whole.iter().all(|t| s.turn(puzzle, t).is_ok())
                && estimates.insert(self.estimate(&s.poses))
            {
                turned.push((self.estimate(&s.poses), whole, s.poses));
            }
        }
        turned.sort_by_key(|(estimate, whole, _)| (*estimate, whole.len()));
        // A quarter of the descents each: a shape that comes home turned whole mostly does so
        // at once, and one that does not would otherwise cost each orientation a full search.
        let descents = descents.div_ceil(4);
        for (_, whole, poses) in turned {
            match self.walk_in(puzzle, jam, &poses, descents, escape, on_progress) {
                Ok((path, reached)) => {
                    let mut turns = whole;
                    turns.extend(path);
                    return Ok((turns, reached));
                }
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                Err(_) => {}
            }
        }
        Err(first)
    }

    /// How many shapes phase 1 may look at on this puzzle: [`MAX_WALK_NODES`], scaled down for
    /// puzzles of more than 64 pieces.
    fn walk_budget(&self, puzzle: &CompiledPuzzle) -> u64 {
        MAX_WALK_NODES * 64 / puzzle.pieces.len().max(64) as u64
    }

    /// One descent of [`Self::walk_in`]: `None` if it ends in a dead end. With `random`, each
    /// single move is drawn from those that lower the estimate rather than the best of them;
    /// without `escape`, a dead end that neither a move nor a commutator leaves ends it.
    #[allow(clippy::too_many_arguments)]
    fn descend(
        &self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        start: &[u8],
        mut random: Option<&mut Rng>,
        escape: bool,
        nodes: &mut u64,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Option<Way>, SolveError> {
        let mut codes = Vec::new();
        let mut now = start.to_vec();
        let mut moves: Vec<usize> = Vec::new();
        loop {
            if self.near.contains_key(&self.model.shape(&now, &mut codes)) {
                let turns = moves.iter().map(|&m| self.model.turns[m].clone()).collect();
                return Ok(Some((turns, now)));
            }
            let h = self.estimate(&now);
            if *nodes > self.walk_budget(puzzle) {
                return Ok(None);
            }
            let step = self
                .lower_by_one(puzzle, jam, &now, h, random.as_deref_mut())
                .or_else(|| self.lower_by_commutator(puzzle, jam, &now, h, nodes))
                .or_else(|| {
                    escape
                        .then(|| self.lower_by_search(puzzle, jam, &now, h, nodes))
                        .flatten()
                });
            let Some((path, next)) = step else {
                return Ok(None);
            };
            moves.extend(path);
            now = next;
            *nodes += 1;
            if on_progress(Progress {
                depth: moves.len() as u32,
                nodes: *nodes,
            })
            .is_break()
            {
                return Err(SolveError::Cancelled);
            }
        }
    }

    /// A single move that lowers the estimate below `h`, or reaches the table: the one that
    /// lowers it most, or with `random` any of them, drawn evenly.
    fn lower_by_one(
        &self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        now: &[u8],
        h: usize,
        random: Option<&mut Rng>,
    ) -> Option<(Vec<usize>, Vec<u8>)> {
        let mut codes = Vec::new();
        let mut child = Vec::with_capacity(now.len());
        let mut lower: Vec<(usize, usize)> = Vec::new();
        for (t, _) in self
            .model
            .legal(puzzle, now)
            .iter()
            .enumerate()
            .filter(|&(_, &ok)| ok)
        {
            self.model.apply_into(jam, t, now, &mut child);
            let e = self.goal_estimate(&child, &mut codes);
            if e < h {
                lower.push((e, t));
            }
        }
        let (_, t) = match random {
            Some(rng) if !lower.is_empty() => lower[rng.below(lower.len())],
            _ => *lower.iter().min()?,
        };
        self.model.apply_into(jam, t, now, &mut child);
        Some((vec![t], child))
    }

    /// The commutator or conjugate of two moves that lowers the estimate below `h` the most
    /// (fewer moves first among equals), every move checked with the full rules.
    fn lower_by_commutator(
        &self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        now: &[u8],
        h: usize,
        nodes: &mut u64,
    ) -> Option<(Vec<usize>, Vec<u8>)> {
        let mut codes = Vec::new();
        let mut first = Vec::with_capacity(now.len());
        let mut second = Vec::with_capacity(now.len());
        // (estimate, moves, path, state)
        let mut best: Option<(usize, usize, Vec<usize>, Vec<u8>)> = None;
        let legal = self.model.legal(puzzle, now);
        for (a, _) in legal.iter().enumerate().filter(|&(_, &ok)| ok) {
            self.model.apply_into(jam, a, now, &mut first);
            let undo_a = self.model.inverse_of(puzzle, a);
            let axis = self.model.turns[a].axis;
            let after_a = self.model.legal(puzzle, &first);
            for (b, _) in after_a.iter().enumerate().filter(|&(_, &ok)| ok) {
                if self.model.turns[b].axis == axis {
                    continue;
                }
                *nodes += 1;
                self.model.apply_into(jam, b, &first, &mut second);
                let Some(third) = self.try_move(puzzle, &second, undo_a) else {
                    continue;
                };
                let undo_b = self.model.inverse_of(puzzle, b);
                let fourth = self.try_move(puzzle, &third, undo_b);
                let candidates = [
                    (vec![a, b, undo_a], Some(third)),
                    (vec![a, b, undo_a, undo_b], fourth),
                ];
                for (path, state) in candidates {
                    let Some(state) = state else { continue };
                    let e = self.goal_estimate(&state, &mut codes);
                    let better = best
                        .as_ref()
                        .is_none_or(|(b, len, _, _)| (e, path.len()) < (*b, *len));
                    if e < h && better {
                        best = Some((e, path.len(), path, state));
                    }
                }
            }
        }
        best.map(|(_, _, path, state)| (path, state))
    }

    /// A best-first search from `start`, led by the estimate, up to [`MAX_SEARCH_SHAPES`]
    /// shapes, for any shape whose estimate is below `h` or that is in the table.
    fn lower_by_search(
        &self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        start: &[u8],
        h: usize,
        nodes: &mut u64,
    ) -> Option<(Vec<usize>, Vec<u8>)> {
        let n = puzzle.pieces.len();
        let mut codes = Vec::new();
        let mut found = Found::new(self.model.shape(start, &mut codes), start);
        let mut queue: BinaryHeap<Reverse<(usize, u32, u32)>> = BinaryHeap::new();
        queue.push(Reverse((h, 0, 0)));
        let mut depth: Vec<u32> = vec![0];
        let mut child = Vec::with_capacity(n);
        while let Some(Reverse((_, _, i))) = queue.pop() {
            let state = found.state(i, n).to_vec();
            let legal = self.model.legal(puzzle, &state);
            for (t, _) in legal.iter().enumerate().filter(|&(_, &ok)| ok) {
                self.model.apply_into(jam, t, &state, &mut child);
                let key = self.model.shape(&child, &mut codes);
                if found.index.contains_key(&key) {
                    continue;
                }
                *nodes += 1;
                let j = found.add(key, &child, i, t as u32);
                depth.push(depth[i as usize] + 1);
                let e = self.goal_estimate(&child, &mut codes);
                if e < h {
                    let path = found.path(j).into_iter().map(|m| m as usize).collect();
                    return Some((path, child));
                }
                queue.push(Reverse((e, depth[j as usize], j)));
            }
            if found.keys.len() > MAX_SEARCH_SHAPES {
                return None;
            }
        }
        None
    }

    /// Phase 2: turns that solve a state of the home shape, made of loops, so possible from it.
    pub fn solve_colours(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        // Phase 1 may have finished the job: on Mirror Blocks the shape is all there is to see,
        // and the loops at home are only turns of the whole puzzle, which no solver needs.
        if state.looks_like_grid(puzzle) {
            return Ok(Vec::new());
        }
        let perm = self
            .perm_of(puzzle, &state.poses)
            .ok_or_else(|| SolveError::Failed("the state is not of the home shape".into()))?;
        if !self.chain.contains(&perm) {
            return Err(SolveError::Unavailable(BEYOND.into()));
        }
        // Each way of solving the colours is checked here before it is taken: made with the
        // full rules from `state`, it must end looking solved. A way that does not is passed
        // over for the next.
        let solves = |turns: &[Turn]| {
            let mut end = state.clone();
            turns.iter().all(|t| end.turn(puzzle, t).is_ok()) && end.looks_like_grid(puzzle)
        };
        if let Some(group) = &self.home_group {
            let attempt =
                self.reduce_to_home_group(puzzle, &perm, group)
                    .and_then(|(lead, rest)| {
                        group.solve(puzzle, &rest, on_progress).map(|mut turns| {
                            let mut all = lead;
                            all.append(&mut turns);
                            all
                        })
                    });
            match attempt {
                Ok(turns) if solves(&turns) => return Ok(turns),
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                _ => {}
            }
        }
        // What phase 1 by the free turns leaves is made of rider loops, which are short and
        // generate a small group: its word tables give far shorter answers than G*'s.
        if let Some(riders) = self.rider_chain.as_ref().filter(|c| c.contains(&perm)) {
            let words = match self.rider_words.get() {
                Some(words) => words,
                None => {
                    let built = match Words::build(
                        self.riders.clone(),
                        riders,
                        |t| undo_all(puzzle, t),
                        on_progress,
                    ) {
                        Ok(words) => Ok(words),
                        Err(SolveError::Unavailable(m) | SolveError::Failed(m)) => Err(m),
                        Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                    };
                    self.rider_words.get_or_init(|| built)
                }
            };
            if let Some(turns) = words
                .as_ref()
                .ok()
                .and_then(|w| w.solve(&perm))
                .filter(|t| solves(t))
            {
                return Ok(turns);
            }
        }
        // Built once and kept, failure included; a cancelled build is not kept.
        let words = match self.words.get() {
            Some(words) => words,
            None => {
                let built = match Words::build(
                    self.generators(),
                    &self.chain,
                    |t| undo_all(puzzle, t),
                    on_progress,
                ) {
                    Ok(words) => Ok(words),
                    Err(SolveError::Unavailable(m) | SolveError::Failed(m)) => Err(m),
                    Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                };
                self.words.get_or_init(|| built)
            }
        };
        let words = words
            .as_ref()
            .map_err(|m| SolveError::Unavailable(m.clone()))?;
        words
            .solve(&perm)
            .filter(|t| solves(t))
            .ok_or_else(|| SolveError::Failed("the word tables do not solve the state".into()))
    }

    /// Every generator of G\*: H's moves (as the home group's own layer turns, or the jamming
    /// puzzle's turns of one layer that keep the shape) and the loops.
    fn generators(&self) -> Vec<Loop> {
        let mut all: Vec<Loop> = match &self.home_group {
            Some(group) => group.layer_loops(),
            None => self.home_turns.clone(),
        };
        all.extend(self.loops.iter().cloned());
        all
    }

    /// A short product of loops that brings the colouring `perm` into H, found breadth-first
    /// over products of up to a few loops: its turns, and the colouring it leaves.
    fn reduce_to_home_group(
        &self,
        puzzle: &CompiledPuzzle,
        perm: &[u16],
        group: &HomeGroup,
    ) -> Result<(Vec<Turn>, Perm), SolveError> {
        if group.chain.contains(perm) {
            return Ok((Vec::new(), perm.to_vec()));
        }
        let mut letters: Vec<(Perm, usize, bool)> = Vec::new();
        for (i, l) in self.loops.iter().enumerate() {
            letters.push((l.perm.clone(), i, false));
            letters.push((invert(&l.perm), i, true));
        }
        let mut queue: VecDeque<(Perm, Vec<(usize, bool)>)> = VecDeque::new();
        queue.push_back((perm.to_vec(), Vec::new()));
        let mut tried = 0;
        while let Some((now, word)) = queue.pop_front() {
            for (p, i, back) in &letters {
                let next = then(&now, p);
                let mut w = word.clone();
                w.push((*i, *back));
                if group.chain.contains(&next) {
                    let mut turns = Vec::new();
                    for (i, back) in w {
                        let l = &self.loops[i].turns;
                        turns.extend(if back { undo_all(puzzle, l) } else { l.clone() });
                    }
                    return Ok((turns, next));
                }
                tried += 1;
                if tried >= MAX_COSET_WORDS {
                    return Err(SolveError::Unavailable(
                        "no short product of loops brings the colours within reach of the \
                         shape-keeping turns"
                            .into(),
                    ));
                }
                queue.push_back((next, w));
            }
        }
        Err(SolveError::Unavailable(
            "no loops beyond the shape-keeping turns".into(),
        ))
    }
}

/// The rotations of the whole puzzle other than none, each as the fewest turns of the whole
/// that make it, found breadth-first over its axes' steps: the 23 of a cuboid. A rotation is
/// told by where it takes a point off every symmetry axis.
fn whole_turns(puzzle: &CompiledPuzzle) -> Vec<Vec<Turn>> {
    let whole = |axis: usize| Turn {
        axis,
        layers: 0..=puzzle.axes[axis].layer_count() - 1,
        amount: 1,
    };
    // A rotation is told by the image of one point off every axis of symmetry.
    let key = |v: Vec3| quantise([v.x, v.y, v.z]);
    let start = Vec3::new(0.3, 0.5, 0.7);
    let mut seen: HashSet<[i64; 3]> = HashSet::from([key(start)]);
    let mut queue: VecDeque<(Vec3, Vec<Turn>)> = VecDeque::from([(start, Vec::new())]);
    let mut out = Vec::new();
    while let Some((image, turns)) = queue.pop_front() {
        for (axis, a) in puzzle.axes.iter().enumerate() {
            let next = Rotation::about(a.direction, TAU / f64::from(a.order)).apply(image);
            if seen.insert(key(next)) {
                let mut path = turns.clone();
                path.push(whole(axis));
                out.push(path.clone());
                queue.push_back((next, path));
            }
        }
    }
    out
}

/// Per placement, the fewest moves that bring a piece lying there to a placement some piece has
/// at home, moving it alone and ignoring every rule: a breadth-first search over placements from
/// the home ones. Turns are rigid, so where a move takes a piece depends only on its placement.
fn reach(puzzle: &CompiledPuzzle, jam: &Jamming, model: &Model) -> Vec<u8> {
    let count = model.placement.iter().max().map_or(0, |&m| m as usize + 1);
    // One (piece, pose) per placement: enough to follow it.
    let mut example = vec![(0usize, 0u8); count];
    for p in 0..puzzle.pieces.len() {
        for q in 0..model.pose_count as u8 {
            example[model.placement_of(p, q) as usize] = (p, q);
        }
    }
    let mut next: Vec<Vec<u32>> = vec![Vec::new(); count];
    let mut poses = vec![0u8; puzzle.pieces.len()];
    let mut out = Vec::new();
    for (id, &(p, q)) in example.iter().enumerate() {
        poses[p] = q;
        for t in 0..model.turns.len() {
            model.apply_into(jam, t, &poses, &mut out);
            // A turn that leaves the piece no pose is never made from here: it is blocked.
            if out[p] == NO_POSE {
                continue;
            }
            let to = model.placement_of(p, out[p]);
            if to as usize != id {
                next[id].push(to);
            }
        }
        poses[p] = 0;
    }
    let mut reach = vec![u8::MAX; count];
    let mut queue = VecDeque::new();
    for p in 0..puzzle.pieces.len() {
        let id = model.placement_of(p, 0) as usize;
        if reach[id] != 0 {
            reach[id] = 0;
            queue.push_back(id);
        }
    }
    // Moves are undone by moves, so following them out from home gives the distance in.
    while let Some(id) = queue.pop_front() {
        for &to in &next[id] {
            if reach[to as usize] == u8::MAX {
                reach[to as usize] = reach[id] + 1;
                queue.push_back(to as usize);
            }
        }
    }
    reach
}

/// The base for the stabiliser chains: every sticker, those of pieces with the most stickers
/// first, so the levels with the fewest choices are fixed first and words stay short.
fn base(puzzle: &CompiledPuzzle) -> Vec<u16> {
    let mut points: Vec<u16> = (0..puzzle.stickers.len() as u16).collect();
    points.sort_by_key(|&s| {
        Reverse(
            puzzle.pieces[puzzle.stickers[s as usize].piece]
                .stickers
                .len(),
        )
    });
    points
}

impl HomeGroup {
    /// H as a compiled puzzle: the jamming puzzle's faces, axes and cuts, each axis turning by
    /// the smallest step whose turns of every single layer keep the home shape. Parts cut their
    /// own way are left whole: the ordinary puzzle has one sticker where the jamming puzzle has
    /// several, and stands for H as long as its moves agree with the jamming puzzle's on every
    /// sticker both have. `None` where an axis has no such step, the puzzle has fused pieces,
    /// which an ordinary puzzle cannot hold, or anything fails to match.
    fn new(puzzle: &CompiledPuzzle, h_moves: &[Loop], chain: StabiliserChain) -> Option<Self> {
        let jam = puzzle.jamming.as_ref()?;
        if !jam.bandages.is_empty() {
            return None;
        }
        let keeps = |axis: usize, amount: u32| {
            (0..puzzle.axes[axis].layer_count()).all(|layer| {
                h_moves.iter().any(|l| {
                    l.turns[0]
                        == Turn {
                            axis,
                            layers: layer..=layer,
                            amount,
                        }
                })
            })
        };
        let step: Vec<u32> = (0..puzzle.axes.len())
            .map(|axis| {
                let order = puzzle.axes[axis].order;
                (1..order).find(|&a| order % a == 0 && keeps(axis, a))
            })
            .collect::<Option<_>>()?;
        let mut faces = Vec::with_capacity(puzzle.faces.len());
        for (f, face) in puzzle.faces.iter().enumerate() {
            let s = puzzle.stickers.iter().find(|s| s.face == f)?;
            faces.push(FaceDefinition {
                name: face.name.clone(),
                plane: Plane::new(face.normal, s.centroid.dot(face.normal)),
                colour: face.colour.clone(),
            });
        }
        let definition = PuzzleDefinition {
            name: format!("{} (shape-keeping turns)", puzzle.name),
            faces,
            axes: puzzle
                .axes
                .iter()
                .zip(&step)
                .map(|(a, &s)| AxisDefinition {
                    name: a.name.clone(),
                    direction: a.direction,
                    order: a.order / s,
                    cuts: a.cuts.clone(),
                })
                .collect(),
            notation: puzzle.notation.clone(),
            scramble_length: puzzle.scramble_length,
            scramble_blocks: ScrambleBlocks::EitherEnd,
            jamming: false,
            regions: Vec::new(),
            bandages: Vec::new(),
            bare_faces: BareFaces::OnSides,
            paints: Vec::new(),
            offsets: Vec::new(),
        };
        let h = compile(&definition).ok()?;
        if h.axes
            .iter()
            .zip(&puzzle.axes)
            .any(|(a, b)| a.cuts != b.cuts)
        {
            return None;
        }
        let at = |c: crate::geometry::Vec3, d: crate::geometry::Vec3| {
            (quantise([c.x, c.y, c.z]), quantise([d.x, d.y, d.z]))
        };
        let mut index: HashMap<([i64; 3], [i64; 3]), u32> = HashMap::new();
        for (i, s) in h.stickers.iter().enumerate() {
            index.insert(at(s.centroid, s.normal), i as u32);
        }
        let sticker: Vec<u32> = puzzle
            .stickers
            .iter()
            .map(|s| {
                index
                    .get(&at(s.centroid, s.normal))
                    .copied()
                    .unwrap_or(NONE)
            })
            .collect();
        // Every sticker of H must be one of the jamming puzzle's.
        let mut back = vec![NONE; h.stickers.len()];
        for (j, &i) in sticker.iter().enumerate().filter(|&(_, &i)| i != NONE) {
            back[i as usize] = j as u32;
        }
        if back.contains(&NONE) {
            return None;
        }
        // Each layer move of H must be the jamming puzzle's turn of that layer, sticker for
        // sticker both have: the oracle that the two puzzles are one.
        let mut layer_perms = Vec::with_capacity(h.moves.len());
        for m in &h.moves {
            let turn = Turn {
                axis: m.axis,
                layers: m.layer..=m.layer,
                amount: step[m.axis],
            };
            let jam_move = h_moves.iter().find(|l| l.turns[0] == turn)?;
            let agrees = sticker.iter().enumerate().all(|(s, &i)| {
                i == NONE
                    || back[m.stickers.images()[i as usize] as usize] == u32::from(jam_move.perm[s])
            });
            if !agrees {
                return None;
            }
            layer_perms.push(jam_move.perm.clone());
        }
        Some(Self {
            puzzle: h,
            sticker,
            layer_perms,
            step,
            solvers: Solvers::new(),
            chain,
        })
    }

    /// H's layer moves (one step each) as loops of the jamming puzzle.
    fn layer_loops(&self) -> Vec<Loop> {
        self.puzzle
            .moves
            .iter()
            .zip(&self.layer_perms)
            .map(|(m, perm)| Loop {
                turns: vec![Turn {
                    axis: m.axis,
                    layers: m.layer..=m.layer,
                    amount: self.step[m.axis],
                }],
                perm: perm.clone(),
            })
            .collect()
    }

    /// The colouring `perm` (on the jamming puzzle's stickers) as a state of H: per orbit, the
    /// piece at each position and how it is turned. One-sticker pieces get no spin, which no
    /// solver looks at where spins do not show. Stickers H does not have are left out: they ride
    /// on one it has.
    fn state(&self, perm: &[u16]) -> State {
        let h = &self.puzzle;
        // Which home sticker is at each home place, in H's numbering.
        let mut at: Vec<u32> = (0..h.stickers.len() as u32).collect();
        for (s, &p) in perm.iter().enumerate() {
            let (place, sticker) = (self.sticker[p as usize], self.sticker[s]);
            if place != NONE && sticker != NONE {
                at[place as usize] = sticker;
            }
        }
        State {
            orbits: h
                .orbits
                .iter()
                .map(|o| {
                    let mut state = OrbitState::solved(o.pieces.len());
                    for (i, &position) in o.pieces.iter().enumerate() {
                        let first = h.pieces[position].stickers[0];
                        let there = at[first] as usize;
                        let piece = &h.pieces[h.stickers[there].piece];
                        state.pieces[i] = piece.index_in_orbit as u16;
                        if o.stickers_per_piece > 1 {
                            let j = piece
                                .stickers
                                .iter()
                                .position(|&s| s == there)
                                .expect("a sticker of its piece");
                            let k = o.stickers_per_piece;
                            state.orientations[i] = ((k - j) % k) as u8;
                        }
                    }
                    state
                })
                .collect(),
        }
    }

    /// Solves the colouring `perm`, which H holds, with the group solvers on H, and gives the
    /// turns as the jamming puzzle's.
    fn solve(
        &self,
        _puzzle: &CompiledPuzzle,
        perm: &[u16],
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let state = self.state(perm);
        let look = Appearance::plain(&self.puzzle);
        let solution =
            self.solvers
                .solve(&self.puzzle, &look, &state, Method::Auto, on_progress)?;
        Ok(solution
            .turns
            .into_iter()
            .map(|t| Turn {
                amount: t.amount * self.step[t.axis],
                ..t
            })
            .collect())
    }
}
