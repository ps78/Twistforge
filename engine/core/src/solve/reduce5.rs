//! True reduction for the 5×5×5: both centre orbits one colour per face, each edge's two wings
//! onto its middle edge (a *tredge*), then the cube solved as the 3×3×3 it has become
//! (docs/m3-plan.md, "The 5×5×5, built"). The 4×4×4's route ([`super::reduce`]), changed where
//! a 5×5×5 differs:
//!
//! - **The middle centres never move.** The searches turn only the outer blocks (a face, or a
//!   face with the layer under it), so the cube is turned once, as a whole, to bring its middle
//!   centres home, and every goal below is the solved cube's.
//! - **Two centre orbits**, the x-centres (the corners of each face's middle 3×3) and the
//!   t-centres (its edges), searched together with the larger of their tables as the bound.
//! - **Each wing pairs with a middle edge.** The middle edges move only with the faces, so a
//!   wing of each set is paired with its middle edge as a 4×4×4's wing is with its partner, by
//!   a table over four of them with their labels forgotten. A whole-cube turn swaps the two
//!   sets and keeps the turns, so one table serves both.
//! - **No PLL parity**, since the middle edges fix the edges' permutation. The wings out of
//!   place make an odd permutation (OLL parity) only after an odd number of wide quarter turns,
//!   so phase 2, the last that makes them, ends even where that is cheap.
//! - **The last wings by pure 3-cycles**, not the last-two-edges sequence, which cycles three
//!   wings on a 5×5×5 and cannot finish two swapped ones.
//!
//! **The phases:**
//!
//! 1. *The `y` colours onto `y`,* both orbits. Any turn. C(24, 8) = 735 471 states per orbit.
//! 2. *The `x` colours onto `x` and the `z` colours onto `z`,* both orbits, and the wings'
//!    parity even: every face, the wide turns of `y`, wide half turns of `x` and `z`. C(16, 8)
//!    = 12 870 per orbit.
//! 3. *Every wing into its set, every middle edge oriented* (as edge orientation on a 3×3×3,
//!    with the `z` faces turned by halves): every face, every wide half turn. C(24, 12) =
//!    2 704 156 and 2¹² = 4 096.
//! 4. *Wings onto middle edges,* four of one set at a time, the closest first, keeping those
//!    already on, until four are left: the faces (`z`'s by halves) and every wide half turn,
//!    which keep phase 3, so a wing that meets its middle edge meets it the right way round.
//!    495 · 11 880 = 5 880 600.
//! 5. *The last wings,* by pure 3-cycles: commutators of an inner slice and a face insertion
//!    (`[r, U' L' U]`), conjugated by turns until every one of the 4 048 3-cycles of wing places
//!    has its shortest, each putting two wings home; the parity sequence first where phase 2
//!    left the parity odd.
//! 6. *The centres,* the t-centres first by face turns and sequences of up to five turns that
//!    keep every tredge, then the x-centres by face turns and the sequences of up to six that
//!    also keep the t-centres, each down an exact cost table over its orbit (70³ arrangements,
//!    all reached). The t-centres' sequences move the x-centres, so of the ways down the
//!    t-centres' table within two turns of the shortest, the one that leaves the x-centres
//!    cheapest is taken.
//! 7. *The 3×3×3:* the cube read by look as a compiled 3×3×3 ([`Skeleton`]) and solved by
//!    two-phase.
//!
//! Where the larger of two tables is too weak a bound for phases 1 and 3 (a few scrambles in a
//! hundred), a search that runs out of nodes is followed by a weighted one, longer but quick.
//! The answer is checked by look like every other (`solve/mod.rs`), and whatever this module
//! cannot do it reports as a failure, so the staged solver and then commutators take over.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::OnceLock;

use crate::appearance::Appearance;
use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::state::State;

use super::SolveError;
use super::moves::{Rotation, TurnMove, apply_turns, block, inverse};
use super::reduce::{
    BINOM, Blocked, MaskMove, NONE, QUADS, Skeleton, bfs, ida, permute, quad_index, quad_unindex,
    rank, unrank,
};

/// The size of cube this module reduces.
const SIZE: usize = 5;
/// Places in each wing set.
const CLASS: usize = 12;
/// Arrangements of one axis's eight centres of an orbit: which four hold one colour.
const AXIS_CENTRES: usize = 70;
/// The longest tredge-keeping centre sequence enumerated.
const MACRO_WORD: usize = 6;
/// The longest of them the t-centres are solved with: they reach every arrangement from four
/// turns, and longer ones make the cost table slow to build for little gain.
const T_WORD: usize = 5;
/// Turns over the shortest the t-centres may take, for a cheaper finish of the x-centres.
const T_SLACK: u32 = 2;
/// Nodes that search expands before it settles for the best found.
const T_VISITS: usize = 50_000;
/// Wings left off their middle edges for the finishing sequences.
const LAST: usize = 4;
/// Nodes one pairing step may visit for one choice of wings before the next is tried.
const STEP_BUDGET: u64 = 1_000_000;
/// Choices of wings a pairing step tries.
const TRIES: usize = 3;
/// Nodes one search may visit before it gives up.
const BUDGET: u64 = 60_000_000;
/// Nodes phase 2 may spend on also making the wings' parity even before it does without.
const PARITY_BUDGET: u64 = 5_000_000;
/// Nodes phases 1 and 3 may spend on their shortest answers before they settle for longer
/// ones.
const EXACT_BUDGET: u64 = 5_000_000;
/// Finishing steps before the finisher gives up (each puts two more wings home, or fixes the
/// parity).
const FINISH_STEPS: usize = 16;
/// The axes, by their index in the cube's definition.
const X: usize = 0;
/// See [`X`].
const Y: usize = 1;
/// See [`X`].
const Z: usize = 2;
/// The x-centres' index among the two centre orbits.
const XC: usize = 0;
/// The t-centres' index among the two centre orbits.
const TC: usize = 1;

/// The orbits of a 5×5×5, found by their shape.
#[derive(Clone, Copy)]
struct Orbits {
    /// The 24 wings.
    wings: usize,
    /// The 12 middle edges.
    midges: usize,
    /// The x-centres, then the t-centres.
    centres: [usize; 2],
}

/// What a turn or a sequence does to the pieces the searches see, read off the solved state:
/// the content of place `p` goes to `target[p]`.
#[derive(Clone)]
struct Effect {
    /// Per centre orbit.
    centres: [[u8; 24]; 2],
    /// The wings.
    wings: [u8; 24],
    /// The middle edges.
    midges: [u8; 12],
    /// The flip a middle edge picks up leaving each place.
    twist: [u8; 12],
}

impl Effect {
    /// The effect of whatever turned the solved puzzle into `s`.
    fn of_state(s: &State, orbits: &Orbits) -> Self {
        let target = |o: usize, out: &mut [u8], twist: Option<&mut [u8]>| {
            let mut tw = twist;
            for (place, &piece) in s.orbits[o].pieces.iter().enumerate() {
                out[piece as usize] = place as u8;
                if let Some(t) = tw.as_deref_mut() {
                    t[piece as usize] = s.orbits[o].orientations[place];
                }
            }
        };
        let mut e = Self {
            centres: [[0; 24]; 2],
            wings: [0; 24],
            midges: [0; 12],
            twist: [0; 12],
        };
        target(orbits.centres[XC], &mut e.centres[XC], None);
        target(orbits.centres[TC], &mut e.centres[TC], None);
        target(orbits.wings, &mut e.wings, None);
        target(orbits.midges, &mut e.midges, Some(&mut e.twist));
        e
    }

