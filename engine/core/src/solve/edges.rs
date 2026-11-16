//! Pairing the edges of a cube from 6×6×6 once its centres are solved, then the 3×3×3 it has
//! become (docs/m3-plan.md, "The edges from 6×6×6, built").
//!
//! **What may turn.** With the centres solved ([`super::centres`]), a face turn keeps them and
//! moves every edge as a whole. A single inner slice does not keep them: it carries a strip of
//! centres from each of the four faces round its axis to the next. While a slice is turned
//! away, those four faces may still turn, as long as each is back where it was (a whole number
//! of full turns) before the slice turns again; the two faces on the slice's own axis turn
//! freely. When the slice is back, the centres are as they were. That is how people pair
//! edges: slice, replace an edge with face turns, slice back.
//!
//! **One wing orbit at a time.** A wing orbit is the 24 wings at one depth, two to an edge,
//! and only the two slices at that depth move them apart from their edges. So each orbit is
//! paired with the faces and its own two slices per axis, which leaves every other orbit's
//! pairs alone.
//!
//! **Paired with what.** Each wing has an *anchor*: on an odd cube its edge's middle piece; on
//! an even cube the wing of the first orbit on the same side of the same edge, and in that
//! first orbit the other wing of the edge. A wing is paired when it lies where a whole-cube
//! rotation that carries its anchor to where the anchor is now would carry it (a table made
//! from the 24 rotations).
//!
//! **What a sequence does to the pairs.** A sequence under that rule, `M`, with `W` its face
//! turns alone, is `C` then `W`, where `C = M W⁻¹` moves only this orbit's wings, a few of
//! them, and `W` moves whole edges, which changes no pair. So `M` pairs what `C` pairs: its
//! *effect*. A face turn `P` before `M` gives the effect `P C P⁻¹`, at one turn more, and
//! nothing has to be undone after.
//!
//! **The library.** When the solver is built, every sequence up to a length (a face turn one,
//! a slice two) is enumerated and kept by its effect, the shortest for each; then the effects
//! are closed under face turns before them, cheapest first: 3-cycles until all 4 048 of an
//! orbit's places are there (so an even arrangement can always be finished), the others for
//! one turn. A step takes, of the whole library, the effect that pairs the most wings for
//! its length.
//!
//! **Then the 3×3×3**, read by look ([`Skeleton`]) and solved by two-phase. On an even cube
//! the edges may be an odd permutation against the corners; one sequence, checked on the
//! solved cube when the solver is built, swaps two edges.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::ops::ControlFlow;

use crate::appearance::Appearance;
use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::state::State;

use super::SolveError;
use super::coord::parity;
use super::moves::{Rotation, TurnMove, apply_turns, block, single};
use super::reduce::Skeleton;

/// Places in a wing orbit.
const PLACES: usize = 24;
/// "None" among places and pieces.
const NONE: u8 = u8::MAX;
/// The length of a slice turn, in outer block turns.
const SLICE: u32 = 2;
/// The longest sequence enumerated for the library.
const SEED: u32 = 9;
/// The most wings an effect in the library moves.
const SUPPORT: usize = 6;
/// Face turns put before an effect that is no 3-cycle.
const SETUPS: u8 = 1;
/// 3-cycles of an orbit's places.
const CYCLES: usize = PLACES * (PLACES - 1) * (PLACES - 2) / 3;

/// Where each place's content goes.
type Perm = [u8; PLACES];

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

/// How many places a permutation moves.
fn support(a: &Perm) -> usize {
    (0..PLACES).filter(|&p| a[p] as usize != p).count()
}

/// What a turn does to one wing orbit and to its anchors.
#[derive(Clone)]
struct Effect {
    /// Wing place → where its content goes.
    wings: [u8; PLACES],
    /// Anchor place → where its content goes.
    anchors: [u8; PLACES],
    /// How the anchor leaving each place is twisted.
    twists: [u8; PLACES],
}

