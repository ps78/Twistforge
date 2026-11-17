//! Optimal solutions for the 3×3×3 in the half-turn metric (docs/m5-plan.md).
//!
//! IDA\* over the eighteen face turns, its estimate the largest of four exact lower bounds:
//!
//! - **Phase 1 along each axis.** Kociemba's phase-1 coordinate (corner twist × edge flip × the
//!   positions of the four middle-layer edges) says how far a state is from
//!   `G1 = ⟨U, D, R2, L2, F2, B2⟩`. A solution must pass through `G1` on its way to solved, so that
//!   distance bounds it from below, and so does the distance to the same subgroup along the R–L and
//!   F–B axes. The state seen along another axis is the state conjugated by a whole-cube rotation
//!   that takes that axis to U–D, and a face turn conjugated by it is another face turn; so one set
//!   of move tables serves the three *frames*, each with its own relabelling of the moves.
//! - **The corners**: permutation × twist, an exact table over all 88 179 840.
//!
//! **The dual lookup.** A state and its inverse are equally far from solved, so the same four
//! bounds read off the inverse bound the state too. The inverse is carried through the search as
//! arrays (a move on the state is a move on the inverse from the other side, which no move table
//! follows) and looked up only for children the state's own bounds keep. It halves the nodes
//! searched but saves only a fifth of the time: the search's cost is its table lookups, and each
//! child the inverse cuts off has already paid for the state's (docs/m5-plan.md).
//!
//! **Two strengths** ([`Strength`]). The standard table's slice coordinate is which four positions
//! hold the middle-layer edges (495 values, 70 MB). The strong one also says in which order (11 880
//! values, 1.7 GB): the distance to `G1` with the slice edges home, which is longer, so the search
//! cuts off more. Everything else is the same.
//!
//! **Symmetry.** The phase-1 table is folded by the sixteen symmetries that keep the U–D axis where
//! it is: the eight rotations, each with or without the reflection in a plane through that axis.
//! They map `G1` onto itself and face turns onto face turns (a reflection turns each the other way),
//! so they keep every distance: the flip × slice coordinate is replaced by its class (Kociemba's
//! 64 430 for the standard strength) and the symmetry that reaches the class's representative, and
//! the twist is conjugated by that symmetry. A class whose representative some symmetry fixes has
//! its entry under each such symmetry's twist filled alike. A reflection is no turn of the puzzle,
//! so it is found rather than read off turns (`Optimal::mirror`): positions from the compiled
//! pieces' layers, and the twist and flip it adds as the one way that takes every face turn to a
//! face turn.
//!
//! As everywhere in the engine, nothing here is a hand-written cube: the coordinates are read off the
//! compiled orbits, every move table comes from applying the compiled turns, and conjugating by a
//! rotation is applying the whole-cube turn's inverse, the state, then the turn, as transforms of
//! those orbits. Each relabelling of the moves is checked to be one, and each conjugation table is
//! checked against conjugating random states in the tests.
//!
//! The tables are large (115 MB or 1.7 GB) and take a while to fill, so they are streamed out and
//! back in ([`Optimal::write_to`], [`Optimal::read_from`]); the files are the caller's. With the
//! `threads` feature the tables fill and the search runs on several threads
//! ([`Optimal::solve_parallel`]).

use std::io::{Read, Write};
use std::ops::{ControlFlow, Range};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use crate::compile::{CompiledPuzzle, OrbitTransform};
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::state::{OrbitState, State};

use super::coord::{rank_combination, rank_permutation, unrank_combination, unrank_permutation};
use super::moves::{TurnMove, block};
use super::twophase::{CubeParts, decode_orientation, encode_orientation};

/// 3⁷ corner twists.
const TWISTS: usize = 2187;
/// 2¹¹ edge flips.
const FLIPS: usize = 2048;
/// C(12, 4) sets of slice positions.
const SLICES: usize = 495;
/// The four slice edges' orders.
const SLICE_ORDERS: usize = 24;
/// 8! corner permutations.
const CORNER_PERMS: usize = 40_320;
/// The face turns: six faces by three amounts.
const MOVES: usize = 18;
/// The rotations that keep the U–D axis.
const SYMS: usize = 16;
/// The three axes a state is seen along.
const FRAMES: usize = 3;
/// A table entry not yet filled.
const UNSET: u8 = 0xF;
/// The longest optimal solution of any 3×3×3 state (God's number).
const GODS_NUMBER: u32 = 20;
/// Nodes between two calls of the progress callback.
const NODES_PER_REPORT: u64 = 1 << 16;
/// The bytes' first eight: what they are.
const MAGIC: &[u8; 8] = b"TFOPT333";
/// The layout the bytes have; another is refused.
const FORMAT: u32 = 3;
/// Bytes copied at a time when the tables are streamed.
const CHUNK: usize = 1 << 20;

/// How much the phase-1 table knows about the four middle-layer edges.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Strength {
    /// Which positions they hold: 495 values, a 70 MB table built in seconds.
    Standard,
    /// Which positions, and in which order: 11 880 values, a 1.7 GB table built in a minute, whose
    /// distances are longer, so the search looks at far fewer positions.
    Strong,
}

impl Strength {
    /// How many values the slice coordinate has.
    fn slices(self) -> usize {
        match self {
            Self::Standard => SLICES,
            Self::Strong => SLICES * SLICE_ORDERS,
        }
    }

    /// The strength a name stands for: `standard` or `strong`.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "standard" => Some(Self::Standard),
            "strong" => Some(Self::Strong),
            _ => None,
        }
    }

    /// The strength's name, as [`Self::named`] reads it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Strong => "strong",
        }
    }

    /// The tables' file name, the same wherever they are written or read: the CLI's `tables`
    /// command and the service.
    pub fn file_name(self) -> String {
        format!("optimal333-{}-v{FORMAT}.bin", self.name())
    }

    /// The number written in the tables' header.
    fn code(self) -> u32 {
        match self {
            Self::Standard => 1,
            Self::Strong => 2,
        }
    }
}

/// A table of 4-bit entries, two to a byte. The bytes are atomic so that several threads may fill
/// it at once; reading one is a plain load.
#[derive(Debug)]
struct Nibbles {
    bytes: Vec<AtomicU8>,
    len: usize,
}

impl Nibbles {
    /// `len` entries, all [`UNSET`].
    fn new(len: usize) -> Self {
        Self {
            bytes: (0..len.div_ceil(2)).map(|_| AtomicU8::new(0xFF)).collect(),
            len,
        }
    }

    /// Entry `i`.
    #[inline]
    fn get(&self, i: usize) -> u8 {
        (self.bytes[i >> 1].load(Ordering::Relaxed) >> ((i & 1) << 2)) & 0xF
    }

    /// Sets entry `i` to `v` (below 16) if it is [`UNSET`]; whether it was.
    #[inline]
    fn set_if_unset(&self, i: usize, v: u8) -> bool {
        let shift = (i & 1) << 2;
        let byte = &self.bytes[i >> 1];
        let mut b = byte.load(Ordering::Relaxed);
        loop {
            if (b >> shift) & 0xF != UNSET {
                return false;
            }
            let set = (b & !(0xF << shift)) | (v << shift);
            match byte.compare_exchange_weak(b, set, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return true,
                Err(now) => b = now,
            }
        }
    }

    /// How many entries hold each distance, 0 to 14.
    fn distribution(&self) -> Vec<u64> {
        let mut counts = vec![0u64; 16];
        for i in 0..self.len {
            counts[self.get(i) as usize] += 1;
        }
        while counts.last() == Some(&0) {
            counts.pop();
        }
        counts
    }

    /// Writes the bytes to `out`, folding them into `sum` (FNV-1a) on the way.
    fn write(&self, out: &mut dyn Write, sum: &mut u64) -> std::io::Result<()> {
        let mut buffer = Vec::with_capacity(CHUNK);
        for chunk in self.bytes.chunks(CHUNK) {
            buffer.clear();
            buffer.extend(chunk.iter().map(|b| b.load(Ordering::Relaxed)));
            *sum = fnv(*sum, &buffer);
            out.write_all(&buffer)?;
        }
        Ok(())
    }

    /// `len` entries read from `input`, folded into `sum` on the way.
    fn read(len: usize, input: &mut dyn Read, sum: &mut u64) -> Result<Self, String> {
        let mut bytes = Vec::with_capacity(len.div_ceil(2));
        let mut buffer = vec![0u8; CHUNK];
        let mut left = len.div_ceil(2);
        while left > 0 {
            let n = left.min(CHUNK);
            input
                .read_exact(&mut buffer[..n])
                .map_err(|e| format!("the tables end early: {e}"))?;
            *sum = fnv(*sum, &buffer[..n]);
            bytes.extend(buffer[..n].iter().map(|&b| AtomicU8::new(b)));
            left -= n;
        }
        Ok(Self { bytes, len })
    }
}

/// Conjugation by a symmetry, as arrays: where it takes each position, and what it adds to the
/// twist there, for the symmetry and its inverse. For a rotation, what [`conjugate`] does by
/// applying transforms, without allocating: the symmetry classes of the strong table need it
/// hundreds of millions of times. A reflection reverses the order of a corner's stickers, so it
/// also turns each twist back (`twist_sign`); an edge's flip is its own reverse.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Conj {
    /// 1, or 2 (that is −1 modulo 3) for a reflection.
    twist_sign: u8,
    corner_to: [u8; 8],
    corner_twist: [u8; 8],
    corner_back_twist: [u8; 8],
    edge_to: [u8; 12],
    edge_flip: [u8; 12],
    edge_back_flip: [u8; 12],
}

