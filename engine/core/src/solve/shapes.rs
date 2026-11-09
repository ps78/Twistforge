//! Jamming puzzles too big for a pose table (the shape-shifting and cube-shaped cuboids): restore
//! the shape, then solve the colours in the group of loops at home.
//!
//! The spike on the shape graph (docs/m4-plan.md) found that which turns a jamming puzzle allows
//! depends only on its *shape*: where its pieces lie, which faces carry stickers, which pieces
//! are fused, never the colours. So a state splits into a shape and a colouring, and solving
//! splits in two:
//!
//! - **Phase 1, the shape** ([`ShapeSolver::restore`]). A search over shapes alone, from the
//!   state's to the solved one. Round home a breadth-first table gives every shape's exact
//!   distance, and a solution walks down it. Farther out, a descent walks in until it meets the
//!   table, led by an estimate: over the pieces, how many moves each would need alone to reach a
//!   placement some piece has at home. Each step takes a single move that lowers the estimate;
//!   where none does, a commutator or conjugate of two moves (stray pieces of a shape-shifted
//!   3×3×5 behave like a big cube's centres, which need them); where neither does, a short
//!   best-first search. The estimate does not see every dead end, so a failed descent is tried
//!   again with random improving moves, up to [`DESCENTS`] times and [`MAX_WALK_NODES`] shapes.
//! - **Phase 2, the colours** ([`ShapeSolver::solve_colours`]). Every turn sequence that leaves
//!   the home shape and comes back (a *loop*) moves the home stickers by a fixed permutation,
//!   whatever the colours, and the loops form a group G\*. The shape-keeping turns (half turns,
//!   and quarter turns of square layers) form a subgroup H that the engine compiles as an
//!   ordinary puzzle with the same axes and cuts ([`HomeGroup`]), so the group solvers apply to
//!   it: the cube's own for a cuboid with equal sides, commutators otherwise. A colouring H
//!   cannot reach is first moved into H by a short product of loops. Where that or the group
//!   solvers fail (some half-turn-only groups have orbits no commutator reaches), word tables
//!   over a stabiliser chain ([`super::words`]) solve in G\* directly, which works for any group.
//!
//! The loops are found two ways. As the spike found them: breadth-first over shapes from home,
//! each edge outside the search tree closing one (Schreier's lemma); where the search reaches
//! every shape, that gives all of G\*, and the tests compare its order with the spike's. And,
//! where it cannot, by random walks out past the table and phase 1 back, which close the long
//! loops the colourings phase 1 brings home need. A loop is kept only when the group so far does
//! not already hold it. The loops found may still generate less than G\*; a state outside them is
//! reported as beyond reach, never solved wrongly. Every solution is replayed with the full rules
//! and checked by look before it is returned ([`super::Solvers::solve_poses`]).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::ops::ControlFlow;
use std::sync::OnceLock;