/// One wing orbit as the search sees it: where each wing is, and where each anchor is and how
/// it is turned.
#[derive(Clone, Copy)]
struct Node {
    /// The wing at each place.
    wings: [u8; PLACES],
    /// The anchor at each place.
    anchors: [u8; PLACES],
    /// How the anchor at each place is turned.
    twists: [u8; PLACES],
}

/// One wing orbit and what pairing it needs.
struct Wings {
    /// Its index among the puzzle's orbits.
    orbit: usize,
    /// The orbit its anchors are in (itself, for an even cube's first orbit).
    anchor_orbit: usize,
    /// Each wing's anchor, [`NONE`] for the wings that are anchors themselves.
    anchor_of: [u8; PLACES],
    /// Per wing: the anchor's place and twist (`place · 2 + twist`) → where the wing belongs.
    target: Vec<[u8; 2 * PLACES]>,
    /// The face turns, `(axis · 2 + end) · 3 + amount − 1`.
    faces: Vec<Effect>,
    /// The slice turns, `(axis · 2 + end) · 3 + amount − 1`.
    slices: Vec<Effect>,
    /// The slices' turns on the cube.
    slice_turns: Vec<Turn>,
    /// For an orbit that anchors itself: per wing and place, its twist there.
    twist_at: Vec<[u8; PLACES]>,
    /// The effects a step chooses from.
    library: Vec<Entry>,
    /// The enumerated sequences the library's effects start from.
    seeds: Vec<Vec<Step>>,
}

/// One effect of the library.
struct Entry {
    /// What it does to the orbit's wings.
    effect: Perm,
    /// Its sequence's length.
    cost: u16,
    /// Face turns before its seed.
    setups: u8,
    /// How it is made.
    origin: Origin,
}

/// How an effect is made.
#[derive(Clone, Copy)]
enum Origin {
    /// An enumerated sequence, by its index among the seeds.
    Seed(u32),
    /// A face turn, then the sequence of another effect.
    Setup {
        /// The face turn.
        face: u8,
        /// The other effect.
        parent: u32,
    },
}

/// A turn of a step's sequence.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    /// A face turn, by its index.
    Face(usize),
    /// A slice turn, by its index.
    Slice(usize),
}

/// The edges solver of one cube size.
pub struct Edges {
    /// The wing orbits, in the order they are paired.
    orbits: Vec<Wings>,
    /// The face turns on the cube, indexed as [`Wings::faces`].
    face_turns: Vec<Turn>,
    /// The 3×3×3 the paired cube is read as.
    skeleton: Skeleton,
    /// On an even cube, the sequence that swaps two edges and keeps everything else.
    swap: Vec<Turn>,
}

/// The enumeration of an orbit's sequences.
struct Enumeration<'a> {
    /// The orbit.
    wings: &'a Wings,
    /// The sequence so far.
    path: Vec<Step>,
    /// The shortest sequence found for each effect, with its length.
    found: HashMap<Perm, (u16, Vec<Step>)>,
}

/// Where an enumeration stands.
#[derive(Clone, Copy)]
struct Place {
    /// What the sequence so far does to the wings.
    all: Perm,
    /// What its face turns alone do.
    faces: Perm,
    /// The axis whose slices are turned away, if any are.
    axis: Option<usize>,
    /// How far each of that axis's two slices is turned.
    away: [u8; 2],
    /// How far each face has turned since a slice last turned.
    turned: [u8; 6],
}

impl Wings {
    /// A node after one of the library's effects: the wings moved, and with them the anchors
    /// where the orbit anchors itself.
    fn after(&self, node: &Node, effect: &Perm) -> Node {
        let mut out = *node;
        for (p, &to) in effect.iter().enumerate() {
            out.wings[to as usize] = node.wings[p];
        }
        if !self.twist_at.is_empty() {
            out.anchors = out.wings;
            for p in 0..PLACES {
                out.twists[p] = self.twist_at[out.wings[p] as usize][p];
            }
        }
        out
    }