    /// `node` after this effect.
    fn apply(&self, node: &Node) -> Node {
        let mut midge = [0u8; 12];
        let mut flip = [0u8; 12];
        for h in 0..12 {
            let p = node.midge[h] as usize;
            midge[h] = self.midges[p];
            flip[h] = node.flip[h] ^ self.twist[p];
        }
        Node {
            centres: [
                permute(&node.centres[XC], &self.centres[XC]),
                permute(&node.centres[TC], &self.centres[TC]),
            ],
            wing: node.wing.map(|w| self.wings[w as usize]),
            midge,
            flip,
        }
    }
}

/// One turn the searches may make.
struct Move {
    /// The turn on the big cube.
    turn: Turn,
    /// Its axis.
    axis: usize,
    /// Which of the axis's four blocks it turns (the tip's face, the far face, the two wide
    /// turns).
    block: usize,
    /// What it does.
    effect: Effect,
    /// [`Effect::centres`] on masks, per orbit.
    centre_mask: [MaskMove; 2],
    /// [`Effect::wings`] on masks.
    wing_mask: MaskMove,
}

impl Move {
    /// Whether this is a face turn (a single outer layer), not a wide one.
    fn is_face(&self) -> bool {
        self.block < 2
    }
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

/// A fixed sequence of turns, with what it does.
struct Sequence {
    /// The turns.
    turns: Vec<Turn>,
    /// What they do.
    effect: Effect,
    /// [`Effect::centres`] on masks, per orbit.
    centre_mask: [MaskMove; 2],
}

impl Sequence {
    /// The sequence of `turns`, its effect read off the solved state.
    fn new(puzzle: &CompiledPuzzle, orbits: &Orbits, turns: Vec<Turn>) -> Self {
        let mut s = State::solved(puzzle);
        apply_turns(puzzle, &mut s, &turns);
        let effect = Effect::of_state(&s, orbits);
        Self {
            turns,
            centre_mask: [
                MaskMove::new(&effect.centres[XC]),
                MaskMove::new(&effect.centres[TC]),
            ],
            effect,
        }
    }
}

/// The searches' model of the cube.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Node {
    /// Per centre orbit: place → the face its colour belongs on.
    centres: [[u8; 24]; 2],
    /// Wing (by home place) → its place now.
    wing: [u8; 24],
    /// Middle edge (by home place) → its place now.
    midge: [u8; 12],
    /// Middle edge (by home place) → its flip.
    flip: [u8; 12],
}

/// One centre orbit's places, by face and axis.
struct CentreOrbit {
    /// Place → the face it lies on.
    face: [u8; 24],
    /// Place → the tip face of its axis: the colour that sits there in the lower-colour mask.
    tip: [u8; 24],
    /// Axis → mask of the places on its two faces.
    axis_mask: [u32; 3],
    /// Axis → its eight places, ascending.
    axis_places: [[u8; 8]; 3],
    /// Place → its index among the sixteen off `y`; `u8::MAX` for places on `y`.
    side_index: [u8; 24],
    /// Axis → byte of a 24-place mask → that byte's places on the axis, as a mask over its
    /// eight.
    compress: Box<[[[u8; 256]; 3]; 3]>,
}

impl CentreOrbit {
    /// The places of a 24-piece centre orbit.
    fn new(
        puzzle: &CompiledPuzzle,
        orbit: usize,
        face_axis: &[usize],
        axis_faces: &[[u8; 2]; 3],
    ) -> Result<Self, String> {
        let mut face = [0u8; 24];
        for (p, f) in face.iter_mut().enumerate() {
            let piece = &puzzle.pieces[puzzle.orbits[orbit].pieces[p]];
            *f = puzzle.stickers[piece.stickers[0]].face as u8;
        }
        let tip = face.map(|f| axis_faces[face_axis[f as usize]][0]);
        let mut axis_mask = [0u32; 3];
        let mut axis_places = [[0u8; 8]; 3];
        let mut filled = [0usize; 3];
        for p in 0..24 {
            let k = face_axis[face[p] as usize];
            axis_mask[k] |= 1 << p;
            if filled[k] < 8 {
                axis_places[k][filled[k]] = p as u8;
            }
            filled[k] += 1;
        }
        if filled != [8, 8, 8] {
            return Err("a centre orbit is not eight to an axis".into());
        }
        let mut side_index = [u8::MAX; 24];
        let mut sides = 0;
        for (p, index) in side_index.iter_mut().enumerate() {
            if axis_mask[Y] & (1 << p) == 0 {
                *index = sides;
                sides += 1;
            }
        }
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
        Ok(Self {
            face,
            tip,
            axis_mask,
            axis_places,
            side_index,
            compress,
        })
    }

    /// The index of a lower-colour mask into a cost table.
    fn index(&self, mask: u32) -> usize {
        (0..3).fold(0, |acc, k| {
            let c = &self.compress[k];
            let m = c[0][(mask & 255) as usize]
                | c[1][((mask >> 8) & 255) as usize]
                | c[2][((mask >> 16) & 255) as usize];
            acc * AXIS_CENTRES + rank(m.into()) as usize
        })
    }

