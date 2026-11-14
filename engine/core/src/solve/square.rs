//! Solving the Square-2 by swapping its wedges two pairs at a time.
//!
//! Recognised by structure alone ([`SquareParts::build`]): a jamming puzzle with two axes, one of
//! order 12 cut into three layers (the top, the middle and the bottom) and one of order 2 cut
//! once (the slice), no fused pieces, and the top and bottom layers made of 24 wedges that every
//! turn of the top, the bottom or the slice's tip half carries onto each other's places.
//!
//! Then the puzzle is a permutation puzzle after all. Seen along the vertical, the wedges lie in
//! 24 *slots* (twelve sectors of 30°, on top and below), and the 24 poses act on them one to
//! one, so a wedge's slot says its pose. Every turn of `U`, `D` and `R` permutes the slots the
//! same way whatever lies in them, since the slice's plane is always a wedge boundary; only the
//! middle layer's right half adds a flip of its own. A state is then a permutation of 24 wedges
//! and a flip: 2 · 24! states, as Jaap Scherphuis counts.
//!
//! The solution is built in the frame of the middle layer's left half, which no `U`, `D` or `R`
//! moves (if a hand has turned the middle layer out of line, it is turned back first, and if
//! the left half has been turned about, the turns are turned with it):
//!
//! 1. `R` if the middle layer's right half is flipped;
//! 2. `U` if the wedges are an odd permutation (`U` is a 12-cycle, odd; `R` swaps six pairs,
//!    even);
//! 3. double swaps until every wedge is home: a short sequence that swaps two pairs of slots
//!    and leaves everything else, found once by search (`R (a,b) R (c,d) R (e,f) R`, where
//!    `(a,b)` turns `U` by `a` and `D` by `b`; no sequence of that form cycles three wedges
//!    alone), conjugated by the shortest setup that carries its four slots onto the four wanted
//!    (a breadth-first search over ordered quadruples of slots, 331 776 of them). Each brings two
//!    wedges home, the cheapest setup breaking ties; when only three wedges are left out of
//!    place, in a cycle, a pair of wedges at home is swapped along and back the next time.
//!
//! Correct first: solutions run to a few hundred moves. The answer is checked by look like every
//! other ([`super::Solvers::solve_poses`]).

use std::collections::VecDeque;

use crate::compile::{Axis, CompiledPuzzle};
use crate::geometry::{POINT_TOLERANCE, Vec3};
use crate::jam::{Jamming, Matrix, PoseState};
use crate::notation::Turn;

/// Slots: twelve sectors on top, then twelve below.
const SLOTS: usize = 24;

/// No move recorded: the root of the setup search, or a triple not reached.
const NONE: u8 = u8::MAX;

/// `m · v`.
fn apply(m: &Matrix, v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}

/// A slot map: the content of slot `i` goes to slot `map[i]`.
type SlotMap = [u8; SLOTS];

/// One generator: the turn in the middle layer's frame, what it does to the slots, and the
/// generator that undoes it. Only `R` turns the middle layer's right half.
#[derive(Clone, Debug)]
struct Generator {
    /// The turn.
    turn: Turn,
    /// Where it sends each slot's content.
    map: SlotMap,
    /// The index of the generator that undoes it.
    inverse: usize,
}

/// What solving a Square-2 needs, worked out once per puzzle.
#[derive(Debug)]
pub struct SquareParts {
    /// The wedges' piece ids, in the order the slot arrays index them.
    wedges: Vec<usize>,
    /// Per wedge (by index into `wedges`) and pose, the slot it lies in.
    slot_of: Vec<Vec<u8>>,
    /// Per wedge, its slot at home.
    home: Vec<u8>,
    /// The middle layer's half on the slice's far side (held still) and the one at its tip.
    left: usize,
    /// See `left`.
    right: usize,
    /// `U` by one to eleven twelfths, `D` the same, then `R`.
    generators: Vec<Generator>,
    /// A sequence (generator indices) that swaps the contents of two pairs of slots, leaving
    /// every other slot and the middle layer alone.
    base: Vec<usize>,
    /// Per ordered quadruple of slots ([`quadruple`]), the last generator of the shortest setup
    /// that carries the base's pairs (first pair, then second) onto it, the quadruple before it,
    /// and the setup's length; [`NONE`] at the root, and for the length of one not reached.
    setup_move: Vec<u8>,
    /// See `setup_move`.
    setup_from: Vec<u32>,
    /// See `setup_move`.
    setup_length: Vec<u8>,
}