    /// Builds the library: the enumerated sequences by their effects, then face turns before
    /// them, cheapest first.
    fn build_library(&mut self) -> Result<(), String> {
        let mut enumeration = Enumeration {
            wings: self,
            path: Vec::new(),
            found: HashMap::new(),
        };
        enumeration.dfs(
            SEED,
            Place {
                all: identity(),
                faces: identity(),
                axis: None,
                away: [0, 0],
                turned: [0; 6],
            },
        );
        let mut found: Vec<(Perm, (u16, Vec<Step>))> = enumeration.found.into_iter().collect();
        // In a fixed order, so the same cube always gets the same library and answers.
        found.sort();
        let mut index: HashMap<Perm, u32> = HashMap::new();
        let mut library = Vec::new();
        let mut seeds = Vec::new();
        let mut queue = BinaryHeap::new();
        for (effect, (cost, path)) in found {
            index.insert(effect, library.len() as u32);
            queue.push(Reverse((cost, library.len() as u32)));
            library.push(Entry {
                effect,
                cost,
                setups: 0,
                origin: Origin::Seed(seeds.len() as u32),
            });
            seeds.push(path);
        }
        while let Some(Reverse((cost, id))) = queue.pop() {
            let entry = &library[id as usize];
            if cost > entry.cost {
                continue;
            }
            let (effect, setups) = (entry.effect, entry.setups);
            if support(&effect) != 3 && setups >= SETUPS {
                continue;
            }
            for (face, turn) in self.faces.iter().enumerate() {
                let to = then(&then(&turn.wings, &effect), &undo(&turn.wings));
                let made = Entry {
                    effect: to,
                    cost: cost + 1,
                    setups: setups.saturating_add(1),
                    origin: Origin::Setup {
                        face: face as u8,
                        parent: id,
                    },
                };
                match index.get(&to) {
                    Some(&known) if library[known as usize].cost <= cost + 1 => {}
                    Some(&known) => {
                        library[known as usize] = made;
                        queue.push(Reverse((cost + 1, known)));
                    }
                    None => {
                        index.insert(to, library.len() as u32);
                        queue.push(Reverse((cost + 1, library.len() as u32)));
                        library.push(made);
                    }
                }
            }
        }
        let cycles = library.iter().filter(|e| support(&e.effect) == 3).count();
        if cycles != CYCLES {
            return Err(format!(
                "only {cycles} of a wing orbit's 3-cycles were found"
            ));
        }
        self.library = library;
        self.seeds = seeds;
        Ok(())
    }

    /// Appends the sequence of one of the library's effects.
    fn sequence(&self, id: usize, out: &mut Vec<Step>) {
        let mut id = id;
        loop {
            match self.library[id].origin {
                Origin::Seed(s) => {
                    out.extend(&self.seeds[s as usize]);
                    return;
                }
                Origin::Setup { face, parent } => {
                    out.push(Step::Face(face as usize));
                    id = parent as usize;
                }
            }
        }
    }

    /// The node of a state.
    fn node(&self, state: &State) -> Node {
        let mut node = Node {
            wings: [NONE; PLACES],
            anchors: [NONE; PLACES],
            twists: [0; PLACES],
        };
        for (p, &w) in state.orbits[self.orbit].pieces.iter().enumerate() {
            node.wings[p] = w as u8;
        }
        let anchors = &state.orbits[self.anchor_orbit];
        for (p, &a) in anchors.pieces.iter().enumerate() {
            node.anchors[p] = a as u8;
            node.twists[p] = anchors.orientations[p];
        }
        node
    }

    /// How many wings lie where their anchors want them.
    fn paired(&self, node: &Node) -> usize {
        let mut wing_at = [0u8; PLACES];
        let mut anchor_at = [0u8; PLACES];
        for p in 0..PLACES {
            wing_at[node.wings[p] as usize] = p as u8;
            if node.anchors[p] != NONE {
                anchor_at[node.anchors[p] as usize] = p as u8;
            }
        }
        (0..PLACES)
            .filter(|&w| {
                let a = self.anchor_of[w];
                if a == NONE {
                    return false;
                }
                let at = anchor_at[a as usize] as usize;
                self.target[w][at * 2 + node.twists[at] as usize] == wing_at[w]
            })
            .count()
    }

