//! Kociemba's two-phase algorithm for the 3×3×3, and for the corners and middle edges of every
//! odd cube (design.md, "Efficient solver").
//!
//! Phase 1 searches with all eighteen face turns until the puzzle is in the subgroup
//! `G1 = ⟨U, D, R2, L2, F2, B2⟩`: every corner and edge oriented and the four middle-layer edges in
//! the middle layer. Phase 2 solves within `G1` using only its ten moves. Each phase is an
//! iterative-deepening search, pruned by the larger of two exact distance tables:
//!
//! - phase 1: corner orientation × slice positions (2 187 · 495), and edge orientation × slice
//!   positions (2 048 · 495);
//! - phase 2: corner permutation × slice permutation (40 320 · 24), and the other eight edges'
//!   permutation × slice permutation (40 320 · 24).
//!
//! After the first solution the search goes on with longer phase-1 solutions, keeping whatever
//! gives a shorter total, until the total is short enough or a node budget is spent.
//!
//! Nothing in here is a hand-written cube model. The coordinates are read from the engine's own
//! orbits, and every move table is made by applying the compiled turns to them. The engine's
//! orientation convention (a piece's reference sticker is the one on its lowest-numbered face, and
//! the cube lists `U D F B R L`) is the usual one, so `R` twists corners and `F` flips edges, and
//! `G1` is exactly what the tables check. What is specific to cubes is the choice of the U–D axis
//! and of the two orbits, made by the caller.

use std::ops::ControlFlow;

use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::rng::Rng;
use crate::state::{OrbitState, State};

use super::coord::{
    parity, rank_combination, rank_permutation, unrank_combination, unrank_permutation,
};
use super::moves::{TurnMove, block};

const TWISTS: usize = 2187; // 3⁷
const FLIPS: usize = 2048; // 2¹¹
const SLICES: usize = 495; // C(12, 4)
const CORNER_PERMS: usize = 40_320; // 8!
const EDGE_PERMS: usize = 40_320; // 8!
const SLICE_PERMS: usize = 24; // 4!
const MOVES: usize = 18;
const PHASE2_MOVES: usize = 10;
const NONE: u8 = u8::MAX;

/// The longest phase-2 search: every `G1` position is solvable in 18 of its moves.
const MAX_PHASE2: u32 = 18;
/// The longest phase-1 search: every position reaches `G1` in 12 face turns.
const MAX_PHASE1: u32 = 12;
/// Nodes searched before a short-enough solution may end the search, so that an easy state
/// (a few moves from solved) gets its short solution rather than the first one found.
const MIN_NODES: u64 = 200_000;

/// Which part of the puzzle is "the 3×3×3".
#[derive(Clone, Copy, Debug)]
pub struct CubeParts {
    /// The orbit of the eight corners.
    pub corners: usize,
    /// The orbit of the twelve middle edges.
    pub edges: usize,
    /// The U–D axis: phase 2 turns it freely and the others only by half turns.
    pub ud_axis: usize,
}

/// The two-phase solver's tables, built once per puzzle.
#[derive(Clone, Debug)]
pub struct TwoPhase {
    parts: CubeParts,
    moves: Vec<Turn>,
    effects: Vec<TurnMove>,
    face: [u8; MOVES],
    axis: [u8; MOVES],
    /// The phase-2 moves, as indices into `moves`.
    phase2: [u8; PHASE2_MOVES],
    /// Index into `phase2` of each move, or [`NONE`].
    phase2_index: [u8; MOVES],
    slice_positions: [u8; 4],
    ud_positions: [u8; 8],
    /// Edge position → its index among the slice or the U/D positions.
    edge_index: [u8; 12],
    slice_goal: u16,
    twist_move: Vec<u16>,
    flip_move: Vec<u16>,
    slice_move: Vec<u16>,
    corner_move: Vec<u16>,
    edge_move: Vec<u16>,
    slice_perm_move: Vec<u8>,
    twist_prune: Vec<u8>,
    flip_prune: Vec<u8>,
    corner_prune: Vec<u8>,
    edge_prune: Vec<u8>,
}

/// The phase-1 coordinates of a state.
#[derive(Clone, Copy, Debug)]
struct Phase1 {
    twist: u16,
    flip: u16,
    slice: u16,
}

/// Why a search ended without its best answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cancelled;

