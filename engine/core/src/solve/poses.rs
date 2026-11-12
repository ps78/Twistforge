//! Optimal solutions for small jamming puzzles (bandaged cubes, the smallest cuboids) from a
//! complete distance table over their states.
//!
//! A jamming puzzle is no group, so neither the commutator solver nor the group tables apply.
//! But some are small: the owner's bandaged 3×3×3 has 1 108 800 states up to a turn of the whole
//! puzzle (docs/m4-plan.md, "Spike: the shape graph"). For those a breadth-first search from
//! solved over every state gives each its distance, and a solution follows by always taking a
//! turn to a state one closer.
//!
//! - **States are told apart by look**: which colour shows at each place a sticker can be, plus
//!   where the pieces without stickers lie. A centre spun in place, or the core turned, is the
//!   same state.
//! - **Up to a turn of the whole puzzle**: a state is first turned so that a reference piece has
//!   the least pose the puzzle's *frame symmetries* allow (the rotations that carry its axes and
//!   cuts onto themselves: all 24 for a cube, 8 for a 2×2×3). So each state is stored once, not
//!   once per orientation.
//! - **Which turns are possible is worked out once per shape**: it depends only on where the
//!   pieces are, which faces carry stickers and which are fused, never on the colours (the
//!   spike's finding). So the search asks the engine's full rules ([`PoseState::turn`]) once per
//!   shape and reuses the answer for every state of that shape, which is what makes it fast
//!   enough. The solution itself is made with the full rules, turn by turn, and checked by look
//!   before it is returned.
//!
//! Every block of layers short of a whole axis is one move, by any amount: for a bandaged
//! 3×3×3 that is the slice-turn metric. Outer layers are tried first, so a solution prefers them
//! among moves of equal worth.

use std::collections::HashMap;
use std::ops::ControlFlow;

use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::geometry::POINT_TOLERANCE;
use crate::jam::{Jamming, Matrix, PoseState};
use crate::notation::Turn;

use super::SolveError;

/// The most states a table may hold. Past this the puzzle is too big for one, and the search
/// stops with the method unavailable.
pub const MAX_POSE_STATES: usize = 3_000_000;

/// How often, in states found, the search reports progress (and may be cancelled).
const REPORT_EVERY: usize = 1 << 16;

/// No colour: a place where no sticker is.
const BLANK: u32 = u32::MAX;

/// Which blocks of layers are moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Blocks {
    /// Every block short of a whole axis; where turning the whole axis is a frame symmetry, only
    /// the smaller of a block and the rest of the axis (the table works up to a turn of the
    /// whole puzzle, where the two are one state).
    UpToRotation,
    /// Every single layer and every block from an end of its axis, short of the whole axis: the
    /// turns a hand makes, a widened one included. Searches in a fixed frame use these; middle
    /// blocks of several layers would multiply the moves on a big puzzle for little gain.
    FixedFrame,
}

/// What both jamming solvers need: the moves, the frame symmetries, where each piece lies in
/// each pose, and what each move turns. Built once per puzzle.
pub(crate) struct Model {
    /// Every move, outer layers first.
    pub(crate) turns: Vec<Turn>,
    /// The poses that are frame symmetries, the identity first.
    pub(crate) frame: Vec<u8>,
    /// Per piece and pose (flattened), its placement: the same id exactly when two pieces, in
    /// their poses, take the same cell with stickers and bare faces in the same places.
    pub(crate) placement: Vec<u32>,
    /// The fused groups, and every other piece alone: what moves as one.
    pub(crate) units: Vec<Vec<usize>>,
    /// Per unit, whether some piece of it has a sticker: what [`Model::visible_shape`] counts.
    seen: Vec<bool>,
    /// The poses per piece: the stride of the flattened tables.
    pub(crate) pose_count: usize,
    /// Per move, then piece and pose (flattened), whether the piece lies wholly inside the
    /// move's block: what the move turns, once it is possible.
    inside: Vec<bool>,
    /// Per move, the pose it turns the pieces inside its block by.
    rotation: Vec<u8>,
}

/// A complete distance table over a jamming puzzle's states.
pub struct PoseTable {
    /// The moves and what they turn.
    model: Model,
    /// The piece whose pose fixes the whole-puzzle turn a state is seen in.
    reference: usize,
    /// Per sticker and pose (flattened), the place it is then at.
    place_of: Vec<u32>,
    /// Per sticker, its colour.
    colour_of: Vec<u32>,
    /// How many places there are.
    places: usize,
    /// The pieces without stickers: only where they lie shows, not which is which.
    hidden: Vec<usize>,
    /// Each state's distance from solved, by its key.
    distances: HashMap<u64, u8>,
    /// Whether the table's distances are the shortest to *looking* solved: true when every turn
    /// of the whole puzzle is a frame symmetry, so every state that looks solved is the one
    /// stored as solved.
    pub optimal: bool,
}