    /// How many wings have an anchor: all of them paired is the orbit paired.
    fn all(&self) -> usize {
        self.anchor_of.iter().filter(|&&a| a != NONE).count()
    }
}

impl Enumeration<'_> {
    /// Tries every continuation of at most `left` more length.
    fn dfs(&mut self, left: u32, place: Place) {
        let last = self.path.last().copied();
        // What is owed before the sequence may end: each slice back, each face round it back.
        let owed = |place: &Place| -> u32 {
            let Some(axis) = place.axis else { return 0 };
            let slices = place.away.iter().filter(|&&a| a != 0).count() as u32;
            let faces = (0..6)
                .filter(|&f| f / 2 != axis && place.turned[f] != 0)
                .count() as u32;
            slices * SLICE + faces
        };

        // Face turns, once a slice is away.
        if left >= 1 && place.axis.is_some() {
            for face in 0..6 {
                if let Some(Step::Face(l)) = last {
                    let l = l / 3;
                    // A face once, and two opposite faces in one order.
                    if l == face || (l / 2 == face / 2 && face < l) {
                        continue;
                    }
                }
                for amount in 1..4u8 {
                    let m = face * 3 + amount as usize - 1;
                    let mut next = place;
                    next.turned[face] = (place.turned[face] + amount) % 4;
                    if owed(&next) > left - 1 {
                        continue;
                    }
                    next.all = then(&place.all, &self.wings.faces[m].wings);
                    next.faces = then(&place.faces, &self.wings.faces[m].wings);
                    self.path.push(Step::Face(m));
                    self.dfs(left - 1, next);
                    self.path.pop();
                }
            }
        }

        // Slice turns: of one axis at a time, and only with the faces round it back.
        if left >= SLICE {
            for slice in 0..6 {
                let axis = slice / 2;
                if place.axis.is_some_and(|a| a != axis) {
                    continue;
                }
                if (0..6).any(|f| f / 2 != axis && place.turned[f] != 0) {
                    continue;
                }
                if matches!(last, Some(Step::Slice(l)) if l / 3 == slice) {
                    continue;
                }
                for amount in 1..4u8 {
                    let m = slice * 3 + amount as usize - 1;
                    let mut next = place;
                    next.axis = Some(axis);
                    next.turned = [0; 6];
                    next.away[slice % 2] = (place.away[slice % 2] + amount) % 4;
                    let home = next.away == [0, 0];
                    if !home && owed(&next) > left - SLICE {
                        continue;
                    }
                    next.all = then(&place.all, &self.wings.slices[m].wings);
                    self.path.push(Step::Slice(m));
                    if home {
                        // Every slice is back: the sequence ends here.
                        let effect = then(&next.all, &undo(&next.faces));
                        let moved = support(&effect);
                        let length: u32 = self
                            .path
                            .iter()
                            .map(|s| if matches!(s, Step::Face(_)) { 1 } else { SLICE })
                            .sum();
                        let shorter = self
                            .found
                            .get(&effect)
                            .is_none_or(|&(l, _)| (length as u16) < l);
                        if moved > 0 && moved <= SUPPORT && shorter {
                            self.found
                                .insert(effect, (length as u16, self.path.clone()));
                        }
                    } else {
                        self.dfs(left - SLICE, next);
                    }
                    self.path.pop();
                }
            }
        }
    }
}

/// An edge piece's slot (which edge of the cube it lies on, 0..12) and, for a wing, its side
/// of the middle, from the layers it lies in.
fn slot_and_side(layers: &[usize], n: usize) -> (usize, usize) {
    let along = (0..3)
        .find(|&a| layers[a] != 0 && layers[a] != n - 1)
        .expect("an edge piece lies along one axis");
    let ends: Vec<usize> = (0..3)
        .filter(|&a| a != along)
        .map(|a| usize::from(layers[a] != 0))
        .collect();
    (
        along * 4 + ends[0] * 2 + ends[1],
        usize::from(layers[along] * 2 >= n),
    )
}

