//! Reading a puzzle's state off what it looks like: the engine's half of the camera scan (M6,
//! docs/m6-plan.md, "The seam: reading a look").
//!
//! The browser classifies every sticker into one of its own colour clusters and sends one
//! *label* per sticker. It does not know which cluster is which of the puzzle's colours, since a
//! real puzzle may carry another colour scheme than the app's. This module works that out from
//! the pieces, finds a state of the puzzle's group that shows exactly those colours, and, when
//! there is none, says what is wrong in terms a person can check on the puzzle in their hands:
//! a colour seen too often, a piece that does not exist, a twisted corner, two swapped pieces.
//!
//! The state is found with the stabiliser chain ([`StabiliserChain::element_where`]), as the
//! cuboid solver reads a shape: one search that respects parity and lets alike pieces (a big
//! cube's centres) stand in for each other. Nothing here knows what a cube is; the chain is
//! built from the moves that keep the reference piece still, so a puzzle held in any
//! orientation reads as the state with the reference piece at home.

use std::collections::HashMap;
use std::ops::ControlFlow;

use crate::appearance::{Appearance, sticker_orbits};
use crate::compile::CompiledPuzzle;
use crate::group::{DEFAULT_CONFIRMATIONS, DEFAULT_SEED, Perm, StabiliserChain};
use crate::notation::Turn;
use crate::rng::Rng;
use crate::solve::moves::{apply_turns, inverse};
use crate::solve::{Method, SolveError, Solvers};
use crate::state::State;

/// Attempts at finding a state that shows the labels, and the steps back each may take. A look
/// of a real state is found in the first attempt (the pieces with several stickers leave almost
/// nothing to choose); these bound the work on a look that is no state.
const READ_TRIES: usize = 8;
/// See [`READ_TRIES`].
const READ_BACKTRACKS: usize = 4_000;

/// What can be wrong with a scan, each with the stickers it concerns (indices into the compiled
/// puzzle's stickers), so that a screen can ring them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// Stickers that carry no label: they were not seen.
    Unreadable {
        /// The stickers without a label.
        stickers: Vec<usize>,
    },
    /// A label is used more or less often than any colour of the puzzle is, or there are more or
    /// fewer labels than colours. The stickers are those of the labels whose count is wrong.
    Counts {
        /// The stickers of the labels with a wrong count.
        stickers: Vec<usize>,
    },
    /// A place shows colours that no piece of the puzzle has (two whites on one edge).
    Piece {
        /// The stickers of that place.
        stickers: Vec<usize>,
    },
    /// Some piece shows up more often than the puzzle has it.
    Duplicate {
        /// The stickers of every place that shows it.
        stickers: Vec<usize>,
    },
    /// Every piece is a real one, but the twists of one kind of piece do not add up (one corner
    /// twisted, one edge flipped): no single sticker is wrong.
    Orientation {
        /// The stickers of that kind of piece.
        stickers: Vec<usize>,
    },
    /// Every piece is a real one and the twists add up, but the arrangement cannot be reached
    /// (two pieces swapped).
    Parity {
        /// The stickers of the pieces that could be at fault: every piece with several stickers.
        stickers: Vec<usize>,
    },
}

/// A look that was read: the state, and what each label stands for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reading {
    /// The state, with the reference piece at home.
    pub state: State,
    /// The whole-puzzle rotation (an index into the compiled puzzle's rotations) the puzzle was
    /// turned by to bring the reference piece home: the state shows at sticker `s` the label
    /// that was read at sticker `rotations[rotation](s)`. Zero when it was held that way.
    pub rotation: usize,
    /// For each label, the puzzle colour (an index into the faces) it was read as. Labels the
    /// request never used map to nothing and are left out of the order: this is indexed by the
    /// label's value, with `u16::MAX` for values that were not used.
    pub colours: Vec<u16>,
}

