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

use std::collections::{HashMap, HashSet};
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

    /// Puts separately seen faces together: every way to lay them on the puzzle that shows a
    /// state of it, up to turning the whole puzzle and up to `limit` of them.
    ///
    /// Each of `faces` is one face as it was seen, held any way round: its labels in the order
    /// of the stickers of face 0, as if it were that face. Which face it is and how it was
    /// turned is what this finds: a placement is a whole-puzzle rotation that carries face 0 to
    /// another face, so the puzzle's own rotations list all of them. The search lays one face
    /// after another and drops a placement as soon as the pieces it completes cannot all be on
    /// one puzzle; what is left is read as any look is.
    ///
    /// More than one answer means that the faces alone do not say: a solved cube's fit in any
    /// order, and now and then a scrambled one's fit in two when its colour scheme is not known.
    /// So `scheme`, when given, is the label each face of the solved puzzle is expected to have:
    /// ways that keep it (the puzzle held any way) are looked for first, and only when there are
    /// none is any scheme taken. [`Assembled::in_scheme`] says which it was.
    ///
    /// Fails when the faces are not as many as the puzzle has, or not all alike.
    pub fn assemble(
        &self,
        puzzle: &CompiledPuzzle,
        faces: &[Vec<u16>],
        scheme: Option<&[u16]>,
        limit: usize,
    ) -> Result<Assembled, ReadRefused> {
        let views = face_views(puzzle)?;
        if faces.len() != views.len() {
            return Err(ReadRefused(format!(
                "{} has {} faces, not {}",
                puzzle.name,
                views.len(),
                faces.len()
            )));
        }
        let per_face = views[0][0].len();
        if let Some(f) = faces.iter().find(|f| f.len() != per_face) {
            return Err(ReadRefused(format!(
                "a face of {} has {per_face} stickers, not {}",
                puzzle.name,
                f.len()
            )));
        }
        if let Some(scheme) = scheme.filter(|s| s.len() != views.len()) {
            return Err(ReadRefused(format!(
                "a scheme for {} names {} labels, not {}",
                puzzle.name,
                views.len(),
                scheme.len()
            )));
        }
        // Counts do not depend on the placement: wrong ones fit nowhere.
        if self.check_counts(&faces.concat()).is_err() {
            return Ok(Assembled {
                ways: Vec::new(),
                complete: true,
                in_scheme: false,
            });
        }
        let order = nearest_first(puzzle, views.len());
        let run = |scheme: Option<&[u16]>| {
            let mut search = Assembly {
                reader: self,
                puzzle,
                faces,
                views: &views,
                order: &order,
                rules: PairRules::of(puzzle, &self.colours, scheme),
                scheme,
                labels: vec![None; puzzle.stickers.len()],
                from: vec![0; puzzle.stickers.len()],
                used: vec![false; faces.len()],
                limit,
                nodes: 0,
                out: Assembled {
                    ways: Vec::new(),
                    complete: true,
                    in_scheme: scheme.is_some(),
                },
                seen: HashSet::new(),
            };
            search.place(0);
            search.out
        };
        if let Some(scheme) = scheme {
            let found = run(Some(scheme));
            if !found.ways.is_empty() {
                return Ok(found);
            }
        }
        Ok(run(None))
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

/// The ways found to put separately seen faces together ([`Reader::assemble`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Assembled {
    /// Each way, as which seen sticker lies at each sticker of the puzzle: `f * n + j` for the
    /// `j`-th of the seen face `f`, with `n` stickers to a face. No two show the same puzzle
    /// turned whole.
    pub ways: Vec<Vec<usize>>,
    /// Whether these are all there are: false when the limit or the search's budget ended it.
    pub complete: bool,
    /// Whether the ways keep the colour scheme that was asked for.
    pub in_scheme: bool,
}

/// Placements [`Reader::assemble`] may try before it gives up. A cube has 122 880 in all, most
/// of them dropped early; the bound is for puzzles with many faces and for faces misread so that
/// little can be dropped.
const ASSEMBLE_NODES: usize = 200_000;