impl TwoPhase {
    /// Builds every table. The face turns are the outer layers of each axis, so on a 5×5×5 this
    /// solves the corners and middle edges with face turns, as on a 3×3×3.
    pub fn new(puzzle: &CompiledPuzzle, parts: CubeParts) -> Result<Self, String> {
        let corner_orbit = &puzzle.orbits[parts.corners];
        let edge_orbit = &puzzle.orbits[parts.edges];
        if corner_orbit.pieces.len() != 8 || corner_orbit.orientations != 3 {
            return Err("the corner orbit must have eight pieces of three orientations".into());
        }
        if edge_orbit.pieces.len() != 12 || edge_orbit.orientations != 2 {
            return Err("the edge orbit must have twelve pieces of two orientations".into());
        }
        if puzzle.axes.len() != 3 || puzzle.axes.iter().any(|a| a.order != 4) {
            return Err("two-phase needs three axes of order four".into());
        }
        let mut moves = Vec::with_capacity(MOVES);
        let mut face = [0u8; MOVES];
        let mut axis_of = [0u8; MOVES];
        for (axis, info) in puzzle.axes.iter().enumerate() {
            let n = info.layer_count();
            for side in 0..2 {
                let layer = if side == 0 { 0 } else { n - 1 };
                for amount in 1..4 {
                    face[moves.len()] = (axis * 2 + side) as u8;
                    axis_of[moves.len()] = axis as u8;
                    moves.push(block(axis, layer..=layer, amount));
                }
            }
        }
        let effects: Vec<TurnMove> = moves
            .iter()
            .map(|t| TurnMove::new(puzzle, t.clone()))
            .collect();
        let mut phase2 = [0u8; PHASE2_MOVES];
        let mut phase2_index = [NONE; MOVES];
        let mut count = 0;
        for (m, t) in moves.iter().enumerate() {
            if t.axis == parts.ud_axis || t.amount == 2 {
                phase2[count] = m as u8;
                phase2_index[m] = count as u8;
                count += 1;
            }
        }
        debug_assert_eq!(count, PHASE2_MOVES);

        // The middle layer of the U–D axis holds the slice edges.
        let middle = (puzzle.axes[parts.ud_axis].layer_count() - 1) / 2;
        let mut slice_positions = [0u8; 4];
        let mut ud_positions = [0u8; 8];
        let mut edge_index = [0u8; 12];
        let (mut s, mut u) = (0, 0);
        for (position, &piece) in edge_orbit.pieces.iter().enumerate() {
            if puzzle.pieces[piece].layers[parts.ud_axis] == middle {
                if s == 4 {
                    return Err("more than four edges in the middle layer".into());
                }
                slice_positions[s] = position as u8;
                edge_index[position] = s as u8;
                s += 1;
            } else {
                if u == 8 {
                    return Err("fewer than four edges in the middle layer".into());
                }
                ud_positions[u] = position as u8;
                edge_index[position] = u as u8;
                u += 1;
            }
        }
        let slice_mask: u32 = slice_positions.iter().map(|&p| 1u32 << p).sum();
        let slice_goal = rank_combination(slice_mask, 12) as u16;

        let mut tp = Self {
            parts,
            moves,
            effects,
            face,
            axis: axis_of,
            phase2,
            phase2_index,
            slice_positions,
            ud_positions,
            edge_index,
            slice_goal,
            twist_move: Vec::new(),
            flip_move: Vec::new(),
            slice_move: Vec::new(),
            corner_move: Vec::new(),
            edge_move: Vec::new(),
            slice_perm_move: Vec::new(),
            twist_prune: Vec::new(),
            flip_prune: Vec::new(),
            corner_prune: Vec::new(),
            edge_prune: Vec::new(),
        };
        tp.build_move_tables();
        tp.check_phase2_moves()?;
        tp.build_pruning_tables();
        Ok(tp)
    }

    /// Where move `m` sends each corner position, and the twist it adds there.
    fn corner_targets(&self, m: usize) -> (&[u32], &[u8]) {
        let t = &self.effects[m].orbits[self.parts.corners];
        (&t.targets, &t.twists)
    }

    /// Where move `m` sends each edge position, and the flip it adds there.
    fn edge_targets(&self, m: usize) -> (&[u32], &[u8]) {
        let t = &self.effects[m].orbits[self.parts.edges];
        (&t.targets, &t.twists)
    }