/// What a puzzle needs for reading: its group as a chain on stickers, built once and kept.
pub struct Reader {
    /// The group of the moves that keep the reference piece still, acting on stickers, with a
    /// base that lists the stickers of pieces with many stickers first.
    chain: StabiliserChain,
    /// The colour of each sticker on the solved puzzle.
    colours: Vec<u16>,
    /// For each sticker, a representative of the places moves can take it to. Two pieces with
    /// the same colours whose stickers cannot reach the same places are mirror images (a big
    /// cube's two wings of one edge), and only one of them fits a given place.
    sticker_orbit: Vec<usize>,
    /// For each orbit's place, the (piece, rotation) pairs that could stand there: the piece's
    /// sticker `j` at the place's sticker `j + rotation`, every sticker in a reachable place.
    fits: Vec<Vec<Vec<(usize, usize)>>>,
    /// For each piece, the class of pieces that look like it (its own index when alone).
    look_class: Vec<usize>,
}

/// The reason a puzzle cannot be read at all.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReadRefused(pub String);

impl Reader {
    /// Prepares reading for `puzzle` as `appearance` colours it. Jamming puzzles are refused:
    /// they are no group, and their look depends on a shape a face-by-face scan does not see.
    pub fn new(puzzle: &CompiledPuzzle, appearance: &Appearance) -> Result<Self, ReadRefused> {
        if puzzle.jamming.is_some() {
            return Err(ReadRefused(
                "a puzzle whose turns can jam cannot be scanned yet: its shape is part of its state"
                    .into(),
            ));
        }
        let degree = puzzle.stickers.len();
        let generators: Vec<Perm> = puzzle
            .fixed_reference_moves()
            .into_iter()
            .map(|m| m.stickers.images().iter().map(|&t| t as u16).collect())
            .collect();
        // Stickers of pieces with many stickers first, then those of small orbits: they have
        // the fewest places that show their colour, which keeps the search's steps back few.
        // A piece's stickers side by side, so that a wrong choice for its first sticker shows at
        // once in the next. In an orbit of one-sticker pieces, stickers of one colour together:
        // alike pieces (a big cube's centres) then end their orbit side by side, and a parity the
        // rest has fixed is met by rearranging the last few, a step or two back.
        let mut base: Vec<u16> = (0..degree as u16).collect();
        base.sort_by_key(|&s| {
            let piece_id = puzzle.stickers[s as usize].piece;
            let piece = &puzzle.pieces[piece_id];
            let orbit = &puzzle.orbits[piece.orbit];
            let colour = if orbit.stickers_per_piece == 1 {
                appearance.colours[s as usize]
            } else {
                0
            };
            (
                std::cmp::Reverse(orbit.stickers_per_piece),
                orbit.pieces.len(),
                piece.orbit,
                colour,
                piece_id,
                s,
            )
        });
        let chain = StabiliserChain::build(
            degree,
            &generators,
            &base,
            DEFAULT_SEED,
            DEFAULT_CONFIRMATIONS,
            |_| ControlFlow::Continue(()),
        )
        .map_err(|_| ReadRefused("cancelled".into()))?;

        let sticker_orbit = sticker_orbits(puzzle);
        let fits = puzzle
            .orbits
            .iter()
            .map(|orbit| {
                let m = orbit.stickers_per_piece;
                let rotations = if m == 1 { 1 } else { m };
                orbit
                    .pieces
                    .iter()
                    .map(|&place| {
                        let at = &puzzle.pieces[place].stickers;
                        let mut list = Vec::new();
                        for (h, &home) in orbit.pieces.iter().enumerate() {
                            let from = &puzzle.pieces[home].stickers;
                            for o in 0..rotations {
                                if (0..m).all(|j| {
                                    sticker_orbit[from[j]] == sticker_orbit[at[(j + o) % m]]
                                }) {
                                    list.push((h, o));
                                }
                            }
                        }
                        list
                    })
                    .collect()
            })
            .collect();

        let mut look_class: Vec<usize> = (0..puzzle.pieces.len()).collect();
        for (orbit, classes) in puzzle.orbits.iter().zip(appearance.alike_pieces(puzzle)) {
            for class in classes {
                let first = orbit.pieces[class[0]];
                for &i in &class {
                    look_class[orbit.pieces[i]] = first;
                }
            }
        }
        Ok(Self {
            chain,
            colours: appearance.colours.clone(),
            sticker_orbit,
            fits,
            look_class,
        })
    }