/// An ordered quadruple of slots as one index.
fn quadruple(t: [u8; 4]) -> usize {
    t.iter().fold(0, |index, &s| index * SLOTS + s as usize)
}

/// Whether `piece` in `pose` lies wholly in the block `layers` of `axis`: what decides whether
/// a turn moves it. Cuts run from the tip down, as in [`crate::jam`].
fn within(
    jam: &Jamming,
    axis_id: usize,
    axis: &Axis,
    piece: usize,
    pose: u8,
    layer: usize,
) -> bool {
    let (low, high) = jam.extent(piece, pose, axis_id);
    let top = (layer > 0).then(|| axis.cuts[layer - 1]);
    let bottom = (layer < axis.cuts.len()).then(|| axis.cuts[layer]);
    top.is_none_or(|c| high <= c + POINT_TOLERANCE)
        && bottom.is_none_or(|c| low >= c - POINT_TOLERANCE)
}

/// The composition of slot maps: `first`, then `then`.
fn then(first: &SlotMap, then: &SlotMap) -> SlotMap {
    let mut out = [0; SLOTS];
    for (i, &j) in first.iter().enumerate() {
        out[i] = then[j as usize];
    }
    out
}

impl SquareParts {
    /// Recognises the mechanism and builds the generators, the base double swap and the setups; or
    /// says why this is not a Square-2.
    pub fn build(puzzle: &CompiledPuzzle) -> Result<Self, String> {
        let jam = puzzle.jamming.as_ref().ok_or("not a jamming puzzle")?;
        let [vertical, slice] = puzzle.axes.as_slice() else {
            return Err("not two axes".into());
        };
        if vertical.order != 12
            || vertical.layer_count() != 3
            || slice.order != 2
            || slice.layer_count() != 2
            || !jam.bandages.is_empty()
        {
            return Err("not the Square-2's axes".into());
        }
        let up = vertical.direction;
        let across = slice.direction;
        let side = up.cross(across);
        let wedges: Vec<usize> = (0..puzzle.pieces.len())
            .filter(|&p| puzzle.pieces[p].layers[0] != 1)
            .collect();
        let middle: Vec<usize> = (0..puzzle.pieces.len())
            .filter(|&p| puzzle.pieces[p].layers[0] == 1)
            .collect();
        if wedges.len() != SLOTS || middle.len() != 2 {
            return Err("not 24 wedges round a middle layer of two halves".into());
        }
        let (right, left) = if puzzle.pieces[middle[0]].layers[1] == 0 {
            (middle[0], middle[1])
        } else {
            (middle[1], middle[0])
        };
        // A piece's centre at home: the mean of its cell's vertices.
        let centre = |p: usize| {
            let mut points: Vec<Vec3> = Vec::new();
            for face in &puzzle.pieces[p].cell {
                for &v in &face.polygon.vertices {
                    if !points.iter().any(|w| w.close_to(v)) {
                        points.push(v);
                    }
                }
            }
            points.iter().fold(Vec3::default(), |a, &v| a + v) * (1.0 / points.len() as f64)
        };
        let sector = 30f64.to_radians();
        let slot_of: Vec<Vec<u8>> = wedges
            .iter()
            .map(|&p| {
                let c = centre(p);
                jam.poses
                    .iter()
                    .map(|pose| {
                        let at = apply(pose, c);
                        let angle = at
                            .dot(side)
                            .atan2(at.dot(across))
                            .rem_euclid(std::f64::consts::TAU);
                        let s = (angle / sector).floor() as usize % 12;
                        (if at.dot(up) > 0.0 { s } else { s + 12 }) as u8
                    })
                    .collect()
            })
            .collect();
        let home: Vec<u8> = slot_of.iter().map(|s| s[0]).collect();
        let mut seen = home.clone();
        seen.sort_unstable();
        if seen != (0..SLOTS as u8).collect::<Vec<_>>() {
            return Err("the wedges do not fill the 24 slots".into());
        }
        for slots in &slot_of {
            let mut distinct = slots.clone();
            distinct.sort_unstable();
            distinct.dedup();
            if distinct.len() != jam.poses.len() {
                return Err("a wedge's poses do not each have their own slot".into());
            }
        }

        // The generators, each checked to move every wedge in every pose by its slot alone.
        let mut turns: Vec<Turn> = Vec::new();
        for layer in [0, 2] {
            for amount in 1..12 {
                turns.push(Turn {
                    axis: 0,
                    layers: layer..=layer,
                    amount,
                });
            }
        }
        turns.push(Turn {
            axis: 1,
            layers: 0..=0,
            amount: 1,
        });
        let mut generators = Vec::with_capacity(turns.len());
        for (index, turn) in turns.iter().enumerate() {
            let axis = &puzzle.axes[turn.axis];
            let layer = *turn.layers.start();
            let rotation = jam.turn_pose(turn.axis, turn.amount) as usize;
            let mut map = [u8::MAX; SLOTS];
            for (w, &p) in wedges.iter().enumerate() {
                for pose in 0..jam.poses.len() as u8 {
                    let after = if within(jam, turn.axis, axis, p, pose, layer) {
                        jam.compose[rotation][pose as usize]
                    } else {
                        pose
                    };
                    let (from, to) = (slot_of[w][pose as usize], slot_of[w][after as usize]);
                    if map[from as usize] == u8::MAX {
                        map[from as usize] = to;
                    } else if map[from as usize] != to {
                        return Err("a turn moves a slot by what lies in it".into());
                    }
                }
            }
            let inverse = if turn.axis == 0 {
                (index / 11) * 11 + (11 - turn.amount as usize)
            } else {
                index
            };
            generators.push(Generator {
                turn: turn.clone(),
                map,
                inverse,
            });
        }
        let (base, pairs) = find_base(&generators).ok_or("no double swap of wedges found")?;
        let (setup_move, setup_from, setup_length) = setups(&generators, pairs);
        Ok(Self {
            wedges,
            slot_of,
            home,
            left,
            right,
            generators,
            base,
            setup_move,
            setup_from,
            setup_length,
        })
    }