use crate::appearance::Appearance;
use crate::bigint::BigUint;
use crate::compile::{CompiledPuzzle, compile};
use crate::definition::{AxisDefinition, FaceDefinition, PuzzleDefinition, ScrambleBlocks};
use crate::enumerate::Progress;
use crate::geometry::Plane;
use crate::group::{Perm, StabiliserChain};
use crate::jam::{Jamming, PoseState};
use crate::notation::Turn;
use crate::rng::Rng;
use crate::state::{OrbitState, State};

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
    /// Per sticker of the jamming puzzle, the same sticker in `puzzle`.
    sticker: Vec<u32>,
    /// Per sticker of `puzzle`, the same sticker in the jamming puzzle.
    back: Vec<u32>,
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
    /// The order of H on the stickers, labelled: what the loops add shows against it.
    h_order: BigUint,
    /// The stabiliser-chain solver over G\*, built when first needed.
    words: OnceLock<Result<Words, String>>,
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
        let solved = PoseState::solved(puzzle).poses;
        let reach = reach(puzzle, jam, &model);
        let mut codes = Vec::new();
        let home = model.shape(&solved, &mut codes);

        let mut solver = Self {
            place_of,
            home_at,
            home,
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
            h_order: BigUint::one(),
            words: OnceLock::new(),
            model,
        };
        let found = solver.search_near(puzzle, jam, &solved, on_progress)?;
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
        while !level.is_empty() {
            let mut next: Vec<(u64, Vec<u8>, u32, u32)> = Vec::new();
            let mut seen: HashMap<u64, ()> = HashMap::new();
            for &i in &level {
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
        self.sample_loops(puzzle, jam, &mut generators, &mut chain, on_progress)?;
        self.chain = chain;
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
            let mut now = PoseState::solved(puzzle).poses;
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
            let Ok((back, home)) =
                self.restore_with(
                    puzzle,
                    &walked,
                    1,
                    false,
                    &mut |_| ControlFlow::Continue(()),
                )
            else {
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

    /// H as a compiled puzzle, where one can be made.
    pub fn home_group(&self) -> Option<&HomeGroup> {
        self.home_group.as_ref()
    }

    /// Phase 1: turns that bring `state` to the home shape, and the state they reach.
    pub fn restore(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(Vec<Turn>, PoseState), SolveError> {
        self.restore_with(puzzle, state, DESCENTS, true, on_progress)
    }

    /// [`Self::restore`] with at most `descents` descents from outside the table, and best-first
    /// searches out of dead ends only with `escape`.
    fn restore_with(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        descents: usize,
        escape: bool,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<(Vec<Turn>, PoseState), SolveError> {
        let jam = jamming(puzzle)?;
        let n = puzzle.pieces.len();
        let mut codes = Vec::new();
        let mut turns = Vec::new();
        let mut now = state.poses.clone();
        if !self.near.contains_key(&self.model.shape(&now, &mut codes)) {
            let (path, reached) = self.walk_in(puzzle, jam, &now, descents, escape, on_progress)?;
            turns.extend(path);
            now = reached;
        }
        // Down the table, a move one closer at a time.
        let mut child = Vec::with_capacity(n);
        let mut left = self.near[&self.model.shape(&now, &mut codes)];
        while left > 0 {
            let legal = self.model.legal(puzzle, &now);
            let step = legal
                .iter()
                .enumerate()
                .filter(|&(_, &ok)| ok)
                .find_map(|(t, _)| {
                    self.model.apply_into(jam, t, &now, &mut child);
                    let key = self.model.shape(&child, &mut codes);
                    (self.near.get(&key) == Some(&(left - 1))).then_some(t)
                })
                .ok_or_else(|| {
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
        let perm = self
            .perm_of(puzzle, &state.poses)
            .ok_or_else(|| SolveError::Failed("the state is not of the home shape".into()))?;
        if !self.chain.contains(&perm) {
            return Err(SolveError::Unavailable(
                "the colours are beyond the loops found at home: this puzzle needs a longer \
                 search for them"
                    .into(),
            ));
        }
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
                Ok(turns) => return Ok(turns),
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                Err(_) => {}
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
            .ok_or_else(|| SolveError::Failed("the word tables do not reach the state".into()))
    }

    /// Every generator of G\*: H's moves (as the home group's own layer turns, or the jamming
    /// moves that keep the shape) and the loops.
    fn generators(&self) -> Vec<Loop> {
        let mut all: Vec<Loop> = self
            .home_group
            .as_ref()
            .map(|g| g.layer_loops())
            .unwrap_or_default();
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
    /// the smallest step whose turns of every single layer keep the home shape. `None` where an
    /// axis has no such step, the puzzle has regions or fused pieces that an ordinary puzzle
    /// cannot hold, or anything fails to match.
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
        };
        let h = compile(&definition).ok()?;
        if h.stickers.len() != puzzle.stickers.len()
            || h.axes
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
            .map(|s| index.get(&at(s.centroid, s.normal)).copied())
            .collect::<Option<_>>()?;
        let mut back = vec![0u32; sticker.len()];
        for (j, &i) in sticker.iter().enumerate() {
            back[i as usize] = j as u32;
        }
        let group = Self {
            puzzle: h,
            sticker,
            back,
            step,
            solvers: Solvers::new(),
            chain,
        };
        // Each layer move of H must be the jamming puzzle's turn of that layer, sticker for
        // sticker: the oracle that the two puzzles are one.
        for l in group.layer_loops() {
            let jam_move = h_moves.iter().find(|m| m.turns == l.turns)?;
            if jam_move.perm != l.perm {
                return None;
            }
        }
        Some(group)
    }

    /// H's layer moves (one step each) as loops of the jamming puzzle.
    fn layer_loops(&self) -> Vec<Loop> {
        self.puzzle
            .moves
            .iter()
            .map(|m| Loop {
                turns: vec![Turn {
                    axis: m.axis,
                    layers: m.layer..=m.layer,
                    amount: self.step[m.axis],
                }],
                perm: (0..self.sticker.len())
                    .map(|s| {
                        let image = m.stickers.images()[self.sticker[s] as usize];
                        self.back[image as usize] as u16
                    })
                    .collect(),
            })
            .collect()
    }

    /// The colouring `perm` (on the jamming puzzle's stickers) as a state of H: per orbit, the
    /// piece at each position and how it is turned. One-sticker pieces get no spin, which no
    /// solver looks at where spins do not show.
    fn state(&self, perm: &[u16]) -> State {
        let h = &self.puzzle;
        // Which home sticker is at each home place, in H's numbering.
        let mut at = vec![0u32; perm.len()];
        for (s, &p) in perm.iter().enumerate() {
            at[self.sticker[p as usize] as usize] = self.sticker[s];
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