    /// Reads `labels` (one per sticker, `None` where nothing was seen) as a state, or says what
    /// is wrong with them.
    pub fn read(
        &self,
        puzzle: &CompiledPuzzle,
        labels: &[Option<u16>],
    ) -> Result<Reading, Vec<Problem>> {
        assert_eq!(labels.len(), puzzle.stickers.len(), "one label per sticker");
        let unreadable: Vec<usize> = (0..labels.len()).filter(|&s| labels[s].is_none()).collect();
        if !unreadable.is_empty() {
            return Err(vec![Problem::Unreadable {
                stickers: unreadable,
            }]);
        }
        let held: Vec<u16> = labels.iter().map(|l| l.unwrap()).collect();
        self.check_counts(&held)?;
        // The reference piece may be anywhere on the puzzle in hand. Renaming colours brings it
        // home on some puzzles (an odd cube, whose centres the other moves carry), not on all (a
        // 4×4×4's wings are mirror pairs), so the puzzle is turned whole too, by each rotation in
        // turn, the way it was held first.
        let mut best: Option<Vec<Problem>> = None;
        let mut unreached: Option<Vec<u16>> = None;
        for (rotation, r) in puzzle.rotations.iter().enumerate() {
            let labels: Vec<u16> = r.images().iter().map(|&t| held[t as usize]).collect();
            let mapping = match self.map_labels(puzzle, &labels) {
                Ok(m) => m,
                Err(problems) => {
                    keep_fewer(&mut best, problems);
                    continue;
                }
            };
            let seen: Vec<u16> = labels.iter().map(|l| mapping[l]).collect();
            if let Err(problems) = self.check_pieces(puzzle, &seen) {
                keep_fewer(&mut best, problems);
                continue;
            }
            let Some(state) = self.find_state(puzzle, &seen) else {
                unreached.get_or_insert(seen);
                continue;
            };
            let width = held.iter().map(|&l| l as usize + 1).max().unwrap_or(0);
            let mut colours = vec![u16::MAX; width];
            for (&label, &colour) in &mapping {
                colours[label as usize] = colour;
            }
            return Ok(Reading {
                state,
                rotation,
                colours,
            });
        }
        // Real pieces, each once, in some orientation, yet no state: say which rule fails.
        if let Some(seen) = unreached {
            return Err(vec![self.diagnose(puzzle, &seen)]);
        }
        Err(best.unwrap_or_default())
    }

    /// Every label must be used exactly as often as some colour is, and there must be as many
    /// labels as colours.
    fn check_counts(&self, labels: &[u16]) -> Result<(), Vec<Problem>> {
        let mut want: Vec<usize> = count(&self.colours).into_values().collect();
        want.sort_unstable();
        let have_by_label = count(labels);
        let mut have: Vec<usize> = have_by_label.values().copied().collect();
        have.sort_unstable();
        if have == want {
            return Ok(());
        }
        // The labels whose count no colour has; failing that (the counts all exist but there
        // are too many or too few labels), every label whose count is over-represented.
        let mut wrong: Vec<u16> = have_by_label
            .iter()
            .filter(|&(_, n)| !want.contains(n))
            .map(|(&l, _)| l)
            .collect();
        if wrong.is_empty() {
            wrong = have_by_label
                .iter()
                .filter(|&(_, n)| {
                    have.iter().filter(|&h| h == n).count()
                        > want.iter().filter(|&w| w == n).count()
                })
                .map(|(&l, _)| l)
                .collect();
        }
        let stickers = (0..labels.len())
            .filter(|&s| wrong.contains(&labels[s]))
            .collect();
        Err(vec![Problem::Counts { stickers }])
    }