    /// Solves `state`: the turns, on the real puzzle, that bring it home. Fails when a hand has
    /// turned the puzzle into a state these turns cannot read (which no turn of it does).
    pub fn solve(&self, puzzle: &CompiledPuzzle, state: &PoseState) -> Result<Vec<Turn>, String> {
        let jam = puzzle.jamming.as_ref().ok_or("not a jamming puzzle")?;
        let slice = puzzle.axes[1].direction;
        // Whether a pose keeps the slice's plane where it was: the middle layer in line.
        let lined_up = |pose: u8| {
            let along = apply(&jam.poses[pose as usize], slice).dot(slice);
            (along.abs() - 1.0).abs() < 1e-6
        };
        // The middle layer turned out of line by a hand comes back first.
        let mut state = state.clone();
        let mut prefix = Vec::new();
        if !lined_up(state.poses[self.left]) {
            let amount = (1..12u32)
                .filter(|&a| {
                    lined_up(
                        jam.compose[jam.turn_pose(0, a) as usize][state.poses[self.left] as usize],
                    )
                })
                .min_by_key(|&a| a.min(12 - a))
                .ok_or("the middle layer cannot be lined up")?;
            let turn = Turn {
                axis: 0,
                layers: 1..=1,
                amount,
            };
            state
                .turn(puzzle, &turn)
                .map_err(|b| format!("the middle layer cannot turn: {b}"))?;
            prefix.push(turn);
        }
        let frame = state.poses[self.left];
        let back = jam.inverse[frame as usize] as usize;
        // A piece's pose in the left half's frame.
        let framed = |p: usize| jam.compose[back][state.poses[p] as usize];

        // at[slot]: the wedge (by index) in it.
        let mut at = [u8::MAX; SLOTS];
        for (w, &p) in self.wedges.iter().enumerate() {
            let slot = self.slot_of[w][framed(p) as usize] as usize;
            if at[slot] != u8::MAX {
                return Err("two wedges in one slot".into());
            }
            at[slot] = w as u8;
        }
        if framed(self.right) != 0 && !lined_up(framed(self.right)) {
            return Err("the middle layer's halves are out of line".into());
        }
        let mut word: Vec<usize> = Vec::new();
        let r = self.generators.len() - 1;
        // Makes a generator on the slots and records it.
        let play = |word: &mut Vec<usize>, at: &mut [u8; SLOTS], g: usize| {
            let map = &self.generators[g].map;
            let mut next = [0; SLOTS];
            for i in 0..SLOTS {
                next[map[i] as usize] = at[i];
            }
            *at = next;
            word.push(g);
        };
        if framed(self.right) != 0 {
            play(&mut word, &mut at, r);
        }
        if odd(&at, &self.home) {
            play(&mut word, &mut at, 0);
        }
        // Wanted: each slot holding the wedge whose home it is.
        let goal = |at: &[u8; SLOTS], i: usize| self.home[at[i] as usize] as usize;
        loop {
            let open: Vec<usize> = (0..SLOTS).filter(|&i| goal(&at, i) != i).collect();
            if open.is_empty() {
                break;
            }
            // Two swaps that each bring a wedge home and do not touch each other: a wedge's slot
            // and its home, then another's. A cycle of three has no second one: it takes a pair
            // at home along, which the next round gives back.
            let mut best: Option<(u8, [u8; 4])> = None;
            // Keeps the quadruple whose setup is shortest so far.
            let mut consider = |t: [u8; 4]| {
                let cost = self.setup_length[quadruple(t)];
                if cost != NONE && best.is_none_or(|(c, _)| cost < c) {
                    best = Some((cost, t));
                }
            };
            // A slot and the home of the wedge in it.
            let pair = |i: usize| [i as u8, goal(&at, i) as u8];
            let home: Vec<u8> = (0..SLOTS as u8)
                .filter(|&x| goal(&at, x as usize) == x as usize)
                .collect();
            for &i in &open {
                let [a, b] = pair(i);
                let mut second = false;
                for &k in &open {
                    let [c, d] = pair(k);
                    if [c, d].iter().all(|x| *x != a && *x != b) {
                        second = true;
                        consider([a, b, c, d]);
                    }
                }
                if !second {
                    for &c in &home {
                        for &d in home.iter().filter(|&&d| d != c) {
                            consider([a, b, c, d]);
                        }
                    }
                }
            }
            let (_, t) = best.ok_or("no swap reaches the wedges left")?;
            let setup = self.setup(t);
            for &g in setup.iter().rev() {
                play(&mut word, &mut at, self.generators[g].inverse);
            }
            for &g in &self.base {
                play(&mut word, &mut at, g);
            }
            for &g in &setup {
                play(&mut word, &mut at, g);
            }
        }
        // Merged and taken back to the real puzzle's frame.
        let turns = merge(word.iter().map(|&g| self.generators[g].turn.clone()));
        let mut out = prefix;
        for turn in turns {
            out.push(unframe(puzzle, &jam.poses[frame as usize], &turn)?);
        }
        Ok(out)
    }