    /// Fills every coordinate's move table by applying the compiled turns to decoded coordinates:
    /// twist, flip and slice positions for phase 1; corner, edge and slice permutations for phase
    /// 2.
    fn build_move_tables(&mut self) {
        // Orientations: the twist of the piece at each position, the last digit implied.
        let orientation_table =
            |size: usize, n: usize, k: u8, effect: &dyn Fn(usize) -> (Vec<u32>, Vec<u8>)| {
                let mut table = vec![0u16; size * MOVES];
                let effects: Vec<(Vec<u32>, Vec<u8>)> = (0..MOVES).map(effect).collect();
                let mut ori = vec![0u8; n];
                let mut turned = vec![0u8; n];
                for coord in 0..size {
                    decode_orientation(coord as u32, k, &mut ori);
                    for (m, (targets, twists)) in effects.iter().enumerate() {
                        for i in 0..n {
                            turned[targets[i] as usize] = (ori[i] + twists[i]) % k;
                        }
                        table[coord * MOVES + m] = encode_orientation(&turned, k) as u16;
                    }
                }
                table
            };
        let corner = |m: usize| {
            let (t, w) = self.corner_targets(m);
            (t.to_vec(), w.to_vec())
        };
        let edge = |m: usize| {
            let (t, w) = self.edge_targets(m);
            (t.to_vec(), w.to_vec())
        };
        let twist_move = orientation_table(TWISTS, 8, 3, &corner);
        let flip_move = orientation_table(FLIPS, 12, 2, &edge);

        let mut slice_move = vec![0u16; SLICES * MOVES];
        for coord in 0..SLICES {
            let mask = unrank_combination(coord as u32, 12, 4);
            for m in 0..MOVES {
                let (targets, _) = self.edge_targets(m);
                let mut moved = 0u32;
                for (i, &t) in targets.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        moved |= 1 << t;
                    }
                }
                slice_move[coord * MOVES + m] = rank_combination(moved, 12) as u16;
            }
        }

        let mut corner_move = vec![0u16; CORNER_PERMS * MOVES];
        let mut arrangement = [0u8; 8];
        let mut moved = [0u8; 8];
        for coord in 0..CORNER_PERMS {
            unrank_permutation(coord as u32, &mut arrangement);
            for m in 0..MOVES {
                let (targets, _) = self.corner_targets(m);
                for i in 0..8 {
                    moved[targets[i] as usize] = arrangement[i];
                }
                corner_move[coord * MOVES + m] = rank_permutation(&moved) as u16;
            }
        }

        // Phase 2 only: the U/D edges stay among the U/D positions, the slice edges in the slice.
        let mut edge_move = vec![0u16; EDGE_PERMS * PHASE2_MOVES];
        for coord in 0..EDGE_PERMS {
            unrank_permutation(coord as u32, &mut arrangement);
            for (j, &m) in self.phase2.iter().enumerate() {
                let (targets, _) = self.edge_targets(m as usize);
                for i in 0..8 {
                    let to = targets[self.ud_positions[i] as usize] as usize;
                    moved[self.edge_index[to] as usize] = arrangement[i];
                }
                edge_move[coord * PHASE2_MOVES + j] = rank_permutation(&moved) as u16;
            }
        }
        let mut slice_perm_move = vec![0u8; SLICE_PERMS * PHASE2_MOVES];
        let mut four = [0u8; 4];
        let mut four_moved = [0u8; 4];
        for coord in 0..SLICE_PERMS {
            unrank_permutation(coord as u32, &mut four);
            for (j, &m) in self.phase2.iter().enumerate() {
                let (targets, _) = self.edge_targets(m as usize);
                for i in 0..4 {
                    let to = targets[self.slice_positions[i] as usize] as usize;
                    four_moved[self.edge_index[to] as usize] = four[i];
                }
                slice_perm_move[coord * PHASE2_MOVES + j] = rank_permutation(&four_moved) as u8;
            }
        }
        self.twist_move = twist_move;
        self.flip_move = flip_move;
        self.slice_move = slice_move;
        self.corner_move = corner_move;
        self.edge_move = edge_move;
        self.slice_perm_move = slice_perm_move;
    }

    /// The phase-2 moves must keep a `G1` state in `G1`; if they do not, the orbits or the axis
    /// were chosen wrongly.
    fn check_phase2_moves(&self) -> Result<(), String> {
        for &m in &self.phase2 {
            let m = m as usize;
            let ok = self.twist_move[m] == 0
                && self.flip_move[m] == 0
                && self.slice_move[self.slice_goal as usize * MOVES + m] == self.slice_goal;
            if !ok {
                return Err(format!(
                    "phase-2 move {m} leaves G1: the corner or edge orbit or the U–D axis is wrong"
                ));
            }
        }
        Ok(())
    }

    /// Fills the four exact distance tables from the move tables, breadth first from the goal of
    /// each phase: twist and flip against slice positions, and both permutations against the slice.
    fn build_pruning_tables(&mut self) {
        let moves: Vec<usize> = (0..MOVES).collect();
        self.twist_prune = distances(
            TWISTS,
            SLICES,
            0,
            self.slice_goal as usize,
            &moves,
            |a, m| self.twist_move[a * MOVES + m] as usize,
            |b, m| self.slice_move[b * MOVES + m] as usize,
        );
        self.flip_prune = distances(
            FLIPS,
            SLICES,
            0,
            self.slice_goal as usize,
            &moves,
            |a, m| self.flip_move[a * MOVES + m] as usize,
            |b, m| self.slice_move[b * MOVES + m] as usize,
        );
        let moves2: Vec<usize> = (0..PHASE2_MOVES).collect();
        self.corner_prune = distances(
            CORNER_PERMS,
            SLICE_PERMS,
            0,
            0,
            &moves2,
            |a, j| self.corner_move[a * MOVES + self.phase2[j] as usize] as usize,
            |b, j| self.slice_perm_move[b * PHASE2_MOVES + j] as usize,
        );
        self.edge_prune = distances(
            EDGE_PERMS,
            SLICE_PERMS,
            0,
            0,
            &moves2,
            |a, j| self.edge_move[a * PHASE2_MOVES + j] as usize,
            |b, j| self.slice_perm_move[b * PHASE2_MOVES + j] as usize,
        );
    }

    /// Reads the phase-1 coordinates off a state: corner twist, edge flip, and which four positions
    /// hold the middle-layer edges.
    fn phase1_coordinates(&self, corners: &OrbitState, edges: &OrbitState) -> Phase1 {
        let mut mask = 0u32;
        for (position, &piece) in edges.pieces.iter().enumerate() {
            if self.slice_positions.contains(&(piece as u8)) {
                mask |= 1 << position;
            }
        }
        Phase1 {
            twist: encode_orientation(&corners.orientations, 3) as u16,
            flip: encode_orientation(&edges.orientations, 2) as u16,
            slice: rank_combination(mask, 12) as u16,
        }
    }

    /// Phase-2 coordinates: corner permutation, U/D edge permutation, slice permutation.
    fn phase2_coordinates(&self, corners: &OrbitState, edges: &OrbitState) -> (u16, u16, u8) {
        let corner: Vec<u8> = corners.pieces.iter().map(|&p| p as u8).collect();
        let ud: Vec<u8> = self
            .ud_positions
            .iter()
            .map(|&p| self.edge_index[edges.pieces[p as usize] as usize])
            .collect();
        let slice: Vec<u8> = self
            .slice_positions
            .iter()
            .map(|&p| self.edge_index[edges.pieces[p as usize] as usize])
            .collect();
        (
            rank_permutation(&corner) as u16,
            rank_permutation(&ud) as u16,
            rank_permutation(&slice) as u8,
        )
    }

    /// Whether `m` may follow `last` in a search: never the same face twice, and of two opposite
    /// faces only one order, since both orders reach the same state.
    fn allowed(&self, last: u8, m: usize) -> bool {
        if last == NONE {
            return true;
        }
        let l = last as usize;
        // Never the same face twice; of two opposite faces, only one order.
        self.face[m] != self.face[l]
            && !(self.axis[m] == self.axis[l] && self.face[m] < self.face[l])
    }

    /// Solves the corners and edges of `state` (the other orbits are left to the caller, and the
    /// centres must be at home). Stops at a solution of at most `target` moves once a minimum of
    /// nodes is searched, or once `budget` nodes are spent and some solution is known, or when no
    /// shorter solution can exist.
    pub fn solve(
        &self,
        state: &State,
        target: u32,
        budget: u64,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, Cancelled> {
        let corners = &state.orbits[self.parts.corners];
        let edges = &state.orbits[self.parts.edges];
        let start = self.phase1_coordinates(corners, edges);
        let mut search = Search {
            tp: self,
            corners: corners.clone(),
            edges: edges.clone(),
            path1: Vec::new(),
            path2: Vec::new(),
            best: None,
            best_len: MAX_PHASE1 + MAX_PHASE2 + 1,
            target,
            budget,
            nodes: 0,
            depth: 0,
            stop: false,
            cancelled: false,
            on_progress,
        };
        let h = self.phase1_bound(start);
        for depth in h..=MAX_PHASE1 {
            if depth >= search.best_len {
                break;
            }
            search.depth = depth;
            search.phase1(start, depth, NONE);
            if search.cancelled {
                return Err(Cancelled);
            }
            if search.stop {
                break;
            }
        }
        let best = search
            .best
            .expect("every cube state has a two-phase solution");
        Ok(best
            .iter()
            .map(|&m| self.moves[m as usize].clone())
            .collect())
    }

    /// A lower bound on the moves left to reach `G1`: the larger of the two phase-1 tables.
    fn phase1_bound(&self, c: Phase1) -> u32 {
        let s = c.slice as usize;
        u32::from(
            self.twist_prune[c.twist as usize * SLICES + s]
                .max(self.flip_prune[c.flip as usize * SLICES + s]),
        )
    }

    /// A lower bound on the moves left to solve within `G1`: the larger of the two phase-2 tables.
    fn phase2_bound(&self, corner: u16, edge: u16, slice: u8) -> u32 {
        let s = slice as usize;
        u32::from(
            self.corner_prune[corner as usize * SLICE_PERMS + s]
                .max(self.edge_prune[edge as usize * SLICE_PERMS + s]),
        )
    }

    /// A uniformly random state of the 3×3×3 part with the centres at home: any arrangement of
    /// corners and of edges with the same parity, any orientations that sum to zero.
    pub fn random_state(&self, puzzle: &CompiledPuzzle, rng: &mut Rng) -> State {
        let mut state = State::solved(puzzle);
        let shuffle = |rng: &mut Rng, n: usize| -> Vec<u8> {
            let mut p: Vec<u8> = (0..n as u8).collect();
            for i in (1..n).rev() {
                p.swap(i, rng.below(i + 1));
            }
            p
        };
        let corners = shuffle(rng, 8);
        let mut edges = shuffle(rng, 12);
        if parity(&corners) != parity(&edges) {
            edges.swap(0, 1);
        }
        let mut twist = vec![0u8; 8];
        decode_orientation(rng.below(TWISTS) as u32, 3, &mut twist);
        let mut flip = vec![0u8; 12];
        decode_orientation(rng.below(FLIPS) as u32, 2, &mut flip);
        let c = &mut state.orbits[self.parts.corners];
        c.pieces = corners.iter().map(|&p| u16::from(p)).collect();
        c.orientations = twist;
        let e = &mut state.orbits[self.parts.edges];
        e.pieces = edges.iter().map(|&p| u16::from(p)).collect();
        e.orientations = flip;
        state
    }
}