impl Conj {
    /// The arrays of rotation `r`, read off the transforms it is made of.
    fn of(r: &Rotation) -> Self {
        let composite = |forward: bool| {
            let mut c = OrbitState::solved(8);
            let mut e = OrbitState::solved(12);
            if forward {
                for (tc, te) in &r.forward {
                    c.apply(tc, 3);
                    e.apply(te, 2);
                }
            } else {
                for (tc, te) in r.backward.iter().rev() {
                    c.apply(tc, 3);
                    e.apply(te, 2);
                }
            }
            (transform_of(&c), transform_of(&e))
        };
        let (fc, fe) = composite(true);
        let (bc, be) = composite(false);
        let arr8 = |v: &[u32]| std::array::from_fn(|i| v[i] as u8);
        let arr12 = |v: &[u32]| std::array::from_fn(|i| v[i] as u8);
        Self {
            twist_sign: 1,
            corner_to: arr8(&fc.targets),
            corner_twist: std::array::from_fn(|i| fc.twists[i]),
            corner_back_twist: std::array::from_fn(|i| bc.twists[i]),
            edge_to: arr12(&fe.targets),
            edge_flip: std::array::from_fn(|i| fe.twists[i]),
            edge_back_flip: std::array::from_fn(|i| be.twists[i]),
        }
    }

    /// The edges `(pieces, flips)` conjugated: the piece at `p` goes to the rotation's image of `p`,
    /// renamed by the rotation, its flip changed by what the rotation and its inverse add.
    #[inline]
    fn edges(&self, pieces: &[u8; 12], flips: &[u8; 12]) -> ([u8; 12], [u8; 12]) {
        let mut out_p = [0u8; 12];
        let mut out_f = [0u8; 12];
        for p in 0..12 {
            let q = self.edge_to[p] as usize;
            let h = self.edge_to[pieces[p] as usize];
            out_p[q] = h;
            out_f[q] = (flips[p] + self.edge_flip[p] + self.edge_back_flip[h as usize]) % 2;
        }
        (out_p, out_f)
    }

    /// The corners `(pieces, twists)` conjugated, as [`Self::edges`] does the edges.
    #[inline]
    fn corners(&self, pieces: &[u8; 8], twists: &[u8; 8]) -> ([u8; 8], [u8; 8]) {
        let mut out_p = [0u8; 8];
        let mut out_t = [0u8; 8];
        for p in 0..8 {
            let q = self.corner_to[p] as usize;
            let h = self.corner_to[pieces[p] as usize];
            out_p[q] = h;
            out_t[q] = (self.twist_sign * twists[p]
                + self.corner_twist[p]
                + self.corner_back_twist[h as usize])
                % 3;
        }
        (out_p, out_t)
    }

    /// This conjugation, then `next`: one of the same form. Each position goes where both take
    /// it; the twist added at a position is this one's, turned by `next`'s sign, plus `next`'s at
    /// the position it was taken to, and likewise for what is added by piece.
    fn then(&self, next: &Conj) -> Conj {
        let sign = next.twist_sign;
        Conj {
            twist_sign: self.twist_sign * sign % 3,
            corner_to: std::array::from_fn(|p| next.corner_to[self.corner_to[p] as usize]),
            corner_twist: std::array::from_fn(|p| {
                (sign * self.corner_twist[p] + next.corner_twist[self.corner_to[p] as usize]) % 3
            }),
            corner_back_twist: std::array::from_fn(|h| {
                // Indexed by the piece's final name: find the name this one gave it.
                let mid = (0..8)
                    .find(|&x| next.corner_to[x] as usize == h)
                    .expect("a permutation");
                (sign * self.corner_back_twist[mid] + next.corner_back_twist[h]) % 3
            }),
            edge_to: std::array::from_fn(|p| next.edge_to[self.edge_to[p] as usize]),
            edge_flip: std::array::from_fn(|p| {
                (self.edge_flip[p] + next.edge_flip[self.edge_to[p] as usize]) % 2
            }),
            edge_back_flip: std::array::from_fn(|h| {
                let mid = (0..12)
                    .find(|&x| next.edge_to[x] as usize == h)
                    .expect("a permutation");
                (self.edge_back_flip[mid] + next.edge_back_flip[h]) % 2
            }),
        }
    }

    /// Whether this conjugation changes nothing: every position kept, and what it adds by
    /// position and by piece cancelling everywhere (one constant added and taken back).
    fn is_identity(&self) -> bool {
        let still = |to: &[u8]| to.iter().enumerate().all(|(p, &q)| p == q as usize);
        let cancels = |a: &[u8], b: &[u8], k: u8| {
            a.iter().all(|&x| x == a[0]) && b.iter().all(|&y| (a[0] + y) % k == 0)
        };
        self.twist_sign == 1
            && still(&self.corner_to)
            && still(&self.edge_to)
            && cancels(&self.corner_twist, &self.corner_back_twist, 3)
            && cancels(&self.edge_flip, &self.edge_back_flip, 2)
    }
}

/// Runs `work` over `0..items` split into `threads` ranges at once (on this thread alone without
/// the `threads` feature), and sums what each returns.
fn in_parallel(items: usize, threads: usize, work: &(dyn Fn(Range<usize>) -> u64 + Sync)) -> u64 {
    #[cfg(feature = "threads")]
    if threads > 1 {
        let per = items.div_ceil(threads);
        let total = AtomicU64::new(0);
        std::thread::scope(|scope| {
            for t in 0..threads {
                let range = (t * per).min(items)..((t + 1) * per).min(items);
                let total = &total;
                scope.spawn(move || {
                    total.fetch_add(work(range), Ordering::Relaxed);
                });
            }
        });
        return total.into_inner();
    }
    let _ = (threads, AtomicU64::new(0));
    work(0..items)
}

/// A sequence of whole-cube turns, as transforms of the corner and edge orbits, with the inverse
/// of each.
#[derive(Clone, Debug)]
struct Rotation {
    /// Per turn: (corners, edges) forward.
    forward: Vec<(OrbitTransform, OrbitTransform)>,
    /// Per turn: (corners, edges) inverse.
    backward: Vec<(OrbitTransform, OrbitTransform)>,
}

/// The phase-1 coordinates of a state in one frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Phase1 {
    twist: u16,
    flip: u16,
    slice: u16,
}

/// Everything the search carries per node: the phase-1 coordinates in each frame, the corner
/// permutation, and the inverse state in each frame for the dual lookup.
#[derive(Clone, Copy, Debug)]
struct Node {
    frames: [Phase1; FRAMES],
    corners: u16,
    inverse: [Inverse; FRAMES],
}

/// The inverse of a node's state, seen in one frame, as arrays: per position the piece there and
/// its twist or flip. A move made on the state is made on the inverse from the other side
/// (`(s·m)⁻¹ = m⁻¹·s⁻¹`), which no coordinate's move table can follow, so the inverse is carried
/// whole, twenty bytes moved per move, and its coordinates are read off it only where the state's
/// own bounds have not already cut the node off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Inverse {
    corners: [u8; 8],
    twists: [u8; 8],
    edges: [u8; 12],
    flips: [u8; 12],
}

/// A state's corners and edges as arrays: pieces and twists, pieces and flips.
type Arrays = ([u8; 8], [u8; 8], [u8; 12], [u8; 12]);

/// A move as arrays: where it takes each position and what it adds to the twist or flip there.
#[derive(Clone, Copy, Debug)]
struct MoveArrays {
    corner_to: [u8; 8],
    twist: [u8; 8],
    edge_to: [u8; 12],
    flip: [u8; 12],
}

impl Inverse {
    /// The inverse after move `m` was made on the state: the move's inverse made first, which
    /// renames each piece by where the move takes it and takes back what the move adds to it.
    #[inline]
    fn after(&self, m: &MoveArrays) -> Self {
        let mut out = *self;
        for h in 0..8 {
            let i = self.corners[h] as usize;
            out.corners[h] = m.corner_to[i];
            out.twists[h] = (self.twists[h] + 3 - m.twist[i]) % 3;
        }
        for h in 0..12 {
            let i = self.edges[h] as usize;
            out.edges[h] = m.edge_to[i];
            out.flips[h] = self.flips[h] ^ m.flip[i];
        }
        out
    }
}

/// The optimal solver's tables, built once per puzzle.
#[derive(Debug)]
pub struct Optimal {
    parts: CubeParts,
    /// The face turns, by index.
    moves: Vec<Turn>,
    /// The face (axis × 2 + side) of each move.
    face: [u8; MOVES],
    /// Per move, what it does to the corners and to the edges.
    effects: Vec<(OrbitTransform, OrbitTransform)>,
    /// The same, as arrays, for moving the inverse state.
    move_arrays: [MoveArrays; MOVES],
    /// Whether the search also bounds by the inverse state (on unless measuring without).
    dual: bool,
    /// Per edge piece: its index among the four slice edges, or `u8::MAX`.
    slice_index: [u8; 12],
    /// How much the phase-1 table knows about the slice edges.
    strength: Strength,
    /// How many values the slice coordinate has: 495, or 11 880 with the order.
    slices: usize,
    /// The edge positions of the U–D middle layer, whose home pieces are the slice edges.
    slice_positions: [u8; 4],
    /// The slice coordinate with every slice edge in the slice.
    slice_goal: u16,
    /// Per frame, the move that acts on that frame's coordinates as each move does on the state.
    conj: [[u8; MOVES]; FRAMES],
    /// Per frame, the rotation that takes its axis to U–D.
    frames: Vec<Rotation>,
    /// The eight rotations that keep the U–D axis, the first none: the first half of the
    /// symmetries, kept as turns for the tests that check their arrays against turning.
    syms: Vec<Rotation>,
    /// The sixteen symmetries as arrays: the rotations, then each followed by the reflection.
    sym_conj: Vec<Conj>,
    twist_move: Vec<u16>,
    flip_move: Vec<u16>,
    slice_move: Vec<u16>,
    corner_move: Vec<u16>,
    /// Per flip × slice coordinate: its class and the rotation that takes it to the class's
    /// representative, in one word (class · 8 + rotation), so the search reads one entry.
    fs_packed: Vec<u32>,
    /// Per class: the symmetries other than none that fix its representative, as a bit set.
    class_stab: Vec<u16>,
    /// Per class: its representative.
    class_rep: Vec<u32>,
    /// Per rotation and twist: the twist of the state conjugated by it.
    twist_conj: Vec<u16>,
    /// Class × twist: the exact phase-1 distance.
    phase1: Nibbles,
    /// Corner permutation × twist: the exact distance.
    corners: Nibbles,
}