/// `m · v`.
pub(crate) fn apply(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// A point as a hash key: far finer than any two places, far coarser than rounding.
pub(crate) fn quantise(v: [f64; 3]) -> [i64; 3] {
    v.map(|c| (c * 1e6).round() as i64)
}

/// A word list's 64-bit hash, the same on every platform (the table is built in the browser and
/// in the service alike). A multiply-and-rotate mix with a final avalanche: far cheaper than
/// SipHash, which matters at twenty million keys a table, and good enough for keys that are
/// only ever compared with each other. A collision could only make a solution fail its check
/// by look, never pass a wrong one.
pub(crate) fn hash(words: &[u32]) -> u64 {
    let mut h: u64 = 0x243f_6a88_85a3_08d3;
    for &w in words {
        h = (h ^ u64::from(w))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^ (h >> 33)
}

/// The poses that carry every axis, with its order and cuts, onto an axis of the puzzle: the
/// turns of the whole puzzle after which it is still held the same way.
fn frame_symmetries(puzzle: &CompiledPuzzle, jam: &Jamming) -> Vec<u8> {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    (0..jam.poses.len() as u8)
        .filter(|&g| {
            let m = &jam.poses[g as usize];
            puzzle.axes.iter().all(|a| {
                let d = apply(m, [a.direction.x, a.direction.y, a.direction.z]);
                puzzle.axes.iter().any(|b| {
                    let along = d[0] * b.direction.x + d[1] * b.direction.y + d[2] * b.direction.z;
                    if a.order != b.order || a.cuts.len() != b.cuts.len() {
                        return false;
                    }
                    if close(along, 1.0) {
                        a.cuts.iter().zip(&b.cuts).all(|(&x, &y)| close(x, y))
                    } else if close(along, -1.0) {
                        a.cuts
                            .iter()
                            .zip(b.cuts.iter().rev())
                            .all(|(&x, &y)| close(x, -y))
                    } else {
                        false
                    }
                })
            })
        })
        .collect()
}

/// Every move, by [`Blocks`], by each amount. Single outer layers come first, then single inner
/// layers, then wider blocks, so that a solution picks the plainest move among those that are as
/// good.
///
/// With [`Blocks::UpToRotation`], where a turn of the whole axis is a frame symmetry (every axis
/// of a cube), a block and the rest of the axis beyond it reach the same state up to a turn of
/// the whole puzzle, which is all the table tells apart. Then only the smaller of the two is a
/// move (`R` rather than `Lw'`; of two halves, the one from the tip), which nearly halves the
/// search.
fn all_turns(puzzle: &CompiledPuzzle, jam: &Jamming, frame: &[u8], blocks: Blocks) -> Vec<Turn> {
    let mut turns: Vec<(u8, Turn)> = Vec::new();
    for (axis, a) in puzzle.axes.iter().enumerate() {
        let last = a.layer_count() - 1;
        let whole_is_symmetry = frame.contains(&jam.steps[axis]);
        for low in 0..=last {
            for high in low..=last {
                if low == 0 && high == last {
                    continue;
                }
                let from_an_end = low == 0 || high == last;
                match blocks {
                    Blocks::UpToRotation if whole_is_symmetry && from_an_end => {
                        // The rest of the axis is `0..low` or `high + 1..=last`.
                        let size = high - low + 1;
                        let rest = last + 1 - size;
                        if size > rest || (size == rest && low > 0) {
                            continue;
                        }
                    }
                    Blocks::FixedFrame if low != high && !from_an_end => continue,
                    _ => {}
                }
                let rank = match (low == high, from_an_end) {
                    (true, true) => 0,
                    (true, false) => 1,
                    _ => 2,
                };
                for amount in 1..a.order {
                    turns.push((
                        rank,
                        Turn {
                            axis,
                            layers: low..=high,
                            amount,
                        },
                    ));
                }
            }
        }
    }
    turns.sort_by_key(|(rank, _)| *rank);
    turns.into_iter().map(|(_, t)| t).collect()
}

impl Model {
    /// Works out the moves, the frame symmetries, the placements and what each move turns.
    pub(crate) fn new(puzzle: &CompiledPuzzle, jam: &Jamming, blocks: Blocks) -> Self {
        let pose_count = jam.poses.len();

        type Face = ([i64; 3], [i64; 3], bool);
        let mut ids: HashMap<Vec<Face>, u32> = HashMap::new();
        let mut placement = Vec::with_capacity(puzzle.pieces.len() * pose_count);
        for piece in &puzzle.pieces {
            for m in &jam.poses {
                let mut faces: Vec<Face> = piece
                    .cell
                    .iter()
                    .map(|f| {
                        let c = f.polygon.centroid();
                        let n = f.plane.normal;
                        (
                            quantise(apply(m, [c.x, c.y, c.z])),
                            quantise(apply(m, [n.x, n.y, n.z])),
                            f.sticker.is_some(),
                        )
                    })
                    .collect();
                faces.sort_unstable();
                let next = ids.len() as u32;
                placement.push(*ids.entry(faces).or_insert(next));
            }
        }

        let mut fused = vec![false; puzzle.pieces.len()];
        let mut units = jam.bandages.clone();
        for &p in jam.bandages.iter().flatten() {
            fused[p] = true;
        }
        units.extend(
            (0..puzzle.pieces.len())
                .filter(|&p| !fused[p])
                .map(|p| vec![p]),
        );

        let seen = units
            .iter()
            .map(|u| u.iter().any(|&p| !puzzle.pieces[p].stickers.is_empty()))
            .collect();
        let frame = frame_symmetries(puzzle, jam);
        let turns = all_turns(puzzle, jam, &frame, blocks);
        let mut inside = Vec::with_capacity(turns.len() * puzzle.pieces.len() * pose_count);
        let mut rotation = Vec::with_capacity(turns.len());
        for t in &turns {
            let axis = &puzzle.axes[t.axis];
            let (low, high) = (*t.layers.start(), *t.layers.end());
            let top = (low > 0).then(|| axis.cuts[low - 1]);
            let bottom = (high < axis.cuts.len()).then(|| axis.cuts[high]);
            for piece in 0..puzzle.pieces.len() {
                for pose in 0..pose_count as u8 {
                    let (l, h) = jam.extent(piece, pose, t.axis);
                    inside.push(
                        top.is_none_or(|c| h <= c + POINT_TOLERANCE)
                            && bottom.is_none_or(|c| l >= c - POINT_TOLERANCE),
                    );
                }
            }
            rotation.push(jam.turn_pose(t.axis, t.amount % axis.order));
        }
        Self {
            turns,
            frame,
            placement,
            units,
            seen,
            pose_count,
            inside,
            rotation,
        }
    }

    /// A piece's placement in a pose.
    pub(crate) fn placement_of(&self, piece: usize, pose: u8) -> u32 {
        self.placement[piece * self.pose_count + pose as usize]
    }

    /// A state's shape: where each fused group and free piece lies, without saying which is
    /// which. Which turns are possible depends on this alone. `codes` is scratch space.
    pub(crate) fn shape(&self, poses: &[u8], codes: &mut Vec<u64>) -> u64 {
        self.shape_of(poses, codes, false)
    }

    /// The shape of the pieces that show, leaving out those wholly inside, which no one sees: a
    /// 3×3×9's core can lie across the thin layers once a slice has turned it, and the free
    /// turns, which carry it only with the slices, cannot tell. Whether a state of the home
    /// shape that shows looks solved does not depend on them ([`crate::jam::Jamming::looks_solved`]), though
    /// which turns are possible may; every turn is made with the full rules all the same.
    pub(crate) fn visible_shape(&self, poses: &[u8], codes: &mut Vec<u64>) -> u64 {
        self.shape_of(poses, codes, true)
    }

    /// [`Model::shape`], or with `visible_only` [`Model::visible_shape`].
    fn shape_of(&self, poses: &[u8], codes: &mut Vec<u64>, visible_only: bool) -> u64 {
        codes.clear();
        let mut members: Vec<u32> = Vec::new();
        for (u, _) in self
            .units
            .iter()
            .zip(&self.seen)
            .filter(|&(_, &seen)| seen || !visible_only)
        {
            members.clear();
            members.extend(u.iter().map(|&p| self.placement_of(p, poses[p])));
            members.sort_unstable();
            codes.push(hash(&members));
        }
        codes.sort_unstable();
        let words: Vec<u32> = codes
            .iter()
            .flat_map(|&c| [c as u32, (c >> 32) as u32])
            .collect();
        hash(&words)
    }

    /// Which moves are possible from `poses`, by the engine's full rules. The same for every
    /// state of one shape, so callers keep the answer per shape.
    pub(crate) fn legal(&self, puzzle: &CompiledPuzzle, poses: &[u8]) -> Vec<bool> {
        self.turns
            .iter()
            .map(|t| {
                let mut s = PoseState {
                    poses: poses.to_vec(),
                };
                s.turn(puzzle, t).is_ok()
            })
            .collect()
    }

    /// Makes move `t` on `poses` into `out`. It must be possible (see [`Self::legal`]): no rule
    /// is checked here, which is what makes it cheap. Every piece inside the move's block gains
    /// its rotation.
    pub(crate) fn apply_into(&self, jam: &Jamming, t: usize, poses: &[u8], out: &mut Vec<u8>) {
        let per_turn = poses.len() * self.pose_count;
        let row = &jam.compose[self.rotation[t] as usize];
        let inside = &self.inside[t * per_turn..(t + 1) * per_turn];
        out.clear();
        out.extend(poses.iter().enumerate().map(|(p, &q)| {
            if inside[p * self.pose_count + q as usize] {
                row[q as usize]
            } else {
                q
            }
        }));
    }

    /// The move that undoes move `t`: the same block turned back.
    pub(crate) fn inverse_of(&self, puzzle: &CompiledPuzzle, t: usize) -> usize {
        let turn = &self.turns[t];
        let order = puzzle.axes[turn.axis].order;
        let back = Turn {
            axis: turn.axis,
            layers: turn.layers.clone(),
            amount: order - turn.amount % order,
        };
        self.turns
            .iter()
            .position(|u| *u == back)
            .expect("every block is a move by every amount")
    }
}

impl PoseTable {
    /// Searches every state from solved and keeps each one's distance. Unavailable when there
    /// are more than [`MAX_POSE_STATES`].
    pub fn build(
        puzzle: &CompiledPuzzle,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Self, SolveError> {
        let jam = puzzle
            .jamming
            .as_ref()
            .ok_or_else(|| SolveError::Unavailable("not a jamming puzzle".into()))?;
        let mut table = Self::prepare(puzzle, jam);
        table.distances = table.search(puzzle, jam, on_progress)?;
        Ok(table)
    }

    /// Works out the moves, the frame symmetries and the tables that keys are made from.
    fn prepare(puzzle: &CompiledPuzzle, jam: &Jamming) -> Self {
        let pose_count = jam.poses.len();
        let mut places: HashMap<[i64; 3], u32> = HashMap::new();
        let mut place_of = Vec::with_capacity(puzzle.stickers.len() * pose_count);
        for s in &puzzle.stickers {
            for m in &jam.poses {
                let at = quantise(apply(m, [s.centroid.x, s.centroid.y, s.centroid.z]));
                let next = places.len() as u32;
                place_of.push(*places.entry(at).or_insert(next));
            }
        }
        let mut colours: Vec<&str> = Vec::new();
        let colour_of = puzzle
            .stickers
            .iter()
            .map(|s| {
                let c = puzzle.faces[s.face].colour.as_str();
                colours.iter().position(|&k| k == c).unwrap_or_else(|| {
                    colours.push(c);
                    colours.len() - 1
                }) as u32
            })
            .collect();
        let reference = (0..puzzle.pieces.len())
            .max_by_key(|&p| (puzzle.pieces[p].stickers.len(), std::cmp::Reverse(p)))
            .unwrap_or(0);
        let model = Model::new(puzzle, jam, Blocks::UpToRotation);
        Self {
            optimal: model.frame.len() == pose_count,
            model,
            reference,
            place_of,
            colour_of,
            places: places.len(),
            hidden: (0..puzzle.pieces.len())
                .filter(|&p| puzzle.pieces[p].stickers.is_empty())
                .collect(),
            distances: HashMap::new(),
        }
    }

    /// How many states the table holds.
    pub fn len(&self) -> usize {
        self.distances.len()
    }

    /// Whether the table holds no state (never, once built: solved is in it).
    pub fn is_empty(&self) -> bool {
        self.distances.is_empty()
    }

    /// The state turned as a whole, by a frame symmetry, so that the reference piece has the
    /// least pose it can: the same for every orientation of one state. Written into `out`.
    fn canonical_into(&self, jam: &Jamming, poses: &[u8], out: &mut Vec<u8>) {
        let p = poses[self.reference] as usize;
        let g = *self
            .model
            .frame
            .iter()
            .min_by_key(|&&g| jam.compose[g as usize][p])
            .expect("the identity is a frame symmetry");
        let row = &jam.compose[g as usize];
        out.clear();
        out.extend(poses.iter().map(|&q| row[q as usize]));
    }

    /// [`Self::canonical_into`], into a new list.
    fn canonical(&self, jam: &Jamming, poses: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(poses.len());
        self.canonical_into(jam, poses, &mut out);
        out
    }

    /// A state's key, by look: the colour at every place, then where the pieces without
    /// stickers lie. `words` is scratch space.
    fn key_with(&self, puzzle: &CompiledPuzzle, poses: &[u8], words: &mut Vec<u32>) -> u64 {
        let pose_count = self.model.pose_count;
        words.clear();
        words.resize(self.places, BLANK);
        for (s, sticker) in puzzle.stickers.iter().enumerate() {
            let at = self.place_of[s * pose_count + poses[sticker.piece] as usize];
            words[at as usize] = self.colour_of[s];
        }
        let start = words.len();
        words.extend(
            self.hidden
                .iter()
                .map(|&p| self.model.placement_of(p, poses[p])),
        );
        words[start..].sort_unstable();
        hash(words)
    }

    /// [`Self::key_with`], with scratch space of its own.
    fn key(&self, puzzle: &CompiledPuzzle, poses: &[u8]) -> u64 {
        self.key_with(puzzle, poses, &mut Vec::new())
    }

    /// The breadth-first search from solved, level by level: every state's distance, by key.
    fn search(
        &self,
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<HashMap<u64, u8>, SolveError> {
        let n = puzzle.pieces.len();
        let solved = self.canonical(jam, &PoseState::solved(puzzle).poses);
        let mut distances = HashMap::from([(self.key(puzzle, &solved), 0)]);
        let mut legal: HashMap<u64, Vec<bool>> = HashMap::new();
        let mut frontier = solved;
        let mut depth: u8 = 0;
        let mut next_report = REPORT_EVERY;
        let (mut codes, mut words) = (Vec::new(), Vec::new());
        let (mut child, mut turned) = (Vec::with_capacity(n), Vec::with_capacity(n));
        while !frontier.is_empty() {
            let mut next = Vec::new();
            for poses in frontier.chunks(n) {
                let possible = legal
                    .entry(self.model.shape(poses, &mut codes))
                    .or_insert_with(|| self.model.legal(puzzle, poses));
                for (t, _) in possible.iter().enumerate().filter(|&(_, &ok)| ok) {
                    self.model.apply_into(jam, t, poses, &mut turned);
                    self.canonical_into(jam, &turned, &mut child);
                    let key = self.key_with(puzzle, &child, &mut words);
                    if distances.contains_key(&key) {
                        continue;
                    }
                    distances.insert(key, depth + 1);
                    next.extend_from_slice(&child);
                    if distances.len() > MAX_POSE_STATES {
                        return Err(SolveError::Unavailable(format!(
                            "this puzzle has more than {MAX_POSE_STATES} states, too many for a \
                             table"
                        )));
                    }
                    if distances.len() >= next_report {
                        next_report += REPORT_EVERY;
                        let report = Progress {
                            depth: u32::from(depth) + 1,
                            nodes: distances.len() as u64,
                        };
                        if on_progress(report).is_break() {
                            return Err(SolveError::Cancelled);
                        }
                    }
                }
            }
            frontier = next;
            depth = depth
                .checked_add(1)
                .ok_or_else(|| SolveError::Unavailable("states too far from solved".into()))?;
        }
        Ok(distances)
    }

    /// A shortest solution for `state`, made turn by turn with the full rules: each step a turn
    /// to a state one closer to solved.
    pub fn solve(&self, puzzle: &CompiledPuzzle, state: &PoseState) -> Result<Vec<Turn>, String> {
        let jam = puzzle.jamming.as_ref().ok_or("not a jamming puzzle")?;
        let distance = |s: &PoseState| {
            self.distances
                .get(&self.key(puzzle, &self.canonical(jam, &s.poses)))
                .copied()
        };
        let mut now = state.clone();
        let mut left = distance(&now).ok_or("the state is not in the table")?;
        let mut turns = Vec::with_capacity(left as usize);
        while left > 0 {
            let (turn, next) = self
                .model
                .turns
                .iter()
                .find_map(|t| {
                    let mut next = now.clone();
                    next.turn(puzzle, t).ok()?;
                    (distance(&next) == Some(left - 1)).then(|| (t.clone(), next))
                })
                .ok_or("no turn brings the state closer to solved")?;
            turns.push(turn);
            now = next;
            left -= 1;
        }
        Ok(turns)
    }
}