    /// `U`, `D` (each by a twelfth) and `R` as permutations of 26 points: the 24 slots, then
    /// two points that only `R` swaps, the middle layer's flip. What the group they generate is
    /// checked against: 2 · 24! (Jaap Scherphuis), every arrangement of the wedges with either
    /// flip.
    pub fn generators(&self) -> Vec<Vec<u16>> {
        let r = self.generators.len() - 1;
        [0, 11, r]
            .into_iter()
            .map(|g| {
                let mut perm: Vec<u16> = self.generators[g]
                    .map
                    .iter()
                    .map(|&s| u16::from(s))
                    .collect();
                perm.extend(if g == r { [25, 24] } else { [24, 25] });
                perm
            })
            .collect()
    }

    /// The setup that carries the base's pairs onto `t`, first move first.
    fn setup(&self, t: [u8; 4]) -> Vec<usize> {
        let mut moves = Vec::new();
        let mut at = quadruple(t);
        while self.setup_move[at] != NONE {
            moves.push(self.setup_move[at] as usize);
            at = self.setup_from[at] as usize;
        }
        moves.reverse();
        moves
    }
}

/// Whether the wedges stand in an odd permutation of their homes.
fn odd(at: &[u8; SLOTS], home: &[u8]) -> bool {
    let mut seen = [false; SLOTS];
    let mut transpositions = 0;
    for start in 0..SLOTS {
        let mut i = start;
        let mut length: usize = 0;
        while !seen[i] {
            seen[i] = true;
            i = home[at[i] as usize] as usize;
            length += 1;
        }
        transpositions += length.saturating_sub(1);
    }
    transpositions % 2 == 1
}