/// The search was cancelled through the progress callback.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cancelled;

/// The state as a transform: from solved, it is what puts every piece where the state has it.
fn transform_of(o: &OrbitState) -> OrbitTransform {
    let n = o.pieces.len();
    let mut targets = vec![0u32; n];
    let mut twists = vec![0u8; n];
    for (p, &h) in o.pieces.iter().enumerate() {
        targets[h as usize] = p as u32;
        twists[h as usize] = o.orientations[p];
    }
    OrbitTransform::new(targets, twists)
}

/// The inverse of an orbit's state: the piece at position `p` is the one whose home is `p` in the
/// state, there where the state has its home piece, twisted back by as much. Which way twists are
/// taken back is checked against the scramble undone, in the tests.
fn invert(o: &OrbitState, k: u8) -> OrbitState {
    let mut out = o.clone();
    for (p, &h) in o.pieces.iter().enumerate() {
        out.pieces[h as usize] = p as u16;
        out.orientations[h as usize] = (k - o.orientations[p]) % k;
    }
    out
}

/// FNV-1a's starting value.
const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

/// A 64-bit FNV-1a hash of `data`, continued from `h`: the tables' checksum.
fn fnv(h: u64, data: &[u8]) -> u64 {
    data.iter()
        .fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

impl Optimal {
    /// Builds every table: the move tables, the frames, the symmetry classes, then both distance
    /// tables, filled on `threads` threads where the engine has them. Seconds for the standard
    /// strength, minutes for the strong: see [`Self::write_to`].
    pub fn new(
        puzzle: &CompiledPuzzle,
        parts: CubeParts,
        strength: Strength,
        threads: usize,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Self, String> {
        let mut o = Self::skeleton(puzzle, parts, strength)?;
        o.phase1 = o.fill_phase1(threads, on_progress)?;
        o.corners = o.fill_corners(threads, on_progress)?;
        Ok(o)
    }

    /// The strength the tables were built with.
    pub fn strength(&self) -> Strength {
        self.strength
    }

    /// Everything but the two distance tables, which are left empty.
    fn skeleton(
        puzzle: &CompiledPuzzle,
        parts: CubeParts,
        strength: Strength,
    ) -> Result<Self, String> {
        let corner_orbit = &puzzle.orbits[parts.corners];
        let edge_orbit = &puzzle.orbits[parts.edges];
        if corner_orbit.pieces.len() != 8 || corner_orbit.orientations != 3 {
            return Err("the corner orbit must have eight pieces of three orientations".into());
        }
        if edge_orbit.pieces.len() != 12 || edge_orbit.orientations != 2 {
            return Err("the edge orbit must have twelve pieces of two orientations".into());
        }
        if puzzle.axes.len() != 3 || puzzle.axes.iter().any(|a| a.order != 4) {
            return Err("the optimal solver needs three axes of order four".into());
        }
        let mut moves = Vec::with_capacity(MOVES);
        let mut face = [0u8; MOVES];
        for (axis, info) in puzzle.axes.iter().enumerate() {
            let n = info.layer_count();
            for side in 0..2 {
                let layer = if side == 0 { 0 } else { n - 1 };
                for amount in 1..4 {
                    face[moves.len()] = (axis * 2 + side) as u8;
                    moves.push(block(axis, layer..=layer, amount));
                }
            }
        }
        let effects: Vec<TurnMove> = moves
            .iter()
            .map(|t| TurnMove::new(puzzle, t.clone()))
            .collect();
        let middle = (puzzle.axes[parts.ud_axis].layer_count() - 1) / 2;
        let mut slice_positions = [0u8; 4];
        let mut s = 0;
        for (position, &piece) in edge_orbit.pieces.iter().enumerate() {
            if puzzle.pieces[piece].layers[parts.ud_axis] == middle {
                if s == 4 {
                    return Err("more than four edges in the middle layer".into());
                }
                slice_positions[s] = position as u8;
                s += 1;
            }
        }
        if s != 4 {
            return Err("fewer than four edges in the middle layer".into());
        }
        // In order: the slice positions ascending hold the slice edges in their own order, the
        // order's rank zero.
        let slice_goal = (rank_combination(slice_positions.iter().map(|&p| 1u32 << p).sum(), 12)
            as usize
            * (strength.slices() / SLICES)) as u16;

        let whole = |axis: usize, amount: u32| {
            let n = puzzle.axes[axis].layer_count();
            let m = TurnMove::new(puzzle, block(axis, 0..=n - 1, amount));
            (
                m.orbits[parts.corners].clone(),
                m.orbits[parts.edges].clone(),
            )
        };
        let rotation = |turns: &[(usize, u32)]| Rotation {
            forward: turns.iter().map(|&(a, k)| whole(a, k)).collect(),
            backward: turns.iter().map(|&(a, k)| whole(a, 4 - k)).collect(),
        };

        let effects_cut: Vec<(OrbitTransform, OrbitTransform)> = effects
            .iter()
            .map(|m| {
                (
                    m.orbits[parts.corners].clone(),
                    m.orbits[parts.edges].clone(),
                )
            })
            .collect();
        let move_arrays = std::array::from_fn(|m| {
            let (c, e) = &effects_cut[m];
            MoveArrays {
                corner_to: std::array::from_fn(|i| c.targets[i] as u8),
                twist: std::array::from_fn(|i| c.twists[i]),
                edge_to: std::array::from_fn(|i| e.targets[i] as u8),
                flip: std::array::from_fn(|i| e.twists[i]),
            }
        });
        let mut slice_index = [u8::MAX; 12];
        for (i, &p) in slice_positions.iter().enumerate() {
            slice_index[p as usize] = i as u8;
        }

        let mut o = Self {
            parts,
            moves,
            face,
            effects: effects_cut,
            move_arrays,
            dual: true,
            slice_index,
            strength,
            slices: strength.slices(),
            slice_positions,
            slice_goal,
            conj: [[0; MOVES]; FRAMES],
            frames: Vec::new(),
            syms: Vec::new(),
            sym_conj: Vec::new(),
            twist_move: Vec::new(),
            flip_move: Vec::new(),
            slice_move: Vec::new(),
            corner_move: Vec::new(),
            fs_packed: Vec::new(),
            class_stab: Vec::new(),
            class_rep: Vec::new(),
            twist_conj: Vec::new(),
            phase1: Nibbles::new(0),
            corners: Nibbles::new(0),
        };
        o.build_move_tables(&effects);

        // The frames: none, then for each other axis a quarter turn about the third axis, which
        // swaps that axis with U–D. Which quarter does not matter; the relabelling must take the
        // axis's turns to U–D turns.
        let ud = parts.ud_axis;
        let mut frames = vec![rotation(&[])];
        for a in (0..3).filter(|&a| a != ud) {
            let third = 3 - a - ud;
            frames.push(rotation(&[(third, 1)]));
        }
        for (f, r) in frames.iter().enumerate() {
            o.conj[f] = o.relabelling(puzzle, &effects, r)?;
            let along = if f == 0 {
                ud
            } else {
                (0..3).filter(|&a| a != ud).nth(f - 1).unwrap_or(ud)
            };
            for m in 0..MOVES {
                let image = o.conj[f][m] as usize;
                if (o.moves[m].axis == along) != (o.moves[image].axis == ud) {
                    return Err(format!("frame {f} does not take its axis to U–D"));
                }
            }
        }
        o.frames = frames;

        // The rotations that keep U–D: a quarter turn about it zero to three times, after a half
        // turn about another axis or not.
        let other = (ud + 1) % 3;
        let mut syms = Vec::with_capacity(SYMS);
        for half in [0, 2] {
            for quarter in 0..4u32 {
                let mut turns = Vec::new();
                if half == 2 {
                    turns.push((other, 2));
                }
                if quarter > 0 {
                    turns.push((ud, quarter));
                }
                syms.push(rotation(&turns));
            }
        }
        for r in &syms {
            let map = o.relabelling(puzzle, &effects, r)?;
            if (0..MOVES).any(|m| (o.moves[m].axis == ud) != (o.moves[map[m] as usize].axis == ud))
            {
                return Err("a symmetry does not keep the U–D axis".into());
            }
        }
        // And each of them followed by the reflection across `other`, which keeps U–D too: sixteen.
        let (mirror, mirrored) = o.mirror(puzzle, other)?;
        if (0..MOVES).any(|m| (o.moves[m].axis == ud) != (o.moves[mirrored[m] as usize].axis == ud))
        {
            return Err("the reflection does not keep the U–D axis".into());
        }
        let rotations: Vec<Conj> = syms.iter().map(Conj::of).collect();
        o.sym_conj = rotations
            .iter()
            .cloned()
            .chain(rotations.iter().map(|r| r.then(&mirror)))
            .collect();
        o.syms = syms;
        o.build_symmetry();
        Ok(o)
    }

    /// The reflection in the plane across `axis` through the cube's middle, as a conjugation, and
    /// the move each move becomes under it. No turn of the puzzle is a reflection, so it is not
    /// read off turns as the rotations are: each position goes to the one whose piece lies in the
    /// mirrored layer along `axis` and the same layers along the others (read off the compiled
    /// pieces), and what it adds to the twist and flip at each position is searched for (3⁷ and
    /// 2¹¹ ways, the first position's fixed, since a constant added and taken back changes
    /// nothing): the one way for which every face turn, conjugated, is a face turn. An error if
    /// there is no such way, or more than one.
    fn mirror(&self, puzzle: &CompiledPuzzle, axis: usize) -> Result<(Conj, [u8; MOVES]), String> {
        let n = puzzle.axes[axis].layer_count();
        let image = |orbit: usize| -> Result<Vec<u8>, String> {
            let pieces = &puzzle.orbits[orbit].pieces;
            pieces
                .iter()
                .map(|&piece| {
                    let mut want = puzzle.pieces[piece].layers.clone();
                    want[axis] = n - 1 - want[axis];
                    pieces
                        .iter()
                        .position(|&q| puzzle.pieces[q].layers == want)
                        .map(|q| q as u8)
                        .ok_or_else(|| "a piece has no mirror image".to_owned())
                })
                .collect()
        };
        let corner_to: [u8; 8] = image(self.parts.corners)?
            .try_into()
            .map_err(|_| "eight corners")?;
        let edge_to: [u8; 12] = image(self.parts.edges)?
            .try_into()
            .map_err(|_| "twelve edges")?;
        // Each move as a state reached from solved, as arrays.
        let moved: Vec<Arrays> = self
            .effects
            .iter()
            .map(|(c, e)| {
                let mut cs = OrbitState::solved(8);
                let mut es = OrbitState::solved(12);
                cs.apply(c, 3);
                es.apply(e, 2);
                (
                    std::array::from_fn(|i| cs.pieces[i] as u8),
                    std::array::from_fn(|i| cs.orientations[i]),
                    std::array::from_fn(|i| es.pieces[i] as u8),
                    std::array::from_fn(|i| es.orientations[i]),
                )
            })
            .collect();
        // Offsets `c` added at each position and taken back by piece: `c[μ(x)]` from the piece
        // that was at `x`.
        let back = |c: &[u8], to: &[u8], k: u8| -> Vec<u8> {
            let mut b = vec![0u8; c.len()];
            for (x, &q) in to.iter().enumerate() {
                b[q as usize] = (k - c[x]) % k;
            }
            b
        };
        let mut corner_ways = Vec::new();
        for code in 0..3u32.pow(7) {
            let mut c = [0u8; 8];
            let mut rest = code;
            for slot in c.iter_mut().skip(1) {
                *slot = (rest % 3) as u8;
                rest /= 3;
            }
            let b = back(&c, &corner_to, 3);
            let conj = Conj {
                twist_sign: 2,
                corner_to,
                corner_twist: c,
                corner_back_twist: b.clone().try_into().expect("eight"),
                edge_to,
                edge_flip: [0; 12],
                edge_back_flip: [0; 12],
            };
            if moved.iter().all(|m| {
                let img = conj.corners(&m.0, &m.1);
                moved.iter().any(|o| (o.0, o.1) == img)
            }) {
                corner_ways.push(conj);
            }
        }
        let mut edge_ways = Vec::new();
        for code in 0..1u32 << 11 {
            let mut f = [0u8; 12];
            for (i, slot) in f.iter_mut().enumerate().skip(1) {
                *slot = ((code >> (i - 1)) & 1) as u8;
            }
            let b = back(&f, &edge_to, 2);
            let probe = Conj {
                edge_flip: f,
                edge_back_flip: b.try_into().expect("twelve"),
                ..corner_ways
                    .first()
                    .cloned()
                    .ok_or("no reflection of the corners")?
            };
            if moved.iter().all(|m| {
                let img = probe.edges(&m.2, &m.3);
                moved.iter().any(|o| (o.2, o.3) == img)
            }) {
                edge_ways.push(probe);
            }
        }
        if corner_ways.len() != 1 || edge_ways.len() != 1 {
            return Err(format!(
                "{} ways to reflect the corners and {} the edges, not one each",
                corner_ways.len(),
                edge_ways.len()
            ));
        }
        let conj = edge_ways.remove(0);
        let mut map = [0u8; MOVES];
        for (m, slot) in map.iter_mut().enumerate() {
            let (cp, ct) = conj.corners(&moved[m].0, &moved[m].1);
            let (ep, ef) = conj.edges(&moved[m].2, &moved[m].3);
            *slot = moved
                .iter()
                .position(|o| *o == (cp, ct, ep, ef))
                .ok_or_else(|| format!("move {m} reflected is not a face turn"))?
                as u8;
        }
        Ok((conj, map))
    }

    /// The move each move becomes when conjugated by `r`: the face turn whose effect on the corners
    /// and edges is the same. An error if some move's image is no face turn.
    fn relabelling(
        &self,
        puzzle: &CompiledPuzzle,
        effects: &[TurnMove],
        r: &Rotation,
    ) -> Result<[u8; MOVES], String> {
        let (c, e) = (self.parts.corners, self.parts.edges);
        let after = |m: usize| {
            let mut corners = OrbitState::solved(8);
            let mut edges = OrbitState::solved(12);
            effects[m].apply_orbit(puzzle, c, &mut corners);
            effects[m].apply_orbit(puzzle, e, &mut edges);
            (corners, edges)
        };
        let mut map = [0u8; MOVES];
        for (m, slot) in map.iter_mut().enumerate() {
            let (corners, edges) = after(m);
            let image = conjugate(&corners, &edges, r);
            let found = (0..MOVES)
                .find(|&n| after(n) == image)
                .ok_or_else(|| format!("move {m} conjugated by a rotation is not a face turn"))?;
            *slot = found as u8;
        }
        Ok(map)
    }

    /// The four move tables, by applying the compiled turns to decoded coordinates.
    fn build_move_tables(&mut self, effects: &[TurnMove]) {
        let (c, e) = (self.parts.corners, self.parts.edges);
        let orientation = |size: usize, n: usize, k: u8, orbit: usize| {
            let mut table = vec![0u16; size * MOVES];
            let mut ori = vec![0u8; n];
            let mut turned = vec![0u8; n];
            for coord in 0..size {
                decode_orientation(coord as u32, k, &mut ori);
                for (m, effect) in effects.iter().enumerate() {
                    let t = &effect.orbits[orbit];
                    for i in 0..n {
                        turned[t.targets[i] as usize] = (ori[i] + t.twists[i]) % k;
                    }
                    table[coord * MOVES + m] = encode_orientation(&turned, k) as u16;
                }
            }
            table
        };
        self.twist_move = orientation(TWISTS, 8, 3, c);
        self.flip_move = orientation(FLIPS, 12, 2, e);

        let mut slice_move = vec![0u16; self.slices * MOVES];
        let mut pieces = [0u8; 12];
        for coord in 0..self.slices {
            self.slice_pieces(coord, &mut pieces);
            for (m, effect) in effects.iter().enumerate() {
                let mut moved = [u8::MAX; 12];
                for (i, &t) in effect.orbits[e].targets.iter().enumerate() {
                    moved[t as usize] = pieces[i];
                }
                slice_move[coord * MOVES + m] = self.slice_of_pieces(&moved);
            }
        }
        self.slice_move = slice_move;

        let mut corner_move = vec![0u16; CORNER_PERMS * MOVES];
        let mut arrangement = [0u8; 8];
        let mut moved = [0u8; 8];
        for coord in 0..CORNER_PERMS {
            unrank_permutation(coord as u32, &mut arrangement);
            for (m, effect) in effects.iter().enumerate() {
                let t = &effect.orbits[c].targets;
                for i in 0..8 {
                    moved[t[i] as usize] = arrangement[i];
                }
                corner_move[coord * MOVES + m] = rank_permutation(&moved) as u16;
            }
        }
        self.corner_move = corner_move;
    }

    /// The flip × slice classes and the twist conjugation table, from conjugating a state that has
    /// each coordinate by each symmetry ([`Conj`]).
    fn build_symmetry(&mut self) {
        let identity8: [u8; 8] = std::array::from_fn(|i| i as u8);
        let mut twist_conj = vec![0u16; SYMS * TWISTS];
        let mut twists = [0u8; 8];
        for t in 0..TWISTS {
            decode_orientation(t as u32, 3, &mut twists);
            for (s, c) in self.sym_conj.iter().enumerate() {
                let (_, t2) = c.corners(&identity8, &twists);
                twist_conj[s * TWISTS + t] = encode_orientation(&t2, 3) as u16;
            }
        }
        self.twist_conj = twist_conj;

        // Which symmetry undoes each: the class's representative is reached by the inverse of the
        // symmetry that made the coordinate from it.
        let inverse: Vec<u8> = (0..SYMS)
            .map(|s| {
                (0..SYMS)
                    .find(|&t| self.sym_conj[s].then(&self.sym_conj[t]).is_identity())
                    .expect("the symmetries keeping U–D form a group") as u8
            })
            .collect();

        let flipslices = FLIPS * self.slices;
        let mut fs_packed = vec![u32::MAX; flipslices];
        let mut class_rep = Vec::new();
        let mut class_stab = Vec::new();
        let mut pieces = [0u8; 12];
        let mut flips = [0u8; 12];
        for fs in 0..flipslices {
            if fs_packed[fs] != u32::MAX {
                continue;
            }
            let class = class_rep.len() as u32;
            class_rep.push(fs as u32);
            let mut stab = 0u16;
            self.edges_with(fs, &mut pieces, &mut flips);
            for (s, c) in self.sym_conj.iter().enumerate() {
                let (p2, f2) = c.edges(&pieces, &flips);
                let image = self.flipslice(&p2, &f2);
                if fs_packed[image] == u32::MAX {
                    fs_packed[image] = class * SYMS as u32 + u32::from(inverse[s]);
                }
                if image == fs && s != 0 {
                    stab |= 1 << s;
                }
            }
            class_stab.push(stab);
        }
        self.fs_packed = fs_packed;
        self.class_rep = class_rep;
        self.class_stab = class_stab;
    }

    /// The slice edges as a slice coordinate has them: per position, the index of the slice edge
    /// there among the four (by their home positions), or `u8::MAX`.
    fn slice_pieces(&self, coord: usize, out: &mut [u8; 12]) {
        let orders = self.slices / SLICES;
        let mask = unrank_combination((coord / orders) as u32, 12, 4);
        let mut order = [0u8, 1, 2, 3];
        if orders > 1 {
            unrank_permutation((coord % orders) as u32, &mut order);
        }
        let mut k = 0;
        for (p, slot) in out.iter_mut().enumerate() {
            *slot = if mask & (1 << p) != 0 {
                k += 1;
                order[k - 1]
            } else {
                u8::MAX
            };
        }
    }

    /// The slice coordinate of the slice edges as [`Self::slice_pieces`] has them.
    fn slice_of_pieces(&self, at: &[u8; 12]) -> u16 {
        let mut mask = 0u32;
        let mut order = [0u8; 4];
        let mut k = 0;
        for (p, &i) in at.iter().enumerate() {
            if i != u8::MAX {
                mask |= 1 << p;
                order[k] = i;
                k += 1;
            }
        }
        let comb = rank_combination(mask, 12) as usize;
        let orders = self.slices / SLICES;
        let rank = if orders > 1 {
            rank_permutation(&order) as usize
        } else {
            0
        };
        (comb * orders + rank) as u16
    }

    /// An edge orbit whose flip × slice coordinate is `fs`: the slice edges where and in the order
    /// the coordinate says, the others in the rest, in order.
    fn edges_with(&self, fs: usize, pieces: &mut [u8; 12], flips: &mut [u8; 12]) {
        let (slice, flip) = (fs / FLIPS, fs % FLIPS);
        let mut at = [0u8; 12];
        self.slice_pieces(slice, &mut at);
        let mut others = (0..12u8).filter(|p| !self.slice_positions.contains(p));
        for p in 0..12 {
            pieces[p] = if at[p] != u8::MAX {
                self.slice_positions[at[p] as usize]
            } else {
                others.next().expect("eight other edges")
            };
        }
        decode_orientation(flip as u32, 2, flips);
    }

    /// The flip × slice coordinate of edges given as arrays.
    fn flipslice(&self, pieces: &[u8; 12], flips: &[u8; 12]) -> usize {
        self.slice_of_array(pieces) as usize * FLIPS + encode_orientation(flips, 2) as usize
    }

    /// The slice coordinate of edges given as an array of pieces.
    fn slice_of_array(&self, pieces: &[u8; 12]) -> u16 {
        let at: [u8; 12] = std::array::from_fn(|p| self.slice_index[pieces[p] as usize]);
        self.slice_of_pieces(&at)
    }

    /// The slice coordinate of an edge orbit.
    fn slice_of(&self, edges: &OrbitState) -> u16 {
        let pieces: [u8; 12] = std::array::from_fn(|i| edges.pieces[i] as u8);
        self.slice_of_array(&pieces)
    }

    /// The index into the phase-1 table of a frame's coordinates.
    #[inline]
    fn phase1_index(&self, c: Phase1) -> usize {
        let packed = self.fs_packed[c.slice as usize * FLIPS + c.flip as usize] as usize;
        let (class, sym) = (packed / SYMS, packed % SYMS);
        class * TWISTS + self.twist_conj[sym * TWISTS + c.twist as usize] as usize
    }

    /// Fills the phase-1 table breadth first from `G1`, forward while the frontier is small and
    /// backward (each unfilled entry asks whether a neighbour is on the frontier) once it is not,
    /// each level on `threads` threads over ranges of classes. An entry is set only where it is
    /// unset, atomically, so threads that reach one entry at once count it once.
    fn fill_phase1(
        &self,
        threads: usize,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Nibbles, String> {
        let classes = self.class_rep.len();
        let size = classes * TWISTS;
        let table = Nibbles::new(size);
        // Sets an entry and those its class's stabiliser makes alike; how many were unset.
        let mark = |class: usize, twist: usize, d: u8| -> u64 {
            let mut set = u64::from(table.set_if_unset(class * TWISTS + twist, d));
            let stab = self.class_stab[class];
            for s in 1..SYMS {
                if stab & (1 << s) != 0 {
                    let j = class * TWISTS + self.twist_conj[s * TWISTS + twist] as usize;
                    set += u64::from(table.set_if_unset(j, d));
                }
            }
            set
        };
        let start = self.phase1_index(Phase1 {
            twist: 0,
            flip: 0,
            slice: self.slice_goal,
        });
        let mut filled = mark(start / TWISTS, start % TWISTS, 0);
        let mut depth = 0u8;
        let mut frontier = filled;
        while frontier > 0 {
            if on_progress(Progress {
                depth: u32::from(depth) + 1,
                nodes: filled,
            })
            .is_break()
            {
                return Err("cancelled".into());
            }
            let backward = filled > size as u64 / 3;
            let level = |range: Range<usize>| -> u64 {
                let mut found = 0;
                for class in range {
                    let fs = self.class_rep[class] as usize;
                    let (slice, flip) = (fs / FLIPS, fs % FLIPS);
                    for twist in 0..TWISTS {
                        let here = table.get(class * TWISTS + twist);
                        if backward != (here == UNSET) || (!backward && here != depth) {
                            continue;
                        }
                        for m in 0..MOVES {
                            let next = Phase1 {
                                twist: self.twist_move[twist * MOVES + m],
                                flip: self.flip_move[flip * MOVES + m],
                                slice: self.slice_move[slice * MOVES + m],
                            };
                            let j = self.phase1_index(next);
                            if backward {
                                if table.get(j) == depth {
                                    found += mark(class, twist, depth + 1);
                                    break;
                                }
                            } else if table.get(j) == UNSET {
                                found += mark(j / TWISTS, j % TWISTS, depth + 1);
                            }
                        }
                    }
                }
                found
            };
            frontier = in_parallel(classes, threads, &level);
            filled += frontier;
            depth += 1;
        }
        Ok(table)
    }

    /// Fills the corner table breadth first from solved, forward then backward as the phase-1
    /// table is, on `threads` threads over ranges of corner permutations.
    fn fill_corners(
        &self,
        threads: usize,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Nibbles, String> {
        let size = CORNER_PERMS * TWISTS;
        let table = Nibbles::new(size);
        table.set_if_unset(0, 0);
        let mut filled = 1u64;
        let mut frontier = 1u64;
        let mut depth = 0u8;
        while frontier > 0 {
            if on_progress(Progress {
                depth: u32::from(depth) + 1,
                nodes: filled,
            })
            .is_break()
            {
                return Err("cancelled".into());
            }
            let backward = filled > size as u64 / 3;
            let level = |range: Range<usize>| -> u64 {
                let mut found = 0;
                for perm in range {
                    for twist in 0..TWISTS {
                        let i = perm * TWISTS + twist;
                        let here = table.get(i);
                        if backward != (here == UNSET) || (!backward && here != depth) {
                            continue;
                        }
                        for m in 0..MOVES {
                            let j = self.corner_move[perm * MOVES + m] as usize * TWISTS
                                + self.twist_move[twist * MOVES + m] as usize;
                            if backward {
                                if table.get(j) == depth {
                                    found += u64::from(table.set_if_unset(i, depth + 1));
                                    break;
                                }
                            } else if table.get(j) == UNSET {
                                found += u64::from(table.set_if_unset(j, depth + 1));
                            }
                        }
                    }
                }
                found
            };
            frontier = in_parallel(CORNER_PERMS, threads, &level);
            filled += frontier;
            depth += 1;
        }
        Ok(table)
    }

    /// How many flip × slice classes the sixteen symmetries make.
    pub fn classes(&self) -> usize {
        self.class_rep.len()
    }

    /// How many entries of the phase-1 table hold each distance.
    pub fn phase1_distribution(&self) -> Vec<u64> {
        self.phase1.distribution()
    }

    /// How many phase-1 coordinates (twist × flip × slice, every one, not folded) lie at each
    /// distance: for the standard strength, what Kociemba publishes for 2.2 × 10⁹ coordinates, and
    /// so the folded table's oracle. (For the strong one it reads 53 × 10⁹ entries.)
    pub fn phase1_unfolded(&self) -> Vec<u64> {
        let mut counts = vec![0u64; 16];
        for fs in 0..FLIPS * self.slices {
            let (slice, flip) = ((fs / FLIPS) as u16, (fs % FLIPS) as u16);
            for twist in 0..TWISTS as u16 {
                counts[self
                    .phase1
                    .get(self.phase1_index(Phase1 { twist, flip, slice }))
                    as usize] += 1;
            }
        }
        while counts.last() == Some(&0) {
            counts.pop();
        }
        counts
    }

    /// How many entries of the corner table hold each distance.
    pub fn corner_distribution(&self) -> Vec<u64> {
        self.corners.distribution()
    }

    /// The node a state starts the search at.
    fn node(&self, state: &State) -> Node {
        let corners = &state.orbits[self.parts.corners];
        let edges = &state.orbits[self.parts.edges];
        let mut frames = [Phase1 {
            twist: 0,
            flip: 0,
            slice: 0,
        }; FRAMES];
        for (f, r) in self.frames.iter().enumerate() {
            let (c, e) = conjugate(corners, edges, r);
            frames[f] = Phase1 {
                twist: encode_orientation(&c.orientations, 3) as u16,
                flip: encode_orientation(&e.orientations, 2) as u16,
                slice: self.slice_of(&e),
            };
        }
        let arrangement: Vec<u8> = corners.pieces.iter().map(|&p| p as u8).collect();
        let (ic, ie) = (invert(corners, 3), invert(edges, 2));
        let inverse = std::array::from_fn(|f| {
            let (c, e) = conjugate(&ic, &ie, &self.frames[f]);
            Inverse {
                corners: std::array::from_fn(|i| c.pieces[i] as u8),
                twists: std::array::from_fn(|i| c.orientations[i]),
                edges: std::array::from_fn(|i| e.pieces[i] as u8),
                flips: std::array::from_fn(|i| e.orientations[i]),
            }
        });
        Node {
            frames,
            corners: rank_permutation(&arrangement) as u16,
            inverse,
        }
    }

    /// The phase-1 coordinates of an inverse state in its frame.
    #[inline]
    fn dual_frame(&self, inv: &Inverse) -> Phase1 {
        Phase1 {
            twist: encode_orientation(&inv.twists, 3) as u16,
            flip: encode_orientation(&inv.flips, 2) as u16,
            slice: self.slice_of_array(&inv.edges),
        }
    }

    /// The bound the inverse state gives: a state and its inverse are equally far from solved
    /// (reverse the moves and invert each), so every bound on the inverse bounds the state too,
    /// and the two often differ by a move or two. The largest of the four, stopping early once one
    /// exceeds `limit`; zero when the dual lookup is off.
    #[inline]
    fn dual_bound(&self, n: &Node, limit: u8) -> u8 {
        if !self.dual {
            return 0;
        }
        let first = self.dual_frame(&n.inverse[0]);
        let mut h = self.phase1.get(self.phase1_index(first));
        if h > limit {
            return h;
        }
        let corners = rank_permutation(&n.inverse[0].corners) as usize;
        h = h.max(self.corners.get(corners * TWISTS + first.twist as usize));
        for inv in &n.inverse[1..] {
            if h > limit {
                return h;
            }
            h = h.max(self.phase1.get(self.phase1_index(self.dual_frame(inv))));
        }
        h
    }

    /// Turns the dual lookup off or on (on by default): for measuring what it gains. The answers
    /// are optimal either way; only the nodes searched differ.
    pub fn set_dual(&mut self, on: bool) {
        self.dual = on;
    }

    /// The node after move `m`, every bound unlooked at: the parallel search's prefixes, and the
    /// tests' check of the frames.
    #[cfg(any(test, feature = "threads"))]
    fn step(&self, n: &Node, m: usize) -> Node {
        let mut out = *n;
        for (f, c) in out.frames.iter_mut().enumerate() {
            let k = self.conj[f][m] as usize;
            c.twist = self.twist_move[c.twist as usize * MOVES + k];
            c.flip = self.flip_move[c.flip as usize * MOVES + k];
            c.slice = self.slice_move[c.slice as usize * MOVES + k];
        }
        out.corners = self.corner_move[n.corners as usize * MOVES + m];
        for (f, inv) in out.inverse.iter_mut().enumerate() {
            *inv = inv.after(&self.move_arrays[self.conj[f][m] as usize]);
        }
        out
    }

    /// The estimate: the largest of the eight lower bounds (four on the state, four on its
    /// inverse), stopping early once one exceeds `limit`.
    #[inline]
    fn bound(&self, n: &Node, limit: u8) -> u8 {
        let h = self.own_bound(n, limit);
        if h > limit {
            return h;
        }
        h.max(self.dual_bound(n, limit))
    }

    /// The state's own four bounds, stopping early once one exceeds `limit`.
    #[inline]
    fn own_bound(&self, n: &Node, limit: u8) -> u8 {
        let mut h = self
            .corners
            .get(n.corners as usize * TWISTS + n.frames[0].twist as usize);
        if h > limit {
            return h;
        }
        for c in &n.frames {
            h = h.max(self.phase1.get(self.phase1_index(*c)));
            if h > limit {
                return h;
            }
        }
        h
    }

    /// The node after move `m` if its estimate is at most `limit`, else `None`. Each bound is
    /// looked at as soon as its coordinates are moved, cheapest first, so that the children cut
    /// off (most of them) cost one or two lookups rather than all four and every frame moved. The
    /// inverse is moved, and its bounds looked at, only for a child the state's own bounds keep.
    #[inline]
    fn child(&self, n: &Node, m: usize, limit: u8) -> Option<Node> {
        let mut frames = n.frames;
        let corners = self.corner_move[n.corners as usize * MOVES + m];
        for (f, c) in frames.iter_mut().enumerate() {
            let k = self.conj[f][m] as usize;
            c.twist = self.twist_move[c.twist as usize * MOVES + k];
            c.flip = self.flip_move[c.flip as usize * MOVES + k];
            c.slice = self.slice_move[c.slice as usize * MOVES + k];
            if self.phase1.get(self.phase1_index(*c)) > limit {
                return None;
            }
            if f == 0
                && self
                    .corners
                    .get(corners as usize * TWISTS + c.twist as usize)
                    > limit
            {
                return None;
            }
        }
        let out = Node {
            frames,
            corners,
            inverse: std::array::from_fn(|f| {
                n.inverse[f].after(&self.move_arrays[self.conj[f][m] as usize])
            }),
        };
        if self.dual_bound(&out, limit) > limit {
            return None;
        }
        Some(out)
    }

    /// Whether move `m` may follow a move on face `last` (`u8::MAX` for none): never the same face
    /// twice, and of two opposite faces only in one order.
    #[inline]
    fn allowed(&self, last: u8, m: usize) -> bool {
        let f = self.face[m];
        last == u8::MAX || (f != last && !(f >> 1 == last >> 1 && f < last))
    }

    /// An optimal solution of `state`, or [`Cancelled`] if `on_progress` asked to stop. The
    /// progress reported is the depth being searched and the nodes so far.
    pub fn solve(
        &self,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, Cancelled> {
        let root = self.node(state);
        let mut total = 0u64;
        for depth in u32::from(self.bound(&root, 0))..=GODS_NUMBER {
            if on_progress(Progress {
                depth,
                nodes: total,
            })
            .is_break()
            {
                return Err(Cancelled);
            }
            let mut check = |nodes: u64| {
                total += nodes;
                on_progress(Progress {
                    depth,
                    nodes: total,
                })
                .is_break()
            };
            let mut search = Search::new(self, state, &[], &mut check);
            let found = search.dfs(root, depth, u8::MAX);
            let (path, stopped, rest) = (search.path, search.stopped, search.nodes);
            total += rest;
            if found {
                // The final count, for whoever measures.
                let _ = on_progress(Progress {
                    depth,
                    nodes: total,
                });
                return Ok(self.turns(&path));
            }
            if stopped {
                return Err(Cancelled);
            }
        }
        unreachable!("every state is solved within God's number")
    }

    /// The turns of a path of move indices.
    fn turns(&self, path: &[u8]) -> Vec<Turn> {
        path.iter()
            .map(|&m| self.moves[m as usize].clone())
            .collect()
    }

    /// [`Self::solve`] on `threads` threads. Each depth is split into its two-move beginnings,
    /// which the threads take in turn; the answer is the first solution in that order, so it does
    /// not depend on the threads' timing and is the one [`Self::solve`] finds. The calling thread
    /// reports progress and passes a cancel on; it does not search.
    #[cfg(feature = "threads")]
    pub fn solve_parallel(
        &self,
        state: &State,
        threads: usize,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, Cancelled> {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
        use std::time::Duration;

        let root = self.node(state);
        let start = u32::from(self.bound(&root, 0));
        // Shallow depths are quicker searched than split.
        if start <= 3 || threads <= 1 {
            return self.solve(state, on_progress);
        }
        let mut prefixes: Vec<([u8; 2], Node)> = Vec::new();
        for m1 in 0..MOVES {
            let n1 = self.step(&root, m1);
            for m2 in (0..MOVES).filter(|&m2| self.allowed(self.face[m1], m2)) {
                prefixes.push(([m1 as u8, m2 as u8], self.step(&n1, m2)));
            }
        }
        let nodes = AtomicU64::new(0);
        let cancelled = AtomicBool::new(false);
        for depth in start..=GODS_NUMBER {
            if on_progress(Progress {
                depth,
                nodes: nodes.load(Ordering::Relaxed),
            })
            .is_break()
            {
                return Err(Cancelled);
            }
            let next = AtomicUsize::new(0);
            // The lowest prefix found to have a solution, and that solution.
            let first = AtomicUsize::new(usize::MAX);
            let found: Mutex<Option<(usize, Vec<u8>)>> = Mutex::new(None);
            let running = AtomicUsize::new(threads);
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| {
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            if i >= prefixes.len()
                                || i > first.load(Ordering::Relaxed)
                                || cancelled.load(Ordering::Relaxed)
                            {
                                break;
                            }
                            let (prefix, node) = &prefixes[i];
                            let left = depth - 2;
                            if u32::from(self.bound(node, left as u8)) > left {
                                continue;
                            }
                            let mut check = |n: u64| {
                                nodes.fetch_add(n, Ordering::Relaxed);
                                cancelled.load(Ordering::Relaxed)
                                    || first.load(Ordering::Relaxed) < i
                            };
                            let mut search = Search::new(self, state, prefix, &mut check);
                            let hit = search.dfs(*node, left, self.face[prefix[1] as usize]);
                            nodes.fetch_add(search.nodes, Ordering::Relaxed);
                            if hit {
                                let path = search.path;
                                let mut slot = found.lock().expect("no thread panicked");
                                if slot.as_ref().is_none_or(|(j, _)| i < *j) {
                                    *slot = Some((i, path));
                                }
                                first.fetch_min(i, Ordering::Relaxed);
                            }
                        }
                        running.fetch_sub(1, Ordering::Release);
                    });
                }
                // Report progress and pass a cancel on until every thread is done.
                while running.load(Ordering::Acquire) > 0 {
                    std::thread::sleep(Duration::from_millis(50));
                    if on_progress(Progress {
                        depth,
                        nodes: nodes.load(Ordering::Relaxed),
                    })
                    .is_break()
                    {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                }
            });
            if cancelled.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            if let Some((_, path)) = found.into_inner().expect("no thread panicked") {
                let _ = on_progress(Progress {
                    depth,
                    nodes: nodes.load(Ordering::Relaxed),
                });
                return Ok(self.turns(&path));
            }
        }
        unreachable!("every state is solved within God's number")
    }

    /// Streams the tables to `out`: a header (what they are, the layout, the strength, the class
    /// count, then a checksum), then the phase-1 table and the corner table. The small tables are
    /// rebuilt when read. The checksum covers the tables, so it is written last, at the end.
    pub fn write_to(&self, out: &mut dyn Write) -> std::io::Result<()> {
        out.write_all(MAGIC)?;
        out.write_all(&FORMAT.to_le_bytes())?;
        out.write_all(&self.strength.code().to_le_bytes())?;
        out.write_all(&(self.class_rep.len() as u32).to_le_bytes())?;
        let mut sum = FNV_START;
        self.phase1.write(out, &mut sum)?;
        self.corners.write(out, &mut sum)?;
        out.write_all(&sum.to_le_bytes())
    }

    /// The tables as one vector of bytes, as [`Self::write_to`] streams them: for the standard
    /// strength, whose 115 MB fit anywhere.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_to(&mut out)
            .expect("writing to memory does not fail");
        out
    }

    /// The tables from [`Self::write_to`], for `puzzle`. Refused if they are not exactly what this
    /// engine would build: another format, strength or class count, a size or checksum that
    /// differs.
    pub fn read_from(
        puzzle: &CompiledPuzzle,
        parts: CubeParts,
        strength: Strength,
        input: &mut dyn Read,
    ) -> Result<Self, String> {
        let mut header = [0u8; 20];
        input
            .read_exact(&mut header)
            .map_err(|_| "not the optimal solver's tables".to_owned())?;
        if &header[..8] != MAGIC {
            return Err("not the optimal solver's tables".into());
        }
        let word =
            |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().expect("four bytes"));
        if word(8) != FORMAT {
            return Err(format!(
                "tables of format {}, this engine reads {FORMAT}",
                word(8)
            ));
        }
        if word(12) != strength.code() {
            return Err("the tables are of another strength".into());
        }
        let mut o = Self::skeleton(puzzle, parts, strength)?;
        if word(16) as usize != o.class_rep.len() {
            return Err("the tables were built for other symmetry classes".into());
        }
        let mut sum = FNV_START;
        o.phase1 = Nibbles::read(o.class_rep.len() * TWISTS, input, &mut sum)?;
        o.corners = Nibbles::read(CORNER_PERMS * TWISTS, input, &mut sum)?;
        let mut stored = [0u8; 8];
        input
            .read_exact(&mut stored)
            .map_err(|_| "the tables end early".to_owned())?;
        if stored != sum.to_le_bytes() {
            return Err("the tables' checksum does not match".into());
        }
        let mut rest = [0u8; 1];
        if input.read(&mut rest).map_err(|e| e.to_string())? != 0 {
            return Err("the tables have the wrong size".into());
        }
        Ok(o)
    }

    /// [`Self::read_from`] from bytes in memory.
    pub fn from_bytes(
        puzzle: &CompiledPuzzle,
        parts: CubeParts,
        strength: Strength,
        bytes: &[u8],
    ) -> Result<Self, String> {
        Self::read_from(puzzle, parts, strength, &mut &bytes[..])
    }
}