/// Orientation digits of every position but the last, base `k`; the last makes the sum zero.
fn encode_orientation(ori: &[u8], k: u8) -> u32 {
    ori[..ori.len() - 1]
        .iter()
        .rev()
        .fold(0, |acc, &d| acc * u32::from(k) + u32::from(d))
}

/// The orientations a coordinate stands for: base-`k` digits for all but the last piece, whose
/// orientation makes the sum zero.
fn decode_orientation(mut coord: u32, k: u8, out: &mut [u8]) {
    let k32 = u32::from(k);
    let n = out.len();
    let mut sum = 0u32;
    for d in out.iter_mut().take(n - 1) {
        *d = (coord % k32) as u8;
        sum += u32::from(*d);
        coord /= k32;
    }
    out[n - 1] = ((k32 - sum % k32) % k32) as u8;
}

/// Exact distances over a product of two coordinates, breadth first from `(a0, b0)`.
fn distances(
    size_a: usize,
    size_b: usize,
    a0: usize,
    b0: usize,
    moves: &[usize],
    step_a: impl Fn(usize, usize) -> usize,
    step_b: impl Fn(usize, usize) -> usize,
) -> Vec<u8> {
    let mut table = vec![u8::MAX; size_a * size_b];
    table[a0 * size_b + b0] = 0;
    let mut depth = 0u8;
    loop {
        let mut found = false;
        for index in 0..table.len() {
            if table[index] != depth {
                continue;
            }
            let (a, b) = (index / size_b, index % size_b);
            for &m in moves {
                let next = step_a(a, m) * size_b + step_b(b, m);
                if table[next] == u8::MAX {
                    table[next] = depth + 1;
                    found = true;
                }
            }
        }
        if !found {
            return table;
        }
        depth += 1;
    }
}