    /// Which colour each label stands for. The reference piece is at home in every state this
    /// reads, so its stickers pin their labels; the rest are settled one at a time by a vote of
    /// the pieces that could stand at each place, given what is settled, so that a few misread
    /// stickers do not throw the mapping off.
    fn map_labels(
        &self,
        puzzle: &CompiledPuzzle,
        labels: &[u16],
    ) -> Result<HashMap<u16, u16>, Vec<Problem>> {
        let label_count = count(labels);
        let colour_count = count(&self.colours);
        let mut mapping: HashMap<u16, u16> = HashMap::new();
        let mut used: HashMap<u16, u16> = HashMap::new(); // colour → label
        let reference = &puzzle.pieces[puzzle.reference_piece];
        for &s in &reference.stickers {
            let (label, colour) = (labels[s], self.colours[s]);
            let clash = mapping.get(&label).is_some_and(|&c| c != colour)
                || used.get(&colour).is_some_and(|&l| l != label)
                || label_count[&label] != colour_count[&colour];
            if clash {
                return Err(vec![Problem::Piece {
                    stickers: reference.stickers.clone(),
                }]);
            }
            mapping.insert(label, colour);
            used.insert(colour, label);
        }
        while mapping.len() < label_count.len() {
            let mut votes: HashMap<(u16, u16), f64> = HashMap::new();
            for (o, orbit) in puzzle.orbits.iter().enumerate() {
                let m = orbit.stickers_per_piece;
                for (place, &at_piece) in orbit.pieces.iter().enumerate() {
                    let at = &puzzle.pieces[at_piece].stickers;
                    if m > 1 && at.iter().all(|s| !mapping.contains_key(&labels[*s])) {
                        continue; // nothing settled here yet to vote from
                    }
                    let agreeing: Vec<(usize, usize)> = self.fits[o][place]
                        .iter()
                        .copied()
                        .filter(|&(h, rot)| {
                            let from = &puzzle.pieces[orbit.pieces[h]].stickers;
                            (0..m).all(|j| {
                                let label = labels[at[(j + rot) % m]];
                                let colour = self.colours[from[j]];
                                match mapping.get(&label) {
                                    Some(&c) => c == colour,
                                    None => !used.contains_key(&colour),
                                }
                            })
                        })
                        .collect();
                    if agreeing.is_empty() {
                        continue;
                    }
                    let weight = 1.0 / agreeing.len() as f64;
                    for (h, rot) in agreeing {
                        let from = &puzzle.pieces[orbit.pieces[h]].stickers;
                        for j in 0..m {
                            let label = labels[at[(j + rot) % m]];
                            if !mapping.contains_key(&label) {
                                *votes.entry((label, self.colours[from[j]])).or_default() += weight;
                            }
                        }
                    }
                }
            }
            let best = votes
                .into_iter()
                .filter(|&((l, c), _)| label_count[&l] == colour_count[&c])
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
            let (label, colour) = match best {
                Some(((l, c), _)) => (l, c),
                None => {
                    // No piece says anything: pair what is left by count, in order.
                    let mut labels_left: Vec<u16> = label_count
                        .keys()
                        .copied()
                        .filter(|l| !mapping.contains_key(l))
                        .collect();
                    labels_left.sort_unstable();
                    let l = labels_left[0];
                    let mut colours_left: Vec<u16> = colour_count
                        .keys()
                        .copied()
                        .filter(|c| !used.contains_key(c) && colour_count[c] == label_count[&l])
                        .collect();
                    colours_left.sort_unstable();
                    (l, colours_left[0])
                }
            };
            mapping.insert(label, colour);
            used.insert(colour, label);
        }
        Ok(mapping)
    }