/// `r⁻¹ · x · r` on the corners and edges: the state `x` seen after the rotation `r`. Applying
/// `r`'s inverse to solved, then `x` as a transform, then `r`.
fn conjugate(corners: &OrbitState, edges: &OrbitState, r: &Rotation) -> (OrbitState, OrbitState) {
    let mut c = OrbitState::solved(8);
    let mut e = OrbitState::solved(12);
    for (bc, be) in r.backward.iter().rev() {
        c.apply(bc, 3);
        e.apply(be, 2);
    }
    c.apply(&transform_of(corners), 3);
    e.apply(&transform_of(edges), 2);
    for (fc, fe) in &r.forward {
        c.apply(fc, 3);
        e.apply(fe, 2);
    }
    (c, e)
}

/// One depth-first search of the IDA\* in progress.
struct Search<'a> {
    optimal: &'a Optimal,
    state: &'a State,
    /// The moves from the state to the node being searched, any prefix included.
    path: Vec<u8>,
    /// Nodes since `check` was last told.
    nodes: u64,
    /// Told the nodes searched every [`NODES_PER_REPORT`]; answers whether to stop.
    check: &'a mut dyn FnMut(u64) -> bool,
    /// Whether `check` said to stop.
    stopped: bool,
}

impl<'a> Search<'a> {
    /// A search from `state`, its path starting with `prefix`.
    fn new(
        optimal: &'a Optimal,
        state: &'a State,
        prefix: &[u8],
        check: &'a mut dyn FnMut(u64) -> bool,
    ) -> Self {
        let mut path = Vec::with_capacity(GODS_NUMBER as usize);
        path.extend_from_slice(prefix);
        Self {
            optimal,
            state,
            path,
            nodes: 0,
            check,
            stopped: false,
        }
    }