impl Edges {
    /// The solver for this cube, or why there is none.
    pub fn new(
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        rotations: &[Rotation],
    ) -> Result<Self, String> {
        if puzzle.axes.len() != 3 || puzzle.axes.iter().any(|a| a.order != 4) {
            return Err("the edges solver is for cubes".into());
        }
        let n = puzzle.axes[0].layer_count();
        if n < 6 || puzzle.axes.iter().any(|a| a.layer_count() != n) {
            return Err("the edges solver is for cubes from 6×6×6".into());
        }
        let layers = |orbit: usize, piece: usize| -> &[usize] {
            &puzzle.pieces[puzzle.orbits[orbit].pieces[piece]].layers
        };
        let depth = |orbit: usize| -> usize {
            let l = layers(orbit, 0);
            (0..3).map(|a| l[a].min(n - 1 - l[a])).max().unwrap_or(0)
        };
        let mut wing_orbits: Vec<usize> = (0..puzzle.orbits.len())
            .filter(|&o| {
                puzzle.orbits[o].pieces.len() == PLACES && puzzle.orbits[o].stickers_per_piece == 2
            })
            .collect();
        wing_orbits.sort_by_key(|&o| depth(o));
        let middles = (0..puzzle.orbits.len()).find(|&o| {
            puzzle.orbits[o].pieces.len() == 12 && puzzle.orbits[o].stickers_per_piece == 2
        });
        let first = *wing_orbits.first().ok_or("a cube without wings")?;

        // The cube in each of its 24 positions: where a rotation carries every piece.
        let turned: Vec<State> = rotations
            .iter()
            .map(|r| {
                let mut s = State::solved(puzzle);
                apply_turns(puzzle, &mut s, &r.turns);
                s
            })
            .collect();
        let face_turns: Vec<Turn> = (0..3)
            .flat_map(|axis| [0, n - 1].map(|layer| (axis, layer)))
            .flat_map(|(axis, layer)| (1..4).map(move |amount| single(axis, layer, amount)))
            .collect();

        let mut orbits = Vec::new();
        for &orbit in &wing_orbits {
            let anchor_orbit = middles.unwrap_or(first);
            let anchors = puzzle.orbits[anchor_orbit].pieces.len();
            let mut anchor_of = [NONE; PLACES];
            for (w, anchor) in anchor_of.iter_mut().enumerate() {
                let (slot, side) = slot_and_side(layers(orbit, w), n);
                *anchor = (0..anchors)
                    .find(|&a| {
                        let (s, d) = slot_and_side(layers(anchor_orbit, a), n);
                        if s != slot {
                            false
                        } else if middles.is_some() {
                            true
                        } else if orbit == first {
                            // The far wing is paired with the near one.
                            side == 1 && d == 0
                        } else {
                            d == side
                        }
                    })
                    .map_or(NONE, |a| a as u8);
            }
            let mut target = vec![[NONE; 2 * PLACES]; PLACES];
            for s in &turned {
                let (wings, anchor) = (&s.orbits[orbit], &s.orbits[anchor_orbit]);
                for w in (0..PLACES).filter(|&w| anchor_of[w] != NONE) {
                    let find = |pieces: &[u16], piece: usize| {
                        pieces
                            .iter()
                            .position(|&p| p as usize == piece)
                            .expect("every piece is somewhere")
                    };
                    let at = find(&anchor.pieces, anchor_of[w] as usize);
                    let key = at * 2 + anchor.orientations[at] as usize;
                    if key >= 2 * PLACES {
                        return Err("an anchor with more than two twists".into());
                    }
                    target[w][key] = find(&wings.pieces, w) as u8;
                }
            }
            let effect = |turn: &Turn| -> Effect {
                let e = TurnMove::new(puzzle, turn.clone());
                let mut out = Effect {
                    wings: [0; PLACES],
                    anchors: std::array::from_fn(|p| p as u8),
                    twists: [0; PLACES],
                };
                for p in 0..PLACES {
                    out.wings[p] = e.orbits[orbit].targets[p] as u8;
                }
                for p in 0..anchors {
                    out.anchors[p] = e.orbits[anchor_orbit].targets[p] as u8;
                    out.twists[p] = e.orbits[anchor_orbit].twists[p];
                }
                out
            };
            let d = depth(orbit);
            let slice_turns: Vec<Turn> = (0..3)
                .flat_map(|axis| [d, n - 1 - d].map(|layer| (axis, layer)))
                .flat_map(|(axis, layer)| (1..4).map(move |amount| single(axis, layer, amount)))
                .collect();
            orbits.push(Wings {
                orbit,
                anchor_orbit,
                anchor_of,
                target,
                faces: face_turns.iter().map(effect).collect(),
                slices: slice_turns.iter().map(effect).collect(),
                slice_turns,
                twist_at: if anchor_orbit == orbit {
                    // A wing's twist follows from where it is: read off the 24 positions.
                    let mut twist_at = vec![[0u8; PLACES]; PLACES];
                    for s in &turned {
                        let wings = &s.orbits[orbit];
                        for p in 0..PLACES {
                            twist_at[wings.pieces[p] as usize][p] = wings.orientations[p];
                        }
                    }
                    twist_at
                } else {
                    Vec::new()
                },
                library: Vec::new(),
                seeds: Vec::new(),
            });
            let wings = orbits.last_mut().expect("just pushed");
            wings.build_library()?;
        }

        let skeleton = Skeleton::new(puzzle, appearance, n)?;
        let mut solver = Self {
            orbits,
            face_turns,
            skeleton,
            swap: Vec::new(),
        };
        // A solved cube is paired, in every position.
        for s in &turned {
            if solver
                .orbits
                .iter()
                .any(|w| w.paired(&w.node(s)) != w.all())
            {
                return Err("a solved cube does not count as paired".into());
            }
        }
        if n % 2 == 0 {
            solver.check_swap(puzzle, appearance, n)?;
        }
        Ok(solver)
    }