/// The state of one search for a way to put faces together.
struct Assembly<'a> {
    reader: &'a Reader,
    puzzle: &'a CompiledPuzzle,
    faces: &'a [Vec<u16>],
    /// Per face of the puzzle, each way a seen face can lie on it ([`face_views`]).
    views: &'a [Vec<Vec<usize>>],
    /// The puzzle's faces in the order they are filled.
    order: &'a [usize],
    rules: PairRules,
    /// The label each face of the solved puzzle must have, when only that scheme is looked for.
    scheme: Option<&'a [u16]>,
    /// The labels laid so far.
    labels: Vec<Option<u16>>,
    /// Where each came from, as in [`Assembled::ways`].
    from: Vec<usize>,
    used: Vec<bool>,
    limit: usize,
    nodes: usize,
    out: Assembled,
    /// The looks tried, each turned to its least form, so that one puzzle is read once.
    seen: HashSet<Vec<u16>>,
}

impl Assembly<'_> {
    /// Fills the `depth`-th face and those after it in every way that can still be a puzzle.
    /// Returns false when the search is over (limit or budget).
    fn place(&mut self, depth: usize) -> bool {
        if depth == self.order.len() {
            return self.keep();
        }
        let slot = self.order[depth];
        // The first seen face lies on the first face as it was seen: every other way is the same
        // puzzle turned whole.
        let (reads, spins) = if depth == 0 {
            (1, 1)
        } else {
            (self.faces.len(), self.views[slot].len())
        };
        // What has been laid on this face already: two faces that look alike, or one that looks
        // the same turned, need laying once.
        let mut laid: HashSet<Vec<Option<u16>>> = HashSet::new();
        for read in 0..reads {
            if self.used[read] {
                continue;
            }
            self.used[read] = true;
            for spin in 0..spins {
                for (j, &label) in self.faces[read].iter().enumerate() {
                    let sticker = self.views[slot][spin][j];
                    self.labels[sticker] = Some(label);
                    self.from[sticker] = read * self.faces[read].len() + j;
                }
                let shown = self.views[slot][0].iter().map(|&s| self.labels[s]);
                if !laid.insert(shown.collect()) {
                    continue;
                }
                self.nodes += 1;
                if self.nodes > ASSEMBLE_NODES {
                    self.out.complete = false;
                    return false;
                }
                if self.rules.allow(self.puzzle, &self.labels) && !self.place(depth + 1) {
                    return false;
                }
            }
            for &sticker in &self.views[slot][0] {
                self.labels[sticker] = None;
            }
            self.used[read] = false;
        }
        true
    }

    /// Keeps a full placement if it is a state not listed yet. Returns false at the limit.
    fn keep(&mut self) -> bool {
        let look: Vec<u16> = self.labels.iter().flatten().copied().collect();
        // The least of the look's forms under the whole-puzzle rotations names the puzzle.
        let least = self
            .puzzle
            .rotations
            .iter()
            .map(|r| r.images().iter().map(|&t| look[t as usize]).collect())
            .min()
            .unwrap_or(look);
        if !self.seen.insert(least) {
            return true;
        }
        let Ok(reading) = self.reader.read(self.puzzle, &self.labels) else {
            return true;
        };
        if self.scheme.is_some_and(|s| !self.keeps(s, &reading)) {
            return true;
        }
        if self.out.ways.len() == self.limit {
            self.out.complete = false;
            return false;
        }
        self.out.ways.push(self.from.clone());
        true
    }

    /// Whether a reading's colours are `scheme`, the puzzle held some way.
    fn keeps(&self, scheme: &[u16], reading: &Reading) -> bool {
        let face_of = |s: usize| self.puzzle.stickers[s].face;
        let colour_of = |label: u16| reading.colours.get(label as usize).copied();
        self.puzzle.rotations.iter().any(|r| {
            r.images().iter().enumerate().all(|(from, &to)| {
                colour_of(scheme[face_of(from)]) == Some(self.reader.colours[to as usize])
            })
        })
    }
}

/// What colours may meet on a piece: how many pieces of each orbit share two given colours, and
/// how many others a colour meets. With a scheme the colours are known; without one, every pair
/// is held to what the commonest may have.
struct PairRules {
    /// Per orbit, how many pieces carry each pair of labels; `None` when the scheme is not known.
    exact: Option<Vec<HashMap<(u16, u16), usize>>>,
    /// Per orbit, the most pieces that carry one pair of colours.
    most: Vec<usize>,
    /// The most other colours that one colour shares a piece with.
    partners: usize,
}