    /// Searches below `node` for a solution of exactly `left` more moves. At the end, with every
    /// bound zero, the corners and every edge's slice and flip are home in all three frames; the
    /// edges' order is checked on the state itself.
    fn dfs(&mut self, node: Node, left: u32, last: u8) -> bool {
        self.nodes += 1;
        if self.nodes >= NODES_PER_REPORT {
            self.stopped |= (self.check)(self.nodes);
            self.nodes = 0;
        }
        if self.stopped {
            return false;
        }
        let o = self.optimal;
        if left == 0 {
            // The state itself decides; its inverse's bounds would only repeat the answer.
            return o.own_bound(&node, 0) == 0 && self.solves();
        }
        for m in 0..MOVES {
            if !o.allowed(last, m) {
                continue;
            }
            let Some(next) = o.child(&node, m, (left - 1) as u8) else {
                continue;
            };
            self.path.push(m as u8);
            if self.dfs(next, left - 1, o.face[m]) {
                return true;
            }
            self.path.pop();
        }
        false
    }

    /// Whether the path so far solves the corners and edges of the state.
    fn solves(&self) -> bool {
        let o = self.optimal;
        let mut corners = self.state.orbits[o.parts.corners].clone();
        let mut edges = self.state.orbits[o.parts.edges].clone();
        for &m in &self.path {
            let (c, e) = &o.effects[m as usize];
            corners.apply(c, 3);
            edges.apply(e, 2);
        }
        let solved = |orbit: &OrbitState| {
            orbit
                .pieces
                .iter()
                .enumerate()
                .all(|(i, &p)| p as usize == i)
                && orbit.orientations.iter().all(|&x| x == 0)
        };
        solved(&corners) && solved(&edges)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::notation::{apply, invert as undo};
    use crate::scramble::scramble;
    use crate::solve::three_by_three_parts;

    /// The compiled 3×3×3 and the solver's small tables (not the two distance tables).
    fn skeleton() -> (CompiledPuzzle, Optimal) {
        skeleton_of(Strength::Standard)
    }

    /// The same, of the given strength.
    fn skeleton_of(strength: Strength) -> (CompiledPuzzle, Optimal) {
        let p = compile(&cube(3).unwrap()).unwrap();
        let parts = three_by_three_parts(&p).unwrap();
        let o = Optimal::skeleton(&p, parts, strength).unwrap();
        (p, o)
    }

    /// The state a seeded scramble of `length` random moves reaches.
    fn scrambled(p: &CompiledPuzzle, seed: u64, length: u32) -> State {
        let mut s = State::solved(p);
        apply(p, &mut s, &scramble(p, seed, length));
        s
    }

    /// A state's corners and edges as arrays: pieces and twists, pieces and flips.
    fn arrays(state: &State, c: usize, e: usize) -> Arrays {
        let (co, eo) = (&state.orbits[c], &state.orbits[e]);
        (
            std::array::from_fn(|i| co.pieces[i] as u8),
            std::array::from_fn(|i| co.orientations[i]),
            std::array::from_fn(|i| eo.pieces[i] as u8),
            std::array::from_fn(|i| eo.orientations[i]),
        )
    }

    #[test]
    #[ignore = "conjugates every flip × slice coordinate sixteen times: run in release"]
    fn the_reflection_is_its_own_inverse_and_swaps_turns_for_turns() {
        let (p, o) = skeleton();
        let other = (o.parts.ud_axis + 1) % 3;
        let (mirror, map) = o.mirror(&p, other).unwrap();
        assert!(mirror.then(&mirror).is_identity());
        assert!(!mirror.is_identity());
        for m in 0..MOVES {
            assert_eq!(map[map[m] as usize] as usize, m, "move {m}");
            // About the axis the plane is across, a turn keeps its sense about the axis and moves
            // to the mirrored layer (R becomes L'); about the two in the plane, it keeps its layer
            // and turns the other way (U becomes U').
            let (a, b) = (&o.moves[m], &o.moves[map[m] as usize]);
            assert_eq!(a.axis, b.axis, "move {m}");
            if a.axis == other {
                assert_eq!(a.amount, b.amount, "move {m}");
                assert_ne!(a.layers, b.layers, "move {m}");
            } else {
                assert_eq!((a.amount + b.amount) % 4, 0, "move {m}");
                assert_eq!(a.layers, b.layers, "move {m}");
            }
        }
    }

    #[test]
    #[ignore = "conjugates every flip × slice coordinate sixteen times: run in release"]
    fn reflecting_a_state_is_making_the_reflected_moves() {
        // The reflection's arrays must be what making each move's reflection does: the oracle a
        // reflection has instead of the turns a rotation is made of.
        let (p, o) = skeleton();
        let other = (o.parts.ud_axis + 1) % 3;
        let (mirror, map) = o.mirror(&p, other).unwrap();
        let (c, e) = (o.parts.corners, o.parts.edges);
        let mut seed = 12_345u64;
        for _ in 0..30 {
            let (mut here, mut there) = (State::solved(&p), State::solved(&p));
            for _ in 0..25 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let m = (seed >> 33) as usize % MOVES;
                for (state, k) in [(&mut here, m), (&mut there, map[m] as usize)] {
                    let t = &o.moves[k];
                    state.apply_turn(&p, t.axis, t.layers.clone(), t.amount);
                }
            }
            let (cp, ct, ep, ef) = arrays(&here, c, e);
            let (cp2, ct2) = mirror.corners(&cp, &ct);
            let (ep2, ef2) = mirror.edges(&ep, &ef);
            assert_eq!((cp2, ct2, ep2, ef2), arrays(&there, c, e));
        }
    }

