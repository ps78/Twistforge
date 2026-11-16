//! The free turns of a jamming puzzle: the turns nothing ever blocks, as an ordinary puzzle, and
//! the shape of a scrambled state solved in it.
//!
//! A search over shapes runs into dead ends on the bigger cuboids ([`super::shapes`]), yet the
//! shapes have more structure than a graph. On each of these puzzles some turns are possible in
//! every state: on a 4×4×6, every block of the short axes, and every block of the long one that
//! turns each cap together with the layer under it (the turns of a 4×4×4, the caps riding
//! along); on a cube-shaped 3×3×9, the turns of the 3×3×3 its thirds make. Turns that are always
//! possible compose freely, so they form a group, and what they do to a state does not depend on
//! what was done before. Measured on states from random walks (docs/m4-plan.md, "Seventh
//! slice"), every other possible turn leaves the shape alone or leads to a shape a free turn
//! also leads to (but for the two cases at the end of these notes), so every shape a scramble
//! reaches is the home shape moved by the free turns.
//! Restoring the shape is then a group puzzle with its pieces coloured by kind, which has no
//! dead ends: a 4×4×6 comes home by solving a 4×4×4 whose top and bottom are one colour and
//! whose sides are another.
//!
//! What this module builds, once per puzzle (`FreeGroup::new`):
//!
//! - **The free turns**, by sampling: per axis, the cuts whose block from the tip turns in every
//!   state on the way of a few scrambles, and by which step (`free_axes`). A cut that some
//!   state refuses is dropped, which fuses the layers beside it (a cap and the layer under it).
//! - **The free puzzle F**: those cuts and steps on the solid the free turns sweep the puzzle
//!   through (a 4×4×6 fills its 6×6×6 cube), compiled as an ordinary puzzle (`swept`). Each
//!   of its pieces holds a *cluster* of the jamming puzzle's pieces, which the free turns move
//!   as one.
//! - **What a cluster looks like anywhere**: every piece of F is followed through F's moves to
//!   every place and orientation it can take, with the pose that brings it there, so the
//!   placements its cluster then fills are known. All from the compiled puzzles' own moves: no
//!   convention of either is assumed.
//! - **F's group** as a stabiliser chain on its places-with-orientation, and three appearances
//!   for F: by kind of cluster (alike clusters may swap, so the group solvers have least to
//!   do), by piece (every piece of F home itself), and an exact one that also shows every spin.
//!
//! And per solve (`FreeGroup::restore`):
//!
//! - The scrambled shape is read as contents per place of F, and the chain gives an element of
//!   F's group that looks like it ([`crate::group::StabiliserChain::element_where`]).
//! - **Whatever the free turns have carried rigidly comes home piece for piece.** The element is
//!   asked to have every clustered piece in the very pose it is in. Where the group holds no
//!   such element, something *rides*: a 4×4×6's caps, which a turn that is not free turns on
//!   the cube under them. Then one piece per cluster is pinned, its *bearer*, the member
//!   nearest the middle of the puzzle. (Should even that fail, classes of pieces are let go
//!   from the outside in.) With anything pinned, F is solved by piece, so the inner 4×4×4
//!   comes home with its colours and phase 2 is left with the caps.
//! - The group solvers solve the state by look; where they cannot finish F (some groups turned
//!   by halves), word tables over F's group do ([`super::words`]). The turns are made on the
//!   real puzzle with the full rules, and the shape they reach is compared with home.
//!
//! Anything that does not hold (a shape the free turns do not reach, a turn refused after all)
//! makes it answer `None`, and the caller searches as before.
//!
//! Not every shape is covered. Turns that are not free can add up to a turn of the whole puzzle
//! that the free turns cannot make: a 3×5×7 whose layers have carried everything a quarter round
//! its long axis stands 5 wide and 3 high, and every piece lies where no cluster does
//! ([`FreeGroup::strays`]). It looks solved in that orientation too, so [`super::shapes`] turns
//! it whole first and reads it again. And a 2×4×6 has two kinds of states (its thin side along
//! one axis or another) with different free turns each, and the turns free in all of them are
//! the shape-keeping ones only: [`super::shapes`] asks the free turns to bring a few scrambles
//! home before it trusts them, and searches instead.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::ControlFlow;
use std::sync::OnceLock;

use crate::appearance::Appearance;
use crate::compile::{CompiledPuzzle, compile};
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, PuzzleDefinition, ScrambleBlocks,
};
use crate::enumerate::Progress;
use crate::geometry::{Plane, Vec3};
use crate::group::{Perm, StabiliserChain};
use crate::jam::{Jamming, PoseState};
use crate::notation::Turn;
use crate::rng::Rng;
use crate::state::State;

use super::poses::{Model, apply, hash, quantise};
use super::shapes::Loop;
use super::words::Words;
use super::{Method, SolveError, Solvers};

/// No place of F: a placement inside F, where no piece of it lies.
const NO_CELL: u32 = u32::MAX;

/// Attempts at reading a group element off a shape before the shape counts as out of reach,
/// and the steps back each may take.
const READ_TRIES: usize = 64;
/// See [`READ_TRIES`].
const READ_BACKTRACKS: usize = 4_000;

/// Attempts, and steps back in each, at reading a group element that also has given pieces in
/// the poses they are in. Most pieces are pinned then, which leaves little to choose and so
/// little to get wrong: where such an element exists it is found at once, and a search that
/// goes on is cut short.
const ANCHOR_TRIES: usize = 6;
/// See [`ANCHOR_TRIES`].
const ANCHOR_BACKTRACKS: usize = 400;