    /// Builds the sequence that swaps two edges of an even cube (`r2 U2 r2 Uw2 r2 u2` with
    /// every inner layer of a half as `r` and `u`) and checks it on the solved cube: every
    /// wing still paired, the corners and centres as they were, two edges swapped.
    fn check_swap(
        &mut self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        n: usize,
    ) -> Result<(), String> {
        let half = n / 2;
        let r2 = block(0, 1..=half - 1, 2);
        let swap = vec![
            r2.clone(),
            block(1, 0..=0, 2),
            r2.clone(),
            block(1, 0..=half - 1, 2),
            r2,
            block(1, 1..=half - 1, 2),
        ];
        let mut s = State::solved(puzzle);
        apply_turns(puzzle, &mut s, &swap);
        let read = self
            .skeleton
            .read(puzzle, appearance, &s)
            .ok_or("the edge swap leaves the cube unreadable as a 3×3×3")?;
        let solved = State::solved(&self.skeleton.small);
        let edges = self.skeleton.parts.edges;
        let moved = read.orbits[edges]
            .pieces
            .iter()
            .enumerate()
            .filter(|&(i, &p)| p as usize != i)
            .count();
        let rest = (0..read.orbits.len())
            .filter(|&o| o != edges)
            .all(|o| read.orbits[o] == solved.orbits[o]);
        let paired = self.orbits.iter().all(|w| w.paired(&w.node(&s)) == w.all());
        if moved != 2 || !rest || !paired {
            return Err("the edge swap does not swap just two edges".into());
        }
        self.swap = swap;
        Ok(())
    }

    /// One step for an orbit: the effect of its library that pairs the most wings for its
    /// length, as turns.
    fn step(&self, wings: &Wings, node: &Node) -> Result<Vec<Turn>, SolveError> {
        let base = wings.paired(node);
        // The best so far: wings gained, length, which.
        let mut best: Option<(usize, usize, usize)> = None;
        for (id, entry) in wings.library.iter().enumerate() {
            let gain = wings
                .paired(&wings.after(node, &entry.effect))
                .saturating_sub(base);
            if gain == 0 {
                continue;
            }
            let cost = entry.cost as usize;
            let better = best
                .is_none_or(|(g, c, _)| gain * c > g * cost || (gain * c == g * cost && gain > g));
            if better {
                best = Some((gain, cost, id));
            }
        }
        let (_, _, id) =
            best.ok_or_else(|| SolveError::Failed("no sequence pairs another wing".into()))?;
        let mut steps = Vec::new();
        wings.sequence(id, &mut steps);
        Ok(steps
            .iter()
            .map(|s| match *s {
                Step::Face(m) => self.face_turns[m].clone(),
                Step::Slice(m) => wings.slice_turns[m].clone(),
            })
            .collect())
    }