    #[test]
    #[ignore = "conjugates every flip × slice coordinate sixteen times: run in release"]
    fn composing_conjugations_is_conjugating_twice() {
        let (p, o) = skeleton();
        let (c, e) = (o.parts.corners, o.parts.edges);
        for seed in 0..10 {
            let (cp, ct, ep, ef) = arrays(&scrambled(&p, seed, 25), c, e);
            for a in &o.sym_conj {
                for b in &o.sym_conj {
                    let ab = a.then(b);
                    let (cp1, ct1) = a.corners(&cp, &ct);
                    let (ep1, ef1) = a.edges(&ep, &ef);
                    assert_eq!(ab.corners(&cp, &ct), b.corners(&cp1, &ct1));
                    assert_eq!(ab.edges(&ep, &ef), b.edges(&ep1, &ef1));
                }
            }
        }
    }

    #[test]
    fn the_inverse_carried_is_the_scramble_undone() {
        // The dual lookup is sound only if what the node carries as the inverse is the state the
        // scramble undone reaches, in every frame.
        let (p, o) = skeleton();
        for seed in 0..20 {
            let moves = scramble(&p, seed, 25);
            let mut state = State::solved(&p);
            apply(&p, &mut state, &moves);
            let mut back = State::solved(&p);
            apply(&p, &mut back, &undo(&p, &moves));
            let (node, read) = (o.node(&state), o.node(&back));
            for f in 0..FRAMES {
                assert_eq!(
                    o.dual_frame(&node.inverse[f]),
                    read.frames[f],
                    "seed {seed} frame {f}"
                );
            }
            assert_eq!(
                rank_permutation(&node.inverse[0].corners) as u16,
                read.corners,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn nibbles_keep_what_is_set_first() {
        let n = Nibbles::new(5);
        for (i, v) in [3, 0, 14, 7, 9].into_iter().enumerate() {
            assert!(n.set_if_unset(i, v));
        }
        assert!(!n.set_if_unset(2, 1));
        assert_eq!(
            (0..5).map(|i| n.get(i)).collect::<Vec<_>>(),
            [3, 0, 14, 7, 9]
        );
        assert_eq!(n.distribution().iter().sum::<u64>(), 5);
    }

    #[test]
    fn conjugating_by_arrays_is_conjugating_by_turns() {
        // The fast conjugation the classes are made with must agree with applying the rotation's
        // turns, the state, and the turns undone.
        let (p, o) = skeleton();
        let (c, e) = (o.parts.corners, o.parts.edges);
        for seed in 0..20 {
            let state = scrambled(&p, seed, 25);
            let corners = &state.orbits[c];
            let edges = &state.orbits[e];
            let cp: [u8; 8] = std::array::from_fn(|i| corners.pieces[i] as u8);
            let ct: [u8; 8] = std::array::from_fn(|i| corners.orientations[i]);
            let ep: [u8; 12] = std::array::from_fn(|i| edges.pieces[i] as u8);
            let ef: [u8; 12] = std::array::from_fn(|i| edges.orientations[i]);
            for r in o.syms.iter().chain(&o.frames) {
                let (c2, e2) = conjugate(corners, edges, r);
                let fast = Conj::of(r);
                let (cp2, ct2) = fast.corners(&cp, &ct);
                let (ep2, ef2) = fast.edges(&ep, &ef);
                assert_eq!(cp2.map(u16::from).to_vec(), c2.pieces, "seed {seed}");
                assert_eq!(ct2.to_vec(), c2.orientations, "seed {seed}");
                assert_eq!(ep2.map(u16::from).to_vec(), e2.pieces, "seed {seed}");
                assert_eq!(ef2.to_vec(), e2.orientations, "seed {seed}");
            }
        }
    }

    #[test]
    fn the_strong_slice_coordinate_reads_back_what_it_says() {
        // Every one of the 11 880: the slice edges placed as it says read back as it.
        let p = compile(&cube(3).unwrap()).unwrap();
        let parts = three_by_three_parts(&p).unwrap();
        let mut o = Optimal::skeleton(&p, parts, Strength::Standard).unwrap();
        o.slices = Strength::Strong.slices();
        let mut at = [0u8; 12];
        for coord in 0..o.slices {
            o.slice_pieces(coord, &mut at);
            assert_eq!(o.slice_of_pieces(&at) as usize, coord);
        }
    }

    #[test]
    #[ignore = "conjugates every flip × slice coordinate sixteen times: run in release"]
    fn every_frame_follows_the_state_move_by_move() {
        // The coordinates the search carries, moved by the relabelled moves, must be those read off
        // the state itself after the same move.
        let (p, o) = skeleton();
        for seed in 0..20 {
            let state = scrambled(&p, seed, 25);
            let node = o.node(&state);
            for m in 0..MOVES {
                let mut after = state.clone();
                after.apply_turn(
                    &p,
                    o.moves[m].axis,
                    o.moves[m].layers.clone(),
                    o.moves[m].amount,
                );
                let read = o.node(&after);
                let stepped = o.step(&node, m);
                assert_eq!(stepped.frames, read.frames, "seed {seed} move {m}");
                assert_eq!(stepped.corners, read.corners, "seed {seed} move {m}");
                assert_eq!(stepped.inverse, read.inverse, "seed {seed} move {m}");
            }
        }
    }

    #[test]
    #[ignore = "conjugates every flip × slice coordinate sixteen times: run in release"]
    fn a_state_and_its_symmetric_images_share_a_table_entry() {
        // Folding by symmetry is right only if every image of a state under the sixteen symmetries
        // lands on the same entry; that checks the classes, the symmetry each coordinate gets, and
        // the twist conjugation together (which must not depend on where the corners are).
        let (p, o) = skeleton();
        let (c, e) = (o.parts.corners, o.parts.edges);
        for seed in 0..50 {
            let state = scrambled(&p, seed, 25);
            let here = o.node(&state).frames[0];
            let (cp, ct, ep, ef) = arrays(&state, c, e);
            for (s, sym) in o.sym_conj.iter().enumerate() {
                let (_, ct2) = sym.corners(&cp, &ct);
                let (ep2, ef2) = sym.edges(&ep, &ef);
                let image = Phase1 {
                    twist: encode_orientation(&ct2, 3) as u16,
                    flip: encode_orientation(&ef2, 2) as u16,
                    slice: o.slice_of_array(&ep2),
                };
                assert_eq!(
                    o.phase1_index(image),
                    o.phase1_index(here),
                    "seed {seed} symmetry {s}"
                );
            }
        }
    }

    #[test]
    #[ignore = "conjugates 24 million coordinates sixteen times: run in release"]
    fn the_strong_table_folds_by_the_same_symmetries() {
        // The symmetric images of a state share an entry of the strong table too.
        let (p, o) = skeleton_of(Strength::Strong);
        let (c, e) = (o.parts.corners, o.parts.edges);
        for seed in 0..30 {
            let state = scrambled(&p, seed, 25);
            let here = o.node(&state).frames[0];
            let (cp, ct, ep, ef) = arrays(&state, c, e);
            for (s, sym) in o.sym_conj.iter().enumerate() {
                let (_, ct2) = sym.corners(&cp, &ct);
                let (ep2, ef2) = sym.edges(&ep, &ef);
                let image = Phase1 {
                    twist: encode_orientation(&ct2, 3) as u16,
                    flip: encode_orientation(&ef2, 2) as u16,
                    slice: o.slice_of_array(&ep2),
                };
                assert_eq!(
                    o.phase1_index(image),
                    o.phase1_index(here),
                    "seed {seed} symmetry {s}"
                );
            }
        }
    }

    #[test]
    #[ignore = "conjugates every flip × slice coordinate sixteen times: run in release"]
    fn the_sixteen_symmetries_fold_flip_and_slice_into_kociembas_classes() {
        // Kociemba's FlipUDSlice coordinate under the same sixteen symmetries has 64 430 classes.
        let (_, o) = skeleton();
        assert_eq!(o.classes(), 64_430);
    }

    #[test]
    #[ignore = "conjugates every flip × slice coordinate sixteen times: run in release"]
    fn bytes_from_another_engine_are_refused() {
        let (p, o) = skeleton();
        let parts = o.parts;
        let standard = Strength::Standard;
        assert!(Optimal::from_bytes(&p, parts, standard, b"not tables").is_err());
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&(FORMAT + 1).to_le_bytes());
        bytes.extend_from_slice(&[0; 12]);
        let err = Optimal::from_bytes(&p, parts, standard, &bytes).unwrap_err();
        assert!(err.contains("format"), "{err}");
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&FORMAT.to_le_bytes());
        bytes.extend_from_slice(&Strength::Strong.code().to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        let err = Optimal::from_bytes(&p, parts, standard, &bytes).unwrap_err();
        assert!(err.contains("strength"), "{err}");
    }
}