    /// The lower-colour mask of a cost table index.
    fn unindex(&self, index: usize) -> u32 {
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

    /// The places holding the colour of their axis's tip face.
    fn lower(&self, colour: &[u8; 24]) -> u32 {
        (0..24)
            .filter(|&p| colour[p] == self.tip[p])
            .map(|p| 1 << p)
            .sum()
    }
}

/// What [`Reduction5::solve_t_centres`]'s search carries.
struct TSearch {
    /// The most turns a way down the t-centres' table may take.
    limit: u32,
    /// The best found: its total with the x-centres' cost, and its steps.
    best: Option<(u32, Vec<CentreStep>)>,
    /// The steps to the node being searched.
    path: Vec<CentreStep>,
    /// Nodes expanded so far.
    visits: usize,
}

/// One step of the centre phase: a face turn, or a sequence that keeps every tredge.
#[derive(Clone, Copy, Debug)]
enum CentreStep {
    /// A search move, by index.
    Move(usize),
    /// A sequence of the orbit's list, by index.
    Sequence(usize),
}

/// The tables and checks that reduce a 5×5×5, built once per puzzle.
pub struct Reduction5 {
    /// The orbits.
    orbits: Orbits,
    /// Every search move: per axis, the face at the tip, the face at the end, and the two wide
    /// turns, each by a quarter, a half and three quarters.
    moves: Vec<Move>,
    /// The moves of each phase, as indices into `moves`.
    phase1: Vec<usize>,
    /// See [`Reduction5::phase1`].
    phase2: Vec<usize>,
    /// See [`Reduction5::phase1`].
    phase3: Vec<usize>,
    /// See [`Reduction5::phase1`].
    phase4: Vec<usize>,
    /// The face turns, as indices: the centre phase's single steps.
    faces: Vec<usize>,
    /// Face → the axis it lies on.
    face_axis: Vec<usize>,
    /// The two centre orbits' places.
    centre: [CentreOrbit; 2],
    /// Phase 2's moves on each orbit's sixteen side places, in the order of `phase2`.
    side_moves: [Vec<MaskMove>; 2],
    /// Phase 1, per orbit: by rank of the `y` colours' eight places.
    pair_table: [Vec<u8>; 2],
    /// Phase 2, per orbit: by rank of the `x` colours' eight places among the sixteen.
    side_table: [Vec<u8>; 2],
    /// Wing place → its set (0 or 1).
    class_of: [u8; 24],
    /// The places of set 0, as a mask.
    class_mask: u32,
    /// Wing place → its index among its set's places.
    class_index: [u8; 24],
    /// Phase 3: by rank of the set-0 wings' places.
    class_table: Vec<u8>,
    /// Move → the middle edges' flips (bit per place) → after the move.
    eo_moves: Vec<Vec<u16>>,
    /// Phase 3: by the middle edges' flips.
    eo_table: Vec<u8>,
    /// Wing place → the middle edge place of its slot.
    slot: [u8; 24],
    /// Tredge (by its middle edge's home) → its wing of each set.
    wing_of: [[u8; 2]; 12],
    /// Phase 4, per set: four wings and their middle edges, labels forgotten ([`quad_index`]).
    /// Set 1's is empty where [`Reduction5::swap`] reads it from set 0's.
    quad_table: [Vec<u8>; 2],
    /// A whole-cube turn that swaps the wing sets and keeps phase 4's turns, as where it takes
    /// each wing place and each middle edge place.
    swap: Option<([u8; 24], [u8; 12])>,
    /// Wing → middle edge place → flip → the place the wing has when its tredge is whole.
    good_place: [[[u8; 2]; 12]; 24],
    /// The parity sequence turned every way: each swaps the two wings of one tredge.
    parities: Vec<Sequence>,
    /// Pure 3-cycles of wings, by the cycle they make (`[a, b, c]`: the wing at `a` goes to `b`,
    /// at `b` to `c`, at `c` to `a`; the smallest place first): a setup of face turns (as move
    /// indices) and the commutator it conjugates.
    cycles: HashMap<[u8; 3], (Vec<usize>, usize)>,
    /// The commutators [`Reduction5::cycles`] conjugate.
    commutators: Vec<Vec<Turn>>,
    /// Sequences that keep every tredge and move the t-centres.
    t_macros: Vec<Sequence>,
    /// Sequences that keep every tredge and the t-centres (when solved) and move the x-centres.
    x_macros: Vec<Sequence>,
    /// Phase 6, per orbit: the cost of its centres, built on first use.
    costs: [OnceLock<Vec<u8>>; 2],
    /// The solved cube's model.
    solved: Node,
    /// The 3×3×3 the reduced cube is read as.
    skeleton: Skeleton,
}

impl Reduction5 {
    /// Builds every table and checks the sequences and the reading as a 3×3×3. An error says
    /// why this puzzle cannot be reduced (not a 5×5×5, or an appearance whose pieces do not
    /// match a face each).
    pub fn new(puzzle: &CompiledPuzzle, appearance: &Appearance) -> Result<Self, String> {
        if puzzle.axes.len() != 3
            || puzzle
                .axes
                .iter()
                .any(|a| a.order != 4 || a.layer_count() != SIZE)
        {
            return Err("this reduction is built for the 5×5×5".into());
        }
        let find = |size: usize, stickers: usize| -> Vec<usize> {
            (0..puzzle.orbits.len())
                .filter(|&o| {
                    puzzle.orbits[o].pieces.len() == size
                        && puzzle.orbits[o].stickers_per_piece == stickers
                })
                .collect()
        };
        let (wings, midges, mut centres) = (find(24, 2), find(12, 2), find(24, 1));
        if wings.len() != 1 || midges.len() != 1 || centres.len() != 2 {
            return Err("not a 5×5×5's orbits".into());
        }
        // The x-centres lie farther from the middle than the t-centres.
        let reach = |o: usize| {
            let piece = &puzzle.pieces[puzzle.orbits[o].pieces[0]];
            puzzle.stickers[piece.stickers[0]].centroid.length()
        };
        if reach(centres[0]) < reach(centres[1]) {
            centres.swap(0, 1);
        }
        let orbits = Orbits {
            wings: wings[0],
            midges: midges[0],
            centres: [centres[0], centres[1]],
        };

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
        let centre = [
            CentreOrbit::new(puzzle, orbits.centres[XC], &face_axis, &axis_faces)?,
            CentreOrbit::new(puzzle, orbits.centres[TC], &face_axis, &axis_faces)?,
        ];

        // The search moves.
        let mut moves = Vec::new();
        for axis in 0..3 {
            let blocks = [0..=0, SIZE - 1..=SIZE - 1, 0..=1, SIZE - 2..=SIZE - 1];
            for (b, layers) in blocks.into_iter().enumerate() {
                for amount in 1..4 {
                    let turn = block(axis, layers.clone(), amount);
                    let mut s = State::solved(puzzle);
                    TurnMove::new(puzzle, turn.clone()).apply(puzzle, &mut s);
                    let effect = Effect::of_state(&s, &orbits);
                    moves.push(Move {
                        turn,
                        axis,
                        block: b,
                        centre_mask: [
                            MaskMove::new(&effect.centres[XC]),
                            MaskMove::new(&effect.centres[TC]),
                        ],
                        wing_mask: MaskMove::new(&effect.wings),
                        effect,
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
        let faces = select(&|m| m.is_face());

        // Wing sets: the places phase 4's turns connect.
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
                    let q = moves[i].effect.wings[p] as usize;
                    if class_of[q] == u8::MAX {
                        class_of[q] = next;
                        stack.push(q);
                    }
                }
            }
            next += 1;
        }
        if next != 2 {
            return Err("the wings do not fall into two sets".into());
        }
        let class_mask: u32 = (0..24).filter(|&p| class_of[p] == 0).map(|p| 1 << p).sum();
        let mut class_index = [0u8; 24];
        let mut counts = [0u8; 2];
        for p in 0..24 {
            let c = class_of[p] as usize;
            class_index[p] = counts[c];
            counts[c] += 1;
        }
        if counts != [CLASS as u8; 2] {
            return Err("the wing sets are not twelve each".into());
        }
        if phase4
            .iter()
            .any(|&m| moves[m].effect.twist.iter().any(|&t| t != 0))
        {
            return Err("a phase-4 turn flips a middle edge".into());
        }

        // Slots: a wing's slot is the middle edge on the same two faces. Each holds one wing of
        // each set, and by look the three are one edge's.
        let piece_faces = |orbit: usize, place: usize| -> Vec<usize> {
            let mut f: Vec<usize> = puzzle.pieces[puzzle.orbits[orbit].pieces[place]]
                .stickers
                .iter()
                .map(|&s| puzzle.stickers[s].face)
                .collect();
            f.sort_unstable();
            f
        };
        let mut slot = [0u8; 24];
        let mut wing_of = [[u8::MAX; 2]; 12];
        for w in 0..24 {
            let f = piece_faces(orbits.wings, w);
            let m = (0..12)
                .find(|&m| piece_faces(orbits.midges, m) == f)
                .ok_or("a wing lies off every middle edge")?;
            slot[w] = m as u8;
            wing_of[m][class_of[w] as usize] = w as u8;
        }
        if wing_of.iter().flatten().any(|&w| w == u8::MAX) {
            return Err("a slot does not hold a wing of each set".into());
        }
        let colours = |orbit: usize, place: usize| {
            let mut c = appearance.piece_colours(puzzle, puzzle.orbits[orbit].pieces[place]);
            c.sort_unstable();
            c
        };
        let tredges_look_whole = (0..24).all(|w| {
            let c = colours(orbits.wings, w);
            c == colours(orbits.midges, slot[w] as usize)
                && (0..12).filter(|&m| colours(orbits.midges, m) == c).count() == 1
        });
        if !tredges_look_whole {
            return Err("the wings do not match their middle edges by colour".into());
        }

        // Phase 1, per orbit: the eight places of the `y` colours.
        let pair_table: [Vec<u8>; 2] = std::array::from_fn(|i| {
            bfs(
                BINOM[24][8] as usize,
                [rank(centre[i].axis_mask[Y]) as usize],
                |r, out| {
                    let mask = unrank(r as u32, 24, 8);
                    for &m in &phase1 {
                        if out(rank(moves[m].centre_mask[i].apply(mask)) as usize) {
                            return;
                        }
                    }
                },
            )
        });

        // Phase 2, per orbit: the `x` colours' eight places among the sixteen off `y`.
        let mut side_moves: [Vec<MaskMove>; 2] = [Vec::new(), Vec::new()];
        for i in 0..2 {
            for &m in &phase2 {
                let mut map = vec![0u8; 16];
                for p in 0..24 {
                    let from = centre[i].side_index[p];
                    if from != u8::MAX {
                        let to = centre[i].side_index[moves[m].effect.centres[i][p] as usize];
                        if to == u8::MAX {
                            return Err("a phase-2 turn moves a side centre onto y".into());
                        }
                        map[from as usize] = to;
                    }
                }
                side_moves[i].push(MaskMove::new(&map));
            }
        }
        let side_table: [Vec<u8>; 2] = std::array::from_fn(|i| {
            let goal: u32 = (0..24)
                .filter(|&p| centre[i].axis_mask[X] & (1 << p) != 0)
                .map(|p| 1 << centre[i].side_index[p])
                .sum();
            bfs(BINOM[16][8] as usize, [rank(goal) as usize], |r, out| {
                let mask = unrank(r as u32, 16, 8);
                for mm in &side_moves[i] {
                    if out(rank(mm.apply(mask)) as usize) {
                        return;
                    }
                }
            })
        });

        // Phase 3: the set-0 wings' places, and the middle edges' flips.
        let class_table = bfs(
            BINOM[24][12] as usize,
            [rank(class_mask) as usize],
            |r, out| {
                let mask = unrank(r as u32, 24, 12);
                for &m in &phase3 {
                    if out(rank(moves[m].wing_mask.apply(mask)) as usize) {
                        return;
                    }
                }
            },
        );
        let eo_moves: Vec<Vec<u16>> = moves
            .iter()
            .map(|mv| {
                (0..1u32 << 12)
                    .map(|bits| {
                        (0..12).fold(0u16, |out, p| {
                            let b = ((bits >> p) & 1) as u8 ^ mv.effect.twist[p];
                            out | u16::from(b) << mv.effect.midges[p]
                        })
                    })
                    .collect()
            })
            .collect();
        let eo_table = bfs(1 << 12, [0], |bits, out| {
            for &m in &phase3 {
                if out(eo_moves[m][bits] as usize) {
                    return;
                }
            }
        });

        // Phase 4, per set: four wings' set indices, and their middle edges' places.
        let class_places: [Vec<u8>; 2] = [
            (0..24u8).filter(|&p| class_of[p as usize] == 0).collect(),
            (0..24u8).filter(|&p| class_of[p as usize] == 1).collect(),
        ];
        // A whole-cube turn that swaps the two sets and keeps phase 4's turns makes set 1's
        // table set 0's, read through it: half the build.
        let swap = super::moves::rotations(puzzle).iter().find_map(|r| {
            let mut st = State::solved(puzzle);
            apply_turns(puzzle, &mut st, &r.turns);
            let e = Effect::of_state(&st, &orbits);
            let swaps = (0..24).all(|p| class_of[e.wings[p] as usize] != class_of[p]);
            let keeps = phase4.iter().all(|&m| {
                let t = r.rename(&moves[m].turn);
                phase4.iter().any(|&k| moves[k].turn == t)
            });
            (swaps && keeps).then_some((e.wings, e.midges))
        });
        let quad_table: [Vec<u8>; 2] = std::array::from_fn(|c| {
            if c == 1 && swap.is_some() {
                return Vec::new();
            }
            let wing_moves: Vec<Vec<u8>> = phase4
                .iter()
                .map(|&m| {
                    class_places[c]
                        .iter()
                        .map(|&p| class_index[moves[m].effect.wings[p as usize] as usize])
                        .collect()
                })
                .collect();
            let goals: Vec<usize> = (0..BINOM[12][4])
                .map(|r| {
                    let mask = unrank(r, 12, 4);
                    let a: Vec<usize> = (0..12).filter(|&i| mask & (1 << i) != 0).collect();
                    let b: Vec<usize> = a
                        .iter()
                        .map(|&i| slot[class_places[c][i] as usize] as usize)
                        .collect();
                    quad_index([a[0], a[1], a[2], a[3]], [b[0], b[1], b[2], b[3]])
                })
                .collect();
            bfs(QUADS, goals, |i, out| {
                let (a, b) = quad_unindex(i);
                for (j, &m) in phase4.iter().enumerate() {
                    let mm = &moves[m].effect.midges;
                    if out(quad_index(
                        a.map(|x| wing_moves[j][x] as usize),
                        b.map(|x| mm[x] as usize),
                    )) {
                        return;
                    }
                }
            })
        });

        // Where a wing is when its tredge is whole: each tredge carried by the face turns from
        // home to every place and flip of its middle edge.
        let mut good_place = [[[u8::MAX; 2]; 12]; 24];
        for (e, ws) in wing_of.iter().enumerate() {
            let start = (e as u8, 0u8, ws[0], ws[1]);
            let mut stack = vec![start];
            good_place[ws[0] as usize][e][0] = ws[0];
            good_place[ws[1] as usize][e][0] = ws[1];
            while let Some((p, f, a, b)) = stack.pop() {
                for &m in &faces {
                    let eff = &moves[m].effect;
                    let next = (
                        eff.midges[p as usize],
                        f ^ eff.twist[p as usize],
                        eff.wings[a as usize],
                        eff.wings[b as usize],
                    );
                    let seen = good_place[ws[0] as usize][next.0 as usize][next.1 as usize];
                    if seen == u8::MAX {
                        good_place[ws[0] as usize][next.0 as usize][next.1 as usize] = next.2;
                        good_place[ws[1] as usize][next.0 as usize][next.1 as usize] = next.3;
                        stack.push(next);
                    }
                }
            }
        }
        if good_place.iter().flatten().flatten().any(|&p| p == u8::MAX) {
            return Err("the face turns do not take a tredge everywhere".into());
        }

        let skeleton = Skeleton::new(puzzle, appearance, SIZE)?;
        let mut reduction = Self {
            orbits,
            moves,
            phase1,
            phase2,
            phase3,
            phase4,
            faces,
            face_axis,
            centre,
            side_moves,
            pair_table,
            side_table,
            class_of,
            class_mask,
            class_index,
            class_table,
            eo_moves,
            eo_table,
            slot,
            wing_of,
            quad_table,
            swap,
            good_place,
            parities: Vec::new(),
            cycles: HashMap::new(),
            commutators: Vec::new(),
            t_macros: Vec::new(),
            x_macros: Vec::new(),
            costs: [OnceLock::new(), OnceLock::new()],
            solved: Node {
                centres: [[0; 24]; 2],
                wing: [0; 24],
                midge: [0; 12],
                flip: [0; 12],
            },
            skeleton,
        };
        reduction.solved = reduction.node(&State::solved(puzzle));
        reduction.build_sequences(puzzle)?;
        Ok(reduction)
    }

    /// The turns of a sequence written in the puzzle's own notation.
    fn parse(puzzle: &CompiledPuzzle, text: &str) -> Result<Vec<Turn>, String> {
        crate::notation::parse(puzzle, text)
            .map_err(|e| format!("{text}: {e:?}"))
            .map(|moves| moves.iter().map(|m| m.turn(puzzle)).collect())
    }

    /// Builds and checks the parity sequence, the wing 3-cycles and the centre sequences.
    fn build_sequences(&mut self, puzzle: &CompiledPuzzle) -> Result<(), String> {
        let solved = self.solved;
        let rotations = super::moves::rotations(puzzle);

        // The parity sequence swaps a tredge's two wings, keeping the centres and every other
        // wing.
        let parity = Self::parse(puzzle, "Rw2 B2 U2 Lw U2 Rw' U2 Rw U2 F2 Rw F2 Lw' B2 Rw2")?;
        let mut seen = std::collections::HashSet::new();
        for r in &rotations {
            let turns: Vec<Turn> = parity.iter().map(|t| r.rename(t)).collect();
            let seq = Sequence::new(puzzle, &self.orbits, turns);
            let n = seq.effect.apply(&solved);
            if n.centres != solved.centres || self.good(&n) != 22 {
                return Err("the parity sequence does not swap just two wings".into());
            }
            if seen.insert(seq.effect.wings) {
                self.parities.push(seq);
            }
        }
        self.build_cycles(puzzle)?;

        // The centre sequences: words of phase-4 moves that begin and end with a wide turn and
        // keep every tredge, the shortest for each effect on the centres.
        let identity: [u8; 24] = std::array::from_fn(|p| p as u8);
        let start = Effect {
            centres: [identity; 2],
            wings: identity,
            midges: std::array::from_fn(|p| p as u8),
            twist: [0; 12],
        };
        let mut best: HashMap<[[u8; 24]; 2], Vec<usize>> = HashMap::new();
        self.enumerate_words(&mut Vec::new(), &start, &mut best);
        let mut words: Vec<([[u8; 24]; 2], Vec<usize>)> = best.into_iter().collect();
        words.sort_by(|a, b| (a.1.len(), &a.1).cmp(&(b.1.len(), &b.1)));
        let keeps_faces = |orbit: &CentreOrbit, perm: &[u8; 24]| {
            (0..24).all(|p| orbit.face[perm[p] as usize] == orbit.face[p])
        };
        let mut t_seen = std::collections::HashSet::new();
        let mut x_seen = std::collections::HashSet::new();
        for (effect, word) in &words {
            let turns: Vec<Turn> = word.iter().map(|&m| self.moves[m].turn.clone()).collect();
            if word.len() <= T_WORD && effect[TC] != identity && t_seen.insert(effect[TC]) {
                self.t_macros
                    .push(Sequence::new(puzzle, &self.orbits, turns.clone()));
            }
            if keeps_faces(&self.centre[TC], &effect[TC])
                && effect[XC] != identity
                && x_seen.insert(effect[XC])
            {
                self.x_macros
                    .push(Sequence::new(puzzle, &self.orbits, turns));
            }
        }
        if self.t_macros.is_empty() || self.x_macros.is_empty() {
            return Err("no sequences keep the tredges and move the centres".into());
        }
        Ok(())
    }

    /// Extends `word` by phase-4 moves up to [`MACRO_WORD`] long (`effect` is what it does),
    /// recording every word that begins and ends wide and keeps every tredge, shortest first
    /// for each effect on the centres.
    fn enumerate_words(
        &self,
        word: &mut Vec<usize>,
        effect: &Effect,
        best: &mut HashMap<[[u8; 24]; 2], Vec<usize>>,
    ) {
        if let Some(&last) = word.last() {
            let keeps = (0..24).all(|h| {
                self.slot[effect.wings[h] as usize] == effect.midges[self.slot[h] as usize]
            });
            if word.len() >= 2 && !self.moves[last].is_face() && keeps {
                let shorter = best
                    .get(&effect.centres)
                    .is_none_or(|w| w.len() > word.len());
                if shorter {
                    best.insert(effect.centres, word.clone());
                }
            }
        }
        if word.len() == MACRO_WORD {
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
            let e = &mv.effect;
            let next = Effect {
                centres: [
                    effect.centres[XC].map(|t| e.centres[XC][t as usize]),
                    effect.centres[TC].map(|t| e.centres[TC][t as usize]),
                ],
                wings: effect.wings.map(|t| e.wings[t as usize]),
                midges: effect.midges.map(|t| e.midges[t as usize]),
                twist: [0; 12],
            };
            word.push(m);
            self.enumerate_words(word, &next, best);
            word.pop();
        }
    }

    /// The searches' model of a state.
    fn node(&self, state: &State) -> Node {
        let mut node = Node {
            centres: [[0; 24]; 2],
            wing: [0; 24],
            midge: [0; 12],
            flip: [0; 12],
        };
        for i in 0..2 {
            let pieces = &state.orbits[self.orbits.centres[i]].pieces;
            node.centres[i] = std::array::from_fn(|p| self.centre[i].face[pieces[p] as usize]);
        }
        for (place, &piece) in state.orbits[self.orbits.wings].pieces.iter().enumerate() {
            node.wing[piece as usize] = place as u8;
        }
        let midges = &state.orbits[self.orbits.midges];
        for (place, &piece) in midges.pieces.iter().enumerate() {
            node.midge[piece as usize] = place as u8;
            node.flip[piece as usize] = midges.orientations[place];
        }
        node
    }

    /// `node` after move `m`.
    fn step(&self, node: &Node, m: usize) -> Node {
        self.moves[m].effect.apply(node)
    }

    /// `node` after every move of `path`.
    fn replay(&self, node: &Node, path: &[usize]) -> Node {
        path.iter().fold(*node, |n, &m| self.step(&n, m))
    }

    /// The wings where their tredge's middle edge says they belong.
    fn good(&self, node: &Node) -> usize {
        (0..12)
            .map(|e| {
                let (p, f) = (node.midge[e] as usize, node.flip[e] as usize);
                self.wing_of[e]
                    .iter()
                    .filter(|&&w| node.wing[w as usize] == self.good_place[w as usize][p][f])
                    .count()
            })
            .sum()
    }

    /// Whether tredge `e`'s wing of set `c` is in its middle edge's slot.
    fn paired(&self, node: &Node, c: usize, e: usize) -> bool {
        self.slot[node.wing[self.wing_of[e][c] as usize] as usize] == node.midge[e]
    }

    /// The phase-4 distance for four tredges' wings of set `c`.
    fn pair4(&self, node: &Node, c: usize, es: [usize; 4]) -> u8 {
        let wing = |e: usize| node.wing[self.wing_of[e][c] as usize] as usize;
        match self.swap {
            Some((w, m)) if c == 1 => {
                let a = es.map(|e| self.class_index[w[wing(e)] as usize] as usize);
                let b = es.map(|e| m[node.midge[e] as usize] as usize);
                self.quad_table[0][quad_index(a, b)]
            }
            _ => {
                let a = es.map(|e| self.class_index[wing(e)] as usize);
                let b = es.map(|e| node.midge[e] as usize);
                self.quad_table[c][quad_index(a, b)]
            }
        }
    }

    /// The mask, per orbit, of centre places whose colour belongs on axis `k`'s faces.
    fn axis_colours(&self, node: &Node, k: usize) -> [u32; 2] {
        std::array::from_fn(|i| {
            (0..24)
                .filter(|&p| self.face_axis[node.centres[i][p] as usize] == k)
                .map(|p| 1 << p)
                .sum()
        })
    }

    /// The cost of orbit `i`'s centres from each arrangement, by face turns and its
    /// sequences, built on first use: a breadth-first search by cost from the solved
    /// arrangement (every step's inverse is a step as long, so costs out are costs in).
    fn costs(&self, i: usize) -> &[u8] {
        self.costs[i].get_or_init(|| {
            let orbit = &self.centre[i];
            let mut cost = vec![NONE; AXIS_CENTRES.pow(3)];
            let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); 96];
            let goal = orbit.index(orbit.lower(&self.solved.centres[i]));
            cost[goal] = 0;
            buckets[0].push(goal as u32);
            for d in 0..buckets.len() {
                let here = std::mem::take(&mut buckets[d]);
                for idx in here {
                    if usize::from(cost[idx as usize]) != d {
                        continue;
                    }
                    let mask = orbit.unindex(idx as usize);
                    for (next, c) in self.centre_steps(i, mask) {
                        let j = orbit.index(next);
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

    /// The sequences of orbit `i`'s centre phase.
    fn macros(&self, i: usize) -> &[Sequence] {
        if i == TC {
            &self.t_macros
        } else {
            &self.x_macros
        }
    }

    /// Every step of orbit `i`'s centre phase from a lower-colour mask: the mask it leads to and
    /// its cost in turns, faces first, in the order [`CentreStep`] names them.
    fn centre_steps(&self, i: usize, mask: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        let faces = self
            .faces
            .iter()
            .map(move |&m| (self.moves[m].centre_mask[i].apply(mask), 1));
        let sequences = self
            .macros(i)
            .iter()
            .map(move |s| (s.centre_mask[i].apply(mask), s.turns.len() as u32));
        faces.chain(sequences)
    }

    /// Solves orbit `i`'s centres down its cost table.
    fn solve_centres(&self, i: usize, colour: &[u8; 24]) -> Result<Vec<CentreStep>, SolveError> {
        let orbit = &self.centre[i];
        let costs = self.costs(i);
        let mut mask = orbit.lower(colour);
        let mut path = Vec::new();
        loop {
            let d = costs[orbit.index(mask)];
            if d == NONE {
                return Err(SolveError::Failed(
                    "the centres cannot be solved keeping the tredges".into(),
                ));
            }
            if d == 0 {
                return Ok(path);
            }
            let (k, next) = self
                .centre_steps(i, mask)
                .enumerate()
                .find(|&(_, (next, c))| {
                    let e = costs[orbit.index(next)];
                    e != NONE && u32::from(e) + c == u32::from(d)
                })
                .map(|(k, (next, _))| (k, next))
                .expect("a cost table always has a way down");
            path.push(if k < self.faces.len() {
                CentreStep::Move(self.faces[k])
            } else {
                CentreStep::Sequence(k - self.faces.len())
            });
            mask = next;
        }
    }

    /// The t-centres' steps: of the ways down their cost table within [`T_SLACK`] turns of
    /// the shortest, the one that leaves the x-centres cheapest to finish by their own cost
    /// table (the t-centres' sequences move the x-centres, so the shortest way for the
    /// t-centres alone can leave the x-centres far from done).
    fn solve_t_centres(&self, node: &Node) -> Result<Vec<CentreStep>, SolveError> {
        let start = (
            self.centre[TC].lower(&node.centres[TC]),
            self.centre[XC].lower(&node.centres[XC]),
        );
        let d = self.costs(TC)[self.centre[TC].index(start.0)];
        if d == NONE {
            return Err(SolveError::Failed(
                "the centres cannot be solved keeping the tredges".into(),
            ));
        }
        let mut search = TSearch {
            limit: u32::from(d) + T_SLACK,
            best: None,
            path: Vec::new(),
            visits: 0,
        };
        self.t_dfs(start, 0, &mut search);
        search
            .best
            .map(|(_, path)| path)
            .ok_or_else(|| SolveError::Failed("no way down the t-centres' table was found".into()))
    }

    /// One node of [`Reduction5::solve_t_centres`]'s search: the t- and x-centres as
    /// lower-colour masks, `g` turns from the start.
    fn t_dfs(&self, (t, x): (u32, u32), g: u32, search: &mut TSearch) {
        let (tc, xc) = (self.costs(TC), self.costs(XC));
        let (to, xo) = (&self.centre[TC], &self.centre[XC]);
        if tc[to.index(t)] == 0 {
            let total = g + u32::from(xc[xo.index(x)]);
            if search.best.as_ref().is_none_or(|b| total < b.0) {
                search.best = Some((total, search.path.clone()));
            }
            return;
        }
        if search.visits >= T_VISITS {
            return;
        }
        search.visits += 1;
        // The steps that stay within the limit, the most promising first.
        let faces = self.faces.iter().enumerate().map(|(k, &m)| {
            let cm = &self.moves[m].centre_mask;
            (CentreStep::Move(m), k, cm[TC].apply(t), cm[XC].apply(x), 1)
        });
        let sequences = self.t_macros.iter().enumerate().map(|(k, s)| {
            let cm = &s.centre_mask;
            (
                CentreStep::Sequence(k),
                k,
                cm[TC].apply(t),
                cm[XC].apply(x),
                s.turns.len() as u32,
            )
        });
        let mut children: Vec<(u32, u32, CentreStep, u32, u32)> = Vec::new();
        for (step, _, nt, nx, c) in faces.chain(sequences) {
            let e = tc[to.index(nt)];
            if e == NONE {
                continue;
            }
            let reach = g + c + u32::from(e);
            let bound = search.best.as_ref().map_or(u32::MAX, |b| b.0);
            if reach > search.limit || reach >= bound {
                continue;
            }
            children.push((reach, u32::from(xc[xo.index(nx)]), step, nt, nx));
        }
        children.sort_by_key(|c| (c.0 + c.1, c.0));
        for (reach, _, step, nt, nx) in children {
            let bound = search.best.as_ref().map_or(u32::MAX, |b| b.0);
            if reach >= bound {
                continue;
            }
            let cost = match step {
                CentreStep::Move(_) => 1,
                CentreStep::Sequence(k) => self.t_macros[k].turns.len() as u32,
            };
            search.path.push(step);
            self.t_dfs((nt, nx), g + cost, search);
            search.path.pop();
        }
    }

    /// Finds pure 3-cycles of wings: commutators `[A, B]` of an inner slice turn `A` and a face
    /// turn or a face turn conjugated by another (`B`, as in `[r, U' L' U]`), kept where they
    /// move three wings and nothing else (no centre at all, so that any turn may conjugate
    /// them), then conjugated by turns, each conjugation two turns longer, the shortest for
    /// each cycle. Every one of the 24 · 23 · 22 / 3 cycles must be found.
    fn build_cycles(&mut self, puzzle: &CompiledPuzzle) -> Result<(), String> {
        let identity24: [u8; 24] = std::array::from_fn(|p| p as u8);
        let solved_state = State::solved(puzzle);
        let mut inserts: Vec<Vec<Turn>> = Vec::new();
        for &y in &self.faces {
            inserts.push(vec![self.moves[y].turn.clone()]);
            for &x in &self.faces {
                if self.moves[x].axis != self.moves[y].axis {
                    let tx = self.moves[x].turn.clone();
                    inserts.push(vec![
                        tx.clone(),
                        self.moves[y].turn.clone(),
                        inverse(puzzle, &tx),
                    ]);
                }
            }
        }
        let slices: Vec<Turn> = (0..3)
            .flat_map(|axis| {
                [1, SIZE - 2]
                    .into_iter()
                    .flat_map(move |l| [1, 3].map(|a| block(axis, l..=l, a)))
            })
            .collect();
        let invert =
            |w: &[Turn]| -> Vec<Turn> { w.iter().rev().map(|t| inverse(puzzle, t)).collect() };
        let mut base: HashMap<[u8; 3], usize> = HashMap::new();
        for a in &slices {
            for b in &inserts {
                for order in 0..2 {
                    let (first, second) = if order == 0 {
                        (vec![a.clone()], b.clone())
                    } else {
                        (b.clone(), vec![a.clone()])
                    };
                    let mut turns = first.clone();
                    turns.extend(second.iter().cloned());
                    turns.extend(invert(&first));
                    turns.extend(invert(&second));
                    let mut st = solved_state.clone();
                    apply_turns(puzzle, &mut st, &turns);
                    let pure = (0..puzzle.orbits.len())
                        .filter(|&o| {
                            o != self.orbits.wings
                                && !self.orbits.centres.contains(&o)
                                && puzzle.orbits[o].stickers_per_piece > 1
                        })
                        .all(|o| st.orbits[o] == solved_state.orbits[o]);
                    let effect = Effect::of_state(&st, &self.orbits);
                    if !pure || effect.centres != [identity24; 2] {
                        continue;
                    }
                    let Some(key) = Self::cycle_of(&effect.wings) else {
                        continue;
                    };
                    if let std::collections::hash_map::Entry::Vacant(v) = base.entry(key) {
                        v.insert(self.commutators.len());
                        self.commutators.push(turns);
                    }
                }
            }
        }
        if self.commutators.is_empty() {
            return Err("no commutator cycles three wings".into());
        }
        // Conjugated: a turn M, then a cycle, then M undone cycles the places M takes to the
        // cycle's, two turns longer. The shortest for every cycle, by cost from the
        // commutators' own (setups are kept first turn first).
        let from: Vec<[u8; 24]> = self
            .moves
            .iter()
            .map(|m| {
                let mut f = [0u8; 24];
                for p in 0..24 {
                    f[m.effect.wings[p] as usize] = p as u8;
                }
                f
            })
            .collect();
        let length =
            |entry: &(Vec<usize>, usize)| 2 * entry.0.len() + self.commutators[entry.1].len();
        let mut queue = std::collections::BinaryHeap::new();
        for (key, &c) in &base {
            let entry = (Vec::new(), c);
            queue.push(std::cmp::Reverse((length(&entry), *key)));
            self.cycles.insert(*key, entry);
        }
        while let Some(std::cmp::Reverse((len, key))) = queue.pop() {
            let entry = self.cycles[&key].clone();
            if length(&entry) < len {
                continue;
            }
            for (m, f) in from.iter().enumerate() {
                let Some(k) = Self::cycle_of(&Self::cycle_targets(key.map(|p| f[p as usize])))
                else {
                    continue;
                };
                let mut setup = vec![m];
                setup.extend(entry.0.iter().copied());
                let next = (setup, entry.1);
                if self.cycles.get(&k).is_none_or(|e| length(e) > len + 2) {
                    queue.push(std::cmp::Reverse((len + 2, k)));
                    self.cycles.insert(k, next);
                }
            }
        }
        if self.cycles.len() != 24 * 23 * 22 / 3 {
            return Err("the commutators do not reach every 3-cycle of wings".into());
        }
        Ok(())
    }

    /// The places a 3-cycle sends each place to.
    fn cycle_targets(cycle: [u8; 3]) -> [u8; 24] {
        let mut t: [u8; 24] = std::array::from_fn(|p| p as u8);
        t[cycle[0] as usize] = cycle[1];
        t[cycle[1] as usize] = cycle[2];
        t[cycle[2] as usize] = cycle[0];
        t
    }

    /// The 3-cycle a wing permutation is, smallest place first; `None` where it is not one.
    fn cycle_of(targets: &[u8; 24]) -> Option<[u8; 3]> {
        let moved: Vec<u8> = (0..24u8).filter(|&p| targets[p as usize] != p).collect();
        if moved.len() != 3 {
            return None;
        }
        let a = moved[0];
        let b = targets[a as usize];
        let c = targets[b as usize];
        (targets[c as usize] == a).then_some([a, b, c])
    }

    /// The turns of the 3-cycle `cycle` (smallest place first): its setup, its commutator,
    /// the setup undone.
    fn cycle_turns(&self, puzzle: &CompiledPuzzle, cycle: [u8; 3]) -> Option<Vec<Turn>> {
        let (setup, c) = self.cycles.get(&cycle)?;
        let mut turns: Vec<Turn> = setup.iter().map(|&m| self.moves[m].turn.clone()).collect();
        turns.extend(self.commutators[*c].iter().cloned());
        turns.extend(
            setup
                .iter()
                .rev()
                .map(|&m| inverse(puzzle, &self.moves[m].turn)),
        );
        Some(turns)
    }

    /// The cycles of the wings out of place: each place to the place its wing belongs, where
    /// its tredge's middle edge says.
    fn wing_cycles(&self, node: &Node) -> Vec<Vec<u8>> {
        let mut to: [u8; 24] = std::array::from_fn(|p| p as u8);
        for e in 0..12 {
            let (p, f) = (node.midge[e] as usize, node.flip[e] as usize);
            for &w in &self.wing_of[e] {
                to[node.wing[w as usize] as usize] = self.good_place[w as usize][p][f];
            }
        }
        let mut cycles: Vec<Vec<u8>> = Vec::new();
        let mut done = [false; 24];
        for start in 0..24 {
            if done[start] || to[start] as usize == start {
                continue;
            }
            let mut c = Vec::new();
            let mut p = start;
            while !done[p] {
                done[p] = true;
                c.push(p as u8);
                p = to[p] as usize;
            }
            cycles.push(c);
        }
        cycles
    }

    /// Whether the wings out of place make an odd permutation (OLL parity). Face turns move
    /// whole tredges and the wide half turns move the wings evenly, so only a wide quarter
    /// turn changes it: phase 2 settles it, and phases 3 and 4 keep it.
    fn odd_wings(&self, node: &Node) -> bool {
        self.wing_cycles(node)
            .iter()
            .map(|c| c.len() - 1)
            .sum::<usize>()
            % 2
            == 1
    }

    /// The next finishing sequence for a node whose wings are not all home: where the wings
    /// out of place make an odd permutation, the parity sequence that puts the most wings home;
    /// otherwise a 3-cycle that puts two home (along a cycle of three or more, or across two
    /// swaps).
    fn finish_step(&self, puzzle: &CompiledPuzzle, node: &Node) -> Option<Vec<Turn>> {
        let cycles = self.wing_cycles(node);
        let odd = cycles.iter().map(|c| c.len() - 1).sum::<usize>() % 2 == 1;
        if odd {
            return self
                .parities
                .iter()
                .max_by_key(|seq| self.good(&seq.effect.apply(node)))
                .map(|seq| seq.turns.clone());
        }
        let mut options: Vec<[u8; 3]> = Vec::new();
        for c in cycles.iter().filter(|c| c.len() >= 3) {
            for i in 0..c.len() {
                options.push([c[i], c[(i + 1) % c.len()], c[(i + 2) % c.len()]]);
            }
        }
        let pairs: Vec<&Vec<u8>> = cycles.iter().filter(|c| c.len() == 2).collect();
        for (i, a) in pairs.iter().enumerate() {
            for b in &pairs[i + 1..] {
                for (x, y) in [(a[0], a[1]), (a[1], a[0])] {
                    options.push([x, y, b[0]]);
                    options.push([x, y, b[1]]);
                }
            }
        }
        options
            .into_iter()
            .filter_map(|o| Self::cycle_of(&Self::cycle_targets(o)))
            .filter_map(|k| self.cycle_turns(puzzle, k))
            .min_by_key(|t| t.len())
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
        let moves = &self.moves;

        // The frame: the middle centres home.
        let (frame, _) = self.skeleton.framed(puzzle, appearance, rotations, state)?;
        let mut s = state.clone();
        apply_turns(puzzle, &mut s, &rotations[frame].turns);
        let mut node = self.node(&s);
        let mut path: Vec<usize> = Vec::new();

        // Phase 1: the `y` colours onto `y`, both orbits.
        let start: (u32, u32) = {
            let m = self.axis_colours(&node, Y);
            (m[0], m[1])
        };
        // The larger of the two orbits' distances is a weak bound where both are far, so a
        // search that runs out of nodes is followed by a weighted one ([`joint`]).
        let mut p1 = Err(SolveError::Failed(String::new()));
        for weighted in [false, true] {
            p1 = ida(
                moves,
                &self.phase1,
                start,
                &|&(a, b), i| {
                    let cm = &moves[i].centre_mask;
                    (cm[0].apply(a), cm[1].apply(b))
                },
                &|&(a, b)| {
                    let (da, db) = (
                        self.pair_table[0][rank(a) as usize],
                        self.pair_table[1][rank(b) as usize],
                    );
                    joint(da, db, weighted)
                },
                &|&(a, b), _| a == self.centre[0].axis_mask[Y] && b == self.centre[1].axis_mask[Y],
                if weighted { BUDGET } else { EXACT_BUDGET },
                &mut nodes,
                on_progress,
            );
            if !matches!(p1, Err(SolveError::Failed(_))) {
                break;
            }
        }
        let p1 = p1?;
        node = self.replay(&node, &p1);
        path.extend(p1);

        // Phase 2: the `x` colours onto `x`, ending with the wings' parity even, so that the
        // last wings never need the parity sequence.
        let side = |i: usize, mask: u32| -> Result<u32, SolveError> {
            let mut m = 0;
            for (p, &s) in self.centre[i].side_index.iter().enumerate() {
                if mask & (1 << p) != 0 {
                    if s == u8::MAX {
                        return Err(SolveError::Failed("phase 1 left a side colour on y".into()));
                    }
                    m |= 1 << s;
                }
            }
            Ok(m)
        };
        let colours = self.axis_colours(&node, X);
        let start = (side(0, colours[0])?, side(1, colours[1])?);
        let mut side_at = vec![0usize; moves.len()];
        for (j, &m) in self.phase2.iter().enumerate() {
            side_at[m] = j;
        }
        let start2 = node;
        let step2 = |&(a, b): &(u32, u32), i: usize| {
            (
                self.side_moves[0][side_at[i]].apply(a),
                self.side_moves[1][side_at[i]].apply(b),
            )
        };
        let bound2 = |&(a, b): &(u32, u32)| {
            self.side_table[0][rank(a) as usize].max(self.side_table[1][rank(b) as usize])
        };
        // Where the even parity costs too much search, the finisher's parity sequence does it.
        let mut p2 = Err(SolveError::Failed(String::new()));
        for even in [true, false] {
            p2 = ida(
                moves,
                &self.phase2,
                start,
                &step2,
                &bound2,
                &|&m: &(u32, u32), p: &[usize]| {
                    bound2(&m) == 0 && !(even && self.odd_wings(&self.replay(&start2, p)))
                },
                if even { PARITY_BUDGET } else { BUDGET },
                &mut nodes,
                on_progress,
            );
            if !matches!(p2, Err(SolveError::Failed(_))) {
                break;
            }
        }
        let p2 = p2?;
        node = self.replay(&node, &p2);
        path.extend(p2);

        // Phase 3: every wing into its set, every middle edge oriented.
        let class: u32 = (0..24)
            .filter(|&h| self.class_of[h] == 0)
            .map(|h| 1u32 << node.wing[h])
            .sum();
        let eo: u16 = (0..12).fold(0, |b, h| b | u16::from(node.flip[h]) << node.midge[h]);
        let mut p3 = Err(SolveError::Failed(String::new()));
        for weighted in [false, true] {
            p3 = ida(
                moves,
                &self.phase3,
                (class, eo),
                &|&(c, e), i| (moves[i].wing_mask.apply(c), self.eo_moves[i][e as usize]),
                &|&(c, e)| {
                    let (dc, de) = (
                        self.class_table[rank(c) as usize],
                        self.eo_table[e as usize],
                    );
                    joint(dc, de, weighted)
                },
                &|&(c, e), _| c == self.class_mask && e == 0,
                if weighted { BUDGET } else { EXACT_BUDGET },
                &mut nodes,
                on_progress,
            );
            if !matches!(p3, Err(SolveError::Failed(_))) {
                break;
            }
        }
        let p3 = p3?;
        node = self.replay(&node, &p3);
        path.extend(p3);

        // Phase 4: wings onto their middle edges, four of a set at a time.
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
        loop {
            let unpaired: [Vec<usize>; 2] =
                std::array::from_fn(|c| (0..12).filter(|&e| !self.paired(&node, c, e)).collect());
            if unpaired[0].len() + unpaired[1].len() <= LAST {
                break;
            }
            let mut candidates: Vec<(u8, usize, [usize; 4])> = Vec::new();
            for (c, list) in unpaired.iter().enumerate() {
                let n = list.len();
                for i in 0..n {
                    for j in i + 1..n {
                        for k in j + 1..n {
                            for l in k + 1..n {
                                let t = [list[i], list[j], list[k], list[l]];
                                candidates.push((self.pair4(&node, c, t), c, t));
                            }
                        }
                    }
                }
            }
            candidates.sort();
            let kept: Vec<(usize, [usize; 4])> = (0..2)
                .flat_map(|c| {
                    let paired: Vec<usize> =
                        (0..12).filter(|&e| self.paired(&node, c, e)).collect();
                    group(&paired).into_iter().map(move |g| (c, g))
                })
                .collect();
            let start = node;
            let mut found = None;
            for &(_, c, t) in candidates.iter().take(TRIES) {
                let attempt = ida(
                    moves,
                    &self.phase4,
                    start,
                    &|n: &Node, i| self.step(n, i),
                    &|n: &Node| {
                        let mut h = self.pair4(n, c, t);
                        for &(kc, g) in &kept {
                            if h == NONE {
                                break;
                            }
                            h = h.max(self.pair4(n, kc, g));
                        }
                        h
                    },
                    &|n: &Node, _| {
                        t.iter().all(|&e| self.paired(n, c, e))
                            && (0..2).all(|kc| {
                                (0..12)
                                    .filter(|&e| self.paired(&start, kc, e))
                                    .all(|e| self.paired(n, kc, e))
                            })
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
            // Where no choice pairs four within its budget, the finisher does the rest.
            let Some(p4) = found else { break };
            node = self.replay(&node, &p4);
            path.extend(p4);
        }

        // From here on the turns are collected as they are, since sequences join the moves.
        let mut turns: Vec<Turn> = path.iter().map(|&m| moves[m].turn.clone()).collect();

        // Phase 5: the last wings, by 3-cycles and the parity sequence.
        let mut steps = 0;
        while self.good(&node) < 24 {
            steps += 1;
            let fix = self
                .finish_step(puzzle, &node)
                .filter(|_| steps <= FINISH_STEPS)
                .ok_or_else(|| SolveError::Failed("the last wings cannot be put home".into()))?;
            let seq = Sequence::new(puzzle, &self.orbits, fix);
            node = seq.effect.apply(&node);
            turns.extend(seq.turns);
        }

        // Phase 6: the t-centres, then the x-centres, by sequences that keep every tredge.
        for i in [TC, XC] {
            let steps = if i == TC {
                self.solve_t_centres(&node)?
            } else {
                self.solve_centres(i, &node.centres[i])?
            };
            for step in steps {
                match step {
                    CentreStep::Move(m) => {
                        node = self.step(&node, m);
                        turns.push(moves[m].turn.clone());
                    }
                    CentreStep::Sequence(k) => {
                        let seq = &self.macros(i)[k];
                        node = seq.effect.apply(&node);
                        turns.extend(seq.turns.iter().cloned());
                    }
                }
            }
        }
        let reduced = node.centres == self.solved.centres && self.good(&node) == 24;
        if !reduced {
            return Err(SolveError::Failed(
                "the cube did not come out reduced".into(),
            ));
        }
        apply_turns(puzzle, &mut s, &turns);

        // The 3×3×3.
        let (r, read) = self.skeleton.framed(puzzle, appearance, rotations, &s)?;
        let small_turns = self.skeleton.solve(&read, target, budget, on_progress)?;
        turns.extend(small_turns.iter().map(|t| rotations[r].rename(t)));
        Ok(turns.iter().map(|t| rotations[frame].rename(t)).collect())
    }
}

/// The bound of a search over two projections with exact tables: the larger distance, or, for
/// a search that settles for a longer answer, the larger plus a third of the smaller (no longer a
/// lower bound, but it steers the search straight down).
fn joint(a: u8, b: u8, weighted: bool) -> u8 {
    if a == NONE || b == NONE {
        NONE
    } else if weighted {
        a.max(b) + a.min(b) / 3
    } else {
        a.max(b)
    }
}