    /// Pairs every edge of `state`, whose centres are solved and whose wing orbits are even
    /// permutations, and solves the 3×3×3 it then is. Returns the turns, already made on
    /// `state`.
    #[allow(clippy::too_many_arguments)]
    pub fn solve(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        rotations: &[Rotation],
        state: &mut State,
        target: u32,
        budget: u64,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let mut out = Vec::new();
        for wings in &self.orbits {
            loop {
                let node = wings.node(state);
                if wings.paired(&node) == wings.all() {
                    break;
                }
                let turns = self.step(wings, &node)?;
                apply_turns(puzzle, state, &turns);
                out.extend(turns);
            }
        }
        // The 3×3×3, after the edge swap where the edges are odd against the corners.
        for attempt in 0..2 {
            let (r, read) = self.skeleton.framed(puzzle, appearance, rotations, state)?;
            let to_u8 = |v: &[u16]| v.iter().map(|&x| x as u8).collect::<Vec<u8>>();
            let corners = to_u8(&read.orbits[self.skeleton.parts.corners].pieces);
            let edges = to_u8(&read.orbits[self.skeleton.parts.edges].pieces);
            if parity(&corners) != parity(&edges) {
                if attempt == 1 || self.swap.is_empty() {
                    return Err(SolveError::Failed(
                        "the edges are odd against the corners".into(),
                    ));
                }
                apply_turns(puzzle, state, &self.swap);
                out.extend(self.swap.iter().cloned());
                continue;
            }
            let small = self.skeleton.solve(&read, target, budget, on_progress)?;
            let small: Vec<Turn> = small.iter().map(|t| rotations[r].rename(t)).collect();
            apply_turns(puzzle, state, &small);
            out.extend(small);
            break;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::solve::moves::rotations;

    /// The libraries take seconds in a debug build, so this runs with `--ignored` (CI runs it
    /// in release).
    #[test]
    #[ignore]
    fn face_turns_keep_every_pair_and_a_slice_parts_its_wings() {
        for n in [6usize, 7] {
            let p = compile(&cube(n as u32).unwrap()).unwrap();
            let look = Appearance::plain(&p);
            let solver = Edges::new(&p, &look, &rotations(&p)).unwrap();
            let mut s = State::solved(&p);
            for turn in &solver.face_turns {
                apply_turns(&p, &mut s, std::slice::from_ref(turn));
                for w in &solver.orbits {
                    assert_eq!(w.paired(&w.node(&s)), w.all(), "{n}");
                }
            }
            for w in &solver.orbits {
                let mut t = s.clone();
                apply_turns(&p, &mut t, &w.slice_turns[..1]);
                assert!(w.paired(&w.node(&t)) < w.all(), "{n}");
                // Every 3-cycle is in the library, and no effect moves more than it may.
                assert!(w.library.iter().all(|e| support(&e.effect) <= SUPPORT));
            }
        }
    }

    #[test]
    fn a_wing_and_its_edge_share_a_slot_and_the_wings_take_sides() {
        // On a 6×6×6: two wings of one edge, and a wing of another.
        assert_eq!(
            slot_and_side(&[0, 1, 5], 6).0,
            slot_and_side(&[0, 4, 5], 6).0
        );
        assert_ne!(
            slot_and_side(&[0, 1, 5], 6).1,
            slot_and_side(&[0, 4, 5], 6).1
        );
        assert_ne!(
            slot_and_side(&[0, 1, 5], 6).0,
            slot_and_side(&[0, 1, 0], 6).0
        );
        assert_ne!(
            slot_and_side(&[0, 1, 5], 6).0,
            slot_and_side(&[1, 0, 5], 6).0
        );
    }
}