/// The shortest sequence of the form `R (a,b) R (c,d) R (e,f) R`, where `(a,b)` turns `U` by
/// `a` and `D` by `b`, that swaps exactly two pairs of slots, and the pairs. The even number of
/// `R`s leaves the middle layer as it was.
fn find_base(generators: &[Generator]) -> Option<(Vec<usize>, [u8; 4])> {
    let r = generators.len() - 1;
    let identity: SlotMap = std::array::from_fn(|i| i as u8);
    // (a, b) as generator indices and its map, for every pair, (0, 0) first.
    let mut pairs: Vec<(Vec<usize>, SlotMap)> = Vec::new();
    for a in 0..12 {
        for b in 0..12 {
            let mut word = Vec::new();
            let mut map = identity;
            if a > 0 {
                word.push(a - 1);
                map = then(&map, &generators[a - 1].map);
            }
            if b > 0 {
                word.push(11 + b - 1);
                map = then(&map, &generators[11 + b - 1].map);
            }
            pairs.push((word, map));
        }
    }
    let rm = &generators[r].map;
    let mut best: Option<(Vec<usize>, [u8; 4])> = None;
    for (w1, m1) in pairs.iter().skip(1) {
        let first = then(&then(rm, m1), rm);
        for (w2, m2) in &pairs {
            let second = then(&first, m2);
            for (w3, m3) in pairs.iter().skip(1) {
                let length = w1.len() + w2.len() + w3.len() + 4;
                if best.as_ref().is_some_and(|(b, _)| b.len() <= length) {
                    continue;
                }
                let whole = then(&then(&then(&second, rm), m3), rm);
                let moved: Vec<u8> = (0..SLOTS as u8)
                    .filter(|&i| whole[i as usize] != i)
                    .collect();
                if moved.len() != 4
                    || moved
                        .iter()
                        .any(|&i| whole[whole[i as usize] as usize] != i)
                {
                    continue;
                }
                let a = moved[0];
                let b = whole[a as usize];
                let c = *moved.iter().find(|&&x| x != a && x != b)?;
                let mut word = vec![r];
                word.extend(w1);
                word.push(r);
                word.extend(w2);
                word.push(r);
                word.extend(w3);
                word.push(r);
                best = Some((word, [a, b, c, whole[c as usize]]));
            }
        }
    }
    best
}

/// The shortest setups by breadth-first search over ordered quadruples of slots, from `pairs`:
/// per quadruple, the last move, the quadruple before and the length.
fn setups(generators: &[Generator], pairs: [u8; 4]) -> (Vec<u8>, Vec<u32>, Vec<u8>) {
    let size = SLOTS.pow(4);
    let mut setup_move = vec![NONE; size];
    let mut setup_from = vec![0u32; size];
    let mut setup_length = vec![NONE; size];
    setup_length[quadruple(pairs)] = 0;
    let mut queue = VecDeque::from([pairs]);
    while let Some(t) = queue.pop_front() {
        let from = quadruple(t);
        for (g, generator) in generators.iter().enumerate() {
            let next = t.map(|s| generator.map[s as usize]);
            let at = quadruple(next);
            if setup_length[at] == NONE {
                setup_length[at] = setup_length[from] + 1;
                setup_move[at] = g as u8;
                setup_from[at] = from as u32;
                queue.push_back(next);
            }
        }
    }
    (setup_move, setup_from, setup_length)
}

/// Merges runs of turns on one axis: amounts of the same layers add up, and those that come to
/// nothing go. Repeated until nothing changes, since a run that vanishes brings two together.
fn merge(turns: impl Iterator<Item = Turn>) -> Vec<Turn> {
    let mut current: Vec<Turn> = turns.collect();
    loop {
        let mut out: Vec<Turn> = Vec::with_capacity(current.len());
        let mut i = 0;
        while i < current.len() {
            let axis = current[i].axis;
            let order = if axis == 0 { 12 } else { 2 };
            let mut run: Vec<Turn> = Vec::new();
            while i < current.len() && current[i].axis == axis {
                let t = &current[i];
                match run.iter_mut().find(|r| r.layers == t.layers) {
                    Some(r) => r.amount = (r.amount + t.amount) % order,
                    None => run.push(t.clone()),
                }
                i += 1;
            }
            out.extend(run.into_iter().filter(|t| t.amount != 0));
        }
        if out.len() == current.len() {
            return out;
        }
        current = out;
    }
}

/// A turn made in the frame of the middle layer's left half, which stands in pose `frame`, as
/// the real puzzle makes it: about the axis the frame turns its axis onto, the layers counted
/// from the other end and the amount turned back if that axis points the other way.
fn unframe(puzzle: &CompiledPuzzle, frame: &Matrix, turn: &Turn) -> Result<Turn, String> {
    let direction = apply(frame, puzzle.axes[turn.axis].direction);
    for (b, axis) in puzzle.axes.iter().enumerate() {
        let along = direction.dot(axis.direction);
        let last = axis.layer_count() - 1;
        if (along - 1.0).abs() < 1e-6 {
            return Ok(Turn {
                axis: b,
                ..turn.clone()
            });
        }
        if (along + 1.0).abs() < 1e-6 {
            return Ok(Turn {
                axis: b,
                layers: last - turn.layers.end()..=last - turn.layers.start(),
                amount: (axis.order - turn.amount % axis.order) % axis.order,
            });
        }
    }
    Err("the frame turns an axis onto none".into())
}