/// One two-phase search in progress: the state it started from, the paths of both phases, the
/// best solution so far, and the limits that end it.
struct Search<'a> {
    tp: &'a TwoPhase,
    corners: OrbitState,
    edges: OrbitState,
    path1: Vec<u8>,
    path2: Vec<u8>,
    best: Option<Vec<u8>>,
    best_len: u32,
    target: u32,
    budget: u64,
    nodes: u64,
    depth: u32,
    stop: bool,
    cancelled: bool,
    on_progress: &'a mut dyn FnMut(Progress) -> ControlFlow<()>,
}

impl Search<'_> {
    /// Counts a node, and every 65 536 nodes reports progress and checks whether to stop: on
    /// cancellation, or once a solution is known and the budget is spent or it is short enough.
    fn count(&mut self) {
        self.nodes += 1;
        if self.nodes % 65_536 == 0 {
            let report = Progress {
                depth: self.depth,
                nodes: self.nodes,
            };
            if (self.on_progress)(report).is_break() {
                self.cancelled = true;
                self.stop = true;
            }
            let good_enough = self.best_len <= self.target && self.nodes >= MIN_NODES;
            if self.best.is_some() && (self.nodes >= self.budget || good_enough) {
                self.stop = true;
            }
        }
    }

    /// Depth-first phase-1 search of exactly `depth` more moves; each path that reaches `G1` hands
    /// over to phase 2.
    fn phase1(&mut self, c: Phase1, depth: u32, last: u8) {
        let tp = self.tp;
        if depth == 0 {
            if c.twist == 0 && c.flip == 0 && c.slice == tp.slice_goal {
                // A phase-1 solution ending in a phase-2 move is a shorter one with that move
                // given to phase 2, which has been tried already.
                if last != NONE && tp.phase2_index[last as usize] != NONE {
                    return;
                }
                self.phase2_from_here();
            }
            return;
        }
        for m in 0..MOVES {
            if self.stop {
                return;
            }
            if !tp.allowed(last, m) {
                continue;
            }
            let next = Phase1 {
                twist: tp.twist_move[c.twist as usize * MOVES + m],
                flip: tp.flip_move[c.flip as usize * MOVES + m],
                slice: tp.slice_move[c.slice as usize * MOVES + m],
            };
            if tp.phase1_bound(next) > depth - 1 {
                continue;
            }
            self.count();
            self.path1.push(m as u8);
            self.phase1(next, depth - 1, m as u8);
            self.path1.pop();
        }
    }

    /// Applies the phase-1 path, then deepens phase 2 within what would still beat the best total,
    /// merging the two phases' moves where they meet on one face. Keeps any shorter solution.
    fn phase2_from_here(&mut self) {
        let tp = self.tp;
        let len1 = self.path1.len() as u32;
        if len1 >= self.best_len {
            return;
        }
        // Phase 2 may start on the face phase 1 ended with (`R` then `R2` is `R'`): the two
        // merge into one move, so it may run one move longer.
        let room = (self.best_len - len1).min(MAX_PHASE2);
        let mut corners = self.corners.clone();
        let mut edges = self.edges.clone();
        for &m in &self.path1 {
            let effect = &tp.effects[m as usize];
            corners.apply(&effect.orbits[tp.parts.corners], 3);
            edges.apply(&effect.orbits[tp.parts.edges], 2);
        }
        let (corner, edge, slice) = tp.phase2_coordinates(&corners, &edges);
        let h = tp.phase2_bound(corner, edge, slice);
        let last = self.path1.last().copied().unwrap_or(NONE);
        for depth in h..=room {
            if self.phase2(corner, edge, slice, depth, NONE) {
                let mut best = self.path1.clone();
                // Phase 2 has nothing to add where phase 1 already ends solved.
                let merges = last != NONE
                    && self
                        .path2
                        .first()
                        .is_some_and(|&first| tp.face[first as usize] == tp.face[last as usize]);
                if merges {
                    // A quarter turn and a half turn of one face: never nothing.
                    let first = self.path2.remove(0) as usize;
                    let amount = (tp.moves[last as usize].amount + tp.moves[first].amount) % 4;
                    *best.last_mut().unwrap() = (tp.face[first] as u32 * 3 + amount - 1) as u8;
                }
                best.extend_from_slice(&self.path2);
                self.path2.clear();
                if (best.len() as u32) < self.best_len {
                    self.best_len = best.len() as u32;
                    self.best = Some(best);
                    if self.best_len <= self.target && self.nodes >= MIN_NODES {
                        self.stop = true;
                    }
                }
                return;
            }
            if self.stop {
                return;
            }
        }
    }

    /// Depth-first phase-2 search of exactly `depth` more moves with `G1`'s ten moves; true, with
    /// the path in `path2`, when it solves.
    fn phase2(&mut self, corner: u16, edge: u16, slice: u8, depth: u32, last: u8) -> bool {
        if depth == 0 {
            return corner == 0 && edge == 0 && slice == 0;
        }
        let tp = self.tp;
        for j in 0..PHASE2_MOVES {
            if self.stop {
                return false;
            }
            let m = tp.phase2[j] as usize;
            if !tp.allowed(last, m) {
                continue;
            }
            let c = tp.corner_move[corner as usize * MOVES + m];
            let e = tp.edge_move[edge as usize * PHASE2_MOVES + j];
            let s = tp.slice_perm_move[slice as usize * PHASE2_MOVES + j];
            if tp.phase2_bound(c, e, s) > depth - 1 {
                continue;
            }
            self.count();
            self.path2.push(m as u8);
            if self.phase2(c, e, s, depth - 1, m as u8) {
                return true;
            }
            self.path2.pop();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::Appearance;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::notation::parse;
    use crate::solve::coord::binomial;
    use crate::solve::moves::apply_turns;
    use crate::state::SolvedLooks;

    /// The corners, middle edges and U–D axis of a compiled 3×3×3, found by orbit size.
    pub(crate) fn parts(p: &CompiledPuzzle) -> CubeParts {
        let find = |size: usize, k: u32| {
            p.orbits
                .iter()
                .position(|o| o.pieces.len() == size && o.orientations == k)
                .unwrap()
        };
        CubeParts {
            corners: find(8, 3),
            edges: find(12, 2),
            ud_axis: 1,
        }
    }

    /// A progress callback that never cancels.
    fn keep_going(_: Progress) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    #[test]
    fn solves_random_states_in_few_moves() {
        let p = compile(&cube(3).unwrap()).unwrap();
        let tp = TwoPhase::new(&p, parts(&p)).unwrap();
        assert_eq!(binomial(12, 4) as usize, SLICES);
        let look = Appearance::plain(&p);
        let solved = SolvedLooks::new(&p, &look);
        let mut rng = Rng::new(11);
        let mut total = 0;
        for _ in 0..20 {
            let state = tp.random_state(&p, &mut rng);
            let solution = tp.solve(&state, 21, 2_000_000, &mut keep_going).unwrap();
            let mut s = state.clone();
            apply_turns(&p, &mut s, &solution);
            assert!(solved.is_solved(&s, &p, &look));
            assert!(solution.len() <= 24, "{} moves", solution.len());
            total += solution.len();
        }
        assert!(total <= 20 * 22, "average {} moves", total as f64 / 20.0);
    }

    #[test]
    fn solves_the_superflip() {
        let p = compile(&cube(3).unwrap()).unwrap();
        let tp = TwoPhase::new(&p, parts(&p)).unwrap();
        let superflip = parse(&p, "U R2 F B R B2 R U2 L B2 R U' D' R2 F R' L B2 U2 F2").unwrap();
        let mut state = State::solved(&p);
        crate::notation::apply(&p, &mut state, &superflip);
        assert!(
            state.orbits[parts(&p).edges]
                .orientations
                .iter()
                .all(|&o| o == 1)
        );
        let solution = tp.solve(&state, 20, 5_000_000, &mut keep_going).unwrap();
        apply_turns(&p, &mut state, &solution);
        // Corners and edges home; the centres may be spun, which does not show.
        let solved = State::solved(&p);
        assert_eq!(state.orbits[..2], solved.orbits[..2]);
        assert!(solution.len() <= 24);
    }
}