/// Random elements in a row that must sift to the identity before F's chain is taken as
/// complete: fewer than the counts use, since every answer is checked on the real puzzle.
const CONFIRMATIONS: u32 = 32;

/// How wrong a point may lie outside a plane and still count as inside the cell it bounds.
const INSIDE: f64 = 1e-7;

/// The free turns of one axis.
struct FreeAxis {
    /// The free step, in the jamming puzzle's steps.
    step: u32,
    /// The free cuts, ascending: the block from the tip down to each turns by `step` in every
    /// state.
    cuts: Vec<usize>,
}

/// The free turns of a jamming puzzle as an ordinary compiled puzzle, and everything needed to
/// read a shape as one of its states.
pub struct FreeGroup {
    /// The free puzzle F.
    pub puzzle: CompiledPuzzle,
    /// Per axis, how many of the jamming puzzle's steps one of F's steps is.
    step: Vec<u32>,
    /// Per axis and layer of F, the jamming puzzle's layers it is made of: first and last.
    layers: Vec<Vec<(usize, usize)>>,
    /// Per orbit of F, its first point: a point is a place of the orbit with an orientation.
    offset: Vec<usize>,
    /// Per point: its orbit, its place in the orbit and its orientation.
    points: Vec<(u32, u32, u32)>,
    /// Per piece of F, then per point of its orbit (place and orientation): the hash of the
    /// placements its cluster fills when the piece is there, or `None` where it never is.
    content: Vec<Vec<Option<u64>>>,
    /// Per piece of F, then per point of its orbit: the poses the piece has there (one, unless
    /// its cluster looks the same in several).
    pose_at: Vec<Vec<Vec<u8>>>,
    /// Per piece of F, the jamming pieces inside it at home: its cluster.
    members: Vec<Vec<usize>>,
    /// Per jamming piece, whether it is its cluster's *bearer*: the member nearest the middle
    /// of the puzzle, which the others ride on (the cube of a 4×4×6's inner 4×4×4 under a cap).
    bearers: Vec<bool>,
    /// The jamming pieces in clusters, sorted into classes that the free turns can bring to the
    /// same placements, the classes nearest the middle of the puzzle first.
    classes: Vec<Vec<usize>>,
    /// Per placement of the jamming puzzle, the place of F (a piece id) it lies in.
    cell_of: Vec<u32>,
    /// F's group on its points.
    chain: StabiliserChain,
    /// F's layer moves on its points: what generates `chain`.
    generators: Vec<Perm>,
    /// Word tables over F's group, built when the group solvers first fail on F (they cannot
    /// finish some groups turned by halves): `super::words` solves any group, at greater length.
    words: OnceLock<Result<Words, String>>,
    /// F's stickers coloured by kind of cluster, with its group solvers.
    by_kind: (Appearance, Solvers),
    /// F with every sticker its own colour, so that every piece comes home itself, and the
    /// spins showing that show by kind; with its group solvers.
    by_piece: (Appearance, Solvers),
    /// F with every sticker its own colour and every spin showing, with its group solvers.
    exact: (Appearance, Solvers),
}

/// The free turns, by sampling: at every state on the way of a few scrambles, the block from
/// the tip down to every cut is tried by every amount. The scrambler's own states are the ones
/// to ask: it keeps to turns that leave every axis free to turn, where a quarter turn of a 3×4
/// layer leaves a state that only allows turning back, which nothing is to be learnt from. Per
/// axis the step is the one with the most cuts that no state refused, the smaller of two as
/// good. `None` if an axis has none: then the free turns are not a puzzle of their own.
fn free_axes(
    puzzle: &CompiledPuzzle,
    on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
) -> Result<Option<Vec<FreeAxis>>, SolveError> {
    // Fewer states on a big puzzle, where each turn tried costs more; a turn that is not free
    // is refused in a good share of states, so few are needed.
    let states = (12_000 / puzzle.pieces.len()).clamp(48, 192);
    // alive[axis][cut][amount - 1]
    let mut alive: Vec<Vec<Vec<bool>>> = puzzle
        .axes
        .iter()
        .map(|a| vec![vec![true; a.order as usize - 1]; a.cuts.len()])
        .collect();
    let mut seen = 0usize;
    let mut seed = 0x0066_7265_6574_7572;
    while seen < states {
        let scramble = crate::jam::scramble(puzzle, seed, puzzle.scramble_length);
        seed += 1;
        if scramble.is_empty() {
            return Ok(None);
        }
        // From solved, as the scramble was made: on a puzzle solved off the grid it turns its
        // layers onto the grid first, and the free turns are measured on the grid alone.
        let mut now = PoseState::solved(puzzle);
        for m in &scramble {
            if now.make(puzzle, &m.turn(puzzle)).is_err() {
                break;
            }
            if !now.onto_grid(puzzle).is_empty() {
                continue;
            }
            for (axis, a) in puzzle.axes.iter().enumerate() {
                for (cut, by_amount) in alive[axis].iter_mut().enumerate() {
                    for amount in 1..a.order {
                        let flag = &mut by_amount[amount as usize - 1];
                        if *flag {
                            let turn = Turn {
                                axis,
                                layers: 0..=cut,
                                amount,
                            };
                            *flag = now.clone().turn(puzzle, &turn).is_ok();
                        }
                    }
                }
            }
            seen += 1;
            if seen >= states {
                break;
            }
        }
        if on_progress(Progress {
            depth: 0,
            nodes: seen as u64,
        })
        .is_break()
        {
            return Err(SolveError::Cancelled);
        }
    }
    let axes: Option<Vec<FreeAxis>> = puzzle
        .axes
        .iter()
        .enumerate()
        .map(|(axis, a)| {
            // A fine axis's steps that leave the grid are no free turns: they close the others.
            let coarse = jam_fine_coarse(puzzle, axis);
            (1..a.order)
                .filter(|s| a.order % s == 0 && s % coarse == 0)
                .map(|step| {
                    // A step is free at a cut only if every multiple of it is.
                    let cuts: Vec<usize> = (0..a.cuts.len())
                        .filter(|&cut| {
                            (1..a.order / step).all(|m| alive[axis][cut][(m * step) as usize - 1])
                        })
                        .collect();
                    FreeAxis { step, cuts }
                })
                // The most cuts; of two as good, the smaller step (`max_by_key` keeps the last).
                .rev()
                .max_by_key(|f| f.cuts.len())
                .filter(|f| !f.cuts.is_empty())
        })
        .collect();
    Ok(axes)
}