impl PairRules {
    /// The rules the solved puzzle keeps, and so every state of it, its faces labelled by
    /// `scheme` when there is one.
    fn of(puzzle: &CompiledPuzzle, colours: &[u16], scheme: Option<&[u16]>) -> Self {
        // A solved sticker's label: its face's in the scheme, else its colour.
        let shown = |s: usize| match scheme {
            Some(scheme) => Some(scheme[puzzle.stickers[s].face]),
            None => Some(colours[s]),
        };
        let mut partners: HashMap<u16, HashSet<u16>> = HashMap::new();
        let counts: Vec<HashMap<(u16, u16), usize>> = puzzle
            .orbits
            .iter()
            .map(|orbit| {
                let mut pairs = HashMap::new();
                for &p in &orbit.pieces {
                    for (a, b) in pairs_of(&puzzle.pieces[p].stickers, shown) {
                        *pairs.entry((a, b)).or_default() += 1;
                        partners.entry(a).or_default().insert(b);
                        partners.entry(b).or_default().insert(a);
                    }
                }
                pairs
            })
            .collect();
        Self {
            most: counts
                .iter()
                .map(|pairs| pairs.values().copied().max().unwrap_or(0))
                .collect(),
            partners: partners.values().map(HashSet::len).max().unwrap_or(0),
            exact: scheme.map(|_| counts),
        }
    }

    /// Whether the labels laid so far can be part of a state, as far as these rules tell.
    fn allow(&self, puzzle: &CompiledPuzzle, labels: &[Option<u16>]) -> bool {
        let mut partners: HashMap<u16, HashSet<u16>> = HashMap::new();
        for (o, orbit) in puzzle.orbits.iter().enumerate() {
            let mut pairs: HashMap<(u16, u16), usize> = HashMap::new();
            for &p in &orbit.pieces {
                for pair in pairs_of(&puzzle.pieces[p].stickers, |s| labels[s]) {
                    let n = pairs.entry(pair).or_default();
                    *n += 1;
                    let most = match &self.exact {
                        Some(exact) => exact[o].get(&pair).copied().unwrap_or(0),
                        None => self.most[o],
                    };
                    let (a, b) = pair;
                    if a == b || *n > most {
                        return false;
                    }
                    partners.entry(a).or_default().insert(b);
                    partners.entry(b).or_default().insert(a);
                }
            }
        }
        partners.values().all(|p| p.len() <= self.partners)
    }
}

/// Every two colours on one piece, the smaller first, leaving out stickers that `colour` does
/// not know.
fn pairs_of(stickers: &[usize], colour: impl Fn(usize) -> Option<u16>) -> Vec<(u16, u16)> {
    let known: Vec<u16> = stickers.iter().filter_map(|&s| colour(s)).collect();
    let mut out = Vec::new();
    for (i, &a) in known.iter().enumerate() {
        for &b in &known[i + 1..] {
            out.push((a.min(b), a.max(b)));
        }
    }
    out
}

/// For each face, every way a face seen on its own can lie on it: the sticker of the puzzle at
/// which each sticker of face 0 (in the order of their ids) ends up. They are the whole-puzzle
/// rotations, by the face each carries face 0 to. Refused where some face is no image of face 0,
/// as then a seen face could not be described without knowing which it is.
fn face_views(puzzle: &CompiledPuzzle) -> Result<Vec<Vec<Vec<usize>>>, ReadRefused> {
    let first: Vec<usize> = (0..puzzle.stickers.len())
        .filter(|&s| puzzle.stickers[s].face == 0)
        .collect();
    let mut views = vec![Vec::new(); puzzle.faces.len()];
    for r in &puzzle.rotations {
        let view: Vec<usize> = first.iter().map(|&s| r.images()[s] as usize).collect();
        views[puzzle.stickers[view[0]].face].push(view);
    }
    if views.iter().any(Vec::is_empty) {
        return Err(ReadRefused(format!(
            "the faces of {} are not all alike, so they cannot be told apart by themselves",
            puzzle.name
        )));
    }
    Ok(views)
}

/// The faces in an order in which each shares as many pieces as it can with those before it, so
/// that a wrong placement shows early.
fn nearest_first(puzzle: &CompiledPuzzle, faces: usize) -> Vec<usize> {
    let mut order = vec![0];
    while order.len() < faces {
        let next = (0..faces).filter(|f| !order.contains(f)).max_by_key(|&f| {
            let shared = puzzle
                .pieces
                .iter()
                .filter(|p| {
                    let on = |g: usize| p.stickers.iter().any(|&s| puzzle.stickers[s].face == g);
                    on(f) && order.iter().any(|&g| on(g))
                })
                .count();
            (shared, std::cmp::Reverse(f))
        });
        order.extend(next);
    }
    order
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