    /// Every place must show the colours of some piece that can stand there, and no piece may
    /// show up more often than the puzzle has it.
    ///
    /// Stickers in mirror image (faces taken in a mirrored order) are not told apart here, nor
    /// anywhere: a mirrored state with two opposite colours swapped is a real state, and the
    /// labels are matched to colours freely, so such a scan reads, as the mirror image.
    fn check_pieces(&self, puzzle: &CompiledPuzzle, seen: &[u16]) -> Result<(), Vec<Problem>> {
        let mut problems = Vec::new();
        let mut shown: HashMap<usize, Vec<usize>> = HashMap::new(); // look class → places
        for (o, orbit) in puzzle.orbits.iter().enumerate() {
            let m = orbit.stickers_per_piece;
            for (place, &at_piece) in orbit.pieces.iter().enumerate() {
                let at = &puzzle.pieces[at_piece].stickers;
                let fitting = self.fits[o][place].iter().find(|&&(h, rot)| {
                    let from = &puzzle.pieces[orbit.pieces[h]].stickers;
                    (0..m).all(|j| seen[at[(j + rot) % m]] == self.colours[from[j]])
                });
                match fitting {
                    Some(&(h, _)) => {
                        shown
                            .entry(self.look_class[orbit.pieces[h]])
                            .or_default()
                            .push(at_piece);
                    }
                    None => problems.push(Problem::Piece {
                        stickers: at.clone(),
                    }),
                }
            }
        }
        let class_size = count(&self.look_class);
        let mut overfull: Vec<(usize, Vec<usize>)> = shown
            .into_iter()
            .filter(|(class, places)| places.len() > class_size[class])
            .collect();
        overfull.sort();
        for (_, places) in overfull {
            problems.push(Problem::Duplicate {
                stickers: places
                    .iter()
                    .flat_map(|&p| puzzle.pieces[p].stickers.iter().copied())
                    .collect(),
            });
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }

    /// A state of the group that shows `seen`, or `None` when the search finds none.
    fn find_state(&self, puzzle: &CompiledPuzzle, seen: &[u16]) -> Option<State> {
        let allowed = |from: u16, to: u16| self.colours[from as usize] == seen[to as usize];
        let element = self.chain.element_where(
            &allowed,
            &mut Rng::new(DEFAULT_SEED),
            READ_TRIES,
            READ_BACKTRACKS,
        )?;
        let mut state = State::solved(puzzle);
        for (o, orbit) in puzzle.orbits.iter().enumerate() {
            for (h, &home) in orbit.pieces.iter().enumerate() {
                let to = element[puzzle.pieces[home].stickers[0]] as usize;
                let place_piece = puzzle.stickers[to].piece;
                let place = puzzle.pieces[place_piece].index_in_orbit;
                let rotation = puzzle.pieces[place_piece]
                    .stickers
                    .iter()
                    .position(|&s| s == to)
                    .unwrap();
                state.orbits[o].pieces[place] = h as u16;
                state.orbits[o].orientations[place] = if orbit.stickers_per_piece == 1 {
                    0
                } else {
                    rotation as u8
                };
            }
        }
        Some(state)
    }

    /// Why no state shows `seen`, when every place shows a real piece and none twice: the
    /// twists of one kind of piece if letting that kind turn freely makes it readable, else the
    /// arrangement.
    fn diagnose(&self, puzzle: &CompiledPuzzle, seen: &[u16]) -> Problem {
        // The colours of each sticker's place, sorted: a piece's colours in any order.
        let place_colours: Vec<Vec<u16>> = puzzle
            .stickers
            .iter()
            .map(|s| {
                let mut c: Vec<u16> = puzzle.pieces[s.piece]
                    .stickers
                    .iter()
                    .map(|&t| seen[t])
                    .collect();
                c.sort_unstable();
                c
            })
            .collect();
        let home_colours: Vec<Vec<u16>> = puzzle
            .stickers
            .iter()
            .map(|s| {
                let mut c: Vec<u16> = puzzle.pieces[s.piece]
                    .stickers
                    .iter()
                    .map(|&t| self.colours[t])
                    .collect();
                c.sort_unstable();
                c
            })
            .collect();
        let stickers_of = |o: usize| -> Vec<usize> {
            puzzle.orbits[o]
                .pieces
                .iter()
                .flat_map(|&p| puzzle.pieces[p].stickers.iter().copied())
                .collect()
        };
        for (o, orbit) in puzzle.orbits.iter().enumerate() {
            if orbit.stickers_per_piece < 2 {
                continue;
            }
            let orbit_of = |s: usize| puzzle.pieces[puzzle.stickers[s].piece].orbit;
            let allowed = |from: u16, to: u16| {
                let (f, t) = (from as usize, to as usize);
                if orbit_of(f) == o {
                    orbit_of(t) == o
                        && self.sticker_orbit[f] == self.sticker_orbit[t]
                        && home_colours[f] == place_colours[t]
                } else {
                    self.colours[f] == seen[t]
                }
            };
            let relaxed = self.chain.element_where(
                &allowed,
                &mut Rng::new(DEFAULT_SEED),
                READ_TRIES,
                READ_BACKTRACKS,
            );
            if relaxed.is_some() {
                return Problem::Orientation {
                    stickers: stickers_of(o),
                };
            }
        }
        Problem::Parity {
            stickers: (0..puzzle.orbits.len())
                .filter(|&o| puzzle.orbits[o].stickers_per_piece > 1)
                .flat_map(stickers_of)
                .collect(),
        }
    }
}

/// A move sequence that takes the solved puzzle to a state that looks like `state`, and the
/// renaming of colours under which it does.
///
/// The setup is the inverse of a solution by the fastest solver the puzzle has. A solver may end
/// with the puzzle solved in another orientation in space; then the setup's state shows `state`'s
/// look with the colours renamed as that orientation renames the faces, and the renaming
/// returned (`renamed[c]` is the colour that the setup's colour `c` stands for) says how. The
/// result is checked by look before it is returned.
pub fn setup(
    puzzle: &CompiledPuzzle,
    appearance: &Appearance,
    solvers: &Solvers,
    state: &State,
    on_progress: &mut dyn FnMut(crate::enumerate::Progress) -> ControlFlow<()>,
) -> Result<(Vec<Turn>, Vec<u16>), SolveError> {
    let solution = solvers.solve(puzzle, appearance, state, Method::Auto, on_progress)?;
    let turns: Vec<Turn> = solution
        .turns
        .iter()
        .rev()
        .map(|t| inverse(puzzle, t))
        .collect();
    let mut made = State::solved(puzzle);
    apply_turns(puzzle, &mut made, &turns);
    let want = state.look(puzzle, appearance).colours;
    let have = made.look(puzzle, appearance).colours;
    let width = want
        .iter()
        .chain(&have)
        .map(|&c| c as usize + 1)
        .max()
        .unwrap_or(0);
    let mut renamed = vec![u16::MAX; width];
    for (&h, &w) in have.iter().zip(&want) {
        let slot = &mut renamed[h as usize];
        if *slot == u16::MAX {
            *slot = w;
        } else if *slot != w {
            return Err(SolveError::Failed(
                "the setup does not show the scanned colours".into(),
            ));
        }
    }
    Ok((turns, renamed))
}

/// Keeps in `best` whichever of it and `problems` names fewer problems (the first on a tie): the
/// orientation in which the scan is nearest to a real state.
fn keep_fewer(best: &mut Option<Vec<Problem>>, problems: Vec<Problem>) {
    if best.as_ref().is_none_or(|b| problems.len() < b.len()) {
        *best = Some(problems);
    }
}

/// How often each value occurs.
fn count<T: Copy + Eq + std::hash::Hash>(values: &[T]) -> HashMap<T, usize> {
    let mut counts = HashMap::new();
    for &v in values {
        *counts.entry(v).or_default() += 1;
    }
    counts
}