/// The step a fine axis must turn by to stay on the grid ([`crate::jam::Fine`]); 1 for every
/// other axis.
fn jam_fine_coarse(puzzle: &CompiledPuzzle, axis: usize) -> u32 {
    puzzle
        .jamming
        .as_ref()
        .and_then(|j| j.fine)
        .filter(|f| f.axis == axis)
        .map_or(1, |f| f.coarse)
}

/// The definition of the free puzzle: the free cuts and steps, on the solid the free turns
/// sweep the puzzle through. Each face keeps its direction, name and colour and moves out to the
/// farthest any face reaches along that direction under the rotations the free turns make.
/// Where a rotated face has a direction no face of the puzzle has, the solid is a cube square to
/// the axes instead ([`mechanism_box`]); `None` if there is none.
fn swept(puzzle: &CompiledPuzzle, jam: &Jamming, axes: &[FreeAxis]) -> Option<PuzzleDefinition> {
    // The rotations the free steps generate.
    let mut rotations: Vec<u8> = vec![0];
    let mut next = 0;
    while next < rotations.len() {
        let g = rotations[next];
        next += 1;
        for (axis, free) in axes.iter().enumerate() {
            let h = jam.compose[jam.turn_pose(axis, free.step) as usize][g as usize];
            if !rotations.contains(&h) {
                rotations.push(h);
            }
        }
    }
    let direction = |n: Vec3, g: u8| quantise(apply(&jam.poses[g as usize], [n.x, n.y, n.z]));
    let mut reach: HashMap<[i64; 3], f64> = HashMap::new();
    let mut own: Vec<f64> = Vec::with_capacity(puzzle.faces.len());
    for (f, face) in puzzle.faces.iter().enumerate() {
        let sticker = puzzle.stickers.iter().find(|s| s.face == f)?;
        let offset = sticker.centroid.dot(face.normal);
        own.push(offset);
        for &g in &rotations {
            let far = reach.entry(direction(face.normal, g)).or_insert(offset);
            *far = far.max(offset);
        }
    }
    let faces = if reach.len() == puzzle.faces.len() {
        puzzle
            .faces
            .iter()
            .map(|face| FaceDefinition {
                name: face.name.clone(),
                plane: Plane::new(face.normal, reach[&direction(face.normal, 0)]),
                colour: face.colour.clone(),
            })
            .collect()
    } else {
        mechanism_box(puzzle, jam)?
    };
    Some(PuzzleDefinition {
        name: format!("{} (free turns)", puzzle.name),
        faces,
        axes: puzzle
            .axes
            .iter()
            .zip(axes)
            .map(|(a, free)| AxisDefinition {
                name: a.name.clone(),
                direction: a.direction,
                order: a.order / free.step,
                cuts: free.cuts.iter().map(|&c| a.cuts[c]).collect(),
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
    })
}

/// The solid for F when the free turns carry the puzzle's faces onto directions it has no face
/// in (a ghost puzzle: a cylinder round a tilted 3×3×3 core): a cube square to the puzzle's
/// three axes, round everything any piece reaches in any pose. The cuts are what F is about;
/// its faces only have to enclose every piece and be carried onto one another by the turns,
/// and a cube square to the axes is. Its colours are placeholders, since F is coloured by what
/// its clusters look like. `None` unless the puzzle has exactly three axes square to each other.
fn mechanism_box(puzzle: &CompiledPuzzle, jam: &Jamming) -> Option<Vec<FaceDefinition>> {
    let axes = &puzzle.axes;
    let square = |a: usize, b: usize| axes[a].direction.dot(axes[b].direction).abs() < 1e-9;
    if axes.len() != 3 || !(square(0, 1) && square(0, 2) && square(1, 2)) {
        return None;
    }
    let mut far: f64 = 0.0;
    for piece in 0..puzzle.pieces.len() {
        for pose in 0..jam.poses.len() as u8 {
            for axis in 0..3 {
                let (low, high) = jam.extent(piece, pose, axis);
                far = far.max(-low).max(high);
            }
        }
    }
    // A little beyond, so that no piece's face lies on the box's.
    let far = far * 1.25;
    const COLOURS: [&str; 6] = [
        "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff",
    ];
    // Listed as the cube lists them, `U D F B R L` (axes y, z, x, the tip first): a piece's
    // reference sticker is the one on its lowest-numbered face, and two-phase relies on the
    // cube's convention for which that is.
    let mut faces = Vec::with_capacity(6);
    for k in [1, 2, 0] {
        for tip in [true, false] {
            let name = puzzle
                .notation
                .faces
                .iter()
                .find(|t| t.axis == k && t.from_tip == tip)
                .map_or_else(
                    || format!("{}{}", if tip { '+' } else { '-' }, axes[k].name),
                    |t| t.letter.to_string(),
                );
            let sign = if tip { 1.0 } else { -1.0 };
            faces.push(FaceDefinition {
                name,
                plane: Plane::new(axes[k].direction * sign, far),
                colour: COLOURS[faces.len()].to_owned(),
            });
        }
    }
    Some(faces)
}

/// A point inside a piece's cell: the mean of its faces' centroids.
fn middle(puzzle: &CompiledPuzzle, piece: usize) -> Vec3 {
    let cell = &puzzle.pieces[piece].cell;
    let sum = cell.iter().fold(Vec3::new(0.0, 0.0, 0.0), |acc, f| {
        acc + f.polygon.centroid()
    });
    sum * (1.0 / cell.len() as f64)
}

/// The hash of a set of placements, whatever order they come in.
fn content_hash(placements: &mut [u32]) -> u64 {
    placements.sort_unstable();
    hash(placements)
}

/// Sets of stickers that must share a colour, merged as they are found.
struct Classes {
    /// Per sticker, another of its class, or itself at the root.
    parent: Vec<u32>,
}

impl Classes {
    /// Every sticker in a class of its own.
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n as u32).collect(),
        }
    }

    /// The root of `s`'s class.
    fn find(&mut self, mut s: u32) -> u32 {
        while self.parent[s as usize] != s {
            self.parent[s as usize] = self.parent[self.parent[s as usize] as usize];
            s = self.parent[s as usize];
        }
        s
    }

    /// Puts `a` and `b` in one class.
    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a as u32), self.find(b as u32));
        self.parent[a.max(b) as usize] = a.min(b);
    }
}

impl FreeGroup {
    /// Finds the free turns of a jamming puzzle and builds their puzzle, or `None` where they do
    /// not make one this module can use: an axis without a free turn, fused pieces, a swept
    /// solid or cuts the compiler refuses, or a cluster that does not move as one.
    pub(crate) fn new(
        puzzle: &CompiledPuzzle,
        jam: &Jamming,
        model: &Model,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Option<Self>, SolveError> {
        if !jam.bandages.is_empty() {
            return Ok(None);
        }
        let Some(axes) = free_axes(puzzle, on_progress)? else {
            return Ok(None);
        };
        let Some(f) = swept(puzzle, jam, &axes).and_then(|d| compile(&d).ok()) else {
            return Ok(None);
        };
        let step: Vec<u32> = axes.iter().map(|a| a.step).collect();
        let layers: Vec<Vec<(usize, usize)>> = axes
            .iter()
            .zip(&puzzle.axes)
            .map(|(free, a)| {
                let mut first = 0;
                let mut out: Vec<(usize, usize)> = free
                    .cuts
                    .iter()
                    .map(|&cut| {
                        let layer = (first, cut);
                        first = cut + 1;
                        layer
                    })
                    .collect();
                out.push((first, a.cuts.len()));
                out
            })
            .collect();
        if f.axes
            .iter()
            .zip(&layers)
            .any(|(a, l)| a.layer_count() != l.len())
        {
            return Ok(None);
        }

        // Clusters: the jamming pieces inside each piece of F.
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); f.pieces.len()];
        for p in 0..puzzle.pieces.len() {
            let at = middle(puzzle, p);
            let holder = f.pieces.iter().position(|piece| {
                piece
                    .cell
                    .iter()
                    .all(|face| face.plane.signed_distance(at) <= INSIDE)
            });
            if let Some(holder) = holder {
                members[holder].push(p);
            }
        }

        // Points: per orbit, every place with every orientation.
        let mut offset = Vec::with_capacity(f.orbits.len());
        let mut points: Vec<(u32, u32, u32)> = Vec::new();
        for (o, orbit) in f.orbits.iter().enumerate() {
            offset.push(points.len());
            for place in 0..orbit.pieces.len() {
                for ori in 0..orbit.orientations {
                    points.push((o as u32, place as u32, ori));
                }
            }
        }
        if points.len() > usize::from(u16::MAX) {
            return Ok(None);
        }

        // Every piece of F followed through F's moves: the poses it has at each point, and the
        // placements its cluster then fills.
        let placements = model.placement.iter().max().map_or(0, |&m| m as usize + 1);
        let mut cell_of = vec![NO_CELL; placements];
        let mut content: Vec<Vec<Option<u64>>> = Vec::with_capacity(f.pieces.len());
        let mut pose_at: Vec<Vec<Vec<u8>>> = Vec::with_capacity(f.pieces.len());
        // Placements one piece can take belong to one class.
        let mut reachable = Classes::new(placements);
        let rotation: Vec<u8> = f
            .moves
            .iter()
            .map(|m| jam.turn_pose(m.axis, step[m.axis]))
            .collect();
        let mut filled: Vec<u32> = Vec::new();
        for (piece, info) in f.pieces.iter().enumerate() {
            let orbit = &f.orbits[info.orbit];
            let k = orbit.orientations as usize;
            let mut at: Vec<Option<u64>> = vec![None; orbit.pieces.len() * k];
            let mut poses_here: Vec<Vec<u8>> = vec![Vec::new(); orbit.pieces.len() * k];
            let start = (info.index_in_orbit * k, 0u8);
            let mut seen: HashSet<(usize, u8)> = HashSet::from([start]);
            let mut queue: VecDeque<(usize, u8)> = VecDeque::from([start]);
            while let Some((point, pose)) = queue.pop_front() {
                let (place, ori) = (point / k, point % k);
                let holder = orbit.pieces[place];
                filled.clear();
                for &m in &members[piece] {
                    let placement = model.placement_of(m, pose);
                    let cell = &mut cell_of[placement as usize];
                    if *cell != NO_CELL && *cell != holder as u32 {
                        return Ok(None);
                    }
                    *cell = holder as u32;
                    filled.push(placement);
                    reachable.union(model.placement_of(m, 0) as usize, placement as usize);
                }
                poses_here[point].push(pose);
                let h = content_hash(&mut filled);
                // One point reached in two poses must look the same in both.
                if at[point].is_some_and(|known| known != h) {
                    return Ok(None);
                }
                at[point] = Some(h);
                for (m, layer_move) in f.moves.iter().enumerate() {
                    if f.pieces[holder].layers[layer_move.axis] != layer_move.layer {
                        continue;
                    }
                    let t = &layer_move.orbits[info.orbit];
                    let to = t.targets[place] as usize * k + (ori + t.twists[place] as usize) % k;
                    let next = (to, jam.compose[rotation[m] as usize][pose as usize]);
                    if seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
            content.push(at);
            pose_at.push(poses_here);
        }

        // The classes of clustered pieces, those nearest the middle first: the free turns carry
        // the inside of a puzzle rigidly where what rides on it may have been turned apart.
        let mut by_root: HashMap<u32, Vec<usize>> = HashMap::new();
        for &p in members.iter().flatten() {
            by_root
                .entry(reachable.find(model.placement_of(p, 0)))
                .or_default()
                .push(p);
        }
        let mut classes: Vec<Vec<usize>> = by_root.into_values().collect();
        for class in &mut classes {
            class.sort_unstable();
        }
        let depth = |class: &Vec<usize>| {
            let nearest = class
                .iter()
                .map(|&p| middle(puzzle, p).length())
                .fold(f64::INFINITY, f64::min);
            ((nearest * 1e6).round() as i64, class[0])
        };
        classes.sort_by_key(depth);

        // F's group on the points.
        let generators: Vec<Perm> = f
            .moves
            .iter()
            .map(|m| {
                points
                    .iter()
                    .map(|&(o, place, ori)| {
                        let t = &m.orbits[o as usize];
                        let k = f.orbits[o as usize].orientations;
                        let to = t.targets[place as usize];
                        let turned = (ori + u32::from(t.twists[place as usize])) % k;
                        (offset[o as usize] as u32 + to * k + turned) as u16
                    })
                    .collect()
            })
            .collect();
        // The base: the pieces fewest others look like first, and of those the ones with the
        // most stickers. A piece that looks like no other has one place to go; pieces alike can
        // go to each other's, and chosen last they take up whatever parity the rest has left.
        let alike: Vec<usize> = f
            .pieces
            .iter()
            .enumerate()
            .map(|(piece, info)| {
                let orbit = &f.orbits[info.orbit];
                let k = orbit.orientations as usize;
                let place = info.index_in_orbit;
                let home = content[piece][place * k];
                orbit
                    .pieces
                    .iter()
                    .filter(|&&other| (0..k).any(|ori| content[other][place * k + ori] == home))
                    .count()
            })
            .collect();
        let mut base: Vec<u16> = (0..points.len() as u16).collect();
        base.sort_by_key(|&p| {
            let (o, place, _) = points[p as usize];
            let orbit = &f.orbits[o as usize];
            (
                alike[orbit.pieces[place as usize]],
                std::cmp::Reverse(orbit.stickers_per_piece),
            )
        });
        let chain =
            StabiliserChain::build(points.len(), &generators, &base, 2, CONFIRMATIONS, |p| {
                on_progress(p)
            })
            .map_err(|_| SolveError::Cancelled)?;

        let mut bearers = vec![false; puzzle.pieces.len()];
        for cluster in &members {
            let nearest = cluster.iter().copied().min_by(|&a, &b| {
                let (a, b) = (middle(puzzle, a).length(), middle(puzzle, b).length());
                a.total_cmp(&b)
            });
            if let Some(nearest) = nearest {
                bearers[nearest] = true;
            }
        }
        let mut group = Self {
            bearers,
            by_kind: (Appearance::plain(&f), Solvers::new()),
            by_piece: (Appearance::plain(&f), Solvers::new()),
            pose_at,
            members,
            classes,
            exact: (
                Appearance {
                    colours: (0..f.stickers.len() as u16).collect(),
                    spin_visible: vec![true; f.orbits.len()],
                },
                Solvers::new(),
            ),
            puzzle: f,
            step,
            layers,
            offset,
            points,
            content,
            cell_of,
            chain,
            generators,
            words: OnceLock::new(),
        };
        group.by_kind.0 = group.kinds();
        group.by_piece.0 = Appearance {
            colours: group.exact.0.colours.clone(),
            spin_visible: group.by_kind.0.spin_visible.clone(),
        };

        // The oracle that the two puzzles are one: each layer move of F, made on the solved
        // jamming puzzle with the full rules, must give the shape F says it gives.
        for m in &group.puzzle.moves {
            let mut expected = State::solved(&group.puzzle);
            expected.apply_layer(&group.puzzle, m);
            let mut made = PoseState::grid(puzzle);
            let turn = group.real_turn(&Turn {
                axis: m.axis,
                layers: m.layer..=m.layer,
                amount: 1,
            });
            let agrees = made.turn(puzzle, &turn).is_ok()
                && group
                    .contents(model, &made.poses)
                    .is_some_and(|c| group.fits(&expected, &c, &made.poses, &[]));
            if !agrees {
                return Ok(None);
            }
        }
        Ok(Some(group))
    }

    /// The colouring of F by kind of cluster: two stickers share a colour when some piece, put
    /// where its cluster looks like the one at home there, brings the one onto the other. A
    /// one-sticker orbit shows its spin when some piece of it looks right at a place in one
    /// spin and wrong in another.
    fn kinds(&self) -> Appearance {
        let f = &self.puzzle;
        let mut classes = Classes::new(f.stickers.len());
        let mut spin_visible = vec![false; f.orbits.len()];
        for (piece, info) in f.pieces.iter().enumerate() {
            let orbit = &f.orbits[info.orbit];
            let k = orbit.orientations as usize;
            for (place, &holder) in orbit.pieces.iter().enumerate() {
                let home = self.content[holder][place * k];
                let from = &info.stickers;
                let at = &f.pieces[holder].stickers;
                let mut right = 0;
                let mut wrong = 0;
                for ori in 0..k {
                    match self.content[piece][place * k + ori] {
                        Some(h) if Some(h) == home => {
                            right += 1;
                            for (j, &s) in from.iter().enumerate() {
                                let shown = if at.len() == 1 {
                                    at[0]
                                } else {
                                    at[(j + ori) % at.len()]
                                };
                                classes.union(s, shown);
                            }
                        }
                        Some(_) => wrong += 1,
                        None => {}
                    }
                }
                if at.len() == 1 && right > 0 && wrong > 0 {
                    spin_visible[info.orbit] = true;
                }
            }
        }
        Appearance {
            colours: (0..f.stickers.len() as u32)
                .map(|s| classes.find(s) as u16)
                .collect(),
            spin_visible,
        }
    }

    /// What a state of the jamming puzzle fills each place of F with: per piece of F (as a
    /// place), the hash of the placements lying in it. `None` if a piece lies where no cluster
    /// ever does.
    fn contents(&self, model: &Model, poses: &[u8]) -> Option<Vec<u64>> {
        let mut filled: Vec<Vec<u32>> = vec![Vec::new(); self.puzzle.pieces.len()];
        let mut inside = 0;
        for (p, &pose) in poses.iter().enumerate() {
            let placement = model.placement_of(p, pose);
            match self.cell_of[placement as usize] {
                NO_CELL => inside += 1,
                cell => filled[cell as usize].push(placement),
            }
        }
        // The pieces inside F stay inside it: as many as at home.
        let hidden = (0..poses.len())
            .filter(|&p| self.cell_of[model.placement_of(p, 0) as usize] == NO_CELL)
            .count();
        if inside != hidden {
            return None;
        }
        Some(filled.iter_mut().map(|v| content_hash(v)).collect())
    }

    /// How many pieces of a state lie where no cluster ever does, though they lie in one at
    /// home: zero for every shape the free turns reach, and what the search for a shape they
    /// can read lowers (`super::shapes`, `free_way`).
    pub(crate) fn strays(&self, model: &Model, poses: &[u8]) -> usize {
        poses
            .iter()
            .enumerate()
            .filter(|&(p, &pose)| {
                self.cell_of[model.placement_of(p, pose) as usize] == NO_CELL
                    && self.cell_of[model.placement_of(p, 0) as usize] != NO_CELL
            })
            .count()
    }

    /// Whether a state of F fills every place with what `contents` says is there, and has every
    /// piece of `anchors` (jamming pieces, with their `poses`) in the pose its cluster has.
    fn fits(&self, state: &State, contents: &[u64], poses: &[u8], anchors: &[bool]) -> bool {
        let f = &self.puzzle;
        f.orbits.iter().zip(&state.orbits).all(|(orbit, s)| {
            let k = orbit.orientations as usize;
            orbit.pieces.iter().enumerate().all(|(place, &holder)| {
                let piece = orbit.pieces[s.pieces[place] as usize];
                let point = place * k + s.orientations[place] as usize;
                self.content[piece][point] == Some(contents[holder])
                    && self.carries(piece, point, poses, anchors)
            })
        })
    }

    /// Whether piece `piece` of F, at `point` of its orbit, has the members of its cluster that
    /// are `anchors` in the poses they have in `poses`.
    fn carries(&self, piece: usize, point: usize, poses: &[u8], anchors: &[bool]) -> bool {
        self.members[piece]
            .iter()
            .filter(|&&m| anchors.get(m).copied().unwrap_or(false))
            .all(|&m| self.pose_at[piece][point].contains(&poses[m]))
    }

    /// A state of F's group that fills every place with what `contents` says is there and
    /// carries every piece of `anchors` in the pose it has in `poses`; or `None` if the free
    /// turns reach no such state (or `tries` attempts find none).
    fn read(
        &self,
        contents: &[u64],
        poses: &[u8],
        anchors: &[bool],
        rng: &mut Rng,
        (tries, backtracks): (usize, usize),
    ) -> Option<(State, Perm)> {
        let f = &self.puzzle;
        let allowed = |from: u16, to: u16| {
            let (orbit, piece_index, ori) = self.points[from as usize];
            let (_, place, shown) = self.points[to as usize];
            let o = &f.orbits[orbit as usize];
            let k = o.orientations;
            // The point's piece, were it at orientation zero, would be at `shown - ori`.
            let turned = (shown + k - ori) % k;
            let piece = o.pieces[piece_index as usize];
            let holder = o.pieces[place as usize];
            let point = (place * k + turned) as usize;
            self.content[piece][point] == Some(contents[holder])
                && self.carries(piece, point, poses, anchors)
        };
        let element = self.chain.element_where(&allowed, rng, tries, backtracks)?;
        let mut state = State::solved(f);
        for (o, orbit) in f.orbits.iter().enumerate() {
            let k = orbit.orientations as usize;
            for piece in 0..orbit.pieces.len() {
                let (_, place, ori) = self.points[element[self.offset[o] + piece * k] as usize];
                state.orbits[o].pieces[place as usize] = piece as u16;
                state.orbits[o].orientations[place as usize] = ori as u8;
            }
        }
        self.fits(&state, contents, poses, anchors)
            .then_some((state, element))
    }

    /// The word tables over F's group, built on first use and kept, failure included (a
    /// cancelled build is not kept).
    fn words(
        &self,
        puzzle: &CompiledPuzzle,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Option<&Words>, SolveError> {
        if self.words.get().is_none() {
            let letters: Vec<Loop> = self
                .puzzle
                .moves
                .iter()
                .zip(&self.generators)
                .map(|(m, perm)| Loop {
                    turns: vec![self.real_turn(&Turn {
                        axis: m.axis,
                        layers: m.layer..=m.layer,
                        amount: 1,
                    })],
                    perm: perm.clone(),
                })
                .collect();
            let undo = |turns: &[Turn]| -> Vec<Turn> {
                turns
                    .iter()
                    .rev()
                    .map(|t| {
                        let order = puzzle.axes[t.axis].order;
                        Turn {
                            axis: t.axis,
                            layers: t.layers.clone(),
                            amount: order - t.amount % order,
                        }
                    })
                    .collect()
            };
            let built = match Words::build(letters, &self.chain, undo, on_progress) {
                Ok(words) => Ok(words),
                Err(SolveError::Unavailable(m) | SolveError::Failed(m)) => Err(m),
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
            };
            let _ = self.words.set(built);
        }
        Ok(self.words.get().and_then(|w| w.as_ref().ok()))
    }

    /// A turn of F as the jamming puzzle's turn: the layers it is made of, by its step.
    fn real_turn(&self, turn: &Turn) -> Turn {
        let layers = &self.layers[turn.axis];
        Turn {
            axis: turn.axis,
            layers: layers[*turn.layers.start()].0..=layers[*turn.layers.end()].1,
            amount: turn.amount * self.step[turn.axis],
        }
    }

    /// The turns of the whole of F that make `state` look like `goal` under `look`, where it
    /// only looks like it turned over: the group solvers count any such state as solved, and the
    /// shape must come home the way it is held.
    fn upright(&self, state: &State, goal: &State, look: &Appearance) -> Option<Vec<Turn>> {
        let f = &self.puzzle;
        let wanted = goal.look(f, look);
        let mut seen: HashSet<State> = HashSet::from([state.clone()]);
        let mut queue: VecDeque<(State, Vec<Turn>)> = VecDeque::from([(state.clone(), Vec::new())]);
        while let Some((now, turns)) = queue.pop_front() {
            if now.look(f, look) == wanted {
                return Some(turns);
            }
            for (axis, a) in f.axes.iter().enumerate() {
                let whole = 0..=a.layer_count() - 1;
                let mut next = now.clone();
                next.apply_turn(f, axis, whole.clone(), 1);
                if seen.insert(next.clone()) {
                    let mut path = turns.clone();
                    path.push(Turn {
                        axis,
                        layers: whole,
                        amount: 1,
                    });
                    queue.push_back((next, path));
                }
            }
        }
        None
    }

    /// Turns that bring `state` to the shape `home` of the pieces that show
    /// ([`Model::visible_shape`]), all of them free, and the state they reach; or `None` where
    /// the free turns do not do it (see the module's notes), which the caller takes as a reason
    /// to search. Pieces wholly inside are left as the turns leave them: F has no piece for a
    /// 3×3×9's core, which a slice turns with it but a thin layer can turn round.
    pub(crate) fn restore(
        &self,
        puzzle: &CompiledPuzzle,
        model: &Model,
        state: &PoseState,
        home: u64,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Option<(Vec<Turn>, PoseState)>, SolveError> {
        let f = &self.puzzle;
        let Some(contents) = self.contents(model, &state.poses) else {
            return Ok(None);
        };
        // Seeded by the shape, so the same state always gets the same answer.
        let mut rng = Rng::new(contents.iter().fold(0x7265_6164, |a, &c| a ^ c));
        let poses = &state.poses;
        // The pieces the free turns have carried rigidly come home piece for piece. Which they
        // are is asked of the group. Every clustered piece first: a scramble that never turned
        // a cap alone has them all. Then one piece per cluster, its bearer: what rides on it (a
        // 4×4×6's caps) is turned apart from it by turns that are not free, and each cluster
        // pinned by one piece leaves the group nothing to choose. And if the group holds no
        // such state either, every clustered piece again, letting go of the outermost class as
        // long as there is none, and then trying each class let go once more alone.
        let mut anchors = vec![false; poses.len()];
        for &p in self.classes.iter().flatten() {
            anchors[p] = true;
        }
        let pinned = (ANCHOR_TRIES, ANCHOR_BACKTRACKS);
        let mut start = self.read(&contents, poses, &anchors, &mut rng, pinned);
        let mut let_go: Vec<usize> = Vec::new();
        if start.is_none() {
            start = self.read(&contents, poses, &self.bearers, &mut rng, pinned);
            if start.is_some() {
                anchors.clone_from(&self.bearers);
            } else {
                for class in (0..self.classes.len()).rev() {
                    for &p in &self.classes[class] {
                        anchors[p] = false;
                    }
                    let_go.push(class);
                    start = self.read(&contents, poses, &anchors, &mut rng, pinned);
                    if start.is_some() {
                        break;
                    }
                }
            }
        }
        let Some((mut start, mut element)) = start.or_else(|| {
            self.read(
                &contents,
                poses,
                &anchors,
                &mut rng,
                (READ_TRIES, READ_BACKTRACKS),
            )
        }) else {
            return Ok(None);
        };
        for &class in let_go.iter().rev() {
            for &p in &self.classes[class] {
                anchors[p] = true;
            }
            match self.read(&contents, poses, &anchors, &mut rng, pinned) {
                Some(found) => (start, element) = found,
                None => {
                    for &p in &self.classes[class] {
                        anchors[p] = false;
                    }
                }
            }
        }
        let anchored = anchors.contains(&true);
        let goal = State::solved(f);
        let mut codes = Vec::new();
        // Whether `turns` (the jamming puzzle's) can all be made and reach the home shape.
        let mut comes_home = |turns: &[Turn]| {
            let mut reached = state.clone();
            (turns.iter().all(|t| reached.turn(puzzle, t).is_ok())
                && model.visible_shape(&reached.poses, &mut codes) == home)
                .then_some(reached)
        };
        // With pieces to bring home themselves: every piece of F by itself, by the group solvers
        // and, where they cannot finish F (some groups turned by halves), by its word tables,
        // which are exact too; only then by kind, which brings the shape home and no more.
        // Without: by kind first, which is shortest.
        let attempts: [Option<Option<&(Appearance, Solvers)>>; 4] = if anchored {
            [
                Some(Some(&self.by_piece)),
                Some(None),
                Some(Some(&self.by_kind)),
                Some(Some(&self.exact)),
            ]
        } else {
            [
                Some(Some(&self.by_kind)),
                Some(Some(&self.exact)),
                Some(None),
                None,
            ]
        };
        for attempt in attempts.into_iter().flatten() {
            let turns: Vec<Turn> = match attempt {
                Some((look, solvers)) => {
                    let solution = match solvers.solve(f, look, &start, Method::Auto, on_progress) {
                        Ok(solution) => solution,
                        Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                        Err(_) => continue,
                    };
                    let mut end = start.clone();
                    for t in &solution.turns {
                        end.apply_turn(f, t.axis, t.layers.clone(), t.amount);
                    }
                    let Some(over) = self.upright(&end, &goal, look) else {
                        continue;
                    };
                    solution
                        .turns
                        .iter()
                        .chain(&over)
                        .map(|t| self.real_turn(t))
                        .collect()
                }
                None => match self
                    .words(puzzle, on_progress)?
                    .and_then(|w| w.solve(&element))
                {
                    Some(turns) => turns,
                    None => continue,
                },
            };
            if let Some(reached) = comes_home(&turns) {
                return Ok(Some((turns, reached)));
            }
        }
        Ok(None)
    }

    /// The free turns that can be the twin of `turn`, a turn that is not free: the free turns
    /// to the same shape that move what it moves, give or take what rides. A twin turns the
    /// same axis by the same amount and differs from the turn only by layers fused to one of
    /// its own: so it is the smallest block of F's layers that holds the turn's block, or the
    /// biggest one inside it. None where the amount is not a multiple of F's step.
    pub(crate) fn twins(&self, turn: &Turn) -> Vec<Turn> {
        let layers = &self.layers[turn.axis];
        if turn.amount % self.step[turn.axis] != 0 {
            return Vec::new();
        }
        let (low, high) = (*turn.layers.start(), *turn.layers.end());
        let holding = |layer: usize| layers.iter().position(|l| l.0 <= layer && layer <= l.1);
        let mut twins: Vec<Turn> = Vec::new();
        let mut add = |first: usize, last: usize| {
            let twin = Turn {
                axis: turn.axis,
                layers: layers[first].0..=layers[last].1,
                amount: turn.amount,
            };
            if !twins.contains(&twin) {
                twins.push(twin);
            }
        };
        if let (Some(first), Some(last)) = (holding(low), holding(high)) {
            add(first, last);
        }
        let first = layers.iter().position(|l| l.0 >= low);
        let last = layers.iter().rposition(|l| l.1 <= high);
        if let (Some(first), Some(last)) = (first, last) {
            if first <= last {
                add(first, last);
            }
        }
        twins
    }

    /// Per jamming piece, whether it is its cluster's bearer: the member the others ride on.
    pub(crate) fn bearers(&self) -> &[bool] {
        &self.bearers
    }

    /// Per jamming piece, how deep its class lies: zero for the class nearest the middle, more
    /// for those farther out, and `usize::MAX` for a piece in no cluster. Phase 1 lets go of the
    /// outermost classes first when not everything can come home piece for piece, so a loop that
    /// is to move only what it lets go of must keep the deep classes still.
    pub(crate) fn depths(&self, pieces: usize) -> Vec<usize> {
        let mut depth = vec![usize::MAX; pieces];
        for (d, class) in self.classes.iter().enumerate() {
            for &p in class {
                depth[p] = d;
            }
        }
        depth
    }

    /// Whether a turn of the jamming puzzle is free: a block of F's layers by F's step.
    pub(crate) fn is_free(&self, turn: &Turn) -> bool {
        let layers = &self.layers[turn.axis];
        turn.amount % self.step[turn.axis] == 0
            && layers.iter().any(|l| l.0 == *turn.layers.start())
            && layers.iter().any(|l| l.1 == *turn.layers.end())
    }

    /// The order of F's group, with its orientation in space: what the free turns reach.
    pub fn order(&self) -> crate::bigint::BigUint {
        self.chain.order()
    }
}
